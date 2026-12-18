//! Movable sets. The camera, actual bus envelopes and hit projections share
//! one sample clock in the editor, proof renderer and embedded player.
use super::*;
use serde_json::{Value,json};
#[path="daylight.rs"] mod daylight;
#[path="midnight.rs"] mod midnight;
#[path="delivery.rs"] mod delivery;

#[derive(Clone,Copy)]
struct Motion{u:f32,beat:f32,hits:[f32;5],gain:[f32;5],turn:f32}
struct Art{world:World,controls:Vec<(&'static str,V,f32,usize)>}
impl std::ops::Deref for Art{
    type Target=World;
    fn deref(&self)->&World{&self.world}
}
impl std::ops::DerefMut for Art{
    fn deref_mut(&mut self)->&mut World{&mut self.world}
}
impl Art{
    fn camera(&mut self,eye:V,target:V,focal:f32){
        self.eye=a(eye);self.target=a(target);self.focal=focal;
    }
    fn room(&mut self,c:Color){self.sky=Some(c);}
    fn control(&mut self,label:&'static str,c:V,r:f32,lane:usize){
        self.controls.push((label,c,r,lane));
    }
    fn ring(&mut self,c:V,normal:V,r:f32,h:f32,col:Color,m:u8){
        let n=normal.unit();
        let x=n.cross(if n.2.abs()<0.96{Z}else{Y}).unit();
        let y=n.cross(x).unit();
        let sides=if r>0.42{36}else{22};
        let mut prev=c+x*r;
        for i in 1..=sides{
            let u=i as f32*TAU/sides as f32;
            let q=c+(x*u.cos()+y*u.sin())*r;
            let overlap=(q-prev).unit()*(h*0.19);
            self.rod(prev-overlap,q+overlap,h,col,m);
            prev=q;
        }
    }
    fn ellipsoid(&mut self,c:V,r:V,col:Color,m:u8){
        self.add(Kind::Sphere,c,X*r.0,Y*r.1,Z*r.2,col,m);
    }
    fn targets(&self)->Vec<(&'static str,usize,[f64;4])>{
        let lens=self.lens();
        self.controls.iter().filter_map(|&(label,c,r,lane)|{
            let q=lens.project(c)?;
            let (x,y)=(q.0 as f64*1440.,q.1 as f64*810.);
            let radius=(810.*q.2*self.focal*r).clamp(23.,148.) as f64;
            let (lo,top)=((x-radius).max(0.),(y-radius).max(0.));
            let (w,h)=((x+radius).min(1440.)-lo,(y+radius).min(810.)-top);
            (w>12.&&h>12.&&lane<CHANNELS.len()).then_some((label,lane,[lo,top,w,h]))
        }).collect()
    }
}
fn set(s:&Studio,shot:&Shot)->Art{
    let id=s.score["composer"]["song"].as_str().unwrap_or_default();
    let [zoom,truck,crane,g,b,finish,_,_]=stagecraft::params(s).map(|p|p as f32);
    let mut art=Art{world:World{sky:None,eye:[0.,1.,6.],target:[0.;3],focal:1.,parts:Vec::with_capacity(400),grain:finish},
        controls:vec![]};
    let gain=shot.trims.map(|x|x as f32);
    let beat=s.time.beat(s.frame) as f32;
    let u=s.frame as f32/s.time.frames.max(1) as f32;
    let power=(s.live_param(9) as f32+0.39)*(0.45+b);
    let hits=s.mix.levels[s.frame as usize].map(|v|(v*power).min(1.));
    let t=Motion{u,beat,hits,gain,turn:(s.live_param(8) as f32-0.44)*1.78};
    if id=="delivery"{delivery::build(&mut art,t,g,b);}
    else{
        let k=id.strip_prefix('S').and_then(|n|n.parse::<u32>().ok()).unwrap_or(2);
        if k<=50{daylight::build(k,&mut art,t);}else{midnight::build(k,&mut art,t);}
    }
    // Offset in the camera plane so the editor can reframe any shot, even
    // with an overhead lens. Object controls follow the transformed view.
    let f=(v(art.target)-v(art.eye)).unit();
    let right=f.cross(if f.1.abs()>0.999{Z}else{Y}).unit();
    let delta=right*((truck-0.5)*3.)+right.cross(f)*((crane-0.5)*2.);
    art.eye=a(v(art.eye)+delta);
    art.target=a(v(art.target)+delta);
    art.focal*=1.+zoom*1.6;
    art
}
pub(in crate::studio::instruments) fn draw(d:&mut Canvas<'_>,s:&Studio,shot:&Shot){
    let scene=set(s,shot);
    let mut hover=None;
    for (name,k,[x,y,w,h]) in scene.targets(){
        if d.hit(Action::Fader(k),x,y,w,h){hover=Some((name,k,x+w/2.,y));}
    }
    if d.c.image_painter().is_none(){return;}
    let width=if d.scale<0.58{640}else if s.playing||cfg!(target_arch="wasm32"){896}else{1440};
    screen(d,s,&scene,width);
    if let Some((name,k,x,y))=hover{
        let x=x.clamp(166.,1274.);
        let y=(y-35.).max(28.);
        d.rect("#10141d",x-162.,y-23.,324.,46.,8.);
        d.mid(&format!("{}  /  {}  {:.0}%",name,CHANNELS[k],100.*shot.trims[k]),x,y,17,JADE);
    }
}
pub(in crate::studio::instruments) fn report(s:&Studio)->Value{
    let scene=set(s,&Shot::at(&s.score,&s.time,s.frame));
    let controls=scene.targets().into_iter().map(|(name,lane,rect)|json!({
        "name":name,"id":format!("studio/fader/{}",CHANNELS[lane]),"rect":rect
    })).collect::<Vec<_>>();
    json!({"eye":scene.eye,"target":scene.target,"focal":scene.focal,"primitives":scene.parts.len(),
        "song":s.score["composer"]["song"],"controls":controls})
}
