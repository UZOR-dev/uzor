"""Blender API adapter for a Rust-generated scene. No modelling or game logic."""
import bpy
import json
import sys
from pathlib import Path
from mathutils import Vector as V

source, output = (Path(s).resolve() for s in sys.argv[sys.argv.index("--") + 1:])
level = json.loads((source / "level.json").read_bytes())
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.unit_settings.system = "METRIC"
bpy.ops.import_scene.gltf(filepath=str(source/"Island.glb"), merge_vertices=True)
scene.objects["UzorCanopy"].visible_shadow = level["light"]["opacity"] > 0
for obj in scene.objects:
    obj.rotation_mode = "XYZ"


def ground(pair, h=0):
    return V((pair[0], -pair[1], h))


def camera(name, eye, aim, lens, ortho=0):
    data = bpy.data.cameras.new(name)
    data.lens = lens
    if ortho:
        data.type = "ORTHO"
        data.ortho_scale = ortho
    item = bpy.data.objects.new(name, data)
    scene.collection.objects.link(item)
    item.location = eye
    item.rotation_euler = (V(aim)-V(eye)).to_track_quat("-Z","Y").to_euler()
    return item


def lighting():
    world = bpy.data.worlds.new("Sea mist")
    scene.world = world
    sky = world.node_tree.nodes["Background"]
    sky.inputs["Color"].default_value = (.61,.76,1,1)
    sky.inputs["Strength"].default_value = .46
    sun = bpy.data.lights.new("Sundial", type="SUN")
    sun.energy = 9.5
    sun.color = (1,.805,.57)
    sun.angle = .009 + level["light"]["softness"]*.075
    key = bpy.data.objects.new("Sundial",sun)
    scene.collection.objects.link(key)
    key.location = (11,-4,8)
    key.rotation_euler = ground(level["light"]["slope"],-1).to_track_quat("-Z","Y").to_euler()
    rim = bpy.data.lights.new("Sky softbox",type="AREA")
    rim.energy, rim.shape, rim.size, rim.color = 490, "DISK", 11, (.61,.78,1)
    obj = bpy.data.objects.new("Sky softbox",rim)
    scene.collection.objects.link(obj)
    obj.location = (-3,6,9)
    obj.rotation_euler = (-obj.location).to_track_quat("-Z","Y").to_euler()
    scene.camera = camera("Wide",(0,-13.7,12.9),(0,0,.06),37)
    camera("Plan",(0,0,22),(0,0,0),35,18.0)
    camera("Trail",(-5.4,-5.7,3.8),(-4.64,.18,.51),41)
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 12
    scene.cycles.use_denoising = True
    scene.cycles.max_bounces = 3
    scene.render.resolution_x = 1440
    scene.render.resolution_y = 810
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    scene.view_settings.view_transform = "AgX"
    scene.view_settings.look = "AgX - Medium High Contrast"
    for screen in bpy.data.screens:
        for area in screen.areas:
            if area.type == "VIEW_3D":
                space = area.spaces.active
                space.shading.color_type = "MATERIAL"
                space.region_3d.view_perspective = "CAMERA"
                space.overlay.show_overlays = False


lighting()
scene["uzor_level"] = json.dumps(level, separators=(",",":"))
bpy.ops.object.select_all(action="DESELECT")
bpy.context.view_layer.objects.active = bpy.data.objects["Keeper"]
bpy.ops.wm.save_as_mainfile(filepath=str(output/"Lagoon.blend"),check_existing=True)
