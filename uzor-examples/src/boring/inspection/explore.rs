//! Bounded breadth-first traversal. Every attempt re-creates both instances.
//! Never reuse a permission obtained in another state, even in a minimization trial.
use super::*;
use std::collections::{BTreeSet,VecDeque};
use wire::{Session,complete};

fn signature(r:&Value)->Value {
    let extract=|s:&str|{
        let p=&r[s];
        json!({"state":p["state"],"effects":p["effects"],"interaction":p["interaction"],
            "actions":p["actions"],"nodes":p["nodes"]})
    };
    json!({"a":extract("a"),"b":extract("b")})
}

fn target<'a>(f:&'a Value,input:&'a Value)->&'a Value {
    if f["selector"].is_string(){&f["selector"]}
    else if input["target"].is_string(){&input["target"]}
    else{&f["input"]["target"]}
}
fn identity(r:&Value)->Value {
    let f=&r["first"];
    if f.is_null(){return Value::Null}
    let event=array(&r["events"]).iter().find(|e|e["seq"]==f["seq"]).unwrap_or(&Value::Null);
    let input=&event["input"];
    json!({"field":f["field"],"target":target(f,input),"method":input["method"],
        "phase":input["a"]["phase"],"recipient":[event["a"]["route"]["target"],event["b"]["route"]["target"]],
        "expected":f["expected"],"a":f["a"],"b":f["b"]})
}

fn same_action(a:&Value,b:&Value)->bool{
    a["selector"]==b["selector"] && a["method"]==b["method"] && a["params"]==b["params"]
}

pub(super) fn allowed(r:&Value,a:&Value)->Result<(),String>{
    let key=a["selector"].as_str().filter(|s|!s.is_empty()).ok_or("missing selector")?;
    let method=a["method"].as_str().ok_or("no method")?;
    if !matches!(method,"click"|"move"|"down"|"up"|"type"|"key"|"scroll"|"blur"|"focus"|"advance") {
        return Err("unsupported v1 method".into())
    }
    for side in ["a","b"] {
        let p=&r[side];
        let mut matches=array(&p["actions"]).iter().filter(|b|same_action(a,b));
        let action=matches.next().ok_or_else(||format!("{side} no permission"))?;
        if matches.next().is_some(){return Err(format!("{side} ambiguous action"))}
        if action["allowed"]!=true{return Err(format!("{side} {}",action["reason"].as_str().unwrap_or("denied")))}
        if action["synthetic"]!=true || !(action.get("effect")==Some(&Value::Null) ||
            matches!(action["effect"].as_str(),Some("none"|"save"|"record"|"local"|"recorder"|"select"|"edit"|"background"|"popup"))) {
            return Err(format!("{side} forbidden or unspecified effect"))
        }
        let mut nodes=array(&p["nodes"]).iter().filter(|n|n["selector"]==key);
        let n=nodes.next().ok_or_else(||format!("{side} missing node"))?;
        if nodes.next().is_some() || !n["id"].is_null() && array(&p["nodes"]).iter().filter(|x|x["id"]==n["id"]).count()!=1{
            return Err(format!("{side} ambiguous node"))
        }
        // A list may delegate a semantic row to its single registered input owner.
        let alias=n["family"].is_string() && n["family"]==action["family"] &&
            n["instance"].is_number() && n["instance"]==action["instance"];
        if n["enabled"]!=true || n["registered"]==false && !alias {return Err(format!("{side} disabled or unregistered"))}
        if let Some(rect)=n["visible"].as_array() {
            if rect.len()!=4 || rect[2..].iter().any(|d|d.as_f64().unwrap_or(0.)<=0.) {return Err(format!("{side} clipped"))}
        }
        let params=&a["params"];
        if !params.is_object() || params.get("target").is_some_and(|v|v!=key) ||
            params.get("focused_target").is_some_and(|v|v!=key) || params["masked"]==true {
            return Err("invalid or masked action".into())
        }
        if (method=="type" || method=="key" && params["key"]!="Escape") && p["interaction"]["focus"]!=key {
            return Err(format!("{side} field not focused"))
        }
    }
    Ok(())
}

pub(super) fn choices(r:&Value)->Vec<Value>{
    let mut list=array(&r["a"]["actions"]).to_vec();
    for a in array(&r["b"]["actions"]) {
        if !list.iter().any(|b|same_action(b,a)){list.push(a.clone())}
    }
    list
}

pub(super) fn step_for(a:&Value,id:&str)->Value{
    let mut p=a["params"].clone();
    if !p.is_object(){p=json!({})}
    if matches!(a["method"].as_str(),Some("key"|"type")) {p["focused_target"]=a["selector"].clone();}
    else {p["target"]=a["selector"].clone();}
    json!({"id":id,"method":a["method"],"params":p,"dt_ms":20,"mode":"semantic"})
}
pub(super) fn permission(r:&Value,step:&Value)->Result<(),String>{
    if step["mode"]!="semantic"{return Err("no permission for spatial replay".into())}
    if step["method"]=="slot" {
        let p=&step["params"];
        if r["inspection"]["effects"]=="synthetic recorder" &&
            array(&r["inspection"]["capabilities"]).iter().any(|v|v=="slots") && p["selector"]=="value" &&
            (matches!(p["operation"].as_str(),Some("isolate"|"reinsert")) ||
                p["operation"]=="bind" && p["value"].as_u64().is_some_and(|v|v<=9999)) {return Ok(())}
        return Err("unsupported slot operation".into())
    }
    let action=choices(r).into_iter().find(|a|{
        let s=step_for(a,"");
        s["method"]==step["method"] && s["params"]==step["params"]
    }).ok_or_else(||format!("unapproved input {}",step["id"]))?;
    allowed(r,&action)
}

pub(super) fn negotiate(s:&mut Session,c:&Value)->Result<(Value,Value),String>{
    let before=s.request(json!({"op":"capabilities"}))?;
    let r=s.load(c,false)?;
    let cap=s.request(json!({"op":"capabilities"}))?;
    if !["a","b"].iter().all(|side|r[*side]["actions"].is_array() && r[*side]["nodes"].is_array()){
        return Err("missing B1 nodes or explicit action permission".into())
    }
    let b1=&cap["inspection"];
    let framework=b1["policy"]=="explicit synthetic actions only" && b1["loaded"]==true &&
        r["inspection"]["effects"]=="synthetic recorder" &&
        b1["clock"]=="logical_ms" && ["nodes","actions","effects","selectors","reset","routes"].iter()
            .all(|k|array(&b1["capabilities"]).iter().any(|v|v==k));
    if !framework && (cap["synthetic"]!=true || cap["effects"]!="recorder") {
        return Err("guest must declare a synthetic fixture and a recorder".into())
    }
    let reset=s.request(json!({"op":"reset"}))?;
    complete(&reset)?;
    if reset["position"]!=0 || signature(&reset)!=signature(&r) || reset["clocks"]!=r["clocks"]{
        return Err("reset changed preconditions".into())
    }
    let caps=json!({"before":before,"loaded":cap,"value_classes":r["inspection"]["allowed_values"],
        "fixture_revision":r["fixture_revision"]});
    Ok((r,caps))
}

pub(super) fn run(s:&mut Session,c:&Value,n:usize,guard:bool,images:bool)->Result<Value,String>{
    let mut r=s.load(c,images && n==0)?;
    for (i,step) in array(&c["steps"]).iter().take(n).enumerate() {
        if guard {permission(&r,step)?;}
        r=s.request(json!({"op":"step","images":images && i+1==n}))?;
        complete(&r)?;
        if r["position"]!=i+1 || r["case_id"]!=c["id"]{return Err("step position or identity mismatch".into())}
    }
    if n==array(&c["steps"]).len() && !matches!(r["status"].as_str(),Some("pass"|"fail")){
        return Err("incomplete replay".into())
    }
    Ok(r)
}

pub(super) fn minimize(s:&mut Session,c:&Value,guard:bool)->Result<(Value,Value,Value),String>{
    let mut best=c.clone();
    let mut report=run(s,c,array(&c["steps"]).len(),guard,false)?;
    let defect=identity(&report);
    let mut trials=vec![];
    if !defect.is_null(){
        let mut i=0;
        while array(&best["steps"]).len()>1 && i<array(&best["steps"]).len() && trials.len()<64 {
            let mut candidate=best.clone();
            let removed=candidate["steps"].as_array_mut().unwrap().remove(i);
            let result=run(s,&candidate,array(&candidate["steps"]).len(),guard,false);
            let keep=result.as_ref().is_ok_and(|r| r["status"]=="fail" && identity(r)==defect);
            trials.push(json!({"drop":removed["id"],"same_defect":keep,"rejected":result.as_ref().err()}));
            if keep {best=candidate;report=result?;i=0;}else{i+=1;}
        }
    }
    let after=array(&best["steps"]).len();
    Ok((best,report,json!({"identity":defect,"trials":trials,"before":array(&c["steps"]).len(),
        "after":after,"budget":64})))
}

fn category(r:&Value,a:&Value)->(String,String,String){
    let node=array(&r["a"]["nodes"]).iter().find(|n|n["selector"]==a["selector"]).unwrap_or(&Value::Null);
    let role=node["role"].as_str().unwrap_or("?").to_owned();
    let id=a["selector"].as_str().unwrap_or("?").to_owned();
    let family=a["family"].as_str().or_else(||node["family"].as_str()).unwrap_or(&id).to_owned();
    (role,id,family)
}
fn condition(r:&Value,prefix:&[Value])->Value{
    json!({"precondition":signature(r),"clocks":r["clocks"],"prefix":prefix})
}

/// Read-only B2 query at both guests' actual centres and horizontal edges.
/// A row alias can intentionally resolve to its registered parent.
pub(super) fn routes(s:&mut Session,r:&Value)->Result<Value,String>{
    let mut points=vec![];
    for side in ["a","b"]{
        for n in array(&r[side]["nodes"]){
            if n["registered"]!=true && n["instance"].is_null(){continue}
            let rect=if n["hit"].is_array(){&n["hit"]}else{&n["visible"]};
            let [Some(x),Some(y),Some(w),Some(h)]=[0,1,2,3].map(|i:usize|rect[i].as_f64()) else{continue};
            if w<=0.||h<=0.{continue}
            for px in [x,x+w/2.,x+w]{
                let point=json!({"kind":"click","x":px,"y":y+h/2.});
                if !points.contains(&point){points.push(point);}
            }
        }
    }
    if points.is_empty() || points.len()>4096{return Err("no bounded hit evidence".into())}
    let result=s.request(json!({"op":"probe","points":points}))?;
    complete(&result)?;
    if signature(&result)!=signature(r) || result["clocks"]!=r["clocks"] || result["events"]!=r["events"] {
        return Err("route query changed guest state".into())
    }
    if array(&result["probes"]).len()!=points.len(){return Err("missing probe result".into())}
    Ok(result["probes"].clone())
}

#[derive(Default)]
struct Graph{
    nodes:Vec<Value>,edges:Vec<Value>,skipped:Vec<Value>,missing:Vec<String>,
    instances:BTreeSet<String>,families:BTreeSet<String>,roles:BTreeSet<String>,
    available:BTreeMap<String,String>, blocked:BTreeSet<String>,
    examples:Vec<(Value,Value)>,
}

impl Graph{
    fn example(&mut self,c:&Value,r:&Value){
        if self.examples.len()<12 && !self.examples.iter().any(|(_,p)|{
            let (mut a,mut b)=(identity(p),identity(r));
            for f in [&mut a,&mut b]{if let Some(obj)=f.as_object_mut(){obj.remove("expected");}}
            a==b
        }){
            self.examples.push((c.clone(),r.clone()));
        }
    }
    fn visit(&mut self,s:&mut Session,c:&Value,root:Value,config:&Options)->Result<(),String>{
        let mut queue=VecDeque::from([(0usize,root,vec![])]);
        self.nodes.push(condition(&queue[0].1,&[]));
        let fresh=s.load(c,false)?;
        if signature(&fresh)!=signature(&queue[0].1){return Err("non-reproducible root".into())}
        self.nodes[0]["probes"]=routes(s,&fresh)?;
        let mut ids=BTreeMap::from([(self.nodes[0]["precondition"].to_string(),0)]);
        while let Some((parent,r,path))=queue.pop_front(){
            let mut actions=choices(&r);
            actions.sort_by_key(|a|{
                let (role,id,_)=category(&r,a);
                (self.roles.contains(&role),self.instances.contains(&id),a["method"]!="click",
                 !matches!(role.as_str(),"tab"|"combobox"|"dialog"|"spinbutton"|"slider"))
            });
            for a in actions {
                let (role,id,family)=category(&r,&a);
                self.available.insert(id.clone(),family.clone());
                let mut skip=|class:&str,reason:String|self.skipped.push(json!({"from":parent,"action":a,"class":class,"reason":reason}));
                if let Err(why)=allowed(&r,&a){
                    self.blocked.insert(id);
                    skip("blocked",why);
                    continue
                }
                if path.len()>=config.depth {skip("depth","path limit".into());continue}
                if self.edges.len()>=config.budget {skip("budget","edge limit".into());continue}
                let transition=matches!(a["method"].as_str(),Some("down"|"up"|"type"|"key"));
                if path.is_empty() && self.instances.contains(&id) && !transition &&
                    self.edges.len()>=config.budget.saturating_sub(5) {
                    skip("priority","reserve budget for overlay and focus".into());
                    continue
                }
                if !path.is_empty() && path.len()+1<config.depth && self.instances.contains(&id) &&
                    !transition && role!="tab" && self.edges.len()+queue.len()/2>=config.budget{
                    skip("priority","reserve budget for new controls and transitions".into());
                    continue
                }
                let mut steps=path.clone();
                steps.push(step_for(&a,&format!("step-{}",steps.len()+1)));
                let mut trial=c.clone();
                trial["steps"]=json!(steps);
                let current=run(s,&trial,path.len(),true,false)?;
                if signature(&current)!=signature(&r)||current["clocks"]!=r["clocks"]{
                    self.missing.push(format!("state {parent} is not deterministic"));
                    skip("missing","precondition changed".into());
                    continue
                }
                let after=s.request(json!({"op":"step"}))?;
                if let Err(e)=complete(&after) {
                    if e.contains("occluded") || e.contains("clipped") {
                        self.blocked.insert(id);skip("blocked",e);
                    }else{self.missing.push(e.clone());skip("missing",e);}
                    continue
                }
                if after["position"]!=steps.len() || !matches!(after["status"].as_str(),Some("pass"|"fail")){
                    return Err("unconfirmed action delivery".into())
                }
                self.roles.insert(role);self.instances.insert(id);self.families.insert(family);
                let key=signature(&after).to_string();
                let known=ids.get(&key).copied();
                let dest=known.unwrap_or(self.nodes.len());
                if known.is_none(){
                    self.nodes.push(condition(&after,&steps));
                    ids.insert(key,dest);
                    queue.push_back((dest,after.clone(),steps.clone()));
                }
                let stop=known.map(|node|{
                    if path.starts_with(array(&self.nodes[node]["prefix"])){"cycle"}else{"previously reached"}
                });
                self.edges.push(json!({"from":parent,"to":dest,"precondition":parent,"prefix":path,
                    "action":a,"step":steps.last(),"seq":array(&after["events"]).last().map(|v|&v["seq"]),
                    "status":after["status"],"first":after["first"],"stop":stop}));
                self.example(&trial,&after);
            }
        }
        if self.edges.is_empty(){return Err("no permitted reachable action".into())}
        Ok(())
    }
}

fn finding(report:&Value,key:&str)->Value{
    let first=&report["first"];
    let event=array(&report["events"]).iter().find(|e|e["seq"]==first["seq"]);
    let input=event.map_or(&first["input"],|e|&e["input"]);
    let selector=target(first,input);
    let mut node=None;
    for source in event.into_iter().chain([report]) {
        node=["a","b"].into_iter().find_map(|side|{
            array(&source[side]["nodes"]).iter().find(|n|selector.is_string() && n["selector"]==*selector)
        });
        if node.is_some(){break}
    }
    let frame=array(&report["frames"]).iter().find(|p|bundle::matches_first(p,first));
    json!({"first":first,"selector":selector,"event":event,"node":node,
        "at":if first["seq"]==0{"load"}else{"input"},"crop":node.map(|n|&n["visible"]),
        "frame":frame,"bundle":key,"case":format!("cases/{key}.json")})
}

pub(super) fn execute(config:&Options,c:&Value,dir:&Path)->Result<Value,String>{
    let mut s=Session::new(c,config.guest.as_deref())?;
    let (root,caps)=negotiate(&mut s,c)?;
    let mut g=Graph::default();
    let n=array(&c["steps"]).len();
    match run(&mut s,c,n,true,false){
        Ok(r)=>g.example(c,&r),
        Err(e)=>{g.missing.push(format!("seed: {e}"));}
    }
    if let Err(e)=g.visit(&mut s,c,root,config){g.missing.push(e)}
    let mut findings=vec![];
    let mut bundles=vec![];
    for (i,(case,initial)) in g.examples.iter().enumerate(){
        let key=format!("trial-{i:02}");
        let (short,observed,reduction)=minimize(&mut s,case,true)?;
        if identity(initial)!=identity(&observed){g.missing.push(format!("{key} defect not repeated"));continue}
        let report=bundle::save(&mut s,&short,true,dir,&key)?;
        if identity(&report)!=identity(&observed){g.missing.push(format!("{key} export changed result"));continue}
        bundles.push(json!({"key":key,"status":report["status"],"case":format!("cases/{key}.json"),
            "report":format!("verified/{key}.json"),"bundle":key,"reduction":reduction}));
        if report["status"]=="fail" {
            findings.push(finding(&report,&key));
        }
    }
    let all=g.available.values().collect::<BTreeSet<_>>();
    let unvisited=g.available.keys().filter(|id|!g.instances.contains(*id)).collect::<Vec<_>>();
    let revisits=g.edges.iter().filter(|e|e["stop"].is_string()).count();
    let cycles=g.edges.iter().filter(|e|e["stop"]=="cycle").count();
    let status=if !g.missing.is_empty(){"incomplete"}else if findings.is_empty(){"pass"}else{"fail"};
    Ok(json!({"version":1,"status":status,"first":findings.first().map(|f|&f["first"]),"case_id":c["id"],"scenario":c,"capabilities":caps,
        "bounds":{"depth":config.depth,"edges":config.budget},"nodes":g.nodes,"edges":g.edges,
        "coverage":{"families":{"visited":g.families.len(),"total":all.len(),"keys":g.families},
        "instances":{"visited":g.instances.len(),"total":g.available.len(),"keys":g.instances},
        "roles":g.roles,"revisits":revisits,"cycles":cycles},"blocked":g.blocked,"unvisited":unvisited,"skipped":g.skipped,
        "missing":g.missing,"examples":bundles,"findings":findings}))
}

#[cfg(test)]
mod tests{
    use super::*;

    #[test]
    fn initial_defect_uses_the_named_node_and_load_frame(){
        let mut r=json!({"first":{"field":"inspection.dead_region","selector":"row.2","seq":0,
            "step_id":"__initial__","a":true,"b":false},"events":[],
            "frames":[{"step_id":"__load__","seq":0,"a":"000-a.png"},{"seq":3,"step_id":"save"}],
            "a":{"nodes":[{"selector":"row.2","visible":[24,150,220,22]}]}});
        let f=finding(&r,"trial-00");
        assert_eq!(f["node"]["selector"],"row.2");
        assert_eq!(f["crop"],json!([24,150,220,22]));
        assert_eq!(f["frame"]["a"],"000-a.png");
        assert!(f["event"].is_null());
        let id=identity(&r);
        r["first"]["selector"]=json!("row.3");
        assert_ne!(id,identity(&r));
    }

    #[test]
    fn row_alias_still_requires_two_matching_permissions(){
        let a=json!({"selector":"channel","family":"row","instance":3,"method":"click",
            "params":{},"allowed":true,"effect":null,"synthetic":true});
        let side=json!({"nodes":[{"selector":"channel","family":"row","instance":3,
            "enabled":true,"registered":false,"visible":[2,2,20,20]}],"actions":[a]});
        let mut r=json!({"a":side,"b":side});
        assert!(allowed(&r,&a).is_ok());
        for (field,v) in [("effect",json!("network")),("synthetic",json!(false)),
                          ("allowed",json!(false)),("instance",json!(4))]{
            r["b"]=side.clone();
            r["b"]["actions"][0][field]=v;
            assert!(allowed(&r,&a).is_err());
        }
        r["b"]=side.clone();
        r["b"]["actions"]=json!([a,a]);
        assert!(allowed(&r,&a).is_err());
    }
}
