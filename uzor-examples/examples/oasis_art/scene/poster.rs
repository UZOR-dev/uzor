//! Client scene coordinates in logical pixels, before any UI insets.
//! The plate, palms, liquid and actor occupy a single 1120 by 912 poster.
use super::{Place,Pose,interpolate};

#[derive(Clone,Copy)]
pub(super) struct Poster{
    pub portrait:bool,
    pub compact:bool,
    pub s:f64,
    pub x:f64,
    pub y:f64,
}
impl Poster{
    pub fn fit(w:f64,h:f64)->Self{
        let portrait=w<h*0.85;
        if !portrait{
            let height=h*(1.-0.16);
            let s=(height/912.).min(w/760.);
            let horizon=(height*0.48).min(438.*s);
            return Self{portrait,compact:false,s,x:w*0.5-590.*s,y:horizon-438.*s};
        }
        let fit=(w*0.5-(0.02*w).max(6.).min(0.25*w))/432.;
        let mut s=fit*1.26;
        let mut y=h*0.5-540.*fit+590.*(fit-s);
        if w>h*0.62 {y=y.max(58.-9.*s);}
        // On very short portrait panels the hood correction alone sends
        // the feet offscreen. Use the reviewed compact vertical margins.
        let compact=y+893.*s>h;
        if compact{
            s=h*(0.93-0.084)/(893.-9.);
            y=h*0.084-9.*s;
        }
        let x=w*0.5-568.*fit+992.*(fit-s);
        Self{portrait,compact,s,x,y}
    }
    pub fn at(self,x:f64,y:f64)->[f64;2]{[self.x+x*self.s,self.y+y*self.s]}
    pub fn horizon(self)->f64{self.at(0.,438.)[1]}
    pub fn place(self,id:&str,w:f64,h:f64,pose:Pose)->Place{
        let d=self.horizon()/408.;
        let mut out=Place{x:0.,y:0.,sx:w/1600.,sy:d,alpha:1.,angle:0.,skew:0.};
        match id{
            "poster"|"figure"=>{
                let amount=interpolate(pose.reveal);
                out.x=self.x;
                out.y=self.y;
                out.sx=self.s;
                out.sy=self.s;
                out.alpha=amount;
                if id=="figure"{
                    // Register the print once against the original hood, feet
                    // and muzzle. No smaller portrait actor or separate crop.
                    out.x+=self.s*250.4;
                    out.y+=self.s*3.25;
                    out.sx*=0.608;
                    out.sy*=0.718;
                }
            }
            "ground"=>{
                out.sy=(h-526.*d)/if self.portrait{765.}else{601.};
                out.y=526.*(d-out.sy);
            }
            "sun"=>{
                let r=(w*0.13).min(h*0.16);
                out.sx=r/177.;
                out.sy=out.sx;
                out.x=w*0.67-1160.*out.sx;
                out.y=self.at(0.,240.)[1]-254.*out.sy;
            }
            _=>{}
        }
        out
    }
}
