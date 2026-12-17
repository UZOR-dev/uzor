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
