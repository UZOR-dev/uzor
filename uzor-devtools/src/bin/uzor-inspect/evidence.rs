//! Import recorded observations without treating them as executable launch instructions.
use super::*;
use std::path::Component;

pub fn optional(root: &Path, file: &str) -> Result<V> {
    if !root.join(file).try_exists()? { return Ok(V::Null); }
    read(&local(root, file)?)
}
pub fn local(root: &Path, file: &str) -> Result<PathBuf> {
    let relative = Path::new(file);
    if file.is_empty() || file.contains(':') || !relative.components().all(|c| matches!(c,Component::Normal(_))) {
        return Err("Expected a relative evidence filename".into());
    }
    let base = root.canonicalize()?;
    let path = base.join(relative).canonicalize()?;
    if !path.starts_with(&base) || !path.is_file() { return Err("Evidence outside bundle".into()); }
    Ok(path)
}

pub struct Source {
    report: PathBuf,
    suite: Option<PathBuf>,
    key: String,
}
pub struct Bundle {
    pub dir: PathBuf,
    pub report: V,
    pub case: V,
    pub frames: Vec<V>,
    pub companion: V,
    pub id: String,
}

fn entries(root: &Path) -> Result<Vec<PathBuf>> {
    let mut paths=Vec::new();
    for file in fs::read_dir(root)? {
        let f=file?;
        if !f.file_type()?.is_symlink() { paths.push(f.path()); }
        if paths.len()>50000 { return Err("Too many directory entries".into()); }
    }
    paths.sort();
    Ok(paths)
}
pub fn catalog(root: &Path) -> Result<BTreeMap<String,Source>> {
    let mut sources=BTreeMap::new();
    let root=root.canonicalize()?;
    let mut add=|key:String,report:PathBuf,suite:Option<PathBuf>| -> Result<()> {
        if sources.len()>=1024 { return Err("More than 1024 cases".into()); }
        let source=Source{report,suite,key:key.clone()};
        if sources.insert(key,source).is_some(){return Err("Duplicate case key".into());}
        Ok(())
    };
    if root.is_file() || root.join("report.json").is_file() || root.join("steps.json").is_file() {
        let path=if root.is_file(){root}else if root.join("report.json").is_file(){local(&root,"report.json")?}else{local(&root,"steps.json")?};
        add("single".into(),path,None)?;
    } else if root.join("verified").is_dir() && root.join("cases").is_dir() {
        for f in entries(&root.join("cases"))? {
            if f.extension().and_then(|s|s.to_str())!=Some("json") { continue; }
            let key=f.file_stem().and_then(|s|s.to_str()).ok_or("Invalid case name")?.to_owned();
            let detailed=root.join(&key).join("report.json");
            let path=if detailed.is_file(){detailed}else{root.join("verified").join(format!("{key}.json"))};
            add(key,path,Some(root.clone()))?;
        }
    } else {
        for d in entries(&root)? {
            if d.join("report.json").is_file() || d.join("steps.json").is_file() {
                let key=d.file_name().unwrap().to_string_lossy().to_string();
                let suffix=if d.join("report.json").is_file(){"report.json"}else{"steps.json"};
                let file=local(&root,&format!("{key}/{suffix}"))?;
                add(key,file,None)?;
            }
        }
    }
    Ok(sources)
}

impl Source {
    pub fn load(self) -> Result<Bundle> {
        let key=&self.key;
        let dir=self.report.parent().ok_or("Invalid source")?.to_owned();
        if let Some(base)=&self.suite {
            if !self.report.canonicalize()?.starts_with(base) { return Err("Missing or external verified report".into()); }
        }
        let mut report=read(&self.report)?;
        if report["schema"]=="uzor-inspect/1" {return Err("Use the original captured bundle, not a review index".into());}
        let mut case=optional(&dir,"case.json")?;
        // A recorder may preserve the original v1 reply after every step.
        // Never project the final assertion back onto earlier observations.
        if report.is_array(){
            let timeline=rows(&report);
            let mut last=timeline.last().ok_or("Empty timeline")?.clone();
            if timeline.len()>2048 || last["total"].as_u64()!=Some(timeline.len() as u64-1){
                return Err("Partial v1 timeline".into());
            }
            if case.is_null(){
                if let (Some(parent),Some(stem))=(dir.parent(),dir.file_name().and_then(|v|v.to_str())){
                    case=optional(parent,&format!("{stem}.json"))?;
                }
            }
            let mut files=Vec::new();
            for (p,snapshot) in timeline.iter().enumerate(){
                if snapshot["version"]!=1 || snapshot["position"]!=p || snapshot["case_id"]!=last["case_id"]
                    || !rows(&snapshot["missing"]).is_empty() || snapshot["total"]!=last["total"] {
                    return Err("Unconfirmed recorded step".into());
                }
                let ev=rows(&snapshot["events"]).last().unwrap_or(&V::Null);
                let mut frame=json!({"step_id":ev["step_id"].as_str().unwrap_or("load"),
                    "seq":num(&ev["seq"]),"t_ms":ev["t_ms"].as_u64().unwrap_or(num(&case["initial_ms"])),
                    "a":format!("{p}-a.png"),"b":format!("{p}-b.png"),"hit_summary":snapshot["hits"],
                    "render":snapshot["pixels"],"link":{"hus":snapshot["pixels"]["frame_ids"]}});
                let hit=format!("{p}-hits.png");
                if dir.join(&hit).is_file(){frame["hits"]=json!(hit);}
                files.push(frame);
            }
            last["frames"]=V::Array(files);
            report=last;
        }
        let mut companion=V::Null;
        let mut linked=V::Null;
        let mut prefix=String::new();
        if let Some(base)=&self.suite {
            case=read(&local(base,&format!("cases/{key}.json"))?)?;
            companion=optional(base,&format!("{key}.json"))?;
            if self.report.file_name().unwrap()!="report.json" {
                linked=optional(&dir,&format!("{key}.linked.json"))?;
                prefix=format!("{key}.");
            }
        }
        if !report.is_object() || (report.get("version").is_some() && report["version"]!=1) {
            return Err("Unsupported parity version or format".into());
        }
        let id=report["case_id"].as_str().or(case["id"].as_str()).unwrap_or(key).to_owned();
        if id.len()>512 || (case["id"].is_string() && id!=case["id"]) || (companion["id"].is_string() && id!=companion["id"]) {
            return Err("Case and report identity mismatch".into());
        }
        let mut frames=rows(&report["frames"]).to_vec();
        let events=rows(&report["events"]);
        let steps=rows(&case["steps"]);
        if frames.is_empty() && !linked.is_null() {
            if rows(&linked).len()!=steps.len()+1 {return Err("Partial linked timeline".into());}
            for (p,link) in rows(&linked).iter().enumerate() {
                if link["position"].as_u64()!=Some(p as u64) {return Err("Out-of-order linked checkpoint".into());}
                let base=format!("{key}.step-{p:02}");
                let step=if p==0 {"load"}else{name(&steps[p-1]["id"])};
                let ev=events.iter().rev().find(|e|e["step_id"]==step).unwrap_or(&V::Null);
                let mut f=json!({"step_id":step,"seq":num(&ev["seq"]),"t_ms":ev["t_ms"].as_u64().unwrap_or(num(&case["initial_ms"])),
                    "a":format!("{base}.a.png"),"b":format!("{base}.b.png"),"link":link});
                for suffix in ["gpu_a","gpu_b","hits"] {
                    let file=format!("{base}.{suffix}.png");
                    if dir.join(&file).is_file() {f[suffix]=json!(file);}
                }
                frames.push(f);
            }
        }
        if frames.is_empty() {
            let ev=events.last().unwrap_or(&V::Null);
            let mut f=json!({"step_id":ev["step_id"].as_str().unwrap_or("load"),"seq":num(&ev["seq"]),"t_ms":ev["t_ms"]});
            for s in ["a","b","hits","gpu_a","gpu_b"] {
                let file=format!("{prefix}{s}.png");
                if dir.join(&file).is_file(){f[s]=json!(file);}
            }
            if !f["a"].is_null() || !f["b"].is_null(){ frames.push(f); }
        }
        if let Some(last)=frames.last_mut().filter(|v|v.is_object() && v["hits"].is_null()) {
            let hit=format!("{prefix}hits.png");
            if dir.join(&hit).is_file() && last["seq"].as_u64().unwrap_or(0)==events.last().map(|x|num(&x["seq"])).unwrap_or(0) {
                last["hits"]=json!(hit);
            }
        }
        if frames.len()>2048 || events.len()>65536 {return Err("Timeline too long".into());}
        if frames.iter().any(|f|!f.is_object()){return Err("Invalid frame descriptor".into());}
        Ok(Bundle {dir,report,case,frames,id,companion})
    }
}
impl Bundle {
    pub fn event(&self, frame:&V)->&V {
        let events=rows(&self.report["events"]);
        events.iter().rev().find(|ev| ev["step_id"]==frame["step_id"] && (!frame["seq"].is_number() || ev["seq"]==frame["seq"]))
            .or_else(|| events.iter().rev().find(|ev|ev["step_id"]==frame["step_id"])).unwrap_or(&V::Null)
    }
    pub fn obs(&self, frame:&V, side:&str)->&V {
        let ev=self.event(frame);
        if !ev[side].is_null(){&ev[side]}
        else if self.frames.last()==Some(frame){&self.report[side]}
        else {&V::Null}
    }
}
