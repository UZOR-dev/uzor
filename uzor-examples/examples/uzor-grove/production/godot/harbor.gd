extends Node3D

# Distances in metres. Blender Z-up is converted to Y-up by glTF.
@onready var player: CharacterBody3D = $Driver
@onready var camera: Camera3D = $Camera
@onready var sun: DirectionalLight3D = $Sun
@onready var hud: Control = $Interface/HUD
var keeper: Node3D
var boots: Array[Node3D] = []
var scarf: Node3D
var canopy: MeshInstance3D
var prisms: Array[Node3D] = []
var hazards: Array[Node3D] = []
var gate: Node3D
var level: Dictionary
var course: Dictionary
var collected: Array[bool] = []
var wall: Array[Dictionary] = []
var commands: Array = []
var recorded: Array = []
var events: Array = []
var touches: Array = []
var report := ""
var take_file := "res://route.json"
var tick := 0
var cursor := 0
var remaining := 0
var camera_id := 0
var running := false
var playing_take := false
var jump_edge := false
var last_jump := false
var last_wall := false
var outcome := "ready"
var notice := ""
var show_tree_shadow := true
var start: Vector3
var walk_phase := 0.0


func read_json(path: String):
    return JSON.parse_string(FileAccess.get_file_as_string(path))


func object_named(label: String) -> Node3D:
    var node := $Island.find_child(label, true, false) as Node3D
    assert(node != null, "Missing Blender node " + label)
    return node


func flat(p: Array) -> Vector3:
    return Vector3(p[0],0,p[1])


func _ready() -> void:
    level = read_json("res://level.json")
    course = level.course
    keeper = object_named("Keeper")
    start = keeper.global_position
    start.y = 0
    gate = object_named("Beacon")
    canopy = object_named("UzorCanopy")
    boots.assign([object_named("Boot0"), object_named("Boot1")])
    scarf = object_named("Scarf")
    for i in course.pickups.size():
        prisms.append(object_named("Prism%d" % i))
        collected.append(false)
    for i in course.hazards.size():
        hazards.append(object_named("Urchin%d" % i))
    var shape := SphereShape3D.new()
    shape.radius = course.radius
    var collision := CollisionShape3D.new()
    collision.shape = shape
    player.add_child(collision)
    build_fence()
    var ray := flat(level.light.slope) + Vector3.DOWN
    sun.look_at(ray, Vector3.FORWARD if ray.cross(Vector3.UP).length() < 0.001 else Vector3.UP)
    sun.light_angular_distance = 0.5 + float(level.light.softness)*4.0
    show_tree_shadow = level.light.opacity > 0
    light_tree()
    hud.draw.connect(paint)
    var auto := false
    for arg in OS.get_cmdline_user_args():
        if arg.begins_with("--result="):
            report = arg.trim_prefix("--result=")
        if arg.begins_with("--take="):
            take_file = arg.trim_prefix("--take=")
            auto = true
        if arg == "--autoplay":
            auto = true
        if arg == "--no-canopy":
            show_tree_shadow = false
            light_tree()
    reset_run(auto)
    print("UZOR_HARBOR ",Engine.get_version_info().string," ",
          ProjectSettings.get_setting("physics/3d/physics_engine")," ",
          $Island.find_children("*","MeshInstance3D",true,false).size()," meshes")


func light_tree() -> void:
    canopy.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_ON if show_tree_shadow else GeometryInstance3D.SHADOW_CASTING_SETTING_OFF


func build_fence() -> void:
    if course.wall == null:
        return
    var points: Array = course.wall.points
    for i in range(1,points.size()):
        var a := flat(points[i-1])
        var b := flat(points[i])
        var axis := (b-a).normalized()
        var normal := Vector3(-axis.z,0,axis.x)
        if not course.wall.block_left:
            normal *= -1
        var body := StaticBody3D.new()
        var box := BoxShape3D.new()
        box.size = Vector3(a.distance_to(b),3,.012)
        var shape := CollisionShape3D.new()
        shape.shape = box
        body.add_child(shape)
        body.position = (a+b)*.5 + Vector3.UP*1.35 - normal*.006
        body.rotation.y = -atan2(axis.z,axis.x)
        add_child(body)
        wall.append({"body":body,"origin":a,"normal":normal,"bypass":false})


func reset_run(replay: bool) -> void:
    tick = 0
    player.position = start + Vector3.UP*float(course.radius)
    player.velocity = Vector3.ZERO
    keeper.position = start
    keeper.rotation.y = .64
    last_jump = false
    jump_edge = false
    last_wall = false
    walk_phase = 0
    notice = ""
    recorded.clear()
    events.clear()
    touches.clear()
    for i in prisms.size():
        collected[i] = false
        prisms[i].visible = true
    cursor = 0
    remaining = 0
    playing_take = replay
    running = replay
    outcome = "playing" if replay else "ready"
    if replay:
        commands = read_json(take_file)
        if commands.is_empty():
            finish("empty")
            return
    update_pose(0.0)
    hud.queue_redraw()


func _unhandled_key_input(event: InputEvent) -> void:
    if not event is InputEventKey or not event.pressed or event.echo:
        return
    match event.physical_keycode:
        KEY_V:
            camera_id = (camera_id+1)%3
            frame_camera()
        KEY_T:
            show_tree_shadow = not show_tree_shadow
            light_tree()
        KEY_R:
            reset_run(false)
        KEY_F:
            reset_run(true)
        KEY_H:
            hud.visible = not hud.visible
        KEY_O:
            save_inputs()
        KEY_P, KEY_ESCAPE:
            if outcome == "playing":
                running = not running
        KEY_W,KEY_A,KEY_S,KEY_D,KEY_LEFT,KEY_RIGHT,KEY_UP,KEY_DOWN,KEY_SPACE,KEY_ENTER:
            if outcome != "playing":
                reset_run(false)
                outcome = "playing"
                running = true
            if event.physical_keycode == KEY_SPACE and running:
                jump_edge = true
    hud.queue_redraw()


func save_inputs() -> void:
    if recorded.is_empty():
        return
    var folder := ProjectSettings.globalize_path("res://").path_join("../takes").simplify_path()
    DirAccess.make_dir_recursive_absolute(folder)
    var name := "take-%d.json" % Time.get_unix_time_from_system()
    var path := folder.path_join(name)
    if FileAccess.file_exists(path):
        return
    var file := FileAccess.open(path,FileAccess.WRITE)
    if file:
        file.store_string(JSON.stringify(recorded,"  "))
        file.close()
        notice = "Запись   /   " + name


func down(a: Key, b: Key) -> int:
    return int(Input.is_physical_key_pressed(a) or Input.is_physical_key_pressed(b))


func next_control() -> Dictionary:
    if playing_take:
        if remaining == 0:
            if cursor == commands.size():
                return {}
            remaining = int(commands[cursor].ticks)
            cursor += 1
        remaining -= 1
        var sample: Dictionary = commands[cursor-1].input
        return {"x":int(sample.x),"z":int(sample.z),"jump":sample.get("jump",false)}
    var control := {"x":down(KEY_D,KEY_RIGHT)-down(KEY_A,KEY_LEFT),
                    "z":down(KEY_S,KEY_DOWN)-down(KEY_W,KEY_UP),
                    "jump":jump_edge or Input.is_physical_key_pressed(KEY_SPACE)}
    jump_edge = false
    return control


func _physics_process(delta: float) -> void:
    if not running:
        return
    var control := next_control()
    if control.is_empty():
        finish("playing")
        return
    if recorded.is_empty() or recorded.back().input != control:
        recorded.append({"ticks":1,"input":control})
    else:
        recorded.back().ticks += 1
    tick += 1
    var direction := Vector3(control.x,0,control.z).normalized()
    var speed: float = course.speed
    var radius: float = course.radius
    # Jolt can leave a small separation at a simultaneous floor and wall hit.
    # Trust the floor contact even when its safe margin exceeds the resting gap.
    var grounded := player.is_on_floor() or player.position.y <= radius+.001
    if grounded and control.jump and not last_jump:
        player.velocity.y = 4.5
        events.append([tick,"jump",0])
    last_jump = control.jump
    player.velocity.x = direction.x * speed
    player.velocity.z = direction.z * speed
    player.velocity.y -= delta*9.81
    for edge in wall:
        var signed_distance: float = (player.position-edge.origin).dot(edge.normal)
        var bypass := signed_distance < 0 or (bool(edge.bypass) and signed_distance < radius)
        if bypass != edge.bypass:
            if bypass:
                player.add_collision_exception_with(edge.body)
            else:
                player.remove_collision_exception_with(edge.body)
            edge.bypass = bypass
    player.move_and_slide()
    player.position.x = clampf(player.position.x,radius-7,7-radius)
    player.position.z = clampf(player.position.z,radius-4,4-radius)
    var height := maxf(0,player.position.y-radius)
    if not grounded and (player.is_on_floor() or height <= .001):
        events.append([tick,"land",0])
    var touching := player.is_on_wall()
    if touching != last_wall:
        touches.append([tick,touching])
    last_wall = touching
    if not direction.is_zero_approx():
        keeper.rotation.y = lerp_angle(keeper.rotation.y,atan2(direction.x,direction.z),.22)
        walk_phase += delta*17
    update_pose(0.0 if direction.is_zero_approx() else 1.0)
    if height < .38:
        for i in hazards.size():
            if distance_xz(hazards[i]) <= radius+.3:
                events.append([tick,"hit",i])
                finish("hit")
                return
    for i in prisms.size():
        if not collected[i] and distance_xz(prisms[i]) <= radius+.35:
            collected[i] = true
            prisms[i].visible = false
            events.append([tick,"pickup",i])
    if not collected.has(false) and distance_xz(gate) <= radius+.45:
        events.append([tick,"exit",0])
        finish("won")
    elif tick >= course.limit:
        events.append([tick,"timeout",0])
        finish("timeout")
    hud.queue_redraw()


func distance_xz(node: Node3D) -> float:
    var delta := node.global_position-player.global_position
    return Vector2(delta.x,delta.z).length()


func update_pose(stride: float) -> void:
    var t := tick / 120.0
    keeper.global_position = player.global_position-Vector3.UP*float(course.radius)
    keeper.position.y += stride*.041*absf(sin(walk_phase))
    for j in 2:
        boots[j].rotation.x = (.54 if j==0 else -.54) * sin(walk_phase)*stride
    scarf.rotation.x = -.3*stride + sin(t*11)*.19
    scarf.rotation.y = sin(t*7)*.15
    for i in prisms.size():
        prisms[i].position.y = .685+.08*sin(t*4+i)
        prisms[i].rotation.y = .6*sin(t*2.7+i)
    frame_camera()


func frame_camera() -> void:
    var aim := Vector3.ZERO
    camera.projection = Camera3D.PROJECTION_PERSPECTIVE
    if camera_id == 0:
        camera.position = Vector3(0,12.9,13.7)
        camera.fov = 30.6
    elif camera_id == 1:
        aim = Vector3(player.position.x*.89,.41,player.position.z*.88)
        camera.position = aim+Vector3(-.72,6.43,6.7)
        camera.fov = 35
    else:
        camera.projection = Camera3D.PROJECTION_ORTHOGONAL
        camera.size = 10.1
        camera.position = Vector3(0,21,.001)
    camera.look_at(aim,Vector3.UP)


func finish(kind: String) -> void:
    outcome = kind
    running = false
    playing_take = false
    hud.queue_redraw()
    if not report.is_empty():
        var pos := player.global_position
        var result := {"tick":tick,"outcome":kind,"events":events,"touches":touches,
                       "position":[pos.x,pos.z],"height":maxf(pos.y-float(course.radius),0),
                       "collected":collected,"inputs":recorded,"shadow":show_tree_shadow}
        var handle := FileAccess.open(report,FileAccess.WRITE)
        if handle == null:
            get_tree().quit(2)
            return
        handle.store_string(JSON.stringify(result,"  "))
        handle.close()
        print("UZOR_RESULT ",kind," @ ",tick)
        get_tree().quit()


func caption(text: String, p: Vector2, width: float, color: Color, size: int) -> void:
    hud.draw_string(ThemeDB.fallback_font,p,text,HORIZONTAL_ALIGNMENT_CENTER,width,size,color)


func plate(rect: Rect2) -> void:
    var style := StyleBoxFlat.new()
    style.bg_color = Color("101e34ed")
    style.border_color = Color("edbd68")
    style.set_border_width_all(2)
    style.set_corner_radius_all(13)
    style.shadow_color = Color("15162e42")
    style.shadow_size = 8
    hud.draw_style_box(style,rect)


func paint() -> void:
    var w := hud.size.x
    var h := hud.size.y
    var gold := Color("ffcd68")
    var pale := Color("fff3db")
    plate(Rect2(24,22,282,62))
    caption("МАЯКИ   ОТЛИВА",Vector2(24,61),282,pale,24)
    plate(Rect2(w-310,22,286,62))
    caption("%.1f с" % ((course.limit-tick)/120.0),Vector2(w-151,62),117,pale,25)
    caption("◆   %d  /  %d" % [collected.count(true),prisms.size()],Vector2(w-296,62),142,gold,25)
    if not running:
        var msg: String = {"hit":"Риф!  Нажмите R","timeout":"Время вышло   ·   R","won":"Маяк зажжён!   ·   R",
                    "ready":"Соберите кристаллы и доберитесь до ворот"}.get(outcome,"Пауза   ·   P")
        if not notice.is_empty():
            msg = notice
        plate(Rect2(w/2-311,h-132,622,56))
        caption(msg,Vector2(w/2-311,h-95),622,pale,23)
    plate(Rect2(w/2-488,h-61,976,42))
    caption("WASD   Ход     Пробел   Прыжок     V   Камера     T   Тень     P   Пауза     R   Заново     F   Повтор     O   Запись",Vector2(w/2-487,h-33),974,pale,17)
