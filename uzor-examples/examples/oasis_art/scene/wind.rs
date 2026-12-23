//! Frame-time geometry. These marks cost path commands, never new image uploads.
use super::{Pose, TAU, RenderContext};
use std::f64::consts::PI;

fn ink(c:&mut dyn RenderContext,n:f64,day:[u8;3],night:[u8;3]){
    let v=|i:usize|(night[i] as f64*n+day[i] as f64*(1.-n)).round() as u8;
    c.set_fill_color(&format!("#{:02x}{:02x}{:02x}",v(0),v(1),v(2)));
}
fn slash(c:&mut dyn RenderContext,x:f64,y:f64,w:f64,h:f64){
    c.move_to(x-w,y);
    c.quadratic_curve_to(x,y-h,x+w,y);
    c.quadratic_curve_to(x,y+h,x-w,y);
    c.close_path();
}
fn dune_height(x:f64,t:f64,near:bool)->f64{
    let run=(x*0.006+t).sin();
    let ripple=(x*0.015+2.*t).sin();
    if near {
        872.-37.*(0.005*x+0.07*t.sin()).cos()+9.*run+2.7*ripple
    }else{
        451.+44.*(0.005*x+2.35+0.11*t.sin()).sin()+16.*run+4.*ripple
    }
}
fn dunes(c:&mut dyn RenderContext,t:f64,n:f64,near:bool,print:bool) {
    for k in 0..4 {
        let start=if near{875.}else{1081.};
        let dx=(1640.-start)/49.;
        let height=|i:i32| {
            let f=i as f64/49.;
            let x=start+dx*i as f64;
            let y=dune_height(x,t,near);
            let d=if k==0{0.}else if k==1{3.}else{(k as f64-1.)*7.+3.*(x*0.009+t).sin()};
            (x,y+(d+0.6)*(f*PI*0.68).sin())
        };
        let (day,night)=match k {
            0=>([178,76,45],[20,27,64]),
            1=>([255,226,146],[138,180,224]),
            _=>([255,187,86],[65,100,150]),
        };
        ink(c,n,day,night);
        c.set_global_alpha(if k==1{0.91}else if print{0.72}else{0.48});
        c.begin_path();
        c.move_to(start,height(0).1);
        for i in 1..=49 {
            let (x,y)=height(i);
            c.line_to(x,y);
        }
        let thickness=if k==0{57.}else if k==1{4.}else{2.6};
        for i in (0..=49).rev() {
            let (x,y)=height(i);
            c.line_to(x,y+thickness*(i as f64*0.045).sin().powi(2));
        }
        c.close_path();
        c.fill();
    }
    for band in 0..3 {
        ink(c,n,[255,237,192],[147,196,226]);
        c.set_global_alpha(0.24+band as f64*0.19);
        c.begin_path();
        for j in 0..24 {
            let k=(band*24+j) as f64;
            let f=(k*0.618+t/TAU*(if j%3==0{2.}else{1.})).fract();
            let x=1620.-f*if near{700.}else{491.};
            let y=dune_height(x,t,near)-(f*PI).sin()*((k*3.82).cos()+1.3)*16.;
            let s=(f*PI).sin();
            slash(c,x,y,(2.+(k*1.72).sin().abs().powi(8)*33.)*s,1.9*s);
        }
        c.fill();
    }
}

fn reflection(c:&mut dyn RenderContext,t:f64,n:f64,opacity:f64,print:bool){
    ink(c,n,[255,250,201],[202,251,255]);
    for band in 0..3 {
        c.set_global_alpha((0.42+band as f64*0.27)*opacity);
        c.begin_path();
        for j in 0..32 {
            let k=(band*32+j) as f64;
            let f=(k*0.618034).fract();
            let z=0.5+0.5*(t*(3.+(j%4) as f64)+18.3*k).sin();
            let x=1150.+(47.+f*89.)*(3.74*k).cos()+11.*(t*2.+k).sin();
            let y=551.+f*172.+2.5*(4.*t+1.1*k).sin();
            slash(c,x,y,z*(12.+f*29.),z*(if print{5.}else{2.9}));
            if j%7==0 {
                let d=z.powi(3)*(8.+11.*f);
                c.move_to(x,y-d);
                c.quadratic_curve_to(x+0.6,y-0.8,x+d*0.64,y);
                c.quadratic_curve_to(x+0.6,y+0.8,x,y+d);
                c.quadratic_curve_to(x-0.6,y+0.8,x-d*0.64,y);
                c.quadratic_curve_to(x-0.6,y-0.8,x,y-d);
                c.close_path();
            }
        }
        c.fill();
    }
}

// A low stream of sand crosses the shelf. It vanishes at both
// endpoints before recycling, so the loop never jumps.
fn sand(c:&mut dyn RenderContext,t:f64,n:f64,print:bool){
    ink(c,n,[255,228,147],[158,181,226]);
    for k in 0..4 {
        let age=(t/TAU+k as f64*0.25).fract();
        let lift=(PI*age).sin();
        let x=1690.-1840.*age;
        let y=923.-68.*lift+16.*(k as f64*3.44+age*7.).sin();
        c.set_global_alpha(lift*(if print{0.52}else{0.38}));
        c.begin_path();
        c.move_to(x-171.,y-7.);
        c.bezier_curve_to(x-64.,y+18.,x+58.,y-14.,x+230.,y+8.);
        c.bezier_curve_to(x+76.,y-19.,x-65.,y+14.,x-171.,y-7.);
        c.close_path();
        for j in 0..21 {
            let f=j as f64;
            let x0=x+138.*(f*3.82+age*3.).sin();
            let y0=y-24.*(t*2.+f*1.72).cos().powi(4)+6.*f.cos();
            slash(c,x0,y0,(1.8+7.*(f*11.).cos().powi(12))*lift,1.3);
        }
        c.fill();
    }
}

fn smoke(c:&mut dyn RenderContext,t:f64,n:f64,opacity:f64,print:bool){
    let (x,y)=if print{(737.,160.)}else{(693.,154.)};
    // Two eyelids close together in a short irregular beat.
    let blink=(1.-(t-2.51).abs()/0.115).clamp(0.,1.);
    if blink>0. {
        let (ex,ey,gap)=if print{(638.,107.,32.)}else{(593.,90.,29.)};
        ink(c,n,if print{[39,19,17]}else{[3,5,7]},[9,11,26]);
        c.set_global_alpha(opacity);
        for mx in [ex,ex+gap] {
            for sign in [-1.,1.] {
                let edge=ey+sign*(1.-blink*1.42)*10.;
                c.begin_path();
                c.move_to(mx-11.,ey+sign*11.);
                c.line_to(mx+11.,ey+sign*11.);
                c.line_to(mx+11.,edge);
                c.quadratic_curve_to(mx,edge-sign*2.,mx-11.,edge);
                c.close_path();
                c.fill();
            }
        }
    }
    ink(c,n,[255,238,200],[148,205,222]);
    for i in 0..9 {
        let at=|s:f64|{
            let wave=(s*9.4-2.*t).sin();
            let side=(s*6.5-t).sin();
            (x+s*(44.*wave+13.*side-18.),y-151.*s,1.3+s*(7.+wave*3.3))
        };
        let f=i as f64/9.;
        c.set_global_alpha((1.-f)*opacity*if print{0.81}else{0.62});
        c.begin_path();
        let (x0,y0,r0)=at(f);
        let (x1,y1,r1)=at(f+1./9.);
        let (xm,ym,rm)=at(f+1./18.);
        c.move_to(x0-r0,y0);
        c.quadratic_curve_to(xm-rm,ym,x1-r1,y1);
        c.line_to(x1+r1,y1);
        c.quadratic_curve_to(xm+rm,ym,x0+r0,y0);
        c.close_path();
        c.fill();
    }
}
pub(super) fn draw(c:&mut dyn RenderContext,id:&str,pose:Pose,print:bool,alpha:f64){
    let t=pose.ms*TAU/6000.;
    let n=pose.night;
    match id{
        "wind"=>dunes(c,t,n,false,print),
        "drift"=>{dunes(c,t,n,true,print);sand(c,t,n,print);}
        "flicker"=>reflection(c,t,n,alpha,print),
        "curl"=>smoke(c,t,n,alpha,print),
        _=>panic!("unknown brush {id}"),
    }
}
