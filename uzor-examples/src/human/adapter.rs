//! Explicit local build selection for the normal Human launcher. The product
//! owns its isolated process. Cases and RPCs cannot select a peer or a binary.
use crate::preview;
use base64::{Engine,engine::general_purpose::STANDARD};
use serde_json::{Value,json};
use std::io::{BufRead,BufReader,Read,Write};
use std::net::{Ipv4Addr,SocketAddr,TcpStream};
use std::sync::mpsc::{self,Receiver,SyncSender};
use std::time::{Duration,Instant};
use uzor::{Rect,render::RenderContext,input::KeyCode};
use uzor_examples::human::{Workspace,WorkspaceInput,WorkspaceOutput,WorkspaceTarget,Product};
use uzor_export::RgbaImage;

#[derive(Clone)]
struct Pin{
    port:u16,slot:String,side:String,identity:Value,case:Value,
}

pub fn selected()->Result<Option<Adapter>,String>{
    let Some(raw)=std::env::var_os("UZOR_HUS_GUEST") else{
        if std::env::var_os("UZOR_HUS_PORT").is_some(){return Err("missing build pin".into());}
        return Ok(None);
    };
    if std::env::var_os("UZOR_HUS_PROTOTYPE").is_some(){return Err("conflicting guest selections".into());}
    let port=std::env::var("UZOR_HUS_PORT").ok().and_then(|s|s.parse::<u16>().ok())
        .filter(|n|*n>0).ok_or("missing loopback port")?;
    let cfg:Value=serde_json::from_str(raw.to_str().ok_or("invalid guest selection")?).map_err(|_|"invalid build pin")?;
    let id=&cfg["identity"];
    if id["kind"]!="native" || ["revision","dirty_fingerprint","build_id","renderer","product"].iter()
        .any(|k|!id[*k].as_str().is_some_and(|s|!s.is_empty() && s.len()<=160 && !s.chars().any(char::is_control))) {
        return Err("select a native guest with product, revision, dirty fingerprint, build and renderer".into());
    }
    let slot=cfg["slot"].as_str().ok_or("missing launcher slot")?;
    let side=cfg["side"].as_str().filter(|s|matches!(*s,"a"|"b")).ok_or("select side a or b")?;
    if ![Product::Mirage,Product::Journal,Product::Market,Product::Hatchery].iter().any(|p|p.id()==slot)
        || cfg["case"]["version"]!=1 || !cfg["case"]["viewport"].is_object(){
        return Err("expected a registered launcher slot and a v1 case".into());
    }
    let pin=Pin{port,slot:slot.into(),side:side.into(),identity:id.clone(),case:cfg["case"].clone()};
    Ok(Some(Adapter{pin,session:None,image:None,data:Value::Null,problem:None,
        point:None,held:false,blocked:false,focused:true,serial:0,generation:0}))
}

struct Snapshot{image:RgbaImage,data:Value}
struct Link{
    tx:SyncSender<Value>,rx:Receiver<Result<Snapshot,String>>,
    size:(u32,u32),pending:usize,start:Instant,
}

fn request(wire:&mut BufReader<TcpStream>,pin:&Pin,mut cmd:Value)->Result<Value,String>{
    cmd["version"]=1.into();
    cmd["images"]=json!(cmd["op"]!="hello");
    writeln!(wire.get_mut(),"{cmd}").map_err(|_|"guest disconnected")?;
    let mut line=Vec::new();
    wire.take(64<<20).read_until(b'\n',&mut line).map_err(|_|"guest timeout or disconnection")?;
    if line.last()!=Some(&b'\n'){return Err("guest disconnected or exceeded reply limit".into());}
    let response:Value=serde_json::from_slice(&line).map_err(|_|"invalid adapter reply")?;
    if response["version"]!=1 || response["identity"]!=pin.identity {
        return Err("stale or different native build".into());
    }
    if response["ready"]!=true || response["synthetic"]!=true || response["effects_mode"]!="record-only"
        || response["input_source"]!="uzor-dev" {
        return Err("guest does not confirm readiness, synthetic input and inert effects".into());
    }
    Ok(response)
}

fn worker(mut pin:Pin,size:(u32,u32),commands:Receiver<Value>,frames:&SyncSender<Result<Snapshot,String>>)->Result<(),String>{
    let timeout=Duration::from_secs(3);
    let addr=SocketAddr::from((Ipv4Addr::LOCALHOST,pin.port));
    let stream=TcpStream::connect_timeout(&addr,timeout).map_err(|_|"isolated adapter unavailable")?;
    stream.set_write_timeout(Some(timeout)).map_err(|e|e.to_string())?;
    stream.set_read_timeout(Some(Duration::from_secs(60))).map_err(|e|e.to_string())?;
    let mut wire=BufReader::new(stream);
    // No action or application clock can advance before the pinned handshake.
    let hello=json!({"op":"hello","input_source":"uzor-dev","effects_mode":"record-only"});
    let first=request(&mut wire,&pin,hello.clone())?;
    let pid=first["process_id"].as_u64().filter(|p|*p>0).ok_or("missing guest process")?;
    let dpr=pin.case["viewport"]["dpr"].as_f64().filter(|v|(0.5..=4.).contains(v)).ok_or("invalid guest DPR")?;
    pin.case["viewport"]["width"]=size.0.into();
    pin.case["viewport"]["height"]=size.1.into();
    let mut cmd=json!({"op":"load","case":pin.case});
    loop{
        let r=request(&mut wire,&pin,cmd)?;
        wire.get_ref().set_read_timeout(Some(timeout)).map_err(|e|e.to_string())?;
        if r["process_id"]!=pid || r["case_id"]!=pin.case["id"] || r["missing"]!=json!([])
            || r["pixels"]["backend"]!=pin.identity["renderer"] || r["dpr"].as_f64()!=Some(dpr) {
            return Err("unverified renderer, session or incomplete guest evidence".into());
        }
        let side=pin.side.as_str();
        let obs=&r[side];
        let index=usize::from(side=="b");
        if !r["events"].is_array() || !r["position"].is_u64() || !r["clocks"][index].is_u64()
            || r["pixels"]["frame_ids"][index].is_null() || obs["window"].is_null()
            || !obs["interaction"]["bounds"].is_array() || !obs["state"].is_object() || obs["truncated"]==true
            || obs["missing"].as_array().is_some_and(|v|!v.is_empty()) {
            return Err("guest did not expose a complete observation".into());
        }
        let bytes=STANDARD.decode(r["images"][side].as_str().ok_or("no guest image")?)
            .map_err(|_|"invalid guest image")?;
        let image=preview::decode_preview(&bytes).ok_or("missing guest pixels")?;
        if image.width!=(size.0 as f64*dpr).round() as u32 || image.height!=(size.1 as f64*dpr).round() as u32
            || r["width"]!=image.width || r["height"]!=image.height {
            return Err("guest image disagrees with device".into());
        }
        let data=json!({"process_id":pid,"window":obs["window"],"observation":obs,
            "seq":r["events"].as_array().map(Vec::len),"position":r["position"],"first":r["first"],
            "t_ms":r["clocks"][index],"frame_id":r["pixels"]["frame_ids"][index],
            "viewport":r["viewport"],"capabilities":first["capabilities"]});
        if frames.send(Ok(Snapshot{image,data})).is_err(){return Ok(());}
        loop{
            match commands.recv_timeout(Duration::from_secs(2)){
                Ok(next)=>{cmd=next;break;}
                Err(mpsc::RecvTimeoutError::Disconnected)=>return Ok(()),
                Err(mpsc::RecvTimeoutError::Timeout)=>{
                    if request(&mut wire,&pin,hello.clone())?["process_id"]!=pid{
                        return Err("guest process replaced".into());
                    }
                }
            }
        }
    }
}

pub struct Adapter{
    pin:Pin,session:Option<Link>,image:Option<preview::Frame>,data:Value,problem:Option<String>,
    point:Option<(f64,f64)>,held:bool,blocked:bool,focused:bool,serial:u64,generation:u64,
}

impl Adapter{
    fn connect(&mut self,size:(u32,u32)){
        self.suspend();
        let (tx,commands)=mpsc::sync_channel(16);
        let (frames,rx)=mpsc::sync_channel(1);
        let pin=self.pin.clone();
        self.generation+=1;
        self.session=Some(Link{tx,rx,size,pending:1,start:Instant::now()});
        std::thread::spawn(move||{
            if let Err(e)=worker(pin,size,commands,&frames){let _=frames.send(Err(e));}
        });
    }

    fn fail(&mut self,e:String){self.suspend();self.problem=Some(e);}

    fn receive(&mut self)->Result<(),String>{
        let Some(link)=&mut self.session else{return Ok(())};
        match link.rx.try_recv(){
            Ok(reply)=>{
                let snapshot=reply?;
                preview::Frame::replace(&mut self.image,snapshot.image)?;
                self.data=snapshot.data;
                link.pending=link.pending.saturating_sub(1);
                Ok(())
            }
            Err(mpsc::TryRecvError::Empty)=>Ok(()),
            Err(_)=>Err("guest disconnected".into()),
        }
    }

    fn queue(&mut self,cmd:Value)->Result<(),String>{
        let link=self.session.as_mut().filter(|_|self.image.is_some()).ok_or("no verified native guest")?;
        link.tx.try_send(cmd).map_err(|_|"guest queue full or disconnected")?;
        link.pending+=1;
        Ok(())
    }

    fn input(&mut self,verb:&str,params:Value,dt:u64)->Result<(),String>{
        self.serial+=1;
        self.queue(json!({"op":"input","side":self.pin.side,"step":{"id":format!("human-{}",self.serial),
            "method":verb,"mode":"spatial","params":params,"dt_ms":dt}}))
    }

    fn pointer(&mut self,i:WorkspaceInput)->Result<(),String>{
        // A press that began before the first verified frame never becomes
        // a click on a widget that appeared underneath the pointer.
        if self.image.is_none() || self.blocked{
            self.blocked=i.down;self.point=i.point;return Ok(());
        }
        if i.overlay || (self.held && i.point.is_none()){
            if self.focused {
                self.input("blur",json!({}),0)?;
                self.held=false;self.focused=false;self.point=None;
            }
            return Ok(());
        }
        let Some((x,y))=i.point else {self.point=None;return Ok(())};
        if !self.focused && !i.down {return Ok(());}
        if !self.focused {self.input("focus",json!({}),0)?;self.focused=true;}
        if self.point!=i.point {self.input("move",json!({"x":x,"y":y}),0)?;}
        if self.held!=i.down {self.input(if i.down{"down"}else{"up"},json!({"x":x,"y":y}),0)?;}
        if i.wheel!=(0.,0.) {self.input("scroll",json!({"x":x,"y":y,"dx":i.wheel.0,"dy":i.wheel.1}),0)?;}
        self.point=i.point;
        self.held=i.down;
        Ok(())
    }
}

impl Workspace for Adapter{
    fn project(&self,c:&mut dyn RenderContext,view:Rect)->bool{
        if let Some(frame)=&self.image{frame.paint(c,view);}
        true
    }
    fn paint(&mut self,c:&mut dyn RenderContext,i:WorkspaceInput)->WorkspaceOutput{
        let mut out=WorkspaceOutput::default();
        if self.pin.slot!=i.product.id(){return out;}
        let size=(i.viewport.width.round() as u32,i.viewport.height.round() as u32);
        if self.problem.is_none() && self.session.as_ref().map(|s|s.size)!=Some(size){self.connect(size);}
        if let Err(e)=self.receive().and_then(|_|self.pointer(i)){self.fail(e);}
        let mut peer=json!({"kind":"native","expected":self.pin.identity,"side":self.pin.side,
            "ready":self.image.is_some(),"failed":self.problem.is_some(),"reason":self.problem,
            "generation":self.generation,"input_source":"uzor-dev","window_focused":self.focused,
            "pending":self.session.as_ref().map_or(0,|s|s.pending),"retained_frames":usize::from(self.image.is_some()),
            "presented_bytes":preview::used(),"limit_bytes":preview::BUDGET});
        if let Some(image)=&self.image{
            image.paint(c,Rect::new(0.,0.,i.viewport.width,i.viewport.height));
            peer["retained_tiles"]=json!(image.count());
            peer["identity"]=self.pin.identity.clone();
            peer["freshness"]="pin-matched".into();
            peer["frame"]=self.data.clone();
            let interaction=&self.data["observation"]["interaction"];
            out.cursor=match interaction["cursor_icon"].as_str(){
                Some("PointingHand")=>uzor::CursorIcon::PointingHand,Some("Text")=>uzor::CursorIcon::Text,
                Some("Grab")=>uzor::CursorIcon::Grab,_=>Default::default(),
            };
            for item in interaction["bounds"].as_array().into_iter().flatten(){
                let Ok([x,y,w,h])=serde_json::from_value::<[f64;4]>(item["clipped"].clone()) else{continue};
                let Some(name)=item["name"].as_str() else{continue};
                if w>0. && h>0.{
                    out.targets.push(WorkspaceTarget{id:name.into(),name:name.into(),rect:Rect::new(x,y,w,h)});
                }
            }
        }else if let Some(link)=&self.session{
            peer["waiting_ms"]=json!(link.start.elapsed().as_millis());
        }
        out.state=json!({"app":self.pin.slot,"peer":peer});
        out
    }

    fn control(&mut self,cmd:&Value)->Result<(),String>{
        let action=cmd["action"].as_str().ok_or("missing guest action")?;
        if action=="reconnect"{self.suspend();return Ok(());}
        if self.session.as_ref().is_none_or(|s|s.pending!=0){return Err("wait for a verified frame".into());}
        match action{
            "reset"|"step"|"replay"=>{
                self.queue(json!({"op":action}))?;
                self.held=false;self.focused=true;
            }
            "blur"|"focus"=>{
                self.input(action,json!({}),0)?;
                self.held=false;self.focused=action=="focus";
            }
            "advance"=>{
                let dt=cmd["dt_ms"].as_u64().filter(|v|*v<=60000).ok_or("invalid guest delay")?;
                self.input("wait",json!({"field":"window","equals":self.data["window"],"timeout_ms":0}),dt)?;
            }
            _=>return Err("unsupported guest operation".into()),
        }
        Ok(())
    }

    fn suspend(&mut self){
        self.session=None;self.image=None;self.data=Value::Null;self.problem=None;
        self.point=None;self.held=false;self.blocked=false;self.focused=true;
    }
    fn key(&mut self,k:&uzor_framework::KeyInput,flyout:bool){
        if flyout||!self.focused||self.image.is_none()||k.state!=uzor_framework::KeyState::Down{return;}
        let result=match k.code{
            KeyCode::Enter|KeyCode::Escape|KeyCode::Tab|KeyCode::Backspace=>
                self.input("key",json!({"key":format!("{:?}",k.code)}),0),
            _=>if let Some(digit)=k.text.as_ref().filter(|s|s.len()==1&&s.as_bytes()[0].is_ascii_digit()){
                self.input("type",json!({"text":digit}),0)
            }else{return},
        };
        if let Err(e)=result{self.fail(e);}
    }
    fn flyout(&mut self,_:&mut dyn RenderContext,_:WorkspaceInput)->Vec<WorkspaceTarget>{vec![]}
    fn activate(&mut self,_:&str)->bool{false}
    fn icon(&self,c:&mut dyn RenderContext,r:Rect,_:Product){
        c.set_fill_color("#e3fafe");c.fill_rect(r.x,r.y,r.width,r.height);
    }
    fn spawn(&mut self,_:&str)->Option<Box<dyn Workspace>>{None}
    fn multiple(&mut self,_:bool){}
}
