//! Native editor capture, including the host-resolved presentation cursor.
//! The recording clock follows displayed changes, not simulated film frames.
use super::{Action, Rect, Studio, TinySkiaCpuRenderContext, Value, W, H, err, json, save};
use std::cell::Cell;
use std::io::{Cursor, Write};
use uzor::render::RenderContext;
use uzor_framework::automation::CursorFrame;
use base64::{Engine,engine::general_purpose::STANDARD};

const MAX_FRAMES:usize=120;
const MAX_BYTES:usize=48*1024*1024;

#[derive(Default)]
pub(super) struct Capture{
    pub pointer:Cell<Option<CursorFrame>>,
    rolling:bool,
    frames:Vec<(Value,Vec<u8>)>,
    bytes:usize,
    start:Option<u64>,
    last:Option<(u32,u32,Option<CursorFrame>,Option<(Action,f64)>,Option<(usize,[f64;3])>,Option<super::arrange::Range>)>,
    pub saved:Option<(String,usize)>,
}

impl Capture{
    pub fn active(&self)->bool{self.rolling}
    pub fn report(&self)->Value{
        json!({"active":self.rolling,"count":self.frames.len(),"last":self.saved,"limit":MAX_FRAMES,
            "pointer":self.pointer.get().map(|p|json!({"x":p.point.x,"y":p.point.y,
                "pressed":p.pressed,"icon":p.icon.css_name()}))})
    }
}

fn archive(entries:&[(Value,Vec<u8>)],project:&Value,wave:&[u8])->Result<Vec<u8>,String>{
    let mut zip=zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opt=zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut add=|name:&str,data:&[u8]|->Result<(),String>{
        zip.start_file(name,opt).map_err(err)?;
        zip.write_all(data).map_err(err)
    };
    add("score.json",&serde_json::to_vec_pretty(project).map_err(err)?)?;
    add("mix.wav",wave)?;
    let mut index=vec![];
    for (i,(info,data)) in entries.iter().enumerate(){
        let name=format!("frames/{i:05}.png");
        add(&name,data)?;
        let mut row=info.clone();
        row["image"]=json!(name);
        index.push(row);
    }
    add("frames.json",&serde_json::to_vec_pretty(&index).map_err(err)?)?;
    Ok(zip.finish().map_err(err)?.into_inner())
}

impl Studio{
    pub(super) fn can_save(&self)->bool{
        self.take.is_some()||cfg!(all(feature="studio-web",target_arch="wasm32"))
    }

    fn overlay_pointer(&self,c:&mut dyn RenderContext){
        if let Some(mut p)=self.capture.pointer.get(){
            let (x,y)=self.logical(p.point.x,p.point.y);
            p.point=uzor_framework::Point::new(x,y);
            p.draw(c);
        }
    }

    pub(super) fn editor_capture(&self,c:&mut dyn RenderContext)->(Vec<(Action,Rect)>,Vec<String>){
        let res=self.draw(c,Rect::new(0.,0.,W,H));
        self.overlay_pointer(c);
        res
    }

    fn picture(&self,c:&mut dyn RenderContext,feed:Option<usize>){
        if let Some(k)=feed{self.feed_draw(c,k);}else{self.editor_capture(c);}
    }

    fn png(&self,feed:Option<usize>,w:u32,h:u32)->Result<Vec<u8>,String>{
        let mut c=TinySkiaCpuRenderContext::new(w,h,1.);
        self.picture(&mut c,feed);
        c.pixmap().encode_png().map_err(err)
    }

    pub(super) fn vision_query(&self,p:&Value)->Result<Value,String>{
        use uzor_framework::production::observation::{Grid,COLS,ROWS};
        let feed=self.scope(p)?;
        let (w,h)=feed.map(|k|self.deck.size(k)).unwrap_or((W as u32,H as u32));
        let threshold=p.get("threshold").map(|v|v.as_u64().filter(|n|(1..=255).contains(n))
            .ok_or("expected threshold 1..255")).transpose()?.unwrap_or(8) as u8;
        let previous=p.get("previous").map(|v|->Result<Grid,String>{
            let encoded=v.as_str().filter(|s|s.len()==COLS*ROWS*4*4/3).ok_or("expected a studio-vision token")?;
            let data=STANDARD.decode(encoded).map_err(err)?;
            if data.len()!=COLS*ROWS*4{return Err("invalid grid token".into());}
            Ok(Grid(std::array::from_fn(|i|std::array::from_fn(|j|data[4*i+j]))))
        }).transpose()?;
        let mut c=TinySkiaCpuRenderContext::new(w,h,1.);
        self.picture(&mut c,feed);
        let grid=Grid::from_rgba(c.pixmap().data(),w as usize,h as usize).ok_or("invalid bitmap size")?;
        let token=STANDARD.encode(grid.0.as_flattened());
        let heat=match &previous{
            Some(other)=>grid.difference(other),
            None=>grid.0.map(|v|v[3]),
        };
        let regions=Grid::regions(&heat,threshold);
        let scoped=feed.map(|k|self.feed_hits(k));
        let hits=scoped.as_ref().unwrap_or(&self.hits);
        let ids=self.target_ids(hits);
        let areas=regions.iter().take(16).map(|r|{
            let [l,t,rr,bb]=r.bounds;
            let (x,y,x1,y1)=(l*w as usize/COLS,t*h as usize/ROWS,rr*w as usize/COLS,bb*h as usize/ROWS);
            let peak=[(r.peak%COLS*2+1)*w as usize/(2*COLS),(r.peak/COLS*2+1)*h as usize/(2*ROWS)];
            let mut ids=hits.iter().zip(ids.iter()).filter(|((_,b),_)|{
                b.x < x1 as f64 && b.y < y1 as f64 && b.x+b.width > x as f64 && b.y+b.height > y as f64
            }).map(|((_,b),id)|(b.width*b.height,id)).collect::<Vec<_>>();
            ids.sort_by(|a,b|a.0.total_cmp(&b.0));
            json!({"rect":[x,y,x1-x,y1-y],"tiles":r.tiles,"mass":r.mass,"peak":peak,
                "overlaps":ids.iter().take(12).map(|x|x.1).collect::<Vec<_>>()})
        }).collect::<Vec<_>>();
        let peak=heat.iter().max().copied().unwrap_or(0);
        let mean=heat.iter().map(|&x|x as f64).sum::<f64>()/heat.len() as f64;
        Ok(json!({"frame":self.frame,"sample":self.sample(),"revision":self.revision,"feed":p["feed"],
            "size":[w,h],"grid":[COLS,ROWS],"token":token,"threshold":threshold,"mean":mean,"peak":peak,
            "metric":if previous.is_some(){"rgb-edge-delta"}else{"edge-contrast"},
            "heat":&heat[..],"count":regions.len(),"areas":areas}))
    }

    pub(super) fn frame_query(&self,p:&Value)->Result<Value,String>{
        let feed=self.scope(p)?;
        let (w,h)=feed.map(|k|self.deck.size(k)).unwrap_or((W as u32,H as u32));
        let format=p.get("format").map(|v|v.as_str().ok_or("expected format")).transpose()?.unwrap_or("png");
        let mut result=json!({"revision":self.revision,"frame":self.frame,"sample":self.sample(),
            "format":format,"size":[w,h],"feed":p["feed"]});
        match format{
            "svg"=>{
                let mut c=uzor_render_svg::SvgRenderContext::new(w,h,1.);
                self.picture(&mut c,feed);
                result["svg"]=json!(c.finish());
            }
            "png"=>result["base64"]=json!(STANDARD.encode(self.png(feed,w,h)?)),
            _=>return Err("format requires png or svg".into()),
        }
        Ok(result)
    }

    fn write_archive(&self,name:&str,entries:&[(Value,Vec<u8>)])->Result<(),String>{
        let bytes=archive(entries,&self.score,&self.mix.wave(0,self.length() as usize))?;
        self.deliver(name,&bytes)
    }

    fn deliver(&self,name:&str,bytes:&[u8])->Result<(),String>{
        if let Some(dir)=&self.take{return save(dir.join(name),bytes);}
        #[cfg(all(feature="studio-web",target_arch="wasm32"))]
        {super::save_web(name,bytes); Ok(())}
        #[cfg(not(all(feature="studio-web",target_arch="wasm32")))]
        Err("capture requires --library or --take".into())
    }

    fn stop_recording(&mut self)->Result<(),String>{
        self.capture.rolling=false;
        let name=format!("studio-{:05}.zip",self.revision);
        self.write_archive(&name,&self.capture.frames)?;
        let n=self.capture.frames.len();
        self.capture.saved=Some((name.clone(),n));
        self.capture.frames.clear();
        self.status=format!("Saved {n} frames   /   {name}");
        Ok(())
    }

    pub(super) fn capture_action(&mut self,action:Action,rolling:bool)->Result<(),String>{
        if action==Action::Range(super::Tool::Sample){
            let p=self.edit.pick.ok_or("no sample range")?;
            let [a,b]=p.samples(self.time.hop());
            let (a,b)=(a as usize,b.min(self.length()) as usize);
            let wav=match p.lane{
                super::Lane::Audio(k)=>self.mix.track(&self.score,&self.time,k,a,b),
                super::Lane::All=>self.mix.wave(a,b),
                _=>return Err("no audio lane".into()),
            };
            let name=format!("sample-{:05}-{}-{}{}-{}.wav",self.revision,p.lane.name(),if p.fine{"s"}else{""},p.a,p.b);
            self.deliver(&name,&wav)?;
            self.status=format!("Saved {name}");
        }
        if action==Action::Record{
            if rolling&&!self.capture.active(){
                if !self.capture.frames.is_empty(){return Err("retry saving the previous recording first".into());}
                self.capture.rolling=true;
                self.capture.start=None;
                self.capture.bytes=0;
                self.capture.last=None;
            }else if !rolling&&(self.capture.active()||!self.capture.frames.is_empty()){
                self.stop_recording()?;
            }
        }
        #[cfg(all(feature="studio-web",target_arch="wasm32"))]
        if action==Action::Frame{
            let png=self.png(None,W as u32,H as u32)?;
            super::save_web(&format!("frame-{:05}.png",self.revision),&png);
        }else if action==Action::Save{
            self.write_archive(&format!("take-{:05}.zip",self.revision),&[])?;
        }
        Ok(())
    }

    pub(super) fn record_update(&mut self,now:u64){
        if !self.capture.active(){return;}
        let key=(self.revision,self.frame,self.capture.pointer.get(),self.drag,self.moving,self.edit.drag.map(|g|g.preview));
        if self.capture.last==Some(key){return;}
        self.capture.last=Some(key);
        let first=*self.capture.start.get_or_insert(now);
        let bytes=match self.png(None,W as u32,H as u32){
            Ok(bytes)=>bytes,
            Err(why)=>{self.status=why;self.capture.rolling=false;return;}
        };
        let row=json!({"ms":now.saturating_sub(first),"frame":self.frame,"sample":self.sample(),
            "revision":self.revision,"pointer":self.capture.report()["pointer"],"action":self.last,
            "range":self.edit.drag.map(|g|g.preview).or(self.edit.pick).map(|p|p.json())});
        self.capture.bytes+=bytes.len();
        self.capture.frames.push((row,bytes));
        if self.capture.frames.len()>=MAX_FRAMES||self.capture.bytes>=MAX_BYTES{
            if let Err(why)=self.stop_recording(){self.status=why;}
        }
    }
}
