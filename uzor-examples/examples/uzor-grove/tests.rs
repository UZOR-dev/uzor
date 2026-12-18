use super::*;
use assets::Level;
use ground::View;
use uzor::input::{KeyCode,ModifierKeys,MouseButton};
use uzor_framework::{HeadlessHost,InputEvent,KeyState,Point,PointerInput};
use uzor_simulation::{
    contact::P, game::{Control,Game,Outcome}, mesh, raster::Shadow, texture::tile,
};
use world::{Edit,Param,Tool,World};

fn world() -> World { World::new(Level::example()).unwrap() }

#[test]
fn freehand_builds_a_textured_volume_and_two_distinct_sprite_views() {
    let mut w = world();
    let a = &w.assets;
    let (lo,hi) = a.mesh.bounds();
    assert!(lo.z < -0.5 && hi.z > 0.5 && hi.y > 4.);
    assert!(a.mesh.triangles().all(|face| {
        let [v,b,c] = face;
        (b.position-v.position).cross(c.position-v.position).dot(v.normal) > 0.
            && v.uv.iter().all(|&u| (0.0..=1.).contains(&u))
    }));
    assert_ne!(a.front,a.angled);
    assert!(a.front.pixels.chunks_exact(4).any(|p| p[3]==0));
    assert!(a.front.pixels.chunks_exact(4).any(|p| p[3]==255));
    assert_eq!(a.mesh,w.level.tree.build().unwrap());
    assert_eq!(tile(43,0.,0.6,8),tile(43,1.,0.6,8));
    let old = a.shadow.clone();
    w.edit(Edit::Ink(Tool::Crown,vec![P(-1.,3.),P(0.,5.),P(1.,3.),P(0.,2.8)])).unwrap();
    assert_ne!(w.assets.shadow.alpha,old.alpha);
    assert!(mesh::clearance(P(0.,3.2),&w.level.tree.crown)>0.);
    let mid = w.assets.front.clone();
    w.edit(Edit::Ink(Tool::Trunk,vec![P(0.,0.),P(1.25,1.8),P(0.,3.)])).unwrap();
    assert_ne!(w.assets.front,mid);
    w.edit(Edit::Undo).unwrap();
    w.edit(Edit::Undo).unwrap();
    assert_eq!(old,w.assets.shadow);
}

#[test]
fn projection_checks_every_vertex_even_outside_the_two_cameras() {
    let mut w = world();
    let a = &w.assets;
    for v in &a.mesh.vertices {
        let p = w.level.tree.root+P(v.position.x as f64,v.position.z as f64);
        for view in [View::Top, View::Perspective] {
            assert!(view.project(p,v.position.y as f64).0 >= 600.);
        }
    }
    let mask = &a.shadow;
    assert!((0.02..0.85).contains(&mask.coverage()));
    let k = mask.alpha.iter().position(|&q|q>140).unwrap();
    let p = P((k%mask.width) as f64/40.-7.+0.0125,(k/mask.width) as f64/40.-4.+0.0125);
    for v in [View::Top,View::Perspective] {
        let q = v.ground(v.project(p,0.)).unwrap();
        assert!((q-p).len() < 0.00001);
        assert_eq!(mask.sample(p),mask.sample(q));
    }
    let dark = w.assets.views.clone();
    w.edit(Edit::Adjust(Param::Opacity,0.)).unwrap();
    assert_eq!(w.assets.shadow.coverage(),0.);
    for (a,b) in dark.iter().zip(&w.assets.views) {
        let diff = a.pixels.iter().zip(&b.pixels).filter(|(p,q)| p!=q).count();
        assert!(diff>2000);
    }
    w.edit(Edit::Undo).unwrap();
    assert_eq!(dark,w.assets.views);
    w.edit(Edit::Sun(P(1.,0.))).unwrap();
    assert_eq!(w.assets.shadow.coverage(),0.);
}

#[test]
fn projected_geometry_and_penumbra_respond_to_height_and_angle() {
    let mut level = Level::example();
    let mesh = level.tree.build().unwrap();
    let bake = |l: &Level| Shadow::bake(&mesh,l.tree.root,l.light,l.course.half_extent,24).unwrap();
    level.light.softness=0.;
    let clear = bake(&level);
    let alpha = (255.*level.light.opacity).round() as u8;
    assert!(clear.alpha.iter().all(|&x| x==0 || x==alpha));
    level.light.softness=0.28;
    let soft = bake(&level);
    assert!(soft.alpha.iter().any(|&x| x>0 && x<alpha));
    let point = mesh.vertices.last().unwrap().position;
    let spot = level.light.ground(level.tree.root,point);
    level.light.slope.1 += 0.5;
    let moved = level.light.ground(level.tree.root,point);
    assert!(((moved-spot).1-point.y as f64*0.5).abs()<1e-8);
    assert_ne!(soft,bake(&level));
    level.tree.height = 3.;
    let smaller = level.tree.build().unwrap();
    let low = Shadow::bake(&smaller,level.tree.root,level.light,level.course.half_extent,24).unwrap();
    assert_ne!(soft,low);
}

#[test]
fn course_is_winnable_and_has_distinct_failure_paths() {
    let mut l = Level::example();
    let route: Vec<Span> = serde_json::from_str(include_str!("route.json")).unwrap();
    let mut game = Game::new(&l.course).unwrap();
    game.run(&route).unwrap();
    assert_eq!(game.state().outcome,Outcome::Won,"{:?}",game.state());
    assert_eq!(game.state().events.iter().filter(|e|e.1=="jump").count(),1);
    assert_eq!(game.state().events.iter().filter(|e|e.1=="land").count(),1);
    let mut game = Game::new(&l.course).unwrap();
    game.run(&[Span {ticks:200,input:Control {x:1,..Default::default()}}]).unwrap();
    assert_eq!(game.state().outcome,Outcome::Hit);
    l.course.limit = 120;
    let mut game = Game::new(&l.course).unwrap();
    game.run(&[Span {ticks:120,input:Control::default()}]).unwrap();
    assert_eq!(game.state().outcome,Outcome::Timeout);
}

#[test]
fn shadow_edit_preserves_contact_history_and_live_pose() {
    let mut w = world();
    let commands = json!([{"ticks":48,"input":{"x":0,"z":1}},
                          {"ticks":180,"input":{"x":1,"z":0}}]);
    tools::command(&mut w,&json!({"revision":0,"id":"drive","value":commands})).unwrap();
    let before = json!(w.game.state());
    assert_eq!(w.game.state().contacts.iter().filter(|e|e.start).count(),1);
    w.edit(Edit::Adjust(Param::Offset,2.)).unwrap();
    w.edit(Edit::Adjust(Param::Height,5.)).unwrap();
    w.edit(Edit::Point(Tool::Aim,P(4.,-1.))).unwrap();
    assert_eq!(before,json!(w.game.state()));
    assert_eq!(tools::plan(&w,&w.log).unwrap()["state"],before);
    w.seek(100).unwrap();
    w.play();
    w.advance(0);
    w.advance(2_000_000);
    assert_eq!(before,json!(w.game.state()));
}

#[test]
fn guards_reject_bad_world_edits_and_batches_without_partial_changes() {
    let mut w = world();
    let before = w.state();
    for cmd in [json!({"revision":12,"id":"undo"}),json!({"revision":0,"tick":1,"id":"height","value":5}),
        json!({"revision":0,"id":"crown","value":[[0,0],[1,1]]}),
        json!({"revision":0,"id":"drive","value":[{"ticks":5,"input":{"x":1,"z":0}},
                                                  {"ticks":3,"input":{"x":8,"z":0}}]}),
        json!({"revision":0,"id":"height","value":-1})] {
        assert!(tools::command(&mut w,&cmd).is_err());
        assert_eq!(w.state(),before);
    }
    let mut l = w.level.clone();
    l.tree.root.0=1.;
    assert!(w.edit(Edit::New(l)).is_err());
    assert_eq!(w.state(),before);
    let route: Value = serde_json::from_str(include_str!("route.json")).unwrap();
    let result = tools::query(&w,"world-run",&json!({"inputs":route})).unwrap();
    assert_eq!(result["state"]["outcome"],"won");
    assert_eq!(w.state(),before);
}

#[test]
fn pointer_draws_a_tree_aims_from_perspective_and_plays() {
    let desk = Desk::new(world(),None);
    let original = desk.w.assets.shadow.clone();
    let (mut h,_) = HeadlessHost::new(desk,config());
    for _ in 0..6 {h.advance(0.02);}
    let win = h.snapshot().windows[0].id;
    let gesture = |h: &mut HeadlessHost<PageSpec,Desk>, points:&[(f64,f64)]| {
        let mods = ModifierKeys::default();
        let button = MouseButton::Left;
        for (i,&(x,y)) in points.iter().enumerate() {
            let pos = Point::new(x*0.85,y*0.85);
            h.input(win,InputEvent::Pointer(PointerInput::Moved {pos,mods}));
            h.advance(0.02);
            if i==0 {
                h.input(win,InputEvent::Pointer(PointerInput::Down {pos,button,mods}));
                h.advance(0.02);
            }
            if i+1==points.len() {
                h.input(win,InputEvent::Pointer(PointerInput::Up {pos,button,mods}));
                for _ in 0..3 { h.advance(0.02); }
            }
        }
    };
    gesture(&mut h,&[(1350.,290.),(1410.,190.),(1480.,220.),(1470.,300.),(1370.,310.)]);
    assert_ne!(original,h.runtime().app().w.assets.shadow);
    assert_eq!(h.runtime().app().w.history.len(),1);
    gesture(&mut h,&[(89.,640.)]);
    gesture(&mut h,&[(993.,345.)]);
    assert_eq!(h.runtime().app().w.history.len(),2);
    gesture(&mut h,&[(682.,37.)]);
    let press = |h: &mut HeadlessHost<PageSpec,Desk>, code, state| {
        h.input(win,InputEvent::Key(uzor_framework::KeyInput {
            code, state, mods:ModifierKeys::default(), text:None,
        }));
    };
    press(&mut h,KeyCode::D,KeyState::Down);
    for _ in 0..12 { h.advance(0.02); }
    assert!(h.runtime().app().w.game.state().position.0 > -5.9);
    press(&mut h,KeyCode::D,KeyState::Up);
    for _ in 0..3 { h.advance(0.02); }
    let stop = h.runtime().app().w.game.state().position;
    press(&mut h,KeyCode::Space,KeyState::Down);
    press(&mut h,KeyCode::Space,KeyState::Up);
    for _ in 0..8 { h.advance(0.02); }
    let s = h.runtime().app().w.game.state();
    assert_eq!(s.position,stop);
    assert!(s.height > 0.1);
    assert!(h.runtime().app().w.running);
    gesture(&mut h,&[(525.,42.)]);
    assert_eq!(h.runtime().app().game_view,Some(View::Perspective));
    press(&mut h,KeyCode::V,KeyState::Down);
    h.advance(0.02);
    assert_eq!(h.runtime().app().game_view,Some(View::Top));
    press(&mut h,KeyCode::Escape,KeyState::Down);
    h.advance(0.02);
    assert!(h.runtime().app().game_view.is_none());
    assert!(!h.runtime().app().w.running);
}

#[test]
fn lighting_variants_match_every_physics_tick_and_replay_boundary() {
    let mut w = world();
    let route: Vec<Span> = serde_json::from_str(include_str!("route.json")).unwrap();
    let runs = [route,vec![
        Span {ticks:48,input:Control {z:1,..Default::default()}},
        Span {ticks:180,input:Control {x:1,..Default::default()}},
    ]];
    let trace = |world: &World, spans:&[Span]| {
        let mut game = Game::new(&world.level.course).unwrap();
        let mut history = vec![];
        for span in spans {
            for _ in 0..span.ticks {
                game.step(span.input);
                history.push(json!(game.state()));
                if game.state().outcome != Outcome::Playing { return history; }
            }
        }
        history
    };
    for spans in runs {
        w.reset();
        let reference = trace(&w,&spans);
        w.edit(Edit::Adjust(Param::Opacity,0.)).unwrap();
        assert_eq!(reference,trace(&w,&spans));
        w.edit(Edit::Undo).unwrap();
        w.edit(Edit::Ink(Tool::Crown,vec![P(-1.6,3.),P(0.2,5.6),P(1.3,3.)])).unwrap();
        assert_eq!(reference,trace(&w,&spans));
        let command = json!({"revision":w.rev.get(),"id":"drive","value":spans});
        tools::command(&mut w,&command).unwrap();
        w.edit(Edit::Undo).unwrap();
        let end = json!(w.game.state());
        assert_eq!(reference.last(),Some(&end));
        for t in [0,47,48,60,99] {
            w.seek(t).unwrap();
            w.play();
            w.advance(0);
            w.advance(6_000_000);
            assert_eq!(json!(w.game.state()),end);
            assert!(!w.running && w.replay.is_none());
        }
    }
}

#[test]
fn bake_roundtrip_keeps_geometry_texture_light_and_game() {
    let w = world();
    let bytes = serde_json::to_vec(&w.level).unwrap();
    let roundtrip = World::new(serde_json::from_slice(&bytes).unwrap()).unwrap();
    assert_eq!(w.assets.mesh,roundtrip.assets.mesh);
    assert_eq!(w.assets.shadow,roundtrip.assets.shadow);
    assert_eq!(w.assets.atlas,roundtrip.assets.atlas);
    if let Some(dir) = std::env::var_os("UZOR_GROVE_FRAMES") {
        let root = Path::new(&dir);
        tools::bake(&w,root).unwrap();
        let mut d = Desk::new(w,Some(root.to_owned()));
        frame(&d,&root.join("editor.png")).unwrap();
        d.w.edit(Edit::Adjust(Param::Opacity,0.)).unwrap();
        frame(&d,&root.join("off.png")).unwrap();
        d.w.edit(Edit::Undo).unwrap();
        frame(&d,&root.join("undo.png")).unwrap();
        d.w.edit(Edit::Ink(Tool::Crown,vec![P(-1.7,3.),P(-0.2,5.7),P(1.5,3.),P(0.,2.5)])).unwrap();
        frame(&d,&root.join("new-crown.png")).unwrap();
        let route: Vec<Span> = serde_json::from_str(include_str!("route.json")).unwrap();
        d.w.game.run(&route).unwrap();
        frame(&d,&root.join("won.png")).unwrap();
        d.game_view = Some(View::Perspective);
        frame(&d,&root.join("play.png")).unwrap();
        d.action(ui::Target::Save);
        let mut next = Desk::new(world(),Some(root.to_owned()));
        next.action(ui::Target::Restore);
        assert_eq!(next.w.level,d.w.level);
        assert_eq!(next.w.assets.mesh,d.w.assets.mesh);
    }
}
