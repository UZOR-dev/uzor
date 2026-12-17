//! A miniature environment renderer. The same animated spine feeds an ink
//! ribbon and a solid with a deforming cross-section. The lake samples the
//! completed sky, mountains and sculpture, including occluded surfaces.
use super::*;
use super::super::direction::{self,setting};
use uzor_framework::production::geometry::{V3 as V,Section,cubic,sweep};
use std::f32::consts::TAU;

const WHITE:V=V(255.,255.,255.);
fn sat(v:f32)->f32{v.clamp(0.,1.)}
fn sq(v:f32)->f32{v*v}
fn hash(mut h:u32)->f32{
    h^=h>>16;
    h=h.wrapping_mul(0x7feb352d);
    h^=h>>15;
    h=h.wrapping_mul(0x846ca68b);
    (h^(h>>16)) as f32/u32::MAX as f32
}
fn noise(x:f32)->f32{
    let i=x.floor() as i32;
    let u=x-i as f32;
    let a=hash(i as u32);
    a+(hash(i.wrapping_add(1) as u32)-a)*u*u*(3.-2.*u)
}
fn hex(s:&str,otherwise:V)->V{
    let Some(c)=s.strip_prefix('#').filter(|v|v.len()==6)
        .and_then(|v|u32::from_str_radix(v,16).ok()) else{return otherwise};
    V((c>>16) as f32,((c>>8)&255) as f32,(c&255) as f32)
}
#[derive(Clone,Copy)]
struct Light{sky:V,fog:V,glow:V,sea:V}
impl Light{
    fn scene(s:&Studio)->Self{
        let [sky,fog,glow,sea]=match setting(s,2){
            "oxide"=>[V(54.,30.,66.),V(255.,184.,139.),V(255.,109.,65.),V(42.,26.,52.)],
            "ice"=>[V(21.,52.,87.),V(203.,248.,255.),V(152.,214.,252.),V(8.,40.,70.)],
            "violet"=>[V(47.,31.,90.),V(247.,165.,221.),V(226.,105.,248.),V(24.,12.,60.)],
            "score"=>{
                let p=&s.score["director"]["palette"];
                let c=|i:usize,d|hex(p[i].as_str().unwrap_or(""),d);
                [c(0,V(20.,36.,55.)),c(1,WHITE),c(2,V(255.,169.,96.)),c(3,V(51.,89.,94.))*0.37]
            }
            _=>[V(20.,51.,72.),V(251.,222.,179.),V(255.,150.,94.),V(9.,44.,53.)],
        };
        Self{sky,fog,glow,sea}
    }
}
#[derive(Clone,Copy,PartialEq)]
enum Finish{Ink,Pixel,Facets,Satin,Pearl}
impl Finish{
    fn quality(self)->(usize,usize){
        match self{
            Self::Ink=>(300,2),Self::Pixel=>(72,12),Self::Facets=>(48,7),
            Self::Satin=>(154,24),Self::Pearl=>(312,48),
        }
    }
}

fn path(shape:&str,finish:Finish,phase:f32,move_amount:f32,anchors:&[direction::Anchor])->Vec<Section>{
    let n=finish.quality().0;
    (0..n).map(|i|{
        let u=i as f32/n as f32;
        let t=u*TAU;
        let (s,c)=t.sin_cos();
        let wave=(t*3.+phase).sin();
        let (center,r,roll)=match shape{
            "curve"=>{
                let len=anchors.len();
                let t=u*len as f32;
                let i=t as usize;
                let f=t.fract();
                let pos=|j:usize|{
                    let [x,y,z,_]=anchors[j%len];
                    V(x as f32,y as f32,z as f32)
                };
                let (a,b)=(pos(i),pos(i+1));
                let spine=cubic([a,a+(b-pos(i+len-1))*(1./6.),b+(a-pos(i+2))*(1./6.),b],f);
                let radius=(1.-f)*anchors[i%len][3] as f32+f*anchors[(i+1)%len][3] as f32;
                (spine,radius,phase+2.*u*TAU)
            }
            "petal"=>{
                let a=0.74+0.115*(t*6.+phase).cos();
                (V(a*c,a*s,0.28*wave),0.155+0.035*wave,3.*t+phase)
            }
            "prism"=>{
                let q=(u*5.).floor();
                let step=TAU/5.;
                let point=|i:f32|{
                    let a=(q+i)*step;
                    V(a.sin(),-a.cos(),0.22*(a*2.+phase).sin())
                };
                let (a,b)=(point(0.),point(1.));
                let spine=cubic([a,a+(b-point(-1.))*0.083,b+(a-point(2.))*0.083,b],u*5.-q);
                (spine*0.91,0.155+0.036*wave,t*5.+phase)
            }
            "orbit"=>(V(c*0.84,s*0.83,0.37*(2.*t-phase).cos()),0.185,2.*t+phase),
            "bow"=>(V(s,0.59*(t*2.).sin(),0.45*c),0.195,2.*t-phase),
            _=>(V((s+2.*(2.*t).sin())/3.,(c-2.*(2.*t).cos())/3.,
                0.42*(3.*t).sin()),0.168+0.02*(3.*t+phase).cos(),3.*t+phase),
        };
        let swell=r*(1.+0.10*move_amount*wave);
        Section{center,radii:[swell,swell*if matches!(shape,"orbit"|"prism"){0.34}else{0.87}],
            roll:roll+0.4*move_amount*(4.*t-phase).cos()}
    }).collect()
}

#[derive(Clone,Copy)]
struct Vertex{p:V,n:V,u:f32,v:f32}

struct Scene{
    w:usize,h:usize,water:usize,sky:Vec<V>,z:Vec<f32>,
    light:Light,style:Finish,phase:f32,orbit:f32,energy:f32,scale:f32,pulse:f32,
}
impl Scene{
    fn environment(&mut self){
        let l=self.light;
        let w=self.w as f32;
        let h=self.h as f32;
        let sun_x=0.243+0.023*self.phase.sin();
        let sun_y=0.46-0.037*self.phase.cos();
        let water=self.water as f32/h;
        let mut rows=Vec::with_capacity(self.water);
        for j in 0..self.water{
            let u=j as f32/self.water as f32;
            let a=l.sky.mix(l.fog,(u*u*(2.33-1.33*u)).min(1.));
            rows.push(a.mix(l.sea,0.10*(1.-u)));
        }
        // Coherent layered silhouettes, anchored to the virtual camera.
        let mountains:Vec<_>=(0..self.w).map(|i|{
            std::array::from_fn::<_,5,_>(|k|{
                let x=i as f32/w;
                let b=k as f32;
                let t=x*(5.2+b)+19.51*b+self.phase.sin()*(0.016+b*0.004);
                let ridge=(noise(t)*0.61+noise(t*2.7)*0.29+noise(8.*t)*0.079+
                    noise(19.*t)*0.04+noise(57.*t)*0.02)*0.21;
                let edge=(2.*x-1.).abs();
                let elevation=(ridge+0.27*edge*edge-0.067*b-0.016).max(0.);
                let y=water-elevation;
                (y,l.sea.mix(l.fog,0.62-0.143*b))
            })
        }).collect();
        for (j,&row) in rows.iter().enumerate(){
            let y=j as f32/h;
            let dy=sq(y-sun_y);
            let wind=(noise(y*47.)-0.5)*0.11;
            for (i,column) in mountains.iter().enumerate(){
                let x=i as f32/w;
                let dist=sq((x-sun_x)*1.77778)+dy;
                let halo=1./(1.+dist*16.);
                let sun=sat((0.0158-dist)*h*4.);
                let haze=water-y;
                let stripe=sat((noise(x*5.+wind+y*0.5)-0.58)*2.4)*wind;
                let mut color=row.mix(l.glow,0.43*halo+stripe+0.036*x)
                    .mix(WHITE,0.38*sq(halo)).mix(V(255.,252.,220.),sun);
                for &(limit,ink) in column{
                    if y>=limit&&limit<water-0.001{
                        let mist=0.26*sq(sat(1.-haze*7.));
                        color=ink.mix(l.fog,mist).mix(l.glow,halo*0.093);
                    }
                }
                self.sky[j*self.w+i]=color;
            }
        }
        for i in 0..195u32{
            let x=(hash(86+i*71)*w) as usize;
            let y=(hash(1+i*251)*h*0.415) as usize;
            let at=y*self.w+x.min(self.w-1);
            let a=(0.45+0.32*(self.phase*2.+i as f32).sin())*sat(1.-y as f32/h*2.);
            self.sky[at]=self.sky[at].mix(WHITE,a);
        }
    }

    fn shade(&self,n:V,z:f32,u:f32,v:f32)->V{
        let light=self.light;
        if self.style==Finish::Ink{
            let d=(v-0.5).abs();
            let ridge=(d*37.+u*4.).fract();
            let base=light.fog.mix(light.glow,sat(0.39-0.8*z));
            if d>0.467||ridge>0.87{return light.sea;}
            if d>0.39{return light.fog;}
            return base.mix(light.sea,0.44*sat(0.4-z)+0.3*ridge);
        }
        let n=if n.2<0.{n*(-1.)}else{n};
        let spec=n*(2.*n.2)-V(0.,0.,1.);
        let glint=sat(n.dot(V(-0.49,-0.43,0.758)));
        let edge=sq(1.-n.2);
        let sun=sat(1.-6.4*sq(spec.0+0.72)-13.*sq(spec.1+0.21));
        let hue=0.5+0.5*(TAU*(u*2.+v)+self.phase).sin();
        let metal=light.fog.mix(V(163.,221.,233.),hue);
        let satin=self.style==Finish::Satin||self.style==Finish::Pixel;
        let base=if satin{metal}else{metal.mix(light.glow,0.27)};
        let lum=sat(0.51-n.1*0.38-n.0*0.19+n.2*0.07);
        let mut color=light.sea.mix(base,lum)*(0.93+0.11*z);
        let h=spec.1;
        if !satin{
            // Reflected horizon, tall softboxes, a warm strip light and
            // fine etched parallels. The rim shifts colour at grazing angles.
            let sky=light.sky.mix(light.fog,sat(1.+h));
            let dark=light.sea.mix(light.fog,0.13+0.22*sq(h));
            let band=sky.mix(dark,sat(10.*(h+0.035)));
            let warm=1./(1.+820.*sq(h-0.05));
            let box_a=sat(1.-26.*(spec.0+0.44).abs())*sat(0.65-h);
            let box_b=sat(1.-16.*(spec.0-0.69).abs())*sat(1.15+h);
            color=color.mix(band,0.67).mix(WHITE,0.86*box_a+0.64*box_b)
                +light.glow*(warm*0.78)+WHITE*(sun*0.94);
            let seam=(v*4.).fract();
            if seam<0.042{color=color*0.58+light.glow*0.36;}
            else if seam>0.981{color=color+WHITE*0.25;}
            color=color+V(0.15,0.22,0.24)*(TAU*v*62.).sin()*13.;
        }
        let hot=sq(sq(sq(glint)));
        color=color+WHITE*(0.76*hot*hot+0.33*sq(hot*hot));
        color.mix(WHITE,0.67*edge)*(0.94+0.11*z)
    }

    fn triangle(&mut self,a:Vertex,b:Vertex,c:Vertex){
        let (u,v)=(b.p-a.p,c.p-a.p);
        let area=u.0*v.1-v.0*u.1;
        if area.abs()<0.0001{return;}
        let inv=area.recip();
        let x0=a.p.0.min(b.p.0).min(c.p.0).max(0.) as usize;
        let x1=(a.p.0.max(b.p.0).max(c.p.0).ceil() as usize).min(self.w);
        let y0=a.p.1.min(b.p.1).min(c.p.1).max(0.) as usize;
        let y1=(a.p.1.max(b.p.1).max(c.p.1).ceil() as usize).min(self.water);
        let face=if self.style==Finish::Facets{Some(self.shade((a.n+b.n+c.n).unit(),
            (a.p.2+b.p.2+c.p.2)/3.,a.u,a.v))}else{None};
        let delta=|x:f32,y:f32|{let diff=y-x;if diff.abs()>0.6&&self.style!=Finish::Ink{
            diff-diff.signum()
        }else{diff}};
        let (du,dv,eu,ev)=(delta(a.u,b.u),delta(a.v,b.v),delta(a.u,c.u),delta(a.v,c.v));
        for y in y0..y1{
            let h=y as f32+0.5-a.p.1;
            for x in x0..x1{
                let w=x as f32+0.5-a.p.0;
                let l=(v.1*w-v.0*h)*inv;
                let m=(u.0*h-u.1*w)*inv;
                if l<0.||m<0.||l+m>1.{continue;}
                let z=a.p.2+l*u.2+m*v.2;
                let index=y*self.w+x;
                if z<=self.z[index]{continue;}
                self.z[index]=z;
                self.sky[index]=face.unwrap_or_else(||{
                    let n=(a.n*(1.-l-m)+b.n*l+c.n*m).unit();
                    self.shade(n,z,a.u+du*l+eu*m,(a.v+dv*l+ev*m).rem_euclid(1.))
                });
            }
        }
    }

    fn object(&mut self,shape:&str,anchors:&[direction::Anchor]){
        let (rows,sides)=self.style.quality();
        let centers=path(shape,self.style,self.phase,self.energy,anchors);
        let Ok(mesh)=sweep(&centers,sides) else{return};
        let tilt=if self.style==Finish::Ink{0.}else{0.35*(self.phase+0.6).sin()};
        let (sx,cx)=tilt.sin_cos();
        let (sy,cy)=((self.orbit-0.44)*2.65+0.32*self.phase.cos()).sin_cos();
        let (sz,cz)=(0.19*(2.*self.phase).sin()+0.41*self.phase.sin()).sin_cos();
        let turn=|p:V|{
            let (x,y)=(p.0*cz-p.1*sz,p.0*sz+p.1*cz);
            let z=p.2*cx-y*sx;
            V(x*cy+z*sy,y*cx+p.2*sx,z*cy-x*sy)
        };
        let w=self.w as f32;
        let size=self.scale*(1.+0.035*self.pulse)*w*0.145;
        let center=(w*0.508,self.h as f32*(0.374+0.023*self.phase.sin()));
        let mut vertices=Vec::with_capacity(mesh.positions.len());
        for (i,&p) in mesh.positions.iter().enumerate(){
            let q=turn(p);
            let mag=size/(1.-q.2*0.112);
            vertices.push(Vertex{p:V(center.0+q.0*mag,center.1+q.1*mag,q.2),
                n:turn(mesh.normals[i]),u:(i/sides) as f32/rows as f32,
                v:(i%sides) as f32/if sides==2{1.}else{sides as f32}});
        }
        for [a,b,c] in mesh.faces{self.triangle(vertices[a],vertices[b],vertices[c]);}
    }

    fn lake(&mut self){
        let width=self.w as f32;
        let tide=self.phase*3.;
        let horizon=self.water as f32;
        for j in self.water..self.h{
            let u=(j-self.water) as f32/(self.h-self.water) as f32;
            let peak=0.075+u*0.9;
            let phase=(1.-(1.-u)*(1.-u))*142.+tide;
            let row=(phase*0.77).sin()*4.1+(phase*2.15).sin()*2.9;
            let rough=(hash(j as u32)-0.5)*peak;
            for x in 0..self.w{
                let p=x as f32/width;
                let ray=(p-0.508)*2.;
                let sway=0.5*(p*49.+tide+phase).sin()+noise(44.*p+u*243.+tide*0.27)-0.52;
                let wave=peak*(sway*10.+row)+rough*17.;
                let shift=wave*(0.68+self.energy);
                let ix=(x as f32+shift*width*0.0017).clamp(0.,width-1.) as usize;
                let iy=(horizon*(1.-0.74*u)-shift*0.0039*horizon).clamp(0.,horizon-1.) as usize;
                let refraction=self.sky[iy*self.w+ix];
                let mirror=sat(0.86-0.43*u+0.14*sway);
                let mut color=self.light.sea.mix(refraction,mirror);
                let d=((ray*ray+sq(0.83*(u-0.29))).sqrt()-0.05*self.pulse)*73.;
                let shine=sat((d-tide*2.).sin()-0.69)*sat(1.-ray.abs()*2.-u*0.62);
                let sun=sat(1.-(p-0.243-0.023*self.phase.sin()).abs()*(12.+5.*sway));
                color=color+WHITE*shine+self.light.glow*(sun*sat(0.5+sway)*0.46);
                self.sky[j*self.w+x]=color;
            }
        }
    }

    fn output(&self,d:&mut Canvas<'_>){
        let scale=if self.style==Finish::Pixel{1440/self.w}else{1};
        let (w,h)=(scale*self.w,scale*self.h);
        let mut rgba=vec![255u8;w*h*4];
        for y in 0..self.h{
            let base=y*w*scale*4;
            let height=sq(y as f32/self.h as f32-0.46);
            for x in 0..self.w{
                let at=y*self.w+x;
                let vignette=1.-0.61*(height+sq(x as f32/self.w as f32-0.48));
                let grain=(hash(at as u32)-0.5)*6.;
                let mut col=self.sky[at];
                // Edge-aware resolve keeps highlights narrow on polished surfaces.
                if self.style==Finish::Pearl&&x>0&&x+1<self.w&&y>0&&y+1<self.h{
                    let z=self.z[at];
                    for j in [at-1,at+1,at-self.w,at+self.w]{
                        if (self.z[j]-z).abs()>0.12{col=col.mix(self.sky[j],0.136);}
                    }
                }
                let rgb=[col.0,col.1,col.2].map(|v|{
                    let k=v*vignette+grain;
                    if scale>1{((k/24.).round()*24.) as u8}else{k as u8}
                });
                let start=base+x*4*scale;
                for out in rgba[start..start+scale*4].chunks_exact_mut(4){out[..3].copy_from_slice(&rgb);}
            }
            for j in 1..scale{rgba.copy_within(base..base+w*4,base+w*j*4);}
        }
        if let Some(target)=d.c.image_painter(){
            target.draw_image_rgba(&rgba,w as u32,h as u32,0.,0.,1440.,810.);
        }
    }
}

pub(super) fn outline(shape:&str,anchors:&[direction::Anchor])->Vec<(f64,f64)>{
    let path=path(shape,Finish::Ink,0.,0.,anchors);
    path.iter().chain(path.first()).map(|p|(p.center.0 as f64,p.center.1 as f64)).collect()
}

pub(super) fn draw(d:&mut Canvas<'_>,s:&Studio,_shot:&Shot){
    let phase=TAU*(s.time.beat(s.frame) as f32/16.);
    let orbit=s.live_param(8) as f32;
    let energy=s.live_param(9) as f32;
    let style=match setting(s,1){
        "ink"=>Finish::Ink,"pixel"=>Finish::Pixel,"satin"=>Finish::Satin,"facets"=>Finish::Facets,
        _=>Finish::Pearl,
    };
    let scale=match setting(s,3){"close"=>1.19,"small"=>0.65,_=>1.};
    let center=810.*(0.374+0.023*phase.sin() as f64);
    let extent=184.*scale as f64;
    let hot=d.hit(Action::Play,732.-extent,center-extent,2.*extent,2.*extent);
    d.hit(Action::Deck(Op::Live(8)),0.,0.,390.,810.);
    d.hit(Action::Deck(Op::Live(9)),1050.,0.,390.,810.);
    if d.c.image_painter().is_none(){return;}
    let w=if style==Finish::Pixel{288}else if d.scale<0.58{576}
        else if s.playing{704}else{1440};
    let h=w*9/16;
    let mut scene=Scene{w,h,water:h*71/100,sky:vec![V::default();w*h],z:vec![-20.;w*h],
        style,light:Light::scene(s),phase,orbit,energy,scale,
        pulse:s.mix.levels[s.frame as usize][2]*(0.5+energy)};
    scene.environment();
    scene.object(setting(s,0),&direction::preview(s));
    scene.lake();
    scene.output(d);
    if hot{d.dot("#fff7dd",732.,center,4.);}
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn every_path_builds_as_ink_and_as_a_solid_at_each_finish(){
        for name in super::super::super::direction::OPTIONS[0]{
            for style in [Finish::Ink,Finish::Pixel,Finish::Facets,Finish::Satin,Finish::Pearl]{
                let path=path(name,style,0.12,0.77,&direction::DEFAULT);
                let m=sweep(&path,style.quality().1).unwrap();
                assert!(m.normals.iter().all(|n|n.dot(*n)>0.98));
                assert!(m.faces.iter().flatten().all(|&i|i<m.positions.len()));
            }
        }
    }
}
