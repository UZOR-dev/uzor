"""Render the chosen cameras from the open stage without opening a desktop window."""
import bpy
from pathlib import Path
import sys

out, samples, *cameras = sys.argv[sys.argv.index("--")+1:]
scene = bpy.context.scene
scene.cycles.samples = int(samples)
if int(samples) < 5:
    scene.render.resolution_percentage = 67
prefs = bpy.context.preferences.addons["cycles"].preferences
try:
    prefs.compute_device_type = "OPTIX"
    prefs.get_devices()
    for dev in prefs.devices:
        dev.use = dev.type=="OPTIX"
    if any(d.use for d in prefs.devices):
        scene.cycles.device = "GPU"
except (TypeError, RuntimeError):
    print("Using Cycles CPU")
print("Render device",scene.cycles.device)
if "no-tree" in cameras:
    scene.objects["UzorCanopy"].visible_shadow = False
for name in (c for c in cameras if c != "no-tree"):
    scene.camera = scene.objects[name]
    scene.render.filepath = str(Path(out)/(name+".png"))
    bpy.ops.render.render(write_still=True)
