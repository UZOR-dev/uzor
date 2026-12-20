//! Procedural dusk landscape and lacquered app marks, drawn on the Uzor surface.
use super::{Draw,HQ};
use uzor::Rect;

pub fn wash(d:&mut Draw<'_>, r:Rect, radius:f64, top:&str, bottom:&str){
    d.c.begin_path();
    d.c.rounded_rect(r.x,r.y,r.width,r.height,radius);
    d.c.fill_linear_gradient(&[(0.,top),(1.,bottom)],r.x,r.y,r.right(),r.bottom());
}
fn noise(seed:&mut u32)->f64{
    *seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);
    f64::from(*seed)/f64::from(u32::MAX)
}

pub fn landscape(d:&mut Draw<'_>,w:f64,h:f64){
    let mut seed=76;
    let horizon=h*0.68;
    let sun=if w<h{w*0.62}else{w*0.88};
    let size=w.min(h);
    d.c.begin_path();d.c.rect(0.,0.,w,h);
    d.c.fill_linear_gradient(&[(0.,"#101435"),(0.25,"#3d3f83"),(0.48,"#c26998"),
        (0.63,"#ffa375"),(0.68,"#ffd09b"),(0.69,"#f99e86"),(0.84,"#63548b"),(1.,"#11193e")],0.,0.,0.,h);
    d.c.begin_path();d.c.rect(0.,0.,w,horizon);
    d.c.fill_radial_gradient(sun,h*0.48,size*0.58,&[(0.,"#ffc681"),(0.5,"#fa896b55"),(1.,"#fb806000")],0.,0.,w,horizon);
    for _ in 0..180 {
        let x=noise(&mut seed)*w;
        let y=noise(&mut seed)*h*0.42;
        let r=noise(&mut seed).powi(5)*1.12+0.32;
        d.dot(if r>1. {"#fff5cf"}else{"#e6d9fc91"},x,y,r);
        if r>1.3{d.rect("#fff7db88",x-3.5,y-0.4,7.,0.8,0.);d.rect("#fff7db88",x-0.4,y-4.,0.8,8.,0.);}
    }
    let radius=size*0.085;
    d.c.begin_path();d.c.arc(sun,h*0.485,radius,0.,std::f64::consts::TAU);
    d.c.fill_linear_gradient(&[(0.,"#ffffd8"),(1.,"#ffd49e")],0.,h*0.485-radius,0.,h*0.485+radius);
    for i in 0..36 {
        let y=h*(0.37+noise(&mut seed)*0.28);
        let x=noise(&mut seed)*w;
        let len=w*(0.025+noise(&mut seed)*0.22);
        d.path(if i%2==0{"#ffdfb232"}else{"#ffb6a630"},&[(x-len,y),(x,y-2.),(x+len*0.14,y+1.),(x-len*0.55,y+1.6)],0.);
    }
    // Long ridges recede into the light above the waterline.
    for (i,color) in ["#bd6683","#934e78","#634373","#423365","#272957"].iter().enumerate(){
        let mut peaks=vec![(0.,horizon+1.)];
        for n in 0..=240{
            let u=n as f64/240.;
            let a=u*9.+i as f64*1.83;
            let f=0.105*(a.sin()+0.4*(2.5*a).cos()+0.13*(7.3*a).sin());
            let valley=(u-sun/w).abs();
            let y=0.576+i as f64*0.033+f*0.43+noise(&mut seed)*0.004-valley*0.24;
            peaks.push((u*w,h*y.min(0.68)));
        }
        peaks.push((w,horizon+1.));
        d.path(color,&peaks,0.);
    }
    for _ in 0..94 {
        let x=noise(&mut seed)*w;
        let y=horizon+noise(&mut seed)*h*0.24;
        d.rect("#4a36691d",x,y,size*noise(&mut seed)*0.135,0.8,0.);
    }
    for _ in 0..285{
        let t=noise(&mut seed);
        let y=horizon+t*h*0.32;
        let shift=(noise(&mut seed)-0.5)*size*(0.18+t*0.56);
        let color=if shift.abs()<size*0.066{"#ffd8a687"}else{"#ecb7d347"};
        d.rect(color,sun+shift,y,size*(0.006+noise(&mut seed)*0.05),0.7+t,0.4);
    }
    for mirror in [false,true]{
        let length=if mirror{0.37}else{0.54};
        let mut bank=vec![(if mirror{w}else{0.},h)];
        for i in 0..=90{
            let u=i as f64/90.;
            let x=w*if mirror{1.-u*length}else{u*length};
            let y=h*(0.678+0.325*u+0.018*(u*11.).sin());
            bank.push((x,y));
            let tall=(0.045+noise(&mut seed)*0.195)*size*(1.-u).powf(1.3);
            // Branch fans overlap the shoreline so there is no seam against the water.
            let mut pine=vec![(x,y-tall)];
            for side in [1.,-1.] {
                for j in 1..=16 {
                    let k=if side>0.{j}else{17-j};
                    let t=k as f64/16.;
                    let drift=tall*(0.037+0.105*t)*if k%2==0{1.}else{0.51};
                    pine.push((x+side*drift*(0.72+0.28*noise(&mut seed)),y+tall*(t*1.04-1.)+1.));
                }
            }
            d.path("#101632",&pine,0.);
        }
        bank.push((if mirror{w*(1.-length)}else{w*length},h));
        d.path("#101632",&bank,0.);
    }
    // Two distant birds over the ridge.
    for (x,y,r) in [(0.235*w,0.406*h,size*0.017),(0.282*w,0.392*h,size*0.011)] {
        d.path("#342744b5",&[(x-r,y-r*0.18),(x-r*0.37,y-r*0.21),(x,y+r*0.15),
            (x+r*0.45,y-r*0.36),(x+r,y-r*0.43)],1.5);
    }
}

pub fn icon(d:&mut Draw<'_>,k:usize,x:f64,y:f64,s:f64){
    let (a,b)=[("#55e6d3","#046888"),("#c0abff","#5a34c3"),("#ffae6b","#d33a56"),
        ("#6585b9","#172238"),("#7cd6ff","#244acc"),("#fed775","#db7214"),("#a8b8d4","#485376"),("#203e63","#0a192e")][k];
    d.rect("#090c2744",x,y+3.,s,s,s*0.28);
    wash(d,Rect::new(x,y,s,s),s*0.28,a,b);
    d.c.save();d.c.translate(x,y);d.c.scale(s/48.,s/48.);
    d.c.set_stroke_color("#ffffff69");d.c.set_stroke_width(1.);
    d.c.stroke_rounded_rect(0.7,0.7,46.6,46.6,13.);
    let white="#ffffff";
    match k {
        0=>{
            d.path("#d1fcf8",&[(10.,33.),(18.,23.),(26.,27.),(37.,13.)],2.7);
            for (u,v) in [(10.,33.),(18.,23.),(26.,27.),(37.,13.)]{d.dot(white,u,v,3.2);}
            d.dot("#ffe084",18.,12.,3.2);
        }
        1=>{
            d.rect(white,10.,11.,28.,6.,2.);
            d.rect("#ded3ff",10.,20.,10.,17.,2.);
            d.rect(white,23.,20.,15.,17.,2.);
        }
        2=>{
            d.rect(white,9.,12.,30.,24.,4.);
            d.rect("#dc4b50",12.,15.,24.,18.,2.);
            d.path(white,&[(21.,18.),(30.,24.),(21.,30.)],0.);
            for j in 0..4{d.rect(white,12.+j as f64*7.,9.,3.,5.,1.);}
        }
        3=>{
            d.path(white,&[(12.,15.),(21.,24.),(12.,33.)],3.);
            d.rect("#76f9d1",24.,30.,13.,3.,1.);
            d.dot("#ffda99",34.,14.,3.);
        }
        4=>{
            d.c.set_stroke_width(2.2);d.c.set_stroke_color(white);
            d.c.begin_path();d.c.arc(24.,24.,14.,0.,std::f64::consts::TAU);d.c.stroke();
            d.path(white,&[(24.,10.),(19.,16.),(17.5,23.),(19.,31.),(24.,38.),
                (29.,31.),(30.5,23.),(29.,16.),(24.,10.)],1.7);
            for v in [19.,29.]{d.path(white,&[(11.,v),(37.,v)],1.8);}
            d.dot("#a9fcfc",35.,12.,4.);
        }
        5=>{
            d.rect("#f9e3b2",10.,12.,13.,8.,3.);d.rect(white,9.,16.,30.,20.,4.);
            d.rect("#fbb551",14.,22.,19.,2.,1.);d.rect("#fbb551",14.,27.,12.,2.,1.);
        }
        HQ=>{
            for (u,v,c) in [(9.,9.,"#61e3dc"),(25.,9.,"#f7cb8d"),(9.,25.,"#a4a6ff"),(25.,25.,"#8ac9ff")]{
                d.rect(c,u,v,14.,14.,4.);
            }
            d.dot("#20324d",24.,24.,6.);
            d.dot(white,24.,24.,3.);
        }
        _=>{
            for (u,v) in [(18.,14.),(30.,24.),(22.,34.)]{
                d.rect(white,10.,v-1.,28.,2.,1.);d.dot("#434f76",u,v,5.);d.dot(white,u,v,3.5);
            }
        }
    }
    d.c.restore();
}
