use super::{bench::{Bench,Setup},carrier,surface,support::*};
use serde_json::{json,Value};
use std::time::Duration;
use uzor::input::MouseButton;
use uzor_3d::controls::Axes;
use uzor_framework::automation::{self,AutoCmd,AutoReply,AutomationClient,AutomationPort};
use uzor_framework::types::bus::{InputEvent,PointerInput};
use uzor_framework::types::window::{Point,SizePx};
use uzor_framework::{HeadlessHost,RuntimeConfig};

struct Session {
    host:HeadlessHost<Axes,Bench>,
    port:AutomationPort,
    client:AutomationClient,
}

impl Session {
    fn send(&mut self,cmd:AutoCmd) -> AutoReply {
        let job=self.client.call_async(cmd,Duration::from_secs(5));
        self.host.serve_automation(&self.port,0.016);
        automation::block_on(job).unwrap()
    }
    fn input(&mut self,p: PointerInput) {
        let r=self.send(AutoCmd::Input{win:None,events:vec![InputEvent::Pointer(p)]});
        assert!(matches!(r,AutoReply::InputDone{..}));
    }
    fn command(&mut self,cmd:Value) -> Value {
        let reply=self.send(AutoCmd::DevRpc{method:"app-command".into(),params:json!({"cmd":cmd})});
        let AutoReply::DevRpc(Some(Ok(value)))=reply else { panic!("{reply:?}") };
        value
    }
    fn tick(&mut self,seconds:f64) -> Value {
        self.command(json!({"op":"tick","seconds":seconds}))
    }
}

#[test]
fn devcontrol_handle_drives_both_directions_and_tracks_freeze_the_solver() {
    let setup=Setup { design:build(5,32.0).revision().design.clone(),drive:rolling(250),
        frame:carrier(),surface:surface(),bands:super::bands() };
    export("setup.json",&setup);
    let (mut host,_)=HeadlessHost::new(Bench::new(setup).unwrap(),RuntimeConfig::default());
    host.open_window(SizePx::new(960,600),1.0);
    host.advance(0.016);
    host.advance(0.016);
    let (client,port)=automation::channel();
    let mut dev=Session{host,client,port};
    assert!(matches!(dev.send(AutoCmd::Cursor{win:None,visible:Some(true)}),
        AutoReply::Cursor{enabled:true,..}));
    dev.tick(0.2);
    let pos=|x| Point::new(x,300.0);
    dev.input(PointerInput::Down{pos:pos(240.0),button:MouseButton::Left,mods:Default::default()});
    dev.input(PointerInput::Moved{pos:pos(740.0),mods:Default::default()});
    let mut trace=Vec::new();
    for _ in 0..20 { trace.push(dev.tick(0.1)); }
    let forward=trace[19].clone();
    assert_eq!(forward["dragging"],true);
    assert!(forward["sample"]["position_mm"][0].as_f64().unwrap()>255.0);
    assert!(forward["sample"]["gears"].as_array().unwrap().iter().all(|g|g["impulse_ns"].as_f64().unwrap()>0.0));
    let open=dev.command(json!({"op":"shell","show":false}));
    assert_eq!(open["sample"],forward["sample"]);
    assert_eq!(open["shell"],false);
    dev.input(PointerInput::Moved{pos:pos(200.0),mods:Default::default()});
    for _ in 0..22 { trace.push(dev.tick(0.1)); }
    assert!(trace[41]["sample"]["position_mm"][0].as_f64().unwrap() < -10.0);
    dev.input(PointerInput::Up{pos:pos(200.0),button:MouseButton::Left,mods:Default::default()});
    let stop=dev.tick(0.3);
    assert_eq!(stop["dragging"],false);
    for assembly in [false,true] {
        let mut state=dev.command(json!({"op":"track","fraction":0.0,"assembly":assembly,"play":1}));
        for _ in 0..11 { state=dev.tick(1.0); }
        assert_eq!(state["fraction"],1.0);
        assert_eq!(state["sample"],stop["sample"]);
        dev.command(json!({"op":"track","fraction":1.0,"assembly":assembly,"play":-1}));
        for _ in 0..11 {
            state=dev.tick(1.0);
            assert_eq!(state["sample"],stop["sample"]);
            if state["fraction"]==0.0 { break; }
        }
        assert_eq!(state["fraction"],0.0);
    }
    dev.input(PointerInput::Down{pos:pos(420.0),button:MouseButton::Right,mods:Default::default()});
    dev.input(PointerInput::Moved{pos:pos(450.0),mods:Default::default()});
    dev.input(PointerInput::Cancelled);
    let rotated=dev.tick(0.0);
    assert_ne!(rotated["yaw"],stop["yaw"]);
    assert_eq!(rotated["dragging"],false);
    dev.command(json!({"op":"press","newtons":1.0}));
    let loaded=dev.tick(0.5);
    let normal=|i:usize| loaded["sample"]["wheels"][i]["normal_n"].as_f64().unwrap();
    assert!(normal(3)>normal(2) && normal(2)>normal(0));
    assert!((normal(0)+normal(1)+normal(2)+normal(3)-4.3354).abs()<0.005);
    export("devcontrol.json",&trace);
}
