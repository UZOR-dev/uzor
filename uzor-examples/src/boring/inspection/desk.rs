use super::*;
use bundle::Image;
use wire::Session;

pub(in crate::boring) struct Desk {
    pub(super) config:Options,
    pub(super) case:Value,
    session:Session,
    pub(super) report:Value,
    pub(super) selected:String,
    pub(super) recording:bool,
    pub(super) branch:Option<Value>,
    pub(super) images:BTreeMap<String,Image>,
    pub(super) mode:usize,
    pub(super) message:String,
    pub(super) graph:Value,
    pub(super) history:Vec<Value>,
    pub(super) imported:Option<(PathBuf,Value,usize)>,
    pub(super) evidence:Option<PathBuf>,
    pub(super) last_saved:Option<PathBuf>,
    pub(super) job:Option<std::sync::mpsc::Receiver<Result<Value,String>>>,
    pub(super) offset:usize,
    pub(super) log:Vec<Value>,
    pub(super) serial:usize,
    pub(super) page:usize,
    pub(super) choices_open:bool,
    live:Option<Value>,
}

impl Desk {
    pub(super) fn open(config:Options,mut case:Value)->Result<Self,String>{
        let meta=case.as_object_mut().ok_or("missing scenario")?.remove("authoring").unwrap_or_default();
        let mut session=Session::new(&case,config.guest.as_deref())?;
        if config.guest.is_some(){explore::negotiate(&mut session,&case)?;}
        let pos=meta["position"].as_u64().unwrap_or_default() as usize;
        let mut desk=Self{config,case,session,report:Value::Null,
            selected:meta["selected"].as_str().unwrap_or("editor").to_owned(),recording:false,
            branch:meta.get("branch").filter(|p|p.is_object()).cloned(),images:BTreeMap::new(),
            mode:0,message:String::new(),graph:Value::Null,history:array(&meta["history"]).to_vec(),
            imported:None,evidence:None,last_saved:None,job:None,offset:0,log:vec![],serial:0,page:0,
            choices_open:false,live:None};
        desk.seek(pos)?;
        if let Some(dir)=desk.config.input.clone(){desk.import(&dir)?;}
        Ok(desk)
    }
    pub(super) fn pos(&self)->usize{
        self.imported.as_ref().map_or_else(||self.report["position"].as_u64().unwrap_or(0) as usize,|(_,_,p)|*p)
    }
    pub(super) fn nodes(&self)->&[Value]{array(&self.report["a"]["nodes"])}
    pub(super) fn actions(&self)->Vec<Value>{explore::choices(&self.report)}
    pub(super) fn steps(&self)->&[Value]{array(&self.case["steps"])}
    pub(super) fn recipe(&self)->Value{
        let mut c=self.case.clone();
        c["authoring"]=json!({"position":self.pos(),"selected":self.selected,"branch":self.branch,
            "history":self.history});
        c
    }
    pub(in crate::boring) fn summary(&self)->Value{
        json!({"position":self.pos(),"total":self.steps().len(),"selected":self.selected,"recording":self.recording,
            "message":self.message,"run":self.report["status"],"busy":self.job.is_some(),"mode":self.mode,
            "source":self.imported.as_ref().map(|(dir,_,i)|(dir,i)),"coverage":self.graph["coverage"],
            "evidence":self.evidence,"last_saved":self.last_saved})
    }
    pub(in crate::boring) fn state(&self)->Value{
        let result=if self.report["review"]["report"]["status"].is_string(){&self.report["review"]["report"]}
            else if self.mode==4 && self.graph["status"].is_string(){&self.graph}else{&self.report};
        let first=if result["first"].is_object(){&result["first"]}
            else if result["cases"][0]["first"].is_object(){&result["cases"][0]["first"]}else{&self.report["first"]};
        json!({"version":1,"status":result["status"],"first":first,
            "missing":self.report["missing"],"desk":self.summary(),"recipe":self.recipe(),
            "observations":self.report,"exploration":self.graph,"actions":self.log})
    }
    fn show(&mut self,mut report:Value)->Result<(),String>{
        use base64::{Engine,engine::general_purpose::STANDARD};
        let images=report.as_object_mut().ok_or("invalid observation")?.remove("images").unwrap_or_default();
        let mut planes=BTreeMap::new();
        for k in ["a","b","hits","pixels"]{
            if let Some(data)=images[k].as_str(){
                let image=bundle::decode(&STANDARD.decode(data).map_err(err)?)?;
                if image.1!=report["width"] || image.2!=report["height"] {return Err("unexpected plane dimensions".into())}
                planes.insert(k.into(),image);
            }
        }
        self.images=planes;
        self.report=report;
        self.imported=None;
        self.mode=0;
        Ok(())
    }
    fn seek(&mut self,n:usize)->Result<(),String>{
        if n>self.steps().len(){return Err("checkpoint outside scenario".into())}
        let r=explore::run(&mut self.session,&self.case,n,self.config.guest.is_some(),true)?;
        self.show(r)
    }
    fn replace(&mut self,c:Value,pos:usize)->Result<(),String>{
        let c=normalize(c)?;
        let r=explore::run(&mut self.session,&c,pos,self.config.guest.is_some(),true)?;
        self.show(r)?;
        self.case=c;
        Ok(())
    }
    fn save_branch(&mut self){
        self.branch=Some(json!({"case":self.case,"position":self.pos(),"selected":self.selected}));
    }
    fn record(&mut self,a:&Value)->Result<(),String>{
        explore::allowed(&self.report,a)?;
        let mut c=self.case.clone();
        let pos=self.pos();
        let mut steps=self.steps()[..pos].to_vec();
        let mut count=pos;
        let id=loop {
            count+=1;
            let name=format!("record-{count}");
            if steps.iter().all(|s|s["id"]!=name){break name}
        };
        steps.push(explore::step_for(a,&id));
        c["steps"]=json!(steps);
        if pos<self.steps().len(){self.save_branch();}
        self.replace(c,pos+1)?;
        self.selected=a["selector"].as_str().unwrap_or("").into();
        Ok(())
    }
    fn compose(&mut self,action:&str)->Result<(),String>{
        if self.case["component"]=="settings" && self.selected=="value"{
            let op=match action{
                "isolate"=>"isolate","compose"=>"reinsert","bind"|"model"=>"bind",
                _=>return Err("settings supports isolate, bind and reinsert".into())
            };
            let mut params=json!({"selector":"value","operation":op});
            if op=="bind" {
                params["value"]=if let Some(file)=&self.config.model{bundle::read(file)?["value"].clone()}else{json!(42)};
            }
            let pos=self.pos();
            let mut steps=self.steps()[..pos].to_vec();
            let step=json!({"id":format!("slot-{}",pos+1),"method":"slot","mode":"semantic","params":params,"dt_ms":0});
            explore::permission(&self.report,&step)?;
            steps.push(step);
            let mut c=self.case.clone();
            c["steps"]=json!(steps);
            if pos<self.steps().len(){self.save_branch();}
            return self.replace(c,pos+1)
        }
        if self.case["component"]!=panel::COMPONENT || self.config.guest.is_some(){
            return Err("guest supplies read-only B1 nodes. No editable slot contract".into())
        }
        let mut c=self.case.clone();
        let f=&mut c["fixture"];
        let state=&self.report["a"]["state"];
        let focus=&self.report["a"]["interaction"]["focus"];
        f["resume"]=state.clone();f["focus"]=focus.clone();
        let chosen=&self.selected;
        let slots=f["slots"].as_array_mut().ok_or("no slots")?;
        let i=slots.iter().position(|v|v["key"]==*chosen).ok_or("select an editable node")?;
        match action{
            "isolate"=>f["isolated"]=json!(chosen),
            "model"=>{
                let model=if let Some(file)=&self.config.model {bundle::read(file)?}else{f["sample"].clone()};
                if !model.is_object(){return Err("expected recorded model".into())}
                f["sample"]=f["model"].take();f["model"]=model;
            }
            "swap"|"bind"=>{
                let j=(1..slots.len()).map(|n|(i+n)%slots.len()).find(|&j|slots[j]["slot"]==slots[i]["slot"])
                    .ok_or("no compatible slot")?;
                if action=="swap"{slots.swap(i,j);}
                else{
                    if slots[i]["role"]!="row"{return Err("select a row binding".into())}
                    let a=slots[i]["binding"].take();
                    slots[i]["binding"]=slots[j]["binding"].take();
                    slots[j]["binding"]=a;
                }
            }
            "compose"=>{f.as_object_mut().unwrap().remove("isolated");}
            _=>return Err("unknown edit".into())
        }
        let target=f["isolated"].as_str().unwrap_or("save");
        let mut step=json!({"id":"verify","dt_ms":20,"mode":"semantic","method":"click","params":{"target":target}});
        if target=="save"{step["expect"]=json!({"effects.counts.save":1});}
        c["steps"]=json!([step]);
        let before=json!({"op":action,"key":chosen,"focus":focus,"draft":state["draft"]});
        let previous=self.recipe();
        self.replace(c,0)?;
        if self.report["a"]["state"]["draft"]!=before["draft"] || self.report["a"]["interaction"]["focus"]!=before["focus"]{
            return Err("draft or focus changed while composing".into())
        }
        if self.branch.is_none(){
            let mut original=previous;
            let meta=original.as_object_mut().unwrap().remove("authoring").unwrap();
            self.branch=Some(json!({"case":original,"position":meta["position"],"selected":meta["selected"]}));
        }
        self.history.push(before);
        Ok(())
    }

    fn output(&mut self,what:&str)->Result<PathBuf,String>{
        let root=self.config.out.as_ref().ok_or("choose --inspection --out NEW_DIR to write evidence")?;
        self.serial+=1;
        Ok(root.join(format!("{:03}-{what}",self.serial)))
    }

    pub(super) fn import(&mut self,dir:&Path)->Result<(),String>{
        let report=bundle::read(&dir.join("report.json"))?;
        if report["version"]!=1 {return Err("not a v1 evidence bundle".into())}
        let case=normalize(bundle::read(&dir.join("case.json"))?)?;
        let index=array(&report["frames"]).iter().position(|f|bundle::matches_first(f,&report["first"]))
            .unwrap_or_else(||array(&report["frames"]).len().saturating_sub(1));
        if self.imported.is_none(){self.live=Some(self.case.clone());}
        self.case=case;
        self.evidence=Some(dir.to_owned());
        self.imported=Some((dir.to_owned(),report,index));
        self.recording=false;
        self.load_frame(index)
    }
    fn load_frame(&mut self,i:usize)->Result<(),String>{
        let (dir,r,index)=self.imported.as_mut().ok_or("missing bundle")?;
        let frame=array(&r["frames"]).get(i).ok_or("missing checkpoint")?;
        *index=i;
        let mut images=BTreeMap::new();
        for k in ["a","b","hits","pixels"]{
            if let Some(path)=frame[k].as_str(){images.insert(k.into(),bundle::read_image(dir,path)?);}
        }
        self.report=r.clone();
        self.report["events"]=json!(array(&r["events"]).iter()
            .filter(|e|e["seq"].as_u64()<=frame["seq"].as_u64()).collect::<Vec<_>>());
        if frame["seq"]==0{
            for k in ["a","b"]{self.report[k]=Value::Null;}
        }
        if let Some(event)=array(&r["events"]).iter().find(|e|e["seq"]==frame["seq"]){
            for k in ["a","b"]{self.report[k]=event[k].clone();}
        }
        self.report["checkpoint"]=frame.clone();
        self.images=images;
        self.mode=0;
        Ok(())
    }

    fn helper(&mut self,action:&str)->Result<(),String>{
        let out=self.output(action)?;
        let mut cmd=if action=="hus"{
            let path=self.output("hus-case.json")?;
            bundle::write(&path,&self.case)?;
            let mut cmd=wire::program(self.config.hus.as_deref().ok_or("supply --hus EXE")?);
            if self.case["component"]==panel::COMPONENT || self.config.guest.is_some(){
                cmd.arg("--connect").arg(wire::mount(self.case.clone(),self.config.guest.clone(),out.with_extension("wire"))?.to_string());
            }
            cmd.arg("--case").arg(path);
            cmd
        }else{
            let mut cmd=wire::program(self.config.inspect.as_deref().ok_or("supply --inspect EXE")?);
            cmd.arg("--input").arg(self.evidence.as_ref().ok_or("import or export a bundle first")?);
            if let Some(path)=&self.config.baseline{cmd.arg("--baseline").arg(path);}
            cmd
        };
        let status=cmd.arg("--out").arg(&out).status().map_err(err)?;
        if !matches!(status.code(),Some(0..=2)){return Err(format!("helper failed {status}"))}
        if action=="hus"{self.import(&out)?;}else{
            let report=bundle::read(&out.join("report.json"))?;
            self.report["review"]=json!({"report":report,"path":out,"exit":status.code()});
            if out.join("overview.png").is_file(){
                self.images.insert("overview".into(),bundle::read_image(&out,"overview.png")?);
                self.mode=3;
            }else if report["summary"]["cell_pairs"].as_u64().unwrap_or(0)>0 {
                self.mode=0;
            }else{return Err("review has no contact sheet or cell pairs".into())}
        }
        self.message=format!("{} · {}",status.code().unwrap(),out.display());
        Ok(())
    }
    pub(super) fn background(&mut self)->Result<(),String>{
        let dir=self.output("explore")?;
        fs::create_dir(&dir).map_err(err)?;
        let options=self.config.clone();
        let case=self.case.clone();
        let (tx,rx)=std::sync::mpsc::channel();
        self.job=Some(rx);
        std::thread::spawn(move || {let _=tx.send(explore_into(&options,&case,&dir));});
        Ok(())
    }
    pub(in crate::boring) fn update(&mut self){
        let Some(rx)=&self.job else{return};
        match rx.try_recv(){
            Ok(Ok(graph))=>{self.message=graph["status"].to_string();self.graph=graph;self.mode=4;self.page=0;}
            Ok(Err(e))=>self.message=e,
            Err(std::sync::mpsc::TryRecvError::Empty)=>return,
            Err(_)=>self.message="Worker disconnected".into(),
        }
        self.job=None;
    }
    pub(super) fn perform(&mut self,action:&str)->Result<(),String>{
        self.message.clear();
        let (op,arg)=action.split_once('=').unwrap_or((action,""));
        if self.imported.is_some() && !matches!(op,"step"|"prev"|"first"|"reset"|"hits"|"pixels"|"pair"|"inspect"|"import"|"seek"){
            return Err("reset to return to the live recipe".into())
        }
        match op{
            "record"=>self.recording=!self.recording,
            "branch"=>{self.save_branch();self.recording=true;}
            "restore"=>{
                let old=self.branch.clone().ok_or("no branch")?;
                self.save_branch();
                self.replace(old["case"].clone(),old["position"].as_u64().ok_or("missing position")? as usize)?;
                self.selected=old["selected"].as_str().unwrap_or("").into();
                self.recording=false;
            }
            "select"=>self.selected=arg.into(),
            "tap"=>{
                let a=self.actions().into_iter().find(|a|a["selector"]==arg && a["method"]=="click").ok_or("no click action")?;
                self.record(&a)?;
            }
            "act"=>{
                let index=arg.parse::<usize>().map_err(err)?;
                let a=self.actions().get(index).cloned().ok_or("action not found")?;
                self.record(&a)?;
            }
            "seek"|"step"|"prev"|"first"=>{
                let imported=self.imported.is_some();
                let frame=self.imported.as_ref();
                let n=frame.map_or(self.pos(),|(_,_,p)|*p);
                let target=match op{
                    "seek"=>arg.parse().map_err(err)?,
                    "prev"=>n.saturating_sub(1),
                    "step"=>n+1,
                    _=>{
                        if let Some((_,r,_))=frame{
                            array(&r["frames"]).iter().position(|f|bundle::matches_first(f,&r["first"])).ok_or("no divergence")?
                        }else{
                            self.seek(self.steps().len())?;
                            if self.report["first"]["seq"]==0{0}else{
                                1+self.steps().iter().position(|s|s["id"]==self.report["first"]["step_id"]).ok_or("no divergence")?
                            }
                        }
                    }
                };
                if imported{self.load_frame(target)?;}else{self.seek(target)?;}
            }
            "reset"=>{
                self.recording=false;
                if let Some(case)=self.live.take(){self.case=case;}
                self.seek(0)?;
            }
            "replay"=>{self.recording=false;self.seek(self.steps().len())?;}
            "isolate"|"model"|"compose"|"swap"|"bind"=>self.compose(op)?,
            "save"=>{
                let file=self.output("recipe.json")?;
                bundle::write(&file,&self.recipe())?;
                self.message=file.display().to_string();
                self.last_saved=Some(file);
            }
            "open"=>{
                let file=self.last_saved.as_ref().ok_or("no saved recipe")?;
                let mut c=normalize(bundle::read(file)?)?;
                let meta=c.as_object_mut().unwrap().remove("authoring").ok_or("no checkpoint")?;
                self.replace(c,meta["position"].as_u64().ok_or("missing position")? as usize)?;
                self.selected=meta["selected"].as_str().unwrap_or("").into();
                self.history=array(&meta["history"]).to_vec();
                self.branch=meta.get("branch").filter(|b|b.is_object()).cloned();
            }
            "verify"=>{
                let a=self.session.inspect()?;
                let b=self.session.inspect()?;
                if a!=b {return Err("inspect changed live state".into())}
                self.message="Stable snapshot".into();
            }
            "explore"=>{
                let dir=self.output("explore")?;
                fs::create_dir(&dir).map_err(err)?;
                self.graph=explore_into(&self.config,&self.case,&dir)?;
                self.mode=4;
                self.page=0;
            }
            "edge"=>{
                let i=arg.parse::<usize>().map_err(err)?;
                let edge=array(&self.graph["edges"]).get(i).ok_or("select an explored transition")?;
                let mut c=self.graph["scenario"].clone();
                let mut steps=array(&edge["prefix"]).to_vec();
                steps.push(edge["step"].clone());
                c["steps"]=json!(steps);
                self.save_branch();
                self.replace(c,steps.len())?;
                self.recording=true;
            }
            "actions"=>{self.choices_open=!self.choices_open;self.page=0;}
            "page"=>{
                let len=if self.mode==4{array(&self.graph["edges"]).len()}else{self.actions().len()};
                self.page=if self.page+8<len{self.page+8}else{0};
            }
            "minimize"=>{
                let (case,r,proof)=explore::minimize(&mut self.session,&self.case,self.config.guest.is_some())?;
                if r["status"]!="fail"{return Err("no difference to minimize".into())}
                self.save_branch();self.replace(case,r["position"].as_u64().unwrap() as usize)?;
                self.history.push(proof);
            }
            "export"=>{
                let dir=self.output("bundle")?;
                fs::create_dir(&dir).map_err(err)?;
                let r=bundle::export(&mut self.session,&self.case,self.config.guest.is_some(),&dir)?;
                self.seek(array(&r["frames"]).len()-1)?;
                self.message=dir.display().to_string();
                self.evidence=Some(dir);
            }
            "import"=>self.import(&self.evidence.clone().or(self.config.input.clone()).ok_or("choose --input DIR")?)?,
            "hus"|"inspect"=>self.helper(op)?,
            "pair"=>self.mode=0,"hits"=>self.mode=1,"pixels"=>self.mode=2,"graph"=>self.mode=4,
            "more"=>self.offset=if self.offset+6<self.nodes().len(){self.offset+6}else{0},
            "fault"=>{
                if self.case["component"]!=panel::COMPONENT {return Err("only for synthetic rows".into())}
                let mut c=self.case.clone();
                c["b"]["defect"]=json!(if c["b"]["defect"]=="none"{"double_save"}else{"none"});
                self.replace(c,self.pos())?;
            }
            _=>return Err(format!("unknown workshop operation {action}"))
        }
        self.log.push(json!({"command":action,"position":self.pos(),"status":self.report["status"],
            "first":self.report["first"]["field"],"focus":self.report["a"]["interaction"]["focus"],
            "state":self.report["a"]["state"],"effects":self.report["b"]["effects"]["counts"],
            "message":self.message}));
        Ok(())
    }
}
