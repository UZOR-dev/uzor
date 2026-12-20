use super::*;
use crate::interaction::testing::{Host,click_at,open,drag,send};
use uzor_framework::{InputEvent,PointerInput,Point};
use uzor::input::ModifierKeys;
use std::collections::BTreeSet;

fn page(h:&Host<Human>)->&Human {&h.runtime().app().page}
fn rect(h:&Host<Human>,a:A)->Rect{
    page(h).app.hits.iter().find(|(k,_)|*k==a).unwrap_or_else(||panic!("missing {a:?}: {:?}",page(h).app.hits.iter().map(|(op,_)|op).take(48).collect::<Vec<_>>())).1
}
fn click(h:&mut Host<Human>,a:A){
    let r=rect(h,a);
    click_at(h,r.center_x(),r.center_y());
    let p=page(h);
    let mut ids=BTreeSet::new();
    for (a,_) in &p.app.hits {assert!(ids.insert(a.id(p)),"duplicate {a:?}");}
}
#[test]
fn dock_phone_shade_and_browser_use_framework_hits(){
    let mut h=open(study(None).unwrap());
    click(&mut h,A::Launch(6));
    click(&mut h,A::Device(2));
    assert_eq!(page(&h).screen,HOME);
    click(&mut h,A::Launch(0));
    click(&mut h,A::Preset);
    assert_eq!(page(&h).summary(),(4,219,187));
    click(&mut h,A::Frame(1));
    settle_shade(&mut h);
    assert_eq!(page(&h).sys.shade,1.);
    assert!(page(&h).app.hits.iter().all(|(a,_)|matches!(a,A::Frame(_)|A::Theme(_)|A::Quick(_))));
    click(&mut h,A::Frame(2));
    settle_shade(&mut h);
    click(&mut h,A::Home);
    click(&mut h,A::Launch(4));
    click(&mut h,A::Tab(1));
    click(&mut h,A::Mode(3));
    click(&mut h,A::Tab(0));
    click(&mut h,A::Activate(true));
    click(&mut h,A::Sort);
    assert_eq!(page(&h).state()["order"],json!(["S06","S12","S09","S04"]));
    click(&mut h,A::Pick(5));
    click(&mut h,A::Open);
    assert!(page(&h).detail);
    click(&mut h,A::Return);
    assert_eq!(page(&h).state()["primary"],"S06");
}
#[test]
fn reverse_brush_matches_numeric_predicate(){
    let mut h=open(study(None).unwrap());
    let r=rect(&h,A::Brush);
    let a=Point::new(r.x+r.width*0.70,r.y+r.height*0.40);
    let b=Point::new(r.x+r.width*0.40,r.y+r.height*0.70);
    drag(&mut h,a,b);
    assert_eq!(page(&h).bounds,Some(SAMPLE));
    assert_eq!(page(&h).summary(),(4,219,187));
}
#[test]
fn recipe_and_stale_command_preserve_the_original_task(){
    let mut p=study(None).unwrap();
    p.activate(A::Step(3));
    p.activate(A::Dock(1));
    p.activate(A::Binding);
    let d=p.recipe_json();
    let restored=study(Some(&d.to_string())).unwrap();
    assert_eq!(d,restored.recipe_json());
    assert_eq!(p.primary,Some(5));
    assert_eq!(p.rows().len(),16);
    let rev=p.app.revision;
    assert!(p.edit(&json!({"revision":rev-1,"id":"hs/sort"})).unwrap().is_err());
    assert_eq!(rev,p.app.revision);
    let mut bad=d;
    bad["layout"]["plotPercent"]=json!(101);
    assert!(study(Some(&bad.to_string())).is_err());
}


#[test]
fn preview_drag_changes_the_real_split_and_undo_preserves_keys(){
    let mut h=open(study(None).unwrap());
    click(&mut h,A::Preset);
    click(&mut h,A::Pick(5));
    click(&mut h,A::Configure);
    let r=rect(&h,A::Reposition);
    drag(&mut h,Point::new(r.right()-45.,r.center_y()),Point::new(r.x+40.,r.center_y()));
    assert_eq!(page(&h).recipe.side,1);
    click(&mut h,A::Back);
    assert!(rect(&h,A::Pick(5)).x<rect(&h,A::Brush).x);
    click(&mut h,A::Configure);
    click(&mut h,A::Undo);
    click(&mut h,A::Back);
    assert!(rect(&h,A::Pick(5)).x>rect(&h,A::Brush).x);
    assert_eq!(page(&h).primary,Some(5));
    assert_eq!(page(&h).summary(),(4,219,187));
}

#[test]
fn frame_controls_change_the_virtual_window_and_the_agent_only_measures(){
    let mut h=open(study(None).unwrap());
    click(&mut h,A::Frame(9));
    assert_eq!(page(&h).sim.state(),State::Maximized);
    click(&mut h,A::Frame(9));
    assert_eq!(page(&h).sim.state(),State::Normal);
    click(&mut h,A::Frame(8));
    assert_eq!(page(&h).screen,HOME);
    click(&mut h,A::Launch(3));
    click(&mut h,A::Inspect);
    click(&mut h,A::Preset);
    assert_eq!(page(&h).bounds,None);
    assert_eq!(page(&h).app.hits.len(),1);
    click(&mut h,A::Dismiss);
    click(&mut h,A::Preset);
    assert_eq!(page(&h).bounds,Some(SAMPLE));
    click(&mut h,A::Frame(10));
    assert_eq!(page(&h).screen,HOME);
}

#[test]
fn all_policies_can_sort_and_open_the_same_source(){
    for mode in 0..4 {
        let mut h=open(study(None).unwrap());
        click(&mut h,A::Configure);
        click(&mut h,A::Mode(mode));
        click(&mut h,A::Back);
        click(&mut h,A::Preset);
        click(&mut h,A::Activate(true));
        assert_eq!(page(&h).command_owner(),["plot","table","table","local"][mode]);
        click(&mut h,A::Sort);
        click(&mut h,A::Pick(5));
        click(&mut h,A::Open);
        assert!(page(&h).detail);
        assert_eq!(page(&h).state()["primary"],"S06");
    }
}

#[test]
fn compact_browser_keeps_back_forward_and_record_through_rotation(){
    let mut h=open(study(None).unwrap());
    click(&mut h,A::Switcher);
    click(&mut h,A::Device(6));
    click(&mut h,A::Launch(4));
    click(&mut h,A::Tab(2));
    click(&mut h,A::Step(4));
    click(&mut h,A::Back);
    assert!(!page(&h).detail);
    click(&mut h,A::Forward);
    click(&mut h,A::Refresh);
    assert!(page(&h).detail);
    click(&mut h,A::Home);
    click(&mut h,A::Launch(6));
    click(&mut h,A::Rotate);
    click(&mut h,A::Home);
    click(&mut h,A::Launch(4));
    click(&mut h,A::Back);
    assert_eq!(page(&h).state()["primary"],"S06");
    assert!(page(&h).recipe.rotated);
    assert!(page(&h).app.hits.iter().any(|(a,_)|*a==A::Pick(5)));
}

fn settle_shade(h:&mut Host<Human>){
    for _ in 0..24{h.advance(0.02);}
}

#[test]
fn shade_interpolates_and_blocks_taps_on_both_mobile_families(){
    for os in [3,4] {
        let mut h=open(study(None).unwrap());
        click(&mut h,A::Switcher);
        click(&mut h,A::Os(os));
        click(&mut h,A::Launch(0));
        click(&mut h,A::Preset);
        click(&mut h,A::Frame(1));
        h.advance(0.04);
        let f=page(&h).sys.shade;
        assert!(f>0.&&f<1.,"missing transition {f}");
        settle_shade(&mut h);
        click(&mut h,A::Quick(2));
        assert_eq!(&page(&h).sys.flags[..3],&[false,false,true]);
        click(&mut h,A::Theme(1));
        assert_eq!(page(&h).sys.theme,1);
        let r=rect(&h,A::Frame(7));
        let to=Point::new(r.x+r.width*0.25,r.y+r.height*0.75);
        drag(&mut h,Point::new(r.center_x(),r.center_y()),to);
        assert!((page(&h).sys.brightness-0.25).abs()<0.01);
        click(&mut h,A::Frame(2));
        settle_shade(&mut h);
        assert_eq!(page(&h).summary(),(4,219,187));
        assert_eq!(page(&h).sys.shade,0.);
    }
}

#[test]
fn shell_selection_and_terminal_round_trip(){
    let mut h=open(study(None).unwrap());
    for os in [1,2,0] {
        click(&mut h,A::Menu);
        click(&mut h,A::Launch(6));
        click(&mut h,A::Os(os));
        assert_eq!(page(&h).state()["os"],OS[os]);
        click(&mut h,A::Launch(4));
        click(&mut h,A::Tab(2));
        click(&mut h,A::Step(4));
        let key=KeyInput{code:KeyCode::F12,mods:ModifierKeys::default(),state:KeyState::Down,text:None};
        send(&mut h,[InputEvent::Key(key)]);
        for _ in 0..4{h.advance(0.02);}
        assert_eq!(page(&h).screen,3);
        click(&mut h,A::Pause);
        click(&mut h,A::Wipe);
        click(&mut h,A::Channel(2));
        assert!(page(&h).app.events.is_empty());
        click(&mut h,A::Pause);
        click(&mut h,A::Console);
        assert!(page(&h).recipe.web&&page(&h).detail);
        assert_eq!(page(&h).primary,Some(5));
    }
}
fn work(h:&mut Host<Human>,op:W){
    click(h,A::Work(op));
    if page(h).app.work.transition.is_some(){h.advance(0.21);h.advance(0.02);}
}
#[test]
fn build_link_run_and_switch_without_losing_the_document(){
    let mut h=open(editor(None,false).unwrap());
    assert!(page(&h).app.work.doc.panels.is_empty());
    work(&mut h,W::Add(0));
    let r=rect(&h,A::Work(W::Add(2)));
    let b=page(&h).app.work.viewport.get();
    drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(b.right()-21.,b.center_y()));
    assert_eq!(page(&h).app.work.doc.get(2).unwrap().zone,2);
    work(&mut h,W::Move(1));
    work(&mut h,W::Wire);
    work(&mut h,W::Connect(2));
    work(&mut h,W::Run);
    work(&mut h,W::Choose(1,1));
    let project=page(&h).project();
    for i in [3,4,5,0,1,2]{
        work(&mut h,W::Project);
        work(&mut h,W::Devices);
        work(&mut h,W::Target(i));
        work(&mut h,W::Dock(2));
        let p=page(&h);
        assert_eq!(p.project()["app"],project["app"]);
        assert_eq!(p.app.work.selected(2,&p.app.jobs),Some(1));
        assert_eq!(p.app.work.focus,2);
    }
    work(&mut h,W::Project);
    work(&mut h,W::Shell);
    assert!(page(&h).app.work.standalone);
    work(&mut h,W::Menu);
    work(&mut h,W::Jump(1));
    work(&mut h,W::Choose(1,0));
    assert_eq!(page(&h).state()["work"]["panels"][1]["selected"],"S01");
}

#[test]
fn docked_chart_and_table_share_selection_across_play_and_phone(){
    let mut p=editor(None,false).unwrap();
    p.example();
    p.play();
    let mut h=open(p);
    work(&mut h,W::Choose(4,8));
    let p=page(&h);
    assert_eq!(p.app.work.selected(3,&p.app.jobs),Some(8));
    work(&mut h,W::Devices);
    work(&mut h,W::Target(4));
    work(&mut h,W::Dock(3));
    let p=page(&h);
    assert_eq!(p.app.work.selected(3,&p.app.jobs),Some(8));
    work(&mut h,W::Project);
    work(&mut h,W::Terminal);
    click(&mut h,A::Console);
    assert_eq!(page(&h).screen,0);
    assert!(!page(&h).app.work.edit);
}


fn target(h:&Host<Human>,op:W)->bool{
    page(h).app.hits.iter().any(|(a,_)|*a==A::Work(op))
}
fn workshop_option(h:&mut Host<Human>,list:W,option:W){
    if !target(h,W::Lab){work(h,W::Project);}
    work(h,W::Lab);
    work(h,list);
    work(h,option);
}

#[test]
fn command_placement_matrix_via_pointer(){
    use crate::boring::workshop::{LAYOUTS,PLANES};
    let mut csv=String::from("host,layout,plane,gestures,travel_px,activate_table,plot_width,plot_height,min_target_height,wrong_targets,selected,mb,seconds,opened,returned\n");
    for (device,label) in [(0,"desktop"),(3,"ios"),(4,"android")]{
        let mut h=open(editor(None,false).unwrap());
        work(&mut h,W::Trial);
        if device!=0{work(&mut h,W::Devices);work(&mut h,W::Target(device));}
        for (k,layout) in LAYOUTS.iter().enumerate(){
            workshop_option(&mut h,W::Layouts,W::Layout(k));
            for (p,plane) in PLANES.iter().enumerate(){
                workshop_option(&mut h,W::Planes,W::Plane(p));
                if !target(&h,W::ResetTrial){
                    if !target(&h,W::Lab){work(&mut h,W::Project);}
                    work(&mut h,W::Lab);
                }
                work(&mut h,W::ResetTrial);
                assert_eq!(page(&h).recipe.os,device);
                let chart=rect(&h,A::Work(W::Brush(1)));
                let point=|x:f64,y:f64|Point::new(chart.x+chart.width*x/100.,chart.bottom()-chart.height*y/100.);
                let (a,b)=(point(40.,30.),point(70.,60.));
                drag(&mut h,a,b);
                assert_eq!(page(&h).app.work.selection(2),Some(SAMPLE),"{label}/{layout}/{plane}");
                let snap=page(&h).state();
                let table=&snap["work"]["panels"][1];
                assert_eq!(table["order"],json!(["S04","S06","S09","S12"]));
                assert_eq!(table["mb"],219);
                assert_eq!(table["seconds"],187);
                let extra=!target(&h,W::Sort(2));
                let mut pos=b;
                let mut travel=(b.x-a.x).hypot(b.y-a.y);
                let mut min_height=chart.height;
                let mut gestures=1;
                let mut route=vec![];
                if extra{route.push(if device!=0&&target(&h,W::Dock(2)){W::Dock(2)}else{W::Focus(2)});}
                route.extend([W::Sort(2),W::Choose(2,5),W::Open(2),W::Back]);
                for op in route{
                    let r=rect(&h,A::Work(op));
                    let prev=pos;
                    pos=Point::new(r.center_x(),r.center_y());
                    travel+=(pos.x-prev.x).hypot(pos.y-prev.y);
                    min_height=min_height.min(r.height);
                    gestures+=1;
                    work(&mut h,op);
                    let app=page(&h);
                    assert_eq!(app.app.events.last().unwrap().id,A::Work(op).id(app),"{label}/{layout}/{plane}");
                    match op{
                        W::Sort(_)=>assert_eq!(app.state()["work"]["panels"][1]["order"],json!(["S06","S12","S09","S04"])),
                        W::Choose(_,_)=>assert_eq!(app.app.work.selected(3,&app.app.jobs),Some(5)),
                        W::Open(_)=>{
                            assert_eq!(app.app.work.overlay,Overlay::Detail(2));
                            assert!(!target(&h,W::Choose(2,5)));
                            assert!(!target(&h,W::Brush(1)));
                        }
                        _=>{}
                    }
                }
                let app=page(&h);
                assert_eq!(app.app.work.overlay,Overlay::None);
                assert_eq!(app.app.work.selected(2,&app.app.jobs),Some(5));
                assert_eq!(app.app.work.indices(2,&app.app.jobs),vec![5,11,8,3]);
                assert_eq!(app.app.work.selection(2),Some(SAMPLE));
                csv.push_str(&format!("{label},{layout},{plane},{gestures},{travel:.1},{},{:.1},{:.1},{min_height:.1},0,4,219,187,S06,true\n",
                    u8::from(extra),chart.width,chart.height));
            }
        }
    }
    if let Some(path)=std::env::var_os("UZOR_BS_RESEARCH"){
        use std::io::Write;
        std::fs::File::create_new(path).unwrap().write_all(csv.as_bytes()).unwrap();
    }
}

#[test]
fn override_fold_modal_and_preserved_layout(){
    let mut h=open(editor(None,false).unwrap());
    work(&mut h,W::Trial);
    workshop_option(&mut h,W::Layouts,W::Layout(7));
    work(&mut h,W::Fold);
    assert!(!target(&h,W::Focus(2)));
    work(&mut h,W::Fold);
    work(&mut h,W::Focus(2));
    workshop_option(&mut h,W::Planes,W::Override(3));
    work(&mut h,W::Focus(1));
    assert!(target(&h,W::Sort(2))&&target(&h,W::Sample(1)));
    work(&mut h,W::Sample(1));
    work(&mut h,W::Sort(2));
    work(&mut h,W::Choose(2,5));
    work(&mut h,W::Open(2));
    work(&mut h,W::Source);
    assert_eq!(page(&h).app.work.overlay,Overlay::Source(2));
    work(&mut h,W::Back);
    work(&mut h,W::Back);
    assert_eq!(page(&h).app.work.focus,2);
    let doc=page(&h).project();
    let mut app=editor(Some(&doc.to_string()),true).unwrap();
    assert_eq!(app.project(),doc);
    assert_eq!(app.app.work.policy(2),3);
    let rev=app.app.revision;
    app.activate(A::Work(W::Layout(4)));
    assert!(app.edit(&json!({"revision":rev,"id":"bs/work/panel/2/sort"})).unwrap().is_err());
    let mut corrupt=doc.clone();
    corrupt["app"]["presentation"]["overrides"][0][0]=json!(59);
    assert!(editor(Some(&corrupt.to_string()),false).is_err());
}


#[test]
fn application_patterns_and_window_styles_survive_projection(){
    for k in 0..8{
        let mut h=open(editor(None,false).unwrap());
        work(&mut h,W::Pattern(k));
        let original=page(&h).project();
        assert_eq!(editor(Some(&original.to_string()),true).unwrap().project(),original);
        work(&mut h,W::Style);
        for (i,v) in [(0,2),(1,1),(2,1),(3,1),(4,2)]{work(&mut h,W::StyleSet(i,v));}
        work(&mut h,W::Close);
        assert!(page(&h).custom_title());
        for a in [A::Frame(11),A::Frame(0)]{
            let r=rect(&h,a);
            let area=page(&h).device_area(page(&h).app.area);
            let before=page(&h).sim.layout(area).unwrap().body;
            let sign=if a==A::Frame(11){1.}else{-1.};
            drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(r.center_x()+sign*24.,r.center_y()));
            let after=page(&h).sim.layout(area).unwrap().body;
            assert!((after.x-before.x)*sign>1.,"drag from {a:?}: {before:?} -> {after:?}");
        }
        let doc=page(&h).project();
        assert_eq!(doc["app"]["panels"],original["app"]["panels"]);
        let restored=editor(Some(&doc.to_string()),true).unwrap();
        assert_eq!(restored.project(),doc);
        let mut bad=doc.clone();bad["app"]["style"]["scroll"]=json!("fake");
        assert!(editor(Some(&bad.to_string()),false).is_err());
    }
}

#[test]
fn rooms_local_messages_sidebar_drag_and_reopen(){
    let mut h=open(editor(None,false).unwrap());
    work(&mut h,W::Pattern(0));
    work(&mut h,W::Room(2,2));
    work(&mut h,W::Compose(1));
    send(&mut h,[InputEvent::Key(KeyInput{code:KeyCode::A,text:Some("Смотрю".into()),mods:ModifierKeys::default(),state:KeyState::Down})]);
    h.advance(0.02);
    work(&mut h,W::Post(1));
    assert_eq!(page(&h).app.work.live[&1].messages,vec![(2,"Смотрю".into())]);
    let b=page(&h).app.work.viewport.get();
    for frac in [0.35,0.04]{
        let r=rect(&h,A::Work(W::Ratio(1)));
        drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(b.x+b.width*frac,r.center_y()));
        assert_eq!(page(&h).app.work.doc.sizes[0],35);
    }
    assert!(page(&h).app.work.folded_zones[1]);
    assert!(!target(&h,W::Room(2,2)));
    work(&mut h,W::Side(1));
    work(&mut h,W::Room(2,3));
    assert_eq!(page(&h).app.work.route(1),3);
    work(&mut h,W::Room(2,2));
    assert_eq!(page(&h).app.work.live[&1].messages.len(),1);
    let r=rect(&h,A::Work(W::Room(2,1)));
    send(&mut h,[InputEvent::Pointer(PointerInput::Moved{pos:Point::new(r.center_x(),r.center_y()),mods:ModifierKeys::default()})]);
    h.advance(0.02);h.advance(0.02);
    work(&mut h,W::Hide(2));
    assert!(!target(&h,W::Room(2,0)));
    work(&mut h,W::Menu);work(&mut h,W::Jump(2));
    assert!(target(&h,W::Room(2,0)));
}

#[test]
fn phone_sheets_drag_back_and_network_controls(){
    for device in [3,4]{
        let mut h=open(editor(None,false).unwrap());
        work(&mut h,W::Pattern(0));
        work(&mut h,W::Devices);work(&mut h,W::Target(device));
        let grip=rect(&h,A::Work(W::Pull));
        let r=page(&h).app.work.viewport.get();
        drag(&mut h,Point::new(grip.center_x(),grip.center_y()),Point::new(r.center_x(),r.y+40.));
        assert_eq!(page(&h).app.work.focus,2);
        assert!(!target(&h,W::Post(1)));
        work(&mut h,W::Room(2,1));
        assert_eq!(page(&h).app.work.focus,1);
        assert_eq!(page(&h).app.work.route(1),1);
        work(&mut h,W::Lab);work(&mut h,W::Gallery);work(&mut h,W::Pattern(2));
        let i=page(&h).app.work.focus;
        work(&mut h,W::MapTab(i,1));work(&mut h,W::Node(i,2));
        work(&mut h,W::MapTab(i,0));work(&mut h,W::Power(i));
        assert!(page(&h).app.work.live[&i].enabled);
        assert_eq!(page(&h).app.work.route(i),2);
    }
}

#[test]
fn edge_recipient_toggle_and_two_scrollbar_behaviors(){
    let mut h=open(editor(None,false).unwrap());
    work(&mut h,W::Pattern(1));
    work(&mut h,W::Period(2,2));
    assert_eq!(page(&h).app.work.owner(),Some(2));
    work(&mut h,W::Primary(2));
    assert_eq!(page(&h).app.work.route(2),0);
    work(&mut h,W::Inspect(1,3));
    assert!(target(&h,W::Primary(1))&&!target(&h,W::Primary(2)));
    work(&mut h,W::Gallery);work(&mut h,W::Trial);
    let id=page(&h).app.work.focus+1;
    for style in [1,2]{
        work(&mut h,W::Style);work(&mut h,W::StyleSet(4,style));work(&mut h,W::Close);
        let r=rect(&h,A::Work(W::Scroll(id)));
        drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(r.center_x(),r.bottom()-1.));
        assert!(page(&h).app.work.live[&id].scroll>0);
        drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(r.center_x(),r.y+1.));
        assert_eq!(page(&h).app.work.live[&id].scroll,0);
    }
}

#[test]
fn continuous_chrome_reserves_commands_and_both_footer_gaps(){
    let mut h=open(editor(None,false).unwrap());
    work(&mut h,W::Pattern(7));
    work(&mut h,W::Style);
    work(&mut h,W::StyleSet(1,1));work(&mut h,W::Close);
    work(&mut h,W::Side(2));work(&mut h,W::RestoreZone(2));
    work(&mut h,W::Side(2));work(&mut h,W::Side(2));
    work(&mut h,W::Metric(1,1));
    work(&mut h,W::Transfer(1));
    assert!(page(&h).app.work.live[&1].enabled);
    work(&mut h,W::SwitchChat(2));
    assert!(!target(&h,W::Compose(2)));
    work(&mut h,W::SwitchChat(2));
    for n in [12,13]{
        let r=rect(&h,A::Frame(n));
        let before=rect(&h,A::Work(W::MaximizePane));
        let delta=if n==12{20.}else{-20.};
        drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(r.center_x()+delta,r.center_y()));
        let after=rect(&h,A::Work(W::MaximizePane));
        assert_eq!((after.x-before.x).round(),delta);
    }
    work(&mut h,W::MaximizePane);
    assert!(!target(&h,W::Transfer(1)));
    work(&mut h,W::MaximizePane);
    assert!(target(&h,W::Transfer(1)));
}

#[test]
fn overlay_pane_uses_live_instance_and_blocks_other_panes(){
    let mut h=open(editor(None,false).unwrap());
    work(&mut h,W::Pattern(1));
    work(&mut h,W::Lab);work(&mut h,W::Sheet(1));
    assert!(!target(&h,W::Period(2,0)));
    work(&mut h,W::Period(1,2));
    assert_eq!(page(&h).app.work.overlay,Overlay::Sheet(1));
    work(&mut h,W::Close);
    assert_eq!(page(&h).app.work.route(1),2);
    assert_eq!(page(&h).app.work.route(2),0);
    assert!(target(&h,W::Period(2,0)));
}


#[test]
fn build_bands_without_a_pattern_and_move_both_grips(){
    let mut h=open(editor(None,false).unwrap());
    work(&mut h,W::New);
    work(&mut h,W::Add(12));
    work(&mut h,W::Add(8));
    work(&mut h,W::Style);
    work(&mut h,W::StyleSet(2,1));
    work(&mut h,W::Chrome);
    work(&mut h,W::ResetChrome);
    for (tool,at) in [(2,0),(1,1),(3,2),(4,3),(5,4),(1,5),(6,10),(1,12),(7,14),(1,15),(9,17),(8,18),(10,19)]{
        let a=rect(&h,A::Work(W::Tool(tool)));
        let b=rect(&h,A::Work(W::Slot(at)));
        drag(&mut h,Point::new(a.center_x(),a.center_y()),Point::new(b.center_x(),b.center_y()));
        assert_eq!(page(&h).app.work.doc.strip()[at],tool);
    }
    work(&mut h,W::Seam(1));
    work(&mut h,W::Close);
    work(&mut h,W::Run);
    assert!(page(&h).app.work.doc.line(1)&&!page(&h).app.work.doc.line(2));
    let doc=page(&h).project();
    assert_eq!(editor(Some(&doc.to_string()),true).unwrap().project(),doc);
    let mut bad=doc.clone();bad["app"]["bands"][1]=json!("project");
    assert!(editor(Some(&bad.to_string()),false).is_err());
    for (slot,dx) in [(15,21.),(26,-21.)]{
        let r=rect(&h,A::Frame(slot));
        let before=rect(&h,A::Work(W::Run));
        drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(r.center_x()+dx,r.center_y()));
        let after=rect(&h,A::Work(W::Run));
        assert_eq!((after.x-before.x).round(),dx);
    }
    work(&mut h,W::Transfer(1));assert!(page(&h).app.work.live[&1].enabled);
    work(&mut h,W::Project);work(&mut h,W::Devices);work(&mut h,W::Browser);
    assert!(!page(&h).app.hits.iter().any(|(a,_)|matches!(a,A::Frame(14..=33))));
    assert_eq!(page(&h).layer(A::Tab(0)),"browser");
    assert_eq!(page(&h).layer(A::Work(W::Transfer(1))),"widget");
    work(&mut h,W::Style);
    assert!(page(&h).app.hits.iter().any(|(a,_)|*a==A::Refresh));
    click(&mut h,A::Back);
    assert!(page(&h).app.work.overlay==Overlay::None);
}

fn study(source:Option<&str>)->Result<Human,String>{
    let mut page=Human::open(source)?;
    page.app.work.active=false;
    page.checkpoint(0);
    Ok(page)
}
fn editor(source:Option<&str>,full:bool)->Result<Human,String>{
    let mut page=Human::open(source)?;
    page.open_boring();
    page.app.work.standalone=full;
    page.project_host_controls();
    Ok(page)
}

#[test]
fn launch_siblings_without_replacing_the_project(){
    let mut h=open(Human::open(None).unwrap());
    assert_eq!(page(&h).state()["app"],"home");
    click(&mut h,A::Shortcut(1));
    work(&mut h,W::Example);
    let doc=page(&h).project();
    click(&mut h,A::Launch(HQ));
    assert_eq!(page(&h).state()["app"],"hq-workspaces");
    let (b,_)=page(&h).guest.view.get().unwrap();
    assert!(b.width>300.&&b.height>150.);
    assert!(!target(&h,W::Library));
    click(&mut h,A::Launch(4));
    assert!(page(&h).guest.view.get().is_some());
    click(&mut h,A::Tab(1));
    assert_eq!(page(&h).state()["app"],"boring");
    assert!(page(&h).guest.view.get().is_none());
    assert!(page(&h).running);
    assert_eq!(page(&h).project(),doc);
    click(&mut h,A::Tab(HQ));
    click(&mut h,A::Frame(8));
    assert_eq!(page(&h).state()["app"],"home");
    assert!(page(&h).guest.view.get().is_none());
    click(&mut h,A::Shortcut(HQ));
    click(&mut h,A::Frame(10));
    assert!(page(&h).running,"HQ hides to its tray");
    assert_eq!(page(&h).project(),doc);
}

#[test]
fn every_home_has_independent_app_targets(){
    for os in 0..5{
        let mut h=open(Human::open(None).unwrap());
        click(&mut h,A::Launch(6));
        click(&mut h,A::Os(os));
        if os<3{click(&mut h,A::Frame(8));}
        click(&mut h,A::Launch(HQ));
        assert!(page(&h).guest.view.get().is_some());
        click(&mut h,if os<3{A::Frame(8)}else{A::Home});
        if os==4{click(&mut h,A::Shortcut(1));}else{click(&mut h,A::Launch(1));}
        assert!(page(&h).guest.view.get().is_none());
        assert_eq!(page(&h).state()["app"],"boring");
        assert!(target(&h,W::Project));
    }
}

#[test]
fn mounting_keeps_a_draft_and_separates_host_targets(){
    let mut h=open(Human::open(None).unwrap());
    click(&mut h,A::Launch(1));
    work(&mut h,W::New);
    work(&mut h,W::Add(5));
    work(&mut h,W::Write(1));
    send(&mut h,[InputEvent::Key(KeyInput{code:KeyCode::A,text:Some("Черновик".into()),mods:ModifierKeys::default(),state:KeyState::Down})]);
    h.advance(0.02);
    let draft=page(&h).app.work.typing.clone();
    assert!(draft.as_ref().unwrap().1.ends_with("Черновик"));
    let project=page(&h).project();
    click(&mut h,A::Launch(HQ));
    assert!(page(&h).app.hits.iter().all(|(a,_)|a.id(page(&h)).starts_with("hs/")));
    click(&mut h,A::Frame(8));
    click(&mut h,A::Launch(1));
    assert_eq!(page(&h).app.work.typing,draft);
    assert_eq!(page(&h).project(),project);
    send(&mut h,[InputEvent::Key(KeyInput{code:KeyCode::Enter,text:None,mods:ModifierKeys::default(),state:KeyState::Down})]);
    h.advance(0.02);
    let page=page(&h);
    assert!(page.project()["app"]["panels"][0]["text"].as_str().unwrap().ends_with("Черновик"));
    assert_eq!(A::Work(W::Devices).id(page),"hs/preview/devices");
    assert_eq!(A::Work(W::Run).id(page),"bs/work/run");
}

#[test]
fn workspace_owns_every_pixel_and_keeps_its_window_geometry(){
    let mut h=open(Human::open(None).unwrap());
    click(&mut h,A::Launch(1));
    let area=page(&h).device_area(page(&h).app.area);
    let boring=page(&h).sim.layout(area).unwrap().body;
    click(&mut h,A::Launch(HQ));
    let body=page(&h).sim.layout(area).unwrap().body;
    assert_eq!(rect(&h,A::Guest),body);
    assert_eq!(page(&h).guest.view.get(),Some((body,1.)));
    let caption=rect(&h,A::Frame(0));
    let (x,y)=(caption.center_x(),caption.center_y());
    drag(&mut h,Point::new(x,y),Point::new(x+32.,y+15.));
    let moved=rect(&h,A::Guest);
    assert_ne!(body.x,moved.x);
    let border=rect(&h,A::Frame(6));
    let (u,v)=(border.center_x(),border.center_y());
    drag(&mut h,Point::new(u,v),Point::new(u-70.,v));
    let resized=rect(&h,A::Guest);
    assert!(resized.width<moved.width);
    click(&mut h,A::Frame(9));
    assert_eq!(rect(&h,A::Guest),area);
    click(&mut h,A::Frame(9));
    assert_eq!(rect(&h,A::Guest),resized);
    click(&mut h,A::Frame(10));
    assert!(page(&h).running);
    assert!(page(&h).guest.view.get().is_none());
    click(&mut h,A::Launch(1));
    assert_eq!(page(&h).sim.layout(area).unwrap().body,boring);
    click(&mut h,A::Launch(HQ));
    assert_eq!(rect(&h,A::Guest),resized);
    click(&mut h,A::Launch(4));
    let browser=page(&h).sim.layout(area).unwrap();
    let guest=rect(&h,A::Guest);
    assert_eq!(guest.x,browser.screen.x);
    assert_eq!(guest.width,browser.screen.width);
    assert_eq!(guest.y,browser.screen.y+page(&h).top()*browser.scale);
    assert_eq!(guest.bottom(),browser.screen.bottom());
}

#[test]
fn workspace_uses_the_entire_phone_screen_and_yields_to_the_shade(){
    for os in [3,4]{
        let mut h=open(Human::open(None).unwrap());
        click(&mut h,A::Launch(6));
        click(&mut h,A::Os(os));
        click(&mut h,A::Launch(HQ));
        let p=page(&h);
        let l=p.sim.layout(p.device_area(p.app.area)).unwrap();
        let r=rect(&h,A::Guest);
        assert_eq!((r.x,r.y),(l.screen.x,l.screen.y));
        assert!((r.height-l.screen.height).abs()<0.01&&(r.width-l.screen.width).abs()<0.01);
        assert!(!p.app.hits.iter().any(|(a,_)|matches!(a,A::Frame(8..=10))));
        click(&mut h,A::Frame(1));
        settle_shade(&mut h);
        assert!(page(&h).guest.view.get().is_none());
        assert!(!page(&h).app.hits.iter().any(|(a,_)|*a==A::Guest));
    }
}
#[test]
fn desktop_zoom_keeps_virtual_clients_and_resize_in_logical_pixels(){
    use uzor_framework::{WindowInput,SizePx};
    let mut h=open(Human::open(None).unwrap());
    for width in [490,703]{
        send(&mut h,[InputEvent::Window(WindowInput::Resized{size:SizePx::new(width,744),dpr:1.})]);
        for _ in 0..4{h.advance(0.02);}
        assert_eq!(page(&h).recipe.device,0);
        click(&mut h,A::Launch(HQ));
        let p=page(&h);
        assert!(p.guest_window());
        let (body,k)=p.guest.view.get().unwrap();
        assert!(k<1.&&body.width<width as f64);
        assert_eq!(p.guest.status()["logicalSize"],json!([1100,740]));
        assert!(rect(&h,A::Weather).right()<=rect(&h,A::Menu).x);
        assert!(rect(&h,A::Launch(6)).right()<=rect(&h,A::Tray).x);
    }
    let edge=rect(&h,A::Frame(6));
    let (x,y)=(edge.center_x(),edge.center_y());
    let (body,k)=page(&h).guest.view.get().unwrap();
    drag(&mut h,Point::new(x,y),Point::new(x-40.,y));
    let (resized,next)=page(&h).guest.view.get().unwrap();
    assert_eq!(k,next);
    assert!((body.width-40.-resized.width).abs()<0.1);
    assert!((resized.height/k-740.).abs()<0.1);
    click(&mut h,A::Frame(9));
    assert_eq!(page(&h).guest.status()["logicalSize"][0],1180);
    click(&mut h,A::Frame(9));
    assert_eq!(page(&h).guest.view.get().unwrap().0,resized);
    click(&mut h,A::Launch(4));
    let (browser,k)=page(&h).guest.view.get().unwrap();
    assert!(page(&h).recipe.web&&browser.width/k>900.);
}

#[test]
fn system_widgets_share_one_theme_and_never_edit_the_app(){
    let mut h=open(Human::open(None).unwrap());
    click(&mut h,A::Launch(1));
    let project=page(&h).project();
    click(&mut h,A::Weather);
    click(&mut h,A::Forecast(3));
    assert_eq!(page(&h).state()["forecastHour"],3);
    assert!(page(&h).guest.cover.get().is_some());
    click(&mut h,A::Outside(0));
    click(&mut h,A::Tray);
    click(&mut h,A::Status);
    click(&mut h,A::Quick(0));
    assert!(!page(&h).sys.enabled(0));
    for i in [1,0,2]{
        click(&mut h,A::Theme(i));
        assert_eq!(page(&h).guest.input.palette,Palette::for_theme(i));
        assert_eq!(page(&h).state()["systemPanel"],"status");
    }
    click(&mut h,A::Outside(0));
    assert!(page(&h).guest.cover.get().is_none());
    assert_eq!(page(&h).project(),project);
    click(&mut h,A::Launch(6));
    assert_eq!(page(&h).sys.theme,2);
    click(&mut h,A::Theme(1));
    click(&mut h,A::Os(3));
    assert!(page(&h).sys.palette().dark);
    click(&mut h,A::Frame(1));
    settle_shade(&mut h);
    click(&mut h,A::Theme(0));
    assert_eq!(page(&h).sys.theme,0);
}

#[test]
fn separate_apps_keep_geometry_and_widget_selection_does_not_replace_the_window(){
    let mut h=open(Human::open(None).unwrap());
    for i in [HATCH,MARKET,OASIS,JOURNAL,HQ]{
        click(&mut h,A::Shortcut(i));
        assert_eq!(page(&h).state()["app"],Product::at(i).id());
        assert_eq!(page(&h).layer(A::Guest),Product::at(i).id());
        if i==HATCH{click(&mut h,A::Frame(9));}
        else{assert_eq!(page(&h).sim.state(),State::Normal);}
        click(&mut h,A::Frame(8));
    }
    click(&mut h,A::Launch(HATCH));
    assert_eq!(page(&h).sim.state(),State::Maximized);
    click(&mut h,A::Tray);
    for i in HQ..=JOURNAL{assert!(rect(&h,A::AppWidget(i)).width>0.);}
    click(&mut h,A::AppWidget(OASIS));
    let g=&page(&h).guest;
    assert!(g.popup);
    assert_eq!(g.product,Product::Hatchery);
    assert_eq!(g.widget_product,Product::Mirage);
}

#[test]
#[cfg(not(target_arch="wasm32"))]
fn recording_reuses_only_an_unchanged_desktop(){
    let mut scene=Human::open(None).unwrap();
    let frame=|p:&Human,w:f64|p.png(Rect::new(0.,0.,w,340.),None).unwrap().0;
    let still=frame(&scene,490.);
    assert!(scene.wallpaper.borrow().is_none());
    scene.app.take.active=true;
    assert_eq!(frame(&scene,490.),still);
    assert!(scene.wallpaper.borrow().is_some());
    scene.sys.theme=1;
    assert_ne!(frame(&scene,490.),still);
    let wider=frame(&scene,502.);
    scene.app.take.active=false;
    assert_eq!(frame(&scene,502.),wider);
    assert!(scene.wallpaper.borrow().is_none());
}

#[test]
fn phone_launchers_resolve_each_product_directly(){
    for os in [3,4]{
        let mut h=open(Human::open(None).unwrap());
        click(&mut h,A::Launch(6));
        click(&mut h,A::Os(os));
        for i in HATCH..=JOURNAL{
            click(&mut h,A::Launch(i));
            assert_eq!(page(&h).guest.input.product,Product::at(i));
            assert!(page(&h).guest.input.phone);
            click(&mut h,A::Home);
        }
    }
}
