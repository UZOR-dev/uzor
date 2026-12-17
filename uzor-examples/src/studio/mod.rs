//! A native producer workspace. Editing, automation and frame export share
//! one model and painter. Only launch arguments can select files.
mod model;
mod sound;
mod paint;
mod export;
use crate::{page_app::{Page,PageSpec},surface::Surface};
use serde_json::{json,Value};
use uzor::{Rect,WidgetId,input::{WidgetKind,Sense},render::RenderContext,ui::widgets::universal::performance::fraction};
use uzor_framework::{PanelCx,production::Timeline};
use uzor_render_tiny_skia::TinySkiaCpuRenderContext;
use std::{io::{Read,Seek,SeekFrom,Write},fs::{self,File},path::{Path,PathBuf}};
use model::{CHANNELS,TRACKS,VIEWS,WALLS,Shot};
use paint::{W,H};

const STARTER:&str=include_str!("../../../uzor-devtools/tools/promo/session.json");
const BYTES:usize=640*360*4;

struct Proxy{file:File,frame:Option<u32>,data:Vec<u8>}
impl Proxy{
    fn new(path:&Path,t:&Timeline)->Result<Self,String>{
        let file=File::open(path).map_err(err)?;
        if file.metadata().map_err(err)?.len()!=t.frames as u64*BYTES as u64{
            return Err("expected 640x360 RGBA proxy, one image per project frame".into());
        }
        Ok(Self{file,frame:None,data:vec![0;BYTES]})
    }
    fn seek(&mut self,frame:u32)->Result<(),String>{
        if self.frame==Some(frame){return Ok(());}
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
    View(usize), Wall, Cell(usize,usize), Fader(usize), Seek, Cut(usize), Play, Next, Prev, Save,
    Pad(usize,usize), Knob(usize), Panel(usize), Movie,
}
impl Action{
    fn id(self,score:&Value)->String{
        let name=match self{
            Self::Cell(k,i)=>format!("cell/{}/{i}",TRACKS[k]),
            Self::Fader(k)=>format!("fader/{}",CHANNELS[k]),
            Self::Pad(k,i)=>format!("scene/pad/{}/{i}",TRACKS[k]),
            Self::Knob(k)=>format!("scene/knob/{}",CHANNELS[k]),
            Self::Panel(i)=>format!("panel/{}",model::objects(score)[i]["id"].as_str().unwrap()),
            Self::View(k)=>format!("view/{}",VIEWS[k]),
            Self::Cut(k)=>format!("cut/{k}"),
            _=>format!("{self:?}").to_lowercase(),
        };
        format!("studio/{name}")
    }
}

pub struct Studio {
    time:Timeline,score:Value,mix:sound::Mix,proxy:Option<Proxy>,take:Option<PathBuf>,
    frame:u32,revision:u32,playing:bool,started:Option<(u64,u32)>,quiet:bool,
    hot:Option<Action>,hits:Vec<(Action,Rect)>,cursor:Option<(f64,f64)>,
    status:String,last:String,drag:Option<(Action,f64)>,
    moving:Option<(usize,[f64;3])>,
    exporter:Option<export::Exporter>,
}

impl Studio{
    pub fn load(score:Option<&Path>,stems:Option<&Path>,proxy:Option<&Path>,take:Option<PathBuf>,quiet:bool)->Result<Self,String>{
        let score=if let Some(path)=score{read(path)?}else{serde_json::from_str(STARTER).map_err(err)?};
        let time=model::clock(&score)?;
        let mut proxy=proxy.map(|p|Proxy::new(p,&time)).transpose()?;
        if let Some(p)=&mut proxy{p.seek(0)?;}
        let mix=sound::Mix::new(&score,&time,stems)?;
        if let Some(root)=&take{fs::create_dir(root).map_err(err)?;}
        Ok(Self{time,score,mix,proxy,take,frame:0,revision:0,playing:false,started:None,quiet,
            hot:None,hits:vec![],cursor:None,status:String::new(),last:String::new(),drag:None,moving:None,exporter:None})
    }
    /// Enable the installed binary's --movie mode from a recording session.
    pub fn enable_movie_export(&mut self,stems:Option<PathBuf>,proxy:Option<PathBuf>)->Result<(),String>{
        if self.take.is_some() { self.exporter=Some(export::Exporter::new(stems,proxy)?); }
        Ok(())
    }
    fn sample(&self)->usize{(self.time.hop()*self.frame) as usize}
    fn seek(&mut self,frame:u32)->Result<(),String>{
        if frame>=self.time.frames{return Err("frame outside timeline".into());}
        if let Some(p)=&mut self.proxy{p.seek(frame)?;}
        self.frame=frame;Ok(())
    }
    fn state(&self)->Value{
        let s=Shot::at(&self.score,&self.time,self.frame);
        json!({"revision":self.revision,"frame":self.frame,"frames":self.time.frames,"fps":self.time.fps,
            "sample":self.sample(),"beat":self.time.beat(self.frame),"step":self.time.step(self.frame)%16,
            "view":s.view,"background":s.wall,"active":s.active,"messages":s.messages.len(),
            "faders":s.trims,"cells":s.cells,"meters":self.mix.levels[self.frame as usize],
            "playing":self.playing,"audio":self.mix.listening,"proxy":self.proxy.is_some(),
            "movie":self.exporter.as_ref().map(export::Exporter::state),
            "positions":s.panels.iter().map(|(key,_,pos)|(key.clone(),json!(pos))).collect::<serde_json::Map<_,_>>(),
            "last":self.last,"targets":self.hits.iter().map(|(a,_)|a.id(&self.score)).collect::<Vec<_>>()})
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
    fn painted(&self)->(TinySkiaCpuRenderContext,Value){
        let mut ctx=TinySkiaCpuRenderContext::new(W as u32,H as u32,1.);
        let (hits,panels)=self.draw(&mut ctx,Rect::new(0.,0.,W,H));
        let mut state=self.state();
        state["panels"]=json!(panels);
        state["targets"]=json!(hits.iter().map(|(a,_)|a.id(&self.score)).collect::<Vec<_>>());
        let img=ctx.pixmap().data();
        // 16 x 9 tile averages allow a review to compare a reference without
        // retaining media in a database or comparing font rasterizers exactly.
        let mut tiles=[0u32;144];
        for (i,p) in img.chunks_exact(4).enumerate(){
            let k=i/W as usize/90*16+(i%W as usize)/90;
            tiles[k]+=54*p[0] as u32+183*p[1] as u32+19*p[2] as u32;
        }
        state["luma"]=json!(tiles.iter().map(|x|x/(90*90*256)).collect::<Vec<_>>());
        (ctx,state)
    }
    fn checkpoint(&self,dir:&Path,name:&str)->Result<Value,String>{
        let (ctx,mut state)=self.painted();
        let file=format!("{name}.png");
        save(dir.join(&file),&ctx.pixmap().encode_png().map_err(err)?)?;
        state["image"]=json!(file);
        save(dir.join(format!("{name}.json")),&serde_json::to_vec_pretty(&state).map_err(err)?)?;
        Ok(state)
    }
    fn record(&self,export:bool)->Result<(),String>{
        let dir=self.take.as_ref().ok_or("start with --take NEW_DIR to save")?;
        let name=format!("{:05}",self.revision);
        self.checkpoint(dir,&name)?;
        save(dir.join(format!("{name}.score.json")),&serde_json::to_vec_pretty(&self.score).map_err(err)?)?;
        if export{save(dir.join(format!("{name}.wav")),&self.mix.wave(0,self.time.samples() as usize))?;}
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
            proof.push(self.checkpoint(out,&format!("{i:03}-{f:04}"))?);
        }
        save(out.join("proof.json"),&serde_json::to_vec_pretty(&json!({"shots":proof})).map_err(err)?)
    }
    /// Stream native editor pixels and matching sound. FFmpeg only encodes.
    pub fn movie(&mut self,out:&Path,start:u32,count:u32)->Result<(),String>{
        use std::process::{Command,Stdio};
        let end=start.checked_add(count).filter(|&v|count>0&&v<=self.time.frames).ok_or("invalid range")?;
        fs::create_dir(out).map_err(err)?;
        let hop=self.time.hop() as usize;
        let audio=out.join("mix.wav");
        save(audio.clone(),&self.mix.wave(start as usize*hop,end as usize*hop))?;
        let mut enc=Command::new("ffmpeg");
        #[cfg(windows)]
        {use std::os::windows::process::CommandExt;enc.creation_flags(0x0800_0000);}
        let mut child=enc.args(["-hide_banner","-nostdin","-v","error","-n","-f","rawvideo","-pix_fmt","rgba",
            "-video_size","1440x810","-framerate",&self.time.fps.to_string(),"-i","pipe:0","-i"])
            .arg(audio).args(["-c:v","libx264","-threads","3","-pix_fmt","yuv420p","-preset","veryfast",
                "-crf","16","-c:a","aac","-b:a","320k","-movflags","+faststart"])
            .arg(out.join("studio.mp4")).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().map_err(err)?;
        let mut pipe=child.stdin.take().ok_or("encoder pipe")?;
        let write=(||->Result<(),String>{
            for f in start..end{
                self.seek(f)?;
                let mut ctx=TinySkiaCpuRenderContext::new(W as u32,H as u32,1.);
                self.draw(&mut ctx,Rect::new(0.,0.,W,H));
                pipe.write_all(ctx.pixmap().data()).map_err(err)?;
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
        let mut next=self.score.clone();
        let mut seek=None;
        let mut sound=false;
        let mut drums=false;
        let shot=Shot::at(&self.score,&self.time,self.frame);
        let mut key=|op:&str,id:Option<&str>,v:Value|model::write(&mut next,&self.time,self.frame,op,id,v);
        match action{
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
                row[i]=if row[i]>0 {0}else{1};
                let mask:String=row.iter().map(|&v|['.','x','X'][v as usize]).collect();
                key("pattern",Some(TRACKS[k]),json!(format!("mask({mask})")));
                sound=true;drums=true;
            }
            Action::Fader(k)|Action::Knob(k)=>{
                let g=param.filter(|v|(0.0..=2.0).contains(v)).ok_or("provide gain 0..2")?;
                key("fader",Some(CHANNELS[k]),json!(g));sound=true;
            }
            Action::Play if !self.playing&&self.frame+1==self.time.frames=>seek=Some(0),
            Action::Save if self.take.is_none()=>return Err("export needs --take NEW_DIR".into()),
            Action::Movie if !self.exporter.as_ref().is_some_and(|job|!job.active())=>{
                return Err("movie export unavailable".into());
            }
            _=>{}
        }
        if let Some((x,y))=cursor{
            if !matches!(action,Action::Save|Action::Play|Action::Movie) && seek.is_none(){
                key("pointer",None,json!([(x/W).clamp(0.,1.),(y/H).clamp(0.,1.),true]));
            }
        }
        model::clock(&next)?;
        if let Some(f)=seek{self.seek(f)?;}
        self.mix.stop();
        self.playing=action==Action::Play&&!self.playing;
        self.started=None;
        self.score=next;
        if sound{self.mix.remix(&self.score,&self.time,drums);}
        self.revision+=1;
        self.cursor=cursor;
        self.last=action.id(&self.score);
        self.status.clear();
        let mut reply=json!({"revision":self.revision,"frame":self.frame,"action":self.last});
        if self.take.is_some(){
            if let Err(why)=self.record(action==Action::Save){
                self.status=format!("Capture failed: {why}");
                reply["captureError"]=json!(why);
            }else{
                self.status=format!("Saved take {:05}",self.revision);
                reply["captured"]=json!(true);
                if let (Action::Movie,Some(job),Some(dir))=(action,&mut self.exporter,&self.take){
                    match job.start(dir,self.revision,self.time.frames){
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
        // A transport click belongs to its receipt. It must not pin the
        // projected cursor over the scripted motion on subsequent frames.
        self.cursor=None;
        Ok(reply)
    }
    fn command(&mut self,v:&Value)->Result<Value,String>{
        if v["revision"].as_u64()!=Some(self.revision as u64){return Err("stale edit".into());}
        let id=v["id"].as_str().ok_or("missing studio ID")?;
        if self.moving.is_some()||self.drag.is_some(){return Err("gesture in progress".into());}
        let (action,r)=self.hits.iter().find(|(a,_)|a.id(&self.score)==id).copied().ok_or("unknown action")?;
        let value=v["value"].as_f64();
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
        let pos=self.logical(point.0,point.1);
        self.commit(action,value,Some(pos),None)
    }
    fn logical(&self,x:f64,y:f64)->(f64,f64){
        // The transport hit rectangle anchors the scale independently of window chrome.
        let (_,r)=self.hits.iter().find(|(a,_)|*a==Action::Seek).unwrap();
        let z=r.width/1211.;
        ((x-r.x)/z+180.,(y-r.y)/z+689.)
    }
}

impl Page for Studio{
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
            if self.started.is_none(){
                if !self.quiet{self.mix.play(self.sample());}
                self.started=Some((now,self.frame));
            }
            let (origin,first)=self.started.unwrap();
            let f=first as u64+now.saturating_sub(origin)*self.time.fps as u64/1000;
            let end=self.time.frames-1;
            if let Err(why)=self.seek(f.min(end as u64) as u32){self.status=why;self.playing=false;}
            if f>end as u64||!self.playing{self.playing=false;self.mix.stop();}else{cx.out.request_frame();}
        }
        self.hits=self.draw(cx.render,cx.rect).0;
        let mut over=None;
        let mut pressed=None;
        for &(a,r) in &self.hits{
            let id=WidgetId::from(a.id(&self.score));
            cx.widgets.coord.register_atomic(id.clone(),WidgetKind::Button,r,Sense::CLICK|Sense::HOVER,&cx.widgets.layer);
            if cx.view.pointer_over(&id).is_some(){over=Some(a);}
            if matches!(a,Action::Fader(_)|Action::Knob(_)) && cx.view.pressed_at(&id).is_some(){
                if let Some((x,y))=cx.view.raw_pointer(){
                    let drag=Some((a,(fraction(r,x,y,true)*200.).round()/100.));
                    if drag!=self.drag{self.drag=drag;cx.out.request_frame();}
                }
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
            if cx.view.clicked(&id){
                let (x,y)=cx.view.click_position(&id).unwrap_or((r.center_x(),r.center_y()));
                let param=match a{
                    Action::Fader(_)|Action::Knob(_)=>Some((fraction(r,x,y,true)*200.).round()/100.),
                    Action::Seek=>Some((fraction(r,x,y,false)*(self.time.frames-1) as f64).round()),
                    _=>None,
                };
                pressed=Some((a,param,self.logical(x,y)));
            }
        }
        let mut placement=None;
        if !cx.view.button_down(){
            if let Some((i,p))=self.moving.take(){
                if let Some((x,y))=cx.view.raw_pointer(){
                    pressed=Some((Action::Panel(i),None,self.logical(x,y)));
                    placement=Some(p);
                }
            }
            if let Some((a,g))=self.drag.take(){
                if let Some((x,y))=cx.view.raw_pointer(){pressed.get_or_insert((a,Some(g),self.logical(x,y)));}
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
        assert_eq!(p.painted().1["luma"].as_array().unwrap().len(),144);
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
        p.proxy=Some(Proxy{file:backing,frame:Some(0),data:vec![255;BYTES]});
        p.score["performance"]["objects"]=json!([
            {"id":"left","kind":"panel","crop":[0,0,0.5,1],"pos":[0.25,0.5,1]},
            {"id":"right","kind":"panel","crop":[0.5,0,0.5,1],"pos":[0.75,0.5,1]}
        ]);
        assert_eq!(p.painted().1["panels"],json!(["left","right"]));
        let mut ctx=TinySkiaCpuRenderContext::new(720,405,1.);
        p.hits=p.draw(&mut ctx,Rect::new(0.,0.,720.,405.)).0;
        let mut cmd=json!({"revision":0,"id":"studio/panel/left","value":[0.5,0.5,0.0]});
        assert!(p.command(&cmd).is_err());
        cmd["value"]=json!([0.3,0.4,1.3]);
        p.command(&cmd).unwrap();
        assert_eq!(p.state()["positions"]["left"],cmd["value"]);
        assert_eq!(p.state()["positions"]["right"],json!([0.75,0.5,1.0]));
        cmd["revision"]=json!(1);
        cmd["value"]=json!([-1,0.5,1]);
        p.command(&cmd).unwrap();
        assert_eq!(p.painted().1["panels"],json!(["right"]));
        assert!(!p.painted().1["targets"].as_array().unwrap().contains(&json!("studio/panel/left")));
    }
    #[test]
    fn stale_commands_cannot_change_audio_or_transport(){
        let mut p=Studio::load(None,None,None,None,true).unwrap();
        let mut ctx=TinySkiaCpuRenderContext::new(720,405,1.);
        p.hits=p.draw(&mut ctx,Rect::new(0.,0.,720.,405.)).0;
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
