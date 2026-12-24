//! An illustrated panel with a single pose model for Framework and retained URX.
use serde_json::{json, Value};
use uzor::{Rect,render::RenderContext};
#[cfg(feature="oasis-plates")]
use resvg::{tiny_skia, usvg};
use std::f64::consts::TAU;
use uzor_render_urx::UrxRenderContext;
use uzor_urx_core::{Affine, DrawCommand, ImageId, Rect as Box2, Scene};

mod paint;
mod solar;
mod motion;
mod projection;
mod poster;
mod caravan;
use poster::Poster;
pub use solar::{Civil,Orbit};
use motion::{Motion,Joint};
mod wind;
use paint::Paint;

const QUAD:[[(f64,f64);3];2]=[
    [(0.,0.),(1.,0.),(1.,1.)],
    [(0.,0.),(1.,1.),(0.,1.)],
];

struct Cut {
    id: String,
    space: String,
    motion: String,
    rect: [f64;4],
    pivot: [f64;2],
    light: Vec<Paint>,
}
pub struct Oasis {
    layers: Vec<Cut>,
    pub style: String,
    bytes: usize,
}
pub struct Retained {
    // All leases stay in this Scene. Clear commands only between frames.
    scene: Scene,
    ids: Vec<ImageId>,
    pen: UrxRenderContext,
}
#[derive(Clone,Copy)]
pub struct Pose {
    pub ms: f64,
    pub seconds:f64,
    pub night: f64,
    pub reveal: f64,
    pub still: bool,
    pub orbit:Option<Orbit>,
}
impl Pose {
    pub fn new(ms:f64, night:f64, reveal:f64, still:bool)->Self {
        Self{seconds:if still{0.}else{ms.rem_euclid(23000.)/1000.},
            ms:if still{0.}else{ms.rem_euclid(6000.)},night:night.clamp(0.,1.),
            reveal:reveal.clamp(0.,1.),still,orbit:None}
    }
    pub fn from_clock(ms:f64,civil:Civil,reveal:f64,still:bool)->Self {
        let orbit=Orbit::sample(civil);
        Self{orbit:Some(orbit),..Self::new(ms,orbit.night,reveal,still)}
    }
    fn wave(self,print:bool)->f64{
        if print{(4.*self.seconds/23.).fract()*TAU}else{self.ms/6000.*TAU}
    }
    pub fn observation(self,w:f64,h:f64,style:&str)->Value{
        let motion=Motion::new(self,style=="b");
        let body=space(if style=="o"{"source"}else{"figure"},w,h,self,style=="b");
        let (origin,ground)=if style=="o"{([548.,12.],893.)}else{([607.,8.],1239.)};
        let mut state=json!({"top":body.y+body.sy*origin[1],"bottom":body.y+body.sy*ground,
            "step":if style=="o"{0.}else{motion.reach},"lift":if style=="o"{0.}else{motion.lift},"drink":if style=="a"{0.}else{motion.drink}});
        if style=="b"{
            let p=Poster::fit(w,h);
            let lip=motion.jaw.printed(caravan::LIP);
            state["seconds"]=json!(self.seconds);
            state["muzzle"]=json!([body.x+body.sx*lip[0],body.y+body.sy*lip[1]]);
            state["water_contact"]=json!(body.y+body.sy*caravan::WATER);
            state["layout"]=json!({"origin":[p.x,p.y],"scale":p.s,
                "portrait":p.portrait,"compact":p.compact,"horizon":p.horizon(),
                "muzzle_anchor":p.at(992.,590.),"pool_left":p.at(110.,650.),"pool_right":p.at(1164.,668.),
                "disc_axis":p.at(0.,240.)[1],"linked":self.reveal>0.});
        }
        if style=="o"{
            let lip=motion.jaw.at([977.,303.]);
            state["muzzle"]=json!([body.x+body.sx*lip[0],body.y+body.sy*lip[1]]);
            state["water_contact"]=json!(body.y+body.sy*613.);
        }
        if let Some(o)=self.orbit{
            let (x,y,r)=o.location(w,h,style=="b");
            state["sky"]=json!({"hour":o.civil.hour,"ordinal":o.civil.ordinal,"dst":o.civil.dst,
                "sunrise":o.sunrise,"sunset":o.sunset,"altitude":o.altitude,"moon":o.moon,
                "center":[x,y],"radius":r,"night":self.night});
        }
        state
    }
}
fn interpolate(t:f64)->f64 {let s=t.clamp(0.,1.);s*s*(3.-2.*s)}

#[derive(Clone, Copy)]
struct Place {
    x:f64, y:f64, sx:f64, sy:f64, alpha:f64, angle:f64, skew:f64,
}
impl Place {
    fn apply(self,c:&mut dyn RenderContext) {
        c.translate(self.x,self.y);
        if self.angle!=0. {c.rotate(self.angle);}
        if self.skew==0. {c.scale(self.sx,self.sy)}
        else {c.transform(self.sx,0.,self.skew,self.sy,0.,0.);}
        c.set_global_alpha(self.alpha);
    }
}

// World is a 1600 x 1000 landscape. In portrait the shoreline moves up
// independently of the foreground, the crowns and the circular sun.
fn space(id:&str,w:f64,h:f64,pose:Pose,print:bool)->Place{
    if print{return Poster::fit(w,h).place(id,w,h,pose);}
    let p=interpolate((1.48-w/h)/0.82);
    let u=w/1600.;
    let v=h/1000.;
    let d=v*(1.-0.18*p);
    let (mut x,mut y,mut sx,mut sy,mut alpha)=(0.,0.,u,d,1.);
    match id {
        "source"=>{
            // Anchor the original camel at the point where its lip meets the pool.
            sx=(w/1124.).min(v*0.90);
            sy=sx;
            let k=1.-interpolate(pose.reveal);
            x=w*(0.388-0.055*p)-(546.-k*66.)*sx;
            y=h*(0.667-0.074*p)-613.*sy;
            alpha=interpolate(pose.reveal/0.64);
        }
        "figure"=>{
            sx=(w/1450.).min(v*0.68);
            sy=sx;
            let k=1.-interpolate(pose.reveal);
            x=w*(0.422+0.021*p)-(635.-k*129.)*sx;
            y=h*(0.905-0.108*p)-1234.*sy;
            alpha=interpolate(pose.reveal/0.64);
        }
        "west"|"east"|"sun"=>{
            sx=(w/1140.).min(v);
            sy=sx;
            let (cx,cy,dx)=match id {
                "west"=>(213.,578.,0.035),
                "east"=>(1405.,578.,-0.025),
                _=>(1160.,226.,-0.031),
            };
            x=u*cx+w*dx*p-cx*sx;
            y=d*cy-cy*sy;
        }
        "ground"=>{sy=v*(1.-p*0.31);y=617.*(d-sy)+31.*v*p;}
        "skyline"=>{sy=v*(1.-0.47*p);y=399.*(d-sy);}
        "lake"=>{alpha=interpolate(pose.reveal/0.8);}
        _=>{}
    }
    Place{x,y,sx,sy,alpha,angle:0.,skew:0.}
}

impl Oasis {
    #[cfg(feature="oasis-plates")]
    pub fn prepare(style:&str, paper:&str, inks:&str, source:&str, rider:&[u8],
                size:(u32,u32), quality:f64)->Self {
        assert!(matches!(style,"a"|"b"|"o") && (0.25..=3.).contains(&quality));
        let palette:Value=serde_json::from_str(inks).expect("ink table");
        Self::assemble(style,source,rider,size,quality,|rect,w,h,k,body|{
            let mut svg=format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="{} {} {} {}" preserveAspectRatio="none"><defs>{paper}</defs><g stroke-linejoin="round" stroke-linecap="round">{body}</g></svg>"#,rect[0],rect[1],rect[2],rect[3]);
            for (id,v) in palette.as_object().unwrap(){
                svg=svg.replace(&format!("@{id};"),v[k].as_str().unwrap());
            }
            svg=svg.replace("@day;",if k==0{"1"}else{"0"}).replace("@night;",if k==0{"0"}else{"1"});
            if let Some(i)=svg.find('@'){panic!("unresolved ink in layer: {}",&svg[i..(i+32).min(svg.len())])}
            Paint::vector(&svg,w,h)
        })
    }

    #[cfg(feature="oasis-plates")]
    pub fn pack(&self)->Vec<u8>{
        let mut packed=b"UZOasis1".to_vec();
        for l in &self.layers {
            if paint::joint(&l.id) || l.id=="umbra"{continue;}
            for p in &l.light {
                let png=uzor_framework::offscreen::encode_rgba_png(&p.pixels,p.width,p.height).unwrap();
                packed.extend_from_slice(&(png.len() as u32).to_le_bytes());
                packed.extend_from_slice(&png);
            }
        }
        packed
    }

    #[cfg(not(feature="oasis-plates"))]
    pub fn load(style:&str,source:&str,rider:&[u8],packed:&[u8],size:(u32,u32),quality:f64)->Self{
        let mut tail=packed.strip_prefix(b"UZOasis1").expect("plate header");
        let art=Self::assemble(style,source,rider,size,quality,|_,w,h,_,_|{
            let n=u32::from_le_bytes(tail[..4].try_into().unwrap()) as usize;
            let layer=paint::decode(&tail[4..4+n]).sample(w,h);
            tail=&tail[4+n..];
            layer
        });
        assert!(tail.is_empty(),"plate count");
        art
    }

    fn assemble(style:&str, source:&str, rider:&[u8], size:(u32,u32), quality:f64,
            mut make_plate:impl FnMut([f64;4],u32,u32,usize,&str)->Paint)->Self {
        assert!(matches!(style,"a"|"b"|"o") && (0.25..=3.).contains(&quality));
        let mut layers=Vec::new();
        let mut bytes=0;
        let master=paint::decode(rider);
        assert_eq!((master.width,master.height),if style=="o"{(1120,912)}else{(1254,1254)});
        for section in source.split("%% ").skip(1) {
            let (line,body)=section.split_once('\n').unwrap();
            let hdr:Vec<_>=line.split_whitespace().collect();
            let n=|i:usize| hdr[i].parse::<f64>().unwrap();
            let rect=[n(3),n(4),n(5),n(6)];
            let base=space(hdr[1],size.0.into(),size.1.into(),Pose::new(0.,0.,1.,true),style=="b");
            // Store print planes in their authored units. The live camera
            // resamples them exactly once at the destination size.
            let (dx,dy)=if cfg!(feature="oasis-plates") && style=="b" && hdr[1]!="figure"{
                (1.,1.)
            }else{(base.sx,base.sy)};
            let w=(rect[2]*quality*dx).round().max(1.) as u32;
            let h=(rect[3]*quality*dy).round().max(1.) as u32;
            let mut light=Vec::new();
            if hdr[2]!="brush" {
                for k in 0..2 {
                    let layer=match hdr[0] {
                        part if paint::joint(part)=>paint::nomad(&master,w,h,k==1,style=="b",rect,part),
                        "umbra"=>paint::umbra(&master,w,h,k==1,rect,style=="b"),
                        _=>make_plate(rect,w,h,k,body),
                    };
                    #[cfg(not(feature="oasis-plates"))]
                    let layer={
                        let mut painted=layer;
                        if hdr[1]!="figure" {painted.paper(style=="b");}
                        painted
                    };
                    bytes+=layer.pixels.len();
                    light.push(layer);
                }
            }
            layers.push(Cut{id:hdr[0].into(),space:hdr[1].into(),motion:hdr[2].into(),rect,
                pivot:[n(7),n(8)],light});
        }
        assert!(!layers.is_empty());
        Self{layers,style:style.into(),bytes}
    }
    pub fn inventory(&self)->Value {
        json!({"plates":self.layers.iter().map(|l|l.light.len()).sum::<usize>(),"bytes":self.bytes,
            "layers":self.layers.iter().map(|l|&l.id).collect::<Vec<_>>()})
    }
    fn visit(&self, r:Rect, pose:Pose,
             mut emit:impl FnMut(&Cut,Place,Option<(usize,&Paint)>)) {
        let t=pose.wave(self.style=="b");
        let slow=(t*2.).sin();
        let wind=(t*3.+0.7).sin();
        let mut index=0;
        let original=self.style=="o";
        let motion=Motion::new(pose,self.style=="b");
        for layer in &self.layers {
            let [x,y,a,b]=layer.rect;
            let [cx,cy]=layer.pivot;
            let mut pos=space(&layer.space,r.width,r.height,pose,self.style=="b");
            pos.x+=r.x;
            pos.y+=r.y;
            let swing=|angle,origin|Joint{origin,angle,shift:[0.,0.]};
            let joint=match layer.id.as_str(){
                "traveler"|"gaze"|"fire"|"curl" if original=>
                    swing(0.048*motion.drink+0.015*slow,[498.,326.]),
                "traveler"|"gaze"|"fire"|"curl"=>swing(0.022*t.sin()+0.013*slow-0.026*motion.balance+if self.style=="b"{0.042*motion.drink}else{0.},[548.,363.]),
                "mantle" if original=>swing(0.082*(2.*t-0.2).sin()+0.036*wind,[439.,144.]),
                "mantle"=>swing(0.075*(t*2.-0.6).sin()+0.025*wind,[435.,220.]),
                "poll" if self.style=="b"=>motion.jaw,
                "poll" if !original=>swing(0.068*(t+0.32).sin()+0.021*(t*3.).sin()+0.081*motion.balance,[953.,437.]),
                "switch" if self.style=="b"=>swing(-0.085+0.076*(2.*t+0.3).sin(),[184.,656.]),
                "switch"=>swing(0.087*(t*2.+0.7).sin()+0.13*((t*2.-1.1).cos().max(0.)).powi(8),
                    [if self.style=="b"{184.}else{213.},656.]),
                other=>motion.part(other,original),
            };
            let [jx,jy]=if self.style=="b"{joint.printed([x,y])}else{joint.at([x,y])};
            pos.angle=joint.angle;
            pos.x+=(jx-x)*pos.sx;
            pos.y+=(jy-y)*pos.sy;
            if layer.id=="moving-contact"{pos.alpha*=1.-0.92*interpolate(motion.lift/35.);}
            if layer.id=="ripple" && self.style!="b"{pos.alpha*=interpolate(pose.reveal/0.8);}
            let (mut dx,mut dy,mut zx,mut zy)=(0.,0.,1.,1.);
            match layer.motion.as_str() {
                "leaf"=>{dx=6.5*slow+2.*wind;dy=2.3*wind;zx+=0.026*wind;}
                "reed"=>{dx=3.*wind;}
                "air" if layer.id=="birds"=>{dx=68.*(t-0.7).sin();dy=17.*(t*2.).cos();zy+=0.12*(8.*t).sin();}
                "air"=>{dx=38.*t.sin();}
                "glint"=>{dx=10.*wind;pos.alpha*=0.69+0.27*(5.*t).sin();}
                "wake"=>{dx= -14.*slow;zy+=wind*0.032;}
                "dust"=>{dx=28.*slow;pos.alpha*=0.51+0.36*wind;}
                "spark"=>{pos.alpha*=0.8+0.12*wind+0.08*(17.*t).cos();}
                "eyes"=>{pos.alpha*=0.66+0.28*(t+0.4).sin();}
                "brush"=>{if pos.alpha>0. {emit(layer,pos,None)} continue;}
                _=>{}
            }
            pos.x+=(x+dx+(x-cx)*(zx-1.))*pos.sx;
            pos.y+=(y+dy+(y-cy)*(zy-1.))*pos.sy;
            pos.sx*=a*zx;
            pos.sy*=b*zy;
            if layer.id=="light" && pose.orbit.is_some() {
                let o=pose.orbit.unwrap();
                let i=usize::from(o.moon);
                let (lx,ly,rad)=o.location(r.width,r.height,self.style=="b");
                let size=match (self.style.as_str(),o.moon){
                    ("b",true)=>121.,("b",false)=>177.,(_,true)=>77.,_=>137.,
                };
                pos.sx=rad*a/size;
                pos.sy=rad*b/size;
                pos.x=r.x+lx-pos.sx*0.5;
                pos.y=r.y+ly-pos.sy*0.5;
                pos.alpha*=o.strength;
                if pos.alpha>0. {emit(layer,pos,Some((index+i,&layer.light[i])));}
                index+=layer.light.len();
                continue;
            }
            if layer.id=="umbra" {
                let (shear,compression,energy)=pose.shadow();
                pos.y+=pos.sy*(1.-compression)*0.07;
                pos.sy*=compression;
                pos.skew=pos.sx*shear;
                pos.x-=pos.skew*0.07;
                pos.alpha*=energy;
            }
            // Keep the 1:1 sampler path when sized for the current window.
            for (i,p) in layer.light.iter().enumerate(){
                let mut at=pos;
                if !matches!(layer.space.as_str(),"figure"|"source"|"poster") && (pos.sx-p.width as f64).abs()<0.501 {at.sx=p.width as f64}
                if !matches!(layer.space.as_str(),"figure"|"source"|"poster") && (pos.sy-p.height as f64).abs()<0.501 {at.sy=p.height as f64}
                let thin=matches!(layer.id.as_str(),"light"|"fire"|"gaze"|"umbra"|"contact"|"lantern"|"flashes"|"wake"|"cirrus"|"ripple");
                let n=pose.night;
                let disk=layer.id=="light";
                if disk {
                    // Both phases share one moving limb. Two concentric discs
                    // would read as a target during the light change.
                    let (sun,moon)=if self.style=="b"{(177.,121.)}else{(137.,77.)};
                    let z=(sun*(1.-n)+moon*n)/if i==0{sun}else{moon};
                    at.x+=(1.-z)*at.sx*0.5;
                    at.y+=(1.-z)*at.sy*0.5;
                    at.sx*=z;
                    at.sy*=z;
                }
                let weight=if i==1 {n} else if disk {(1.-n)/(1.-0.81*n)}
                    else if thin || pos.alpha<0.999 {1.-n}
                    else if matches!(layer.id.as_str(),"sky"|"floor"|"basin") {if n==1.{0.}else{1.}}
                    else {(1.-n)/(1.-0.97*n)};
                at.alpha*=weight;
                if at.alpha>0. {emit(layer,at,Some((index,p)));}
                index+=1;
            }
        }
    }
    /// Plain panel adapter. Capture once in a persistent context at client size.
    pub fn draw(&self,c:&mut dyn RenderContext,r:Rect,pose:Pose) {
        self.visit(r,pose,|cut,at,src|{
            c.save();
            at.apply(c);
            if let Some((_,p))=src {
                if at.angle==0. && at.skew==0. {
                    if let Some(img)=c.image_painter(){
                        img.draw_image_rgba(&p.pixels,p.width,p.height,0.,0.,1.,1.);
                    }
                } else {
                    for [p0,p1,p2] in QUAD {
                        c.save();
                        c.begin_path();
                        c.move_to(p0.0,p0.1);
                        c.line_to(p1.0,p1.1);
                        c.line_to(p2.0,p2.1);
                        c.close_path();
                        c.clip();
                        if let Some(img)=c.image_painter(){
                            img.draw_image_rgba(&p.pixels,p.width,p.height,0.,0.,1.,1.);
                        }
                        c.restore();
                    }
                }
            } else {
                wind::draw(c,&cut.id,pose,&self.style,at.alpha,r.width,r.height);
            }
            c.restore();
        });
    }
    /// Pin the plates once, even when their sum exceeds the recorder's intern pool.
    pub fn retain(&self)->Retained{
        let mut c=UrxRenderContext::new(1.);
        c.begin_frame(1,1);
        for p in self.layers.iter().flat_map(|l|&l.light) {
            c.image_painter().unwrap().draw_image_rgba(&p.pixels,p.width,p.height,0.,0.,1.,1.);
        }
        let mut scene=c.take_scene();
        let ids=scene.commands.drain(..).map(|cmd|match cmd{
            DrawCommand::Image{src,..}=>src,
            _=>unreachable!()
        }).collect();
        Retained{scene,ids,pen:UrxRenderContext::new(1.)}
    }
    pub fn frame<'a>(&self,cache:&'a mut Retained,r:Rect,pose:Pose)->&'a Scene{
        cache.scene.commands.clear();
        self.visit(r,pose,|cut,at,src|{
            if let Some((index,_))=src {
                let transform=Affine::translate((at.x,at.y)).pre_rotate(at.angle)
                    *Affine::new([at.sx,0.,at.skew,at.sy,0.,0.]);
                let src=cache.ids[index];
                let alpha=at.alpha as f32;
                if at.angle==0. && at.skew==0. {
                    cache.scene.push(DrawCommand::Image{
                        src,src_rect:None,dest:Box2::new(0.,0.,1.,1.),transform,alpha,
                    });
                } else {
                    let inv=transform.inverse();
                    for tri in QUAD {
                        let p=tri.map(|a|transform*uzor_urx_core::Point::from(a));
                        let uv=p.map(|sp|{let v=inv*sp;(v.x,v.y)});
                        cache.scene.push(DrawCommand::ImageTri{src,p,uv,alpha});
                    }
                }
            } else {
                let c=&mut cache.pen;
                c.begin_frame(r.width as u32,r.height as u32);
                at.apply(c);
                wind::draw(c,&cut.id,pose,&self.style,at.alpha,r.width,r.height);
                cache.scene.append(c.take_scene());
            }
        });
        &cache.scene
    }
}
