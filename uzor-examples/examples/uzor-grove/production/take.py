"""Apply a Rust-sampled take to editable Blender objects and render it offscreen."""
import bpy
import json
import sys
from pathlib import Path
from mathutils import Vector

root = Path(sys.argv[sys.argv.index("--")+1])
plan = json.loads((root/"animation.json").read_bytes())
scene = bpy.context.scene
objects = scene.objects
scene.camera = objects["Trail"]
scene.camera.data.lens = 39
scene.frame_start, scene.frame_end = 1, len(plan["frames"])
scene.render.fps = plan["fps"]
scene.render.resolution_x, scene.render.resolution_y = 960, 540
scene.render.resolution_percentage = 100
scene.render.use_persistent_data = True
scene.render.image_settings.file_format = "PNG"
scene.render.filepath = str(root/"pictures"/"####")
scene.render.engine = "CYCLES"
scene.cycles.samples = 5
scene.cycles.use_denoising = True
prefs = bpy.context.preferences.addons["cycles"].preferences
try:
    prefs.compute_device_type = "OPTIX"
    prefs.get_devices()
    for dev in prefs.devices:
        dev.use = dev.type == "OPTIX"
    if any(d.use for d in prefs.devices):
        scene.cycles.device = "GPU"
except (TypeError, RuntimeError):
    print("Using Cycles CPU")


def key(obj, prop, value):
    setattr(obj, prop, value)
    obj.keyframe_insert(data_path=prop, frame=frame)


for frame, f in enumerate(plan["frames"], 1):
    for name in ["Keeper","Boot0","Boot1","Scarf","Trail"]:
        objects[name].rotation_mode = "XYZ"
    key(objects["Keeper"],"location",f["root"])
    key(objects["Keeper"],"rotation_euler",(0,0,f["yaw"]))
    for i, sign in enumerate((1,-1)):
        key(objects["Boot%d"%i],"rotation_euler",(sign*f["step"],0,0))
    key(objects["Scarf"],"rotation_euler",f["scarf"])
    for i, (hidden, height, yaw) in enumerate(f["gems"]):
        gem = objects["Prism%d"%i]
        gem.rotation_mode = "XYZ"
        key(gem,"hide_render",hidden)
        key(gem,"hide_viewport",hidden)
        key(gem,"location",(*gem.location.xy,height))
        key(gem,"rotation_euler",(-.52,0,yaw))
    key(scene.camera,"location",f["eye"])
    key(scene.camera,"rotation_euler",(Vector(f["aim"])-Vector(f["eye"])).to_track_quat("-Z","Y").to_euler())

scene.frame_set(1)
bpy.ops.wm.save_as_mainfile(filepath=str(root/"Motion.blend"))
bpy.ops.render.render(animation=True)
