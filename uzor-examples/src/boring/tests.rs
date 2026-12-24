use super::*;
use crate::interaction::testing::{Host,click_at,open,drag,send};
use uzor_framework::{InputEvent,Point};
use uzor::input::ModifierKeys;
use std::collections::BTreeSet;

fn page(h:&Host<Boring>)->&Boring {&h.runtime().app().page}
fn data_packet()->Value{
    json!({"format":"uzor.bs.ade/1","heading":"Data","blocks":story::data::sample()})
}
fn patch_panels(b:&mut Boring,ops:Value)->Result<Value,String>{
    b.edit(&json!({"id":"bs/work/panels","revision":b.revision,"ops":ops})).unwrap()
}
#[test]
fn panel_edits_are_atomic_persisted_and_local_to_the_instance(){
    let mut b=split_canvas();
    b.work.live.get_mut(&33).unwrap().draft="survive".into();
    let original=b.project();
    let rev=b.revision;
    let change=json!({"target":{"panel":22},"set":{"size":"mini","identity":"chip","commands":"joined",
        "container":"window","edge":"frame","radius":2,"wrap":"off","offset":[20,-10]}});
    for bad in [
        json!({"target":{"panel":11},"set":{"edge":"bad"}}),
        json!({"target":{"panel":11},"set":{"radius":33}}),
        json!({"target":{"panel":11},"set":{"chip_radius":16}}),
        json!({"target":{"panel":11},"set":{"inset":33}}),
        json!({"target":{"panel":11},"set":{"typo":1}}),
        json!({"target":{"block":22},"reset":true}),
        json!({"target":{"panel":33},"reset":true,"set":{"identity":"grip"}}),
    ]{
        assert!(patch_panels(&mut b,json!([change,bad])).is_err());
        assert_eq!(b.project(),original);
        assert_eq!(b.revision,rev);
    }
    patch_panels(&mut b,json!([change,{"target":{"panel":33},"set":{"identity":"tab","commands":"shared"}}])).unwrap();
    assert!(b.edit(&json!({"id":"bs/work/panels","revision":rev,"ops":[change]})).unwrap().is_err());
    let prior=b.work.doc.surfaces.clone();
    patch_panels(&mut b,json!([{"target":{"panel":22},"set":{"edge":"line","reveal":"hover"}}])).unwrap();
    let mut expected=prior.clone();
    expected[0].settings.edge=panels::Edge::Line;
    expected[0].settings.reveal=panels::Reveal::Hover;
    assert_eq!(b.work.doc.surfaces,expected);
    assert_eq!(b.work.live[&33].draft,"survive");
    let saved=b.project();
    assert_eq!(Boring::open(Some(&saved.to_string())).unwrap().project(),saved);
    b.apply_work(W::Undo);
    assert_eq!(b.work.doc.surfaces,prior);
    patch_panels(&mut b,json!([{"target":{"panel":22},"reset":true}])).unwrap();
    assert_eq!(b.work.doc.surfaces,prior[1..]);
}
#[test]
fn each_catalogue_panel_accepts_the_same_editor_and_keeps_its_id(){
    use panels::{Op,Target,Size};
    for kind in workshop::KINDS{
        let recipe=json!({"format":"uzor.bs.ade/1","heading":"Projections",
            "panels":[{"id":30,"name":"Probe","kind":kind}],
            "blocks":[{"id":5,"content":{"kind":"panel","panel":30,"title":"Test","height":310}}],
            "surfaces":[{"target":{"panel":30},"settings":{"commands":"bottom","edge":"line","identity":"chip"}}]});
        let app=Boring::open(Some(&recipe.to_string())).unwrap_or_else(|e|panic!("{kind}: {e}"));
        let mut h=open(app);
        let t=Target::Panel(30);
        work(&mut h,W::Surface(t,Op::Enlarge));
        assert_eq!(page(&h).work.doc.face(t).unwrap().size,Size::Full,"{kind}");
        assert_eq!(page(&h).surface_state()["items"][0]["kind"],kind);
        work(&mut h,W::Surface(t,Op::Grip));
        assert!(page(&h).work.doc.face(t).unwrap().collapsed,"{kind}");
        work(&mut h,W::Surface(t,Op::Collapse));
        assert!(!page(&h).work.doc.face(t).unwrap().collapsed,"{kind}");
    }
}
#[test]
fn shared_commands_follow_focus_between_two_instances_of_the_same_widget(){
    use panels::{Op,Target};
    let mut b=Boring::open(None).unwrap();
    b.browse("queue").unwrap();
    canvas_command(&mut b,json!([
        {"op":"reset","name":"Twin"},
        {"op":"add","id":11,"kind":"candles"},
        {"op":"add","id":12,"kind":"candles","target":11,"edge":"right"},
        {"op":"play","enabled":true}
    ])).unwrap();
    patch_panels(&mut b,json!([
        {"target":{"panel":11},"set":{"commands":"shared","edge":"line","identity":"chip","chip_radius":0}},
        {"target":{"panel":12},"set":{"commands":"shared","identity":"grip","inset":10}}
    ])).unwrap();
    let mut h=open(b);
    let first=|id|W::Surface(Target::Panel(id),Op::First);
    work(&mut h,first(12));
    assert_eq!(page(&h).work.route(12),1);
    work(&mut h,W::Inspect(11,7));
    assert!(!page(&h).hits.iter().any(|(a,_)|*a==A::Work(first(12))));
    work(&mut h,first(11));
    work(&mut h,first(11));
    assert_eq!(page(&h).work.route(11),2);
    assert_eq!(page(&h).work.route(12),1);
}
#[test]
fn panel_editor_moves_the_same_interactive_model_and_shields_modals(){
    use panels::{Op,Target};
    use story::{Act,data::Command};
    let mut packet=data_packet();
    packet["blocks"].as_array_mut().unwrap().truncate(3);
    packet["panel_editor"]=json!(true);
    packet["surfaces"]=json!([{"target":{"block":2},"settings":{"commands":"joined","identity":"tab"}}]);
    let mut h=open(Boring::open(Some(&packet.to_string())).unwrap());
    let t=Target::Block(2);
    let ui=|op|W::Surface(t,op);
    work(&mut h,W::Story(Act::Data(2,false,Command::Row(2))));
    work(&mut h,ui(Op::Second));
    for (j,host) in [(3,"right"),(4,"dock"),(5,"window"),(6,"popover"),(7,"modal")]{
        work(&mut h,ui(Op::Menu(2)));
        work(&mut h,ui(Op::Choose(2,j)));
        let state=page(&h).surface_state();
        assert_eq!(state["items"][0]["settings"]["container"],host);
        assert!(state["items"][0]["body"].is_object()||state["items"][0]["body"].is_array());
        let held=&page(&h).thread_state()["blocks"]["items"][1];
        assert_eq!(held["selected"],2);
        assert_eq!(held["trace"]["range_ms"],json!([2775,8325]));
    }
    assert!(!page(&h).hits.iter().any(|(a,_)|matches!(a,A::Work(W::Story(Act::Data(3,_,_))))));
    let r=rect(&h,A::Work(ui(Op::Outside)));
    // The window owns the resize bezel. A bare Up must not dismiss the modal.
    click_at(&mut h,r.x+2.,r.y+2.);
    assert_eq!(page(&h).work.doc.face(t).unwrap().container,panels::Host::Modal);
    let backdrop=(r.x+uzor_framework::LayoutPolicy::default().bezel_px+2.,r.y+2.);
    assert_eq!(page(&h).over(backdrop),Some(A::Work(ui(Op::Outside))));
    click_at(&mut h,backdrop.0,backdrop.1);
    assert_eq!(page(&h).work.doc.face(t).unwrap().container,panels::Host::Origin);
}
#[test]
fn ade_data_rejects_bad_times_lanes_and_ragged_tables(){
    let msg=data_packet();
    let app=Boring::open(Some(&msg.to_string())).unwrap();
    assert_eq!(app.project(),Boring::open(Some(&app.project().to_string())).unwrap().project());
    for (path,value) in [
        ("/blocks/1/content/spans/0/start_ms",json!(u32::MAX)),
        ("/blocks/1/content/spans/0/duration_ms",json!(0)),
        ("/blocks/1/content/spans/1/lane",json!(9)),
        ("/blocks/2/content/columns/0/values",json!([1])),
        ("/blocks/6/content/rows",json!([])),
    ]{
        let mut bad=msg.clone();
        *bad.pointer_mut(path).unwrap()=value;
        assert!(Boring::open(Some(&bad.to_string())).is_err(),"accepted {path}");
    }
}
#[test]
fn trace_study_switches_furniture_without_replacing_the_figure(){
    use story::{Act,data::Command,layout::{ALL,Action,Style}};
    let mut packet=data_packet();
    packet["blocks"].as_array_mut().unwrap().truncate(2);
    packet["blocks"][1]["content"]["study"]=json!("bare");
    let mut h=open(Boring::open(Some(&packet.to_string())).unwrap());
    let cmd=|op|W::Story(Act::Data(2,false,op));
    let ui=|op|W::Story(Act::Layout(2,op));
    let current=|h:&Host<Boring>|page(h).thread_state()["blocks"]["items"][1].clone();
    work(&mut h,cmd(Command::Row(2)));
    work(&mut h,ui(Action::Next));
    work(&mut h,cmd(Command::In));
    let time=current(&h)["trace"]["range_ms"].clone();
    assert_eq!(time,json!([2775,8325]));
    for style in ALL{
        work(&mut h,ui(Action::Menu));
        assert!(!page(&h).hits.iter().any(|(a,_)|*a==A::Work(cmd(Command::Row(2)))));
        work(&mut h,ui(Action::Pick(style)));
        let now=current(&h);
        assert_eq!(now["layout"]["style"],json!(style));
        assert_eq!(now["selected"],2);
        assert_eq!(now["trace"]["range_ms"],time);
        if style==Style::Tabs{
            work(&mut h,ui(Action::List));
            assert_eq!(current(&h)["layout"]["list"],true);
            work(&mut h,ui(Action::Timeline));
        }
        if matches!(style,Style::Chip|Style::Child){
            work(&mut h,ui(Action::Collapse));
            assert_eq!(current(&h)["layout"]["collapsed"],true);
            assert!(!page(&h).hits.iter().any(|(a,_)|*a==A::Work(cmd(Command::Range))));
            work(&mut h,ui(Action::Collapse));
        }
    }
    work(&mut h,ui(Action::Menu));
    work(&mut h,ui(Action::Pick(Style::Child)));
    let r=rect(&h,A::Work(ui(Action::Move)));
    let before=current(&h)["layout"]["window"].clone();
    drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(r.center_x()-95.,r.center_y()+40.));
    assert_ne!(current(&h)["layout"]["window"],before);
    work(&mut h,ui(Action::Maximize));
    assert_eq!(current(&h)["layout"]["maximized"],true);
    work(&mut h,ui(Action::Close));
    assert_eq!(current(&h)["layout"]["style"],"bare");
    assert_eq!(current(&h)["trace"]["range_ms"],time);
}
#[test]
fn trace_chip_drag_does_not_collapse_or_create_a_second_model(){
    use story::{Act,data::Command,layout::Action,Place};
    let mut packet=data_packet();
    packet["blocks"][1]["content"]["study"]=json!("chip");
    let mut h=open(Boring::open(Some(&packet.to_string())).unwrap());
    work(&mut h,W::Story(Act::Data(2,false,Command::Row(2))));
    let grip=rect(&h,A::Work(W::Story(Act::Layout(2,Action::ChipGrip))));
    let zone=page(&h).story.regions.borrow().iter().find(|(p,_)|*p==Place::Side).unwrap().1;
    drag(&mut h,Point::new(grip.center_x(),grip.center_y()),Point::new(zone.center_x(),zone.center_y()));
    assert_eq!(page(&h).story.blocks.side,Some(2));
    let state=page(&h).thread_state();
    assert_eq!(state["blocks"]["items"][1]["layout"]["collapsed"],false);
    assert_eq!(state["blocks"]["items"][1]["selected"],2);
    work(&mut h,W::Story(Act::Data(2,true,Command::Row(3))));
    assert_eq!(page(&h).thread_state()["blocks"]["items"][1]["selected"],3);
}
#[test]
fn trace_dock_keeps_the_final_event_clickable(){
    use story::{Act,data::Command,layout::Action,Place};
    let mut packet=data_packet();
    packet["blocks"][1]["content"]["study"]=json!("fused");
    let mut h=open(Boring::open(Some(&packet.to_string())).unwrap());
    let grip=rect(&h,A::Work(W::Story(Act::Layout(2,Action::ChipGrip))));
    let zone=page(&h).story.regions.borrow().iter().find(|(p,_)|*p==Place::Dock).unwrap().1;
    drag(&mut h,Point::new(grip.center_x(),grip.center_y()),Point::new(zone.center_x(),zone.center_y()));
    let final_row=W::Story(Act::Data(2,true,Command::Row(5)));
    assert!(rect(&h,A::Work(final_row)).height>=16.);
    work(&mut h,final_row);
    assert_eq!(page(&h).thread_state()["blocks"]["items"][1]["selected"],5);
}
#[test]
fn trace_study_is_opt_in_and_has_a_single_shared_selector(){
    let mut packet=data_packet();
    let mut block=packet["blocks"][1].clone();
    assert!(block["content"].get("study").is_none());
    packet["blocks"][1]["content"]["study"]=json!("unknown");
    assert!(Boring::open(Some(&packet.to_string())).is_err());
    packet["blocks"][1]["content"]["study"]=json!("tabs");
    block["content"]["study"]=json!("rail");
    block["id"]=json!(48);
    packet["blocks"].as_array_mut().unwrap().push(block);
    assert!(Boring::open(Some(&packet.to_string())).is_err());
}
#[test]
fn ade_trace_drag_filter_search_and_shared_sidebar(){
    use story::{Act,data::Command::*,blocks::Op};
    let mut h=open(Boring::open(Some(&data_packet().to_string())).unwrap());
    let cmd=|op|W::Story(Act::Data(2,false,op));
    let item=|h:&Host<Boring>|page(h).thread_state()["blocks"]["items"][1].clone();
    let a=rect(&h,A::Work(cmd(Range)));
    let at=|u|Point::new(a.x+a.width*u,a.center_y());
    drag(&mut h,at(0.20),at(0.70));
    let range=item(&h)["trace"]["range_ms"].clone();
    assert!(range[0].as_u64().unwrap().abs_diff(2220)<70&&range[1].as_u64().unwrap().abs_diff(7770)<70,"{range}");
    drag(&mut h,at(0.48),at(0.58));
    assert!(item(&h)["trace"]["range_ms"][0].as_u64().unwrap()>3100);
    assert!(!page(&h).hits.iter().any(|(a,_)|*a==A::Work(cmd(Search))));
    work(&mut h,cmd(Row(2)));
    assert!(page(&h).story.blocks.full.is_none());
    assert_eq!(item(&h)["selected"],2);
    work(&mut h,cmd(Row(2)));
    assert_eq!(page(&h).story.blocks.full,Some(2));
    let cmd=|op|W::Story(Act::Data(2,true,op));
    work(&mut h,cmd(Reset));
    work(&mut h,cmd(Alerts));
    assert_eq!(item(&h)["trace"]["visible"],json!([0,2,3]));
    work(&mut h,cmd(Row(2)));
    work(&mut h,cmd(Search));
    send(&mut h,[InputEvent::Key(KeyInput{code:KeyCode::A,text:Some("отмена".into()),mods:ModifierKeys::default(),state:KeyState::Down})]);
    h.advance(0.03);
    assert_eq!(item(&h)["trace"]["visible"],json!([0,2]));
    work(&mut h,cmd(Clear));
    work(&mut h,W::Story(Act::Data(2,true,In)));
    assert_eq!(page(&h).thread_state()["cursor"]["surface"],"modal");
    work(&mut h,W::Story(Act::Block(2,Op::Pin)));
    assert_eq!(page(&h).story.blocks.side,Some(2));
    assert!(!page(&h).hits.iter().any(|(a,_)|*a==A::Work(cmd(Search))));
    assert_eq!(item(&h)["trace"]["range_ms"],json!([2775,8325]));
    assert_eq!(item(&h)["selected"],2);
    work(&mut h,cmd(Row(2)));
    assert_eq!(page(&h).thread_state()["cursor"]["surface"],"sidebar");
    work(&mut h,cmd(Row(2)));
    assert_eq!(page(&h).story.blocks.full,Some(2));
    work(&mut h,cmd(Fold));
    assert_eq!(item(&h)["trace"]["visible"],json!([0]));
    work(&mut h,W::Story(Act::Block(0,Op::Close)));
    assert_eq!(page(&h).story.blocks.side,Some(2));
}
#[test]
fn figures_use_one_model_and_isolate_double_click_from_drag_and_backdrop(){
    use story::{Act,data::Command::Cell,blocks::Op};
    let mut packet=data_packet();
    packet["blocks"].as_array_mut().unwrap().drain(..2);
    let mut h=open(Boring::open(Some(&packet.to_string())).unwrap());
    let act=|op|W::Story(Act::Block(3,op));
    let row=W::Story(Act::Data(3,false,Cell(1)));
    work(&mut h,act(Op::Lift));
    assert!(page(&h).story.blocks.side.is_none());
    work(&mut h,row);work(&mut h,row);
    assert_eq!(page(&h).story.blocks.full,Some(3));
    assert!(page(&h).hits.iter().all(|(a,_)|page(&h).app_layer(*a)=="modal"));
    work(&mut h,act(Op::Numbers));
    work(&mut h,act(Op::RowScale));
    // The same shield spans the resize bezel and the usable backdrop.
    click_at(&mut h,5.,15.);
    assert_eq!(page(&h).story.blocks.full,Some(3));
    let backdrop=(uzor_framework::LayoutPolicy::default().bezel_px+2.,15.);
    assert_eq!(page(&h).over(backdrop),Some(A::Work(act(Op::Shield))));
    click_at(&mut h,backdrop.0,backdrop.1);
    assert!(page(&h).story.blocks.full.is_none());
    let item=&page(&h).thread_state()["blocks"]["items"][0];
    assert_eq!(item["selected"],1);
    assert_eq!(item["series"],json!({"by_row":true,"numbers":false}));
    let r=rect(&h,A::Work(row));
    let zone=page(&h).story.regions.borrow().iter().find(|(p,_)|*p==story::Place::Side).unwrap().1;
    drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(zone.center_x(),zone.center_y()));
    assert_eq!(page(&h).story.blocks.side,Some(3));
    let other=W::Story(Act::Data(3,true,Cell(2)));
    work(&mut h,other);work(&mut h,other);
    assert_eq!(page(&h).story.blocks.full,Some(3));
    send(&mut h,[InputEvent::Key(KeyInput{code:KeyCode::Escape,text:None,mods:ModifierKeys::default(),state:KeyState::Down})]);
    h.advance(0.03);
    assert!(page(&h).story.blocks.full.is_none());
    assert_eq!(page(&h).story.blocks.side,Some(3));
    assert_eq!(page(&h).thread_state()["blocks"]["items"][0]["selected"],2);
}
#[test]
fn ade_float_runs_across_paragraph_ids_and_clears_before_the_next_figure(){
    use story::{Act,data::Command::Cell};
    let mut packet=data_packet();
    packet["blocks"].as_array_mut().unwrap().drain(..2);
    let mut h=open(Boring::open(Some(&packet.to_string())).unwrap());
    let items=page(&h).thread_state()["blocks"]["items"].clone();
    let num=|v:&Value|v.as_f64().unwrap();
    let bar=&items[0]["rect"];
    let heat=&items[4]["rect"];
    let full=num(&items[1]["rect"][2]);
    assert!(num(&bar[2])<full);
    for index in [1,2,3]{
        let lines=items[index]["lines"].as_array().unwrap();
        let row=&lines[0];
        assert!(num(&row[0])+num(&row[2])<num(&bar[0]));
    }
    assert!(num(&heat[1])>=num(&bar[1])+num(&bar[3]));
    assert!(num(&items[6]["lines"][0][0])>=num(&heat[0])+num(&heat[2]));
    for i in [3,7]{
        assert!(!packet["blocks"][i]["content"]["body"].as_str().unwrap().contains('\n'));
        let lines=items[i]["lines"].as_array().unwrap();
        let last=lines.last().unwrap();
        assert_eq!(num(&last[2]),full,"paragraph {i} must regain its measure, saw {lines:?}");
        assert!(num(&last[1])>=num(&items[i-3]["rect"][1])+num(&items[i-3]["rect"][3]));
    }
    work(&mut h,W::Story(Act::Data(3,false,Cell(1))));
    work(&mut h,W::Story(Act::Data(7,false,Cell(8))));
    let after=page(&h).thread_state()["blocks"]["items"].clone();
    assert_eq!(after[0]["selected"],1);
    assert_eq!(after[4]["selected"],8);
}
#[test]
fn companion_uses_space_only_on_request_and_roundtrips_an_explicit_sidebar(){
    use story::{Act,blocks::Op};
    let mut packet=data_packet();
    let mut h=open(Boring::open(Some(&packet.to_string())).unwrap());
    let split=|h:&Host<Boring>|page(h).hits.iter().any(|(a,_)|matches!(a,A::Work(W::Split(1,_))));
    assert!(!split(&h));
    let toggle=W::Story(Act::Block(0,Op::Panel));
    work(&mut h,toggle);assert!(split(&h));
    work(&mut h,toggle);assert!(!split(&h));
    let lift=W::Story(Act::Block(2,Op::Lift));
    work(&mut h,lift);work(&mut h,lift);
    assert_eq!(page(&h).story.blocks.full,Some(2));
    work(&mut h,W::Story(Act::Block(2,Op::Pin)));
    assert!(split(&h));
    work(&mut h,W::Story(Act::Block(0,Op::Close)));
    assert!(!split(&h));
    packet["auto_side"]=json!(false);
    let saved=Boring::open(Some(&packet.to_string())).unwrap().project();
    let h=open(Boring::open(Some(&saved.to_string())).unwrap());
    assert!(split(&h));
}
#[test]
fn plot_double_click_and_scrub_are_distinct_and_keep_the_same_selection(){
    use story::{Act,blocks::Op};
    let mut app=Boring::open(None).unwrap();app.browse("thread-ade").unwrap();
    let mut h=open(app);
    let cmd=|op|W::Story(Act::Block(2,op));
    let r=rect(&h,A::Work(cmd(Op::Scrub)));
    drag(&mut h,Point::new(r.x+12.,r.center_y()),Point::new(r.right()-12.,r.center_y()));
    assert!(page(&h).story.blocks.full.is_none());
    work(&mut h,cmd(Op::Scrub));work(&mut h,cmd(Op::Scrub));
    assert_eq!(page(&h).story.blocks.full,Some(2));
    work(&mut h,cmd(Op::Peak));
    work(&mut h,W::Story(Act::Block(0,Op::Close)));
    assert_eq!(page(&h).thread_state()["blocks"]["items"][1]["selected"],13);
}
#[test]
fn ade_trace_categories_do_not_hide_overlapping_spans(){
    let blocks=story::data::sample();
    let story::blocks::Content::Trace{spans,..}=&blocks[1].content else{panic!()};
    let (indices,lines)=story::data::tracks(spans);
    assert_eq!(lines,5);
    for (i,s) in spans.iter().enumerate(){
        for (j,t) in spans.iter().enumerate().skip(i+1){
            if t.start_ms<s.end()&&s.start_ms<t.end(){assert_ne!(indices[i],indices[j]);}
        }
    }
}
#[test]
fn ade_packet_accepts_inline_png_and_rejects_bad_sources(){
    use base64::{Engine,engine::general_purpose::STANDARD};
    let mut image=vec![];
    let mut encoder=png::Encoder::new(&mut image,2,1);
    encoder.set_color(png::ColorType::Rgb);
    encoder.write_header().unwrap().write_image_data(&[40,50,70,0,1,2]).unwrap();
    let mut input=json!({"format":"uzor.bs.ade/1","heading":"Message","blocks":[
        {"id":5,"content":{"kind":"image","title":"A","src":format!("data:image/png;base64,{}",STANDARD.encode(&image))}},
        {"id":2,"content":{"kind":"web","title":"B","height":110,"html":"<p>Text</p>","fallback":"Text"}}
    ]});
    let app=Boring::open(Some(&input.to_string())).unwrap();
    let saved=app.project();
    assert_eq!(saved,Boring::open(Some(&saved.to_string())).unwrap().project());
    let mut h=open(app);
    work(&mut h,W::Story(story::Act::Block(5,story::blocks::Op::Zoom)));
    assert_eq!(page(&h).thread_state()["blocks"]["lightbox"],5);
    input["blocks"][0]["content"]["src"]=json!("data:image/png;base64,YQ==");
    assert!(Boring::open(Some(&input.to_string())).is_err());
}
#[test]
fn new_canvas_has_one_pixel_seam_and_separate_grip(){
    let mut b=Boring::open(None).unwrap();b.blank();
    let c=b.work.doc.canvas.as_ref().unwrap();
    assert_eq!((c.seam.width,c.seam.gap,c.seam.hit,c.frame.border,c.frame.radius),(1,1,12,0,0));
}
#[test]
fn ade_reorder_is_atomic_and_keeps_instances_by_id(){
    let mut app=Boring::open(None).unwrap();app.browse("thread-ade").unwrap();
    let mut rt=story::blocks::Runtime::default();
    let model=app.work.thread().unwrap().blocks.clone();
    rt.reconcile(&model);
    app.story.blocks=rt;
    let mut blocks=json!(model);
    blocks.as_array_mut().unwrap().reverse();
    let change=|v:&Value,rev:u64|json!({"id":"bs/work/blocks","revision":rev,"blocks":v});
    app.edit(&change(&blocks,0)).unwrap().unwrap();
    assert_eq!(app.thread_state()["blocks"]["items"][0]["id"],7);
    let saved=app.project();
    assert_eq!(Boring::open(Some(&saved.to_string())).unwrap().project(),saved);
    assert!(app.edit(&change(&blocks,0)).unwrap().is_err());
    for bad in [
        json!({"id":2,"content":{"kind":"text","body":"duplicate"}}),
        json!({"id":9,"content":{"kind":"web","url":"file:///bad","height":180,"title":"page","fallback":"text"}}),
        json!({"id":9,"content":{"kind":"web","url":"https://example.test","height":180,"title":"page","fallback":"text","scripts":true}}),
        json!({"id":9,"content":{"kind":"image","title":"bad","src":"data:image/png;base64,AAAA"}}),
        json!({"id":9,"content":{"kind":"plot","title":"bad","unit":"x","values":[5,8],"x":["x"],"initial":0}})
    ]{
        let mut next=blocks.clone();next[0]=bad;
        assert!(app.edit(&change(&next,app.revision)).unwrap().is_err());
        assert_eq!(app.project(),saved);
    }
}
#[test]
fn ade_panel_body_preserves_its_commands_without_a_second_dock_or_frame(){
    let mut recipe=json!({"format":"uzor.bs.ade/1","heading":"In flow",
        "panels":[{"id":11,"name":"Series","kind":"candles"}],
        "blocks":[{"id":7,"flow":"left","content":{"kind":"panel","title":"Series","panel":11,"height":210}},
            {"id":8,"content":{"kind":"text","body":"A paragraph beside the live series."}}]});
    let app=Boring::open(Some(&recipe.to_string())).unwrap();
    let saved=app.project();
    assert_eq!(Boring::open(Some(&saved.to_string())).unwrap().project(),saved);
    let mut h=open(app);
    assert!(!page(&h).hits.iter().any(|(a,_)|matches!(a,A::Work(W::Period(11,_)))));
    work(&mut h,W::Inspect(11,5));work(&mut h,W::Inspect(11,5));
    assert_eq!(page(&h).story.blocks.full,Some(7));
    work(&mut h,W::Period(11,2));
    work(&mut h,W::Story(story::Act::Block(0,story::blocks::Op::Close)));
    assert_eq!(page(&h).work.live[&11].route,2);
    assert!(!page(&h).hits.iter().any(|(a,_)|matches!(a,A::Work(W::Move(11)))));
    assert!(!page(&h).work.canvas.layout.borrow().groups.iter().any(|(id,_)|*id==11));
    let mut items=recipe["blocks"].clone();
    items[0]["flow"]=json!("right");
    h.runtime_mut().app_mut().page.edit_blocks(&json!({"blocks":items})).unwrap();
    h.advance(0.02);
    assert_eq!(page(&h).work.live[&11].route,2);
    let duplicate=recipe["blocks"][0]["content"].clone();
    recipe["blocks"][1]["content"]=duplicate;
    assert!(Boring::open(Some(&recipe.to_string())).is_err());
    for bad in [1,2,3,111]{
        recipe["blocks"][1]["content"]["panel"]=json!(bad);
        assert!(Boring::open(Some(&recipe.to_string())).is_err());
    }
}
#[test]
fn ade_escape_aborts_projection_before_a_late_release(){
    use uzor_framework::PointerInput;
    use uzor::input::MouseButton;
    use story::{Act,blocks::Op};
    let mut app=Boring::open(None).unwrap();app.browse("thread-ade").unwrap();
    let mut h=open(app);
    work(&mut h,W::Story(Act::Block(5,Op::Pace)));
    let r=rect(&h,A::Work(W::Story(Act::Block(5,Op::Lift))));
    let pos=Point::new(r.center_x(),r.center_y());
    let mods=ModifierKeys::default();
    let button=MouseButton::Left;
    let v=page(&h).work.viewport.get();
    let dst=Point::new(v.right()-62.,v.center_y());
    send(&mut h,[PointerInput::Moved{pos,mods},PointerInput::Down{pos,mods,button},
        PointerInput::Moved{pos:dst,mods}].map(InputEvent::Pointer));
    h.advance(0.02);
    assert!(page(&h).thread_state()["blocks"]["phantom"].is_array());
    send(&mut h,[InputEvent::Key(KeyInput{code:KeyCode::Escape,text:None,mods,state:KeyState::Down})]);
    let next=Point::new(dst.x-20.,dst.y-22.);
    send(&mut h,[PointerInput::Moved{pos:next,mods},PointerInput::Up{pos:next,mods,button}].map(InputEvent::Pointer));
    h.advance(0.02);
    let t=page(&h).thread_state();
    assert!(t["blocks"]["phantom"].is_null()&&t["blocks"]["detail"].is_null());
    assert_eq!(t["blocks"]["items"][5]["guest"]["arrival"],"08:54");
}
#[test]
fn feed_paste_opens_only_an_explicit_link_and_keeps_the_rest_of_the_message(){
    let recipe=json!({"format":"uzor.bs.ade/1","heading":"Test","blocks":[
        {"id":1,"content":{"kind":"text","body":"First"}}]});
    let mut h=open(Boring::open(Some(&recipe.to_string())).unwrap());
    send(&mut h,[InputEvent::Paste("https://www.example.net/a?item=2#x".into())]);
    h.advance(0.06);
    let snap=page(&h).thread_state();
    assert_eq!(snap["blocks"]["items"][1]["kind"],"web");
    assert_eq!(snap["blocks"]["items"][1]["active"],true);
    let saved=page(&h).project();
    assert_eq!(saved["app"]["canvas"]["thread"]["blocks"][1]["content"]["url"],"https://www.example.net/a?item=2#x");
    let mut next=open(Boring::open(Some(&saved.to_string())).unwrap());
    next.advance(0.06);
    assert_eq!(page(&next).thread_state()["blocks"]["items"][1]["active"],false);
    send(&mut h,[InputEvent::Paste("См. https://www.example.org/b и подпись".into())]);
    h.advance(0.06);
    send(&mut h,[InputEvent::Key(KeyInput{code:KeyCode::Enter,text:None,mods:ModifierKeys::default(),state:KeyState::Down})]);
    h.advance(0.06);
    let snap=page(&h).thread_state();
    assert_eq!(snap["blocks"]["items"][3]["kind"],"web");
    assert_eq!(snap["blocks"]["items"][4]["kind"],"text");
}
#[test]
fn feed_rejects_non_web_pastes_and_cancelled_drops(){
    let mut app=Boring::open(None).unwrap();app.browse("thread-ade").unwrap();
    let before=app.project();
    let mut h=open(app);
    for raw in ["file:///disk/local","javascript:alert(0)","https://user@site.org/","data:text/plain,b"]{
        send(&mut h,[InputEvent::Paste(raw.into())]);
        h.advance(0.02);
        assert_eq!(page(&h).project(),before);
        send(&mut h,[InputEvent::Key(KeyInput{code:KeyCode::Escape,text:None,mods:ModifierKeys::default(),state:KeyState::Down})]);
        h.advance(0.02);
    }
    let file=uzor_framework::DroppedFile{name:"a.webm".into(),path:None,bytes:None};
    send(&mut h,[InputEvent::Drop(uzor_framework::DropInput::Hovered(file))]);h.advance(0.05);
    assert_eq!(page(&h).thread_state()["blocks"]["file_hover"],true);
    send(&mut h,[InputEvent::Drop(uzor_framework::DropInput::Cancelled)]);h.advance(0.05);
    assert_eq!(page(&h).thread_state()["blocks"]["file_hover"],false);
    assert_eq!(page(&h).project(),before);
}
#[test]
fn media_contract_accepts_only_known_apps_and_bounded_audio(){
    let open=|content:Value|Boring::open(Some(&json!({"format":"uzor.bs.ade/1","heading":"Review",
        "blocks":[{"id":2,"content":content}]}).to_string()));
    assert!(open(json!({"kind":"app","app":"studio","title":"Monitor"})).is_ok());
    assert!(open(json!({"kind":"app","app":"file:///x","title":"Monitor"})).is_err());
    assert!(open(json!({"kind":"web","url":"https://docs.rs/","title":"A","height":280,"fallback":"Open"})).is_ok());
    assert!(open(json!({"kind":"web","url":"file:///bad","title":"A","height":280,"fallback":"Open"})).is_err());
    assert!(open(json!({"kind":"audio","title":"Calls","src":"local","peaks":[0,32,255]})).is_ok());
    assert!(open(json!({"kind":"audio","title":"Calls","src":"local","peaks":vec![5;513]})).is_err());
    assert!(open(json!({"kind":"audio","title":"Calls","src":"data:text/plain;base64,eA=="})).is_err());
}
#[test]
fn keyboard_follows_only_the_focused_guest_across_views(){
    use panels::{Op,Target};
    let raw=json!({"format":"uzor.bs.ade/1","heading":"Read",
        "blocks":[{"id":8,"content":{"kind":"web","title":"A","html":"<input>","height":180,"fallback":"A"}},
            {"id":9,"content":{"kind":"web","title":"B","html":"<input>","height":180,"fallback":"B"}}]});
    let b=Boring::open(Some(&raw.to_string())).unwrap();
    let mut h=open(b);
    h.runtime_mut().app_mut().page.story.blocks.web_focus=Some(8);
    for op in [Op::SideView,Op::FullView,Op::Back,Op::SideView]{
        work(&mut h,W::Surface(Target::Block(8),op));
        assert_eq!(page(&h).story.blocks.web_focus,Some(8));
    }
    work(&mut h,W::Surface(Target::Block(9),Op::SideView));
    assert_eq!(page(&h).story.blocks.web_focus,None);
}
#[test]
fn presentation_changes_keep_the_web_session_and_input_disabled_until_start(){
    use panels::Op;
    let raw=json!({"format":"uzor.bs.ade/1","heading":"Read",
        "blocks":[{"id":8,"content":{"kind":"web","title":"Site","url":"https://docs.rs/","height":250,"fallback":"Load manually"}}]});
    let mut h=open(Boring::open(Some(&raw.to_string())).unwrap());
    for op in [Op::SideView,Op::FullView,Op::Back,Op::SideView]{
        work(&mut h,W::Surface(panels::Target::Block(8),op));
        let item=&page(&h).thread_state()["blocks"]["items"][0];
        assert_eq!(item["active"],false);
        assert_eq!(item["media"]["session"],0);
    }
}
#[test]
fn ade_media_views_keep_seek_and_return_to_the_previous_container(){
    use panels::{Op,Target,Host as Place};
    use story::{Act,blocks::Op as Block};
    let recipe=json!({"format":"uzor.bs.ade/1","heading":"Clip","blocks":[
        {"id":2,"flow":"left","content":{"kind":"video","title":"Scene","src":"uzor:ridge"}},
        {"id":3,"content":{"kind":"text","body":"A paragraph beside the frame."}}
    ]});
    let mut h=open(Boring::open(Some(&recipe.to_string())).unwrap());
    let target=Target::Block(2);
    let panel=|op|W::Surface(target,op);
    let scrub=W::Story(Act::Block(2,Block::Scrub));
    work(&mut h,scrub);
    let time=|h:&Host<Boring>|page(h).thread_state()["blocks"]["items"][0]["time_ms"].as_u64().unwrap();
    let at=time(&h);
    assert!((5800..6200).contains(&at));
    for (op,place) in [(Op::SideView,Place::Right),(Op::FullView,Place::Modal),(Op::Back,Place::Right),
        (Op::SideView,Place::Origin),(Op::FullView,Place::Modal),(Op::Back,Place::Origin)]{
        work(&mut h,panel(op));
        assert_eq!(page(&h).work.doc.face(target).unwrap().container,place);
        assert_eq!(time(&h),at);
        assert_eq!(page(&h).hits.iter().filter(|(a,_)|*a==A::Work(scrub)).count(),1);
    }
}
#[test]
fn ade_web_panel_reflows_without_recreating_the_document(){
    use panels::{Op,Target};
    let mut app=Boring::open(None).unwrap();app.browse("thread-ade").unwrap();
    let guide=app.work.thread().unwrap().blocks.iter().find(|b|b.id==5).unwrap();
    let recipe=json!({"format":"uzor.bs.ade/1","heading":"Guide","blocks":[guide,
        {"id":12,"content":{"kind":"text","body":"Next to the guide."}}],
        "surfaces":[{"target":{"block":5},"settings":{"wrap":"right"}}]});
    let mut h=open(Boring::open(Some(&recipe.to_string())).unwrap());
    let panel=|op|W::Surface(Target::Block(5),op);
    let change=W::Story(story::Act::Block(5,story::blocks::Op::Pace));
    work(&mut h,change);
    for (op,pace) in [(Op::SideView,2),(Op::FullView,0),(Op::Back,1),(Op::SideView,2)]{
        work(&mut h,panel(op));
        assert_eq!(page(&h).thread_state()["blocks"]["items"][0]["guest"]["pace"],pace);
        work(&mut h,change);
    }
}
#[test]
fn ade_native_views_edit_one_itinerary_and_return_to_the_same_flow(){
    use story::{Act,blocks::Op};
    let mut app=Boring::open(None).unwrap();app.browse("thread-ade").unwrap();
    let mut h=open(app);
    let cmd=|op|W::Story(Act::Block(5,op));
    let state=|h:&Host<Boring>|page(h).thread_state()["blocks"]["items"][5]["guest"]["arrival"].clone();
    work(&mut h,cmd(Op::Pace));assert_eq!(state(&h),"08:54");
    work(&mut h,cmd(Op::Expand));work(&mut h,cmd(Op::Rest));assert_eq!(state(&h),"09:14");
    work(&mut h,cmd(Op::Pace));assert_eq!(state(&h),"10:50");
    work(&mut h,cmd(Op::PaceDetail));assert_eq!(state(&h),"09:50");
    work(&mut h,cmd(Op::Back));assert_eq!(state(&h),"09:50");
}
#[test]
fn ade_chart_scrubs_independently_of_caption_drags_and_remains_inline(){
    use story::{Act,Place,blocks::Op};
    let mut app=Boring::open(None).unwrap();app.browse("thread-ade").unwrap();
    let mut h=open(app);
    let action=|op|A::Work(W::Story(Act::Block(2,op)));
    let inline=rect(&h,action(Op::Scrub));
    for (from,to) in [(Op::Lift,Place::Side),(Op::Shift,Place::Dock),(Op::Shift,Place::Text)]{
        let r=rect(&h,action(from));
        let dest=page(&h).story.regions.borrow().iter().find(|(p,_)|*p==to).unwrap().1;
        drag(&mut h,Point::new(r.x+18.,r.center_y()),Point::new(dest.center_x(),dest.center_y()));
        assert_eq!(rect(&h,action(Op::Scrub)),inline);
        assert_eq!(page(&h).story.blocks.spot,to);
        assert_eq!(page(&h).story.blocks.lifting,None);
        if to==Place::Side{
            let r=rect(&h,action(Op::Trace));
            drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(r.right()-1.,r.center_y()));
        }
        assert_eq!(page(&h).thread_state()["blocks"]["items"][1]["selected"],24);
    }
    assert!(page(&h).thread_state()["blocks"]["detail"].is_null());
}
#[test]
fn ade_layout_changes_do_not_reset_the_plot(){
    use story::{Act,blocks::Op};
    let mut app=Boring::open(None).unwrap();app.browse("thread-ade").unwrap();
    let mut h=open(app);
    let r=rect(&h,A::Work(W::Story(Act::Block(2,Op::Scrub))));
    click_at(&mut h,r.x+1.,r.center_y());
    let mut items=page(&h).work.thread().unwrap().blocks.clone();
    items[1].flow=story::blocks::Flow::Left;
    let app=&mut h.runtime_mut().app_mut().page;
    app.edit_blocks(&json!({"blocks":items})).unwrap();
    assert_eq!(app.thread_state()["blocks"]["items"][1]["selected"],0);
    items[1].content=story::blocks::Content::Text{body:"Replaced".into()};
    app.edit_blocks(&json!({"blocks":items})).unwrap();
    assert!(app.thread_state()["blocks"]["items"][1]["selected"].is_null());
}
#[test]
fn ade_virtual_pointer_works_across_overlay_and_side(){
    use story::{Act,blocks::Op};
    let mut app=Boring::open(None).unwrap();app.browse("thread-ade").unwrap();
    let mut h=open(app);
    let op=|id,k|W::Story(Act::Block(id,k));
    let r=rect(&h,A::Work(op(2,Op::Scrub)));
    drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(r.x+1.,r.center_y()));
    assert_eq!(page(&h).thread_state()["blocks"]["items"][1]["selected"],0);
    work(&mut h,op(5,Op::Expand));
    work(&mut h,op(4,Op::Zoom));
    assert_eq!(page(&h).thread_state()["blocks"]["lightbox"],4);
    assert!(!page(&h).hits.iter().any(|(a,_)|*a==A::Work(op(2,Op::Scrub))));
    let b=rect(&h,A::Work(op(4,Op::Shield)));
    click_at(&mut h,b.x+11.,b.center_y());
    assert_eq!(page(&h).thread_state()["blocks"]["lightbox"],Value::Null);
    assert_eq!(page(&h).thread_state()["blocks"]["side"],5);
    work(&mut h,op(0,Op::Close));
    assert_eq!(page(&h).thread_state()["blocks"]["side"],Value::Null);
    assert_eq!(page(&h).thread_state()["blocks"]["items"][1]["selected"],0);
}
fn rect(h:&Host<Boring>,a:A)->Rect{
    page(h).hits.iter().find(|(k,_)|*k==a).unwrap_or_else(||panic!("missing {a:?}: {:?}",page(h).hits.iter().map(|(op,_)|op).take(48).collect::<Vec<_>>())).1
}
fn click(h:&mut Host<Boring>,a:A){
    let r=rect(h,a);
    click_at(h,r.center_x(),r.center_y());
    let p=page(h);
    let mut ids=BTreeSet::new();
    for (a,_) in &p.hits {assert!(ids.insert(a.id(p)),"duplicate {a:?}");}
}
fn work(h:&mut Host<Boring>,op:W){
    click(h,A::Work(op));
    if page(h).work.transition.is_some(){h.advance(0.21);h.advance(0.02);}
}
#[test]
fn scene_widgets_share_the_owner_when_rebuilt(){
    use scenes::Op::*;
    for (key,edit) in [("touch",Bump(0,true)),("mind",Add),("execution",Step)]{
        let mut b=Boring::open(None).unwrap();b.browse(key).unwrap();
        let mut h=open(b);
        assert_eq!(page(&h).scene_state()["embedded"],true);
        work(&mut h,W::Scene(edit));
        let state=page(&h).scene_state();
        assert!(page(&h).work.scene().unwrap().changed());
        for cmd in [Menu,Sub(0),Sub(1),Skin(3)]{work(&mut h,W::Scene(cmd));}
        assert_eq!(page(&h).scene_state()["skin"],"graphite");
        for cmd in [W::Breakdown,W::Rebuild,W::Run,W::Run]{work(&mut h,cmd);}
        assert_eq!(page(&h).scene_state()["data"],state["data"]);
        assert_eq!(page(&h).scene_state()["owner"],state["owner"]);
        assert_eq!(page(&h).scene_state()["skin"],"graphite");
    }
}
#[test]
fn scene_map_drops_respect_ancestry_and_restore_visible_siblings(){
    use scenes::Op::*;
    let mut b=Boring::open(None).unwrap();b.browse("mind").unwrap();
    let mut h=open(b);
    work(&mut h,W::Scene(Sprout));
    let reparent=|h:&mut Host<Boring>,i,j|{
        let get=|k|{let r=rect(h,A::Work(W::Scene(Node(k))));Point::new(r.center_x(),r.center_y())};
        let (a,b)=(get(i),get(j));drag(h,a,b);
    };
    reparent(&mut h,1,2);
    assert_eq!(page(&h).scene_state()["data"]["nodes"][1]["parent"],0);
    reparent(&mut h,2,0);
    assert_eq!(page(&h).scene_state()["data"]["nodes"][2]["parent"],0);
    let sibling=rect(&h,A::Work(W::Scene(Node(1))));
    let point=(sibling.center_x(),sibling.center_y());
    assert_eq!(page(&h).over(point),Some(A::Work(W::Scene(Node(1)))));
    for (op,parent) in [(Undo,1),(Redo,0)]{
        work(&mut h,W::Scene(op));
        assert_eq!(page(&h).scene_state()["data"]["nodes"][2]["parent"],parent);
    }
}
#[test]
fn scene_map_changes_orientation_and_stroke_without_mutating_the_tree(){
    use scenes::Op::*;
    let mut b=Boring::open(None).unwrap();b.browse("mind").unwrap();
    let mut h=open(b);
    let at=|h:&Host<Boring>,i|rect(h,A::Work(W::Scene(Node(i))));
    let child=at(&h,1);
    assert!(child.x>at(&h,0).right());
    for op in [Peer,Axis,Stroke,Color,Tone(1),Strong]{work(&mut h,W::Scene(op));}
    let s=page(&h).scene_state();
    assert!(at(&h,2).y>at(&h,0).bottom());
    assert_eq!(s["data"]["nodes"][2]["parent"],0);
    assert_eq!(s["data"]["nodes"][2]["color"],1);
    assert_eq!(s["data"]["nodes"][2]["strong"],true);
    assert_eq!(s["data"]["stroke"],1);
    work(&mut h,W::Scene(Color));
    work(&mut h,W::Scene(Outside(1)));
    assert_eq!(page(&h).scene_state()["data"],s["data"]);
}
#[test]
fn scene_split_keeps_style_and_undo_restores_the_original_edge(){
    use scenes::Op::*;
    let mut b=Boring::open(None).unwrap();b.browse("reroute").unwrap();
    let mut h=open(b);
    for op in [Edge(0),Stroke,Color,Tone(2),Insert,Shape(2)]{work(&mut h,W::Scene(op));}
    let s=page(&h).scene_state();
    assert_eq!(s["data"]["nodes"][2]["shape"],2);
    assert_eq!(s["data"]["edges"][0]["ends"],json!([0,2]));
    assert_eq!(s["data"]["edges"][1]["ends"],json!([2,1]));
    for i in 0..2{
        assert_eq!(s["data"]["edges"][i]["color"],2);
        assert_eq!(s["data"]["edges"][i]["stroke"],0);
    }
    work(&mut h,W::Scene(Undo));
    assert_eq!(page(&h).scene_state()["data"]["edges"][0]["ends"],json!([0,1]));
    for op in [Redo,Edge(0)]{work(&mut h,W::Scene(op));}
    let move_end=|h:&mut Host<Boring>,i|{
        let p=rect(h,A::Work(W::Scene(End(false))));
        let q=rect(h,A::Work(W::Scene(Node(i))));
        drag(h,Point::new(p.center_x(),p.center_y()),Point::new(q.center_x(),q.center_y()));
    };
    move_end(&mut h,0);
    assert_eq!(page(&h).scene_state()["data"]["edges"][0]["ends"],json!([0,2]));
    move_end(&mut h,1);
    assert_eq!(page(&h).scene_state()["data"]["edges"][0]["ends"],json!([0,1]));
    work(&mut h,W::Scene(Undo));
    assert_eq!(page(&h).scene_state()["data"]["edges"][0]["ends"],json!([0,2]));
}
#[test]
fn scene_menu_and_two_dialogs_have_exclusive_input(){
    use scenes::Op::*;
    let mut b=Boring::open(None).unwrap();b.browse("execution").unwrap();
    let mut h=open(b);
    for cmd in [Step,Menu,Sub(0),Sub(1)]{work(&mut h,W::Scene(cmd));}
    for depth in (1..=3).rev(){
        assert_eq!(page(&h).scene_state()["menu"].as_array().unwrap().len(),depth);
        work(&mut h,W::Scene(Outside(1)));
    }
    for cmd in [Expand,Reset]{work(&mut h,W::Scene(cmd));}
    for depth in [2,1]{
        assert_eq!(page(&h).scene_state()["modal"],depth);
        assert!(!page(&h).hits.iter().any(|(op,_)|*op==A::Work(W::Scene(Step))));
        work(&mut h,W::Scene(Outside(0)));
    }
    assert_eq!(page(&h).scene_state()["data"]["steps"],1);
    assert_eq!(page(&h).scene_state()["modal"],0);
}
#[test]
fn inline_studies_share_one_owner_through_pin_modal_and_rebuild(){
    use inplace::Op::*;
    for (key,origin,edit) in [("mini",Trend(1),Next),("events",Annotation,Note),("inline-value",Weight(0),Increase)]{
        let mut b=Boring::open(None).unwrap();
        b.browse(key).unwrap();
        let mut h=open(b);
        let state=|h:&Host<Boring>|page(h).inline_state();
        let a=A::Work(W::Inline(origin));
        assert_eq!(state(&h)["embedded"],true,"{key}");
        let r=rect(&h,a);
        let zone=state(&h)["drop"].clone();
        let dest=Point::new(zone[0].as_f64().unwrap()+14.,zone[1].as_f64().unwrap()+61.);
        drag(&mut h,Point::new(r.center_x(),r.center_y()),dest);
        assert_eq!(state(&h)["pinned"],true,"{key} {r:?} {dest:?}");
        let before=state(&h)["data"].clone();
        work(&mut h,W::Inline(edit));
        let changed=state(&h)["data"].clone();
        assert_ne!(before,changed);
        rect(&h,a);
        work(&mut h,W::Inline(Expand));
        assert_eq!(state(&h)["full"],true);
        assert!(!page(&h).hits.iter().any(|(op,_)|*op==a));
        send(&mut h,[InputEvent::Key(KeyInput{code:KeyCode::Escape,text:None,
            mods:ModifierKeys::default(),state:KeyState::Down})]);
        h.advance(0.04);
        assert_eq!(state(&h)["full"],false);
        assert_eq!(state(&h)["pinned"],true);
        work(&mut h,W::Inline(Unpin));
        assert_eq!(state(&h)["pinned"],false);
        assert_eq!(state(&h)["data"],changed);
        work(&mut h,W::Breakdown);
        work(&mut h,W::Rebuild);
        work(&mut h,W::Run);
        assert_eq!(state(&h)["embedded"],false);
        assert_eq!(state(&h)["data"],changed);
        work(&mut h,W::Run);
        assert_eq!(state(&h)["embedded"],true);
        assert_eq!(state(&h)["data"],changed);
    }
}
#[test]
fn inline_study_preserves_authored_surfaces_and_explicit_connections(){
    let mut b=Boring::open(None).unwrap();b.browse("inline-value").unwrap();
    b.apply_work(W::Run);
    b.inline_command(inplace::Op::More);
    let value=b.inline_state()["data"].clone();
    assert_eq!(b.work.doc.panels[1].source,Some(1));
    b.inline_command(inplace::Op::Expand);
    assert!(patch_panels(&mut b,json!([{"target":{"panel":2},"reset":true}])).is_err());
    b.inline_command(inplace::Op::Close);
    patch_panels(&mut b,json!([{"target":{"panel":2},"set":{"identity":"title","edge":"line"}}])).unwrap();
    b.apply_work(W::Run);
    assert!(!b.work.folded_study());
    assert_eq!(b.inline_state()["data"],value);
    let mut restored=Boring::open(Some(&b.project().to_string())).unwrap();
    restored.play();
    assert!(!restored.work.folded_study());
    assert_eq!(restored.work.doc.panels[1].source,Some(1));
}
#[test]
fn inline_double_click_does_not_replace_the_month_selected_in_the_inspector(){
    use inplace::Op::*;
    let mut b=Boring::open(None).unwrap();b.browse("mini").unwrap();
    let mut h=open(b);
    for op in [Pin,Next]{work(&mut h,W::Inline(op));}
    let prior=page(&h).inline_state();
    assert_eq!(prior["data"]["period"],4);
    let r=rect(&h,A::Work(W::Inline(Trend(0))));
    for _ in 0..2{click_at(&mut h,r.center_x(),r.center_y());}
    assert!(page(&h).inline_full());
    assert_eq!(page(&h).inline_state()["data"],prior["data"]);
    work(&mut h,W::Inline(Backdrop(0)));
    assert_eq!(page(&h).inline_state(),prior);
}
#[test]
fn inline_projection_respects_layout_edits_and_releases_outside(){
    use inplace::Op::*;
    let mut b=Boring::open(None).unwrap();b.browse("mini").unwrap();
    let mut h=open(b);
    let r=rect(&h,A::Work(W::Inline(Trend(0))));
    drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(1.,1.));
    let state=page(&h).inline_state();
    assert_eq!(state["ghost"],false);
    assert_eq!(state["pinned"],false);
    work(&mut h,W::Run);
    work(&mut h,W::Add(6));
    work(&mut h,W::Run);
    assert_eq!(page(&h).inline_state()["embedded"],false);
    assert!(page(&h).work.doc.panels.iter().any(|p|p.kind==6));
}
#[test]
fn live_message_keeps_one_model_across_reparenting(){
    use story::{Act,Place};
    let mut app=Boring::open(None).unwrap();app.browse("thread").unwrap();
    let mut h=open(app);
    for a in [Act::Period,Act::Metric,Act::Row(2)]{work(&mut h,W::Story(a));}
    for target in [Place::Side,Place::Dock,Place::Text]{
        let r=rect(&h,A::Work(W::Story(Act::Grip)));
        let dest=page(&h).story.regions.borrow().iter().rev().find(|(p,_)|*p==target).unwrap().1;
        drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(dest.center_x(),dest.center_y()));
        let t=page(&h).work.thread().unwrap();
        assert_eq!((t.place,t.widget,t.period,t.metric,t.row),(target,3,1,1,2));
        assert_eq!(page(&h).hits.iter().filter(|(a,_)|*a==A::Work(W::Story(Act::Grip))).count(),1);
        let reopened=Boring::open(Some(&page(&h).project().to_string())).unwrap();
        assert_eq!(reopened.work.thread(),Some(t));
    }
    work(&mut h,W::Story(Act::Reader(0)));
    work(&mut h,W::Story(Act::Reader(3)));
    work(&mut h,W::Story(Act::Row(1)));
    work(&mut h,W::Story(Act::Dismiss));
    assert_eq!(page(&h).work.thread().unwrap().row,1);
    let mut broken=page(&h).project();
    broken["app"]["canvas"]["thread"]["row"]=json!(9);
    assert!(Boring::open(Some(&broken.to_string())).is_err());
}
#[test]
fn message_wraps_a_link_and_opens_it_only_on_request(){
    let mut app=Boring::open(None).unwrap();app.browse("thread").unwrap();
    let mut h=open(app);
    work(&mut h,W::Compose(1));
    assert!(matches!(page(&h).work.typing,Some((W::Compose(1),_))));
    for (code,text) in [(KeyCode::A,Some("Тест **ссылки** [источник](https://example.invalid/page) в сообщении".to_owned())),(KeyCode::Enter,None)]{
        send(&mut h,[InputEvent::Key(KeyInput{code,text,mods:ModifierKeys::default(),state:KeyState::Down})]);
        h.advance(0.02);
    }
    h.advance(0.06);
    let chat=&page(&h).work.live[&1];
    assert_eq!(chat.messages.len(),1,"draft {:?}",chat.draft);
    assert!(chat.messages[0].1.contains("https://"),"{:?}",chat.messages);
    assert!(page(&h).thread_state()["reader"].is_null());
    assert!(page(&h).hits.iter().any(|(a,_)|*a==A::Work(W::Story(story::Act::Reader(10)))),"{}",page(&h).thread_state());
    work(&mut h,W::Story(story::Act::Reader(10)));
    assert_eq!(page(&h).thread_state()["reader"],10);
    work(&mut h,W::Story(story::Act::Dismiss));
    assert!(page(&h).thread_state()["reader"].is_null());
}
#[test]
fn style_editor_updates_all_split_levels_and_the_next_split(){
    let mut app=Boring::open(None).unwrap();app.browse("thin").unwrap();
    let mut h=open(app);
    for a in [W::Run,W::Style,W::LayoutStyle,W::Fitting(0,0),W::Fitting(1,2),W::Fitting(2,0),W::Outside(1)]{work(&mut h,a);}
    let c=page(&h).work.doc.canvas.as_ref().unwrap();
    let Some(canvas::Tile::Split{seam,second,..})=&c.root else{panic!()};
    let canvas::Tile::Split{seam:inner,..}=second.as_ref()else{panic!()};
    for s in [&c.seam,seam,inner]{assert_eq!((s.width,s.gap,s.hit,s.fold_on_drag),(0,0,20,true));}
    assert!(page(&h).review()["round_trip"].as_bool().unwrap());
}
#[test]
fn attachment_shields_the_chat_and_returns_to_the_same_document(){
    use story::Act;
    for key in ["thread-report","thread-board"]{
        let mut b=Boring::open(None).unwrap();b.browse(key).unwrap();
        let mut h=open(b);
        let doc=page(&h).project();
        work(&mut h,W::Story(Act::Preview));
        assert_eq!(page(&h).thread_state()["preview"],true);
        assert!(page(&h).hits.iter().all(|(a,_)|!matches!(a,A::Work(W::Story(Act::Preview)|W::Compose(_)))));
        work(&mut h,W::Story(Act::Section(1)));
        assert_eq!(page(&h).thread_state()["section"],1);
        work(&mut h,W::Story(Act::Fit));
        assert_eq!(page(&h).thread_state()["section"],Value::Null);
        let b=rect(&h,A::Work(W::Story(Act::Dismiss)));
        click_at(&mut h,b.x+9.,b.y+9.);
        assert_eq!(page(&h).thread_state()["preview"],false);
        assert_eq!(page(&h).project(),doc);
        assert_eq!(Boring::open(Some(&doc.to_string())).unwrap().project(),doc);
    }
}

#[test]
fn live_measurements_toggle_without_changing_the_project(){
    let mut h=open(Boring::open(None).unwrap());
    work(&mut h,W::Example);
    let before=page(&h).project();
    work(&mut h,W::Breakdown);
    work(&mut h,W::Measure);
    let m=page(&h).meter.get(false).unwrap();
    assert_eq!(m["overlay"],true);
    let seam=m["seams"].as_array().unwrap().iter().find(|t|t["path"]=="left").unwrap();
    assert_eq!(seam["id"],"bs/work/resize/left");
    assert!(seam["hit_px"].as_f64().unwrap()>=7.);
    assert_eq!(page(&h).work.overlay,Overlay::None);
    assert!(m["targets"].as_array().unwrap().iter().any(|t|t["id"]=="bs/work/measure"&&t["center"]==true));
    work(&mut h,W::Measure);
    assert!(page(&h).meter.get(false).is_err());
    assert_eq!(page(&h).project(),before);
}

#[test]
fn settings_backdrop_dismisses_without_changing_the_project(){
    let mut h=open(Boring::open(None).unwrap());
    work(&mut h,W::Example);
    let before=page(&h).project();
    work(&mut h,W::Style);
    assert_eq!(page(&h).work.overlay,Overlay::Style);
    work(&mut h,W::Outside(2));
    assert_eq!(page(&h).work.overlay,Overlay::None);
    assert_eq!(page(&h).project(),before);
}

#[test]
fn widget_input_and_project_round_trip(){
    use uzor_office::calculator::Key;
    let mut h=open(Boring::open(None).unwrap());
    work(&mut h,W::Add(6));
    for k in [Key::Digit(7),Key::Add,Key::Digit(5),Key::Equal]{
        work(&mut h,W::Key(1,crate::pocket::Action::Input(k)));
    }
    assert_eq!(page(&h).work.live[&1].pocket.calculator.expression(),"12");
    work(&mut h,W::Add(5));
    work(&mut h,W::Write(2));
    for (code,text) in [(KeyCode::A,Some("Тест".to_string())),(KeyCode::Enter,None)]{
        send(&mut h,[InputEvent::Key(KeyInput{code,text,mods:ModifierKeys::default(),state:KeyState::Down})]);
        h.advance(0.02);
    }
    let doc=page(&h).project();
    assert_eq!(doc["app"]["panels"][1]["text"],"Тест");
    let restored=Boring::open(Some(&doc.to_string())).unwrap();
    assert_eq!(restored.project(),doc);
    assert_ne!(restored.work.live[&1].pocket.calculator.expression(),"12");
}

#[test]
fn resize_and_filter_with_pointer_then_undo(){
    let mut h=open(Boring::open(None).unwrap());
    work(&mut h,W::Example);
    let b=page(&h).work.viewport.get();
    let r=rect(&h,A::Work(W::Ratio(1)));
    drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(b.x+b.width*0.32,r.center_y()));
    assert_eq!(page(&h).work.doc.sizes[0],32);
    let r=rect(&h,A::Work(W::Slide(2)));
    drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(r.x+r.width*0.73,r.center_y()));
    assert_eq!(page(&h).work.filter(1),73);
    assert_eq!(page(&h).state()["work"]["panels"][0]["count"],2);
    work(&mut h,W::Undo);
    assert_eq!(page(&h).work.filter(1),30);
    work(&mut h,W::Project);
    work(&mut h,W::Store);
    work(&mut h,W::Project);
    work(&mut h,W::New);
    work(&mut h,W::Project);
    work(&mut h,W::Restore);
    assert_eq!(page(&h).work.doc.panels.len(),4);
}

#[test]
fn cycle_rejection_delete_and_stale_edits(){
    let mut p=Boring::open(None).unwrap();
    p.example();
    let mut doc=p.project();
    doc["app"]["panels"][0]["from"]=json!(4);
    assert!(Boring::open(Some(&doc.to_string())).is_err());
    p.activate(A::Work(W::Remove));
    assert!(p.work.doc.panels.iter().all(|q|q.source.is_none()));
    p.activate(A::Work(W::Undo));
    assert_eq!(p.work.doc.get(3).unwrap().source,Some(1));
    assert!(p.edit(&json!({"revision":0,"id":"bs/work/run"})).unwrap().is_err());
    assert_eq!(p.query("bs-project",&Value::Null).unwrap().unwrap(),p.project());
}

#[test]
fn studio_observation_reports_real_changes_and_is_read_only(){
    let mut h=open(Boring::open(None).unwrap());
    let before=page(&h).vision(&json!({})).unwrap();
    let params=json!({"previous":before["token"]});
    let same=page(&h).vision(&params).unwrap();
    assert_eq!(same["areas"],json!([]));
    work(&mut h,W::Example);
    let p=page(&h);
    let state=p.state();
    let after=p.vision(&params).unwrap();
    assert!(after["areas"].as_array().unwrap().iter().any(|r|r["controls"].to_string().contains("bs/work/panel/")));
    assert_eq!(state,p.state());
    assert!(p.vision(&json!({"previous":[]})).is_err());
    let viewport=p.work.viewport.get();
    let mut map=Vec::new();
    uzor_export::render_to_rgba(&take::spec(900,600),|scene|{
        map=p.paint_project(scene,Rect::new(50.,40.,820.,540.));
    }).unwrap();
    let (png,hits)=p.png(Rect::new(0.,0.,900.,600.),None).unwrap();
    assert_eq!(&png[..8],b"\x89PNG\r\n\x1a\n");
    assert!(!hits.is_empty());
    assert!(map.iter().all(|(id,r)|id.starts_with("bs/work/")&&r.x>=50.&&r.right()<=870.));
    assert_eq!(p.work.viewport.get(),viewport);
}

#[test]
fn atlas_recipes_open_from_their_group_and_round_trip(){
    let mut seen=BTreeSet::new();
    for (i,c) in atlas::CASES.iter().enumerate(){
        assert!(seen.insert(c.key));
        let mut h=open(Boring::open(None).unwrap());
        work(&mut h,W::Atlas);work(&mut h,W::Family(c.group));work(&mut h,W::Case(i));
        let doc=page(&h).project();
        assert_eq!(doc["app"]["study"],c.key);
        assert!(page(&h).work.doc.panels.len()>=2);
        assert_eq!(Boring::open(Some(&doc.to_string())).unwrap().project(),doc);
        if i==28{
            let r=rect(&h,A::Work(W::Object(1,1)));
            let dest=rect(&h,A::Work(W::Object(1,4)));
            drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(dest.center_x(),dest.center_y()));
            assert_eq!(page(&h).work.live[&1].stage[1],Some(2));
            assert_eq!(page(&h).work.route(2),1);
        }
        if i==43{
            let r=rect(&h,A::Work(W::Scrub(1)));
            drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(r.right()-2.,r.center_y()));
            assert_eq!(page(&h).work.route(2),5);
        }
    }
}


#[test]
fn editor_is_a_complete_page_without_a_device_or_guest(){
    let mut h=open(Boring::open(None).unwrap());
    assert_eq!(page(&h).state()["app"],"boring");
    assert!(page(&h).query("hs-guest",&Value::Null).is_none());
    assert!(page(&h).query("bs-guest",&Value::Null).is_none());
    for op in [W::New,W::Project,W::Close,W::Gallery,W::Close,W::Style,W::Chrome]{
        work(&mut h,op);
        for (a,_) in &page(&h).hits{
            assert!(matches!(a,A::Work(_)));
            assert!(!matches!(a,A::Work(W::Devices|W::Shell|W::Study|W::Target(_)|W::Browser)));
        }
    }
}

#[test]
fn legacy_host_slots_are_inert_in_saved_projects(){
    let mut page=Boring::open(None).unwrap();
    page.activate(A::Work(W::Pattern(7)));
    page.work.set_slot(1,13);
    let mut project=page.project();
    for (i,key) in [(1,"suite"),(17,"host"),(18,"devices")]{project["app"]["bands"][i]=json!(key);}
    let restored=Boring::open(Some(&project.to_string())).unwrap().project();
    for i in [1,17,18]{assert_eq!(restored["app"]["bands"][i],"empty");}
    assert_eq!(restored["app"]["panels"],project["app"]["panels"]);
}

#[test]
fn live_collection_preserves_the_original_and_uses_real_panels(){
    let mut h=open(Boring::open(None).unwrap());
    work(&mut h,W::Example);
    let original=page(&h).project();
    work(&mut h,W::Gallery);
    for (i,sample) in collection::SAMPLES.iter().enumerate(){
        work(&mut h,W::Pick(i));
        assert_eq!(page(&h).state()["template"],sample.key);
        assert_eq!(page(&h).review()["round_trip"],true);
        assert!(page(&h).hits.iter().any(|(a,_)|a.id(page(&h)).contains("/panel/")));
    }
    work(&mut h,W::Close);
    assert_eq!(page(&h).project(),original);
    work(&mut h,W::Gallery);
    assert_eq!(page(&h).review()["check"]["met"],false);
    work(&mut h,W::Mismatch(1));
    assert_eq!(page(&h).review()["check"]["met"],true);
    assert_eq!(page(&h).work.route(2),1);
    work(&mut h,W::Entry(2,5));
    assert_eq!(page(&h).work.route(1),5);
    work(&mut h,W::Breakdown);
    work(&mut h,W::Rebuild);
    assert_eq!(page(&h).work.route(1),5);
    work(&mut h,W::Run);
    assert!(page(&h).work.edit);
    assert_eq!(page(&h).work.route(1),5);
    work(&mut h,W::Undo);
    assert_eq!(page(&h).project(),original);
}

#[test]
fn reference_gestures_change_shared_state_in_both_directions(){
    let mut b=Boring::open(None).unwrap();
    b.browse("daily-payments").unwrap();
    let mut h=open(b);
    let r=rect(&h,A::Work(W::Scrub(1)));
    drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(r.right()-2.,r.center_y()));
    assert_eq!(page(&h).work.route(2),5);
    work(&mut h,W::Fit(2));
    assert_eq!(page(&h).work.zoom,Some(2));
    work(&mut h,W::Entry(2,1));
    work(&mut h,W::Fit(2));
    assert_eq!(page(&h).work.route(1),1);
    work(&mut h,W::Pick(3));
    let r=rect(&h,A::Work(W::Slide(2)));
    drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(r.x+r.width*0.75,r.center_y()));
    assert_eq!(page(&h).work.parameter(1),(2,75));
    assert_eq!(page(&h).review()["check"]["met"],true);
    let r=rect(&h,A::Work(W::Adjust(1)));
    let bounds=page(&h).work.live[&1].board.get().unwrap();
    drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(r.center_x(),bounds.center_y()));
    assert_eq!(page(&h).work.parameter(2),(2,50));
    assert_eq!(page(&h).review()["check"]["met"],false);
    let app=page(&h).project();
    let restored=Boring::open(Some(&app.to_string())).unwrap();
    assert_eq!(restored.work.parameter(1),(2,50));
}

#[test]
fn agent_composition_is_versioned_atomic_and_keeps_drafts(){
    let mut b=Boring::open(None).unwrap();
    b.example();
    let mut recipe=b.work.doc.json();
    recipe["panels"][2]["from"]=Value::Null;
    let edit=json!({"id":"bs/work/compose","revision":b.revision,"app":recipe});
    let result=b.edit(&edit).unwrap().unwrap();
    assert_eq!(result["nodes"][2]["issue"],"missing_input");
    assert_eq!(result["issues"],1);
    assert!(b.edit(&edit).unwrap().is_err());
    let before=b.project();
    recipe["panels"][2]["from"]=json!(3);
    let invalid=json!({"id":"bs/work/compose","revision":b.revision,"app":recipe});
    assert!(b.edit(&invalid).unwrap().is_err());
    assert_eq!(before,b.project());
    b.work.apply(W::Pattern(0),&b.jobs);
    let id=b.work.focus;
    b.work.live.get_mut(&id).unwrap().draft="draft".into();
    let mut recipe=b.work.doc.json();
    recipe["panels"][0]["zone"]=json!("bottom");
    b.replace_app(&recipe).unwrap();
    b.replace_app(&recipe).unwrap();
    assert_eq!(b.work.focus,id);
    assert_eq!(b.work.live[&id].draft,"draft");
    assert!(b.work.live[&id].messages.is_empty());
}

#[test]
fn public_research_index_separates_sketches_and_portable_examples(){
    let index=atlas::index();
    let rows=index.as_array().unwrap();
    assert_eq!(rows.len(),67);
    assert_eq!(rows.iter().filter(|v|v["status"]=="partial").count(),11);
    assert!(rows.iter().all(|v|v.get("source").is_none()&&!v["gap"].as_str().unwrap().is_empty()));
    let mut b=Boring::open(None).unwrap();
    assert!(b.open_study("unknown").is_err());
    b.open_study("field-pair").unwrap();
    let mut recipe=b.project();
    recipe["app"]["study"]=json!("snip");
    let restored=Boring::open(Some(&recipe.to_string())).unwrap();
    assert_eq!(restored.project()["app"]["study"],"field-pair");
    assert_eq!(collection::catalogue()["widgets"].as_array().unwrap().len(),21);
}

#[test]
fn example_checks_observe_live_state_and_never_treat_an_open_as_a_pass(){
    let mut b=Boring::open(None).unwrap();
    b.browse("stream").unwrap();
    let mut h=open(b);
    for (template,op) in [(4,W::Transfer(1)),(5,W::Room(2,1)),(6,W::Period(1,1)),(7,W::Power(1))]{
        work(&mut h,W::Pick(template));
        assert_eq!(page(&h).review()["check"]["met"],false);
        work(&mut h,op);
        assert_eq!(page(&h).review()["check"]["met"],true);
        work(&mut h,W::Breakdown);
        work(&mut h,W::Rebuild);
        assert_eq!(page(&h).review()["check"]["met"],true);
    }
}

#[test]
fn switching_types_on_undo_does_not_inherit_the_wrong_widget_state(){
    let mut b=Boring::open(None).unwrap();
    b.browse("network").unwrap();
    b.activate(A::Work(W::Run));
    let mut updated=b.work.doc.json();
    updated["panels"][0]["kind"]=json!("register");
    b.replace_app(&updated).unwrap();
    b.work.pick_entry(1,5);
    b.activate(A::Work(W::Undo));
    assert_eq!(b.work.doc.get(1).unwrap().kind,10);
    assert_eq!(b.work.route(1),0);
}

fn canvas_command(b:&mut Boring,ops:Value)->Result<Value,String>{
    b.edit(&json!({"id":"bs/work/canvas","revision":b.revision,"ops":ops})).unwrap()
}

fn split_canvas()->Boring{
    let mut b=Boring::open(None).unwrap();
    b.browse("queue").unwrap();
    canvas_command(&mut b,json!([
        {"op":"reset","name":"Nested"},
        {"op":"add","id":11,"kind":"formula"},
        {"op":"add","id":22,"kind":"line-plot","edge":"right","target":11},
        {"op":"link","id":22,"from":11},
        {"op":"add","id":33,"kind":"note","edge":"bottom","target":22},
        {"op":"split","path":1,"patch":{"side":"first","percent":31,"seam":{"width":1,"gap":1,"hit":16}}},
        {"op":"split","path":3,"patch":{"percent":62,"seam":{"draggable":false,"width":6,"gap":16,"color":"#9d2839"}}},
        {"op":"bar","index":1,"patch":{"items":["pen","clear","undo"]}},
        {"op":"frame","id":22,"patch":{"radius":0,"border":0}},
        {"op":"play","enabled":true}
    ])).unwrap();
    b
}

#[test]
fn canvas_agent_edits_are_atomic_in_play_and_keep_instances(){
    let mut b=split_canvas();
    let initial=b.project();
    let reopened=Boring::open(Some(&initial.to_string())).unwrap();
    assert_eq!(initial,reopened.project());
    assert!(!b.work.edit);
    assert_eq!(b.review()["layout"],"canvas");
    b.work.live.get_mut(&33).unwrap().draft="survive".into();
    let rev=b.revision;
    for edits in [
        json!([{"op":"dock","id":22,"target":22,"edge":"right"}]),
        json!([{"op":"set","patch":{"root":{"first":{"tabs":[22],"active":22}}}}]),
        json!([{"op":"remove","id":33},{"op":"split","path":1,"patch":{"percent":0}}]),
        json!([{"op":"split","path":3,"patch":{"seam":{"color":"red"}}}]),
        json!([{"op":"bar","index":0,"patch":{"feed":"fixed","panel":404}}]),
        json!([{"op":"set","patch":{"bad_key":true}}]),
        json!([{"op":"set","patch":{"chips":{"height":24,"font":19}}}]),
        json!([{"op":"set","patch":{"chips":{"radius":20}}}]),
        json!([{"op":"set","patch":{"chips":{"text":"bad"}}}]),
        json!([{"op":"bar","index":0,"patch":{"height":13}}]),
        json!([{"op":"widget","id":11,"kind":"talk"}])
    ]{
        assert!(canvas_command(&mut b,edits).is_err());
        assert_eq!(b.project(),initial);
        assert_eq!(b.revision,rev);
    }
    canvas_command(&mut b,json!([
        {"op":"dock","id":33,"edge":"tab","target":11},
        {"op":"bar","index":0,"patch":{"feed":"fixed","panel":11}},
        {"op":"set","patch":{"drag":"inside","frame":{"radius":20}}},
        {"op":"focus","id":22}
    ])).unwrap();
    assert_eq!(b.work.bar_owner(0),Some(11));
    assert_eq!(b.work.live[&33].draft,"survive");
    assert_eq!(b.project()["app"]["canvas"]["root"]["first"]["tabs"],json!([11,33]));
    assert_eq!(b.review()["round_trip"],true);
    let stale=json!({"id":"bs/work/canvas","revision":rev,"ops":[{"op":"remove","id":33}]});
    assert!(b.edit(&stale).unwrap().is_err());
    b.activate(A::Work(W::Undo));
    assert_eq!(b.project(),initial);
}

#[test]
fn canvas_pointer_resizes_collapses_docks_and_draws(){
    let mut h=open(split_canvas());
    let app=|h:&Host<Boring>|page(h).project()["app"]["canvas"].clone();
    assert!(!page(&h).hits.iter().any(|(a,_)|*a==A::Work(W::Split(3,false))));
    let r=rect(&h,A::Work(W::Split(1,true)));
    let v=page(&h).work.viewport.get();
    drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(v.x+v.width*0.4,r.center_y()));
    assert_eq!(app(&h)["root"]["percent"],40);
    work(&mut h,W::Rail(1));
    assert_eq!(app(&h)["root"]["mode"],"collapsed");
    assert!(!page(&h).hits.iter().any(|(a,_)|*a==A::Work(W::Move(11))));
    work(&mut h,W::Rail(1));
    work(&mut h,W::Move(11));
    assert_eq!(page(&h).work.bar_owner(0),Some(11));
    work(&mut h,W::ToolAction(0,1));
    assert_eq!(page(&h).work.parameter(22),(11,35));
    let r=rect(&h,A::Work(W::Move(33)));
    drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(v.x+v.width*0.2,v.center_y()));
    assert_eq!(app(&h)["root"]["first"]["tabs"],json!([11,33]));
    let r=rect(&h,A::Work(W::Move(33)));
    drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(v.center_x(),v.bottom()-5.));
    assert_eq!(app(&h)["root"]["axis"],"y");
    assert_eq!(app(&h)["root"]["second"]["tabs"],json!([33]));
    assert_eq!(page(&h).review()["round_trip"],true);
    work(&mut h,W::ToolAction(1,0));
    let r=rect(&h,A::Work(W::Ink));
    assert!(!page(&h).hits.iter().any(|(a,_)|matches!(a,A::Work(W::Move(_)))));
    drag(&mut h,Point::new(r.x+50.,r.y+40.),Point::new(r.right()-45.,r.bottom()-45.));
    assert_eq!(app(&h)["ink"].as_array().unwrap().len(),1);
    work(&mut h,W::ToolAction(1,0));
    work(&mut h,W::ToolAction(1,1));
    assert_eq!(app(&h)["ink"],json!([]));
    work(&mut h,W::Undo);
    assert_eq!(app(&h)["ink"].as_array().unwrap().len(),1);
    assert_eq!(page(&h).review()["round_trip"],true);
}

#[test]
fn canvas_limits_and_live_patch_preserve_replayable_documents(){
    let mut b=Boring::open(None).unwrap();
    let mut ops=vec![json!({"op":"reset","name":"Many tabs"}),json!({"op":"add","kind":"note","id":1})];
    for id in 2..=24{ops.push(json!({"op":"add","kind":"note","id":id,"target":1,"edge":"tab"}));}
    canvas_command(&mut b,json!(ops)).unwrap();
    let app=b.project();
    assert_eq!(b.review()["round_trip"],true);
    assert!(canvas_command(&mut b,json!([{"op":"add","kind":"bars","id":25,"edge":"top"}])).is_err());
    b.activate(A::Work(W::Layout(4)));
    assert_eq!(app,b.project());
    b.activate(A::Work(W::Remove));
    assert_eq!(b.work.doc.panels.len(),23);
    assert_eq!(b.review()["round_trip"],true);
    b.activate(A::Work(W::Undo));
    assert_eq!(b.work.doc.panels.len(),24);
    let cloned=Boring::open(Some(&b.project().to_string())).unwrap();
    assert_eq!(cloned.review()["round_trip"],true);
}

#[test]
fn canvas_hover_and_drop_policies_run_on_the_virtual_pointer(){
    use uzor_framework::PointerInput;
    let mut b=split_canvas();
    canvas_command(&mut b,json!([
        {"op":"bar","index":0,"patch":{"visibility":"hover","reactive":false}},
        {"op":"split","path":1,"patch":{"mode":"hover"}},
        {"op":"frame","id":22,"patch":{"header":"hover"}},
        {"op":"set","patch":{"shell":false,"drag":"inside"}}
    ])).unwrap();
    let mut h=open(b);
    let hover=|h:&mut Host<Boring>,x,y|{
        send(h,[InputEvent::Pointer(PointerInput::Moved{pos:Point::new(x,y),mods:ModifierKeys::default()})]);
        h.advance(0.02);h.advance(0.02);
    };
    hover(&mut h,680.,400.);
    assert_eq!(page(&h).canvas_state()["toolbars"][0]["expanded"],false);
    hover(&mut h,680.,5.);
    assert_eq!(page(&h).canvas_state()["toolbars"][0]["expanded"],true);
    hover(&mut h,680.,400.);
    let r=rect(&h,A::Work(W::Rail(1)));
    hover(&mut h,r.center_x(),r.center_y());
    assert_eq!(page(&h).canvas_state()["rails"][0]["expanded"],true);
    hover(&mut h,900.,150.);
    assert_eq!(page(&h).canvas_state()["rails"][0]["expanded"],false);
    assert!(page(&h).hits.iter().any(|(a,_)|*a==A::Work(W::Move(22))));
    let r=rect(&h,A::Work(W::Move(33)));
    let before=page(&h).project();
    drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(0.,260.));
    assert_eq!(before,page(&h).project());
    assert!(page(&h).work.canvas.target.is_none());
    assert_eq!(page(&h).app_pointer()["capture"],Value::Null);
}

#[test]
fn canvas_header_leaves_widget_actions_available_and_the_active_tab_survives_reload(){
    use uzor_framework::PointerInput;
    let mut b=Boring::open(None).unwrap();
    canvas_command(&mut b,json!([
        {"op":"reset","name":"Toolbar check"},
        {"op":"add","id":13,"kind":"note"},
        {"op":"add","id":14,"kind":"candles","target":13,"edge":"tab"},
        {"op":"add","id":15,"kind":"candles","target":14,"edge":"right"},
        {"op":"frame","id":15,"patch":{"header":"hover"}},
        {"op":"bar","index":1,"patch":{"interactive":false}},
        {"op":"play","enabled":true}
    ])).unwrap();
    let data=b.project();
    let restored=Boring::open(Some(&data.to_string())).unwrap();
    assert_eq!(restored.project(),data);
    let mut h=open(b);
    let p=rect(&h,A::Work(W::Period(15,2)));
    let pos=Point::new(p.center_x(),p.center_y());
    send(&mut h,[InputEvent::Pointer(PointerInput::Moved{pos,mods:ModifierKeys::default()})]);
    h.advance(0.02);
    assert_eq!(page(&h).over((p.center_x(),p.center_y())),Some(A::Work(W::Period(15,2))));
    work(&mut h,W::Period(15,2));
    assert_eq!(page(&h).work.live[&15].route,2);
    assert!(!page(&h).hits.iter().any(|(a,_)|matches!(a,A::Work(W::Band(1)|W::ToolAction(1,_)))));
}

#[test]
fn canvas_focus_toolbar_suspends_for_a_folded_branch_but_fixed_stays_bound(){
    let mut b=split_canvas();
    canvas_command(&mut b,json!([
        {"op":"split","path":1,"patch":{"side":"second"}},
        {"op":"focus","id":33},
        {"op":"bar","index":1,"patch":{"feed":"fixed","panel":11,"items":[]}}
    ])).unwrap();
    let mut h=open(b);
    let state=|h:&Host<Boring>|page(h).canvas_state();
    let before=state(&h);
    assert_eq!(before["toolbars"][0]["owner"],33);
    assert!(before["splits"][1]["aim"].is_null());
    work(&mut h,W::Rail(1));
    let folded=state(&h);
    assert_eq!(folded["focus"],33);
    assert_eq!(folded["toolbars"][0]["owner"],Value::Null);
    assert_eq!(folded["toolbars"][0]["items"],json!([]));
    assert_eq!(folded["toolbars"][1]["owner"],11);
    assert!(folded["splits"][0]["aim"].is_null());
    assert!(!page(&h).hits.iter().any(|(a,_)|matches!(a,A::Work(W::ToolAction(0,_)))));
    work(&mut h,W::Rail(1));
    assert_eq!(state(&h)["toolbars"],before["toolbars"]);
    assert_eq!(state(&h)["chips"],before["chips"]);
}

#[test]
fn canvas_chips_keep_measured_widths_on_hover_and_selection(){
    use uzor_framework::PointerInput;
    let mut b=split_canvas();
    canvas_command(&mut b,json!([
        {"op":"add","id":44,"name":"A","kind":"note","edge":"tab","target":11},
        {"op":"set","patch":{"frame":{"hover_tools":true},"chips":{"width":"content","height":36,"radius":15,"gap":6}}},
        {"op":"bar","index":0,"patch":{"height":30}}
    ])).unwrap();
    let project=b.project();
    assert_eq!(Boring::open(Some(&project.to_string())).unwrap().project(),project);
    let mut h=open(b);
    let tab=|h:&Host<Boring>,id|rect(h,A::Work(W::Move(id)));
    let left=tab(&h,11);
    let right=tab(&h,44);
    assert!(left.width>right.width);
    assert!((right.x-left.right()-6.).abs()<0.1);
    assert!((right.height-36.).abs()<0.1);
    let pos=Point::new(left.center_x(),left.center_y());
    send(&mut h,[InputEvent::Pointer(PointerInput::Moved{pos,mods:ModifierKeys::default()})]);
    h.advance(0.02);h.advance(0.02);
    assert_eq!(left,tab(&h,11));
    assert!(rect(&h,A::Work(W::Hide(44))).x>right.right());
    work(&mut h,W::Move(11));
    assert_eq!(page(&h).work.bar_owner(0),Some(11));
    assert_eq!(right,tab(&h,44));
    let state=page(&h).canvas_state();
    assert_eq!(state["toolbars"][0]["rect"][3],30.);
    assert_eq!(state["chips"][1]["display"],"A");
}

#[test]
fn canvas_four_way_join_resizes_three_splits_with_one_undo(){
    let mut b=Boring::open(None).unwrap();
    canvas_command(&mut b,json!([
        {"op":"reset","name":"Cross"},
        {"op":"add","id":1,"kind":"note"},
        {"op":"add","id":2,"kind":"note","edge":"bottom"},
        {"op":"add","id":3,"kind":"note","edge":"right","target":1},
        {"op":"add","id":4,"kind":"note","edge":"right","target":2},
        {"op":"split","path":1,"patch":{"seam":{"join":true}}},
        {"op":"play","enabled":true}
    ])).unwrap();
    let mut h=open(b);
    let initial=page(&h).project();
    let v=page(&h).work.viewport.get();
    let r=rect(&h,A::Work(W::Cross(1)));
    let handle=rect(&h,A::Work(W::Split(1,false)));
    assert_eq!(page(&h).over((handle.center_x(),handle.center_y())),Some(A::Work(W::Cross(1))));
    let [x,y]=page(&h).split_aim(1,false).unwrap();
    assert_eq!(page(&h).over((x,y)),Some(A::Work(W::Split(1,false))));
    drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(v.x+v.width*0.36,v.y+v.height*0.65));
    let tree=page(&h).project()["app"]["canvas"]["root"].clone();
    assert_eq!(tree["percent"],65);
    assert_eq!(tree["first"]["percent"],36);
    assert_eq!(tree["second"]["percent"],36);
    work(&mut h,W::Undo);
    assert_eq!(page(&h).project(),initial);
}

#[test]
fn canvas_guide_defers_reflow_and_edge_tab_reopens(){
    use uzor_framework::PointerInput;
    use uzor::input::MouseButton;
    let mut b=split_canvas();
    canvas_command(&mut b,json!([
        {"op":"set","patch":{"drag":"edge_tab"}},
        {"op":"split","path":1,"patch":{"seam":{"preview":"guide"}}}
    ])).unwrap();
    let mut h=open(b);
    let r=rect(&h,A::Work(W::Split(1,true)));
    let v=page(&h).work.viewport.get();
    let pos=Point::new(r.center_x(),r.center_y());
    let mods=ModifierKeys::default();
    let button=MouseButton::Left;
    let next=Point::new(v.center_x(),v.center_y());
    let groups=page(&h).canvas_state()["groups"].clone();
    send(&mut h,[PointerInput::Moved{pos,mods},PointerInput::Down{pos,mods,button},
        PointerInput::Moved{pos:next,mods}].map(InputEvent::Pointer));
    h.advance(0.02);
    assert_eq!(page(&h).canvas_state()["groups"],groups);
    send(&mut h,[InputEvent::Pointer(PointerInput::Up{pos:next,mods,button})]);
    h.advance(0.02);
    assert_ne!(page(&h).canvas_state()["groups"],groups);
    let r=rect(&h,A::Work(W::Move(33)));
    drag(&mut h,Point::new(r.center_x(),r.center_y()),Point::new(v.right()-3.,v.center_y()));
    let root=page(&h).canvas_state()["model"]["root"].clone();
    assert_eq!(root["side"],"second");
    assert_eq!(root["mode"],"collapsed");
    assert_eq!(root["second"]["active"],33);
    work(&mut h,W::Rail(1));
    assert_eq!(page(&h).canvas_state()["model"]["root"]["mode"],"pinned");
}
