//! A producer workspace. Editing, automation and frame export share
//! one model and painter. Only launch arguments can select files.
mod model;
mod sound;
mod music;
mod composer;
mod live;
mod direction;
mod stagecraft;
mod ride;
mod air;
mod avatar;
mod machines;
#[cfg(windows)]
mod speaker;
mod paint;
mod export;
mod reel;
mod assemble;
mod extract;
mod inspector;
mod prosody;
mod sound_control;
mod sound_desk;
mod deck;
mod instruments;
mod controls;
mod capture;
mod arrange;
mod bank;
use arrange::{Edits,Lane,Tool};
use deck::Op;
use crate::{page_app::{Page,PageSpec},surface::Surface};
use serde_json::{json,Value};
use uzor::{Rect,WidgetId,input::{WidgetKind,Sense},render::RenderContext,ui::widgets::universal::performance::fraction};
use uzor_framework::{PanelCx,offscreen,production::Timeline};
mod frame_output;
use std::{io::{Read,Seek,SeekFrom,Write},fs::{self,File},path::{Path,PathBuf}};
use model::{CHANNELS,TRACKS,VIEWS,WALLS,Shot};
use paint::{W,H};

const STARTER:&str=include_str!("../../../uzor-devtools/tools/promo/session.json");
const BYTES:usize=640*360*4;

#[cfg(all(feature="studio-web",target_arch="wasm32"))]
#[wasm_bindgen::prelude::wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace=globalThis,js_name=uzorPlay)]
    fn play_web(wav:&[u8],repeat:bool)->bool;
    #[wasm_bindgen(js_namespace=globalThis,js_name=uzorHead)]
    fn head_web()->f64;
    #[wasm_bindgen(js_namespace=globalThis,js_name=uzorPatch)]
    fn patch_web(first:u32,pcm:&[i16],blend:bool);
    #[wasm_bindgen(js_namespace=globalThis,js_name=uzorStrike)]
    fn strike_web(pcm:&[i16]);
    #[wasm_bindgen(js_namespace=globalThis,js_name=uzorSave)]
    fn save_web(name:&str,data:&[u8]);
}

struct Proxy{file:File,frames:u32,frame:Option<u32>,data:Vec<u8>}
impl Proxy{
    fn new(path:&Path,t:&Timeline)->Result<Self,String>{
        let file=File::open(path).map_err(err)?;
        if file.metadata().map_err(err)?.len()!=t.frames as u64*BYTES as u64{
            return Err("expected 640x360 RGBA proxy, one image per project frame".into());
        }
        Ok(Self{file,frames:t.frames,frame:None,data:vec![0;BYTES]})
    }
    fn seek(&mut self,frame:u32)->Result<(),String>{
        if self.frame==Some(frame){return Ok(());}
        if frame>=self.frames{self.data.fill(0);self.frame=Some(frame);return Ok(());}
        self.frame=None;
        self.file.seek(SeekFrom::Start(frame as u64*BYTES as u64)).map_err(err)?;
        self.file.read_exact(&mut self.data).map_err(err)?;
        self.frame=Some(frame);Ok(())
    }
}
fn err(e:impl std::fmt::Display)->String{e.to_string()}
fn read(path:&Path)->Result<Value,String>{
    if fs::metadata(path).map_err(err)?.len()>8*1024*1024{return Err("project too large".into());}
    serde_json::from_slice(&fs::read(path).map_err(err)?).map_err(err)
}
fn save(path:PathBuf,bytes:&[u8])->Result<(),String>{
    let mut f=File::create_new(path).map_err(err)?;
    f.write_all(bytes).map_err(err)
}

#[derive(Clone,Copy,Debug,PartialEq)]
enum Action {
    Sound(sound_desk::Knob),
    Range(Tool),Kit(usize),
    Deck(Op),
    View(usize), Wall, Cell(usize,usize), Fader(usize), Seek, Cut(usize), Play, Next, Prev, Save,
    Pad(usize,usize), Knob(usize), Panel(usize), Movie, Frame, Record, Layout,
    Workspace, Clip(usize), Earlier, Later, Freeze, Music, Split, Join, Insert, Remove,
}
impl Action{
    fn id(self,score:&Value)->String{
        let name=match self{
            Self::Sound(k)=>k.name(),
            Self::Range(tool)=>tool.name(),
            Self::Kit(k)=>format!("kit/{}",TRACKS[k]),
            Self::Deck(Op::Stem(4)) if score["review"]["mode"]=="speech"=>"media/stem/source".into(),
            Self::Deck(Op::Mute(4)) if score["review"]["mode"]=="speech"=>"mute/source".into(),
            Self::Deck(Op::Solo(4)) if score["review"]["mode"]=="speech"=>"solo/source".into(),
            Self::Deck(op)=>op.name(),
            Self::Cell(k,i)=>format!("cell/{}/{i}",TRACKS[k]),
            Self::Fader(k)=>format!("fader/{}",CHANNELS[k]),
            Self::Pad(k,i)=>format!("scene/pad/{}/{i}",TRACKS[k]),
            Self::Knob(k)=>format!("scene/knob/{}",CHANNELS[k]),
            Self::Panel(i)=>format!("panel/{}",model::objects(score)[i]["id"].as_str().unwrap()),
            Self::Clip(i)=>format!("clip/{}",score["film"]["clips"][i]["id"].as_str().unwrap_or_default()),
            Self::View(k)=>format!("view/{}",VIEWS[k]),
            Self::Cut(k)=>format!("cut/{k}"),
            _=>format!("{self:?}").to_lowercase(),
        };
        format!("studio/{name}")
    }
}

pub struct Studio {
    time:Timeline,score:Value,mix:sound::Mix,proxy:Option<Proxy>,take:Option<PathBuf>,
    frame:u32,sub:u32,revision:u32,playing:bool,printing:bool,started:Option<(u64,u32)>,quiet:bool,
    hot:Option<Action>,hits:Vec<(Action,Rect)>,cursor:Option<(f64,f64)>,
    status:String,last:String,drag:Option<(Action,f64)>,
    released:bool,
    moving:Option<(usize,[f64;3])>,
    exporter:Option<export::Exporter>,
    reel:Option<reel::Reel>, editing:bool, workspace_output:bool, imported:bool,
    deck:deck::Deck,
    strip:Option<stagecraft::Strip>,decal:Option<[f64;3]>,
    upload:Option<(u32,String,String)>,
    backend:std::cell::RefCell<String>,ride_cache:ride::Cache,
    edit:Edits,
    capture:capture::Capture,
}

impl Studio{
    /// Decode takes in command-line order and create an editable first cut.
    pub fn assemble(out:&Path,paths:&[PathBuf])->Result<(),String>{
        assemble::assemble(out,paths)
    }

    pub fn load(score:Option<&Path>,stems:Option<&Path>,proxy:Option<&Path>,take:Option<PathBuf>,quiet:bool)->Result<Self,String>{
        let score=if let Some(path)=score{read(path)?}else{serde_json::from_str(STARTER).map_err(err)?};
        Self::from_score(score,stems.map(sound::Stems::Folder),proxy,take,quiet)
    }

    #[cfg(all(feature="studio-web",target_arch="wasm32"))]
    pub fn web_project(source:&str,bytes:Vec<u8>,name:&str)->Result<Self,String>{
        if source.len()>8*1024*1024{return Err("project too large".into());}
        let score=serde_json::from_str(source).map_err(err)?;
        let (mut page,bytes)=if bytes.starts_with(b"UZS1"){
            let size=bytes.get(4..8).ok_or("truncated stem package")?;
            let n=u32::from_le_bytes(size.try_into().unwrap()) as usize;
            if n>192*1024*1024||n+8>bytes.len(){return Err("invalid web stems".into());}
            let parts=sound::Stems::Packed(&bytes[8..8+n]);
            (Self::from_score(score,Some(parts),None,None,false)?,bytes[8+n..].to_vec())
        }else{(Self::from_score(score,None,None,None,false)?,bytes)};
        if page.score.get("film").is_some(){
            page.reel=Some(reel::Reel::from_bytes(&page.score,page.time.frames,bytes)?);
            page.editing=true;
        }else if bytes!=b"UZR1"{return Err("web reel requires a film score".into());}
        page.feed(name,false)?;
        Ok(page)
    }

    fn from_score(mut score:Value,stems:Option<sound::Stems<'_>>,proxy:Option<&Path>,take:Option<PathBuf>,quiet:bool)->Result<Self,String>{
        let time=model::clock(&score)?;
        let deck=deck::Deck::load(&score)?;
        let mut edit=Edits::default();
        edit.ripple=score["desk"]["ripple"]==true;
        bank::validate(&score)?;
        air::validate(&score)?;
        avatar::validate(&score)?;
        let mut proxy=proxy.map(|p|Proxy::new(p,&model::source_clock(&score)?)).transpose()?;
        if let Some(p)=&mut proxy{p.seek(0)?;}
        let program=composer::load(&mut score)?;
        let imported=stems.is_some()||program.is_some();
        let mix=sound::Mix::from_parts(&score,&time,stems,program)?;
        if let Some(root)=&take{fs::create_dir(root).map_err(err)?;}
        let strip=stagecraft::Strip::load(&score)?;
        Ok(Self{time,score,mix,proxy,take,deck,strip,decal:None,upload:None,backend:Default::default(),ride_cache:Default::default(),frame:0,sub:0,revision:0,playing:false,printing:false,started:None,quiet,
            hot:None,hits:vec![],cursor:None,status:String::new(),last:String::new(),drag:None,released:false,moving:None,exporter:None,
            reel:None,editing:false,workspace_output:false,imported,capture:Default::default(),edit})
    }
    /// A media inventory is always explicitly bound. Never render an empty
    /// placeholder for a missing reel or infer an input path from the score.
    pub fn bind_reel(&mut self,root:Option<&Path>,workspace:bool)->Result<(),String>{
        if self.score.get("film").is_some(){
            let dir=root.ok_or("film requires --reel DIR")?;
            self.reel=Some(reel::Reel::open(dir,&self.score,self.time.frames)?);
            self.editing=true;
        }else if root.is_some(){return Err("reel requires a film score".into());}
        self.workspace_output=workspace;
        Ok(())
    }
    /// Enable the installed binary's --movie mode from a recording session.
    pub fn enable_movie_export(&mut self,stems:Option<PathBuf>,proxy:Option<PathBuf>)->Result<(),String>{
        if self.take.is_some() {
            self.exporter=Some(export::Exporter::new(stems,proxy,self.reel.as_ref().map(|r|r.root.clone()),self.workspace_output)?);
        }
        Ok(())
    }
    // Offline playout advances the transport with an exact frame clock.
    // Keep device playback off so the renderer retains full resolution.
    fn transport_running(&self)->bool{self.playing||self.printing}
    pub fn print_transport(&mut self,rolling:bool){self.printing=rolling&&air::active(&self.score);}
    fn length(&self)->u32{arrange::duration(&self.score,&self.time)}
    fn sample(&self)->usize{(self.time.hop()*self.frame+self.sub).min(self.length()) as usize}
    fn inventory(&self)->Value{
        json!({"kit":self.score["kit"],"voices":TRACKS,
            "bank":model::list(&self.score["bank"]).iter().map(|r|json!({"id":r["id"],"label":r["label"]})).collect::<Vec<_>>()})
    }
    fn seek(&mut self,frame:u32)->Result<(),String>{
        if frame>=self.time.frames{return Err("frame outside timeline".into());}
        if let Some(p)=&mut self.proxy{p.seek(frame)?;}
        if let Some(r)=&mut self.reel{
            r.seek(frame)?;
            if self.deck.focus.is_some(){
                let selected=self.score["desk"]["clip"].as_str().and_then(|id|
                    r.film.clips.iter().position(|c|c.id==id&&c.at(frame).is_some()));
                if let Some(i)=selected.or_else(||r.film.clips.iter().enumerate()
                    .filter(|(_,c)|c.source.is_some()&&c.at(frame).is_some_and(|p|p.alpha>0.))
                    .min_by_key(|(_,c)|c.track).map(|(i,_)|i)){r.selected=i;}
            }
        }
        self.frame=frame;self.sub=0;Ok(())
    }
    fn target_ids(&self,hits:&[(Action,Rect)])->Vec<String>{
        let mut instances=std::collections::BTreeMap::new();
        hits.iter().map(|(a,_)|{
            let mut name=a.id(&self.score);
            let index=instances.entry(name.clone()).or_insert(0usize);
            if *index>0{name.push_str(&format!("@{index}"));}
            *index+=1;
            name
        }).collect()
    }
    fn engine(&self,k:usize)->f64{
        if let Some((Action::Deck(Op::Engine(j)),v))=self.drag{
            if j==k{return v;}
        }
        self.score["composer"][composer::PARAMS[k]].as_f64().unwrap_or(1.)
    }
    fn state(&self)->Value{
        let s=Shot::at(&self.score,&self.time,self.frame);
        json!({"revision":self.revision,"frame":self.frame,"frames":self.time.frames,"fps":self.time.fps,
            "sample":self.sample(),"beat":self.time.beat(self.frame),"step":self.time.step(self.frame)%16,
            "view":s.view,"background":s.wall,"active":s.active,"messages":s.messages.len(),
            "faders":s.trims,"cells":s.cells,"meters":self.mix.levels[self.frame as usize],
            "playing":self.playing,"audio":self.mix.listening,"proxy":self.proxy.is_some(),
            "movie":self.exporter.as_ref().map(export::Exporter::state),
            "clips":self.reel.as_ref().map(|r|r.state(self.frame)),
            "selected":self.reel.as_ref().map(|r|&r.film.clips[r.selected].id),
            "editing":self.editing,"music":self.score["music"],
            "composer":self.score["composer"],
            "live":self.live_state(),
            "deck":self.deck.report(self),"program":s.pattern,"capture":self.capture.report(),
            "timeline":self.edit.report(self),"sampler":self.inventory(),
            "controls":"studio-controls","frameQuery":"studio-frame","status":self.status,
            "positions":s.panels.iter().map(|(key,_,pos)|(key.clone(),json!(pos))).collect::<serde_json::Map<_,_>>(),
            "last":self.last,"targets":self.target_ids(&self.hits)})
    }
    fn draw(&self,c:&mut dyn RenderContext,b:Rect)->(Vec<(Action,Rect)>,Vec<String>){
        let scale=(b.width/W).min(b.height/H);
        let x=b.center_x()-W*scale/2.;
        let y=b.center_y()-H*scale/2.;
        c.save();c.set_fill_color("#0c0e14");c.fill_rect(b.x,b.y,b.width,b.height);
        c.translate(x,y);c.scale(scale,scale);
        let mut d=Surface{c,scale,x,y,hits:vec![],hot:self.hot,geometry:None};
        let mut shot=Shot::at(&self.score,&self.time,self.frame);
        if let Some((Action::Fader(k)|Action::Knob(k),level))=self.drag{shot.trims[k]=level;}
        if let Some((i,p))=self.moving {
            let id=&model::objects(&self.score)[i]["id"];
            if let Some(panel)=shot.panels.iter_mut().find(|(name,_,_)|id.as_str()==Some(name.as_str())) {panel.2=p;}
        }
        paint::paint(&mut d,self,&shot);
        d.c.restore();
        (d.hits,d.geometry.unwrap_or_default())
    }
    fn dimensions(&self,receipt:bool)->(u32,u32){
        if !receipt{if let Some(id)=self.deck.output{return self.deck.size(id);}}
        if self.reel.is_some()&&!self.workspace_output&&!receipt{(reel::WIDTH,reel::HEIGHT)}
        else{(W as u32,H as u32)}
    }
    fn output(&self,ctx:&mut dyn RenderContext,receipt:bool)->(Vec<(Action,Rect)>,Vec<String>){
        if receipt{return self.editor_capture(ctx);}
        if !receipt{if let Some(id)=self.deck.output{return self.feed_draw(ctx,id);}}
        if let Some(r)=self.reel.as_ref().filter(|_|!self.workspace_output&&!receipt){
            let size=Rect::new(0.,0.,reel::WIDTH as f64,reel::HEIGHT as f64);
            (vec![],r.draw(ctx,self.frame,self.time.fps,size))
        }else{
            self.draw(ctx,Rect::new(0.,0.,W,H))
        }
    }
    fn painted(&self,receipt:bool)->Result<(offscreen::Pixmap,Value),String>{
        let (w,h)=self.dimensions(receipt);
        let mut layout=(Vec::new(),Vec::new());
        let frame=frame_output::draw(w,h,|c|layout=self.output(c,receipt))?;
        let (hits,panels)=layout;
        let mut state=self.state();
        state["size"]=json!([w,h]);
        state["panels"]=json!(panels);
        state["targets"]=json!(self.target_ids(&hits));
        let img=frame.pixels();
        // 16 x 9 tile averages allow a review to compare a reference without
        // retaining media in a database or comparing font rasterizers exactly.
        let mut tiles=[0u64;144];
        for (i,p) in img.chunks_exact(4).enumerate(){
            let k=(i/w as usize)*9/h as usize*16+(i%w as usize)*16/w as usize;
            tiles[k]+=54*p[0] as u64+183*p[1] as u64+19*p[2] as u64;
        }
        let width=|i:u32,total:u32,n:u32|((i+1)*total).div_ceil(n)-(i*total).div_ceil(n);
        state["luma"]=json!(tiles.iter().enumerate().map(|(i,x)|{
            x/(width(i as u32%16,w,16)*width(i as u32/16,h,9)*256) as u64
        }).collect::<Vec<_>>());
        Ok((frame,state))
    }
    fn checkpoint(&self,dir:&Path,name:&str,receipt:bool)->Result<Value,String>{
        let (frame,mut state)=self.painted(receipt)?;
        let file=format!("{name}.png");
        save(dir.join(&file),&offscreen::encode_png(frame)?)?;
        state["image"]=json!(file);
        save(dir.join(format!("{name}.json")),&serde_json::to_vec_pretty(&state).map_err(err)?)?;
        Ok(state)
    }
    fn record(&self,export:bool)->Result<(),String>{
        let dir=self.take.as_ref().ok_or("start with --take NEW_DIR to save")?;
        let name=format!("{:05}",self.revision);
        self.checkpoint(dir,&name,true)?;
        save(dir.join(format!("{name}.score.json")),&serde_json::to_vec_pretty(&self.score).map_err(err)?)?;
        if export{save(dir.join(format!("{name}.wav")),&self.mix.wave(0,self.length() as usize))?;}
        Ok(())
    }
    pub fn board(&mut self,script:&Path,out:&Path)->Result<(),String>{
        let story=read(script)?;
        let sequence=story["shots"].as_array().filter(|v|!v.is_empty()&&v.len()<=256).ok_or("expected 1..256 shots")?;
        fs::create_dir(out).map_err(err)?;
        let mut proof=vec![];
        for (i,shot) in sequence.iter().enumerate(){
            let f=shot["frame"].as_u64().filter(|&f|f<self.time.frames as u64).ok_or("invalid frame")? as u32;
            self.seek(f)?;
            proof.push(self.checkpoint(out,&format!("{i:03}-{f:04}"),false)?);
        }
        save(out.join("proof.json"),&serde_json::to_vec_pretty(&json!({"shots":proof})).map_err(err)?)
    }
    /// Write a sample-aligned WAV and optionally one proof and PNG per frame.
    pub fn frames(&mut self,out:&Path,start:u32,count:u32,images:bool)->Result<(),String>{
        let end=start.checked_add(count).filter(|&v|count>0&&v<=self.time.frames).ok_or("invalid range")?;
        fs::create_dir(out).map_err(err)?;
        let hop=self.time.hop() as usize;
        save(out.join("mix.wav"),&self.mix.wave(start as usize*hop,(end as usize*hop).min(self.length() as usize)))?;
        if images{
            for f in start..end{
                self.seek(f)?;
                self.checkpoint(out,&format!("{f:06}"),false)?;
            }
        }
        save(out.join("score.json"),&serde_json::to_vec_pretty(&self.score).map_err(err)?)
    }
    /// Print time-aligned channel WAVs alongside the master for the same range.
    pub fn tracks(&mut self,out:&Path,start:u32,count:u32)->Result<(),String>{
        self.frames(out,start,count,false)?;
        let hop=self.time.hop() as usize;
        if self.mix.voice.present(){
            let end=((start+count) as usize*hop).min(self.length() as usize);
            save(out.join("voice.wav"),&self.mix.voice_wave(start as usize*hop,end))?;
        }
        if self.score["review"]["audio"]==false{return Ok(());}
        let speech=self.score["review"]["mode"]=="speech";
        for (k,name) in CHANNELS.iter().enumerate(){
            if speech&&k!=4{continue;}
            let name=if speech{"source"}else{*name};
            let bytes=self.mix.track(&self.score,&self.time,k,start as usize*hop,((start+count) as usize*hop).min(self.length() as usize));
            save(out.join(format!("{name}.wav")),&bytes)?;
        }
        Ok(())
    }
    /// Stream native programme or editor pixels and matching sound. FFmpeg only encodes.
    pub fn movie(&mut self,out:&Path,start:u32,count:u32)->Result<(),String>{
        use std::process::{Command,Stdio};
        let end=start.checked_add(count).filter(|&v|count>0&&v<=self.time.frames).ok_or("invalid range")?;
        fs::create_dir(out).map_err(err)?;
        let hop=self.time.hop() as usize;
        let audio=out.join("mix.wav");
        save(audio.clone(),&self.mix.wave(start as usize*hop,(end as usize*hop).min(self.length() as usize)))?;
        let mut enc=Command::new("ffmpeg");
        let (w,h)=self.dimensions(false);
        #[cfg(windows)]
        {use std::os::windows::process::CommandExt;enc.creation_flags(0x0800_0000);}
        let mut child=enc.args(["-hide_banner","-nostdin","-v","error","-n","-f","rawvideo","-pix_fmt","rgba",
            "-video_size",&format!("{w}x{h}"),"-framerate",&self.time.fps.to_string(),"-i","pipe:0","-i"])
            .arg(audio).args(["-c:v","libx264","-threads","3","-pix_fmt","yuv420p","-preset","veryfast",
                "-crf","16","-c:a","aac","-b:a","320k","-movflags","+faststart"])
            .arg(out.join("studio.mp4")).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().map_err(err)?;
        let mut pipe=child.stdin.take().ok_or("encoder pipe")?;
        let write=(||->Result<(),String>{
            for f in start..end{
                self.seek(f)?;
                let mut frame=frame_output::draw(w,h,|c|{self.output(c,false);})?;
                offscreen::unpremultiply(frame.pixels_mut());
                pipe.write_all(frame.pixels()).map_err(err)?;
            }
            Ok(())
        })();
        drop(pipe);
        let ok=child.wait().map_err(err)?.success();
        write?;
        if !ok{return Err("encoder failed".into());}
        save(out.join("score.json"),&serde_json::to_vec_pretty(&self.score).map_err(err)?)
    }
    fn commit(&mut self,action:Action,param:Option<f64>,cursor:Option<(f64,f64)>,pos:Option<[f64;3]>)->Result<Value,String>{
        self.edit_action(action,param,cursor,pos,None)
    }
    fn edit_action(&mut self,action:Action,param:Option<f64>,cursor:Option<(f64,f64)>,pos:Option<[f64;3]>,patch:Option<&Value>)->Result<Value,String>{
        if let Action::Sound(sound_desk::Knob::Seek)=action{
            let u=param.filter(|v|(0.0..=1.0).contains(v)).ok_or("expected sample position")?;
            let sample=((self.length() as f64*u) as u32).min(self.length()-1);
            return self.edit_action(Action::Range(Tool::Seek),None,cursor,None,Some(&json!(sample)));
        }
        if let Action::Sound(k @ sound_desk::Knob::Word(_))=action{
            let word=k.value(&self.score);
            let first=self.score["review"]["origin"].as_u64().unwrap_or(0);
            let sample=|j:usize|word["source_samples"][j].as_u64().and_then(|n|n.checked_sub(first)).ok_or("invalid word span");
            let span=[sample(0)?,sample(1)?];
            return self.edit_action(Action::Range(Tool::Select),None,None,None,Some(&json!({"lane":"fx","samples":span})));
        }
        if let Action::Sound(sound_desk::Knob::Focus(i))=action{
            let span=&self.score["soundDesk"]["regions"][i]["samples"];
            return self.edit_action(Action::Range(Tool::Select),None,None,None,Some(&json!({"lane":"fx","samples":span})));
        }
        if let Action::Deck(Op::Stem(k))=action{
            if let Some(pick)=self.edit.pick.filter(|p|matches!(p.lane,Lane::Audio(_))){
                let mut spec=pick.json();
                spec["lane"]=json!(CHANNELS[k]);
                return self.edit_action(Action::Range(Tool::Select),None,None,None,Some(&spec));
            }
        }
        if let Action::Deck(op @ (Op::Slice(_)|Op::Shot(_)))=action{
            let spec=match op{
                Op::Slice(i)=>{
                    if !instruments::media_desk::aligned(self){
                        return Err("source onset map predates this edit, use the timeline".into());
                    }
                    let row=self.score["review"]["samples"].get(i).ok_or("missing onset")?;
                    json!({"lane":CHANNELS[self.deck.channel],"samples":row["samples"]})
                }
                Op::Shot(i)=>{
                    let clip=self.score["film"]["clips"].get(i).ok_or("missing film shot")?;
                    json!({"lane":"picture","span":clip["span"]})
                }
                _=>unreachable!(),
            };
            return self.edit_action(Action::Range(Tool::Select),None,None,None,Some(&spec));
        }
        let mut next=self.score.clone();
        let flag=|was:bool|patch.map(|v|v.as_bool().ok_or("expected true or false")).unwrap_or(Ok(!was));
        let mut play=None;
        let mut rolling=self.capture.active();
        let mut seek=None;
        let mut sound=false;
        let mut drums=false;
        let mut preview=None;
        let mut pitch=0;
        let mut selected=None;
        let mut film_changed=false;
        let mut change=None;
        let mut music_changed=false;
        let shot=Shot::at(&self.score,&self.time,self.frame);
        let mut key=|op:&str,id:Option<&str>,v:Value|model::write(&mut next,&self.time,self.frame,op,id,v);
        match action{
            Action::Sound(k)=>sound=sound_desk::edit(&mut next,k,param,patch)?,
            Action::Kit(k)=>{
                bank::assign(&mut next,k,patch)?;
                preview=Some((k,2));
            }
            Action::Range(Tool::Wave(k))=>{
                let u=param.filter(|v|(0.0..=1.0).contains(v)).ok_or("expected sample position")?;
                let [a,b]=self.edit.window(self);
                let sample=a+((b-a) as f64*u).floor() as u32;
                self.deck.channel=k;
                return self.edit_action(Action::Range(Tool::Seek),None,cursor,None,Some(&json!(sample.min(b-1))));
            }
            Action::Range(Tool::Ruler|Tool::Video(_))=>{
                let u=param.filter(|v|(0.0..=1.0).contains(v)).ok_or("expected timeline position")?;
                seek=Some(if self.deck.focus.is_none(){
                    ((u*self.time.frames as f64) as u32).min(self.time.frames-1)
                }else{self.deck.window(self).frame(u)});
            }
            Action::Range(tool)=>{
                let plan=self.edit.plan(self,&mut next,tool,patch)?;
                if tool==Tool::Ripple{next["desk"]["ripple"]=json!(plan.ripple);}
                play=Some(plan.looping);

                film_changed=next["film"]["clips"]!=self.score["film"]["clips"]||next["hiddenLayers"]!=self.score["hiddenLayers"];
                if let Some(clips)=next["film"]["clips"].as_array().filter(|_|self.reel.is_some()){
                    selected=plan.selected.or_else(||{
                        let pick=plan.pick?;
                        if !matches!(pick.lane,Lane::Video(_)|Lane::All|Lane::Picture){return None;}
                        clips.iter().enumerate().filter(|(_,c)|{
                            pick.lane.includes(Lane::Video(c["track"].as_u64().unwrap() as u8))
                                && c["span"][0].as_u64().unwrap()<=pick.a as u64
                                && c["span"][1].as_u64().unwrap()>pick.a as u64
                        }).min_by_key(|(_,c)|c["track"].as_u64()).map(|(i,_)|i)
                    }).or_else(||film_changed.then(||self.reel.as_ref().unwrap().selected.min(clips.len()-1)));
                }
                change=Some(plan);
            }
            Action::Layout=>{
                next["stage"]=patch.ok_or("expected stage")?.clone();
                self.deck.replace_stage(&next)?;
            }
            Action::Workspace=>{}
            Action::Deck(op)=>match op{
                Op::Slice(_)|Op::Shot(_)=>unreachable!(),
                Op::Moment(i)=>seek=Some(inspector::locate(self,i)?),
                Op::Delivery(i)=>{
                    prosody::configure(&mut next,i,patch)?;
                    sound=true;
                }
                Op::Observer=>self.deck.motion_view=!self.deck.motion_view,
                Op::Listen(i)=>{
                    let key=self.score["review"]["acoustics"]["tracks"].get(i)
                        .and_then(|v|v["voice"].as_str()).ok_or("unknown voice gate")?;
                    next["monitorVoice"]=if self.score["monitorVoice"]==key{Value::Null}else{json!(key)};
                    sound=true;
                }
                Op::SourceFrame(i)=>seek=Some(inspector::locate_source(self,i,None)?),
                Op::Avatar(31)=>avatar::correct(&mut next,self.sample()/1600,patch.ok_or("expected camera row or null")?)?,
                Op::Avatar(k)=>avatar::write(self,&mut next,k,param)?,
                Op::Cut(k)=>air::write(self,&mut next,Some(k),None,None)?,
                Op::Strike(k)=>{
                    air::write(self,&mut next,None,Some(k),None)?;
                    sound=true;
                    pitch=air::NOTES[k];
                }
                Op::Erase(k)=>{
                    air::write(self,&mut next,None,None,Some(k))?;
                    sound=true;
                }
                Op::Steer(k)=>{
                    ride::steer(&mut next,&self.time,self.frame,k)?;
                    sound=true;
                }
                Op::Stem(k)=>self.deck.channel=k,
                Op::Map(k)=>{
                    instruments::media_desk::map_sample(self,&mut next,k)?;
                    preview=Some((k,2));
                }
                Op::Stage=>self.deck.focus=Some(self.deck.resolve("stage")?),
                Op::Cue(i,k)=>{
                    seek=direction::edit(&mut next,&self.time,i,k,patch)?;
                    if seek.is_none(){self.deck.replace_stage(&next)?;}
                }
                Op::Scene(k)=>stagecraft::write(self,&mut next,Some((k,param.ok_or("expected value")?)))?,
                Op::Mark=>stagecraft::write(self,&mut next,None)?,
                Op::Sticker=>{
                    if let Some(p)=pos{stagecraft::update(&mut next,&json!({"position":p}))?;}
                    else{stagecraft::update(&mut next,patch.ok_or("expected overlay fields")?)?;}
                }
                Op::Point(i)=>self.deck.point=i,
                Op::Path=>{
                    direction::set_path(&mut next,direction::local(self),patch.unwrap_or(&json!(direction::DEFAULT)))?;
                    self.deck.point=0;
                }
                Op::Axis(k)=>direction::set_axis(self,&mut next,k,param)?,
                Op::Form(k)=>direction::change_form(&mut next,direction::local(self),k,patch)?,
                Op::Shape(i)=>direction::change_form(&mut next,direction::local(self),0,Some(&json!(direction::OPTIONS[0][i])))?,
                Op::Live(i)=>{
                    let v=param.filter(|v|(0.0..=1.0).contains(v)).ok_or("expected live value 0..1")?;
                    next["live"][live::NAMES[i]]=json!(v);
                    if i<4{
                        next["redrum"]=json!(false);
                        if self.live_kit()==3{next["live"]["kit"]=json!(live::KITS[0]);}
                    }
                    sound=i<8;drums=i<4;
                }
                Op::KitMode(i)=>{
                    next["live"]["kit"]=json!(live::KITS[i]);
                    next["redrum"]=json!(false);
                    sound=true;drums=true;
                }
                Op::CompMode(i)=>{
                    next["live"]["comp"]=json!(live::COMPS[i]);
                    sound=true;
                }
                Op::Engine(k)=>{
                    let value=param.ok_or("expected tone or drive value")?;
                    composer::revise(&mut next,Some(&json!({(composer::PARAMS[k]):value})))?;
                    music_changed=true;
                }
                Op::Seed=>{
                    let n=(self.score["composer"]["seed"].as_u64().unwrap_or(0) as u32).wrapping_add(1);
                    let value=patch.cloned().unwrap_or(json!(n));
                    composer::revise(&mut next,Some(&json!({"seed":value})))?;
                    music_changed=true;
                }
                Op::Generate=>{
                    composer::revise(&mut next,patch)?;
                    music_changed=true;
                }
                Op::Desk=>{
                    self.deck.focus=if let Some(name)=patch{
                        let name=name.as_str().ok_or("expected feed name")?;
                        if name=="off"{None}else{Some(self.deck.resolve(name)?)}
                    }else{match self.deck.focus{None=>Some(0),Some(0)=>None,_=>Some(0)}};
                }
                Op::Focus(id)=>self.deck.focus=Some(if self.deck.focus==Some(id){0}else{id}),
                Op::Page(n)=>{
                    let len=[self.time.frames,self.time.fps*4,self.time.fps,8][self.deck.zoom];
                    seek=Some(match n{
                        -1=>self.frame.saturating_sub(len),
                        1=>(self.frame+len).min(self.time.frames-1),
                        _=>0,
                    });
                }
                Op::Voice(k)=>{self.deck.voice=k;preview=Some((k,1));}
                Op::Edge(k,end)=>{
                    let u=param.filter(|v|(0.0..=1.0).contains(v)).ok_or("expected region position")?;
                    let win=self.deck.window(self);
                    let point=win.first+(u*win.count as f64).round() as u32;
                    let [a,b]=model::region(&self.score,&self.time,k);
                    let range=if end{[a,point.max(a+1)]}else{[point.min(b-1),b]};
                    next["regions"][CHANNELS[k]]=json!(range);
                    sound=true;
                }
                Op::Zoom=>{
                    self.deck.zoom=if let Some(v)=param{
                        if !(0.0..=3.0).contains(&v)||v.fract()!=0.{return Err("zoom must be 0..3".into());}
                        v as usize
                    }else{(self.deck.zoom+1)%4};
                }
                Op::Step(i)=>{
                    let beat=((self.time.step(self.frame)/16)*16+i as u32) as f64/4.;
                    seek=Some(self.time.frame(beat).min(self.time.frames-1));
                }
                Op::Rescore|Op::Redrum=>{
                    let name=if op==Op::Rescore{"rescore"}else{"redrum"};
                    next[name]=json!(flag(self.score[name]==true)?);
                    sound=true;
                    drums=op==Op::Redrum;
                }
                Op::Pitch(_)|Op::Revert=>{
                    let i=self.time.step(self.frame) as usize;
                    let row=model::list(&self.score["transcription"]["steps"]).get(i).ok_or("no source step here")?;
                    let before=model::pitch(&self.score,i);
                    let root=row["pitch"].as_u64().filter(|v|(1..=127).contains(v)).unwrap_or(60) as u8;
                    if let Op::Pitch(delta)=op{
                        pitch=if let Some(v)=patch{
                            v.as_u64().filter(|v|*v<=127).ok_or("expected 0 for rest or MIDI 1..127")? as u8
                        }else if delta==0{
                            if before.is_some(){0}else{root}
                        }else{(before.unwrap_or(root) as i16+delta as i16).clamp(1,127) as u8};
                        next["pitchEdits"][i.to_string()]=json!(pitch);
                        next["rescore"]=json!(true);
                    }else if let Some(edits)=next["pitchEdits"].as_object_mut(){
                        edits.remove(&i.to_string());
                        pitch=model::pitch(&next,i).unwrap_or(0);
                    }
                    sound=true;
                }
                Op::Scrub|Op::Row(_)=>{
                    let u=param.filter(|v|(0.0..=1.0).contains(v)).ok_or("expected waveform position")?;
                    seek=Some(self.deck.window(self).frame(u));
                    if let Op::Row(k)=op{self.deck.channel=k;}
                }
                Op::Dial(k)=>{
                    let g=param.filter(|v|(0.0..=1.0).contains(v)).ok_or("expected knob value 0..1")?;
                    key("control",Some(model::PARAMS[k]),json!(g));sound=true;
                }
                Op::Note(row,col)=>{
                    let mut line=model::notes(&self.score,&self.time,self.frame);
                    let note=model::NOTES[row];
                    if flag(line[col]==note)?{line[col]=note;pitch=note as u8;}
                    else if line[col]==note{line[col]=0;}
                    key("notes",None,json!(line));sound=true;
                }
                Op::Code(k)|Op::Run(k)=>{
                    let current=&shot.pattern[k];
                    let expr=if let Some(value)=patch{
                        Some(value.as_str().ok_or("expected rhythm expression")?.to_owned())
                    }else if matches!(op,Op::Code(_)){
                        self.deck.editor=Some((k,current.clone(),true));None
                    }else if let Some((_,expr,_))=self.deck.editor.as_ref().filter(|e|e.0==k){
                        Some(expr.clone())
                    }else{
                        let presets=["euclid(5,1)|turn(1)","every(4)|accent(8)","euclid(9)|rev","every(8,4)"];
                        let i=presets.iter().position(|v|*v==current).map_or(0,|i|(i+1)%presets.len());
                        Some(presets[i].into())
                    };
                    if let Some(expr)=expr{
                        uzor_framework::production::pattern(&expr)?;
                        key("pattern",Some(TRACKS[k]),json!(expr));sound=true;drums=true;
                        self.deck.editor=None;
                    }
                }
                Op::Mute(k)=>{
                    next["mute"][CHANNELS[k]]=json!(flag(self.score["mute"][CHANNELS[k]]==true)?);sound=true;
                }
                Op::Solo(k)=>{
                    if flag(self.score["solo"]==CHANNELS[k])?{next["solo"]=json!(CHANNELS[k]);}
                    else if self.score["solo"]==CHANNELS[k]{next["solo"]=Value::Null;}
                    sound=true;
                }
                Op::Region(k)=>{
                    if let Some(v)=patch{
                        let pair=serde_json::from_value::<[u32;2]>(v.clone()).map_err(|_|"expected [in,out]")?;
                        if pair[0]>=pair[1]||pair[1]>self.time.frames{return Err("invalid audio range".into());}
                        next["regions"][CHANNELS[k]]=v.clone();sound=true;
                    }
                    self.deck.channel=k;
                }
                Op::In|Op::Out|Op::Whole=>{
                    let k=self.deck.channel;
                    let [a,b]=model::region(&self.score,&self.time,k);
                    let range=match op{Op::In=>[self.frame,b],Op::Out=>[a,self.frame+1],_=>[0,self.time.frames]};
                    next["regions"][CHANNELS[k]]=json!(range);sound=true;
                }
                Op::Shift(n)=>{
                    let r=self.reel.as_ref().ok_or("no picture")?;
                    let span=r.film.clips[r.selected].span.map(|v|v as i64+n as i64);
                    next["film"]["clips"][r.selected]["span"]=json!(span);
                    film_changed=true;
                }
            },
            Action::Music=>{
                if self.imported{return Err("music selection requires synthesized parts".into());}
                music::cycle(&mut next);
                music_changed=true;
            }
            Action::Clip(i)=>{
                selected=Some(i);
                let clip=&mut next["film"]["clips"][i];
                if let Some(fields)=patch{
                    for (field,v) in fields.as_object().ok_or("expected clip patch")?{
                        if !matches!(field.as_str(),"range"|"span"|"crop"|"keys"|"track"|"text"|"source"|"ink"|"radius"|"align"|"bold"){
                            return Err("unsupported clip field".into());
                        }
                        clip[field]=v.clone();
                    }
                    film_changed=true;
                }else{
                    let mut a=clip["span"][0].as_u64().unwrap() as u32;
                    let mut b=clip["span"][1].as_u64().unwrap() as u32;
                    if param.is_some()&&self.deck.focus.is_some(){
                        let win=self.deck.window(self);
                        a=a.max(win.first);
                        b=b.min(win.first+win.count);
                        if b<=a{return Err("clip outside current page".into());}
                    }
                    seek=Some(param.map(|f|a+(f*(b-a-1) as f64).round() as u32).unwrap_or(a));
                }
            }
            Action::Insert|Action::Remove=>{
                let r=self.reel.as_ref().ok_or("no reel")?;
                let clips=next["film"]["clips"].as_array_mut().ok_or("no clip list")?;
                if action==Action::Remove{
                    if clips.len()<=1{return Err("keep at least one clip".into());}
                    clips.remove(r.selected);
                    selected=Some(r.selected.min(clips.len()-1));
                }else{
                    let clip=if let Some(spec)=patch{
                        spec.clone()
                    }else{
                        let source=&r.film.clips[r.selected];
                        let mut copy=clips[r.selected].clone();
                        let name=(1..=257).map(|k|format!("copy_{k}"))
                            .find(|name|!r.film.clips.iter().any(|c|&c.id==name)).ok_or("too many clips")?;
                        let track=(source.track+1..8).find(|&n|!r.film.clips.iter().any(|c|
                            c.track==n&&source.span[0]<c.span[1]&&c.span[0]<source.span[1]
                        )).ok_or("no free upper track")?;
                        copy["id"]=json!(name);
                        copy["track"]=json!(track);
                        copy
                    };
                    selected=Some(clips.len());
                    clips.push(clip);
                }
                film_changed=true;
            }
            Action::Split|Action::Join=>{
                let r=self.reel.as_ref().ok_or("no reel")?;
                reel::splice(&mut next,&r.film,r.selected,self.frame,action==Action::Join)?;
                selected=next["film"]["clips"].as_array().unwrap().iter().position(|v|
                    v["id"].as_str()==Some(r.film.clips[r.selected].id.as_str()));
                film_changed=true;
            }
            Action::Earlier|Action::Later|Action::Freeze=>{
                let reel=self.reel.as_ref().ok_or("no reel")?;
                let c=&reel.film.clips[reel.selected];
                let id=c.source.as_ref().ok_or("select a video clip")?;
                let delta=if action==Action::Earlier{-1}else{1};
                let value=if action==Action::Freeze{
                    let f=c.at(self.frame).ok_or("move inside the selected clip")?.source_frame;
                    [f,f]
                }else{
                    let shifted=c.range.map(|v|v as i64+delta);
                    if shifted.iter().any(|&v|v<0 || v>=reel.film.sources[id].frames as i64){
                        return Err("source limit".into());
                    }
                    shifted.map(|v|v as u32)
                };
                next["film"]["clips"][reel.selected]["range"]=json!(value);
                film_changed=true;
            }
            Action::Prev=>seek=Some(self.frame.saturating_sub(1)),
            Action::Next=>seek=Some((self.frame+1).min(self.time.frames-1)),
            Action::Seek=>{
                let f=param.ok_or("missing frame")?;
                if !f.is_finite()||f<0.||f.fract()!=0.||f>=self.time.frames as f64{return Err("frame outside timeline".into());}
                seek=Some(f as u32);
            }
            Action::Cut(k)=>seek=Some(self.time.frame(self.score["cues"][k]["beat"].as_f64().ok_or("cue")?)),
            Action::View(k)=>key("view",None,json!(VIEWS[k])),
            Action::Wall=>{
                let i=WALLS.iter().position(|v|*v==shot.wall).unwrap_or(0);
                key("background",None,json!(WALLS[(i+1)%WALLS.len()]));
            }
            Action::Panel(i)=>{
                let id=model::objects(&self.score)[i]["id"].as_str().ok_or("missing panel id")?;
                if !shot.panels.iter().any(|(name,_,_)|name==id) {return Err("inactive panel".into());}
                key("place",Some(id),json!(pos.ok_or("missing panel position")?));
            }
            Action::Cell(k,i)|Action::Pad(k,i)=>{
                let mut row=shot.cells[k];
                row[i]=if let Some(v)=patch{
                    v.as_u64().filter(|n|*n<=2).ok_or("velocity must be 0, 1 or 2")? as u8
                }else if self.deck.focus.is_some(){(row[i]+1)%3}else if row[i]>0 {0}else{1};
                if self.playing||self.deck.focus.is_some(){preview=Some((k,row[i]));}
                let mask:String=row.iter().map(|&v|['.','x','X'][v as usize]).collect();
                key("pattern",Some(TRACKS[k]),json!(format!("mask({mask})")));
                sound=true;drums=true;
            }
            Action::Fader(k)|Action::Knob(k)=>{
                let g=param.filter(|v|(0.0..=2.0).contains(v)).ok_or("provide gain 0..2")?;
                key("fader",Some(CHANNELS[k]),json!(g));sound=true;
            }
            Action::Play=>{
                play=Some(flag(self.playing)?);
                if play==Some(true)&&self.sample() as u32>=self.length(){seek=Some(0);}
            }
            Action::Save|Action::Frame|Action::Record if !self.can_save()=>return Err("export needs --library".into()),
            Action::Record=>rolling=flag(rolling)?,
            Action::Movie if !self.exporter.as_ref().is_some_and(|job|!job.active())=>{
                return Err("movie export unavailable".into());
            }
            _=>{}
        }
        if let Some((x,y))=cursor{
            if matches!(action,Action::Fader(_)|Action::Knob(_)|Action::Pad(..)|Action::Cell(..)|Action::Panel(_)|Action::View(_)|Action::Wall){
                model::write(&mut next,&self.time,self.frame,"pointer",None,json!([(x/W).clamp(0.,1.),(y/H).clamp(0.,1.),true]));
            }
        }
        if self.deck.focus.is_some(){
            next["desk"]["zoom"]=json!(self.deck.zoom);
            let channel=match change.as_ref().filter(|c|c.pick!=self.edit.pick).and_then(|c|c.pick).map(|p|p.lane){
                Some(Lane::Audio(k))=>k,_=>self.deck.channel,
            };
            next["desk"]["channel"]=json!(channel);
            next["desk"]["voice"]=json!(self.deck.voice);
            if let Some(i)=selected{next["desk"]["clip"]=next["film"]["clips"][i]["id"].clone();}
        }
        let time=model::clock(&next)?;
        let replacement=if action==Action::Deck(Op::Sticker)&&next["flipbook"]!=self.score["flipbook"]{
            if serde_json::to_vec_pretty(&next).map_err(err)?.len()>8*1024*1024{
                return Err("project too large, reduce flipbook side or frame rate".into());
            }
            Some(stagecraft::Strip::load(&next)?)
        }else{None};
        let clock_changed=arrange::duration(&next,&time)!=self.length();
        let kit_changed=next["kit"]!=self.score["kit"];
        let samples_changed=clock_changed||["audioEdits","sampleEdits"].iter().any(|k|next[*k]!=self.score[*k]);
        let exact=change.as_ref().and_then(|c|c.cursor);
        if let Some(at)=exact{seek=Some((at/time.hop()).min(time.frames-1));}
        if seek.is_some_and(|f|f>=time.frames){return Err("position outside project".into());}
        // Only a stopped, unlayered source edit needs the entire oscillator
        // programme. A live gesture retains the print and edits a layer.
        let pattern_change=drums&&matches!(action,Action::Cell(..)|Action::Pad(..)|Action::Deck(Op::Run(_)|Op::Code(_)));
        if next["composer"].is_object() && (pattern_change||music_changed){
            if self.playing||self.live_kit()!=3||self.score["live"]["base"].is_object(){
                self.mix.pin(&mut next,&self.score);
                drums|=next["composer"]["seed"]!=self.score["composer"]["seed"];
                sound=true;
                music_changed=false;
            }else{
                music_changed=true;
                sound=false;
            }
        }
        let mut new_mix=if music_changed{
            if let Some(program)=composer::load(&mut next)?{
                Some(sound::Mix::from_parts(&next,&time,None,Some(program))?)
            }else{Some(sound::Mix::new(&next,&time,None)?)}
        }else{None};
        if let (Some(p),Some(f))=(&mut self.proxy,seek){p.seek(f)?;}
        if film_changed{
            let film=reel::compile(&next,time.frames)?;
            let r=self.reel.as_mut().ok_or("no reel")?;
            let prev=std::mem::replace(&mut r.film,film);
            let mask=std::mem::replace(&mut r.hidden,next["hiddenLayers"].as_u64().unwrap_or(0) as u8);
            if let Err(why)=r.seek(seek.unwrap_or(self.frame)){r.film=prev;r.hidden=mask;return Err(why);}
            r.invalidate();
        }
        if !film_changed{
            if let (Some(r),Some(f))=(&mut self.reel,seek){r.seek(f)?;}
        }
        if kit_changed{
            self.mix.load_kit(&next)?;
            drums=true;
            sound=true;
        }
        if film_changed||samples_changed||kit_changed||next["laneSamples"]!=self.score["laneSamples"]{
            Edits::remember(self,change.as_ref());
        }
        self.time=time;
        if let Some(f)=seek{
            if film_changed{self.frame=f;}else{self.seek(f)?;}
            self.sub=exact.map_or(0,|at|at-f*self.time.hop());
        }
        if let Some(i)=selected{self.reel.as_mut().unwrap().selected=i;}
        if let Some(plan)=change{
            if let Some(Lane::Audio(k))=plan.pick.filter(|_|plan.pick!=self.edit.pick).map(|p|p.lane){self.deck.channel=k;}
            self.edit.apply(plan);
        }else if seek.is_some()||action==Action::Play||film_changed{
            self.edit.looping=false;
        }
        if action==Action::Workspace{self.editing=!self.editing;self.deck.focus=None;}
        if !matches!(action,Action::Deck(Op::Code(_)|Op::Run(_))){self.deck.editor=None;}
        let running=play.unwrap_or(self.playing);
        let continuous=self.playing&&running&&seek.is_none()&&!samples_changed
            &&new_mix.is_none()&&!matches!(action,Action::Range(_)|Action::Play);
        if !continuous{self.mix.stop();self.started=None;}
        if let Some(mix)=new_mix.take(){self.mix=mix;}
        self.playing=running;
        if let Some(strip)=replacement{self.strip=strip;}
        self.score=next;
        if sound&&matches!(action,Action::Sound(_)){self.mix.refresh_board(&self.score);}
        if continuous&&sound{
            let notes=matches!(action,Action::Deck(Op::Pitch(_)|Op::Note(..)|Op::Revert|
                Op::Rescore|Op::Dial(0..=2)|Op::KitMode(_)))||
                drums&&self.score["live"]["base"].is_object();
            self.mix.update(&self.score,&self.time,self.frame,drums,notes,self.cycle_bounds());
        }else if sound||samples_changed{self.mix.remix(&self.score,&self.time,drums);}
        if !continuous||matches!(action,Action::Save|Action::Record|Action::Movie|Action::Range(Tool::Sample)){
            self.mix.settle(&self.score,&self.time);
        }
        if self.playing{
            if let Some((k,v))=preview{
                let i=match action{Action::Cell(_,i)|Action::Pad(_,i)=>i,_=>0};
                let step=self.time.step(self.frame) as usize/16*16+i;
                self.mix.monitor_voice(k,v,step,&self.score);
            }
        }
        if !self.quiet&&!self.playing&&(preview.is_some()||pitch>0){
            if let Some((k,v))=preview.filter(|_|self.score["composer"].is_object()||self.live_kit()!=3){
                let bar=self.time.step(self.frame) as usize/16;
                let col=match action{
                    Action::Cell(_,i)|Action::Pad(_,i)=>Some(i),
                    Action::Deck(Op::Voice(_))=>shot.cells[k].iter().position(|&n|n>0),
                    _=>None,
                };
                if let Some(i)=col{
                    if v>0{self.mix.audition_step(self.frame,k,bar*16+i);}
                }else{self.mix.audition(self.frame,preview,pitch);}
            }else{self.mix.audition(self.frame,preview,pitch);}
        }
        self.revision+=1;
        self.cursor=cursor;
        self.last=action.id(&self.score);
        self.status.clear();
        let mut reply=json!({"revision":self.revision,"frame":self.frame,"sample":self.sample(),"frames":self.time.frames,"action":self.last});
        if matches!(action,Action::Range(_)){reply["timeline"]=self.edit.report(self);}
        if self.take.is_some(){
            if let Err(why)=self.record(action==Action::Save){
                self.status=format!("Capture failed: {why}");
                reply["captureError"]=json!(why);
            }else{
                self.status=format!("Saved take {:05}",self.revision);
                reply["captured"]=json!(true);
                if let (Action::Movie,Some(job),Some(dir))=(action,&mut self.exporter,&self.take){
                    match job.start(dir,self.revision,self.time.frames,self.deck.output.map(|k|self.deck.name(k))){
                        Ok(())=>self.status=format!("Rendering film-{:05}",self.revision),
                        Err(why)=>{
                            self.status=format!("Export failed: {why}");
                            reply["exportError"]=json!(why);
                        }
                    }
                    reply["movie"]=job.state();
                }
            }
        }
        if let Err(why)=self.capture_action(action,rolling){
            self.status=format!("Capture failed: {why}");
            reply["captureError"]=json!(why);
        }
        if matches!(action,Action::Frame|Action::Record|Action::Save){
            reply["capture"]=self.capture.report();
        }
        // A transport click belongs to its receipt. It must not pin the
        // projected cursor over the scripted motion on subsequent frames.
        self.cursor=None;
        Ok(reply)
    }
    fn command(&mut self,v:&Value)->Result<Value,String>{
        if v["revision"].as_u64()!=Some(self.revision as u64){return Err("stale edit".into());}
        let id=v["id"].as_str().ok_or("missing studio ID")?;
        if self.moving.is_some()||self.decal.is_some()||self.drag.is_some()||self.edit.drag.is_some(){return Err("gesture in progress".into());}
        let feed=self.scope(v)?;
        if let Some(expected)=v.get("sample"){
            if expected.as_u64()!=Some(self.sample() as u64){return Err("stale sample".into());}
        }
        if let Some(expected)=v.get("frame"){
            if expected.as_u64()!=Some(self.frame as u64){return Err("stale frame".into());}
        }
        if let Some(k)=TRACKS.iter().position(|name|id==format!("studio/kit/{name}")){
            return self.edit_action(Action::Kit(k),None,None,None,v.get("value"));
        }
        if let Some(tool)=Tool::from_id(id){
            return self.edit_action(Action::Range(tool),None,None,None,v.get("value").filter(|p|!p.is_null()));
        }
        // A whole shot list can exceed the monitor viewport. Address any
        // row through the director feed even while its page is off screen.
        if self.score["review"].is_object()&&matches!(feed,Some(55|27)|None)&&!id.contains('@'){
            if id=="studio/media/observer"{
                return self.commit(Action::Deck(Op::Observer),None,None,None);
            }
            if let Some(ix)=id.strip_prefix("studio/media/delivery/"){
                let i=ix.parse::<usize>().map_err(|_|"invalid delivery index")?;
                return self.edit_action(Action::Deck(Op::Delivery(i)),None,None,None,v.get("value").filter(|p|!p.is_null()));
            }
            if let Some(ix)=id.strip_prefix("studio/media/listen/"){
                let i=ix.parse::<usize>().map_err(|_|"invalid voice gate index")?;
                return self.commit(Action::Deck(Op::Listen(i)),None,None,None);
            }
            if let Some(ix)=id.strip_prefix("studio/media/source/"){
                let i=ix.parse::<usize>().map_err(|_|"invalid source frame")?;
                return self.commit(Action::Deck(Op::SourceFrame(i)),None,None,None);
            }
            if let Some(ix)=id.strip_prefix("studio/media/event/"){
                let i=ix.parse::<usize>().map_err(|_|"invalid event index")?;
                return self.commit(Action::Deck(Op::Moment(i)),None,None,None);
            }
        }
        if feed==Some(55){
            for (prefix,op) in [("studio/media/shot/",Op::Shot as fn(usize)->Op),("studio/media/slice/",Op::Slice)]{
                if let Some(ix)=id.strip_prefix(prefix){
                    return self.commit(Action::Deck(op(ix.parse().map_err(|_|"invalid index")?)),None,None,None);
                }
            }
        }
        if feed==Some(69)&&id=="studio/avatar/track/frame"{
            return self.edit_action(Action::Deck(Op::Avatar(31)),None,None,None,v.get("value"));
        }
        if feed==Some(46)&&!id.contains('@'){
            if let Some((op,row))=id.strip_prefix("studio/director/").and_then(|x|x.split_once('/')){
                let k=direction::EDITS.iter().position(|name|*name==op).ok_or("unknown shot operation")?;
                let i=row.parse::<usize>().map_err(|_|"invalid shot index")?;
                return self.edit_action(Action::Deck(Op::Cue(i,k)),None,None,None,v.get("value").filter(|p|!p.is_null()));
            }
        }
        if feed.is_none()||feed==Some(deck::ROOT){
            if id=="studio/overlay/chunk"{return self.receive_strip(&v["value"]);}
            if id=="studio/overlay"{return self.bind_strip(&v["value"]);}
        }
        if id=="studio/layout"&&feed.is_none(){
            return self.edit_action(Action::Layout,None,None,None,v.get("value"));
        }
        let scoped=feed.map(|k|self.feed_hits(k));
        let hits=scoped.as_deref().unwrap_or(&self.hits);
        let i=self.target_ids(hits).iter().position(|name|name==id).ok_or("unknown action")?;
        let (action,r)=hits[i];
        if let Action::Sound(_)=action{
            return self.edit_action(action,v["value"].as_f64(),None,None,v.get("value").filter(|p|!p.is_null()));
        }
        let at=|x,y|if feed.is_some(){None}else{Some(self.logical(x,y))};
        let value=v["value"].as_f64();
        if matches!(action,Action::Clip(_)|Action::Insert|Action::Deck(Op::Desk|Op::Code(_)|Op::Region(_)|Op::Cue(..)|Op::Form(_)|Op::Path
            |Op::Mute(_)|Op::Solo(_)|Op::Rescore|Op::Redrum|Op::Pitch(0)|Op::Note(..)|Op::Seed|Op::Generate)|Action::Cell(..)|Action::Pad(..)|Action::Play|Action::Record){
            return self.edit_action(action,None,at(r.center_x(),r.center_y()),None,v.get("value").filter(|p|!p.is_null()));
        }
        if let Action::Panel(_)=action{
            let p=model::position(&v["value"])?;
            let stage=paint::viewport();
            let cursor=(stage.x+stage.width*p[0],stage.y+stage.height*p[1]);
            return self.commit(action,None,Some(cursor),Some(p));
        }
        let point=match action{
            Action::Fader(_)|Action::Knob(_)=>(r.center_x(),r.bottom()-value.unwrap_or(1.)*r.height/2.),
            Action::Seek=>(r.x+r.width*value.unwrap_or(0.)/(self.time.frames-1).max(1) as f64,r.center_y()),
            _=>(r.center_x(),r.center_y())
        };
        if !v["value"].is_null()&&value.is_none(){return Err("expected a number".into());}
        self.commit(action,value,at(point.0,point.1),None)
    }
    fn logical(&self,x:f64,y:f64)->(f64,f64){
        let (ox,oy,z)=self.deck.origin;
        if z>0.{((x-ox)/z,(y-oy)/z)}else{(x,y)}
    }
}

impl Page for Studio{
    fn show_chrome(&self)->bool{!cfg!(target_arch="wasm32")}
    fn queries(&self)->&'static [&'static str]{&["studio-controls","studio-frame","studio-analysis","studio-live","studio-director","studio-scene","studio-vision","studio-media","studio-events","studio-inspect","studio-voice","studio-sound","studio-ride","studio-air","studio-avatar"]}
    fn query(&self,method:&str,p:&Value)->Option<Result<Value,String>>{
        match method{
            "studio-controls"=>Some(self.controls(p)),
            "studio-frame"=>Some(self.frame_query(p)),
            "studio-vision"=>Some(self.vision_query(p)),
            "studio-analysis"=>Some(self.analysis_query(p)),
            "studio-live"=>Some(Ok(self.live_state())),
            "studio-media"=>Some(instruments::media_desk::report(self,p)),
            "studio-events"=>Some(inspector::events(self,p)),
            "studio-inspect"=>Some(inspector::observe(self,p)),
            "studio-voice"=>Some(prosody::packet(p)),
            "studio-sound"=>Some(sound_desk::query(self,p)),
            "studio-scene"=>Some(Ok(stagecraft::report(self))),
            "studio-avatar"=>Some(Ok(avatar::state(self))),
            "studio-air"=>Some(air::state(self)),
            "studio-ride"=>Some(if ride::active(&self.score){Ok(ride::telemetry(self))}
                else{Err("select the VOLT RUN score".into())}),
            "studio-director"=>Some(Ok(direction::report(self))),
            _=>None,
        }
    }
    fn cursor(&self,frame:Option<uzor_framework::automation::CursorFrame>){self.capture.pointer.set(frame);}
    fn on_key(&mut self,key:&uzor_framework::KeyInput)->bool{self.keyboard(key)}
    fn local_shortcuts(&self)->Vec<uzor::input::KeyboardShortcut>{
        // The music and film clipboard stores source spans, never OS text.
        use uzor::input::KeyCode::{X,C,V};
        self.shortcuts().into_iter().map(|(key,_,_)|key)
            .filter(|key|matches!(key.key,X|C|V)&&key.modifiers.ctrl).collect()
    }
    fn title(&self)->&str{"Studio"}
    fn size(&self)->(u32,u32){(W as u32,H as u32+32)}
    fn report(&self)->Option<String>{Some(self.state().to_string())}
    fn edit(&mut self,cmd:&Value)->Option<Result<Value,String>>{Some(self.command(cmd))}
    fn paint(&mut self,cx:&mut PanelCx<'_,PageSpec>,now:u64){
        if cx.rect.width<=0.||cx.rect.height<=0.{return;}
        if let Some(job)=&mut self.exporter{
            if let Some(message)=job.completion(){self.status=message;}
            if job.active(){cx.out.request_frame();}
        }
        if self.playing{
            let hop=self.time.hop();
            let length=self.length();
            let cycle=self.edit.pick.filter(|_|self.edit.looping).map(|p|{
                let [a,b]=p.samples(hop);(a,b.min(length))
            });
            if self.started.is_none(){
                let first=cycle.map_or(self.sample() as u32,|p|p.0);
                if !self.quiet{
                    if let Some((a,b))=cycle{self.mix.cycle(a as usize,b as usize);}
                    else if first<length{self.mix.play(first as usize);}
                }
                self.started=Some((now,first));
            }
            let (origin,first)=self.started.unwrap();
            let elapsed=self.mix.elapsed().unwrap_or_else(||
                now.saturating_sub(origin)*uzor_framework::production::RATE as u64/1000);
            let position=first as u64+cycle.map_or(elapsed,|(a,b)|elapsed%(b-a).max(1) as u64);
            let at=position.min(length as u64) as u32;
            let frame=(at/hop).min(self.time.frames-1);
            if let Err(why)=self.seek(frame){self.status=why;self.playing=false;}
            else{self.sub=at-frame*hop;}
            if position>=length as u64||!self.playing{
                self.playing=false;self.edit.looping=false;self.mix.stop();
                self.mix.settle(&self.score,&self.time);
            }else{
                self.mix.advance(&self.score,&self.time,self.frame,cycle);
                cx.out.request_frame();
            }
        }
        let z=(cx.rect.width/W).min(cx.rect.height/H);
        self.deck.origin=(cx.rect.center_x()-W*z/2.,cx.rect.center_y()-H*z/2.,z);
        self.hits=self.draw(cx.render,cx.rect).0;
        self.broadcast();
        self.record_update(now);
        let mut over=None;
        let mut pressed=None;
        let mut monitor=None;
        // The release commits on this paint. Its coordinator click is
        // delivered on the following paint, even for an in-bounds drag.
        let released=std::mem::take(&mut self.released);
        let shot=Shot::at(&self.score,&self.time,self.frame);
        let notes=model::notes(&self.score,&self.time,self.frame);
        for (&(a,r),name) in self.hits.iter().zip(self.target_ids(&self.hits)){
            let control=self.describe(a,&shot,&notes,&name);
            let id=WidgetId::from(name);
            let coord=&mut cx.widgets.coord;
            coord.register_atomic(id.clone(),control.kind,r,control.sense(),&cx.widgets.layer);
            let cursor=if self.edit.drag.is_some_and(|g|g.moving())
                ||(self.edit.pick.is_some()&&cx.view.pointer_over(&id).is_some()
                    &&cx.view.raw_pointer().and_then(|(x,_)|arrange::Gesture::begin(self,a,r,x)).is_some_and(|g|g.moving())){
                uzor::CursorIcon::Move
            }else{control.cursor};
            coord.set_widget_cursor(&id,cursor);
            let checked=control.checked;
            if let Some(text)=control.text(){
                coord.set_a11y_value(&id,control.name,checked,text);
            }else{coord.set_a11y(&id,control.name,checked);}
            if cx.view.pointer_over(&id).is_some(){over=Some(a);}
            let region=if let Action::Deck(Op::Edge(k,_))=a{
                self.hits.iter().find(|(x,b)|*x==Action::Deck(Op::Row(k))&&
                    (b.y-r.y).abs()<0.5&&r.center_x()>=b.x-0.1&&r.center_x()<=b.right()+0.1).map(|(_,b)|*b)
            }else{None};
            if let (Some((ox,_)),Some((x,_)))=(cx.view.pressed_at(&id),cx.view.raw_pointer()){
                if cx.view.button_down()&&self.edit.drag.is_none()&&(x-ox).abs()>3.{
                    if let Some(g)=arrange::Gesture::begin(self,a,r,ox){
                        self.playing=false;self.edit.looping=false;self.mix.stop();
                        self.edit.drag=Some(g);
                        cx.out.request_frame();
                    }
                }
            }
            if (matches!(a,Action::Fader(_)|Action::Knob(_)|Action::Deck(Op::Dial(_)|Op::Engine(_)|Op::Live(_)|Op::Axis(_)|Op::Avatar(0..=11|22..=28)|Op::Scene(_)|Op::Edge(..))|Action::Range(Tool::Ruler))
                ||matches!(a,Action::Sound(k) if k.slider()))
                && cx.view.button_down() && cx.view.pressed_at(&id).is_some(){
                if let Some((x,y))=cx.view.raw_pointer(){
                    let drag=Some((a,match a{
                        Action::Deck(Op::Dial(_)|Op::Live(_)|Op::Axis(_)|Op::Avatar(0..=11|22..=28))=>fraction(r,x,y,true),
                        Action::Deck(Op::Scene(_))=>((x-r.x-170.*r.width/344.)/(118.*r.width/344.)).clamp(0.,1.),
                        Action::Deck(Op::Engine(_))=>0.5+1.1*fraction(r,x,y,true),
                        Action::Deck(_)|Action::Range(_)|Action::Sound(_)=>fraction(region.unwrap_or(r),x,y,false),
                        _=>(fraction(r,x,y,true)*200.).round()/100.,
                    }));
                    if drag!=self.drag{self.drag=drag;monitor=drag;cx.out.request_frame();}
                }
            }
            if a==Action::Deck(Op::Sticker){
                if let (Some((ox,oy)),Some((x,y)))=(cx.view.pressed_at(&id),cx.view.raw_pointer()){
                    if cx.view.button_down()&&((ox-x).abs()+(oy-y).abs()>1.||self.decal.is_some()){
                        let mut p=stagecraft::placement(&self.score);
                        let [u,v,h]=self.decal.unwrap_or(p);
                        let span=|u:f64,full:f64|(u*full+h*0.5).min(full)-(u*full-h*0.5).max(0.);
                        let height=(r.width/span(u,16./9.)+r.height/span(v,1.))*0.5;
                        p[0]=(p[0]+(x-ox)*0.5625/height).clamp(0.,1.);
                        p[1]=(p[1]+(y-oy)/height).clamp(0.,1.);
                        self.decal=Some(p);
                        if self.playing{self.playing=false;self.mix.stop();}
                        cx.out.request_frame();
                    }
                }
                continue;
            }
            if let Action::Panel(i)=a {
                if let (Some((ox,oy)),Some((x,y)))=(cx.view.pressed_at(&id),cx.view.raw_pointer()){
                    let shot=Shot::at(&self.score,&self.time,self.frame);
                    let name=model::objects(&self.score)[i]["id"].as_str().unwrap();
                    if let Some((_,_,[px,py,z]))=shot.panels.iter().find(|(s,_,_)|s==name){
                        let from=self.logical(ox,oy);
                        let to=self.logical(x,y);
                        let viewport=paint::viewport();
                        // Keep the centre reachable with the mouse. The director
                        // may still key a path entering or leaving the frame.
                        let pos=[(px+(to.0-from.0)/viewport.width).clamp(0.,1.),
                            (py+(to.1-from.1)/viewport.height).clamp(0.,1.),*z];
                        if self.moving!=Some((i,pos)){
                            self.moving=Some((i,pos));
                            self.playing=false;
                            self.mix.stop();
                            cx.out.request_frame();
                        }
                    }
                }
                continue;
            }
            // A splice can put an entirely different clip below the mouse.
            // The coordinator dispatches the same release one paint later
            // to the old target ID, whose index can have changed as well.
            if !released&&cx.view.clicked(&id){
                let (x,y)=cx.view.click_position(&id).unwrap_or((r.center_x(),r.center_y()));
                let param=match a{
                    Action::Sound(k) if k.slider()=>Some(fraction(r,x,y,false)),
                    Action::Fader(_)|Action::Knob(_)=>Some((fraction(r,x,y,true)*200.).round()/100.),
                    Action::Seek=>Some((fraction(r,x,y,false)*(self.time.frames-1) as f64).round()),
                    Action::Clip(_)|Action::Range(Tool::Ruler|Tool::Video(_)|Tool::Wave(_))=>Some(fraction(r,x,y,false)),
                    Action::Deck(Op::Dial(_)|Op::Live(_)|Op::Axis(_)|Op::Avatar(0..=11|22..=28))=>Some(fraction(r,x,y,true)),
                    Action::Deck(Op::Scene(_))=>Some(((x-r.x-170.*r.width/344.)/(118.*r.width/344.)).clamp(0.,1.)),
                    Action::Deck(Op::Engine(_))=>Some(0.5+1.1*fraction(r,x,y,true)),
                    Action::Deck(Op::Row(_)|Op::Scrub|Op::Edge(..))=>Some(fraction(region.unwrap_or(r),x,y,false)),
                    _=>None,
                };
                pressed=Some((a,param,self.logical(x,y)));
            }
        }
        if let Some((a,v))=monitor{self.monitor_drag(a,v);}
        let mut placement=None;
        if let (Some(mut g),Some((x,y)))=(self.edit.drag,cx.view.raw_pointer()){
            let old=g.preview;
            g.update(x,self.time.frames,self.length());
            self.edit.drag=Some(g);
            if old!=g.preview{cx.out.request_frame();}
            if !cx.view.button_down(){
                self.edit.drag=None;
                self.released=true;
                let (tool,value)=g.command();
                if let Err(why)=self.edit_action(Action::Range(tool),None,Some(self.logical(x,y)),None,Some(&value)){
                    self.status=why;
                }
                cx.out.request_frame();
                return;
            }
        }
        if let Some((Action::Range(Tool::Ruler),u))=self.drag{
            let f=self.deck.window(self).frame(u);
            if f!=self.frame{
                self.playing=false;
                self.mix.stop();
                if let Err(why)=self.seek(f){self.status=why;}
                cx.out.request_frame();
            }
        }
        if !cx.view.button_down(){
            if let Some(p)=self.decal.take(){
                self.released=true;
                placement=Some(p);
                pressed=Some((Action::Deck(Op::Sticker),None,(p[0]*W,p[1]*H)));
            }
            if let Some((i,p))=self.moving.take(){
                if let Some((x,y))=cx.view.raw_pointer(){
                    pressed=Some((Action::Panel(i),None,self.logical(x,y)));
                    placement=Some(p);
                }
            }
            if let Some((a,g))=self.drag.take(){
                if let Some((x,y))=cx.view.raw_pointer(){
                    self.released=true;
                    pressed=Some((a,Some(g),self.logical(x,y)));
                }
            }
        }
        if self.hot!=over{self.hot=over;cx.out.request_frame();}
        if let Some((a,param,pos))=pressed{
            if let Err(why)=self.commit(a,param,Some(pos),placement){self.status=why;}
            cx.out.request_frame();
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::page_app::testing::{open,click_at};

    // Image-backed panels only participate in picking on an image-capable pass.
    fn paint_hits(p:&mut Studio,w:u32,h:u32){
        frame_output::draw(w,h,|c|{
            p.hits=p.draw(c,Rect::new(0.,0.,w as f64,h as f64)).0;
        }).unwrap();
    }

    #[test]
    fn studio_frame_and_vision_share_the_cached_feed_and_clock(){
        use base64::{Engine as _,engine::general_purpose::STANDARD};
        let page=Studio::load(None,None,None,None,true).unwrap();
        let mut query=json!({"feed":"desk/venue/dust"});
        let image=page.query("studio-frame",&query).unwrap().unwrap();
        let png=STANDARD.decode(image["base64"].as_str().unwrap()).unwrap();
        assert_eq!(&png[..8],b"\x89PNG\r\n\x1a\n");
        let width=u32::from_be_bytes(png[16..20].try_into().unwrap());
        let height=u32::from_be_bytes(png[20..24].try_into().unwrap());
        assert_eq!(image["size"],json!([width,height]));
        let first=page.query("studio-vision",&query).unwrap().unwrap();
        assert!(first["peak"].as_u64().unwrap()>0);
        for key in ["feed","size","frame","sample","revision"]{assert_eq!(first[key],image[key]);}
        query["previous"]=first["token"].clone();
        let again=page.query("studio-vision",&query).unwrap().unwrap();
        assert_eq!(again["peak"],0);
        assert_eq!(again["count"],0);
    }

    #[test]
    fn timed_stage_cuts_and_filters_keep_the_same_live_targets(){
        let score=json!({"version":1,"bars":1,"bpm":160,"fps":30,"performance":{},"stage":{"children":[
            {"id":"before","box":[0.,0.,1.,1.],"beats":[0,1],"card":{"title":"ACID","style":"club"}},
            {"id":"after","box":[0.,0.,0.4,0.5],"to":[0.6,0.5,0.4,0.5],"beats":[1,4],
                "feed":"desk/art/steps","fx":"ascii"}
        ]}});
        let mut p=Studio::from_score(score,None,None,None,true).unwrap();
        p.feed("stage",false).unwrap();
        p.seek(10).unwrap();
        assert!(p.feed_hits(deck::ROOT).is_empty());
        p.seek(11).unwrap();
        assert_eq!(p.state()["deck"]["activeStage"],json!(["stage","stage/after"]));
        let pos=|p:&Studio|p.feed_hits(deck::ROOT).into_iter().find(|(a,_)|*a==Action::Pad(0,0)).unwrap().1.x;
        let left=pos(&p);
        p.seek(44).unwrap();
        assert!((pos(&p)-left-864.).abs()<0.01);
        for fx in ["ascii","glitch","crush"]{
            let mut next=p.score["stage"].clone();
            next["children"][1]["fx"]=json!(fx);
            p.command(&json!({"revision":p.revision,"id":"studio/layout","value":next})).unwrap();
            let (ctx,info)=p.painted(false).unwrap();
            assert!(ctx.pixels().iter().any(|b|*b==255));
            assert!(info["targets"].as_array().unwrap().len()>64);
        }
        let mut bad=p.score.clone();
        bad["stage"]["children"][1]["beats"]=json!([4,3]);
        assert!(deck::Deck::load(&bad).is_err());
        for (name,count) in [("desk/art/orbit",17),("desk/art/terrain",3)]{
            p.feed(name,false).unwrap();
            let (first,info)=p.painted(false).unwrap();
            assert_eq!(info["targets"].as_array().unwrap().len(),count);
            p.seek(3).unwrap();
            assert!(first.pixels()!=p.painted(false).unwrap().0.pixels());
            p.seek(44).unwrap();
            assert!(first.pixels()==p.painted(false).unwrap().0.pixels());
        }
    }

    #[test]
    fn estimated_percussion_needs_audio_and_repeated_drum_steps(){
        let mut score=json!({"version":1,"bars":1,"fps":30,"bpm":120,"performance":{},
            "transcription":{"method":"estimated","confidence":0.86,"steps":[]}});
        let query=|score:&Value|{
            let p=Studio::from_score(score.clone(),None,None,None,true).unwrap();
            let c=p.controls(&json!({"feed":"desk/analysis"})).unwrap();
            let drum=model::list(&c["controls"]).iter().any(|x|x["id"]=="studio/redrum");
            (p.analysis_query(&json!({})).unwrap()["channels"].clone(),drum)
        };
        let row=json!({"levels":[0.0,0.0,0.0,0.0,0.0],"velocity":[0,0,0,0]});
        score["transcription"]["steps"]=json!(vec![row;4]);
        assert_eq!(query(&score),(json!([]),false));
        for s in score["transcription"]["steps"].as_array_mut().unwrap(){
            s["levels"]=json!([0.01,0.0,0.0,0.3,0.0]);
            s["velocity"]=json!([0,0,0,1]);
            s["pitch"]=json!(62);
        }
        assert_eq!(query(&score),(json!(["lead"]),false));
        for s in score["transcription"]["steps"].as_array_mut().unwrap(){
            s["levels"][0]=json!(0.25);
            s["velocity"][0]=json!(2);
        }
        assert_eq!(query(&score),(json!(["drums","lead"]),true));
    }

    #[test]
    fn inspect_does_not_transcribe_storage_clocks(){
        for (mode,audio) in [("speech",true),("speech",false),("music",false)]{
            let score=json!({"version":1,"bars":1,"bpm":120,"fps":30,"performance":{},
                "review":{"mode":mode,"audio":audio},"desk":{"channel":4}});
            let p=Studio::from_score(score,None,None,None,true).unwrap();
            let a=p.analysis_query(&json!({})).unwrap();
            let r=instruments::media_desk::report(&p,&json!({})).unwrap();
            assert!(a["bpm"].is_null()&&a["key"].is_null());
            assert_eq!(a["gridBpm"],120);
            assert_eq!(a["channels"],if audio{json!(["source"])}else{json!([])});
            assert_eq!(a["channels"],r["channels"]);
            assert_eq!(a["estimates"],false);
            assert_eq!(a["total"],0);
            for k in ["meters","sourceSamplesByLane"]{
                assert_eq!(a[k].as_array().unwrap().len(),usize::from(audio));
            }
            let hits=|name:&str|p.controls(&json!({"feed":name})).unwrap()["controls"].clone();
            assert_eq!(hits("desk/analysis"),hits("desk/media"));
        }
        let mut score=json!({"transcription":{"method":"estimated","confidence":0.0}});
        assert_eq!(model::tempo_source(&score),"unresolved");
        score["transcription"]["tempoSource"]=json!("fixed");
        assert_eq!(model::tempo_source(&score),"fixed");
    }

    #[test]
    fn embedded_stems_match_source_length_and_linear_samples(){
        let score=json!({"version":1,"bars":1,"bpm":160,"fps":30,"performance":{},
            "master":"linear","transcription":{"method":"estimated","attacks":[25,4500,9000],"confidence":0.9,
                "steps":[{"sample":0,"pitch":42,"levels":[0.2,0.,0.,0.1,0.],"velocity":[2,0,0,0]},
                    {"sample":4500,"pitch":null,"levels":[0.2,0.,0.,0.,0.],"velocity":[0,1,0,0]},
                    {"sample":9000,"pitch":null,"levels":[0.2,0.,0.,0.,0.],"velocity":[1,0,0,0]}]}});
        let n=72000usize;
        let mut parts=vec![0u8;(44+n*8)*5];
        for p in parts.chunks_exact_mut(44+n*8){
            p[..4].copy_from_slice(b"RIFF");
            p[8..16].copy_from_slice(b"WAVEfmt ");
            p[20..24].copy_from_slice(&[3,0,2,0]);
            p[24..28].copy_from_slice(&48000u32.to_le_bytes());
            p[34]=32;
            p[36..40].copy_from_slice(b"data");
            p[44..48].copy_from_slice(&0.125f32.to_le_bytes());
        }
        let packed=sound::Stems::Packed(&parts);
        let mut p=Studio::from_score(score.clone(),Some(packed),None,None,true).unwrap();
        let query=p.analysis_query(&json!({})).unwrap();
        assert_eq!(query["attacks"],json!([25,4500,9000]));
        assert_eq!(query["steps"][0]["pitch"],42);
        let first=p.mix.wave(0,1);
        assert_eq!(&first[44..46],&((32767.*0.625) as i16).to_le_bytes());
        let edit=|p:&mut Studio,id:&str,value:Value|p.command(&json!({"revision":p.revision,
            "id":format!("studio/{id}"),"feed":"desk/analysis","value":value}));
        let dry=p.mix.wave(0,4800);
        assert!(edit(&mut p,"pitch",json!(128)).is_err());
        assert_eq!(p.revision,0);
        edit(&mut p,"pitch",json!(55)).unwrap();
        let played=p.mix.wave(0,4800);
        assert_ne!(dry,played);
        assert_eq!(p.analysis_query(&json!({})).unwrap()["pitches"][0],55);
        assert_eq!(p.score["transcription"]["steps"][0]["pitch"],42);
        edit(&mut p,"pitch/-1",Value::Null).unwrap();
        assert_eq!(model::pitch(&p.score,0),Some(54));
        edit(&mut p,"pitch",json!(0)).unwrap();
        assert!(p.mix.wave(0,4800)[48..].iter().all(|b|*b==0));
        edit(&mut p,"pitch/reset",Value::Null).unwrap();
        assert_eq!(model::pitch(&p.score,0),Some(42));
        edit(&mut p,"rescore",json!(false)).unwrap();
        assert_eq!(p.mix.wave(0,4800),dry);
        edit(&mut p,"redrum",json!(true)).unwrap();
        assert_ne!(p.mix.wave(0,4800),dry);
        edit(&mut p,"redrum",json!(false)).unwrap();
        assert_eq!(p.mix.wave(0,4800),dry);
        let short=sound::Stems::Packed(&parts[..parts.len()-1]);
        assert!(Studio::from_score(score,Some(short),None,None,true).is_err());
    }

    #[test]
    fn native_clicks_drive_the_same_score_and_change_the_next_frame(){
        let mut h=open(Studio::load(None,None,None,None,true).unwrap());
        for a in [Action::Cut(1),Action::View(4),Action::Cell(0,0),Action::Wall]{
            let (_,r)=h.runtime().app().page.hits.iter().find(|(k,_)|*k==a).unwrap();
            let (x,y)=(r.center_x(),r.center_y());
            click_at(&mut h,x,y);
        }
        let p=&h.runtime().app().page;
        let state=p.state();
        assert_eq!(state["revision"],4);
        assert_eq!(state["frame"],60);
        assert_eq!(state["cells"][0][0],0);
        assert_eq!(state["view"],"drums");
        assert_eq!(state["background"],"clear");
        assert!(p.mix.levels[60][0]<0.12);
        assert_eq!(p.painted(false).unwrap().1["luma"].as_array().unwrap().len(),144);
    }
    #[test]
    fn instruments_inside_the_scene_share_the_editor_controls(){
        let mut p=Studio::load(None,None,None,None,true).unwrap();
        p.score["performance"]["objects"]=json!([]);
        p.score["performance"]["events"]=json!([]);
        let mut h=open(p);
        for a in [Action::View(4),Action::Pad(0,0),Action::View(6)] {
            let (_,r)=h.runtime().app().page.hits.iter().find(|(k,_)|*k==a).unwrap();
            let (x,y)=(r.center_x(),r.center_y());
            click_at(&mut h,x,y);
        }
        let p=&h.runtime().app().page;
        assert_eq!(p.state()["cells"][0][0],0);
        assert!(!p.hits.iter().any(|(a,_)|matches!(a,Action::Pad(..))));
        let (_,r)=p.hits.iter().find(|(a,_)|*a==Action::Knob(1)).unwrap();
        let (x,y)=(r.center_x(),r.y+r.height*0.75);
        click_at(&mut h,x,y);
        let p=&h.runtime().app().page;
        assert_eq!(p.state()["faders"][1],0.5);
        assert_eq!(p.state()["last"],"studio/scene/knob/bass");
        assert!(p.cursor.is_none());
    }
    #[test]
    fn both_crops_reach_the_native_painter_and_a_hidden_one_leaves_the_proof(){
        let mut p=Studio::load(None,None,None,None,true).unwrap();
        let backing=File::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
        p.proxy=Some(Proxy{file:backing,frames:1,frame:Some(0),data:vec![255;BYTES]});
        p.score["performance"]["objects"]=json!([
            {"id":"left","kind":"panel","crop":[0,0,0.5,1],"pos":[0.25,0.5,1]},
            {"id":"right","kind":"panel","crop":[0.5,0,0.5,1],"pos":[0.75,0.5,1]}
        ]);
        assert_eq!(p.painted(false).unwrap().1["panels"],json!(["left","right"]));
        paint_hits(&mut p,720,405);
        let mut cmd=json!({"revision":0,"id":"studio/panel/left","value":[0.5,0.5,0.0]});
        assert!(p.command(&cmd).is_err());
        cmd["value"]=json!([0.3,0.4,1.3]);
        p.command(&cmd).unwrap();
        assert_eq!(p.state()["positions"]["left"],cmd["value"]);
        assert_eq!(p.state()["positions"]["right"],json!([0.75,0.5,1.0]));
        cmd["revision"]=json!(1);
        cmd["value"]=json!([-1,0.5,1]);
        p.command(&cmd).unwrap();
        assert_eq!(p.painted(false).unwrap().1["panels"],json!(["right"]));
        assert!(!p.painted(false).unwrap().1["targets"].as_array().unwrap().contains(&json!("studio/panel/left")));
    }
    #[test]
    fn inserting_an_animated_title_and_removing_a_copy_is_revision_safe(){
        let mut p=Studio::load(None,None,None,None,true).unwrap();
        p.score["film"]=json!({"sources":{},"paper":"#212427","clips":[
            {"id":"opening","track":0,"span":[0,60],"text":"Opening","keys":[[0,960,540,36,1]]}
        ]});
        p.bind_reel(Some(Path::new(".")),false).unwrap();
        paint_hits(&mut p,720,405);
        let new=json!({"id":"studio/insert","revision":0,"value":{
            "id":"callout","track":1,"span":[0,60],"text":"Callout",
            "keys":[[0,960,740,52,1],[59,960,720,52,0]]}});
        p.command(&new).unwrap();
        assert_eq!(p.state()["selected"],"callout");
        let mut duplicate=new.clone();
        duplicate["revision"]=json!(1);
        assert!(p.command(&duplicate).is_err());
        assert_eq!(p.revision,1);
        p.commit(Action::Insert,None,None,None).unwrap();
        assert_eq!(p.state()["clips"]["copy_1"]["track"],2);
        p.commit(Action::Remove,None,None,None).unwrap();
        assert_eq!(p.state()["selected"],"callout");
        assert_eq!(p.score["film"]["clips"].as_array().unwrap().len(),2);
    }

    fn range(p:&mut Studio,op:&str,value:Value)->Result<Value,String>{
        p.command(&json!({"revision":p.revision,"id":format!("studio/range/{op}"),"value":value}))
    }

    #[test]
    fn inspected_ranges_are_real_edits_and_reject_stale_source_onsets(){
        let score=json!({"version":1,"bars":1,"bpm":120,"fps":30,"performance":{},
            "review":{"samples":[{"samples":[53,1449]}],"motion":[{"mean":8.0}]},"desk":{"start":"desk/media"},
            "film":{"sources":{},"paper":"#0b1619","clips":[
                {"id":"a","track":0,"span":[6,8],"text":"Short insert","keys":[[0,16,80,40,1]]}
            ]}});
        let mut p=Studio::from_score(score,None,None,None,true).unwrap();
        p.bind_reel(Some(Path::new(".")),false).unwrap();
        let select=|s:&mut Studio,id:&str|s.command(&json!({"revision":s.revision,"id":format!("studio/media/{id}"),"feed":"desk/media"}));
        select(&mut p,"shot/0").unwrap();
        assert_eq!(p.edit.pick.unwrap().json(),json!({"lane":"picture","span":[6,8]}));
        select(&mut p,"stem/bass").unwrap();
        select(&mut p,"slice/0").unwrap();
        assert_eq!(p.sample(),53);
        assert_eq!(p.edit.pick.unwrap().json(),json!({"lane":"bass","samples":[53,1449]}));
        select(&mut p,"map/hat").unwrap();
        let assigned=p.score["kit"]["hat"].as_str().unwrap();
        let audio=bank::voices(&p.score).unwrap();
        assert_eq!(audio[2].as_ref().unwrap().len(),1396);
        assert!(assigned.starts_with("cut-"));
        range(&mut p,"undo",Value::Null).unwrap();
        assert_eq!(p.score["kit"],Value::Null);
        range(&mut p,"ripple-cut",Value::Null).unwrap();
        assert!(select(&mut p,"slice/0").is_err());
        range(&mut p,"undo",Value::Null).unwrap();
        select(&mut p,"slice/0").unwrap();
        let v=instruments::media_desk::report(&p,&json!({"frame":0})).unwrap();
        assert_eq!(v["motion"]["mean"],8.0);
    }

    #[test]
    fn ripple_and_insert_change_the_program_and_recover_original_clocks(){
        let score=json!({"version":1,"bars":1,"bpm":120,"fps":30,"performance":{},
            "film":{"sources":{},"paper":"#0b1619","clips":[
                {"id":"title","track":0,"span":[0,60],"text":"Heading","keys":[[0,16,80,40,1],[59,600,94,64,1]]}
            ]}});
        let mut p=Studio::from_score(score,None,None,None,true).unwrap();
        p.bind_reel(Some(Path::new(".")),false).unwrap();
        let pose=p.reel.as_ref().unwrap().film.clips[0].at(48);
        range(&mut p,"select",json!({"lane":"all","span":[10,25]})).unwrap();
        range(&mut p,"ripple-cut",Value::Null).unwrap();
        assert_eq!((p.time.frames,p.length()),(45,72000));
        assert_eq!(p.reel.as_ref().unwrap().film.clips[1].at(33),pose);
        for channel in CHANNELS{
            assert_eq!(p.score["audioEdits"][channel],json!([[0,10,0],[10,45,25]]));
        }
        range(&mut p,"insert",json!(10)).unwrap();
        assert_eq!(p.time.frames,60);
        assert_eq!(p.reel.as_ref().unwrap().film.clips[2].at(48),pose);
        range(&mut p,"insert",json!(60)).unwrap();
        assert_eq!(p.time.frames,75);
        assert_eq!(p.score["audioEdits"]["drums"],json!([[0,60,0],[60,75,10]]));
        let mut reload=Studio::from_score(p.score.clone(),None,None,None,true).unwrap();
        reload.bind_reel(Some(Path::new(".")),false).unwrap();
        assert_eq!(reload.time.frames,75);
        assert_eq!(reload.mix.wave(0,120000),p.mix.wave(0,120000));
        range(&mut p,"undo",Value::Null).unwrap();
        assert_eq!(p.time.frames,60);
        range(&mut p,"redo",Value::Null).unwrap();
        assert_eq!(p.time.frames,75);
    }

    #[test]
    fn single_sample_edits_keep_other_lanes_and_do_not_repeat_on_held_cut(){
        use uzor_framework::{KeyState,KeyInput};
        use uzor::input::{KeyCode,ModifierKeys};
        let score=json!({"version":1,"bars":1,"bpm":120,"fps":30,"performance":{},"desk":{"start":"desk/sample","ripple":true}});
        let mut p=Studio::from_score(score,None,None,None,true).unwrap();
        let dry=p.mix.track(&p.score,&p.time,1,1598,1602);
        assert!(range(&mut p,"select",json!({"lane":"all","samples":[1599,1600]})).is_err());
        range(&mut p,"select",json!({"lane":"bass","samples":[1599,1600]})).unwrap();
        assert_eq!(p.sample(),1599);
        let mut e=KeyInput{code:KeyCode::X,state:KeyState::Repeat,text:None,mods:ModifierKeys{ctrl:true,..Default::default()}};
        assert!(!p.keyboard(&e));
        e.state=KeyState::Down;
        assert!(p.keyboard(&e));
        assert_eq!(p.last,"studio/range/ripple-cut");
        assert_eq!(p.length(),96000);
        assert_eq!(p.score["laneSamples"]["bass"],95999);
        assert_eq!(p.score["sampleEdits"]["bass"],json!([[0,1599,0],[1599,95999,1600]]));
        let cut=p.mix.track(&p.score,&p.time,1,1598,1601);
        assert_eq!(cut[48..],dry[52..]);
        range(&mut p,"insert",json!({"sample":1599})).unwrap();
        assert_eq!(p.length(),96000);
        assert_eq!(p.mix.track(&p.score,&p.time,1,1598,1602),dry);
        range(&mut p,"end",Value::Null).unwrap();
        range(&mut p,"insert",Value::Null).unwrap();
        assert_eq!((p.length(),p.time.frames,p.sample()),(96001,61,96000));
        assert_eq!(p.mix.track(&p.score,&p.time,1,96000,96001)[44..],dry[48..52]);
        assert_eq!(p.mix.track(&p.score,&p.time,0,96000,96001)[44..],[0;4]);
        let mut reload=Studio::from_score(p.score.clone(),None,None,None,true).unwrap();
        assert_eq!(reload.length(),96001);
        range(&mut reload,"seek",json!(1599)).unwrap();
        range(&mut reload,"right",Value::Null).unwrap();
        assert_eq!((reload.frame,reload.sample()),(1,1600));
    }

    #[test]
    fn framework_routes_local_clipboard_without_a_system_paste(){
        use uzor_framework::{InputEvent,KeyState,KeyInput};
        use uzor::input::{KeyCode,ModifierKeys};
        let score=json!({"version":1,"bars":1,"bpm":120,"fps":30,"performance":{},"desk":{"start":"desk/sample","ripple":true}});
        let mut p=Studio::from_score(score,None,None,None,true).unwrap();
        range(&mut p,"select",json!({"lane":"bass","samples":[1599,1600]})).unwrap();
        let mut h=open(p);
        let w=h.snapshot().windows[0].id;
        for (code,op,length) in [(KeyCode::X,"ripple-cut",95999),(KeyCode::V,"insert",96000)]{
            let mods=ModifierKeys{ctrl:true,..Default::default()};
            h.input(w,InputEvent::Key(KeyInput{code,state:KeyState::Down,mods,text:None}));
            h.advance(0.02);
            let page=&h.runtime().app().page;
            assert_eq!(page.last,format!("studio/range/{op}"));
            assert_eq!(page.state()["timeline"]["laneSamples"]["bass"],length);
        }
    }

    #[test]
    fn waveform_drag_selects_then_moves_once_without_losing_neighbours(){
        use uzor_framework::{InputEvent,PointerInput,Point};
        use uzor::input::{MouseButton,ModifierKeys};
        let mut p=Studio::load(None,None,None,None,true).unwrap();
        p.feed("desk/timeline",false).unwrap();
        p.deck.zoom=0;
        let total=p.time.frames;
        let mut h=open(p);
        let w=h.snapshot().windows[0].id;
        let r=h.runtime().app().page.hits.iter().find(|(a,_)|*a==Action::Deck(Op::Row(1))).unwrap().1;
        let point=|f:f64|Point::new(r.x+r.width*f/total as f64,r.center_y());
        let mods=ModifierKeys::default();
        let button=MouseButton::Left;
        for (i,(a,b)) in [(30.,70.),(50.,110.),(130.,140.)].into_iter().enumerate(){
            let (start,end)=(point(a),point(b));
            for event in [PointerInput::Moved{pos:start,mods},PointerInput::Down{pos:start,button,mods},
                PointerInput::Moved{pos:end,mods},PointerInput::Up{pos:end,button,mods}]{
                h.input(w,InputEvent::Pointer(event));h.advance(0.02);
            }
            for _ in 0..4{h.advance(0.02);}
            let page=&h.runtime().app().page;
            assert_eq!(page.revision,i as u32+1);
            let selection=page.state()["timeline"]["selection"].clone();
            assert_eq!(selection["lane"],"bass");
            assert_eq!(selection["span"],json!([[30,70],[90,130],[90,140]][i]));
        }
        let page=&h.runtime().app().page;
        assert_eq!(page.score["audioEdits"]["bass"],json!([[0,30,0],[30,90,70],[90,130,30],[130,total,130]]));
        assert_eq!(page.state()["timeline"]["undo"],1);
    }

    #[test]
    fn dropping_over_a_different_clip_does_not_send_a_second_click(){
        use uzor_framework::{InputEvent,PointerInput,Point};
        use uzor::input::{MouseButton,ModifierKeys};
        let mut p=Studio::load(None,None,None,None,true).unwrap();
        p.score["film"]=json!({"sources":{},"paper":"#212427","clips":[
            {"id":"left","track":0,"span":[0,80],"text":"A","keys":[[0,960,540,36,1]]},
            {"id":"right","track":0,"span":[80,200],"text":"B","keys":[[0,960,540,36,1]]}
        ]});
        p.score["desk"]=json!({"start":"desk/timeline"});
        p.deck=deck::Deck::load(&p.score).unwrap();
        p.bind_reel(Some(Path::new(".")),false).unwrap();
        assert_eq!(p.dimensions(false),(1920,1080));
        range(&mut p,"select",json!({"lane":"v1","span":[20,50]})).unwrap();
        let total=p.time.frames;
        let mut h=open(p);
        let w=h.snapshot().windows[0].id;
        let r=h.runtime().app().page.hits.iter().find(|(a,_)|*a==Action::Range(Tool::Video(0))).unwrap().1;
        let point=|f:f64|Point::new(r.x+r.width*f/total as f64,r.center_y());
        let (start,end)=(point(35.),point(145.));
        let button=MouseButton::Left;
        let mods=ModifierKeys::default();
        for event in [PointerInput::Moved{pos:start,mods},PointerInput::Down{pos:start,button,mods},
            PointerInput::Moved{pos:end,mods},PointerInput::Up{pos:end,button,mods}]{
            h.input(w,InputEvent::Pointer(event));h.advance(0.02);
        }
        for _ in 0..4{h.advance(0.02);}
        let p=&h.runtime().app().page;
        assert_eq!(p.revision,2);
        assert_eq!(p.frame,130);
        let r=p.reel.as_ref().unwrap();
        assert_eq!(r.film.clips[r.selected].text.as_deref(),Some("A"));
    }

    #[test]
    fn cuts_repeat_and_history_change_pcm_and_validate_before_commit(){
        let mut p=Studio::load(None,None,None,None,true).unwrap();
        let end=60*p.time.hop() as usize;
        let block=4*p.time.hop() as usize;
        let original=p.mix.tracks(&p.score,&p.time,0,end);
        range(&mut p,"select",json!({"lane":"drums","span":[0,15]})).unwrap();
        range(&mut p,"cut",Value::Null).unwrap();
        let changed=p.mix.tracks(&p.score,&p.time,0,end);
        assert!(original[0][44..44+block*15].iter().any(|b|*b!=0));
        assert!(changed[0][44..44+block*15].iter().all(|b|*b==0));
        assert_eq!(changed[1],original[1]);
        let rev=p.revision;
        let score=p.score.clone();
        let overrun=p.time.frames+1;
        assert!(range(&mut p,"paste",json!(overrun)).is_err());
        assert_eq!((p.revision,&p.score),(rev,&score));
        range(&mut p,"paste",json!(30)).unwrap();
        range(&mut p,"repeat",Value::Null).unwrap();
        let edited=p.mix.tracks(&p.score,&p.time,0,end);
        assert_eq!(edited[0][44+block*31..44+block*44],edited[0][44+block*46..44+block*59]);
        assert!(edited[0][44+block*31..44+block*44].iter().any(|b|*b!=0));
        let result=p.score["audioEdits"].clone();
        range(&mut p,"undo",Value::Null).unwrap();
        assert_ne!(p.score["audioEdits"],result);
        range(&mut p,"redo",Value::Null).unwrap();
        assert_eq!(p.score["audioEdits"],result);
        let reload=Studio::from_score(p.score.clone(),None,None,None,true).unwrap();
        assert_eq!(p.mix.wave(0,end),reload.mix.wave(0,end));
    }

    #[test]
    fn picture_fragments_keep_keyframes_and_only_linked_ranges_move_sound(){
        let mut p=Studio::load(None,None,None,None,true).unwrap();
        p.score["film"]=json!({"sources":{},"paper":"#212427","clips":[
            {"id":"base","track":0,"span":[0,120],"text":"Base","keys":[[0,960,540,36,1]]},
            {"id":"card","track":1,"span":[0,60],"text":"Title","keys":[[0,32,200,40,1],[59,600,200,40,0.5]]}
        ]});
        p.bind_reel(Some(Path::new(".")),false).unwrap();
        let pose=p.reel.as_ref().unwrap().film.clips[1].at(13).unwrap();
        let first=p.score["film"].clone();
        range(&mut p,"select",json!({"lane":"v2","span":[10,20]})).unwrap();
        range(&mut p,"cut",Value::Null).unwrap();
        assert_eq!(p.state()["clips"].as_object().unwrap().len(),1);
        range(&mut p,"paste",json!(80)).unwrap();
        assert_eq!(p.reel.as_ref().unwrap().film.visible(83)[1].1,pose);
        assert!(p.score["audioEdits"].is_null());
        range(&mut p,"hide/v2",json!(true)).unwrap();
        assert_eq!(p.state()["clips"].as_object().unwrap().len(),1);
        for _ in 0..3{range(&mut p,"undo",Value::Null).unwrap();}
        assert_eq!(p.score["film"],first);
        range(&mut p,"select",json!({"lane":"all","span":[10,20]})).unwrap();
        range(&mut p,"move",json!(35)).unwrap();
        assert_eq!(p.reel.as_ref().unwrap().film.visible(38)[1].1,pose);
        for k in CHANNELS{
            assert_eq!(p.score["audioEdits"][k][2],json!([35,45,10]));
        }
        assert!(range(&mut p,"redo",Value::Null).is_err());
        range(&mut p,"undo",Value::Null).unwrap();
        assert_eq!(p.score["film"],first);
        assert!(p.score["audioEdits"].is_null());
    }

    #[test]
    fn dial_drag_commits_once_even_if_release_is_inside_its_hit_box(){
        use uzor_framework::{InputEvent,PointerInput,Point};
        use uzor::input::{MouseButton,ModifierKeys};
        let mut p=Studio::load(None,None,None,None,true).unwrap();
        p.feed("desk",false).unwrap();
        let mut h=open(p);
        let w=h.snapshot().windows[0].id;
        let r=h.runtime().app().page.hits.iter().find(|(a,_)|*a==Action::Deck(Op::Dial(5))).unwrap().1;
        let mods=ModifierKeys::default();
        let button=MouseButton::Left;
        let start=Point::new(r.center_x(),r.center_y());
        let end=Point::new(r.center_x(),r.y+r.height*0.25);
        for event in [PointerInput::Moved{pos:start,mods},PointerInput::Down{pos:start,button,mods},
            PointerInput::Moved{pos:end,mods},PointerInput::Up{pos:end,button,mods}]{
            h.input(w,InputEvent::Pointer(event));
            h.advance(0.02);
        }
        for _ in 0..4{h.advance(0.02);}
        let page=&h.runtime().app().page;
        assert_eq!(page.revision,1);
        assert!((page.mix.knobs[0][5]-0.75).abs()<0.0001);
        click_at(&mut h,r.center_x(),r.center_y());
        assert_eq!(h.runtime().app().page.revision,2);
    }

    #[test]
    fn hidden_controls_and_native_input_change_one_score_without_navigation(){
        let mut p=Studio::load(None,None,None,None,true).unwrap();
        p.feed("desk/cut",false).unwrap();
        let mut host=open(p);
        let p=&mut host.runtime_mut().app_mut().page;
        let spec=json!({"feed":"desk/rack/synth","prefix":"studio/dial/"});
        let map=p.controls(&spec).unwrap();
        assert_eq!(map["total"],6);
        assert_eq!(map["controls"][0]["cursor"],"ns-resize");
        let note=json!({"id":"studio/note/74/0","feed":"desk/rack/roll","revision":0,"value":true});
        p.command(&note).unwrap();
        assert!(p.command(&note).is_err());
        assert_eq!(p.deck.focus,Some(1));
        assert_eq!(p.deck.output,Some(1));
        let active=p.controls(&json!({"feed":"desk/rack/roll","prefix":"studio/note/74/0"})).unwrap();
        assert_eq!(active["controls"][0]["checked"],true);
        let v=p.frame_query(&json!({"feed":"desk/rack/synth","format":"svg"})).unwrap();
        assert!(v["svg"].as_str().unwrap().contains("<svg"));
        let invalid=json!({"id":"studio/layout","revision":1,"value":{"feed":"missing"}});
        assert!(p.command(&invalid).is_err());
        assert_eq!(p.revision,1);
        assert!(p.score.get("stage").is_none());
        let layout=json!({"id":"studio/layout","revision":1,"value":{"children":[
            {"id":"a","box":[0.,0.,0.5,1.],"feed":"desk/rack/synth"},
            {"id":"b","box":[0.5,0.,0.5,1.],"feed":"desk/rack/synth"}]}});
        p.command(&layout).unwrap();
        let v=p.controls(&json!({"feed":"stage","prefix":"studio/dial/mid"})).unwrap();
        assert_eq!(v["total"],2);
        assert_eq!(v["controls"][1]["id"],"studio/dial/mid@1");
        p.command(&json!({"id":"studio/dial/mid@1","revision":2,"feed":"stage","value":0.85})).unwrap();
        let x=p.controls(&json!({"feed":"stage/a","prefix":"studio/dial/mid"})).unwrap();
        assert!((x["controls"][0]["value"].as_f64().unwrap()-0.85).abs()<0.0001);
        assert!(p.command(&json!({"id":"studio/play","revision":3,"frame":24})).is_err());
        assert_eq!(p.revision,3);
    }

    #[test]
    fn recording_tracks_changed_frames_and_saves_the_last_mix(){
        let path=std::env::temp_dir().join(format!("uzor-rec-{}",std::process::id()));
        let mut p=Studio::load(None,None,None,Some(path.clone()),true).unwrap();
        p.feed("desk/rack/bank",false).unwrap();
        p.capture_action(Action::Record,true).unwrap();
        p.record_update(250);
        p.record_update(251);
        p.seek(10).unwrap();
        p.record_update(400);
        p.capture_action(Action::Record,false).unwrap();
        let file=path.join("studio-00000.zip");
        let mut zip=zip::ZipArchive::new(File::open(&file).unwrap()).unwrap();
        let rows:Value=serde_json::from_reader(zip.by_name("frames.json").unwrap()).unwrap();
        assert_eq!(rows.as_array().unwrap().len(),2);
        assert_eq!(rows[1]["ms"],150);
        assert_eq!(rows[1]["sample"],10*p.time.hop());
        assert_eq!(zip.by_name("mix.wav").unwrap().size(),p.time.samples() as u64*4+44);
        drop(zip);
        fs::remove_file(file).unwrap();
        fs::remove_dir(path).unwrap();
    }
    #[test]
    fn nested_feed_controls_are_the_actual_instrument_and_do_not_redirect_output(){
        let mut p=Studio::load(None,None,None,None,true).unwrap();
        p.score["stage"]=json!({"children":[{"id":"device","box":[0.1,0.1,0.8,0.8],
            "children":[{"id":"voice","box":[0.05,0.1,0.9,0.8],"feed":"desk/rack/roll"}]}]});
        p.deck=deck::Deck::load(&p.score).unwrap();
        p.feed("stage",false).unwrap();
        let rendered=p.painted(false).unwrap();
        assert_eq!(rendered.1["size"],json!([1440,810]));
        assert_eq!(p.deck.resolve("stage/device/voice").unwrap(),deck::ROOT+2);
        let mut host=open(p);
        let a=Action::Deck(Op::Note(0,0));
        let page=&host.runtime().app().page;
        let before=page.mix.wave(0,4800);
        let (_,rect)=page.hits.iter().find(|(k,_)|*k==a).unwrap();
        let xy=(rect.center_x(),rect.center_y());
        click_at(&mut host,xy.0,xy.1);
        let page=&host.runtime().app().page;
        assert_eq!(page.state()["deck"]["sequence"][0],74);
        assert_ne!(before,page.mix.wave(0,4800));
        assert_eq!(page.state()["deck"]["output"],"stage");
        assert!(deck::Deck::load(&json!({"stage":{"feed":"stage"}})).is_err());
    }

    #[test]
    fn desk_changes_mix_and_rejects_bad_code_and_inverted_regions(){
        let mut p=Studio::load(None,None,None,None,true).unwrap();
        p.feed("desk",false).unwrap();
        paint_hits(&mut p,1440,810);
        let cmd=|p:&mut Studio,id:&str,v:Value|p.command(&json!({"id":format!("studio/{id}"),"revision":p.revision,"value":v}));
        let before=p.mix.wave(0,24000);
        cmd(&mut p,"program/kick",json!("every(2)|turn(1)")).unwrap();
        assert_ne!(before,p.mix.wave(0,24000));
        assert!(cmd(&mut p,"program/kick",json!("every(2)|turn(-1)")).is_err());
        assert!(cmd(&mut p,"region/bass",json!([5,2])).is_err());
        assert_eq!(p.revision,1);
        let dry=p.mix.wave(0,24000);
        cmd(&mut p,"dial/low",json!(0.9)).unwrap();
        assert_ne!(dry,p.mix.wave(0,24000));
        cmd(&mut p,"region/bass",json!([3,8])).unwrap();
        assert_eq!(p.mix.levels[2][1],0.);
        assert_eq!(p.mix.levels[8][1],0.);
        assert!(p.mix.traces[1].iter().any(|a|a[0]<0.));
        // Selecting a lane mounts its handles on the next host paint.
        paint_hits(&mut p,1440,810);
        cmd(&mut p,"edge/bass/start",json!(0.)).unwrap();
        assert_eq!(p.score["regions"]["bass"],json!([0,8]));
        cmd(&mut p,"region/bass",json!([3,8])).unwrap();
        let tracks=p.mix.tracks(&p.score,&p.time,0,9*1600);
        assert_eq!(tracks[1].len(),44+9*1600*4);
        assert!(tracks[1][44..44+3*1600*4].iter().all(|v|*v==0));
        assert!(tracks[1][44+3*1600*4..44+8*1600*4].iter().any(|v|*v!=0));
        cmd(&mut p,"solo/bass",Value::Null).unwrap();
        assert_eq!(p.mix.levels[0],[0.;5]);
        cmd(&mut p,"mute/bass",Value::Null).unwrap();
        assert!(p.mix.peaks.iter().all(|v|*v==0.));
        cmd(&mut p,"zoom",json!(3)).unwrap();
        cmd(&mut p,"scrub",json!(1.)).unwrap();
        assert_eq!(p.frame,7);
        assert_eq!(p.sample(),11200);
        assert_eq!(deck::Deck::load(&p.score).unwrap().zoom,3);
        cmd(&mut p,"page/1",Value::Null).unwrap();
        assert_eq!(p.frame,15);
        cmd(&mut p,"desk",json!("desk/rack/bank")).unwrap();
        paint_hits(&mut p,1440,810);
        cmd(&mut p,"voice/bell",Value::Null).unwrap();
        assert_eq!(p.state()["deck"]["voice"],"bell");
    }

    #[test]
    fn stale_commands_cannot_change_audio_or_transport(){
        let mut p=Studio::load(None,None,None,None,true).unwrap();
        paint_hits(&mut p,720,405);
        let before=p.mix.wave(0,24000);
        let mut cmd=json!({"revision":0,"id":"studio/fader/drums","value":0});
        p.command(&cmd).unwrap();
        assert_ne!(before,p.mix.wave(0,24000));
        assert!(p.command(&cmd).is_err());
        cmd["revision"]=json!(1);cmd["value"]=json!(3);
        assert!(p.command(&cmd).is_err());
        assert_eq!(p.revision,1);
        assert_eq!(p.state()["faders"][0],0.0);
    }
}
