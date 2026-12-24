//! Windowless production example. Inputs are explicit clock samples.
mod scene;
use scene::{Civil,Oasis,Pose};
use uzor_examples::page_app::{Page,PageApp,PageSpec};
use uzor_framework as fw;
use std::sync::{Arc,Mutex};
mod compositor;
use uzor_urx_core::DrawCommand;
use serde_json::{Value,json};
use std::time::Instant;
use std::path::{Path,PathBuf};
use std::fs;
use base64::{Engine,engine::general_purpose::STANDARD};
use std::collections::BTreeSet;

struct Stage {
    art:Arc<Oasis>,
    pose:Arc<Mutex<Pose>>,
    size:(u32,u32),
}
impl Page for Stage {
    fn title(&self)->&str {"Oasis"}
    fn size(&self)->(u32,u32){self.size}
    fn show_chrome(&self)->bool {false}
    fn paint(&mut self,cx:&mut fw::PanelCx<'_,PageSpec>,_:u64){
        self.art.draw(cx.render,cx.rect,*self.pose.lock().unwrap())
    }
    fn report(&self)->Option<String>{
        let p=*self.pose.lock().unwrap();
        Some(json!({"style":self.art.style,"size":self.size,"t":if self.art.style=="b"{p.seconds*1000.}else{p.ms},
            "light":p.night,"entrance":p.reveal,"static":p.still,
            "inventory":self.art.inventory()}).to_string())
    }
    fn edit(&mut self,args:&Value)->Option<Result<Value,String>>{
        let Some(t)=args["ms"].as_f64() else{return Some(Err("provide ms".into()))};
        let reveal=args["reveal"].as_f64().unwrap_or(1.);
        let still=args["still"]==true;
        let key=&args["light"];
        let p=if let Some(n)=key.as_f64(){
            Pose::new(t,n,reveal,still)
        }else{
            let civil=if let Some(h)=key["hour"].as_f64(){
                let Some(day)=key["ordinal"].as_u64().filter(|n|(1..=366).contains(n)) else{
                    return Some(Err("ordinal must be 1 through 366".into()))
                };
                Civil::new(h,day as u16,key["dst"]==true)
            }else if key=="local" || key.is_null(){
                #[cfg(windows)] {Civil::local()}
                #[cfg(not(windows))] {return Some(Err("supply the host civil clock".into()))}
            }else{return Some(Err("invalid light cue".into()))};
            Pose::from_clock(t,civil,reveal,still)
        };
        *self.pose.lock().unwrap()=p;
        Some(Ok(json!({"ms":if self.art.style=="b"{p.seconds*1000.}else{p.ms},"night":p.night})))
    }
}
type Host=fw::HeadlessHost<PageSpec,PageApp<Stage>>;
fn rpc(host:&mut Host,port:&fw::automation::AutomationPort,dev:&fw::dev_control::Dispatcher,method:&str,p:Value)->Value {
    let line=json!({"id":1,"method":method,"params":p}).to_string();
    std::thread::scope(|scope|{
        let worker=scope.spawn(||dev.handle_json(&line));
        while !worker.is_finished(){
            host.serve_automation(port,0.);
            std::thread::yield_now()
        }
        let answer:Value=serde_json::from_str(&worker.join().unwrap()).unwrap();
        assert_eq!(answer["ok"],true,"{method} {answer}");
        answer["result"].clone()
    })
}
fn run(job:&Value,root:&Path,output:&Path){
    let name=job["id"].as_str().unwrap();
    assert!(!name.is_empty() && name.bytes().all(|v|v.is_ascii_alphanumeric() || v==b'-'));
    let out=output.join(name);
    fs::create_dir(&out).unwrap();
    let style=job["style"].as_str().unwrap();
    let (w,h)=(job["w"].as_u64().unwrap() as u32,job["h"].as_u64().unwrap() as u32);
    assert!(matches!(style,"a"|"b"|"o") && w>0 && h>0 && w<=4096 && h<=4096);
    let load=Instant::now();
    let load_source=|suffix:&str|fs::read_to_string(root.join(format!("{style}.{suffix}"))).unwrap();
    let cuts=load_source("cuts");
    let rider=fs::read(root.join(format!("{style}.png"))).unwrap();
    let quality=job["scale"].as_f64().unwrap_or(1.);
    #[cfg(feature="oasis-plates")]
    let art=Arc::new(Oasis::prepare(style,&load_source("defs"),&load_source("json"),&cuts,&rider,(w,h),quality));
    #[cfg(feature="oasis-plates")]
    if job["plates"]==true {fs::write(out.join(format!("{style}.plates")),art.pack()).unwrap();}
    #[cfg(not(feature="oasis-plates"))]
    let art=Arc::new(Oasis::load(style,&cuts,&rider,&fs::read(root.join(format!("{style}.plates"))).unwrap(),(w,h),quality));
    let mut plates=art.retain();
    let pose=Arc::new(Mutex::new(Pose::new(0.,0.,1.,true)));
    let prepare=load.elapsed().as_secs_f64()*1000.;
    let app=PageApp::new(Stage{art:art.clone(),pose:pose.clone(),size:(w,h)});
    let cfg=app.runtime_config();
    let (mut host,_)=Host::new(app,cfg);
    for _ in 0..6{host.advance(0.02);}
    let (client,port)=fw::automation::channel();
    let dispatcher=fw::dev_control::Dispatcher::new("oasis-art",client);
    let call=|host:&mut Host,m:&str,v:Value|rpc(host,&port,&dispatcher,m,v);
    let cursor=call(&mut host,"cursor",json!({"visible":true}));
    assert_eq!(cursor["enabled"],true);
    let bands=job["bands"].as_u64().unwrap_or(1);
    assert!((1..=4).contains(&bands) && bands<=h as u64);
    let mut backend=compositor::Compositor::new(w,h,bands as u32);
    let mut image=fw::offscreen::Pixmap::try_new(w,h).unwrap();
    let viewport=uzor::Rect::new(0.,0.,w.into(),h.into());
    let mut inspection=Vec::new();
    let mut samples=Vec::new();
    let mut ids=BTreeSet::<u64>::new();
    for (i,key) in job["samples"].as_array().unwrap().iter().enumerate(){
        let edit=json!({"ms":key[0],"light":key[1],"reveal":key[2],"still":key[3]});
        call(&mut host,"app-command",json!({"cmd":edit}));
        let current=*pose.lock().unwrap();
        let start=Instant::now();
        let scene=art.frame(&mut plates,viewport,current);
        let painted=start.elapsed().as_secs_f64()*1000.;
        backend.render(scene,&mut image);
        let total=start.elapsed().as_secs_f64()*1000.;
        let (mut images,mut fresh)=(0,0);
        for cmd in &scene.commands{
            if let DrawCommand::Image{src,..}|DrawCommand::ImageTri{src,..}=cmd{
                images+=1;
                if ids.insert(src.0){fresh+=1}
            }
        }
        assert!(images>0);
        let encoding=Instant::now();
        let path=format!("{i:04}.png");
        let mut png_ms=0.;
        if job["bench"]!=true || i==0{
            let png=fw::offscreen::encode_rgba_png(&fw::offscreen::straight_rgba(&image),w,h).unwrap();
            fs::write(out.join(&path),&png).unwrap();
            png_ms=encoding.elapsed().as_secs_f64()*1000.;
            if i==0 || key[4]==true {
                let cap=call(&mut host,"screenshot",json!({"source":"offscreen"}));
                let data=STANDARD.decode(cap["png_base64"].as_str().unwrap()).unwrap();
                let other=format!("{i:04}-dev.png");
                fs::write(out.join(&other),data).unwrap();
                inspection.push(json!({"step_id":format!("frame-{i}"),"seq":i,
                    "t_ms":key[0].as_f64().unwrap() as u64,"a":path,"b":other}));
            }
        }
        samples.push(json!({"pose":edit,"actual":current.observation(w.into(),h.into(),style),"frame":if png_ms>0. {Some(path)}else{None},"viewport":viewport,
                 "ms":total,"png_ms":png_ms,"emission_ms":painted,"images":images,"new_ids":fresh}));
    }
    let paired=json!({"case_id":name,"frames":inspection,"source":"retained URX versus Framework DevControl offscreen"});
    fs::write(out.join("report.json"),serde_json::to_vec_pretty(&paired).unwrap()).unwrap();
    let report=json!({"id":name,"style":style,"width":w,"height":h,"cursor":cursor,
        "state":call(&mut host,"state",json!({})),"preparation_ms":prepare,"samples":samples,
        "memory":memory(),"bands":bands,"image_ids":ids.len(),"renderer":"Framework / URX CPU / offscreen"});
    fs::write(out.join("proof.json"),serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    println!("{name}: {} samples, {} image ids, load {prepare:.1} ms",samples.len(),ids.len());
}
#[cfg(windows)]
fn memory()->Value {
    #[repr(C)]
    #[derive(Default)]
    struct Counters { size:u32, faults:u32, values:[usize;9] }
    #[link(name="psapi")]
    unsafe extern "system" {
        fn GetProcessMemoryInfo(process:isize,counters:*mut Counters,size:u32)->i32;
    }
    let mut counts=Counters::default();
    let size=std::mem::size_of::<Counters>() as u32;
    counts.size=size;
    // -1 is the current process pseudo-handle. The buffer has the native
    // PROCESS_MEMORY_COUNTERS_EX layout, with SIZE_T fields after the two DWORDs.
    let ok=unsafe {GetProcessMemoryInfo(-1,&mut counts,size)};
    if ok==0{return Value::Null}
    json!({"working_bytes":counts.values[1],"peak_working_bytes":counts.values[0],
           "private_bytes":counts.values[8]})
}
#[cfg(not(windows))]
fn memory()->Value{Value::Null}

fn main(){
    let paths:Vec<_>=std::env::args_os().skip(1).map(PathBuf::from).collect();
    assert!(paths.len()==3,"oasis-art <art> <jobs.json> <new directory>");
    let jobs:Value=serde_json::from_slice(&fs::read(&paths[1]).unwrap()).unwrap();
    fs::create_dir(&paths[2]).unwrap();
    for j in jobs.as_array().unwrap(){run(j,&paths[0],&paths[2])}
}
