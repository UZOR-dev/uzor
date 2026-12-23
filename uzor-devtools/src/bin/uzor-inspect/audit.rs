//! Keep first observation, first delivered action and final assertion separate.
use super::*;

pub struct Audit {
    pub selection:Vec<usize>,
    pub missing:BTreeSet<String>,
    findings:Vec<V>,
    trace:Vec<V>,
    compared:BTreeSet<String>,
}
pub fn target(ev:&V)->&str {
    ev["input"]["target"].as_str().or(ev["a"]["route"]["target"].as_str())
        .or(ev["b"]["route"]["target"].as_str()).unwrap_or("")
}
fn compact(first:&V)->V {
    if !first.is_object(){return V::Null;}
    let mut x=first.clone();
    if let Some(obj)=x.as_object_mut(){obj.remove("observations");}
    if name(&x["target"]).is_empty() {
        x["target"]=json!(first["selector"].as_str().or(first["input"]["target"].as_str())
            .or(first["observations"]["a"]["route"]["target"].as_str()).or(first["a"]["target"].as_str()));
    }
    if x["action"].is_null(){x["action"]=if first["seq"]==0{json!("load")}else{first["input"]["method"].clone()};}
    x
}
fn different(a:&V,b:&V,path:&str)->Option<(String,V,V)> {
    if a==b {return None;}
    if let (Some(left),Some(right))=(a.as_object(),b.as_object()) {
        for k in left.keys().chain(right.keys()).collect::<BTreeSet<_>>() {
            if left.contains_key(k)!=right.contains_key(k){return Some((format!("{path}.{k}"),a[k].clone(),b[k].clone()));}
            if let Some(d)=different(&a[k],&b[k],&format!("{path}.{k}")){return Some(d);}
        }
    }
    Some((path.into(),a.clone(),b.clone()))
}
fn geometry(obs:&V)->(BTreeMap<&str,V>,BTreeSet<&str>){
    let mut rects=BTreeMap::new();
    let mut dup=BTreeSet::new();
    let nodes=rows(&obs["interaction"]["bounds"]);
    let list=if nodes.is_empty(){rows(&obs["nodes"])}else{nodes};
    for n in list {
        let key=n["name"].as_str().or(n["selector"].as_str()).unwrap_or("");
        if key.is_empty(){continue;}
        let value=if n["bounds"].is_array(){json!({"bounds":n["bounds"],"clipped":n["clipped"],"layer":n["layer"]})}
            else {json!({"bounds":n["rect"],"clipped":n["visible"],"layer":n["layer"],"hit":n["hit"],"clip_chain":n["clip_chain"]})};
        if rects.insert(key,value).is_some(){dup.insert(key);}
    }
    (rects,dup)
}
fn note(ev:&V,path:&str,who:&str,a:&V,b:&V)->V{
    json!({"seq":ev["seq"],"t_ms":ev["t_ms"],"step_id":ev["step_id"],"action":ev["input"]["method"],
        "field":path,"target":who,"a":a,"b":b})
}
impl Audit {
    pub fn gap(&mut self,reason:&str){self.missing.insert(reason.into());}
    pub fn covered(&mut self,key:&str){self.compared.insert(key.into());}
    pub fn record(&mut self, finding:V) {
        if self.findings.iter().any(|f| f["field"]==finding["field"] && f["step_id"]==finding["step_id"] && f["target"]==finding["target"]){return;}
        if self.findings.len()<256 { self.findings.push(finding); }
        else {self.gap("Findings truncated to 256");}
    }
    pub fn first(&self)->V {
        self.findings.iter().min_by_key(|f|f["seq"].as_u64().unwrap_or(u64::MAX)).cloned().unwrap_or(V::Null)
    }
    pub fn hits(&mut self,h:&V,frame:&V){
        if num(&h["sampled"])>0 {self.covered("sampled routes");}
        if num(&h["unresolved"])>0 {self.gap("Unresolved hit samples");}
        if num(&h["changed"])>0 {
            let pt=&h["examples"][0];
            let key=pt["a"]["target"].as_str().or(pt["b"]["target"].as_str()).unwrap_or("");
            let mut item=note(frame,"hits",key,&pt["a"],&pt["b"]);
            if num(&frame["seq"])==0 {item["action"]=json!("load");}
            item["point"]=json!([pt["x"],pt["y"]]);
            item["kind"]=pt["kind"].clone();
            item["changed"]=h["changed"].clone();
            self.record(item);
        }
    }
    fn behavior(&mut self,ev:&V,a:&V,b:&V,prefix:&str){
        for path in ["route.target","route.layer","route.blocker","route.consumed","route.capture",
            "interaction.capture","interaction.press","interaction.focus","interaction.hover","interaction.overlays",
            "interaction.scroll","interaction.cursor_icon","interaction.cursor_pressed","state","effects.counts","effects.items"] {
            fn field<'a>(v:&'a V,path:&str)->Option<&'a V>{path.split('.').try_fold(v,|v,k|v.get(k))}
            let (left,right)=(field(a,path),field(b,path));
            if let (Some(x),Some(y))=(&left,&right) {
                self.covered(path.split('.').next().unwrap());
                if let Some((key,va,vb))=different(x,y,&format!("{prefix}{path}")){
                    self.record(note(ev,&key,target(ev),&va,&vb));
                }
            } else if left.is_some()!=right.is_some() {
                self.gap(&format!("One-sided observation for {path}"));
            }
        }
        let (left,ld)=geometry(a);
        let (right,rd)=geometry(b);
        if left.is_empty() && right.is_empty(){return;}
        self.covered("layout");
        for key in ld.union(&rd){
            self.record(note(ev,&format!("{prefix}layout.duplicate"),key,&json!(ld.contains(key)),&json!(rd.contains(key))));
        }
        for key in left.keys().chain(right.keys()).collect::<BTreeSet<_>>(){
            let l=left.get(key).unwrap_or(&V::Null);
            let r=right.get(key).unwrap_or(&V::Null);
            if let Some((path,va,vb))=different(l,r,&format!("{prefix}layout")){
                self.record(note(ev,&path,key,&va,&vb));
            }
        }
    }
    fn extension(&mut self,f:&V,ev:&V){
        if !f.is_object(){return;}
        let mut item=note(ev,f["kind"].as_str().unwrap_or("inspection"),name(&f["selector"]),&f["a"],&f["b"]);
        for k in ["step_id","seq","t_ms","expected","point"] {if f.get(k).is_some(){item[k]=f[k].clone();}}
        self.record(item);
    }
    pub fn new(b:&Bundle,old:Option<&Bundle>,opt:&Options)->Self{
        let r=&b.report;
        let mut me=Self {selection:vec![],missing:BTreeSet::new(),findings:vec![],trace:vec![],compared:BTreeSet::new()};
        if opt.baseline.is_some() && old.is_none(){me.gap("Missing baseline case");}
        if let Some(base)=old {
            if base.id!=b.id || base.report["viewport"]!=r["viewport"] { me.gap("Baseline case ID or viewport differs"); }
            if base.report["status"]!="pass"{me.gap("Baseline lacks a passing verdict");}
        }
        if r["status"]=="incomplete" || r["position"]!=r["total"] {me.gap("Guest did not finish the full scenario");}
        if r["inspection"]["truncated"]==true || num(&r["inspection"]["dropped_frames"])>0 {me.gap("Incomplete frame sequence");}
        if r["inspection"]["gpu"]["status"]=="incomplete" {me.gap("Incomplete GPU evidence");}
        if r["version"]==1 && r["status"].is_null(){me.gap("Missing guest verdict");}
        if r["total"].as_u64().unwrap_or(0)>0 && rows(&r["events"]).is_empty(){me.gap("Missing events");}
        for m in rows(&r["missing"]) {me.gap(&m.to_string());}
        let events=rows(&r["events"]);
        let previous=old.map(|o|rows(&o.report["events"])).unwrap_or_default();
        let start=json!({"step_id":"load","seq":0,"t_ms":num(&b.case["initial_ms"])});
        // A named guest observation carries more detail than a derivative image or hit count at the same tick.
        if r["first"].is_object(){me.record(compact(&r["first"]));}
        me.hits(&r["initial_hits"],&start);
        if num(&r["initial_pixels"]["changed"])>0 {me.record(note(&start,"pixels","",&r["initial_pixels"]["changed"],&json!(0)));}
        for f in &b.frames {
            me.hits(&f["hit_summary"],f);
            me.hits(&f["hit_evidence"],f);
            if num(&f["hits_changed"])>0 && f["hit_summary"].is_null() {
                if r["hits"]["changed"]==f["hits_changed"] && b.frames.last()==Some(f){me.hits(&r["hits"],f);}
                else {
                    let mut diff=note(f,"hits","",&f["hits_changed"],&json!(0));
                    if f["seq"]==0 {diff["action"]=json!("load");}
                    me.record(diff);
                }
            }
            for diff in rows(&f["inspection"]){me.extension(diff,f);}
        }
        for (i,ev) in events.iter().enumerate(){
            let a=&ev["a"];
            let c=&ev["b"];
            if i>0 && (num(&ev["seq"])<=num(&events[i-1]["seq"]) || num(&ev["t_ms"])<num(&events[i-1]["t_ms"])) {
                me.gap("Events out of logical order");
            }
            if a.is_object() && c.is_object(){me.behavior(ev,a,c,"");}
            else if !a.is_null() || !c.is_null(){me.gap("One-sided event");}
            if old.is_some(){
                if let Some(before)=previous.get(i).filter(|x|x["step_id"]==ev["step_id"] && x["input"]["method"]==ev["input"]["method"]){
                    for s in ["a","b"] {me.behavior(ev,&before[s],&ev[s],&format!("baseline.{s}."));}
                } else { me.gap("Baseline events do not align by step and method"); }
            }
            let trace=|v:&V|json!({"route":v["route"],"focus":v["interaction"]["focus"],"capture":v["interaction"]["capture"],
                "overlays":v["interaction"]["overlays"],"cursor":v["interaction"]["cursor_icon"],"effects":v["effects"]});
            me.trace.push(json!({"step_id":ev["step_id"],"seq":ev["seq"],"t_ms":ev["t_ms"],"action":ev["input"]["method"],
                "target":target(ev),"a":trace(a),"b":trace(c)}));
        }
        if old.is_some() && previous.len()!=events.len(){me.gap("Baseline event counts differ");}
        let last=events.last().unwrap_or(&start);
        me.hits(&r["hits"],last);
        for f in rows(&r["inspection"]["findings"]){me.extension(f,last);}
        if num(&r["pixels"]["changed"])>0 && b.frames.is_empty(){me.record(note(last,"pixels","",&r["pixels"]["changed"],&json!(0)));}
        if r["status"]=="fail" && me.findings.is_empty(){me.record(note(last,"guest assertion",target(last),&V::Null,&V::Null));}
        me
    }
    pub fn finish(mut self,b:&Bundle,dest:&Path,dir:&str,views:Vec<V>)->Result<V>{
        let r=&b.report;
        let first=self.first();
        let n=|key:&str|views.iter().filter(|v|!v[key].is_null()).count();
        let steps=rows(&b.case["steps"]);
        let first_action=self.findings.iter().filter(|x|{
            let field=name(&x["field"]);
            num(&x["seq"])>0 && x["at"]!="final_capture" && (x["input"].is_object() ||
                ["route.","effects.","interaction.","state."].iter().any(|k|field.starts_with(k)))
        }).min_by_key(|x|num(&x["seq"])).cloned();
        let mut replay=V::Null;
        if b.case.is_object() {
            write(&dest.join("case.json"),&b.case)?;
            replay=json!(format!("{dir}/case.json"));
            if let Some(i)=steps.iter().position(|s|s["id"]==first["step_id"]) {
                let mut prefix=b.case.clone();
                prefix["steps"]=json!(&steps[..=i]);
                write(&dest.join("prefix.json"),&prefix)?;
                replay=json!(format!("{dir}/prefix.json"));
            }
        }
        if self.compared.is_empty(){ self.gap("No comparable observations"); }
        if matches!(r["status"].as_str(),Some(s) if !matches!(s,"pass"|"fail"|"incomplete")){self.gap("Unknown verdict");}
        let status=if !self.missing.is_empty() {"incomplete"} else if !first.is_null() {"fail"} else {"pass"};
        let preferred=views.iter().position(|v|!first.is_null() && v["seq"]==first["seq"] && v["step_id"]==first["step_id"])
            .or_else(||views.iter().position(|v|!first.is_null() && v["step_id"]==first["step_id"]));
        write(&dest.join("events.json"),&json!(self.trace))?;
        let details=json!({"inspection":r["inspection"],"a":r["a"],"b":r["b"],"hits":r["hits"],"pixels":r["pixels"],
            "hus":r["hus"],"identity":r["identity"],"variants":r["variants"],"capabilities":r["capabilities"],"viewport":r["viewport"]});
        write(&dest.join("details.json"),&details)?;
        let mut unavailable=vec![];
        for k in ["layout","route","state","effects","sampled routes","RGBA","motion","terminal cells","GPU pair","cursor exclusion"]{
            if !self.compared.contains(k){unavailable.push(k);}
        }
        Ok(json!({"id":b.id,"status":status,"dir":dir,"scope":self.compared,"unavailable":unavailable,"missing":self.missing,
            "first":first,"first_action":first_action,
            "guest_assertion":compact(&r["first"]),"findings":self.findings,"replay":replay,
            "events":self.trace.len(),"frames":views.len(),"gpu_pairs":n("gpu"),"cell_pairs":n("cells"),"pixel_pairs":n("pixels"),
            "hit_samples":r["hits"]["sampled"],"hit_changes":r["hits"]["changed"],"probes":b.companion["probes"].as_u64().or(r["probes"].as_u64()),
            "preferred":preferred,"selected":self.selection,"views":views,"renderer":r["pixels"],"runtime":r["hus"],
            "identity":r["identity"],"capabilities":r["capabilities"],"variants":r["variants"]}))
    }
}
