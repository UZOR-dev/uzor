//! Compatibility with the original study files. The environment is carried through
//! as data. Only a host can turn it into a simulated device.
use super::*;

pub(crate) const FIXTURE: &str = include_str!("jobs.json");
pub(crate) const PROFILES: [(&str,u32,u32); 8] = [
    ("desktop", 980, 560), ("tablet", 744, 1024), ("phone", 393, 852),
    ("pocket", 375, 667), ("tall", 412, 915), ("mid", 384, 832),
    ("test320", 338, 716), ("test390", 408, 844),
];
pub(crate) const OS:[&str;5]=["windows","macos","linux","ios","android"];
pub(crate) const OS_NAMES:[&str;5]=["Windows","macOS","Linux","iOS","Android"];
pub(crate) const DESKS: [&str;4] = ["A","B","C","D"];
pub(crate) const SIDES: [&str;4] = ["right","left","bottom","tab"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Recipe {
    pub os: usize, pub device: usize, pub rotated: bool, pub left: bool, pub web: bool,
    pub mode: usize, pub side: usize, pub portion: u32, pub filter: bool,
}

#[derive(Clone)]
pub(crate) struct Job { pub id:String, pub mb:u32, pub seconds:u32 }
pub(crate) type Bounds = [u32;4];
pub(crate) const SAMPLE:Bounds=[40,70,30,60];

impl Recipe {
    pub fn parse(source:Option<&str>)->Result<(Value,Self,Vec<Job>),String>{
        let mut document:Value=serde_json::from_str(source.unwrap_or(FIXTURE)).map_err(|e|e.to_string())?;
        let mut template:Value=serde_json::from_str(FIXTURE).unwrap();
        let env=&document["environment"];
        let device=PROFILES.iter().position(|p|env["device"]==p.0).ok_or("unknown device")?;
        let os=if let Some(value)=env.get("os"){
            OS.iter().position(|&s|s==value).ok_or("unknown OS")?
        }else if device==0&&env["controls"]=="start"{1}else{Self::preset(device)};
        if (os<3)!=(device==0){return Err("incompatible OS and device".into());}
        document["environment"]["os"]=json!(OS[os]);
        template["environment"]["os"]=json!(OS[os]);
        let layout=&document["layout"];
        let env=&document["environment"];
        let recipe=Recipe{
            os,device,
            rotated:env["rotated"].as_bool().ok_or("invalid orientation")?,
            web:env["browser"].as_bool().ok_or("invalid browser")?,
            left:match env["controls"].as_str(){Some("start")=>true,Some("end")=>false,_=>return Err("invalid control side".into())},
            mode:DESKS.iter().position(|&s|layout["policy"]==s).ok_or("unknown mode")?,
            side:SIDES.iter().position(|&s|layout["table"]==s).ok_or("unknown dock")?,
            portion:layout["plotPercent"].as_u64().filter(|n|(40..=60).contains(n)).ok_or("invalid split")? as u32,
            filter:match document["links"][0]["effect"].as_str(){Some("filter")=>true,Some("highlight")=>false,_=>return Err("invalid link".into())},
        };
        if recipe.rotated && recipe.device==0 {return Err("invalid desktop rotation".into());}
        let mut jobs:Vec<Job>=Vec::new();
        for row in document["source"]["rows"].as_array().ok_or("missing rows")? {
            let id=row[0].as_str().ok_or("missing key")?;
            if !id.starts_with('S') || !(3..=4).contains(&id.len()) || !id[1..].bytes().all(|b|b.is_ascii_digit())
                || jobs.iter().any(|r|r.id==id) || row.as_array().map(Vec::len)!=Some(3) {return Err("invalid job key or row".into());}
            let number=|i:usize|row[i].as_u64().filter(|n|(1..=99).contains(n)).map(|n|n as u32).ok_or("invalid value");
            jobs.push(Job{id:id.into(),mb:number(1)?,seconds:number(2)?});
        }
        if jobs.len()>128 || !jobs.iter().any(|j|Boring::inside(j,SAMPLE)){return Err("study needs a matching job and at most 128 rows".into());}
        template["source"]["rows"]=document["source"]["rows"].clone();
        template["links"][0]["effect"]=document["links"][0]["effect"].clone();
        for group in ["layout","environment"] {
            for (k,v) in template[group].as_object_mut().unwrap() {*v=document[group][k].clone();}
        }
        if template!=document{return Err("unsupported recipe".into());}
        Ok((document,recipe,jobs))
    }
    pub fn preset(device:usize)->usize{match device{0=>0,1..=3=>3,_=>4}}
}
