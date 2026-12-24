"""Fixture-only solid operations on a verified rolling GLB.

Distinct rigid groups require running clearance. Solids within a group are
treated as a bonded union, with deliberate material overlap at connections.
The provider is optional and is never part of the Rust runtime.
"""
from pathlib import Path
import hashlib
import json
import math
import struct
import sys

import manifold3d as mf
import numpy as np

from assembly_solids import Assembly, require


def cylinder(x,y,r,z0,z1):
    return mf.Manifold.cylinder(z1-z0,r,quality=144).translate((x,y,z0))


def local(scene,i,world):
    t = scene.transforms[i][0]
    inverse = t[:,:3].T
    return world.transform(np.column_stack((inverse,-inverse@t[:,3])))


def machine(scene,clearance):
    require(0.01 <= clearance <= 0.25, "Clearance outside this fixture's trial range")
    changed = {}
    operations = []

    def op(i,shape,kind,note):
        stock = changed.get(i,scene.solids[i])
        result = stock-shape if kind=="cut" else stock+shape
        require(result.status()==mf.Error.NoError and result.volume()>0,f"Invalid result for {i}")
        delta = result.volume()-stock.volume()
        require(delta < -1e-5 if kind=="cut" else delta > 1e-5,f"No change for {i}")
        require(len(result.decompose())==1,f"Fragmented solid at node {i}")
        operations.append({"node":i,"operation":kind,"purpose":note,"delta_mm3":delta})
        changed[i] = result

    # Bores are normal to the GLB's local drawing plane, parallel to +Z.
    # Reinforce the two narrow offset braces before machining through them.
    for axle,bracket in [(25,20),(26,21),(27,24),(28,23),(29,22)]:
        x,y,_ = scene.transforms[axle][0,:,3]
        if bracket in (21,23):
            pad = cylinder(x,y,5.1,-9.6,9.6)
            op(bracket,local(scene,bracket,pad),"add","bearing boss on offset brace")
        bit = cylinder(x,y,3.55+clearance,-15,15)
        for part in (19,bracket):
            op(part,local(scene,part,bit),"cut",f"running bore for axle {axle}")

    # Bridge the empty annulus between the two wheel hubs on each axle
    # and their shaft. The collars are bonded into the same rigid union.
    for hub in (33,43,53,63):
        collar = cylinder(0,0,4.0,-4,4)-cylinder(0,0,3.45,-5,5)
        op(hub,collar,"add","internal bonded axle collar")

    # The two original half-shafts stop 4.95 mm apart inside the fuselage.
    # Extend them into a common core with a short overlap at the midplane.
    for shaft,sign in [(122,-1),(131,1)]:
        z = scene.transforms[shaft][0,2,3]
        lo,hi = sorted([0.0,-z-sign*0.1])
        op(shaft,cylinder(0,0,3.55,lo,hi),"add","continuous wing axle")
    x,y,_ = scene.transforms[114][0,:,3]
    bit = cylinder(x,y,3.65+clearance,-14,14)
    op(1,local(scene,1,bit),"cut","shared wing pivot")

    for pin,parts in [(135,(90,91)),(138,(123,124))]:
        x,y,_ = scene.transforms[pin][0,:,3]
        # Cut a blind socket from the visible face past the pin's inner end.
        end = scene.place(pin,0).bounding_box()[2]
        bit = cylinder(x,y,1.95+clearance,end-clearance,50)
        for part in parts:
            op(part,local(scene,part,bit),"cut",f"rotating wrist {pin}")

    # At the rocker's maximum angle the crank and rod are collinear.
    # Locate that limit from the linkage triangle, independent of film time.
    d = math.hypot(16,51)
    arm = 17.5
    angle = math.atan2(51,16)-math.acos((d*d+arm*arm-(52.5-7.0)**2)/(2*d*arm))
    c,s = math.cos(angle),math.sin(angle)
    cx,cy = -80*c-51*s,80*s-51*c
    # A circumscribed tyre-sized relief on each wing's lower contour.
    r = (25.0+clearance)/math.cos(math.pi/144)
    for wing in (114,123):
        op(wing,cylinder(cx,cy,r,-6,6),"cut","rear tyre relief at rocker limit")
    return changed,operations


def save(scene,parts,path,clearance):
    doc = scene.doc
    body = bytearray(scene.body)

    def accessor(data,kind,position=False):
        target = 34963 if kind=="SCALAR" else 34962
        raw = data.tobytes()
        view = len(doc["bufferViews"])
        doc["bufferViews"].append({"buffer":0,"target":target,"byteOffset":len(body),"byteLength":len(raw)})
        body.extend(raw)
        entry = {"bufferView":view,"componentType":5125 if kind=="SCALAR" else 5126,
                 "count":len(data),"type":kind}
        if position:
            entry.update(min=data.min(axis=0).tolist(),max=data.max(axis=0).tolist())
        doc["accessors"].append(entry)
        return len(doc["accessors"])-1

    for i,solid in sorted(parts.items()):
        node = doc["nodes"][i]
        old = doc["meshes"][node["mesh"]]["primitives"][0]
        mesh = solid.calculate_normals(25).to_mesh()
        xyz = np.asarray(mesh.vert_properties[:,:3]/50,dtype="<f4")
        normals = np.asarray(mesh.vert_properties[:,3:6],dtype="<f4")
        require(np.max(np.abs(np.linalg.norm(normals,axis=1)-1))<1e-4,f"Bad normals {i}")
        tris = np.asarray(mesh.tri_verts,dtype="<u4").reshape(-1)
        prim = {"attributes":{"POSITION":accessor(xyz,"VEC3",True),"NORMAL":accessor(normals,"VEC3")},
                "indices":accessor(tris,"SCALAR"),"material":old["material"]}
        node["mesh"] = len(doc["meshes"])
        doc["meshes"].append({"name":node["name"]+" clearance trial","primitives":[prim]})
    doc["buffers"][0]["byteLength"] = len(body)
    doc["asset"]["extras"].update(radial_clearance_mm=clearance,rigid_groups="bonded unions",
                                  scope="running clearance trial, no fabrication certification")
    header = json.dumps(doc,separators=(",",":"),ensure_ascii=False,allow_nan=False).encode("utf-8")
    header += b" "*(-len(header)%4)
    path.write_bytes(struct.pack("<4sIII4s",b"glTF",2,28+len(header)+len(body),len(header),b"JSON")
                     +header+struct.pack("<I4s",len(body),b"BIN\0")+body)


def main(source,output,clearance):
    require(source.resolve()!=output.resolve(),"Input and output must be separate")
    scene = Assembly(source)
    parts,operations = machine(scene,clearance)
    save(scene,parts,output,clearance)
    check = Assembly(output)
    require(check.body.startswith(scene.body),"Source buffers changed")
    for i in scene.solids:
        require(np.array_equal(scene.transforms[i],check.transforms[i]),f"Motion changed at {i}")
    report = {"input":source.name,"output":output.name,"radial_clearance_mm":clearance,
              "output_sha256":hashlib.sha256(output.read_bytes()).hexdigest(),
              "changed_nodes":sorted(parts),"operations":operations}
    output.with_suffix(".json").write_text(json.dumps(report,indent=2),encoding="utf-8")
    print("Machined",len(parts),"solids,",len(operations),"operations. Node motion unchanged.")


if __name__=="__main__":
    main(Path(sys.argv[1]),Path(sys.argv[2]),float(sys.argv[3]))
