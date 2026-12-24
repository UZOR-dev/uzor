//! Native Boring inspection desk and v1 CLI. No HUS dependency.
use super::{Boring,Draw,W,A};
use serde_json::{Value,json};
use std::{collections::BTreeMap,fs,path::{Path,PathBuf}};
mod bundle;
mod calibrate;
mod explore;
mod panel;
mod wire;
mod desk;
mod view;
pub(super) use desk::Desk;
pub(super) use view::{command,label};

fn array(v:&Value)->&[Value]{v.as_array().map(Vec::as_slice).unwrap_or_default()}
fn err(e:impl std::fmt::Display)->String{e.to_string()}

#[derive(Clone)]
struct Options{
    out:Option<PathBuf>,guest:Option<PathBuf>,hus:Option<PathBuf>,inspect:Option<PathBuf>,
    baseline:Option<PathBuf>,input:Option<PathBuf>,model:Option<PathBuf>,
    depth:usize,budget:usize,
}
impl Default for Options{
    fn default()->Self{
        Self{out:None,guest:None,hus:None,inspect:None,baseline:None,input:None,model:None,depth:3,budget:20}
    }
}
fn normalize(mut c:Value)->Result<Value,String>{
    if c["version"]!=1 {return Err("expected one v1 scenario".into())}
    if let Some(recording)=c.get("recording"){
        if c.get("steps").is_some(){return Err("choose recording or steps".into())}
        let steps=uzor_framework::parity::recorded_steps(recording,&c["selectors"])?;
        c.as_object_mut().unwrap().remove("recording");
        c["steps"]=steps;
    }
    if !(1..=128).contains(&array(&c["steps"]).len()){return Err("expected 1 to 128 steps".into())}
    Ok(c)
}
fn exit(r:&Value)->i32{
    match r["status"].as_str(){Some("pass")=>0,Some("fail")=>1,_=>2}
}
fn explore_into(options:&Options,c:&Value,dir:&Path)->Result<Value,String>{
    let result=explore::execute(options,c,dir)
        .unwrap_or_else(|e|json!({"version":1,"status":"incomplete","missing":[e],"edges":[],"findings":[]}));
    bundle::write(&dir.join("exploration.json"),&result)?;
    Ok(result)
}

/// None leaves the normal constructor and previous arguments entirely unchanged.
pub fn launch()->Result<Option<Boring>,String>{
    let mut args=std::env::args().skip(1);
    let Some(mode)=args.next() else{return Ok(None)};
    if mode=="--calibrate"{calibrate::launch(args)?;return Ok(None)}
    if mode=="--stdio"{wire::stdio()?;std::process::exit(0)}
    if !matches!(mode.as_str(),"--explore"|"--inspection"|"--author"|"--replay"){return Ok(None)}
    let mut config=Options::default();
    let mut path=None;
    let mut double=false;
    let mut actions=vec![];
    while let Some(k)=args.next(){
        if matches!(k.as_str(),"--headless"|"--dev"){continue}
        let v=args.next().ok_or_else(||format!("missing {k} value"))?;
        match k.as_str(){
            "--case"=>path=Some(PathBuf::from(v)),
            "--out"=>config.out=Some(v.into()),
            "--guest"=>config.guest=Some(v.into()),
            "--hus"=>config.hus=Some(v.into()),
            "--inspect"=>config.inspect=Some(v.into()),
            "--baseline"=>config.baseline=Some(v.into()),
            "--input"=>config.input=Some(v.into()),
            "--model"=>config.model=Some(v.into()),
            "--fault" if v=="double_save"=>double=true,
            "--do"=>actions.extend(v.split(',').map(String::from)),
            "--depth"=>config.depth=v.parse::<usize>().map_err(err)?.clamp(1,8),
            "--budget"=>config.budget=v.parse::<usize>().map_err(err)?.clamp(1,128),
            _=>return Err(format!("invalid inspection option {k}"))
        }
    }
    let dir=config.out.clone().ok_or("choose --out NEW_DIR")?;
    fs::create_dir(&dir).map_err(err)?;
    let mut launch_page=None;
    let result=(||->Result<Value,String>{
        let c=normalize(if let Some(p)=path {bundle::read(&p)?}else{panel::example(double)})?;
        match mode.as_str(){
            "--explore"=>explore_into(&config,&c,&dir),
            "--replay"=>{
                let mut s=wire::Session::new(&c,config.guest.as_deref())?;
                if config.guest.is_some(){explore::negotiate(&mut s,&c)?;}
                bundle::export(&mut s,&c,config.guest.is_some(),&dir)
            }
            _=>{
                let mut desk=Desk::open(config,c)?;
                for action in actions{desk.perform(&action)?;}
                if mode=="--inspection" {
                    let mut page=Boring::open(None)?;
                    page.desk=Some(Box::new(desk));
                    launch_page=Some(page);
                    return Ok(Value::Null)
                }
                let state=desk.state();
                bundle::write(&dir.join("authoring.json"),&state)?;
                bundle::write(&dir.join("recipe.json"),&desk.recipe())?;
                Ok(state)
            }
        }
    })();
    if launch_page.is_some(){return Ok(launch_page)}
    let answer=result.unwrap_or_else(|e|json!({"version":1,"status":"incomplete","missing":[e]}));
    bundle::write(&dir.join("result.json"),&json!({"status":answer["status"],"missing":answer["missing"],
        "first":answer["first"],"coverage":answer["coverage"]}))?;
    println!("{}",json!({"status":answer["status"],"out":dir,"missing":answer["missing"],"first":answer["first"]["field"]}));
    std::process::exit(exit(&answer))
}
