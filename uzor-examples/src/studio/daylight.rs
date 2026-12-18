//! Miniatures for two-bar cuts. All dimensions below are local to the diorama.
//! Nothing integrates from the previous frame: the same edit can be scrubbed,
//! nested in another feed, or rendered directly from the transport.
use super::*;

const O:V=V(0.,0.,0.);
const PI:f32=std::f32::consts::PI;
const INK:Color=[16,15,34];
const BLU:Color=[39,69,137];
const JADE:Color=[37,149,113];
const MOSS:Color=[99,139,65];
const LEAF:Color=[177,211,85];
const TEA:Color=[132,69,43];
const BRICK:Color=[157,46,57];
const SHELL:Color=[249,202,146];
const BONE:Color=[252,237,196];
const PEARL:Color=[233,239,250];
const BRASS:Color=[234,172,78];
const HONEY:Color=[255,181,54];
const VERM:Color=[234,45,43];
const CHERRY:Color=[213,31,82];
const BLUSH:Color=[253,164,188];
const ORCHID:Color=[202,89,217];
const PURPLE:Color=[87,48,143];
const LILAC:Color=[163,150,236];
const OCEAN:Color=[24,91,117];
const MINT:Color=[101,244,197];
const SKY:Color=[89,188,245];

fn ease(x:f32)->f32{let v=x.clamp(0.,1.);v*v*(3.-2.*v)}
fn at(t:Motion,a:f32,b:f32)->f32{ease((t.u-a)/(b-a))}
fn wheel(x:f32)->V{X*x.cos()+Y*x.sin()}
fn flat(x:f32)->V{X*x.cos()+Z*x.sin()}
fn orbit(i:usize,n:usize)->f32{TAU*i as f32/n as f32}
fn seed(i:usize)->f32{noise(i as u32+169)}
fn tint(a:Color,b:Color,x:f32)->Color{
    std::array::from_fn(|i|(a[i] as f32*(1.-x)+b[i] as f32*x) as u8)
}
fn shot(w:&mut Art,t:Motion,sky:Color,eye:V,aim:V,lens:f32){
    let u=t.turn*0.29;
    let a=eye-aim;
    let cam=aim+V(a.0*u.cos()+a.2*u.sin(),a.1,a.2*u.cos()-a.0*u.sin());
    w.camera(cam,aim,lens);
    w.room(sky);
}
fn floor(w:&mut Art,y:f32,c:Color,m:u8){
    // Split the deck so a near-plane crossing only clips the nearest tile
    // on software renderers without homogeneous triangle clipping.
    for x in -2..=2 {for z in -2..=1 {
        w.block(V(3.2*x as f32,y-0.08,2.4*z as f32),V(1.6,0.08,1.2),c,m);
    }}
}
fn bar(w:&mut Art,a:V,b:V,width:f32,depth:f32,col:Color,m:u8){
    let axis=(b-a).unit();
    if axis==O{return;}
    let v=axis.cross(if axis.2.abs()<0.94{Z}else{Y}).unit();
    w.add(Kind::Box,(a+b)*0.5,v*width,(b-a)*0.5,v.cross(axis)*depth,col,m);
}
fn gem(w:&mut Art,p:V,q:V,r:f32,h:f32,c:Color,m:u8){
    let axis=(q-p).unit();
    if axis==O{return;}
    let v=axis.cross(if axis.2.abs()<0.94{Z}else{Y}).unit();
    w.add(Kind::Sphere,(p+q)*0.5,v*r,(q-p)*0.5,v.cross(axis)*h,c,m);
}
fn arc(w:&mut Art,p:V,x:V,y:V,start:f32,end:f32,r:f32,c:Color,m:u8,n:usize){
    let point=|i:usize|{
        let a=start+(end-start)*i as f32/n as f32;
        p+x*a.cos()+y*a.sin()
    };
    for i in 0..n {w.rod(point(i),point(i+1),r,c,m);}
}
fn loop_xy(w:&mut Art,p:V,r:f32,h:f32,c:Color,m:u8){
    arc(w,p,X*r,Y*r,0.,TAU,h,c,m,24)
}
fn star(w:&mut Art,p:V,s:f32,c:Color){
    for v in [X,Y] {gem(w,p-v*s,p+v*s,0.073*s,0.073*s,c,4);}
    w.ball(p,s*0.16,c,4);
}
fn stars(w:&mut Art,t:Motion,n:usize,z:f32,c:Color){
    for i in 0..n {
        let p=V((seed(i)-0.5)*16.,(seed(i+50)-0.5)*10.,z+seed(i+77));
        let r=0.012+seed(i+41)*0.021+0.007*(i as f32+t.beat*3.).cos();
        if i%13==0 {star(w,p,4.*r,c);} else {w.ball(p,r,c,4);}
    }
}
fn skyline(w:&mut Art,_t:Motion,z:f32,base:f32,shift:f32,c:Color,light:Color){
    for j in 0..16 {
        let x=(j as f32*0.89+shift).rem_euclid(14.24)-7.12;
        let y=base+2.*seed(j+21);
        let q=V(x,y,z+seed(j+100)*0.3);
        w.block(q-Y*2.,V(0.38,2.,0.28),tint(c,INK,seed(j)*0.42),2);
        for i in 0..3 {
            if seed(i+17*j)>0.25 {w.block(q+V(0.,-0.18-0.27*i as f32,0.29),V(0.23,0.042,0.02),light,4);}
        }
    }
}
fn sprig(w:&mut Art,root:V,axis:V,r:f32,c:Color){
    gem(w,root,root+axis,r,r*0.32,c,8);
    w.rod(root,root+axis*0.91,r*0.055,LEAF,2);
}
fn flame(w:&mut Art,p:V,t:Motion,i:usize){
    let a=(t.beat*4.3+i as f32).sin();
    w.rod(p-Y*0.4,p,0.081,BONE,8);
    w.rod(p,p+Y*0.078,0.014,INK,6);
    gem(w,p+Y*0.04,p+V(0.041*a,0.31+0.06*a,0.),0.071,0.053,HONEY,4);
    w.ball(p+V(0.,0.11,0.04),0.048,PEARL,4);
}
fn pin(w:&mut Art,p:V,c:Color,angle:f32,r:f32){
    w.rod(p-Z*r*0.28,p,r*1.14,BRASS,9);
    w.rod(p,p+Z*r*0.28,r,c,2);
    w.rod(p+Z*r*0.30,p+Z*r*0.30+wheel(angle)*r*0.8,r*0.083,BONE,4);
}

// S002. Four successive cuts follow the radish from soil to enamel.
fn harvest(w:&mut Art,t:Motion){
    let pull=at(t,0.16,0.51);
    let serve=at(t,0.54,0.88);
    let board=t.u>0.53;
    let p=V(0.07*(t.beat*6.).sin()*(1.-pull),-0.50+1.12*pull-0.63*serve,0.20);
    let k=(4.*t.u).floor().min(3.);
    shot(w,t,if board{SHELL}else{[153,196,160]},V(-1.6+0.81*k,1.3+0.74*k,6.1-0.85*k),
        p.mix(O,0.48),1.27+0.11*k);
    floor(w,-0.74,if board{[178,108,62]}else{[82,48,29]},if board{7}else{0});
    if board{
        w.block(V(-0.2,-0.63,0.),V(1.71,0.12,1.13),[217,144,72],7);
        w.ellipsoid(V(1.74,-0.45,-0.66),V(0.81,0.51,0.81),BONE,8);
        w.ring(V(1.74,-0.09,-0.66),Y,0.59,0.041,BLU,8);
        for i in 0..4 {w.ball(V(1.46+i as f32*0.16,-0.02,-0.64+seed(i)*0.27),0.21,CHERRY,8);}
    } else {
        for i in 0..72 {
            let dirt=flat(orbit(i,72))*(0.36+1.79*seed(i+11))-Y*0.75;
            w.ellipsoid(dirt,V(0.061,0.039,0.096)*(0.64+seed(i)),[TEA,[67,34,17],[118,71,42]][i%3],0);
        }
        for j in 0..12 {
            let a=orbit(j,12);
            let q=flat(a)*1.61-Y*0.58;
            w.ball(q,0.23,BRICK,8);
            for s in [-1.,1.] {sprig(w,q,V(s*0.36,0.57,seed(j)-0.46),0.19,MOSS);}
        }
        let basket=V(1.48,-0.41,-0.49);
        for j in 0..6 {w.rod(basket+Y*(j as f32*0.091),basket+Y*(j as f32*0.091+0.08),0.53,if j%2==0{TEA}else{BRASS},7);}
        w.ball(basket+Y*0.84,0.32,HONEY,11);
        w.ellipsoid(basket+V(-0.22,0.81,0.21),V(0.21,0.067,0.12),VERM,8);
        w.ball(basket+V(-0.15,0.89,0.277),0.046,INK,8);
    }
    let up=wheel(1.58-0.86*serve+0.1*t.hits[3]);
    gem(w,p-up*0.42,p+up*0.36,0.37,0.37,CHERRY,8);
    gem(w,p-up*0.65,p-up*0.19,0.16,0.15,BONE,8);
    for j in 0..5 {sprig(w,p+up*0.24,wheel(1.1-0.86*serve+0.27*j as f32)*(0.88+0.21*seed(j)),0.16,[JADE,MOSS,LEAF][j%3]);}
    for i in 0..41 {
        let a=seed(i)*TAU;
        let h=(pull*1.7-seed(i+18)*0.59).clamp(0.,1.);
        if h<1. {w.ball(flat(a)*(0.34+h)+Y*(-0.72+3.1*h*(1.-h)),0.045+seed(i)*0.039,TEA,0);}
    }
    w.control("Radish stem",p+up*0.35,0.46,3);
}

// S003. The stitch line remains continuous across the waterline.
fn moonmoth(w:&mut Art,t:Motion){
    let lift=at(t,0.17,0.91);
    let p=V(0.39*(t.u-0.5),-0.61+1.12*lift,0.);
    shot(w,t,[17,60,74],V(-1.74+3.17*t.u,1.45-1.07*lift,5.51),p-Y*0.18,1.57);
    floor(w,-0.96,[30,104,121],10);
    for i in 0..4 {
        let r=0.36+0.43*i as f32+0.26*t.u;
        arc(w,V(0.,-0.94,0.),X*r,Z*r,0.,TAU,0.013,[84,150,138],1,21);
    }
    stars(w,t,26,-2.62,[242,215,119]);
    let flap=0.16+0.55*(t.beat*PI).cos()+0.23*t.gain[3];
    for f in [-1.,1.]{
        let side=X*(f*flap.cos())+Z*flap.sin();
        for (dy,len,c) in [(0.89,1.73,MINT),(-0.58,1.13,[98,139,232])] {
            let a=p+Y*dy*0.10;
            let q=a+side*len+Y*dy;
            let minor=(Y*len-side*dy).unit();
            w.add(Kind::Sphere,(a+q)*0.5,minor*0.47,(q-a)*0.52,minor.cross((q-a).unit())*0.069,c,10);
            arc(w,(a+q)*0.5,(q-a)*0.54,minor*0.46,0.,TAU,0.021,BRASS,9,16);
            for i in 1..6 {
                let u=orbit(i,12);
                let b=(a+q)*0.5+(q-a)*(0.45*u.cos())+minor*(0.44*u.sin());
                w.rod(a+Z*0.058,b+Z*0.064,0.014,PEARL,1);
                w.ball(b+Z*0.071,0.036+0.031*t.hits[3],HONEY,4);
            }
            gem(w,a+Z*0.1,(a+q)*0.5+Z*0.14,0.087,0.044,BLU,10);
        }
        w.rod(p+Y*0.27,p+Y*0.62+X*(0.21*f),0.021,BRASS,9);
    }
    w.ellipsoid(p,V(0.115,0.47,0.12),BRASS,9);
    star(w,p+Z*0.17,0.25,BONE);
    w.control("Wing aperture",p,0.55,3);
}

fn drawer(w:&mut Art,t:Motion){
    let reveal=at(t,0.34,0.85);
    shot(w,t,[19,46,32],V(-3.3+3.4*reveal,1.05+4.4*reveal,4.35-1.55*reveal),X*(-0.74+0.74*reveal),1.46);
    floor(w,-0.65,[43,64,39],7);
    w.block(V(0.,-0.35,0.),V(2.96,0.14,1.28),TEA,7);
    for z in [-1.22,1.22] {w.block(Z*z-Y*0.18,V(2.99,0.23,0.09),[151,91,43],7);}
    for i in 0..5 {w.block(V(i as f32*1.45-2.9,-0.15,0.),V(0.068,0.27,1.22),TEA,7);}
    for i in 0..78 {w.ball(V(seed(i)*5.51-2.75,-0.175,seed(i+44)*2.-1.),0.09+0.13*seed(i+90),[MOSS,[72,98,42],JADE][i%3],11);}
    let drop=|x:f32,start:f32|V(x,2.7*(1.-at(t,start,start+0.16)),0.);
    let p=drop(-2.16,0.01)+Y*0.42;
    w.ball(p,0.50,[205,137,81],8);
    let mut q=p+Z*0.52;
    for i in 1..36 {
        let a=i as f32*0.34;
        let b=p+wheel(a)*(0.037*a)+Z*(0.53-0.0012*a*a);
        w.rod(q,b,0.043,BONE,8);q=b;
    }
    for i in 0..5 {let b=drop(-0.71,0.19)+X*(i as f32*0.15-0.3);w.rod(b+Z*0.74,b-Z*0.7,0.104,TEA,7);}
    let p=drop(0.72,0.35)+Y*0.17;
    w.ring(p,Y,0.41,0.13,BRASS,9);
    let f=X*2.15+Y*(0.37-0.13*(TAU*t.beat).cos()*at(t,0.59,0.68));
    w.ellipsoid(f,V(0.52,0.39,0.45),[93,146,64],8);
    for s in [-1.,1.] {
        let e=f+V(s*0.24,0.34,0.17);
        w.ball(e,0.19,LEAF,8);w.ball(e+Z*0.13,0.103,INK,8);
        gem(w,f+X*(s*0.38),f+V(s*0.56,-0.30,0.53),0.14,0.14,MOSS,8);
    }
    if t.u<0.49 {w.control("Bark well",V(-0.71,0.16,0.37),0.49,0);}
    else {w.control("Brass washer",p,0.54,0);}
}

fn pineglass(w:&mut Art,t:Motion){
    let clear=at(t,0.02,0.94);
    shot(w,t,[162,199,177],V(0.,0.26,4.56+0.11*clear),O,1.19);
    floor(w,-1.47,[85,119,76],11);
    for row in 0..5 {
        let depth=row as f32;
        for i in 0..7 {
            if row==0 && (i==2 || i==3) {continue;}
            let x=(i as f32-3.)*(1.16+0.26*depth)+seed(i+13*row)-0.5;
            let p=V(x,-1.49,-1.-depth*(0.41+1.32*clear));
            let ink=tint([24,80,61],[185,212,190],depth*0.21);
            let h=1.98+1.6*seed(i+9*row)+0.16*depth;
            w.rod(p,p+Y*h,0.082,TEA,7);
            for j in 0..4 {
                let r=0.5-0.11*j as f32;
                let top=p+Y*(h*(0.57+j as f32*0.165));
                let bough=tint(ink,[191,219,129],0.058*j as f32);
                w.ellipsoid(top-Y*(h*0.076),V(r*0.89,h*0.17,r*0.79),bough,11);
                if row<2 && j<3 {
                    for side in [-1.,1.] {
                        let tip=top+V(side*r*1.29,-r*0.87,0.1);
                        gem(w,top+Y*(0.3*r),tip,r*0.27,r*0.33,bough,11);
                    }
                }
            }
        }
    }
    for s in [-1.,1.] {
        w.block(X*(s*2.32)+Z*1.06,V(0.12,3.,0.12),TEA,7);
        w.block(Y*(s*1.39)+Z*1.06,V(3.,0.14,0.14),TEA,7);
    }
    for i in 0..31 {
        let p=V(seed(i)*4.55-2.27,seed(i+81)*2.6-1.36-0.04*t.u,1.02);
        let r=(0.032+0.026*seed(i+53))*(1.-0.84*clear);
        w.ellipsoid(p,V(r,r*1.73,r),MINT,10);
    }
    let sun=V(0.74+0.42*clear,0.48+0.16*clear,0.98);
    star(w,sun,0.073+0.039*t.gain[4],LAMP);
    w.control("Condensation",sun,0.36,4);
}

// Carved profile with a single brow, high cheek and inlaid eyelid. The
// silhouette reads against a bright window before the details resolve.
fn cameo(w:&mut Art,p:V,s:f32,f:f32,c:Color,hair:Color,blink:f32){
    let q=|x:f32,y:f32,z:f32|p+V(f*x,y,z)*s;
    gem(w,q(-0.13,-1.,-0.12),q(-0.06,0.08,0.),0.26*s,0.25*s,c,8);
    w.ellipsoid(p,V(0.52,0.67,0.41)*s,c,8);
    gem(w,q(-0.24,-0.24,0.03),q(0.37,-0.59,0.01),0.24*s,0.26*s,c,8);
    gem(w,q(0.416,0.137,0.073),q(0.565,-0.111,0.098),0.065*s,0.069*s,c,8);
    gem(w,q(0.173,-0.31,0.063),q(0.407,-0.477,0.059),0.109*s,0.152*s,c,8);
    w.ellipsoid(q(-0.176,-0.081,0.408),V(0.088,0.13,0.054)*s,tint(c,BRICK,0.15),8);
    gem(w,q(0.28,-0.29,0.21),q(0.493,-0.302,0.093),0.048*s,0.044*s,CHERRY,8);
    let eye=q(0.29,0.067,0.346);
    gem(w,eye-X*(0.155*s*f),eye+V(0.117*f,0.035,-0.065)*s,0.014*s,0.019*s,INK,2);
    if blink<0.94 {
        let v=1.-blink;
        gem(w,eye-X*(0.109*s*f),eye+V(0.113*f,0.017,-0.064)*s,0.065*v*s,0.036*s,BONE,8);
        w.ellipsoid(eye+Z*(0.024*s),V(0.041,0.062*v,0.042)*s,INK,8);
        w.ball(eye+V(0.014,0.019*v,0.066)*s,0.011*s,PEARL,8);
    }
    gem(w,q(0.139,0.099,0.399),q(0.36,0.117,0.303),0.014*s,0.022*s,INK,6);
    gem(w,q(0.135,0.105,0.397),q(0.069,0.154,0.391),0.016*s,0.016*s,INK,6);
    bar(w,q(0.083,0.245,0.36),q(0.385,0.197,0.25),0.025*s,0.023*s,hair,2);
    w.ellipsoid(q(-0.22,0.14,-0.066),V(0.54,0.65,0.515)*s,hair,11);
    gem(w,q(-0.52,-0.04,0.28),q(0.35,0.52,0.11),0.26*s,0.23*s,hair,11);
    for j in 0..4 {
        let v=j as f32*0.058;
        gem(w,q(-0.65,0.18-v,0.271+v),q(0.08,0.635-v,0.281+v),0.018*s,0.014*s,tint(hair,BRASS,0.39),9);
    }
    w.ball(q(-0.23,-0.16,0.445),0.038*s,BRASS,9);
    gem(w,q(-0.23,-0.20,0.448),q(-0.23,-0.45,0.469),0.052*s,0.032*s,BRASS,9);
}

fn shoreline(w:&mut Art,t:Motion){
    let gust=at(t,0.22,0.71);
    let turn=at(t,0.52,0.59);
    shot(w,t,[131,163,210],V(2.-turn*1.78,0.41,6.-turn*2.39),V(0.29,0.1,0.11),1.37);
    floor(w,-1.23,[38,71,114],10);
    for i in 0..13 {let p=V(i as f32-6.,-1.,-2.-seed(i));w.ellipsoid(p,V(1.62,1.+seed(i),0.48),[40,50,78],11);}
    let p=V(-0.51,0.40,0.22);
    w.ellipsoid(V(-0.67,-1.,0.),V(1.01,0.92,0.79),[47,60,106],11);
    cameo(w,p,0.96,1.,[233,185,172],INK,at(t,0.51,0.547)-at(t,0.55,0.59));
    for i in 0..4 {w.ellipsoid(V(-0.6,-0.18-i as f32*0.086,0.20),V(0.73,0.15,0.61),PEARL,11);}
    let mut q=V(-0.89,-0.39,0.42);
    for i in 0..19 {
        let k=i as f32/18.;
        let r=V(-1.-2.23*k, -0.31-0.49*k+0.38*(k*8.-t.beat*1.2).sin()*gust,0.55+k*0.24);
        bar(w,q,r,0.118,0.053,PEARL,11);q=r;
    }
    for i in 0..54 {
        let h=(seed(i+80)*5.+1.42-0.63*t.beat).rem_euclid(5.)-2.5;
        w.ball(V(seed(i)*8.-4.-0.24*t.u,h,seed(i+210)*2.12-0.96),0.009+0.029*seed(i+3),PEARL,4);
    }
    let exhale=at(t,0.63,0.94);
    for j in 0..3 {
        let v=j as f32-1.;
        let mut a=p+V(0.483,-0.287,0.157);
        for i in 1..=12 {
            let k=i as f32*exhale/12.;
            if k<=0. {break;}
            let b=p+V(0.483+k*(1.34+0.1*v),-0.287+k*(0.57*k+0.17*v+0.09*(8.*k-6.*t.u).sin()),0.157+0.06*k*v);
            w.rod(a,b,(0.011+k*0.013)*exhale,tint(PEARL,[131,163,210],k),10);
            a=b;
        }
    }
    w.control("Scarf knot",p-Y*0.67+Z*0.48,0.42,4);
}

fn roof(w:&mut Art,t:Motion){
    let down=at(t,0.21,0.9);
    shot(w,t,SKY,V(1.45-2.91*down,3.8-down*2.,6.4-1.71*down),V(-0.17,0.76-down*0.73,down*0.78),1.07);
    floor(w,-1.5,[188,168,96],7);
    skyline(w,t,-4.,-0.87,0.,[86,139,112],BONE);
    let hub=V(-1.73,1.00,-1.7);
    w.rod(hub-Y*2.52,hub,0.091,PEARL,2);
    for i in 0..3 {
        let a=orbit(i,3)+at(t,0.13,1.)*7.9;
        let v=wheel(a);
        gem(w,hub+Z*0.11,hub+v*0.98+Z*0.1,0.118,0.061,PEARL,8);
        bar(w,hub+v*0.88+Z*0.11,hub+v*0.98+Z*0.11,0.044,0.036,VERM,2);
    }
    w.ball(hub+Z*0.18,0.157,BRASS,9);
    let table=V(0.21,-0.74,0.44);
    w.rod(table-Y*0.68,table,0.15,TEA,7);w.rod(table,table+Y*0.13,1.43,[200,110,43],7);
    for i in 0..4 {
        let p=table+flat(orbit(i,4))*0.91+Y*0.17;
        w.rod(p,p+Y*0.052,0.34,BONE,8);
        for j in 0..5 {w.ball(p+flat(orbit(j,5))*0.14+Y*0.12,0.092,[CHERRY,HONEY,JADE][j%3],8);}
        w.rod(p+flat(orbit(i,4)+0.44)*0.48,p+flat(orbit(i,4)-0.44)*0.48,0.018,STEEL,1);
    }
    for i in 0..2 {
        let q=V(1.92-3.98*i as f32,-1.19,-0.98);
        w.block(q,V(0.68,0.28,0.46),BRICK,8);
        for j in 0..10 {
            let a=orbit(j,10);
            sprig(w,q+Y*0.23+flat(a)*0.33,V(0.44*a.cos(),0.38+seed(j+19*i)*0.67,0.42*a.sin()),0.139,[JADE,MOSS,LEAF][j%3]);
        }
    }
    for i in 0..11 {sprig(w,V(1.72,-1.4,-1.12)+flat(i as f32)*0.65,
        V(0.52*(i as f32+t.beat).sin(),1.14+seed(i),seed(i)-0.54),0.22,[JADE,LEAF,MOSS][i%3]);}
    let cup=table+V(0.27,0.21+0.52*at(t,0.74,0.96),0.06);
    for (side,coat,hair) in [(-1.,JADE,TEA),(1.,BRICK,INK)] {
        let p=table+V(0.72*side,1.08+0.048*(t.beat+side).sin(),-1.21);
        let neck=p-Y*0.34;
        w.ellipsoid(neck-Y*0.33,V(0.439,0.53,0.27),coat,11);
        cameo(w,p,0.43,-side,SHELL,hair,0.13);
        let hand=if side>0. {cup+V(0.185,0.24,-0.08)} else {table+V(-0.49,0.33,-0.46)};
        let elbow=table+V(1.05*side,0.35,-0.65);
        gem(w,neck+X*(side*0.18),elbow,0.151,0.133,coat,11);
        gem(w,elbow,hand,0.11,0.099,coat,11);
        w.ball(elbow,0.109,coat,11);
        w.ellipsoid(hand,V(0.09,0.138,0.119),SHELL,8);
    }
    w.rod(cup,cup+Y*0.53,0.169,BLU,8);
    w.rod(cup+Y*0.49,cup+Y*0.52,0.173,HONEY,9);
    if down<0.54 {w.control("Turbine hub",hub,0.49,2);} else {w.control("Toast",cup+Y*0.27,0.33,2);}
}

// Orthographic side silhouette against the skyline. Ankles follow opposite
// crank pins. Shoulder, wrist and saddle stay on the same road plane.
fn cyclist(w:&mut Art,t:Motion,p:V,s:f32,coat:Color,bag:bool){
    let a=t.beat*PI*(if bag&&t.u>0.64{2.}else{1.});
    let q=|x:f32,y:f32,z:f32|p+V(x,y,z)*s;
    for side in [-1.,1.] {
        let c=q(0.91*side,0.,0.);
        loop_xy(w,c,0.61*s,0.054*s,INK,6);
        for i in 0..9 {w.rod(c,c+wheel(orbit(i,9)-a)*(0.58*s),0.012*s,STEEL,1);}
        w.ball(c,0.09*s,BONE,2);
    }
    let seat=q(-0.34,0.73,0.);
    let axle=q(0.,-0.08,0.);
    let bars=q(0.74,0.97,0.);
    for (u,v) in [(q(-0.91,0.,0.),axle),(q(-0.91,0.,0.),seat),(seat,bars),(seat,axle),
        (bars,q(0.91,0.,0.)),(q(0.81,0.65,0.),axle)]{w.rod(u,v,0.044*s,BRASS,9);}
    let shoulder=q(0.19,1.26+0.066*a.sin(),0.);
    gem(w,seat-Y*0.12*s,shoulder+Y*0.14*s,0.24*s,0.24*s,coat,11);
    w.ball(shoulder+V(0.15,0.23,0.)*s,0.23*s,INK,2);
    gem(w,shoulder+V(-0.13,0.34,0.)*s,shoulder+V(0.44,0.26,0.)*s,0.14*s,0.24*s,coat,8);
    for f in [-1.,1.] {
        let shoe=axle+(wheel(-a+if f<0.{PI}else{0.})*0.29+Z*0.13*f)*s;
        if let Some((knee,_))=two_link(seat,shoe,q(1.,0.6,0.),0.68*s,0.69*s) {
            w.rod(seat,knee,0.116*s,INK,11);w.rod(knee,shoe,0.093*s,INK,11);
            w.ellipsoid(shoe,V(0.19,0.084,0.093)*s,BONE,2);
        }
        let elbow=shoulder+V(0.22,-0.32,f*0.17)*s;
        w.rod(shoulder,elbow,0.086*s,coat,11);w.rod(elbow,bars+Z*(0.136*s*f),0.067*s,INK,2);
    }
    if bag{
        w.block(q(-0.51,1.29,0.),V(0.36,0.34,0.28)*s,VERM,11);
        w.block(q(-0.51,1.25,0.285),V(0.35,0.053,0.013)*s,BONE,4);
    }
}

fn surf(w:&mut Art,t:Motion){
    let flare=at(t,0.36,0.52)-at(t,0.52,0.66);
    shot(w,t,tint([245,120,87],BRICK,t.u),V(0.42-t.u*0.77,0.36,5.25),V(0.03,0.13,0.),1.16);
    floor(w,-1.43,[29,67,79],10);
    w.ball(V(1.2,0.88,-4.),1.67,[255,146,69],4);
    w.block(V(0.,-1.42,0.),V(8.,0.18,0.74),[64,52,61],7);
    cyclist(w,t,V(0.69,-0.61,0.),0.99,if t.u<0.52{INK}else{BRICK},false);
    let p=V(-1.21,0.39,1.04);
    w.rod(p-Z*0.12,p+V(-0.98,-1.84,-0.1),0.076,STEEL,1);
    let n=V(0.19+t.turn*0.4,0.11,1.).unit();
    w.rod(p-n*0.13,p,0.80,STEEL,1);w.rod(p,p+n*0.03,0.73,[161,157,175],10);
    w.ring(p+n*0.02,n,0.77,0.035,BRASS,9);
    star(w,p+V(0.45,0.44,0.28),0.09+0.51*flare,LAMP);
    for j in 0..10 {
        let q=V(-0.62,-0.77+j as f32*0.115,0.28);
        w.rod(q,q-X*(0.01+2.6*at(t,0.81,0.95)*seed(j)),0.016,if j%3==0{VERM}else{LAMP},4);
    }
    w.control("Rear mirror",p,0.69,3);
}

fn glyph(w:&mut Art,p:V,strips:&[u16],s:f32,c:Color){
    // Three columns per letter, five bits per row-major glyph.
    for (j,&mask) in strips.iter().enumerate(){
        for row in 0..5 {
            for i in 0..3 {
                if mask&(1<<(14-row*3-i))!=0 {
                    w.block(p+V((j*4+i) as f32,-(row as f32),0.)*s,V(0.51,0.51,0.22)*s,c,4);
                }
            }
        }
    }
}

fn letter(w:&mut Art,t:Motion){
    let open=at(t,0.33,0.74);
    shot(w,t,tint([89,58,66],SKY,open),V(0.,2.83-1.65*open,4.24+open),V(0.,-0.16,0.),1.37);
    floor(w,-1.21,[151,83,45],7);
    skyline(w,t,-2.62,-1.94+open*0.69,0.,BLU,[105,137,156]);
    let crease=V(0.,-0.77,0.51);
    w.block(crease-Z*0.60,V(1.31,0.04,0.69),BONE,11);
    let v=V(0.,(open*PI*0.67).sin(),-(open*PI*0.67).cos());
    let n=X.cross(v).unit();
    w.add(Kind::Box,crease+v*0.63,X*1.31,v*0.64,X.cross(v)*0.043,PEARL,11);
    for i in 0..6 {
        let a=crease+v*(0.18+i as f32*0.15)+n*0.06;
        w.rod(a-X*0.95,a+X*(0.3+seed(i)*0.67),0.017,BLU,2);
    }
    let q=crease+Y*(0.12+open*1.)+Z*(0.19+0.71*open);
    w.rod(crease,q,0.039,JADE,2);
    for f in [-1.,1.] {sprig(w,q-Y*0.11,V(0.55*open*f,0.46,0.),0.18,MOSS);}
    glyph(w,V(-0.64,1.03,-0.52),&[0b111101110101101,0b111010010010111,0b111100111001111,0b111100110100111],0.086,BONE);
    w.control("Letter fold",crease+Y*0.12,0.41,2);
}

fn lastbus(w:&mut Art,t:Motion){
    let far=at(t,0.51,0.85);
    shot(w,t,[140,135,102],V(-1.+far,1.06,5.+far*3.),V(-0.53,0.,0.),1.35);
    floor(w,-1.18,[102,109,53],11);
    for i in 0..7 {w.ellipsoid(V(-7.+i as f32*2.,-1.38,-4.7),V(3.21,1.+seed(i),1.45),[96,94,58],11);}
    let p=V(-0.24+10.*far,-0.13,-0.51);
    w.block(p,V(2.61,0.78,0.72),[36,54,65],2);
    for j in 0..7 {
        let v=p+X*(j as f32*0.69-2.07)+Y*0.13+Z*0.74;
        w.block(v,V(0.29,0.34,0.04),if j<3||j==5{LAMP}else{BLU},if j==5{4}else{10});
        w.block(v-Y*0.35,V(0.34,0.024,0.052),BRASS,9);
    }
    for f in [-1.,1.] {w.rod(p+V(f*1.61,-0.77,0.57),p+V(f*1.61,-0.77,0.89),0.31,INK,6);}
    let cue=V(-1.53,0.67,0.71);
    w.rod(cue-Y*2.,cue,0.041,STEEL,1);
    w.rod(cue,cue+Z*0.13,0.26,BRICK,2);
    for i in 0..3 {
        let leave=at(t,0.22+i as f32*0.12,0.40+i as f32*0.12);
        if leave>=1. { continue; }
        let r=V(0.16+0.48*i as f32,0.26-0.25*i as f32+4.1*leave,1.06+i as f32*0.11);
        w.block(r,V(0.68,0.42,0.028),tint(SHELL,PEARL,i as f32*0.46),8);
        for k in 0..7 {w.block(r+V(-0.48+k as f32*0.083,-0.12,0.041),V(0.02,0.13,0.023),INK,6);}
        w.ball(r+V(0.45,0.22,0.02),0.109,BRICK,2);
    }
    for i in 0..51 {
        let q=V(seed(i)*14.-7.,-1.17,seed(i+11)*2.);
        w.rod(q,q+V(0.12,0.23+seed(i)*0.48,0.),0.018,LEAF,2);
    }
    w.control("Last stop",cue,0.38,3);
}

fn folio(w:&mut Art,t:Motion){
    let lift=at(t,0.64,0.94);
    shot(w,t,tint([195,185,121],BONE,lift),V(-1.32+1.94*t.u,4.36-lift*3.16,3.31),
        V(0.68-lift*0.88,-0.38+lift*1.73,-1.34*lift),1.48-0.24*lift);
    floor(w,-0.64,[155,84,38],7);
    w.ball(V(0.42,2.38,-3.39),0.84,[193,140,51],4);
    for i in 0..24 {
        let p=V(seed(i)*7.-3.5,seed(i+11)*2.56,-2.36);
        w.rod(p-Y*3.05-X*0.32,p,0.029,TEA,7);
        sprig(w,p,V(0.4+seed(i),0.87,0.),0.43,[JADE,LEAF,MOSS][i%3]);
    }
    w.block(Y*(-0.52),V(2.18,0.09,1.58),JADE,11);
    for s in [-1.,1.] {w.block(V(1.05*s,-0.39,0.),V(1.01,0.08,1.46),BONE,8);}
    let u=wheel(lift*2.37);
    let n=Z.cross(u);
    let origin=V(0.,-0.25,0.);
    let page=|x:f32,y:f32,h:f32|origin+u*x-Z*y+n*h;
    w.add(Kind::Box,page(1.,0.,0.),u,n*0.027,Z*1.41,PEARL,11);
    let p=page(0.93,-0.33,0.034);
    w.rod(page(0.93,-1.12,0.039),p,0.019,TEA,7);
    for i in 0..7 {
        let a=orbit(i,10)-0.34*PI;
        let v=u*a.sin()-Z*a.cos();
        let q=p+v*(0.83+0.47*a.cos());
        gem(w,p,q,0.192,0.064,if i%2==0{JADE}else{MOSS},8);
        w.rod(p+n*0.067,q+n*0.027,0.012,LEAF,2);
    }
    for i in 0..9 {w.block(V(-1.12,-0.29,i as f32*0.18-0.73),V(0.4+seed(i)*0.27,0.011,0.014),TEA,0);}
    let pin=page(1.81,-1.19,0.06);
    w.ball(pin,0.096,BRASS,9);w.control("Page corner",pin,0.31,2);
}

fn archive(w:&mut Art,t:Motion){
    let cut=if t.u<0.49{0.}else{1.};
    let p=V(0.74,0.48,-0.38);
    let pull=at(t,0.04,0.31);
    let sweep=at(t,0.52,0.97);
    let track=if cut<0.5{at(t,0.,0.49)}else{sweep};
    shot(w,t,[24,30,44],V(-2.01+2.35*cut+0.57*track,1.21-0.18*track,6.1-2.27*cut),
        V(0.04+0.13*track,-0.09,0.24),1.51);
    floor(w,-1.1,[47,26,27],7);
    for i in 0..9 {
        let q=V(-2.11,-1.05+0.43*i as f32,0.17-0.49*i as f32);
        w.block(q,V(1.29,0.13,0.27),TEA,7);w.block(q+Z*0.28,V(1.27,0.022,0.018),BRASS,9);
    }
    w.block(p+V(0.07,0.37,-0.35),V(0.92,1.34,0.12),INK,6);
    w.block(p-Y*0.68,V(1.09,0.14,0.53),BRICK,7);
    w.rod(p-Y*0.551,p-Y*0.50,0.211,BRASS,9);
    w.rod(p-Y*0.52,p-Y*0.402,0.059,BRASS,9);
    w.rod(p-Y*0.424,p-Y*0.367,0.127,BRASS,9);
    flame(w,p,t,1);
    for i in 0..4 {
        let q=V(0.27,-1.+i as f32*0.16,0.71);
        w.block(q,V(0.91,0.093,0.43),[BRICK,INK,TEA,OCEAN][i],11);
        w.block(q+Z*0.04,V(0.86,0.053,0.41),BONE,11);
    }
    // The spine is the hinge. The ribbon leads each turn. The flecks
    // caught in the candlelight are above the pages, behind the lenses.
    let hinge=V(0.24,-0.419,0.712);
    for j in 0..4{
        let phase=at(t,0.027+0.235*j as f32,0.269+0.235*j as f32);
        let theta=phase*PI;
        let along=V(theta.cos(),theta.sin(),0.);
        let normal=V(-theta.sin(),theta.cos(),0.);
        let root=hinge+Y*(0.012+0.005*j as f32);
        let width=0.436;
        let ink=if j%2==0{TEA}else{BRICK};
        w.add(Kind::Box,root+along*width,along*width,normal*0.003,Z*0.403,BONE,11);
        for n in 0..6{
            let z=Z*((n as f32-2.5)*0.103);
            let line=root+along*(width+0.019)+z;
            let h=0.217+0.095*seed(n+j*6);
            w.add(Kind::Box,line+normal*0.005,along*h,normal*0.002,Z*0.009,ink,0);
            w.add(Kind::Box,line-normal*0.005,along*h,normal*0.002,Z*0.009,ink,0);
        }
    }
    for j in 0..31{
        let q=(seed(j)*1.7+t.u*(0.5+seed(j+41))).rem_euclid(1.7);
        let mote=p+V((q*4.+j as f32).sin()*0.26+seed(j+38)-0.58,q-0.48,0.31*seed(j+7));
        w.ball(mote,0.005+0.008*seed(j+91),BRASS,if j%5==0{4}else{9});
    }
    let g=V(-0.12-0.14*pull+0.11*sweep,-0.07+0.039*(4.*PI*t.u).sin(),1.24);
    for s in [-1.,1.] {
        let c=g+X*(s*0.456);
        loop_xy(w,c,0.393,0.024,BRASS,9);
        let hinge=c+X*(s*0.4);
        let angle=0.44+0.77*(1.-sweep);
        let arm=hinge+V(s*angle.cos(),-0.34,-angle.sin());
        w.rod(hinge,arm,0.024,BRASS,9);
        w.rod(arm,arm-Y*0.13-Z*0.13,0.034,TEA,7);
        w.rod(c-Z*0.009,c,0.37,[80,91,105],10);
    }
    w.rod(g-X*0.078,g+X*0.078,0.023,BRASS,9);
    let reflection=g+V(0.23+0.45*sweep,0.04+0.08*(sweep*PI).sin(),0.041);
    star(w,reflection,0.072+0.052*t.hits[1],LAMP);
    gem(w,reflection-Y*0.12,reflection+Y*0.11,0.029,0.012,HONEY,4);
    let flag=V(0.78+0.29*pull,-0.47-0.107*t.gain[1]-0.18*pull,1.19);
    w.block(flag,V(0.086,0.26,0.02),VERM,11);
    w.control("Bookmark",flag,0.26,1);
}

fn latch(w:&mut Art,t:Motion){
    let pivot=at(t,0.51,0.75);
    let focus=if t.u<0.31{V(-0.83,0.17,0.47)}else if t.u<0.69{V(0.62,0.44,0.28)}else{V(0.89,-0.59,1.)};
    shot(w,t,[61,38,33],V(-1.1+t.u*2.,0.74,4.72),focus,1.73);
    let knob=V(0.72,0.49,0.25);
    for x in [-2.7,0.,2.7] {
        w.block(V(x,0.,-0.59),V(1.33,3.,0.18),[94,41,20],7);
        for f in [-1.,1.] {w.block(V(x+f*1.17,0.,-0.29),V(0.051,3.,0.085),[168,93,42],7);}
    }
    w.rod(knob-Z*0.65,knob-Z*0.5,0.37,BRASS,9);
    w.rod(knob-Z*0.5,knob,0.12,BRASS,9);w.ball(knob,0.235,BRASS,9);
    let q=knob+V(-0.89,0.41*pivot,0.01);
    w.rod(knob,q,0.096,BRASS,9);
    let cuff=q+V(-0.72,-0.18,0.12);
    let arm=cuff+V(-4.3,-0.56,0.18);
    w.rod(arm,cuff-X*0.18,0.338,INK,11);
    for j in 0..3 {
        let p=cuff+V(-0.37-j as f32*0.17,-0.07,0.343);
        w.ball(p,0.041,BRASS,9);
    }
    w.rod(cuff-X*0.24,cuff-X*0.215,0.338,BRASS,9);
    w.rod(cuff-X*0.22,cuff+X*0.19,0.282,BONE,11);
    w.ball(cuff+Z*0.28,0.062,BRASS,9);
    gem(w,cuff-X*0.086,q+X*0.21,0.184,0.174,BONE,11);
    gem(w,q+V(-0.38,0.064,0.176),q+V(0.069,-0.052,0.199),0.086,0.072,BONE,11);
    for i in 0..4 {let a=q+X*(i as f32*0.1);gem(w,a-Y*0.103+Z*0.1,a+Y*0.23+Z*0.12,0.063,0.071,BONE,11);}
    floor(w,-1.14,[54,25,24],7);
    let base=V(0.78,-1.07,1.24);
    w.rod(base,base+Y*0.093,0.346,[193,219,218],10);
    w.rod(base+Y*0.092,base+Y*0.253,0.318,[178,81,18],9);
    w.rod(base+Y*0.25,base+Y*0.267,0.317,[235,147,45],10);
    w.ring(base+Y*0.076,Y,0.334,0.026,STEEL,1);
    for i in 0..16 {
        let a=flat(orbit(i,16));let b=flat(orbit(i+1,16));
        let low=base+a*0.319+Y*0.077;
        let mid=base+b*0.344+Y*0.309;
        w.rod(low,mid,0.012,PEARL,10);
        w.rod(mid,base+a*0.369+Y*0.711,0.011,[175,204,205],10);
    }
    w.ring(base+Y*0.71,Y,0.369,0.014,PEARL,10);
    star(w,base+V(-0.26,0.69,0.27),0.18+0.1*t.hits[3],LAMP);
    if t.u<0.69 {w.control("Latch",knob,0.39,3);}else{w.control("Crystal lip",base+Y*0.71,0.39,3);}
}

fn checkers(w:&mut Art,y:f32,a:Color,b:Color){
    for j in 0..7 {for i in 0..11 {
        w.block(V(i as f32-5.,y-0.073,j as f32-3.),V(0.496,0.071,0.496),if (i+j)%2==0{a}else{b},8);
    }}
}

// Articulated porcelain dancers. Local ankle and palm targets are authored
// by the choreography; two-link solves keep both the stance and the joints.
fn dancer(w:&mut Art,p:V,s:f32,yaw:f32,coat:Color,trim:Color,hands:[V;2],feet:[V;2])->[V;2]{
    let right=flat(yaw);
    let face=right.cross(Y);
    let q=|a:V|p+(right*a.0+Y*a.1+face*a.2)*s;
    w.ellipsoid(p,V(0.198,0.13,0.14)*s,trim,8);
    gem(w,q(V(0.,-0.13,0.)),q(Y*0.81),0.217*s,0.145*s,coat,11);
    gem(w,q(Y*0.61-X*0.17),q(Y*0.65+X*0.21),0.12*s,0.13*s,coat,11);
    w.rod(q(Y*0.67),q(Y*0.87),0.086*s,BONE,8);
    w.ellipsoid(q(Y*1.01),V(0.175,0.224,0.16)*s,BONE,8);
    let hair=if coat==BLUSH{TEA}else{INK};
    w.ball(q(V(0.,1.129,-0.043)),0.178*s,hair,8);
    gem(w,q(V(-0.175,1.095,0.072)),q(V(0.124,1.167,0.067)),0.068*s,0.079*s,hair,11);
    gem(w,q(V(0.094,1.206,0.056)),q(V(0.176,1.033,0.013)),0.049*s,0.04*s,hair,11);
    for f in [-1.,1.] {
        gem(w,q(V(0.032*f,1.041,0.16)),q(V(0.123*f,1.063,0.118)),0.014*s,0.013*s,INK,6);
        w.ball(q(V(0.156*f,0.964,0.07)),0.024*s,BRASS,9);
        gem(w,q(V(0.144*f,0.665,0.103)),q(V(0.,0.467,0.16)),0.022*s,0.021*s,BRASS,9);
    }
    gem(w,q(V(-0.048,0.944,0.15)),q(V(0.046,0.95,0.15)),0.011*s,0.011*s,CHERRY,8);
    w.ellipsoid(q(Y*0.078),V(0.211,0.036,0.16)*s,BRASS,9);
    for (j,f) in [-1.,1.].into_iter().enumerate(){
        let hip=q(X*(f*0.107));
        let shoulder=q(V(0.202*f,0.632,0.));
        let foot=q(feet[j]);
        let wrist=q(hands[j]);
        for (root,goal,pole,len,girth,c) in [
            (hip,foot,q(V(0.17*f,-0.46,0.65)),0.595,0.092,trim),
            (shoulder,wrist,q(V(0.84*f,0.22,-0.28)),0.477,0.069,coat)]{
            if let Some((mid,_))=two_link(root,goal,pole,len*s,len*s) {
                w.rod(root,mid,girth*s,c,8);
                gem(w,root,mid,girth*1.28*s,girth*1.24*s,c,11);
                w.ball(mid,girth*s,BRASS,9);
                w.rod(mid,goal,girth*0.66*s,c,8);
                gem(w,mid,goal,girth*0.91*s,girth*0.86*s,c,8);
            }
        }
        gem(w,foot-face*0.087*s,foot+face*0.22*s,0.078*s,0.098*s,coat,8);
        let palm=(wrist-shoulder).unit();
        gem(w,wrist-palm*(0.081*s),wrist+palm*(0.141*s),0.077*s,0.062*s,trim,8);
        w.ball(wrist+Y*(0.054*s),0.044*s,trim,8);
        w.rod(foot+Y*(0.044*s),foot+Y*(0.089*s),0.062*s,BRASS,9);
    }
    hands.map(q)
}

fn ballet(w:&mut Art,t:Motion){
    let jump=(PI*((t.u-0.18)/0.62).clamp(0.,1.)).sin();
    let load=0.21*(at(t,0.02,0.14)-at(t,0.14,0.25)+at(t,0.74,0.83)-at(t,0.83,0.98));
    let p=V(-0.81+t.u*1.62,-0.52+jump*0.96-load,0.);
    shot(w,t,[53,20,45],V(-0.43+t.u*0.81,0.27,5.46),V(p.0*0.55,-0.17+jump*0.38,0.),1.32);
    floor(w,-1.63,[141,83,91],7);
    w.rod(V(p.0,-1.63,0.),V(p.0,-1.61,0.),1.49,SHELL,8);
    for j in 0..23 {w.ellipsoid(V(j as f32*0.44-4.8,0.,-2.4),V(0.31,4.,0.37),if j%2==0{BRICK}else{[106,27,66]},11);}
    let a=TAU*at(t,0.13,0.83);
    dancer(w,p,1.,a,BLUSH,BONE,[V(-0.98+jump*0.55,0.57+jump*0.81,0.),V(0.85,0.85+jump*0.27,0.)],
        [V(-0.18-0.88*jump,-1.023+load+0.68*jump,0.),V(0.19+0.7*jump,-1.023+load+0.52*jump,0.14)]);
    for j in 0..24 {
        let v=flat(orbit(j,24)+a);
        gem(w,p+Y*0.12,p+v*0.74-Y*(0.11+0.06*(j as f32*2.+a).sin()),0.15,0.095,if j%3==0{BONE}else{BLUSH},11);
    }
    w.ball(p+Y*1.31,0.119,INK,8);
    w.control("Silk waist",p,0.38,2);
}

fn coquette(w:&mut Art,t:Motion){
    let shift=at(t,0.35,0.55);
    shot(w,t,PEARL,V(-1.15+shift*2.3,0.24,5.2),O,1.63);
    floor(w,-1.25,BONE,8);
    for j in 0..6 {
        let x=j as f32*1.5-3.68+shift*0.9;
        w.block(V(x,0.,-1.42),V(0.746,2.1,0.1),if j==3{CHERRY}else{PEARL},11);
        w.block(V(x-0.71,0.,-1.31),V(0.016,2.1,0.025),BRASS,9);
    }
    for f in [-1.,1.] {
        let nod=at(t,0.41+0.12*f,0.64+0.12*f);
        let p=V(f*1.16,-0.03,0.);
        w.rod(p-Y*1.14,p-Y*0.98,0.62,BRASS,9);
        w.ellipsoid(p-Y*0.56,V(0.47,0.47,0.35),CHERRY,11);
        cameo(w,p+Y*(0.37-0.083*nod),0.75,-f,BONE,TEA,nod*(1.-nod)*4.);
        let answer=4.*nod*(1.-nod);
        w.ellipsoid(p+V(-f*0.267,0.149-0.083*nod,0.187),V(0.103,0.024+0.059*answer,0.043),BRICK,8);
        gem(w,p-Y*0.28,V(f*0.24,-0.05,0.42),0.11,0.1,BONE,8);
        let v=wheel(0.24+0.27*nod);
        gem(w,V(0.06*f,0.02,0.61),V(0.65*f*v.0,v.1,0.61),0.153,0.11,VERM,11);
        bar(w,V(0.08*f,0.,0.61),V(f*0.43,-0.61,0.61),0.11,0.045,CHERRY,11);
    }
    let p=Z*0.73;
    pin(w,p,CHERRY,t.beat*PI,0.18);
    star(w,p+Z*0.1,0.17+0.18*t.hits[3],LAMP);
    w.control("Ribbon clasp",p,0.31,3);
}

fn valentine(w:&mut Art,t:Motion){
    let wide=at(t,0.18,0.45);
    shot(w,t,[248,104,121],V(-0.44+2.32*(PI*at(t,0.46,0.91)).sin(),1.12+1.48*wide,4.14+2.52*wide),
        V(-0.19+0.19*wide,0.68-0.77*wide,0.),1.51);
    checkers(w,-1.32,BONE,[100,39,65]);
    let spin=at(t,0.52,0.9)*PI;
    for s in [-1.,1.] {
        let p=flat(spin)*(0.95*s)-Y*0.14;
        let kick=(t.beat*PI+s*PI*0.5).sin()*wide;
        let c=if s<0.{BRICK}else{BONE};
        dancer(w,p,1.,spin-0.51*s,c,INK,[V(-0.65,0.21,0.),V(0.54,0.91,0.2)],
            [V(-0.32,-1.09+0.26*kick.max(0.),0.2),V(0.32,-1.09-0.26*kick.min(0.),-0.11)]);
        for f in [-1.,1.] {w.ball(p+V(0.091*f,1.27,0.04),0.091,CHERRY,8);}
        if wide>0.62 {w.control(if s<0.{"Heel"}else{"Toe"},p-Y*0.95,0.37,0);}
        else if s<0. {w.control("Heart clip",p+Y*1.18,0.29,0);}
    }
    if wide>0.8 {
        for s in [-1.,1.] {
            let r=at(t,0.68,0.96);
            gem(w,V(0.,-0.73,1.11),V(s*(0.012+0.52*r),0.19,1.11),0.28*r+0.018,0.096,CHERRY,8);
        }
    }
}

fn baton(w:&mut Art,t:Motion){
    let close=if t.u>0.62{1.}else{0.};
    shot(w,t,INK,V(0.43-close*0.79,0.42,6.36-close*3.86),Y*(0.48*close),1.27);
    floor(w,-1.24,INK,1);
    w.rod(Z*(-2.6),Z*(-2.53),2.81,[74,109,128],4);
    loop_xy(w,Z*(-2.51),2.77,0.029,BRASS,9);
    for f in [-1.,1.] {
        for j in 0..6 {w.ellipsoid(V(f*(2.45+j as f32*0.26),0.,-0.93),V(0.25,3.,0.28),BRICK,11);}
        for j in 0..2 {
            let p=V(f*(1.46+0.76*j as f32),-0.56,-0.44);
            w.ball(p+Y*0.53,0.24,INK,0);
            w.ellipsoid(p-Y*0.12,V(0.36,0.66,0.29),INK,0);
            gem(w,p+X*(f*0.32),p-X*(f*0.32)+Y*0.45,0.129,0.15,TEA,7);
            let d=V(0.12*f,0.49,0.05)*(t.beat*TAU).cos();
            w.rod(p+d-X*0.33+Z*0.16,p+d+V(0.3,0.88,0.15),0.027,INK,6);
            w.rod(p+Y*0.19,p+d+V(-0.15,0.22,0.172),0.069,INK,6);
        }
    }
    cameo(w,Y*0.59,0.60,-1.,SHELL,INK,0.);
    w.ellipsoid(Y*(-0.49),V(0.47,0.84,0.29),INK,11);
    w.ball(V(0.31,0.77,-0.063),0.187,INK,11);
    for f in [-1.,1.] {
        gem(w,V(0.235*f,0.177,0.148),V(0.,-0.293,0.301),0.047,0.024,BONE,11);
        gem(w,V(0.,0.098,0.219),V(0.139*f,0.137,0.237),0.059,0.04,CHERRY,11);
    }
    let p=V(-0.45+0.23*(t.beat*PI).cos(),0.18+0.34*(t.beat*PI).sin(),0.54);
    w.rod(Y*0.03,p,0.091,INK,11);w.ball(p,0.089,BONE,8);
    let q=p+wheel(1.48+0.74*(t.beat*PI).cos())*0.89;
    w.rod(p,q,0.032,INK,6);
    w.rod(p+Z*0.031,q+Z*0.031,0.013,BRASS,9);
    w.ball(q,0.042+0.024*t.hits[2],LAMP,4);
    w.control("Baton",p,0.31,2);
}

fn blueglass(w:&mut Art,t:Motion){
    let shut=at(t,0.47,0.76);
    shot(w,t,[11,29,53],V(-1.4+2.32*t.u,0.54,5.75),X*(0.5-0.72*t.u),1.48);
    floor(w,-1.69,INK,1);
    for f in [-1.,1.] {
        let q=V(1.09*f,0.32,-0.48*f);
        w.block(q-Z*1.14,V(1.061,2.4,0.09),[24,60,101],6);
        for j in 0..4 {w.block(q+V(j as f32*0.29-0.48,1.1,-0.95),V(0.019,0.09,0.024),COOL,4);}
        loop_xy(w,q-Y*0.33,1.018,0.092,STEEL,1);
        w.ellipsoid(q-Y*1.18,V(0.66,0.93,0.35),if f<0.{INK}else{BLU},11);
        cameo(w,q+Y*(0.089*(t.beat*PI+f).sin()),0.79,-f,if f<0.{[81,145,192]}else{SKY},INK,0.7);
    }
    let pane=X*(3.3-2.21*shut)+Z*0.74;
    w.rod(pane,pane+Z*0.06,1.04,[15,50,82],10);
    loop_xy(w,pane+Z*0.08,1.018,0.076,STEEL,1);
    for j in 0..33 {
        let q=pane+wheel(orbit(j,33))*(0.86*seed(j))+Z*0.11;
        w.ellipsoid(q,V(0.022,0.069,0.021),SKY,10);
    }
    let latch=pane+X*0.85+Z*0.16;
    w.rod(latch-Y*0.31,latch+Y*0.31,0.07,PEARL,1);
    if shut>0.39{w.control("Door catch",latch,0.33,3);}else{w.control("Crossfeed",V(-1.,0.18,0.74),0.54,3);}
}

fn flashback(w:&mut Art,t:Motion){
    let u=(t.u*2.).fract();
    let flash=at(t,0.22,0.26)-at(t,0.26,0.34)+at(t,0.72,0.76)-at(t,0.76,0.84);
    let lamp=tint([71,23,71],PEARL,flash);
    shot(w,t,lamp,V(1.31-u*1.39,-0.74+1.6*flash,4.7),Y*(0.32-0.53*u),1.32);
    floor(w,-1.4,[82,30,61],1);
    let mask=V(-1.57,0.79+u*0.36,-0.67);
    bar(w,mask-X*0.72,mask+X*0.61,0.66,0.08,BRICK,11);
    for f in [-1.,1.] {w.ball(mask+V(0.34*f,0.21,0.08),0.15,INK,6);}
    for i in 0..8 {
        let q=mask+V(i as f32*0.123-0.45,-0.08,0.112);
        bar(w,q,q+V(0.04,-0.23+seed(i)*0.08,0.),0.041,0.033,BONE,8);
    }
    let tub=V(0.37,-1.38,0.14);
    w.rod(tub,tub+Y*0.76,1.28,STEEL,1);
    w.ring(tub+Y*0.78,Y,1.29,0.061,PEARL,1);
    for j in 0..32 {
        let p=tub+flat(orbit(j,32))*(0.83+0.28*seed(j))+Y*(0.81+0.22*seed(j+72));
        bar(w,p,p+wheel(j as f32)*0.27,0.14,0.12,if j%3==0{SKY}else{PEARL},10);
    }
    let p=V(0.39,0.17-flash*0.31,0.17);
    w.block(p,V(1.11,0.63,0.36),HONEY,2);
    w.block(p-Y*0.31+Z*0.36,V(1.11,0.21,0.014),INK,6);
    for (r,z,c,m) in [(0.42,0.43,INK,2),(0.35,0.52,STEEL,1),(0.29,0.56,INK,10),(0.19,0.62,BLU,10)]{
        w.rod(p+Z*(z-0.11),p+Z*z,r,c,m);
    }
    let q=p+V(0.69,0.31,0.38);
    w.block(q,V(0.244,0.15,0.06),PEARL,4);star(w,q+Z*0.09,0.14+flash*1.17,LAMP);
    w.control("Shutter",q,0.32,4);
}

fn ritual(w:&mut Art,t:Motion){
    let close=at(t,0.61,0.8);
    shot(w,t,[30,27,64],V(-2.81+4.62*t.u,1.01+close*4.68,5.91),Y*(-0.5),1.29);
    floor(w,-1.12,[38,48,54],11);
    stars(w,t,24,-3.14,LILAC);
    let c=Y*(-1.09);
    for i in 0..13 {
        let p=c+flat(orbit(i,13))*1.81;
        if i!=3{flame(w,p+Y*0.42,t,i);}
        let v=flat(0.73*t.beat+0.28*i as f32);
        gem(w,p,p+v*(0.34+seed(i)*0.77),0.082,0.04,INK,6);
    }
    let q=V(0.,-0.43,-0.24*close);
    for f in [-1.,1.] {
        let p=q+X*(0.5*f);
        let b=Z*(0.48-0.42*close);
        w.rod(p+b-Y*0.68,p-b+Y*0.89,0.038,BRASS,9);
        w.rod(p-b-Y*0.68,p+b,0.038,BRASS,9);
    }
    w.block(q,V(0.51,0.052,0.48-0.4*close),PURPLE,11);
    w.block(q+V(0.,0.61,-0.48+0.42*close),V(0.54,0.194,0.039),PURPLE,11);
    if close<0.85 {
        cameo(w,q+V(0.01,1.12,0.01),0.43,1.,BONE,INK,1.);
        w.ellipsoid(q+Y*0.45,V(0.32,0.44,0.25),LILAC,11);
        let p=q+V(0.42,0.41+0.18*(TAU*t.beat).cos(),0.32);
        w.rod(q+Y*0.69,p,0.082,INK,11);w.rod(p,p-Y*0.42,0.009,BRASS,9);
    }
    w.control("Candle circle",c+Z*1.81+Y*0.31,0.47,4);
}

fn kitty(w:&mut Art,p:V,s:f32,c:Color,lift:f32){
    let q=|x:f32,y:f32,z:f32|p+V(x,y,z)*s;
    w.ellipsoid(p,V(1.,0.82,0.74)*s,c,8);
    for f in [-1.,1.] {
        gem(w,q(0.48*f,0.47,0.),q(0.86*f,1.09,0.02),0.233*s,0.19*s,c,8);
        gem(w,q(0.55*f,0.61,0.16),q(0.79*f,0.98,0.15),0.104*s,0.076*s,CHERRY,8);
        w.ellipsoid(q(0.36*f,0.072,0.69),V(0.089,0.146,0.069)*s,INK,10);
        w.ball(q(0.36*f,0.123,0.754),s*0.034,PEARL,4);
        w.ellipsoid(q(0.58*f,-0.21+0.094*lift,0.558),V(0.24,0.143,0.119)*s,BLUSH,8);
        arc(w,q(0.117*f,-0.125,0.748),X*(0.117*s),Y*(0.117*s),PI,TAU,0.019*s,INK,8,7);
    }
    w.ball(q(0.,-0.084,0.749),s*0.063,CHERRY,8);
}

fn apricot(w:&mut Art,t:Motion){
    let spot=at(t,0.35,0.47)-at(t,0.55,0.74);
    shot(w,t,tint([33,12,65],BLUSH,spot),V(0.29*(t.u-0.5),0.13,6.-1.84*at(t,0.17,0.55)),O,1.31);
    for j in 0..14 {
        let p=wheel(orbit(j,14))*2.3-Z*1.51;
        w.ball(p,0.114,[LAMP,ORCHID,SKY][j%3],4);
        bar(w,p,p*0.58,0.033,0.022,BLUSH,4);
    }
    for f in [-1.,1.] {
        let q=X*(1.76*f)-Y*0.77-Z*0.41;
        kitty(w,q,0.53,if f<0.{MINT}else{LILAC},0.2);
    }
    let lift=(PI*t.beat).cos().max(0.).powi(3)*(0.58+0.84*t.gain[3]);
    let p=Y*(-0.09+0.13*lift);
    kitty(w,p,0.96,[255,165,83],lift);
    for f in [-1.,1.] {
        gem(w,p+Y*0.68,p+V(0.43*f,0.98,0.54),0.14,0.12,CHERRY,11);
        w.control(if f<0.{"Left cheek"}else{"Right cheek"},p+V(0.58*f,-0.21+0.094*lift,0.56),0.244,3);
    }
    star(w,p+V(0.,0.83,0.56),0.21+0.22*at(t,0.78,1.),LAMP);
}

fn playroom(w:&mut Art,t:Motion){
    shot(w,t,[247,164,92],V(-1.52+3.4*t.u,1.13,5.92),V(-0.61+0.84*t.u,0.,0.),1.24);
    floor(w,-1.31,[235,133,66],7);
    for i in 0..11 {w.block(V(i as f32*0.82-4.1,0.,-2.14),V(0.403,3.,0.1),[MINT,SKY,BLU][i%3],2);}
    for j in 0..4 {
        let lit=t.u*4.>=j as f32;
        let p=V(-1.51+j as f32*0.21,-0.97+0.69*j as f32,0.);
        let c=[VERM,HONEY,JADE,BLU][j];
        w.block(p,V(0.337,0.341,0.334),c,7);
        w.rod(p+Z*0.33,p+Z*0.36,0.226,if lit{BONE}else{TEA},8);
        if lit {w.ring(p+Z*0.36,Z,0.241,0.014,c,4);}
        for k in 0..=j {w.ball(p+V(k as f32*0.081-0.039*j as f32,0.,0.38),0.037,INK,2);}
        w.control(["Red block","Gold block","Green block","Blue block"][j],p+Z*0.34,0.29,j);
    }
    let p=V(1.19,-0.18,0.22);
    w.block(p,V(0.53,0.71,0.37),STEEL,1);
    w.rod(p+Y*0.69,p+Y*1.05,0.11,BRASS,9);
    w.block(p+Y*1.06,V(0.62,0.44,0.46),PEARL,1);
    for f in [-1.,1.] {
        let q=p+V(f*0.34,1.1,0.469);
        w.rod(q,q+Z*0.097,0.147,INK,6);w.ball(q+Z*0.12,0.079,MINT,4);
        let a=p+V(0.49*f,0.33,0.);
        let end=a+V(f*0.51,0.77*(at(t,0.15,0.83)*2.-1.),0.29);
        w.rod(a,end,0.146,BRASS,9);w.ball(end,0.181,CHERRY,2);
        let wheel=p+V(0.36*f,-0.83,0.);
        w.rod(wheel,wheel+Z*0.41,0.26,INK,6);
    }
}

fn cuffs(w:&mut Art,t:Motion){
    let flip=if t.u<0.5{-1.}else{1.};
    let pass=(t.u*2.).fract();
    shot(w,t,[73,40,126],V(flip*1.68,1.01,6.17),X*(flip*1.01),1.37);
    skyline(w,t,-3.5,0.5,0.75*t.u,BLU,LILAC);
    for f in [-1.,1.] {
        let base=X*(f*1.79);
        let c=if f<0.{CHERRY}else{MINT};
        w.block(base-Y*1.29,V(1.53,0.1,1.37),INK,6);
        w.block(base+V(0.,-1.22,1.33),V(1.53,0.031,0.034),c,4);
        for j in [0.,1.] {
            let a=PI*(if flip==f{pass}else{0.});
            let p=base+V(0.63-1.26*j,-0.11,-0.54+0.81*j);
            let hands=dancer(w,p,0.87,0.17*f,c,INK,[V(-0.71,0.19,0.),V(0.25+0.6*a.cos(),0.51+0.74*a.sin(),0.18)],
                [V(-0.42,-1.12,0.),V(0.39,-1.12,0.13)]);
            w.ball(hands[1],0.104,c,4);
            if j>0.&&flip==f {
                star(w,hands[1]+Z*0.121,0.19+0.22*t.hits[2],LAMP);
                w.control("Wrist cuff",hands[1],0.29,2);
            }
        }
    }
}

fn clamshell(w:&mut Art,t:Motion){
    let ice=at(t,0.44,0.55);
    let c=tint([247,81,161],SKY,ice);
    shot(w,t,tint(PURPLE,BLU,ice),V(1.41-2.7*t.u,2.35,5.16),V(0.,-0.13,0.17),1.39);
    let hub=V(0.,-1.13,-0.31);
    for (r,h,col,m) in [(2.61,0.12,INK,6),(2.47,0.05,c,2),(2.28,0.05,STEEL,1),(2.12,0.08,INK,5)] {
        let p=hub+Y*(2.61-r)*0.44;
        w.rod(p,p+Y*h,r,col,m);
    }
    w.ring(hub+Y*(0.34+0.076*t.hits[0]),Y,1.83,0.046,c,4);
    let p=V(-0.13,-0.58,-0.16);
    w.block(p+Z*0.71,V(0.72,0.094,0.92),c,2);
    w.block(p+V(0.,0.94,-0.09),V(0.74,0.97,0.088),c,2);
    w.block(p+V(0.,1.,0.02),V(0.57,0.66,0.029),INK,10);
    for j in 0..13 {
        let a=j as f32*0.08-0.47;
        let h=0.08+(0.4+0.24*t.hits[0])*(j as f32*0.95+t.beat*1.7).sin().abs();
        w.block(p+V(a,1.-0.42*ice,0.064),V(0.023,h*(1.-0.77*ice),0.018),tint(c,OCEAN,ice),4);
    }
    for i in 0..12 {
        let q=p+V((i%3) as f32*0.37-0.37,0.12,(i/3) as f32*0.29+0.38);
        w.ellipsoid(q,V(0.15,0.077,0.11),if i==5{HONEY}else{PEARL},i%2+1);
        if i==5{w.control("Gem pad",q,0.28,0);}
    }
    for j in 0..18 {
        for f in [-1.,1.] {w.ball(p+V(0.66*f,0.14+j as f32*0.097,0.04),0.047,BONE,9);}
    }
    let charm=p+V(0.96+0.22*(TAU*t.u).cos(),0.57,0.75+0.43*(TAU*t.u).sin());
    w.rod(p+V(0.69,1.65,0.),charm,0.017,BRASS,9);
    star(w,charm,0.26+0.32*(1.-(t.u-0.51).abs()*16.).max(0.),PEARL);
    if ice>0.6 {glyph(w,p+V(-0.428,1.2,0.11),&[0b111010010010111,0b111100100100111,0b111100110100111],0.08,BONE);}
}

fn ember(w:&mut Art,t:Motion){
    let wide=t.u>0.24;
    let a=(t.u*3.).floor().min(2.) as usize;
    let step=ease((t.u*3.).fract()/0.47);
    let pos=|n:usize|if n==0{V(0.,-0.13,0.87)}else{V((n as f32-2.5)*1.29,-0.13,-0.87)};
    let places:[V;5]=std::array::from_fn(|i|pos((i+a)%5).mix(pos((i+a+1)%5),step));
    let lead=places[(4-a)%5];
    let eye=if wide{V(1.21-2.24*t.u,2.29,6.74)}else{lead+V(0.29,1.14,1.56)};
    let target=if wide{O}else{lead+Y*1.04};
    shot(w,t,INK,eye,target,1.54);
    floor(w,-1.23,[45,19,24],1);
    for j in 0..28 {
        let v=flat(orbit(j,28));
        let p=v*2.7-Y*1.19;
        w.add(Kind::Box,p,v*0.27,Y*0.03,v.cross(Y)*0.23,if j%3==0{HONEY}else{VERM},4);
    }
    loop_xy(w,Y*0.39-Z*2.01,2.21,0.12,VERM,4);
    for (i,p) in places.into_iter().enumerate(){
        let a=t.beat*PI+0.17*i as f32;
        let c=if p.2>0.24{VERM}else{[51,41,54]};
        dancer(w,p,0.92,0.16*a.cos(),c,BONE,[V(-0.69,0.75+0.37*a.cos(),0.),V(0.36,1.19,0.18)],
            [V(-0.33,-1.104,0.11),V(0.31+0.11*a.sin(),-1.104+0.25*a.sin().abs(),0.)]);
    }
    if wide {
        w.rod(V(0.,-1.23,1.19),V(0.,-1.19,1.19),0.45,HONEY,4);
        w.control("Centre tile",V(0.,-1.18,1.19),0.41,3);
    }else{w.control("Lead mask",target,0.27,3);}
    if (t.u-0.24).abs()<0.024 {w.block(eye.mix(target,0.31),V(0.92,0.56,0.14),INK,6);}
}

fn papertwins(w:&mut Art,t:Motion){
    let handoff=at(t,0.39,0.69);
    let pass=(PI*handoff).sin().max(0.);
    shot(w,t,PEARL,V(0.,0.11,5.94+0.67*pass),Y*(0.187*pass),1.54+0.078*t.hits[3]);
    for f in [-1.,1.] {
        let c=if f<0.{[20,192,209]}else{CHERRY};
        w.block(V(f*2.,0.,-0.91),V(2.,2.8,0.12),c,2);
        let x=f*(1.16-2.32*handoff);
        let jaw=(TAU*t.beat*0.5).sin()*f;
        let p=V(x,0.48+0.083*jaw+(0.65*f+0.048)*pass,0.11+f*0.4*pass);
        // Link both cut-outs to the travelling perforated strip.
        let post=V(x,-1.23,p.2-0.091);
        w.rod(post,p-Y*0.49-Z*0.091,0.037,BRASS,9);
        let face=if f<0.{BONE}else{PEARL};
        bar(w,p-Y*0.399,p-Y*(1.36-0.61*pass),0.41,0.13,if f<0.{BLU}else{INK},11);
        cameo(w,p,0.79,if x<0.{1.}else{-1.},face,INK,
            if f>0.{at(t,0.71,0.76)-at(t,0.76,0.82)}else{0.});
        w.ball(p+V(if x>0.{0.447}else{-0.447},0.28,0.092),0.205,c,8);
        w.ellipsoid(p+V(-x*0.177,-0.24-0.058*jaw,0.25),V(0.126,0.018+0.071*jaw.max(0.),0.041),BRICK,8);
        for j in [0.,1.] {
            let side=1.-j*2.;
            let pivot=p+V(0.283*side,-0.491,0.082);
            let end=p+V(0.89*side,-0.28+0.37*jaw,0.061);
            bar(w,pivot,end,0.083,0.042,face,11);
            w.ball(end,0.087,BRASS,9);
            w.ball(pivot+Z*0.05,0.066,BRASS,9);
        }
    }
    let roll=Y*(-1.06-0.21*pass)+Z*0.92;
    w.block(roll-Y*0.64,V(3.54,0.48,0.033),INK,6);
    w.block(roll,V(3.47,0.28,0.036),BONE,11);
    for i in 0..24 {
        let x=(i as f32*0.29+t.u*2.9).rem_euclid(6.96)-3.48;
        let p=roll+V(x,if i%3==0{0.088}else{-0.088},0.05);
        w.block(p,V(0.074,0.042,0.022),INK,6);
    }
    let cursor=roll+Z*0.09;
    w.block(cursor,V(0.086,0.26,0.038),VERM,4);
    w.control("Voice shuttle",cursor,0.26,3);
}

fn foldstage(w:&mut Art,t:Motion){
    let overhead=t.u>=0.5;
    let a=at(t,0.22,0.79)*1.27;
    shot(w,t,[96,167,228],if overhead{V(0.19,5.42,1.28)}else{V(-0.58,0.81,5.7)},Y*(-0.13),1.48);
    w.block(V(0.,-1.26,0.),V(2.37,0.094,1.84),[107,129,195],8);
    for s in [-1.,1.] {
        let up=V(s*a.sin(),a.cos(),0.);
        let q=X*(2.32*s)-Y*1.24;
        w.add(Kind::Box,q+up*1.18,V(a.cos(),-s*a.sin(),0.)*0.095,up*1.18,Z*1.84,LILAC,10);
        let p=V(s*0.98,-0.127,0.14);
        let u=t.beat*PI;
        let hands=dancer(w,p,0.916,0.47*s*u.sin(),if s<0.{BLU}else{CHERRY},BRASS,
            [V(-0.64,0.73+0.56*u.cos(),0.19),V(0.67,0.74-0.45*u.cos(),0.29)],
            [V(-0.32,-1.053,0.21),V(0.34,-1.053,-0.23)]);
        w.ball(p+V(-0.21,0.591,0.05),0.13,MINT,4);
        w.control(if s<0.{"West pin"}else{"East pin"},p+V(-0.21,0.591,0.05),0.3,3);
        for q in hands {w.ball(q,0.098,MINT,4);}
    }
    for i in 0..8 {
        let c=V(-2.01+i as f32*0.57,-1.155,-1.33);
        w.block(c,V(0.22,0.015,0.29),[LILAC,MINT,BLUSH][i%3],2);
    }
}

fn rootdance(w:&mut Art,t:Motion){
    let swing=PI*t.beat;
    let clap=ease((0.5-0.5*(TAU*t.beat).cos()-0.25)/0.49);
    shot(w,t,HONEY,V(0.31*swing.sin(),0.21,6.17),Y*(-0.06),1.38+0.12*clap);
    for i in 0..14 {for j in 0..7 {
        let c=if (i+j)%2==0{HONEY}else{[229,126,37]};
        w.block(V(i as f32*0.71-4.64,j as f32*0.71-2.04,-1.71),V(0.344,0.344,0.028),c,2);
    }}
    floor(w,-1.37,BLU,1);
    for s in [-1.,1.] {
        let p=V(1.28*s+0.29*swing.cos(),-0.19+0.12*clap,0.);
        w.ellipsoid(p,V(0.53,0.69,0.478),BONE,8);
        w.ellipsoid(p+Y*0.23,V(0.55,0.53,0.49),if s<0.{CHERRY}else{PURPLE},8);
        gem(w,p-Y*0.94,p-Y*0.32,0.23,0.21,BONE,8);
        for j in 0..3 {
            let a=1.03+0.49*j as f32+0.11*swing.cos();
            sprig(w,p+Y*0.62,wheel(a)*0.77,0.16,if j==1{JADE}else{LEAF});
        }
        w.ellipsoid(p+V(0.,0.26,0.45),V(0.461,0.14,0.121),INK,10);
        for f in [-1.,1.] {
            w.ball(p+V(0.18*f,0.26,0.566),0.039,MINT,4);
            let mitten=p+V((0.885-0.713*clap)*f,0.31+0.51*clap,0.36+0.391*clap);
            w.rod(p+V(0.46*f,0.05,0.),mitten,0.051,INK,6);
            w.ellipsoid(mitten,V(0.19,0.24,0.21),BONE,8);
            if s*f<0.{w.control(if s<0.{"Clap A"}else{"Clap B"},mitten,0.29,0);}
            let shoe=V(p.0+f*0.29,-1.22+0.22*(swing.cos()*f).max(0.),0.16);
            w.rod(p-Y*0.43,shoe,0.077,INK,6);
            w.ellipsoid(shoe,V(0.228,0.126,0.17),VERM,8);
        }
    }
}

fn tailor(w:&mut Art,t:Motion){
    let open=at(t,0.16,0.71);
    shot(w,t,tint(PURPLE,SKY,open),V(0.51-0.9*t.u,0.54,2.99+3.51*open),Y*(0.48-0.6*open),1.31);
    for j in 0..13 {w.ellipsoid(V(seed(j)*9.-4.5,-1.62+seed(j+21)*0.51,-1.93),V(1.61,0.62,0.94),PEARL,11);}
    let p=V(-0.61,0.02,0.);
    let clasp=p+V(0.54,0.42,0.48);
    dancer(w,p,1.,0.04,PURPLE,BONE,[V(-0.83,0.23,0.12),V(0.54,0.42,0.48)],
        [V(-0.17,-1.16,0.22),V(0.42,-0.97,0.16)]);
    for j in 0..24 {
        let v=flat(orbit(j,24)+open*PI);
        let q=p+v*(0.59+0.47*open)-Y*(1.04-0.36*open+0.17*v.0);
        gem(w,p+Y*0.18,q,0.19,0.16,[ORCHID,PURPLE,LILAC][j%3],11);
        w.ball(q,0.049,LAMP,4);
    }
    let r=0.29+1.17*open;
    arc(w,clasp,X*r,Y*r,-1.55,-1.52+TAU*open,0.032,LAMP,4,36);
    pin(w,clasp,CHERRY,t.beat*1.37,0.17);
    for i in 0..8 {
        let p=clasp+wheel(orbit(i,8)+open*TAU)*r;
        star(w,p,0.045+0.102*open*t.hits[2],PEARL);
    }
    w.control("Sky clasp",clasp,0.31,2);
}

fn fox(w:&mut Art,t:Motion){
    let a=t.beat*PI;
    shot(w,t,[28,15,53],V(-0.9+1.6*t.u,0.66,5.32),V(0.17,0.09,0.),1.43);
    floor(w,-1.26,[45,25,60],1);
    let p=V(-0.68+0.12*a.sin(),-0.24,0.03);
    let mut q=p;
    for j in 1..16 {
        let k=j as f32/15.;
        let v=p+V(-1.54*k,-0.47*(k*PI).sin()+0.88*k*k+0.35*k*(a-2.6*k).sin(),-0.21*k);
        let r=0.052+0.239*(PI*k).sin();
        let shade=if j>11{BONE}else{[223,80,31]};
        w.rod(q,v,r,shade,11);
        w.ball(v,r,shade,11);q=v;
    }
    w.control("Tail echo",q,0.32,4);
    w.ellipsoid(p,V(0.42,0.73,0.39),ORCHID,11);
    let head=p+V(0.11,0.76,0.07);
    w.ellipsoid(head,V(0.48,0.43,0.41),[229,90,35],11);
    gem(w,head,head+V(0.44,-0.16,0.39),0.179,0.17,BONE,8);
    w.ball(head+V(0.423,-0.15,0.39),0.068,INK,8);
    for f in [-1.,1.] {
        let ear=head+V(f*(0.38+0.141*(a-0.6).sin()*at(t,0.68,0.94)),0.785,0.021);
        gem(w,head+X*(0.254*f),ear,0.146,0.11,VERM,11);
        gem(w,head+V(0.164*f,0.048,0.383),head+V(0.37*f,0.14,0.269),0.037,0.044,INK,8);
        w.rod(p+X*(f*0.18),p+V(f*0.254,-0.95,0.16),0.123,INK,11);
    }
    gem(w,p-Y*0.23+Z*0.29,p+Y*0.44+Z*0.291,0.185,0.127,BONE,11);
    w.ellipsoid(p+Y*0.442,V(0.411,0.085,0.419),BRICK,11);
    w.ball(p+Y*0.399+Z*0.421,0.062,BRASS,9);
    let lamp=p+V(0.93,0.05+0.18*a.cos(),0.36);
    w.rod(p+Y*0.32,lamp+Y*0.31,0.094,BONE,8);
    w.ellipsoid(lamp,V(0.235,0.34,0.22),LAMP,4);
    for i in 0..7 {w.rod(lamp+V(-0.12,i as f32*0.081-0.261,0.189),lamp+V(0.12,i as f32*0.081-0.261,0.189),0.011,BRICK,2);}
    w.block(V(2.069,0.074,-0.021),V(0.386,1.39,0.031),INK,6);
    for (i,g) in [0b111100110100100,0b111101101101111,0b101101010101101].into_iter().enumerate(){
        glyph(w,V(1.93,1.19-0.82*i as f32,0.05),&[g],0.121,if i==2{VERM}else{[150,138,121]});
    }
}

fn phosphor(w:&mut Art,t:Motion){
    let wake=at(t,0.56,0.67);
    shot(w,t,[8,36,39],V(-1.04+1.84*t.u,0.43,5.21),O,1.43+0.23*wake);
    for j in 0..4 {
        let q=V(-0.71+j as f32*0.4,0.47-j as f32*0.22,0.14*j as f32);
        w.block(q,V(1.71,0.98,0.061),[15,77,64],6);
        w.block(q+Z*0.069,V(1.66,0.94,0.011),INK,6);
        w.block(q+V(0.,0.79,0.084),V(1.64,0.1,0.016),JADE,4);
        for i in 0..4 {w.block(q+V(-0.43,0.41-i as f32*0.158,0.095),V(0.31+0.62*seed(i),0.023,0.022),MINT,4);}
    }
    let p=V(0.51,-0.17,0.54);
    w.block(p,V(1.03,0.62,0.045),STEEL,1);
    w.block(p+Y*0.49+Z*0.064,V(0.98,0.089,0.027),if wake>0.1{JADE}else{CHERRY},4);
    glyph(w,p+V(-0.408,0.27,0.078),if wake>0.1 {&[0b111101101101111,0b101101110101101]}else{&[0b111100110100111,0b111101110101101,0b111101110101101]},0.079,INK);
    let button=p+V(0.34,-0.36,0.091-0.052*t.hits[0]);
    w.block(button,V(0.441,0.13,0.073),INK,6);
    w.block(button+Z*0.08,V(0.32,0.021,0.011),MINT,4);
    let cursor=V(-1.51+2.35*at(t,0.11,0.52)-1.51*wake,0.54-1.09*at(t,0.12,0.52)+1.12*wake,0.88);
    for i in 0..7 {
        let k=i as f32;
        w.block(cursor+V(0.032*k,-0.079*k,0.),V(0.026+0.039*k,0.043,0.033),BONE,4);
    }
    for f in [-1.,1.] {
        let q=cursor+V(0.21+f*0.092,-0.46,0.);
        let end=q+V(0.12*f*(TAU*t.beat).cos(),-0.37,0.02)*wake;
        w.rod(q,end,0.031,MINT,4);
        w.ball(end,0.013+0.065*wake,MINT,4);
    }
    w.control("Fault switch",button,0.36,0);
}

fn bumper(w:&mut Art,t:Motion){
    let retry=t.u>0.81;
    let pct=if retry{at(t,0.81,0.903)}else{at(t,0.04,0.77)};
    shot(w,t,INK,V(0.,0.,5.72),O,1.35+0.095*at(t,0.81,0.88));
    stars(w,t,73,-3.,PEARL);
    for j in 0..66 {
        let a=orbit(j,66)*1.44+1.74*t.u;
        let v=wheel(a)*(j as f32*0.06);
        let q=V(v.0-0.12*v.1,v.0*0.44+0.26*v.1,-1.47+0.16*v.1);
        w.ball(q,0.016+0.092*seed(j),[SKY,LILAC,BLU][j%3],4);
    }
    glyph(w,V(-1.54,0.74,0.),&[0b101101101101111,0b111001010100111,0b111101101101111,0b111101110101101],0.218,PEARL);
    w.block(V(0.,-0.73,0.),V(1.99,0.179,0.062),STEEL,1);
    w.block(V(0.,-0.73,0.08),V(1.93,0.137,0.036),INK,6);
    for j in 0..20 {
        let q=V(-1.81+j as f32*0.19,-0.73,0.14);
        w.block(q,V(0.073,0.1,0.049),if (j as f32)<20.*pct{SKY}else{BLU},if (j as f32)<20.*pct{4}else{10});
    }
    let p=V(-1.92+3.84*pct,-0.73,0.22);
    star(w,p,0.19+0.21*t.hits[2],PEARL);w.control("Loading spark",p,0.38,2);
}

fn metro(w:&mut Art,t:Motion){
    let open=at(t,0.19,0.72);
    let p=V(1.03,-0.19,0.);
    shot(w,t,tint(BONE,JADE,open),V(0.34,0.,4.7+1.15*open),V(-0.88+0.84*open,0.,0.),1.39);
    for i in 0..24 {
        let r=wheel(orbit(i,24));
        bar(w,p-Z*0.31,p-Z*0.31+r*(0.03+4.41*open),0.049+0.19*open,0.044,if i%2==0{MOSS}else{LEAF},2);
    }
    let petals=if t.hits[1]>0.58{BONE}else{[238,117,43]};
    for j in 0..9 {
        let v=wheel(orbit(j,9));
        gem(w,p,p+v*(0.07+1.38*open),0.041+0.26*open,0.103,petals,8);
    }
    let head=V(-1.32,0.31,0.173);
    arc(w,head,X*0.91,Y*0.98,-0.28,PI+0.28,0.093,INK,2,23);
    for f in [-1.,1.] {
        let q=head+V(f*0.86,-0.25,0.);
        w.ellipsoid(q,V(0.234,0.47,0.29),INK,6);
        w.ellipsoid(q+Z*0.22,V(0.111,0.32,0.11),MINT,8);
    }
    w.rod(head+V(-0.86,-0.57,0.097),V(-1.98,-0.41,0.29),0.043,INK,6);
    let end=TAU*(0.12+0.78*open);
    arc(w,V(-0.48,-0.41,0.29),X*1.50,Y*0.95,PI,PI+end*0.47,0.041,INK,6,25);
    if open>0.82 {
        let h=wheel(PI+end*0.47);
        w.rod(V(-0.48+1.5*h.0,-0.41+0.95*h.1,0.29),p+V(0.,-0.31,0.29),0.041,INK,6);
    }
    for (r,c) in [(0.5,INK),(0.421,BONE),(0.28,INK),(0.19,LEAF)]{w.rod(p+Z*(0.52-r*0.61),p+Z*(0.57-r*0.61),r,c,8);}
    w.control("Cable flower",p+Z*0.45,0.45,1);
}

fn salon(w:&mut Art,t:Motion){
    let cold=t.u>0.5;
    let c=if cold{LILAC}else{BLUSH};
    shot(w,t,if cold{BLU}else{[137,68,124]},V(0.14*(TAU*t.u).cos(),0.18,3.16),Y*(-0.03),0.99);
    for j in 0..17 {
        let a=orbit(j,17)+0.54*t.u;
        let v=flat(a);
        if v.2<0.45 {
            w.add(Kind::Box,v*3.,Y*3.,v.cross(Y)*0.49,v*0.072,if j%2==0{STEEL}else{c},1);
            w.rod(v*2.88-Y*2.,v*2.88+Y*2.,0.042,PEARL,4);
        }
    }
    // Keep the ear pads centred on both sides of the face.
    let p=V(0.,-0.015,0.);
    let hair=if cold {INK}else{CHERRY};
    let lid=1.-at(t,0.46,0.489)+at(t,0.497,0.536);
    w.ellipsoid(p-Y*1.63,V(1.47,0.72,0.56),INK,11);
    w.rod(p-Y*1.14,p-Y*0.42,0.359,SHELL,8);
    for j in 0..4 {
        let q=p-Y*(1.17-0.066*j as f32);
        w.rod(q,q+Y*0.045,0.46+j as f32*0.022,if j==2{c}else{STEEL},1);
    }
    w.ellipsoid(p+Y*0.13,V(0.842,0.931,0.643),hair,11);
    w.ellipsoid(p+Z*0.18,V(0.669,0.843,0.563),SHELL,8);
    w.ellipsoid(p+V(0.,-0.244,0.33),V(0.546,0.573,0.377),SHELL,8);
    gem(w,p+V(0.,0.132,0.709),p+V(0.,-0.234,0.809),0.077,0.083,[242,173,122],8);
    w.ellipsoid(p+V(0.,-0.398,0.688),V(0.207,0.052+0.101*t.hits[3],0.038),BRICK,8);
    w.ellipsoid(p+V(0.,-0.42,0.719),V(0.16,0.018+0.069*t.hits[3],0.021),INK,6);
    for f in [-1.,1.] {
        let eye=p+V(0.281*f,0.052,0.68);
        let x=X*f;
        gem(w,eye-x*0.163+Z*0.048,eye+x*0.188-Z*0.068,0.018+0.069*lid,0.059,BONE,8);
        if lid>0.04 {
            w.ellipsoid(eye+Z*0.041,V(0.061,0.086*lid,0.043),INK,8);
            w.ball(eye+V(0.017,0.029,0.082),0.014,PEARL,4);
        }
        gem(w,eye-x*0.16+Z*0.064,eye+x*0.23+V(0.,0.112*lid,-0.079),0.023,0.024,INK,6);
        gem(w,eye-x*0.151+V(0.,0.155,0.028),eye+x*0.166+V(0.,0.206,-0.099),0.039,0.028,hair,11);
        gem(w,eye+x*0.135-Y*0.151,eye+x*0.263-Y*0.111-Z*0.093,0.013,0.024,c,1);
        gem(w,p+V(f*0.608,-0.595,0.429),p+V(f*0.674,0.567,0.41),0.117,0.18,hair,11);
        for j in 0..6 {
            let k=j as f32/6.;
            gem(w,p+V(f*(0.63-0.37*k),0.33+0.14*k,0.454+0.164*k),
                p+V(f*(0.09+0.13*k),1.,0.165),0.177,0.157,hair,11);
        }
        gem(w,p+V(f*0.35,-1.47,0.55),p+V(f*0.963,-1.089,0.36),0.033,0.036,c,1);
    }
    let head=Y*0.11;
    arc(w,head,X*1.07,Y*1.064,-0.35,PI+0.35,0.129,STEEL,1,29);
    for s in [-1.,1.] {
        let cup=head+V(0.97*s,-0.23,0.054);
        w.ellipsoid(cup,V(0.34,0.526,0.414),STEEL,1);
        w.ellipsoid(cup+Z*0.273,V(0.25,0.39,0.175),INK,10);
        let angle=t.beat*0.87+0.38*t.gain[3];
        arc(w,cup+Z*0.438,X*0.168,Y*0.277,angle,angle+4.82,0.028,c,4,14);
        star(w,cup+Z*0.459+V(0.17*angle.cos(),0.27*angle.sin(),0.),0.081,PEARL);
        w.control(if s<0.{"Chrome left"}else{"Chrome right"},cup+Z*0.31,0.31,3);
    }
}

fn brake(w:&mut Art,t:Motion){
    let push=at(t,0.19,0.39)-at(t,0.45,0.56);
    let dt=(t.u-0.55).max(0.);
    let travel=push-0.29*(dt*39.).sin()*(-7.*dt).exp();
    shot(w,t,[126,149,181],V(2.42,2.47-2.03*push,5.46),O,1.56);
    floor(w,-1.12,[66,81,101],1);
    let shift=at(t,0.43,0.69);
    for i in 0..10 {
        let x=i as f32*0.93-4.81+shift;
        w.block(V(x,0.91,-1.84+0.51*(i as f32+shift*PI).cos()),V(0.451,2.05,0.08),if i%3==0{SKY}else{PEARL},1);
        w.block(V(x,-1.02,0.),V(0.445,0.08,4.52),STEEL,1);
    }
    w.block(V(0.,-0.77,0.),V(1.81,0.22,1.02),INK,6);
    w.block(V(0.,-0.57,0.),V(1.69,0.13,0.98),TEA,7);
    let key=Y*(0.64-0.68*travel);
    for f in [-1.,1.] {
        let mut a=V(0.81*f+0.21,-0.43,0.311);
        for i in 1..=49 {
            let v=i as f32/49.;
            let q=V(0.81*f,-0.43+(0.932-0.68*travel)*v,0.311)+flat(v*TAU*4.)*0.21;
            w.rod(a,q,0.033,BRASS,9);a=q;
        }
    }
    w.block(key,V(1.31,0.154,0.72),INK,2);
    w.block(key+Y*0.12,V(1.28,0.095,0.69),VERM,2);
    for i in 0..14 {w.rod(key+V(-1.1,0.222,i as f32*0.091-0.59),key+V(1.1,0.222,i as f32*0.091-0.59),0.022,BRICK,2);}
    w.control("Brake key",key+Y*0.21,0.65,4);
}

fn patches(w:&mut Art,t:Motion){
    let turn=(t.beat*PI).sin();
    let ink=[BLU,VERM,HONEY];
    let which=(t.u*3.).floor().min(2.) as usize;
    shot(w,t,tint([220,200,163],ink[which],0.37),V(-0.62+1.16*t.u,0.13,6.69),Y*(-0.281),1.29);
    for i in 0..3 {
        let a=0.39*(t.beat*PI+i as f32).sin();
        let x=flat(a);
        let z=x.cross(Y);
        let p=V(i as f32*2.17-2.17,0.17*turn,0.17);
        w.add(Kind::Box,p,x*0.63,Y*1.07,z*0.16,ink[i],11);
        gem(w,p+x*0.008+Y*1.07,p-x*0.008+Y*1.25,0.25,0.21,INK,11);
        for f in [-1.,1.] {
            bar(w,p+x*(f*0.52)+Y*0.8,p+x*(f*0.97)+Y*(0.41+0.207*f*turn),0.26,0.152,ink[i],11);
            w.rod(p+x*(f*0.17)-Y*0.89,p+x*(f*0.37)-Y*1.77+Z*(turn*f*0.31),0.167,INK,11);
        }
        let badge=p+Y*0.15+z*0.17;
        let col=if i==which{BONE}else{INK};
        for j in 0..(i+2) {
            let q=wheel(orbit(j,i+2)+t.u*TAU);
            gem(w,badge,badge+(x*q.0+Y*q.1)*0.52,0.144,0.021,col,11);
        }
        w.ball(badge+z*0.013,0.086,ink[(i+2)%3],11);
        w.control(["Snare print","Bass print","Chord print"][i],badge,0.43,i);
    }
}

fn beetle(w:&mut Art,t:Motion){
    let n=(t.u*8.).floor().min(7.);
    let jump=(PI*(t.u*8.).fract()).sin();
    let invert=(t.u-0.715).abs()<0.04;
    let fg=if invert{INK}else{MINT};
    shot(w,t,if invert{PEARL}else{[16,13,35]},Z*5.61,O,1.38);
    for i in 0..9 {
        let y=if i%3==1{-0.68}else{-1.14};
        let p=V((i as f32-4.)*0.712,y,0.);
        w.block(p,V(0.34,0.33,0.06),if (i as f32)<=n{PURPLE}else{BLU},2);
        glyph(w,p+V(-0.093,0.16,0.08),&[[0b010110010010111,0b111001111100111,0b111001111001111][i%3]],0.084,fg);
    }
    let x=(n-4.)*0.712;
    let p=V(x,0.21+(jump*4.).round()*0.14,0.12);
    for (j,row) in [0b10001,0b01010,0b11111,0b10101,0b11111,0b01110,0b11011].into_iter().enumerate(){
        for i in 0..5 {if row&(1<<i)!=0 {
            w.block(p+V(i as f32*0.131-0.262,0.392-0.131*j as f32,0.),V(0.066,0.066,0.094),if j==5{HONEY}else{fg},if j==5{4}else{2});
        }}
    }
    if jump>0.86 {star(w,p+Y*0.72,0.18,HONEY);}
    w.control("Lantern",p,0.42,3);
}

fn rewind(w:&mut Art,t:Motion){
    let reverse=at(t,0.46,0.54);
    let wobble=0.097*(TAU*t.beat).sin();
    shot(w,t,tint([121,45,37],[59,59,59],reverse),V(0.23+wobble,1.31,5.27+0.54*reverse),Y*0.03,1.34);
    floor(w,-1.03,tint([122,56,31],IRON,reverse),7);
    let p=V(0.24,-0.91,0.);
    w.rod(p-Y*0.08,p,0.99,PEARL,8);
    for j in 0..5{
        let q=p+Y*(0.172*j as f32)+X*(wobble*0.14*j as f32);
        w.rod(q,q+Y*0.172,0.866,if j%2==0{BONE}else{tint(BRICK,IRON,reverse)},8);
    }
    let top=p+Y*0.9+X*wobble*0.61;
    for j in 0..15 {
        let q=top+flat(orbit(j,15))*0.729;
        w.ball(q,0.143,BONE,8);
        if j%3==0{w.ball(q+Y*0.137,0.094,tint(VERM,DARK,reverse),8);}
    }
    flame(w,top+Y*0.43,t,0);
    for j in 0..12 {
        let plume=|v:f32|top+V((0.47-reverse)*v+0.154*v*(v*8.-TAU*t.u).sin(),0.71+v*0.63,0.054);
        let v=j as f32/12.;
        w.rod(plume(v),plume(v+0.084),0.013+0.024*v,STEEL,10);
    }
    for f in [-1.,1.] {
        let q=X*(f*(1.71+0.37*reverse))+Z*1.24;
        w.block(q,V(0.29,2.4,0.08),INK,6);
        for j in 0..14 {w.block(q+V(0.,j as f32*0.29-1.86,0.094),V(0.092,0.066,0.02),IRON,1);}
    }
    let roller=V(-1.36,-0.39,0.82);
    bar(w,roller-Z*0.112,V(-1.71-0.37*reverse,-0.39,1.19),0.071,0.054,STEEL,1);
    pin(w,roller,INK,t.beat*(1.-2.*reverse),0.32);
    w.control("Tracking roller",roller,0.34,4);
}

fn courtyard(w:&mut Art,t:Motion){
    let rift=at(t,0.31,0.39)-at(t,0.64,0.78);
    shot(w,t,[106,173,189],V(1.59-3.23*t.u,0.44,5.75),Y*(-0.03),1.27+0.27*rift);
    floor(w,-1.23,[123,130,143],2);
    for j in 0..21 {
        let p=V((seed(j)-0.5)*2.34*rift,j as f32*0.213-1.23,-1.49);
        w.block(p,V(5.1,0.105,0.067),[146,112,96],7);
        for i in 0..3 {
            w.block(p+V(i as f32*2.83-2.85,0.,0.079),V(0.73,0.094,0.016),
                if j%7<2{BONE}else if j%5==1&&rift>0.45{MINT}else{BLU},2);
        }
    }
    let pad=V(0.77,-0.03,-0.08);
    loop_xy(w,pad,1.16,0.037,MINT,4);
    for f in [-1.,1.] {w.rod(pad+V(-0.14,f*0.33,0.01),pad+X*0.31,0.049,MINT,4);}
    let jump=(PI*((t.u-0.42)/0.43).clamp(0.,1.)).sin();
    let p=V(-1.63+3.89*t.u,-0.13+0.48*jump,0.52);
    dancer(w,p,0.81,-0.83,CHERRY,INK,[V(-0.95,0.71,0.),V(0.89,0.39,0.01)],
        [V(-0.41,-0.98,0.),V(0.34,-0.94,0.04)]);
    let plank=p-Y*0.91;
    w.block(plank,V(0.68,0.052,0.203),HONEY,7);
    for f in [-1.,1.] {w.ball(plank+X*(f*0.41)-Y*0.101,0.092,INK,2);}
    w.control("Checkpoint",pad+Y*1.16,0.29,4);
}

fn fragrance(w:&mut Art,t:Motion){
    let repeat=t.u>0.6;
    let a=3.97*(1.-(1.-t.u).powi(4))+0.2*t.hits[4];
    let out=flat(a);
    let n=out.cross(Y);
    shot(w,t,[176,125,216],V(0.32,1.04,if repeat{4.11}else{6.5}),Y*(-0.14),1.28);
    floor(w,-1.21,[149,110,197],1);
    w.block(V(0.,0.04,-1.06),V(2.92,1.87,0.138),LILAC,2);
    w.block(V(0.,-0.03,-0.89),V(2.81,1.59,0.04),[50,32,104],6);
    w.block(V(0.,1.66,-0.89),V(2.81,0.139,0.04),BLU,2);
    for j in 0..16 {w.block(V(0.,-1.06+j as f32*0.147,-0.82),V(2.77,0.013,0.024),[205,125,214],4);}
    w.rod(Y*(-1.21),Y*(-0.75),1.04,STEEL,1);
    let p=V(0.,-0.13,0.09);
    w.add(Kind::Box,p,out*0.63,Y*0.66,n*0.32,[228,144,210],10);
    for i in 0..12 {
        let q=p+out*((i as f32-5.5)*0.11);
        for f in [-1.,1.] {w.rod(q+n*(0.32*f)-Y*0.63,q+n*(0.32*f)+Y*0.61,0.017,if i%3==0{BONE}else{LILAC},1);}
    }
    w.rod(p+Y*0.61,p+Y*0.84,0.24,BRASS,9);
    w.ellipsoid(p+Y*1.017,V(0.442,0.241,0.32),STEEL,1);
    star(w,p+V(0.23,1.09,0.27),0.16,PEARL);
    let cursor=V(1.13,-0.69+t.gain[4],-0.34);
    w.rod(V(1.13,-0.88,-0.43),V(1.13,0.77,-0.43),0.049,PEARL,1);
    w.block(cursor,V(0.16,0.091,0.092),BLUSH,8);
    w.control("Price slider",cursor,0.26,4);
}

fn dolphin(w:&mut Art,t:Motion){
    let rise=at(t,0.33,0.68);
    let c=if t.u<0.565{[22,214,220]}else{[240,79,177]};
    shot(w,t,tint(PURPLE,ORCHID,rise),V(-1.28+2.44*t.u,0.79,5.93),Y*0.06,1.33);
    w.rod(Z*(-3.12),Z*(-3.08),2.13,[194,109,141],4);
    for j in 0..6 {w.block(V(0.,-1.21+0.323*j as f32,-3.),V(2.6,0.049,0.02),PURPLE,2);}
    for i in 0..25 {
        let x=i as f32*0.32-3.8;
        let h=0.24*(x*2.41-TAU*t.u).sin();
        gem(w,V(x,-2.16,0.17),V(x+0.32,-0.33+h,0.17),0.296,0.48,c,10);
        w.ball(V(x+0.24,-0.62+h,0.51),0.174,PEARL,10);
    }
    let p=V(-1.31+2.53*t.u,-0.39+1.29*rise-0.73*at(t,0.71,0.99),-0.11);
    let v=wheel(0.92-1.45*rise);
    gem(w,p-v*1.18,p+v*0.78,0.381,0.349,[65,149,221],10);
    gem(w,p-v*0.59-Y*0.17,p+v*0.72-Y*0.08,0.167,0.26,PEARL,8);
    gem(w,p+v*0.57,p+v*1.11-Y*0.077,0.116,0.14,SKY,10);
    gem(w,p+Y*0.16,p+Y*0.77-v*0.49,0.123,0.119,SKY,8);
    gem(w,p+Z*0.28,p-v*0.37-Y*0.33+Z*0.36,0.095,0.075,BLU,8);
    for f in [-1.,1.] {gem(w,p-v*1.06,p-v*1.48+V(0.,0.09*f,0.53*f),0.176,0.099,SKY,10);}
    w.ball(p+v*0.39+Z*0.293,0.055,INK,8);
    for j in 0..18 {
        let q=V(seed(j)*6.41-3.21,(seed(j+72)*3.49+t.u).rem_euclid(3.49)-1.44,0.61);
        w.ball(q,0.039+0.071*seed(j+8),c,10);
    }
    w.control("Wave crest",p+v*0.39,0.41,3);
}

fn checkout(w:&mut Art,t:Motion){
    let u=(t.u*3.).fract();
    let train=t.u>=0.6667;
    shot(w,t,if train{[20,49,81]}else{[128,46,99]},V(0.19,0.12,5.92),O,1.53);
    for i in 0..14 {
        let x=(i as f32*0.82+if train{t.u*11.}else{0.}).rem_euclid(11.48)-5.74;
        let q=V(x,0.06,-1.53);
        w.block(q,V(0.38,2.11,0.12),if train{STEEL}else{[175,85,93]},2);
        for j in 0..4 {w.block(q+V(0.,0.89-j as f32*0.563,0.17),V(0.28,0.164,0.073),if train{BLU}else{[HONEY,CHERRY,JADE,BLUSH][j]},8);}
    }
    w.block(Z*(-0.43),V(1.78,1.51,0.18),[194,173,136],2);
    w.block(Z*(-0.21),V(1.53,1.21,0.16),INK,6);
    w.block(Z*(-0.03),V(1.41,1.083,0.028),if train{BLU}else{BRICK},10);
    if !train {
        let p=V(-0.27,0.14+0.081*(TAU*u).sin(),0.23);
        cameo(w,p,1.05,1.,SHELL,INK,at(t,0.08,0.23)-at(t,0.25,0.34));
        let grin=at(t,0.32,0.49);
        gem(w,p+V(0.168,-0.25+0.076*grin,0.339),p+V(0.315,-0.317,0.257),0.038,0.033,CHERRY,8);
        gem(w,p+V(0.315,-0.317,0.257),p+V(0.473,-0.299,0.133),0.035,0.037,CHERRY,8);
        w.ellipsoid(p-Y*0.86,V(0.61,0.31,0.141),JADE,11);
        bar(w,p+V(-0.36,0.51,0.08),p+V(0.79,0.53,0.06),0.064,0.21,HONEY,2);
    }else{
        w.block(V(0.,-0.58,0.12),V(0.99,0.058,0.132),STEEL,1);
        for f in [-1.,1.] {w.block(V(f*0.81,-0.82,0.11),V(0.069,0.27,0.12),STEEL,1);}
        w.block(V(0.11,0.62,0.09),V(0.84,0.079,0.081),MINT,4);
    }
    let scanner=V(0.,-0.96+1.92*u,0.77);
    w.rod(scanner-X*1.41,scanner+X*1.41,0.016,VERM,4);
    for i in 0..7 {
        let p=V(-0.79+i as f32*0.261,-1.319,0.04);
        w.block(p,V(0.087,0.054,0.096),if i==(u*7.) as usize{VERM}else{BONE},8);
    }
    w.control("Receipt strip",V(0.,-1.319,0.04),0.27,0);
}

fn tram(w:&mut Art,t:Motion){
    let close=at(t,0.31,0.51);
    shot(w,t,[101,72,151],V(0.13,0.41,6.12-0.72*close),V(0.017,0.041,0.),1.41);
    skyline(w,t,-2.19,1.,t.u*7.31,PURPLE,LAMP);
    floor(w,-1.29,OCEAN,1);
    cyclist(w,t,V(-1.22,-0.71,-0.07),0.90,[78,51,127],false);
    for h in [-1.25,1.38] {w.block(V(0.,h,0.94),V(4.07,0.083,0.086),STEEL,1);}
    let pane=V(4.44-2.86*close,0.,0.86);
    w.block(pane,V(1.18,1.34,0.073),[68,77,145],10);
    w.block(pane-X*1.21,V(0.063,1.35,0.17),INK,6);
    let p=pane+V(0.154,0.161,0.21);
    w.ellipsoid(p+V(0.077,-1.32,0.014),V(0.89,0.531,0.31),INK,11);
    for j in 0..4 {
        let q=p+V(0.24+j as f32*0.073,-0.38,0.066);
        gem(w,q-Y*0.67,q+Y*0.89,0.336,0.284,INK,11);
        gem(w,q-Y*0.63+Z*0.29,q+Y*0.43+Z*0.28,0.016,0.027,BLU,1);
    }
    cameo(w,p,1.11,-1.,[158,141,218],INK,0.14);
    for i in 0..3 {
        let a=p+V(0.081,-0.861-0.079*i as f32,0.085);
        w.ellipsoid(a,V(0.512+0.064*i as f32,0.107,0.319),if i==1{BLU}else{PURPLE},11);
    }
    for i in 0..7 {
        let q=V((i as f32*1.52-t.u*11.).rem_euclid(10.64)-5.32,1.14-0.21*(i%3) as f32,1.74);
        w.rod(q,q+X*0.64,0.012,if i%2==0{BLUSH}else{SKY},4);
    }
    let switch=V(-0.13,-1.19,1.06);
    w.block(switch,V(0.263,0.074,0.11),[242,144,112],8);
    w.control("Tram light",switch,0.23,2);
}

fn causeway(w:&mut Art,t:Motion){
    let dusk=at(t,0.64,0.76);
    shot(w,t,tint([121,38,121],[31,51,116],dusk),V(0.,0.61,5.27),V(0.,0.15,0.),1.17);
    floor(w,-1.23,tint([32,134,157],BLU,dusk),10);
    for j in 0..32 {
        let p=V((2.3+seed(j)*3.2)*if j%2==0{1.}else{-1.},-1.211,(8.7*seed(j+51)+1.62*t.u).rem_euclid(8.7)-5.6);
        w.rod(p,p+X*(0.12+seed(j+5)*0.51),0.019,[109,168,181],2);
    }
    w.rod(V(0.,1.4,-5.51),V(0.,1.4,-5.42),2.29,[253,124,71],4);
    for j in 0..7 {w.block(V(0.,-0.59+0.31*j as f32,-5.33),V(2.44,0.034,0.056),PURPLE,2);}
    skyline(w,t,-4.73,-0.84-dusk*1.77,0.,[35,19,63],CHERRY);
    for j in -2..=1 {w.block(V(0.,-1.16,j as f32*2.7),V(2.09,0.088,1.35),INK,6);}
    for f in [-1.,1.] {
        for j in -2..=1 {w.block(V(f*2.,-1.07,j as f32*2.7),V(0.043,0.027,1.35),ORCHID,4);}
        for j in 0..9 {
            let z=(1.04*j as f32+t.beat*1.37).rem_euclid(9.36)-5.46;
            w.block(V(f*1.37,-1.066,z),V(0.034,0.012,0.291),MINT,4);
        }
    }
    let p=V(0.07*(TAU*t.u).sin(),-0.62,0.39);
    w.block(p,V(1.13,0.263,0.69),[99,31,76],1);
    w.block(p+Y*0.29,V(0.83,0.23,0.47),INK,10);
    w.block(p+Y*0.497,V(0.871,0.057,0.51),CHERRY,2);
    for f in [-1.,1.] {
        let q=p+X*(0.86*f);
        let axle=q+V(f*0.119,-0.192,0.396);
        w.rod(axle-X*0.192,axle+X*0.192,0.26,[17,16,31],6);
        for j in 0..4 {
            let a=axle+Z*0.249+Y*(0.089-0.054*j as f32);
            w.rod(a-X*0.151,a+X*0.151,0.011,[84,64,92],2);
        }
        bar(w,q+V(f*0.253,0.17,0.67),q+V(-0.12*f,0.494,0.51),0.055,0.046,CHERRY,2);
        w.block(q+V(0.,-0.145,0.729),V(0.293,0.043,0.041),BRICK,2);
        for i in 0..3 {
            w.block(q+V(-0.14*f,i as f32*0.066,0.71),V(0.341,0.024,0.021),if i==1{VERM}else{CHERRY},4);
        }
        let gull=V(-2.44+5.25*t.u,0.86+0.18*t.u,-1.38);
        gem(w,gull,gull+V(0.34*f,0.21*(PI*t.beat).cos(),0.),0.036,0.072,PEARL,8);
    }
    let gate=p+Z*0.72;
    w.block(gate,V(0.206,0.092,0.03),BONE,4);
    w.control("Transmission",gate,0.28,1);
}

fn airfield(w:&mut Art,t:Motion){
    let close=(0.32..0.72).contains(&t.u);
    let visor=V(-0.96,0.21,0.76);
    let p=V(-2.71+5.32*t.u,1.13+0.22*(PI*t.u).sin(),-0.68);
    shot(w,t,[174,179,164],if close{V(-0.42,0.51,3.43)}else{V(0.19,0.62,6.42)},
        if close{visor}else{O},1.42);
    floor(w,-1.38,[101,104,69],11);
    for i in 0..15 {
        let q=V(i as f32*0.81-5.67,-1.29,-1.11);
        w.block(q,V(0.29,0.012,0.061),PEARL,8);
        if i%2==0{w.rod(q-Z*0.72,q-Z*0.72+Y*0.43,0.031,STEEL,1);}
    }
    let plane=|w:&mut Art,p:V,s:f32|{
        gem(w,p-X*0.96*s,p+X*0.96*s,0.093*s,0.102*s,PEARL,8);
        bar(w,p+V(0.24,-0.58,-1.32)*s,p+V(0.09,0.58,1.32)*s,0.142*s,0.039*s,STEEL,1);
        bar(w,p-X*0.77*s,p+V(-0.84,0.37,0.09)*s,0.117*s,0.039*s,BRICK,2);
    };
    if !close{plane(w,p,0.82);}
    w.ellipsoid(visor-Y*1.16,V(0.65,0.91,0.52),[65,77,65],11);
    for f in [-1.,1.] {
        let shoulder=visor+V(f*0.49,-0.968,0.02);
        gem(w,shoulder+Y*0.17,shoulder+V(0.16*f,-0.87,0.11),0.243,0.211,[79,96,79],11);
        w.block(shoulder+V(0.,-0.031,0.231),V(0.114,0.067,0.032),BRICK,11);
        w.rod(visor+V(0.043*f,-1.69,0.55),visor+V(0.069*f,-0.831,0.48),0.019,STEEL,1);
    }
    for i in 0..3 {w.rod(visor-Y*(0.78-i as f32*0.076),visor-Y*(0.724-i as f32*0.076),0.441,INK,6);}
    w.ball(visor,0.633,BONE,8);
    for i in 0..5 {w.ball(visor+V(-0.4+0.064*i as f32,0.279+i as f32*0.056,0.383),0.023,STEEL,1);}
    let dome=visor+V(0.162,0.,0.319);
    w.ellipsoid(dome,V(0.573,0.418,0.421),[31,51,64],10);
    if close{
        let x=(t.u-0.52)*1.63;
        let p=dome+V(x,0.035,0.43-0.47*x*x);
        // Foreshorten the reflected wing against the visor glass.
        gem(w,p-X*0.181,p+X*0.181,0.027,0.023,PEARL,1);
        bar(w,p+V(0.05,-0.141,0.017),p+V(0.013,0.146,-0.015),0.031,0.016,STEEL,1);
        bar(w,p-X*0.139,p+V(-0.17,0.071,0.),0.026,0.018,BRICK,2);
    }
    let rivet=visor+V(-0.42,0.04,0.416);
    pin(w,rivet,STEEL,t.u*PI,0.138);
    w.control("Projector rivet",rivet,0.25,2);
}

fn pod(w:&mut Art,t:Motion){
    shot(w,t,[8,11,30],V(-1.32+t.u*1.54,0.51,7.3-2.67*t.u),V(-0.28,0.17,0.),1.22);
    stars(w,t,61,-4.2,PEARL);
    let ship=V(0.99,0.52,-1.69);
    let up=V(-0.37,0.91,-0.16).unit();
    let side=V(0.91,0.37,0.).unit();
    arc(w,ship,side*1.86,up*1.86,0.,TAU,0.137,STEEL,1,39);
    for j in 0..12 {
        let v=up*orbit(j,12).cos()+side*orbit(j,12).sin();
        w.block(ship+v*1.85,V(0.132,0.129,0.19),if j%3==0{LAMP}else{IRON},if j%3==0{4}else{6});
    }
    w.ball(ship-Z*0.68,0.68,LAMP,4);
    w.ball(ship-Z*0.4+X*(2.76*t.u-1.39),0.72,[22,26,47],0);
    let p=V(-1.38,-0.24,0.42);
    w.ellipsoid(p,V(0.91,0.72,0.69),BONE,8);
    let glass=p+V(0.12,0.,0.44);
    w.rod(glass,glass+Z*0.26,0.48,INK,6);
    loop_xy(w,glass+Z*0.26,0.399,0.052,BRASS,9);
    w.rod(glass+Z*0.21,glass+Z*0.26,0.366,[205,97,36],4);
    w.rod(glass+Z*0.27-Y*0.35,glass+Z*0.27+Y*0.35,0.026,INK,6);
    for i in 0..6 {w.rod(p+X*0.57,p+V(0.67,i as f32*0.082-0.23,0.),0.027,IRON,1);}
    let a=V(-4.,0.97,1.74);let b=V(4.,-0.84,1.37);
    w.rod(a,b,0.012,IRON,1);
    let q=a.mix(b,at(t,0.2,0.77));
    bar(w,q-X*0.16,q+X*0.16,0.144,0.186,PAINT,2);
    w.control("Pod range",glass+Z*0.29,0.42,4);
}

fn rainstop(w:&mut Art,t:Motion){
    let dip=at(t,0.36,0.53)-at(t,0.67,0.91);
    shot(w,t,[19,22,44],V(-1.3+2.6*t.u,0.84-2.16*dip,5.51),V(0.12,0.03-0.37*dip,0.),1.25);
    floor(w,-1.91,[40,56,71],1);
    for j in 0..3 {
        let p=V(0.,1.71+j as f32*0.61,-1.03*j as f32);
        w.block(p,V(8.,0.106,0.71),IRON,6);
        for i in 0..8 {
            let r=p+V(i as f32*1.61-5.75,-0.19,0.67);
            w.block(r,V(0.46,0.036,0.047),if i%3==0{CHERRY}else{COOL},4);
        }
    }
    for f in [-1.,1.] {w.block(V(f*1.71,0.03,0.),V(0.174,1.81,0.34),IRON,5);}
    w.block(Y*(-0.71),V(2.31,0.139,0.94),STEEL,6);
    let p=V(0.,0.55,0.18);
    w.block(p,V(1.48,0.65,0.131),INK,6);
    for i in 0..9 {
        let q=p+V(0.39,0.46-i as f32*0.11,0.144);
        w.block(q,V(0.53+seed(i)*0.29,0.021,0.017),if i%4==0{LAMP}else{JADE},4);
    }
    for f in [-1.,1.] {
        let q=V(-0.96+0.16*(TAU*t.u).cos(),if f<0.{-1.42+0.71*dip}else{0.5},if f<0.{0.94}else{0.36});
        let c=if f<0.{JADE}else{MINT};
        for s in [-1.,1.] {w.rod(q+V(-0.13,0.2*s,0.),q+X*0.16,0.041,c,4);}
        if f>0.{w.control("Direction",q,0.32,1);}
    }
    for j in 0..83 {
        let q=V(8.*seed(j)-4.,(seed(j+30)*5.-3.2*t.beat).rem_euclid(5.)-2.4,0.51+1.23*seed(j+37));
        w.rod(q,q+V(0.048,0.22,0.),0.007,[112,163,187],1);
    }
}

fn courier(w:&mut Art,t:Motion){
    let rush=at(t,0.57,0.72);
    shot(w,t,[30,19,43],V(-0.49-rush*2.7,0.32+1.48*t.u,6.73-2.21*rush),V(-0.15,0.06,0.),1.31);
    floor(w,-1.28,[39,27,51],1);
    skyline(w,t,-3.72,1.46,-3.*t.u-3.*rush,[59,33,78],CHERRY);
    for j in 0..5 {
        let p=V((j as f32*3.1-3.1*t.u-3.1*rush).rem_euclid(15.5)-7.2,1.53,-1.32);
        w.rod(p-Y*2.81,p,0.052,INK,6);
        w.block(p,V(0.172,0.41,0.162),INK,6);
        w.ball(p+V(0.,0.23,0.174),0.118,VERM,4);
        w.block(p-Y*2.79,V(0.062,0.014,0.85),CHERRY,4);
    }
    let p=V(0.29,-0.61,0.);
    cyclist(w,t,p,1.,[89,27,45],true);
    for j in 0..16 {
        let q=V((j as f32*1.4-t.beat*1.1).rem_euclid(12.)-6.,-1.211,1.01+seed(j)*0.41);
        w.rod(q,q+X*(0.22+0.43*rush),0.021,LAMP,4);
    }
    w.control("Brake lever",p+V(0.74,0.97,0.16),0.29,0);
}

fn lobby(w:&mut Art,t:Motion){
    let rise=at(t,0.19,0.56);
    let fade=at(t,0.66,0.85);
    shot(w,t,[65,33,24],V(-0.37+1.93*fade,0.39,4.32+2.17*fade),V(-0.44+0.67*fade,0.07,0.),1.48);
    floor(w,-1.49,[67,33,29],7);
    for i in 0..9 {
        let p=V(i as f32*0.78-3.41,0.63,-2.14);
        w.block(p,V(0.37,2.1,0.15),[104,52,29],7);
        w.block(p+Z*0.17,V(0.028,2.1,0.019),BRASS,9);
    }
    for i in 0..15 {
        let p=V((i%5) as f32*0.46+0.42,0.36+(i/5) as f32*0.39,-1.86);
        w.block(p,V(0.201,0.161,0.037),INK,6);w.ball(p+Z*0.048,0.027,BRASS,9);
    }
    w.block(V(1.47,-0.79,-0.72),V(1.73,0.73,0.53),TEA,7);
    w.block(V(1.47,-0.08,-0.72),V(1.8,0.048,0.61),BRASS,9);
    w.ellipsoid(V(1.65,0.018,-0.36),V(0.29,0.19,0.26),BRASS,9);
    let tank=V(-1.09,-0.079,0.36);
    let water=tank+Y*(1.102+0.149*t.gain[3].min(1.39));
    w.block(tank+Z*(-0.17),V(0.99,1.33,0.16),[144,77,27],10);
    w.block(tank-Y*0.991,V(1.11,0.481,0.54),[78,39,26],7);
    if fade<0.94{
        let face=tank+V(0.064,-0.54+rise*0.843-2.1*fade,0.14);
        cameo(w,face,0.98,-1.,[177,94,48],[49,23,19],1.-rise);
    }
    for f in [-1.,1.] {w.block(tank+X*(f*0.99)+Z*0.46,V(0.037,1.27,0.048),BRASS,9);}
    w.block(water+Z*0.59,V(1.04,0.021,0.051),HONEY,4);
    for i in 0..39 {
        let q=tank+V(seed(i)*1.76-0.88,(seed(i+53)*1.64+t.u).rem_euclid(1.51)-0.78,0.57);
        w.ball(q,0.016+0.039*seed(i+69),LAMP,10);
    }
    let x=2.83-6.*at(t,0.04,0.45);
    if x> -3.1 {w.ellipsoid(V(x,-0.3,1.33),V(0.26,2.07,0.041),INK,6);}
    w.control("Water line",water+Z*0.58,0.35,3);
}

pub(super) fn build(id:u32,w:&mut Art,t:Motion){
    let scene:fn(&mut Art,Motion)=match id {
        2=>harvest,3=>moonmoth,4=>drawer,5=>pineglass,6=>shoreline,7=>roof,8=>surf,
        9=>letter,10=>lastbus,11=>folio,12=>archive,13=>latch,14=>ballet,15=>coquette,
        16=>valentine,17=>baton,18=>blueglass,19=>flashback,20=>ritual,21=>apricot,
        22=>playroom,23=>cuffs,24=>clamshell,25=>ember,26=>papertwins,27=>foldstage,
        28=>rootdance,29=>tailor,30=>fox,31=>phosphor,32=>bumper,34=>metro,35=>salon,
        36=>brake,37=>patches,38=>beetle,39=>rewind,40=>courtyard,41=>fragrance,
        42=>dolphin,43=>checkout,44=>tram,45=>causeway,46=>airfield,47=>pod,
        48=>rainstop,49=>courier,50=>lobby,_=>return,
    };
    scene(w,t);
}
