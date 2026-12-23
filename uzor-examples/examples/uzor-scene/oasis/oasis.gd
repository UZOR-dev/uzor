extends Node3D
# Editable Godot host for the generated GLBs. No desktop cursor or input injection.
@onready var actor: CharacterBody3D = $Traveller
@onready var view: Array[Camera3D] = [$Profile, $Chase, $Saddle]
@onready var layout: Dictionary = JSON.parse_string(FileAccess.get_file_as_string("res://layout.json"))
var player: AnimationPlayer
var rig: Skeleton3D
var seals: Array[Node3D] = []
var mesh_nodes: Array[Node] = []
var textures := {}
var style := 3
var quality := 2
var mode := 0
var speed := 0.0
var spin := 0.063
var rise := 0.034
var distance := 6.26
var orbit := 0.0
var clock := 0.0
var paused := false
var auditing := false

func shore(p: Vector2) -> float:
    var center := Vector2(layout.pool[0],layout.pool[1])
    var radius := Vector2(layout.radius[0],layout.radius[1])
    return ((p-center)/radius).length()+0.042*sin(1.23*p.x+0.49*p.y)+0.02*cos(p.y*2.7)

func sand(p: Vector2) -> float:
    var edge := shore(p)
    var wave := 0.22*sin(0.44*p.x+0.28*p.y)+0.14*sin(0.74*p.y-0.24*p.x)
    return -0.26+0.88*clampf(edge-1.0,-0.45,0.31)+wave*clampf(2*(edge-1),0,1)*clampf((p.length()-1.6)*0.4,0,1)

func _ready() -> void:
    auditing = OS.get_cmdline_user_args().has("--verify")
    var animations := actor.find_children("*","AnimationPlayer",true,false)
    var skeletons := actor.find_children("*","Skeleton3D",true,false)
    if animations.is_empty() or skeletons.is_empty():
        push_error("Missing imported animation or skeleton")
        get_tree().quit(1)
        return
    player = animations[0]
    rig = skeletons[0]
    for clip in ["Rest","Pace"]:
        if not player.has_animation(clip):
            push_error("Missing clip "+clip+" in "+str(player.get_animation_list()))
            get_tree().quit(1)
            return
        player.get_animation(clip).loop_mode = Animation.LOOP_LINEAR
    player.play("Rest")
    var mount := BoneAttachment3D.new()
    rig.add_child(mount)
    mount.bone_name = "Lantern"
    var lamp := OmniLight3D.new()
    mount.add_child(lamp)
    lamp.position.y = -0.21
    lamp.omni_range = 1.18
    lamp.light_color = Color("ff913b")
    lamp.light_energy = 1.54
    for p in layout.obstacles:
        var obstacle := StaticBody3D.new()
        add_child(obstacle)
        obstacle.position = Vector3(p[0],1.7,p[1])
        var shape := CylinderShape3D.new()
        shape.height = 4.0
        shape.radius = p[2]
        var trunk := CollisionShape3D.new()
        trunk.shape = shape
        obstacle.add_child(trunk)
    for p in layout.trail:
        var gem := MeshInstance3D.new()
        add_child(gem)
        gem.position = Vector3(p[0],0.95,p[1])
        var stone := PrismMesh.new()
        stone.size = Vector3(0.3,0.64,0.24)
        gem.mesh = stone
        var mat := StandardMaterial3D.new()
        mat.albedo_color = Color("66ffee")
        mat.emission_enabled = true
        mat.emission = mat.albedo_color
        mat.emission_energy_multiplier = 3.2
        gem.material_override = mat
        seals.append(gem)
    mesh_nodes = $Landscape.find_children("*","MeshInstance3D",true,false)
    if $Landscape is MeshInstance3D: mesh_nodes.append($Landscape)
    mesh_nodes.append_array(actor.find_children("*","MeshInstance3D",true,false))
    finish()
    cameras()
    if auditing: verify()

func finish() -> void:
    var sky: ProceduralSkyMaterial = $World.environment.sky.sky_material
    sky.sky_top_color = Color(["146d9e","c83f54","14143e","156583"][style])
    sky.sky_horizon_color = Color(["ffd18c","ff9d49","784472","ffc17c"][style])
    $Sun.light_color = Color(["ffddb5","ffbf77","afa2ff","ffe4af"][style])
    $Sun.light_energy = [2.5,2.4,1.35,2.17][style]
    $Sun.shadow_enabled = quality != 0
    $World.environment.fog_light_color = sky.sky_horizon_color
    get_viewport().scaling_3d_scale = [0.48,0.78,1.0][quality]
    var contour := StandardMaterial3D.new()
    contour.cull_mode = BaseMaterial3D.CULL_FRONT
    contour.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
    contour.albedo_color = Color("301527")
    contour.grow = true
    contour.grow_amount = 0.0065
    $World.environment.ambient_light_color = Color("aaa4da" if style==3 else "f0b8c7")
    for mi in mesh_nodes:
        for i in mi.mesh.get_surface_count():
            var original = mi.mesh.surface_get_material(i)
            if not (original is StandardMaterial3D): continue
            var id: String = original.resource_name
            if not layout.colors.has(id): continue
            var mat: StandardMaterial3D = original.duplicate()
            mat.albedo_color = Color(layout.colors[id][style])
            if mat.emission_enabled: mat.emission = mat.albedo_color
            var layer := ""
            if id in ["Fur","Down","Mane"]: layer = "Fur"
            if id in ["Hood","Robe","Pants","Lining"]: layer = "Robe"
            if id in ["Carpet","Scarf"]: layer = "Carpet"
            if id == "Sand": layer = "Sand"
            if layer != "":
                var file := "res://"+layer+str(quality)+".png"
                if not textures.has(file): textures[file] = load(file)
                mat.albedo_texture = textures[file]
            mat.texture_filter = BaseMaterial3D.TEXTURE_FILTER_NEAREST if quality == 0 else BaseMaterial3D.TEXTURE_FILTER_LINEAR_WITH_MIPMAPS
            mat.diffuse_mode = BaseMaterial3D.DIFFUSE_TOON if style in [1,3] else BaseMaterial3D.DIFFUSE_BURLEY
            if style == 3 and actor.is_ancestor_of(mi) and id not in ["Flame","Dark","Eyes","Ember"]:
                mat.next_pass = contour
                mat.rim_enabled = true
                mat.rim = 0.42
                mat.rim_tint = 0.75
                mat.specular_mode = BaseMaterial3D.SPECULAR_TOON
            mi.set_surface_override_material(i,mat)
    hint()

func hint() -> void:
    var count := 0
    for gem in seals:
        if not gem.visible: count += 1
    $HUD/Hint.text = ("Привал     ·     Esc" if paused else "✦  %s / 6     ·     WASD   Шаг     Shift   Бег     C   Камера     1–4   Стиль     Q   Качество     H   Кадр" % count)

func clear_boom(boom: Vector2, margin: float) -> float:
    var span := boom.length()
    var best := 0.0
    var cost := INF
    var pos := Vector2(actor.position.x,actor.position.z)
    var axis := boom.normalized()
    for i in range(-54,55):
        var angle := i*0.024
        var score := angle*angle+0.9*(angle-orbit)*(angle-orbit)
        if score >= cost: continue
        var direction := axis.rotated(-angle)
        for obstacle in layout.obstacles:
            var delta := Vector2(obstacle[0],obstacle[1])-pos
            var d := clampf(delta.dot(direction),0.0,span)
            var width := float(obstacle[2])+0.12+margin*(1.0-d/span)
            var miss := maxf(0.0,width-(delta-direction*d).length())
            score += 18.0*miss*miss
        if score < cost:
            best = angle
            cost = score
    return best

func cameras(dt := 0.0) -> void:
    var cam := view[mode]
    var center := actor.position+Vector3.UP*1.52
    var forward := actor.basis.x
    var rot := actor.rotation.y+spin
    if mode == 0:
        center += forward*0.37
        cam.position = center+Vector3(0,rise*distance,distance).rotated(Vector3.UP,rot)
    elif mode == 1:
        cam.position = center+Vector3(-distance,1.2+rise*distance,0).rotated(Vector3.UP,rot)
        center += forward*0.8
    else:
        cam.position = actor.position+actor.basis*Vector3(0.55,2.78,0.02)
        center = cam.position+Vector3(1,rise-0.18,0).rotated(Vector3.UP,rot)
    if mode != 2:
        var d := cam.position-actor.position
        var best := clear_boom(Vector2(d.x,d.z),1.24 if mode==0 else 0.62)
        orbit = move_toward(orbit,best,dt*3.1) if dt>0 else best
        cam.position = actor.position+d.rotated(Vector3.UP,orbit)
    cam.look_at(center)
    cam.current = true

func _unhandled_input(event: InputEvent) -> void:
    if auditing: return
    if event is InputEventKey and event.pressed and not event.echo:
        match event.physical_keycode:
            KEY_C:
                mode = (mode+1)%3
                orbit = 0.0
                spin = [0.063,0.23,0.0][mode]
                rise = [0.034,0.09,0.0][mode]
            KEY_1,KEY_2,KEY_3,KEY_4:
                style = event.physical_keycode-KEY_1
                finish()
            KEY_Q:
                quality = (quality+1)%3
                finish()
            KEY_H:
                $HUD.visible = not $HUD.visible
                for gem in seals:
                    gem.layers = 1 if $HUD.visible else 0
            KEY_ESCAPE:
                paused = not paused
                player.speed_scale = 0.0 if paused else 1.0
                hint()
    if event is InputEventMouseMotion and event.button_mask & MOUSE_BUTTON_MASK_LEFT:
        spin -= event.relative.x*0.008
        rise = clampf(rise+event.relative.y*0.004,-0.12,0.66)
    if event is InputEventMouseButton and event.pressed:
        if event.button_index == MOUSE_BUTTON_WHEEL_UP: distance = maxf(2.94,distance-0.45)
        if event.button_index == MOUSE_BUTTON_WHEEL_DOWN: distance = minf(11,distance+0.45)

func _physics_process(dt: float) -> void:
    if auditing or paused or not player: return
    clock += dt
    var turn := int(Input.is_physical_key_pressed(KEY_A))-int(Input.is_physical_key_pressed(KEY_D))
    var walk := int(Input.is_physical_key_pressed(KEY_W))-int(Input.is_physical_key_pressed(KEY_S))
    var target := walk*(3.65 if Input.is_key_pressed(KEY_SHIFT) else 1.86)
    speed = move_toward(speed,target,4.8*dt)
    actor.rotation.y += turn*1.52*dt
    actor.velocity = actor.basis.x*speed
    var old := actor.position
    actor.move_and_slide()
    var q := Vector2(actor.position.x,actor.position.z)
    if absf(q.x)>18 or q.y< -19.75 or q.y>13 or shore(q)<1.02:
        actor.position = old
        speed = 0
    elif actor.get_slide_collision_count()>0 and actor.position.distance_to(old)<0.0001:
        speed = 0
    else:
        actor.position.y = sand(q)
    var clip := "Rest" if absf(speed)<0.08 else "Pace"
    if player.current_animation != clip: player.play(clip,0.16)
    player.speed_scale = 1.0 if clip=="Rest" else speed/1.93125
    for gem in seals:
        gem.position.y = 0.95+0.15*sin(2*clock+gem.position.x)
        gem.rotation.y += 1.7*dt
        if gem.visible and actor.position.distance_to(gem.position-Vector3.UP)<1.38:
            gem.hide()
            hint()
    cameras(dt)

func verify() -> void:
    var checks := rig.get_bone_count() == int(layout.joints) and rig.find_bone("Lantern")>=0 and not textures.is_empty()
    var moving := false
    for i in 4:
        mode = i%3
        style = i
        quality = i%3
        finish()
        cameras()
        checks = checks and view[mode].current and view[mode].transform.is_finite()
    var crown := rig.find_bone("Crown")
    if crown >= 0:
        player.seek(0,true)
        var at := rig.get_bone_global_pose(crown)
        player.seek(1.52,true)
        moving = at.origin.distance_to(rig.get_bone_global_pose(crown).origin)>0.002
    print("OASIS ",JSON.stringify({"joints":rig.get_bone_count(),"materials":textures.size(),"clips":player.get_animation_list(),"movement":moving,"obstacles":layout.obstacles.size(),"ok":checks and moving}))
    get_tree().quit(0 if checks and moving else 1)
