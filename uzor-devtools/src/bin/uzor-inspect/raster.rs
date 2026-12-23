//! Score original straight RGBA samples before drawing any overlay or scaled preview.
use super::*;
use audit::Audit;
mod export;
pub use export::{export, sheet};

#[derive(Clone)]
struct Image { w:usize, h:usize, data:Vec<u8> }
type Pair=[Image;2];

impl Image {
    fn decode(bytes:&[u8])->Result<Self>{
        let mut decoder=png::Decoder::new(bytes);
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader=decoder.read_info()?;
        let (w,h)=(reader.info().width as usize,reader.info().height as usize);
        if w==0 || h==0 || w>16384 || h>16384 || w*h>12_000_000 { return Err("Invalid frame dimensions".into()); }
        let mut bytes=vec![0;reader.output_buffer_size()];
        let frame=reader.next_frame(&mut bytes)?;
        bytes.truncate(frame.buffer_size());
        let data=match frame.color_type {
            png::ColorType::Rgba=>bytes,
            png::ColorType::Rgb=>bytes.chunks_exact(3).flat_map(|c|[c[0],c[1],c[2],255]).collect(),
            png::ColorType::Grayscale=>bytes.into_iter().flat_map(|v|[v,v,v,255]).collect(),
            png::ColorType::GrayscaleAlpha=>bytes.chunks_exact(2).flat_map(|v|[v[0],v[0],v[0],v[1]]).collect(),
            _=>return Err("Unsupported PNG encoding".into())
        };
        if data.len()!=w*h*4{return Err("Unexpected raster size".into());}
        Ok(Self{w,h,data})
    }
    fn same(&self,b:&Self)->bool{self.w==b.w && self.h==b.h}
    fn id(&self)->String {
        // Match the v1 offscreen frame ID. Evidence identity only.
        let mut h=0xcbf29ce484222325u64;
        for &v in &self.data { h=(h ^ v as u64).wrapping_mul(0x100000001b3); }
        format!("{h:016x}")
    }
}
fn bytes(root:&Path,v:&V)->Result<Vec<u8>> {
    let path=evidence::local(root,name(v))?;
    if path.metadata()?.len()>64<<20 {return Err("Oversized PNG".into());}
    Ok(fs::read(path)?)
}
fn pair(b:&Bundle,f:&V,keys:[&str;2])->Result<Pair>{
    let x=bytes(&b.dir,&f[keys[0]])?;
    let y=bytes(&b.dir,&f[keys[1]])?;
    let a=Image::decode(&x)?;
    let c=if x==y{a.clone()}else{Image::decode(&y)?};
    if !a.same(&c){return Err("A and B differ in physical size".into());}
    Ok([a,c])
}
fn ids(pair:&Pair)->V {
    let a=pair[0].id();
    if pair[0].data==pair[1].data {json!([a,a])}else{json!([a,pair[1].id()])}
}
fn delta(a:&[u8],b:&[u8])->u8{
    a[0].abs_diff(b[0]).max(a[1].abs_diff(b[1])).max(a[2].abs_diff(b[2])).max(a[3].abs_diff(b[3]))
}
fn stats(a:&Image,b:&Image,t:u8,mask:&[[usize;4]])->V {
    if !a.same(b){return V::Null;}
    let (mut raw,mut count,mut content,mut max)=(0u64,0u64,0u64,0u8);
    let mut bounds=[a.w,a.h,0,0];
    if a.data!=b.data {
        for (i,(x,y)) in a.data.chunks_exact(4).zip(b.data.chunks_exact(4)).enumerate(){
            if x==y {continue;}
            let d=delta(x,y);
            raw+=1;
            max=max.max(d);
            if d<=t{continue;}
            count+=1;
            let (x,y)=(i%a.w,i/a.w);
            if !mask.iter().any(|r|x>=r[0]&&y>=r[1]&&x<r[0]+r[2]&&y<r[1]+r[3]){content+=1;}
            bounds=[bounds[0].min(x),bounds[1].min(y),bounds[2].max(x+1),bounds[3].max(y+1)];
        }
    }
    let area=if count==0 {V::Null}else{json!([bounds[0],bounds[1],bounds[2]-bounds[0],bounds[3]-bounds[1]])};
    json!({"raw":raw,"changed":count,"max_delta":max,"total":a.w*a.h,"bounds":area,
        "outside_cursor":if mask.is_empty(){V::Null}else{json!(content)}})
}
fn motion(before:&Pair,now:&Pair,t:u8)->V {
    if !before[0].same(&now[0]) {return V::Null;}
    let mut count=[0u64;4];
    if before[0].data!=now[0].data || before[1].data!=now[1].data {
        let cmp=|s:usize| before[s].data.chunks_exact(4).zip(now[s].data.chunks_exact(4));
        for ((x,y),(a,b)) in cmp(0).zip(cmp(1)){
            count[(delta(x,y)>t) as usize+2*(delta(a,b)>t) as usize]+=1;
        }
    }
    json!({"a_only":count[1],"b_only":count[2],"both":count[3]})
}
fn rect(v:&V,dpr:f64,img:&Image)->Option<[usize;4]>{
    let [x,y,w,h]=<[V;4]>::try_from(rows(v).to_vec()).ok()?;
    let (x,y,w,h)=(x.as_f64()?,y.as_f64()?,w.as_f64()?,h.as_f64()?);
    let (l,top)=((x*dpr).floor() as usize,(y*dpr).floor() as usize);
    let (r,btm)=((((x+w)*dpr).ceil() as usize).min(img.w),(((y+h)*dpr).ceil() as usize).min(img.h));
    if r<=l || btm<=top {None}else{Some([l,top,r-l,btm-top])}
}
fn masks(f:&V,a:&Image)->Vec<[usize;4]>{
    rows(&f["cursor_rects"]).iter().filter_map(|v|rect(v,1.,a)).collect()
}
fn controls(b:&Bundle,f:&V,p:&Pair,dpr:f64,t:u8)->V {
    let mut result=BTreeMap::new();
    let equal=p[0].data==p[1].data;
    for side in ["a","b"] {
        let obs=b.obs(f,side);
        let mut list=rows(&obs["interaction"]["bounds"]);
        if list.is_empty(){list=rows(&obs["nodes"]);}
        for node in list.iter().take(2048) {
            let key=node["name"].as_str().or(node["selector"].as_str()).unwrap_or("");
            if key.is_empty(){continue;}
            let Some(r)=["clipped","visible","bounds","rect"].iter().find_map(|k|
                if node[*k].is_array(){Some(rect(&node[*k],dpr,&p[0]))}else{None}).flatten() else {continue;};
            if result.get(key).is_some_and(|v:&V|v["bounds"]==json!(r)){continue;}
            let [x,y,w,h]=r;
            let mut changed=0usize;
            if !equal{
                for j in y..y+h{
                    let start=(j*p[0].w+x)*4;
                    let scan=|s:usize|p[s].data[start..start+4*w].chunks_exact(4);
                    changed+=scan(0).zip(scan(1)).filter(|(l,r)|delta(l,r)>t).count();
                }
            }
            let key=if result.contains_key(key){format!("{key}@{side}")}else{key.to_string()};
            result.insert(key,json!({"bounds":r,"changed":changed,"total":w*h}));
        }
    }
    json!(result)
}
fn cells(a:&V,b:&V)->Result<V>{
    if !a.is_array() || !b.is_array() || rows(a).iter().chain(rows(b)).any(|l|!l.is_string()) {return Err("Missing terminal rows".into());}
    let mut n=0;
    let mut first=V::Null;
    for row in 0..rows(a).len().max(rows(b).len()){
        let (x,y)=(&a[row],&b[row]);
        if x==y{continue;}
        let (left,right)=(name(x).chars().collect::<Vec<_>>(),name(y).chars().collect::<Vec<_>>());
        for col in 0..left.len().max(right.len()).max(1){
            if left.get(col)!=right.get(col) || (col==0 && (x.is_null() || y.is_null())) {
                n+=1;
                if first.is_null(){first=json!({"row":row,"column":col,"a":left.get(col),"b":right.get(col)});}
            }
        }
    }
    Ok(json!({"changed":n,"first":first,"units":"Unicode scalar positions in reported rows"}))
}
fn finding(view:&V,key:&str,detail:&V)->V{
    json!({"field":key,"step_id":view["step_id"],"seq":view["seq"],"t_ms":view["t_ms"],
        "action":view["action"],"target":view["target"],"frame":view["index"],"detail":detail})
}
pub fn compare(b:&Bundle,old:Option<&Bundle>,audit:&mut Audit,opt:&Options,adapter:&V)->Result<Vec<V>>{
    let mut views=vec![];
    let mut prev:Option<Pair>=None;
    let t=opt.threshold;
    if opt.gpu && b.frames.is_empty(){audit.gap("Required hardware frames are absent");}
    if let Some(base)=old {if base.frames.len()!=b.frames.len(){audit.gap("Baseline timeline length differs");}}
    for (i,f) in b.frames.iter().enumerate(){
        let ev=b.event(f);
        let mut v=json!({"index":i,"step_id":f["step_id"],"seq":f["seq"],"t_ms":f["t_ms"],
            "action":ev["input"]["method"].as_str().or(f["action"].as_str()).unwrap_or(if i==0{"load"}else{"frame"}),
            "target":ev["input"]["target"].as_str().or(ev["a"]["route"]["target"].as_str()).or(f["target"].as_str()),
            "hits":f["hits"].is_string(),"link":f["link"]});
        for k in ["session_id","identity","scene_id","cause_seq","phase","commands","layout_revision","source","alpha","color_space",
                  "clock","backend","frame_id","focus","last_change","render","idle","cursor","cursor_state"] {
            if let Some(x)=f.get(k){v[k]=x.clone();}
        }
        if i>0 && (num(&f["t_ms"])<num(&b.frames[i-1]["t_ms"]) || num(&f["seq"])<num(&b.frames[i-1]["seq"])){
            audit.gap("Frame order regressed");
        }
        let old_frame=old.and_then(|base|base.frames.get(i).map(|p|(base,p))).filter(|(_,p)|p["step_id"]==f["step_id"] && p["t_ms"]==f["t_ms"]);
        if old.is_some() && old_frame.is_none(){audit.gap("Baseline frames do not align by step and clock");}
        if f["cells_a"].is_array() || f["cells_b"].is_array(){
            let c=cells(&f["cells_a"],&f["cells_b"])?;
            if num(&c["changed"])>0 {audit.record(finding(&v,"terminal.cells",&c));}
            if let Some((_,before))=old_frame{
                for k in ["cells_a","cells_b"]{
                    let d=cells(&before[k],&f[k])?;
                    if num(&d["changed"])>0{audit.record(finding(&v,&format!("baseline.{k}"),&d));}
                }
            }
            audit.covered("terminal cells");
            v["cells"]=c;
            v["cells_a"]=f["cells_a"].clone();
            v["cells_b"]=f["cells_b"].clone();
        }
        if f["a"].is_string() || f["b"].is_string(){
            let pair_ab=pair(b,f,["a","b"])?;
            let [a,c]=&pair_ab;
            let mask=masks(f,a);
            let dpr=b.report["dpr"].as_f64().or(b.report["viewport"]["dpr"].as_f64()).unwrap_or(1.);
            v["size"]=json!([a.w,a.h]);
            v["dpr"]=json!(dpr);
            v["cursor_rects"]=json!(mask);
            if !mask.is_empty(){audit.covered("cursor exclusion");}
            if f["cursor"]=="separate"{
                audit.covered("separate cursor");
                if f["cursor_state"]["a"]!=f["cursor_state"]["b"]{
                    audit.record(finding(&v,"cursor",&f["cursor_state"]));
                }
            }
            let stat=stats(a,c,t,&mask);
            if let Some(size)=f["size"].as_array() {
                if size!=&vec![json!(a.w),json!(a.h)]{audit.gap("Declared frame size differs from PNG");}
            }
            v["pixels"]=stat;
            audit.covered("RGBA");
            let by_node=controls(b,f,&pair_ab,dpr,t);
            if let Some(m)=by_node.as_object(){
                if let Some((key,_))=m.iter().filter(|(_,x)|num(&x["changed"])>0).min_by_key(|(_,x)|num(&x["total"])){
                    v["changed_control"]=json!(key);
                    if v["target"].is_null(){v["target"]=json!(key);}
                }
            }
            v["controls"]=by_node;
            if num(&v["pixels"]["changed"])>0{audit.record(finding(&v,"pixels",&v["pixels"]));}
            let link=&f["link"];
            let checked=if link["hus"].is_array(){link["hus"].clone()}
                else if f["hash"]["a"].is_string(){json!([f["hash"]["a"],f["hash"]["b"]])}
                else if f["frame_id"].is_array(){f["frame_id"].clone()}
                else {f["render"]["frame_ids"].clone()};
            if checked.is_array() && ids(&pair_ab)!=checked {audit.gap("CPU frame IDs do not match linked observations");}
            if link["gpu"].is_array() && f["gpu_a"].is_null(){audit.gap("Linked GPU images missing");}
            if let Some(before)=&prev {
                v["motion"]=motion(before,&pair_ab,t);
                if v["motion"].is_object(){audit.covered("motion");}
            }
            if let Some((base,p))=old_frame{
                let baseline=pair(base,p,["a","b"])?;
                for (j,key) in ["a","b"].iter().enumerate() {
                    let d=stats(&baseline[j],&pair_ab[j],t,&[]);
                    if d.is_null(){audit.gap("Different baseline resolution");}
                    else if num(&d["changed"])>0{audit.record(finding(&v,&format!("baseline.{key}.pixels"),&d));}
                    v["baseline"][*key]=d;
                }
            }
            if f["gpu_a"].is_string() || f["gpu_b"].is_string(){
                let gpu=pair(b,f,["gpu_a","gpu_b"])?;
                if !a.same(&gpu[0]) {audit.gap("GPU dimensions do not match CPU");}
                let gpu_ids=ids(&gpu);
                if link["gpu"].is_array() && gpu_ids!=link["gpu"] {audit.gap("GPU frame IDs do not match linked observations");}
                let d=stats(&gpu[0],&gpu[1],t,&mask);
                if num(&d["changed"])>0{audit.record(finding(&v,"gpu.pixels",&d));}
                let dev=[&f["gpu"]["adapter"],&b.report["gpu"]["adapter"],&b.report["inspection"]["gpu"],adapter]
                    .into_iter().find(|it|it.is_object() && (it["type"].is_string() || it["device_type"].is_string()));
                let hardware=dev.is_some_and(|it|matches!(it["type"].as_str().or(it["device_type"].as_str()),Some("DiscreteGpu"|"IntegratedGpu"))) &&
                    ![&f["gpu"]["fallback"],&b.report["gpu"]["fallback"],&b.report["inspection"]["gpu"]["fallback"]]
                    .iter().any(|v|**v!=false && !v.is_null());
                if opt.gpu && !hardware{audit.gap("Hardware GPU unconfirmed or fallback active");}
                v["gpu"]=json!({"pair":d,"ids":gpu_ids,"hardware_declared":hardware,"adapter":dev,
                    "cpu_gpu_a":stats(a,&gpu[0],t,&[]),"cpu_gpu_b":stats(c,&gpu[1],t,&[])});
                audit.covered("GPU pair");
            }
            prev=Some(pair_ab);
        } else if v["cells"].is_null(){audit.gap("Frame without paired PNGs or terminal rows");}
        if opt.gpu && v["gpu"].is_null(){audit.gap("Required hardware pair unavailable");}
        views.push(v);
    }
    Ok(views)
}
pub fn select(views:&[V],first:&V)->Vec<usize>{
    let mut picks=BTreeSet::new();
    if !first.is_null(){
        if let Some(i)=first["frame"].as_u64().map(|n|n as usize)
            .or_else(||views.iter().position(|v|v["seq"]==first["seq"] && v["step_id"]==first["step_id"]))
            .or_else(||views.iter().position(|v|v["step_id"]==first["step_id"]))
            .or_else(||views.iter().position(|v|v["seq"]==first["seq"])){
            picks.insert(i.saturating_sub(1));picks.insert(i);
        }
    }
    if let Some((i,_))=views.iter().enumerate().max_by_key(|(_,v)|{
        let m=&v["motion"]; (num(&v["pixels"]["changed"]),num(&m["a_only"])+num(&m["b_only"]),num(&m["both"]))
    }){picks.insert(i);}
    if !views.is_empty(){picks.insert(views.len()-1);}
    picks.into_iter().collect()
}
