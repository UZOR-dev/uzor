"""Publish the currently open Blender stage. Return moved gameplay anchors to Uzor."""
import bpy
import json
import sys
from pathlib import Path

target = Path(sys.argv[sys.argv.index("--")+1]).resolve()
level = json.loads(bpy.context.scene["uzor_level"])
course = level["course"]
objects = bpy.context.scene.objects


def xz(name):
    x,y,_ = objects[name].matrix_world.translation
    return [round(x,6), round(-y,6)]


course["spawn"] = xz("Keeper")
course["exit"] = xz("Beacon")
for name, prefix in [("pickups","Prism"), ("hazards","Urchin")]:
    for j in range(len(course[name])):
        course[name][j] = xz(prefix+str(j))
        if prefix == "Prism":
            base = objects["Socket"+str(j)]
            base.location.xy = objects[prefix+str(j)].matrix_world.translation.xy
level["tree"]["root"] = xz("UzorCanopy")
sun = objects["Sundial"].matrix_world
ray = -sun.col[2].xyz
if ray.z >= -.0001:
    raise ValueError("Sundial must face down")
level["light"]["slope"] = [round(ray.x/-ray.z,5),round(ray.y/ray.z,5)]
bpy.context.view_layer.update()
bpy.ops.object.select_all(action="DESELECT")
for obj in objects:
    if obj.type in {"MESH","EMPTY"}:
        obj.select_set(True)
if (target/"Island.glb").exists():
    raise FileExistsError(target/"Island.glb")
bpy.ops.export_scene.gltf(filepath=str(target/"Island.glb"),export_format='GLB',use_selection=True,
                          export_yup=True,export_extras=True,export_animations=False,
                          export_apply=True,export_cameras=False,export_lights=False)
(target/"level.json").write_text(json.dumps(level,indent=2)+"\n",encoding="utf-8")
(target/"geometry.json").write_text(json.dumps({
    "meshes": {o.name:len(o.data.polygons) for o in objects if o.type=="MESH"},
    "world": {o.name:[list(row) for row in o.matrix_world] for o in objects if o.type=="MESH"},
    "blender":bpy.app.version_string,
    "sun_ray":list(ray),
},indent=2)+"\n",encoding="utf-8")
