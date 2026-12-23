//! The carved contours of the print. The bridle follows the cheek ring.
use super::{Motion,Pose,RenderContext,interpolate,wind::{ink,slash}};
use std::f64::consts::TAU;

pub(super) const LIP:[f64;2]=[1193.,385.];
pub(super) const WATER:f64=852.;

fn brown(c:&mut dyn RenderContext,n:f64){ink(c,n,[42,18,16],[29,13,42]);}
fn ochre(c:&mut dyn RenderContext,n:f64){ink(c,n,[251,158,48],[137,107,183]);}
fn circle(c:&mut dyn RenderContext,x:f64,y:f64,r:f64){
    c.begin_path();
    c.move_to(x+r,y);
    let s=r*0.552285;
    c.bezier_curve_to(x+r,y+s,x+s,y+r,x,y+r);
    c.bezier_curve_to(x-s,y+r,x-r,y+s,x-r,y);
    c.bezier_curve_to(x-r,y-s,x-s,y-r,x,y-r);
    c.bezier_curve_to(x+s,y-r,x+r,y-s,x+r,y);
    c.close_path();c.fill();
}
pub(super) fn neck(c:&mut dyn RenderContext,m:&Motion,n:f64,alpha:f64) {
    let d=m.drink;
    let [x,y]=m.jaw.printed([926.,399.]);
    let [u,v]=m.jaw.printed([1069.,427.]);
    let [rx,ry]=m.jaw.printed([1069.,413.]);
    let rise=(d*std::f64::consts::PI).sin();
    c.set_global_alpha(alpha);
    for outer in [true,false]{
        let k=if outer{10.}else{0.};
        if outer{brown(c,n);}else{ochre(c,n);}
        c.begin_path();
        c.move_to(814.,578.-k);
        c.bezier_curve_to(898.,650.-26.*d-20.*rise-k,x-9.-43.*d-k,y+141.-263.*d-k,x-k,y);
        c.line_to(u+k,v);
        c.bezier_curve_to(u-56.+k-41.*d,v+166.-220.*d,1029.+k,770.+k,811.,800.+k);
        c.line_to(771.,766.);c.close_path();c.fill();
    }
    ink(c,n,[152,47,45],[100,29,92]);
    c.begin_path();
    c.move_to(u,v);
    c.bezier_curve_to(u-56.-41.*d,v+166.-220.*d,1029.,770.,811.,800.);
    c.line_to(766.,777.);
    c.bezier_curve_to(997.,785.,u-123.-26.*d,v+178.-250.*d,u-39.,v-16.);
    c.close_path();c.fill();
    ink(c,n,[255,224,158],[129,161,223]);
    c.begin_path();c.move_to(814.,578.);
    c.bezier_curve_to(898.,650.-26.*d-20.*rise,x-9.-43.*d,y+141.-263.*d,x,y);
    c.line_to(x+12.,y);
    c.bezier_curve_to(x+3.-42.*d,y+148.-258.*d,904.,670.-26.*d-20.*rise,814.,587.);
    c.close_path();c.fill();

    // Coins stay on the chest. The upper end of the band tucks under the reins.
    let ey=621.+66.*d;
    for k in [12.,6.]{
        if k>10. {brown(c,n);}else{ink(c,n,[182,45,34],[130,30,99]);}
        c.begin_path();
        c.move_to(811.,701.-k);
        c.quadratic_curve_to(875.-k,706.-k,911.-k,ey);
        c.line_to(911.+k,ey);
        c.quadratic_curve_to(882.+k,706.+k,811.,701.+k);
        c.close_path();c.fill();
    }
    for i in 0..5{
        let t=i as f64/4.;
        let a=1.-t;
        ochre(c,n);
        circle(c,846.*a*a+2.*a*t*889.+910.*t*t,697.*a*a+2.*a*t*684.+ey*t*t,5.2);
    }
    for (px,py,r) in [(828.,730.,21.),(884.,708.+11.*d,23.)]{
        brown(c,n);circle(c,px,py,r);
        ochre(c,n);circle(c,px,py,r-6.);
    }
    // The lead is a constant-width curve. Use the actual normals so the
    // black outline survives the change from a steep to a hanging lead.
    let points=[[813.,616.],[936.,673.+27.*d],[rx-49.-12.*d,ry+170.-43.*d],[rx,ry]];
    let at=|t:f64,k:usize|{
        let a=1.-t;
        a*a*a*points[0][k]+3.*t*a*a*points[1][k]+3.*t*t*a*points[2][k]+t*t*t*points[3][k]
    };
    for width in [12.5,5.]{
        if width>8.{brown(c,n);}else{ochre(c,n);}
        c.begin_path();
        for j in 0..=65{
            let i=if j<33{j}else{65-j};
            let t=i as f64/32.;
            let dx=at(t+0.001,0)-at(t-0.001,0);
            let dy=at(t+0.001,1)-at(t-0.001,1);
            let side=if j<33{1.}else{-1.};
            let r=width*side/dx.hypot(dy).max(0.001);
            let x=at(t,0)+dy*r;
            let y=at(t,1)-dx*r;
            if j==0{c.move_to(x,y);}else{c.line_to(x,y);}
        }
        c.close_path();c.fill();
    }
}

pub(super) fn water(c:&mut dyn RenderContext,m:&Motion,pose:Pose,alpha:f64){
    let t=pose.seconds;
    if !(12.8..21.6).contains(&t){return}
    let n=pose.night;
    let contact=interpolate((m.drink-0.965)/0.035);
    let [mouth,height]=m.jaw.printed(LIP);
    let a=alpha*interpolate(pose.reveal);
    // Reflection broken up into short bands. An opening wave stays put.
    let gap=(WATER-height).max(0.);
    for i in 0..8{
        let f=i as f64/8.;
        let x=mouth+12.*f*(4.*t+1.9*i as f64).sin()-9.;
        let y=WATER+gap*0.47+f*62.+3.;
        let strength=(1.-(y-WATER)/78.).max(0.);
        if strength==0. {continue;}
        c.set_global_alpha(a*strength*0.77);
        ink(c,n,[41,45,50],[8,16,30]);
        c.begin_path();slash(c,x,y,31.+17.*f,6.);c.fill();
        ochre(c,n);
        c.begin_path();slash(c,x+3.,y,21.+9.*f,2.1);c.fill();
    }
    ink(c,n,[255,231,141],[157,251,245]);
    let center=1132.;
    for i in 0..11 {
        let age=(t-13.25-i as f64*TAU/10.)/1.82;
        if !(0.0..1.0).contains(&age){continue}
        c.set_global_alpha(a*(1.-age).sqrt());
        let radius=15.+120.*age;
        for sign in [-1.,1.]{
            let h=sign*radius*0.23;
            c.begin_path();c.move_to(center-radius,WATER);
            c.bezier_curve_to(center-radius,WATER+h,center+radius,WATER+h,center+radius,WATER);
            c.bezier_curve_to(center+radius-5.,WATER+h*0.76,center-radius+4.,WATER+h*0.76,center-radius,WATER);
            c.close_path();c.fill();
        }
    }
    c.set_global_alpha(a*contact);
    c.begin_path();slash(c,mouth-4.,WATER,35.,6.);c.fill();
    // Droplets are released at the moving lip. They fall under gravity.
    for i in 0..3{
        let release=19.63+i as f64*0.14;
        let dt=t-release;
        if !(0.0..0.48).contains(&dt){continue}
        let at=Pose::new(release*1000.,n,1.,false);
        let [x,start]=Motion::new(at,true).jaw.printed(LIP);
        let y=start+867.*dt*dt;
        if y>=WATER {continue;}
        c.set_global_alpha(a);
        c.begin_path();slash(c,x,y,4.,9.);c.fill();
    }
}

// The moving outline is projected separately from the fixed saddle and body.
// Same ground plane and 7% contact offset as the retained shadow.
pub(super) fn shadow(c:&mut dyn RenderContext,m:&Motion,pose:Pose,alpha:f64){
    let (shear,compress,energy)=pose.shadow();
    if energy<=0.{return;}
    let fixed=1185.+337.*0.07;
    let offset=1209.-fixed+1209.*0.245;
    let shear=shear*1160./337.;
    c.save();
    c.transform(1.,0.,-0.245*shear,-0.245*compress,shear*offset,fixed+compress*offset);
    let [x,y]=m.jaw.printed([926.,399.]);
    let [u,v]=m.jaw.printed([1069.,427.]);
    let d=m.drink;
    let rise=(d*std::f64::consts::PI).sin();
    ink(c,pose.night,[75,28,40],[5,7,27]);
    for dz in [-10.,0.,10.] {
        c.set_global_alpha(alpha*energy*(0.183-0.03*pose.night));
        c.begin_path();c.move_to(813.,570.);
        c.bezier_curve_to(898.,640.-26.*d-20.*rise+dz,x-15.-43.*d+dz,y+141.-263.*d,x-7.,y);
        for p in [[930.,370.],[918.,326.],[941.,315.],[963.,324.],[1005.,305.],
                  [1068.,321.],[1121.,313.],[1171.,329.],[1199.,372.],[1180.,403.],[1082.,441.]]{
            let [a,b]=m.jaw.printed(p);
            c.line_to(a+dz,b+dz);
        }
        c.bezier_curve_to(u-50.-41.*d+dz,v+166.-220.*d,1035.+dz,777.,811.,805.);
        c.close_path();c.fill();
    }
    c.restore();
}
