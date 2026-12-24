"""Optional native XDE proof for the local JSON emitted by tests/plate.rs.

Run with Python -B and an existing OCP installation. This fixture rebuilds
the analytical primitives and reads back its own named STEP assemblies.
It is not a general-purpose STEP importer.
"""

import hashlib
import json
import math
from pathlib import Path
import sys

import OCP
from OCP.BRepAlgoAPI import BRepAlgoAPI_Common, BRepAlgoAPI_Cut
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepExtrema import BRepExtrema_DistShapeShape
from OCP.BRepGProp import BRepGProp
from OCP.BRepMesh import BRepMesh_IncrementalMesh
from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox, BRepPrimAPI_MakeCylinder
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_RetDone
from OCP.STEPCAFControl import STEPCAFControl_Reader, STEPCAFControl_Writer
from OCP.STEPControl import STEPControl_AsIs
from OCP.TCollection import TCollection_ExtendedString as Text
from OCP.TDataStd import TDataStd_Name as Name
from OCP.TDF import TDF_Label
from OCP.collections import Sequence_TDF_Label
from OCP.TDocStd import TDocStd_Document
from OCP.TopAbs import TopAbs_SOLID
from OCP.TopExp import TopExp_Explorer
from OCP.TopLoc import TopLoc_Location
from OCP.XCAFDoc import XCAFDoc_DocumentTool, XCAFDoc_ShapeTool as Shapes
from OCP.gp import gp_Ax1, gp_Ax2, gp_Dir, gp_Pnt, gp_Trsf, gp_Vec


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def document():
    doc = TDocStd_Document(Text("BinXCAF"))
    return doc, XCAFDoc_DocumentTool.ShapeTool_s(doc.Main())


def name(label):
    attr = Name()
    require(label.FindAttribute(Name.GetID_s(), attr), "Missing XDE name")
    return attr.Get().ToExtString()


def volume(shape):
    props = GProp_GProps()
    BRepGProp.VolumeProperties_s(shape, props)
    return props.Mass()


def solid(shape):
    it = TopExp_Explorer(shape, TopAbs_SOLID)
    count = 0
    while it.More():
        count += 1
        it.Next()
    valid = BRepCheck_Analyzer(shape).IsValid()
    require(valid and count == 1, "Expected a single valid solid")
    return {"body_count": count, "valid": valid, "volume_mm3": volume(shape)}


def tool(center, diameter, t):
    return BRepPrimAPI_MakeCylinder(
        gp_Ax2(gp_Pnt(*center, -1), gp_Dir(0, 0, 1)), diameter / 2, t + 2
    ).Shape()


def make_plate(size, bores):
    part = BRepPrimAPI_MakeBox(*size).Shape()
    for bore in bores:
        cutter = tool(bore["center_mm"], bore["diameter_mm"], size[2])
        operation = BRepAlgoAPI_Cut(part, cutter)
        require(operation.IsDone(), "Through cut failed")
        part = operation.Shape()
    return part


def matrix(trsf):
    return [trsf.Value(i, j) for i in range(1, 4) for j in range(1, 5)]


def exchange(folder, stem):
    data = json.loads((folder / (stem + ".json")).read_text())
    source = data["source"]
    require(source["units"] == {"length": "mm", "angle": "rad"}, "Unknown units")
    part = make_plate(source["size_mm"], data["bores"])
    part_id = source["part"]
    label = f"part-{part_id['assembly']}-{part_id['part']}"
    doc, shapes = document()
    definition = shapes.AddShape(part, False)
    Name.Set_s(definition, Text(label))
    root = shapes.NewShape()
    Name.Set_s(root, Text(stem))
    transforms = {}
    for p in source["placements"]:
        pose = gp_Trsf()
        pose.SetRotation(gp_Ax1(gp_Pnt(), gp_Dir(0, 0, 1)), p["rotation_z_rad"])
        pose.SetTranslationPart(gp_Vec(*p["translation_mm"]))
        component = shapes.AddComponent(root, definition, TopLoc_Location(pose))
        key = f"occ-{p['id']['assembly']}-{p['id']['occurrence']}"
        Name.Set_s(component, Text(key))
        transforms[key] = matrix(pose)
    shapes.UpdateAssemblies()
    writer = STEPCAFControl_Writer()
    writer.SetNameMode(True)
    require(writer.Transfer(doc, STEPControl_AsIs), "Transfer failed")
    path = folder / (stem + ".step")
    require(writer.Write(str(path)) == IFSelect_RetDone, "Write failed")
    # Use a fresh document and independently resolve both instance labels.
    dest, table = document()
    reader = STEPCAFControl_Reader()
    reader.SetNameMode(True)
    require(reader.ReadFile(str(path)) == IFSelect_RetDone, "Read failed")
    require(reader.Transfer(dest), "STEP to XDE failed")
    roots = Sequence_TDF_Label()
    table.GetFreeShapes(roots)
    require(roots.Length() == 1, "Unexpected free shapes")
    children = Sequence_TDF_Label()
    Shapes.GetComponents_s(roots.Value(1), children)
    require(children.Length() == len(transforms), "Lost an occurrence")
    instances = {}
    first = None
    for i in range(1, children.Length() + 1):
        child = children.Value(i)
        target = TDF_Label()
        require(Shapes.GetReferredShape_s(child, target), "Missing definition")
        require(name(target) == label, "Part identifier changed")
        if first is None:
            first = target
        require(first.IsEqual(target), "Definition was duplicated")
        key = name(child)
        require(key in transforms and key not in instances, "Ambiguous occurrence")
        observed = matrix(Shapes.GetLocation_s(child).Transformation())
        delta = max(abs(a - b) for a, b in zip(observed, transforms[key]))
        require(delta < 1e-9, "Pose changed")
        evidence = solid(Shapes.GetShape_s(child))
        require(abs(evidence["volume_mm3"] - data["volume_mm3"]) < 1e-7, "Wrong per-body volume")
        instances[key] = dict(evidence, definition=label, matrix_3x4=observed, max_abs_error=delta)
    return {"input": stem, "file": path.name, "scope": "per_occurrence",
            "sha256": hashlib.sha256(path.read_bytes()).hexdigest(), "instances": instances}


def measure(size, reading):
    plate = make_plate(size, [reading["bore"]])
    pin = tool(reading["bore"]["center_mm"], reading["shaft"]["diameter_mm"], size[2])
    checks = []
    for deflection in (0.25, 0.02):
        mesh = BRepMesh_IncrementalMesh(plate, deflection, False, 0.4, False)
        require(mesh.IsDone(), "Tessellation failed")
        distance = BRepExtrema_DistShapeShape(plate, pin)
        common = BRepAlgoAPI_Common(plate, pin)
        require(distance.IsDone() and common.IsDone(), "Cannot measure fit")
        gap = distance.Value()
        overlap = volume(common.Shape())
        require(math.isclose(gap, reading["distance_mm"], abs_tol=1e-8), "Distance disagreement")
        require(math.isclose(overlap, reading["common_volume_mm3"], abs_tol=1e-7), "Volume disagreement")
        checks.append({"mesh_deflection_mm": deflection, "distance_mm": gap, "common_mm3": overlap})
    return {"nominal": reading["nominal"], "brep_checks": checks}


def run(folder):
    source = json.loads((folder / "plate.json").read_text())["source"]
    readings = json.loads((folder / "fits.json").read_text())
    report = {
        "provider": "OCP " + OCP.__version__,
        "units": source["units"],
        "fits": [measure(source["size_mm"], row) for row in readings],
        "assemblies": [exchange(folder, stem) for stem in ("plate", "three-bores")],
        "limits": "same-provider STEP round trip, no manufacturing or external CAD acceptance",
    }
    (folder / "xde.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print("Verified three fits, two mesh settings, two definitions and four named occurrences.")


if __name__ == "__main__":
    run(Path(sys.argv[1]).resolve(strict=True))
