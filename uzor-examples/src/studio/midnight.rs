//! The second half of the short-form atlas. Positions are constructed at
//! source time, with the control attached to the part that the camera follows.
use super::*;

const O: V = V(0.,0.,0.);
const INK: Color = [18,18,29];
const EBONY: Color = [43,35,46];
const PEWTER: Color = [121,139,153];
const PEARL: Color = [237,235,220];
const BONE: Color = [241,216,169];
const BRASS: Color = [223,150,56];
const WINE: Color = [125,26,48];
const SALMON: Color = [251,81,62];
const PINK: Color = [255,53,151];
const LEMON: Color = [255,220,67];
const MINT: Color = [92,248,184];
const LIME: Color = [166,255,42];
const TEAL: Color = [15,123,128];
const SKY: Color = [101,209,255];
const INDIGO: Color = [44,41,108];
const LILAC: Color = [177,116,253];
const TWO: [f32;2] = [-1.,1.];

fn ease(x:f32) -> f32 { let u=x.clamp(0.,1.); u*u*(3.-2.*u) }
fn blend(c:Color,d:Color,f:f32) -> Color {
    std::array::from_fn(|i| (c[i] as f32+(d[i] as f32-c[i] as f32)*f.clamp(0.,1.)) as u8)
}
fn xy(a:f32) -> V { V(a.cos(),a.sin(),0.) }
fn xz(a:f32) -> V { V(a.cos(),0.,a.sin()) }
fn aim(w:&mut Art,t:Motion,at:V,az:f32,pitch:f32,height:f32) {
    let a=az+t.turn*0.56;
    let eye=V(a.sin()*pitch.cos(),pitch.sin(),a.cos()*pitch.cos());
    w.camera(at+eye*(height*1.15),at,1.15);
}
fn face(w:&mut Art,p:V,r:f32,h:f32,c:Color,m:u8) {
    w.rod(p-Z*h,p+Z*h,r,c,m);
}
fn plate(w:&mut Art,p:V,r:f32,h:f32,c:Color,m:u8) {
    w.rod(p-Y*h,p+Y*h,r,c,m);
}
fn beam(w:&mut Art,p:V,q:V,width:f32,depth:f32,c:Color,m:u8) {
    let dir=(q-p).unit();
    if dir==O { return; }
    let right=dir.cross(if dir.2.abs()<0.96 {Z}else{Y}).unit();
    w.add(Kind::Box,(p+q)*0.5,right*width,(q-p)*0.5,right.cross(dir)*depth,c,m);
}
fn stroke(w:&mut Art,points:&[V],r:f32,c:Color,m:u8) {
    for pair in points.windows(2) { w.rod(pair[0],pair[1],r,c,m); }
}
fn curve(w:&mut Art,p:V,q:V,end:V,r:f32,c:Color,m:u8) {
    let mut last=p;
    for i in 1..=10 {
        let f=i as f32*0.1;
        let next=p.mix(q,f).mix(q.mix(end,f),f);
        w.rod(last,next,r,c,m);
        last=next;
    }
}
fn arc(w:&mut Art,p:V,r:f32,start:f32,span:f32,tube:f32,c:Color,m:u8) {
    for i in 0..14 {
        let a=start+i as f32*span/14.;
        w.rod(p+xy(a)*r,p+xy(a+span/14.)*r,tube,c,m);
    }
}
fn floor(w:&mut Art,c:Color,m:u8) {
    // Split the ground into depth bands for the software camera's near plane.
    for i in -4..=3 {
        for j in -1..=1 {
            w.block(V(7.*j as f32,-0.115,2.4*i as f32),V(3.5,0.115,1.2),c,m);
        }
    }
}
fn slat(w:&mut Art,p:V,u:V,h:V,c:Color,m:u8) {
    w.add(Kind::Box,p,u*h.0,Y*h.1,u.cross(Y)*h.2,c,m);
}
fn keycap(w:&mut Art,p:V,rad:f32,gain:f32,color:Color) {
    face(w,p,rad,0.07,INK,6);
    face(w,p+Z*0.084,rad*0.86,0.037,color,9);
    face(w,p+Z*0.131,rad*0.65,0.014,EBONY,1);
    let point=xy(3.88-4.62*gain);
    w.rod(p+point*(rad*0.22)+Z*0.153,p+point*(rad*0.72)+Z*0.153,0.015,PEARL,4);
}
fn mic(w:&mut Art,p:V,k:f32,c:Color) {
    w.rod(p-Y*(0.49*k),p,0.055*k,INK,6);
    w.rod(p-Y*(0.16*k),p-Y*(0.10*k),0.075*k,c,9);
    w.ellipsoid(p,V(0.115,0.144,0.115)*k,PEWTER,5);
    w.rod(p-Y*(0.012*k),p+Y*(0.012*k),0.117*k,c,1);
}

enum Cut { Visor, Earphones, Mantle, Crest, Cap, Hardhat, Band, Stage }

// Jointed display figures have carved visors instead of painted eyes.
// Hand goals are expressed in local coordinates relative to the foot line.
fn figure(w:&mut Art,cut:Cut,p:V,k:f32,coat:Color,mask:Color,lean:f32,step:f32,hands:[V;2]) -> V {
    let point=|u:V| p+u*k;
    let hip=V(0.,0.99-0.11*step.abs(),0.);
    let neck=hip+V(lean,0.72,0.03);
    let up=(neck-hip).unit();
    let across=up.cross(Z);
    let head=neck+Y*0.24;
    w.add(Kind::Sphere,point(hip.mix(neck,0.55)),across*(0.31*k),up*(0.448*k),Z*(0.205*k),coat,11);
    w.ellipsoid(point(hip),V(0.254,0.153,0.176)*k,INK,11);
    w.rod(point(neck-Y*0.14),point(head),0.112*k,EBONY,1);
    w.ellipsoid(point(head),V(0.204,0.261,0.211)*k,mask,8);
    let screen=point(head+V(lean*0.22,0.009,0.112));
    w.ellipsoid(screen,V(0.198,0.128,0.145)*k,INK,6);
    let lamp=point(head+V(lean*0.25,0.068,0.23));
    w.ellipsoid(lamp,V(0.117,0.012,0.026)*k,PEARL,1);
    let dome=point(head);
    match cut {
        Cut::Visor=>{}
        Cut::Earphones=>{
            for side in TWO {
                let muff=dome+X*(0.208*side*k);
                w.ellipsoid(muff,V(0.077,0.141,0.129)*k,coat,2);
                w.rod(muff,muff+X*(side*0.087*k),0.083*k,BRASS,1);
            }
            arc(w,dome,0.241*k,0.15,2.84,0.027*k,EBONY,11);
        }
        Cut::Mantle=>{
            w.ellipsoid(dome+V(0.,0.042,-0.067)*k,V(0.298,0.326,0.277)*k,coat,11);
            w.ellipsoid(dome-Y*(0.194*k),V(0.292,0.128,0.235)*k,coat,11);
            for s in TWO {
                let shoulder=point(neck+X*(0.259*s)-Y*0.117);
                w.ellipsoid(shoulder,V(0.24,0.155,0.249)*k,mask,1);
            }
        }
        Cut::Crest=>{
            for i in -3..=3 {
                let a=0.31*i as f32;
                let ray=V(0.,a.cos(),a.sin());
                w.rod(dome+ray*(0.205*k),dome+ray*(0.429*k),0.055*k,WINE,11);
            }
            for s in TWO {
                let cheek=dome+V(s*0.146,-0.076,0.164)*k;
                beam(w,cheek,cheek-Y*(0.154*k),0.039*k,0.046*k,mask,9);
            }
        }
        Cut::Cap=>{
            w.ellipsoid(dome+Y*(0.171*k),V(0.256,0.157,0.239)*k,coat,11);
            w.ellipsoid(dome+V(-0.053,0.14,0.208)*k,V(0.238,0.033,0.171)*k,coat,11);
            face(w,dome+V(0.,0.22,0.221)*k,0.049*k,0.012*k,mask,8);
        }
        Cut::Hardhat=>{
            w.ellipsoid(dome+Y*(0.154*k),V(0.241,0.184,0.236)*k,BRASS,2);
            plate(w,dome+V(0.,0.13,0.027)*k,0.273*k,0.027*k,LEMON,2);
            w.ellipsoid(dome+Y*(0.177*k),V(0.04,0.18,0.224)*k,LEMON,2);
            w.block(point(neck-Y*0.33+Z*0.213),V(0.252,0.039,0.018)*k,LEMON,3);
        }
        Cut::Band=>{
            plate(w,dome+Y*(0.126*k),0.221*k,0.033*k,coat,11);
            for i in -2..=2 {
                let t=i as f32;
                w.ball(dome+V(0.086*t,0.241-0.026*t*t,-0.017)*k,0.105*k,EBONY,11);
            }
            for side in TWO {
                let shoulder=point(neck+X*(0.259*side)-Y*0.117);
                w.ellipsoid(shoulder,V(0.155,0.145,0.154)*k,coat,11);
            }
        }
        Cut::Stage=>{
            for i in -3..=3 {
                let f=i as f32*0.063;
                w.ellipsoid(dome+V(f,0.227-0.36*f.abs(),-0.025)*k,V(0.089,0.165,0.214)*k,coat,11);
            }
            for side in TWO {
                let temple=dome+V(0.167*side,0.003,0.138)*k;
                w.rod(temple,temple+V(0.153*side,0.108,-0.052)*k,0.034*k,BRASS,9);
            }
        }
    }
    for (i,s) in TWO.into_iter().enumerate() {
        let shoulder=neck+across*(s*0.258)-Y*0.117;
        let hand=hands[i];
        let elbow=shoulder.mix(hand,0.47)+V(s*0.123,-0.13,-0.086);
        w.rod(point(shoulder),point(elbow),0.10*k,coat,11);
        w.ball(point(shoulder),0.106*k,coat,11);
        w.ball(point(elbow),0.095*k,EBONY,2);
        w.rod(point(elbow),point(hand),0.081*k,coat,11);
        w.ellipsoid(point(hand),V(0.089,0.108,0.086)*k,mask,8);
        let ankle=V(s*(0.19+0.16*step.abs()),0.124+(0.19*step*s).max(0.),s*0.26*step);
        let knee=hip.mix(ankle,0.5)+V(s*0.083,0.,0.09+0.18*step.abs());
        w.rod(point(hip+X*(0.117*s)),point(knee),0.126*k,coat,11);
        w.rod(point(knee),point(ankle),0.092*k,INK,11);
        w.ellipsoid(point(ankle+V(0.,-0.033,0.075)),V(0.108,0.083,0.194)*k,EBONY,6);
    }
    point(head)
}
fn crowd(w:&mut Art,p:V,count:u32,spacing:f32,k:f32,c:Color,u:f32) {
    for i in 0..count {
        let x=(i as f32-(count-1) as f32*0.5)*spacing;
        let size=k*(0.87+0.28*noise(i*117));
        let base=p+V(x,size*(1.12+0.09*(u*TAU+2.*x).sin()),0.15*noise(i*53));
        w.ellipsoid(base,V(0.31,0.53,0.2)*size,c,11);
        w.ellipsoid(base+Y*(0.65*size),V(0.172,0.216,0.188)*size,blend(c,BONE,0.28),8);
        for side in TWO {
            let ankle=p+V(x+side*0.153*size,0.029,0.15*noise(i*53));
            w.rod(base+V(0.101*side,-0.297,0.)*size,ankle,0.091*size,blend(c,INK,0.43),11);
            let at=base+V(0.235*side,0.31,0.)*size;
            w.rod(at,at+V(0.19*side,0.43+0.28*(TAU*u+x).sin(),0.11)*size,0.075*size,c,11);
        }
    }
}

// S052–060. Large shifts of scale, with the cut anchored to a mechanical detail.
fn harbour(w:&mut Art,t:Motion) {
    let lift=ease((t.u-0.15)*2.1);
    let boxfall=ease((t.u-0.76)*5.);
    w.room([28,43,78]); floor(w,[56,78,97],5);
    for i in 0..7 {
        let x=i as f32*1.54-4.6;
        let y=1.+noise(i)*1.3;
        w.block(V(x,y,-3.6),V(0.749,y,0.63),[52,65,108],6);
        for j in -2i32..=2 {w.block(V(x+j as f32*0.26,y,-2.945),V(0.032,y,0.029),[81,104,144],1);}
        w.block(V(x,y*2.,-2.91),V(0.32,0.021,0.022),MINT,4);
    }
    let p=V(-0.74,2.38-0.12*lift,0.04);
    for s in TWO {
        let hip=p+X*(s*0.43)-Y*0.47;
        let knee=V(-0.76+s*0.83,1.04,0.52);
        let foot=V(-0.71+s*0.94,0.22,-0.04);
        w.block(foot,V(0.46,0.19,0.69),INK,6);
        for (u,v) in [(hip,knee),(knee,foot)] {
            beam(w,u,v,0.24,0.31,[60,139,79],2);
            w.rod(u+Z*0.34,v+Z*0.34,0.066,PEWTER,1);
        }
        face(w,knee,0.252,0.36,INDIGO,2);
        face(w,knee+Z*0.369,0.117,0.012,LIME,4);
        w.block(p+X*(s*0.7),V(0.28,0.44,0.55),[106,186,37],2);
        w.block(p+V(s*0.7,0.21,0.56),V(0.23,0.081,0.017),LEMON,3);
    }
    w.block(p,V(0.49,0.57,0.44),INDIGO,6);
    let eye=p+V(0.,0.53,0.39);
    w.ellipsoid(eye,V(0.4,0.265,0.318),[105,165,44],2);
    face(w,eye+Z*0.23,0.177,0.09,INK,1);
    face(w,eye+Z*0.34,0.123,0.04,LIME,4);
    let hub=p+V(0.12,-0.073,0.52);
    keycap(w,hub,0.36,t.gain[1],BRASS);
    w.control("Winch",hub+Z*0.15,0.35,1);
    let tip=V(1.35,2.81+0.14*lift,0.01);
    beam(w,p+X*0.57,tip,0.11,0.21,LEMON,3);
    face(w,tip,0.21,0.26,BRASS,1);
    let hook=V(1.35,0.72+1.29*lift,0.16);
    w.rod(tip+Z*0.15,hook,0.042,BONE,1);
    arc(w,hook,0.122,2.,4.18,0.033,BRASS,9);
    w.block(hook-Y*(0.257+1.4*boxfall),V(0.21,0.123,0.15),SALMON,2);
    figure(w,Cut::Hardhat,V(0.61,0.,0.96),0.31,BRASS,BONE,-0.09,0.24,[V(-0.3,1.3,0.26),V(0.59,1.85,0.1)]);
    if t.u<0.2 { w.control("Load eye",eye+Z*0.36,0.16,1); aim(w,t,eye,-0.27+t.u,0.05,1.14); }
    else { aim(w,t,V(0.06,1.58-0.17*boxfall,0.),0.43-0.72*t.u,0.12,4.21-0.18*boxfall); }
}

fn relay(w:&mut Art,t:Motion) {
    w.room([6,20,19]);
    let plug=ease((t.u-0.22)*4.);
    let flash=ease((t.u-0.49)*20.);
    w.block(V(0.68,1.5,-0.38),V(1.83,1.3,0.23),[35,63,61],6);
    for j in 0..4 {
        for i in 0..7 {
            let p=V(-0.68+0.46*i as f32,0.6+0.49*j as f32,-0.1);
            face(w,p,0.133,0.067,BRASS,9);
            face(w,p+Z*0.079,0.091,0.022,INK,6);
            w.block(p+V(0.142,0.147,0.05),V(0.056,0.018,0.02),if j==2&&i==4&&flash>0.5{MINT}else{TEAL},4);
        }
    }
    for i in 0..5 {
        let p=V(-0.68+0.46*i as f32,2.07,0.08);
        curve(w,p,V(-0.18+i as f32*0.47,-0.55,0.61),p+V(0.46,-0.49,0.02),0.036,[46,181,137],10);
    }
    let socket=V(1.16,1.58,0.04+1.36*(1.-plug));
    curve(w,V(-0.21,0.6,0.04),V(0.48,-0.18,1.21),socket+Z*0.26,0.044,PEARL,8);
    face(w,socket,0.109,0.22,MINT,1);
    w.control("Patch",socket+Z*0.19,0.22,3);
    let head=figure(w,Cut::Earphones,V(-1.73,0.,0.31),1.,[174,203,187],PEARL,0.14-0.23*flash,0.12,[V(-0.26,1.+0.47*flash,0.32),V(0.6,1.3+0.44*flash,0.23)]);
    face(w,head+Z*0.26,0.079,0.014,blend(TEAL,MINT,flash),4);
    let light=V(1.17,2.47,-0.05);
    w.block(light,V(0.55,0.103,0.08),blend(INK,MINT,flash),4);
    if t.u<0.31 {w.control("Reply lamp",head+Z*0.26,0.122,3); aim(w,t,head+X*0.48,-0.12,0.04,1.8+t.u*4.);}
    else if t.u<0.746 {aim(w,t,V(0.19+plug*0.36,1.41,0.2),-0.53+0.56*t.u,0.27,3.54-1.42*flash);}
    else {w.control("Reply lamp",head+Z*0.26,0.122,3); aim(w,t,head+X*(1.15-t.u),0.26*(1.-t.u),0.06,2.27-t.u);}
}

fn night_class(w:&mut Art,t:Motion) {
    w.room(PEARL);
    let stroke_t=ease(t.u*1.95);
    let shock=ease((t.u-0.6)*11.);
    let chalk=V(-1.93+2.84*stroke_t,1.53+0.42*(stroke_t*TAU).sin(),0.25);
    w.block(V(-0.47,1.5,0.),V(2.07,1.12,0.064),INK,6);
    for i in 0..4 {
        let p=V(-1.77+i as f32*0.88,2.23,0.094);
        w.block(p,V(0.43,0.2,0.03),[PINK,LEMON,MINT,SKY][i],2);
        for j in 0..=i {w.block(p+V(-0.16+0.11*j as f32,0.,0.045),V(0.031,0.123,0.027),INK,0);}
    }
    for i in 1..=24 {
        let a=(i-1) as f32/24.;
        if a>=stroke_t {break;}
        let pt=|u:f32| V(-1.93+2.84*u,1.53+0.39*(u*TAU).sin(),0.115);
        w.rod(pt(a),pt(a+0.042),0.044,PEARL,4);
    }
    let hand=chalk+V(0.41,-0.26,0.27);
    let feet=V(chalk.0+0.923,0.,0.42);
    let stride=(TAU*stroke_t*3.).sin();
    let head=figure(w,Cut::Visor,feet,1.07,INK,PEARL,-0.19+0.33*shock,0.62*stride,
        [(hand-feet)*0.935,V(0.38+0.27*shock,1.2+0.887*shock,0.28)]);
    w.ellipsoid(head+V(-0.12,0.164,-0.09),V(0.204,0.135,0.164),EBONY,11);
    w.ellipsoid(head+V(-0.217,0.25,-0.11),V(0.115,0.12,0.134),INK,11);
    w.rod(chalk,hand,0.067,SALMON,2);
    w.control("Marker",hand,0.174,3);
    for i in 0..15 {
        let a=i as f32*0.418;
        let v=xy(a);
        w.rod(head+v*0.45,head+v*(0.47+shock*(0.45+noise(i)*0.54)),0.015,INK,0);
    }
    for i in 0..4 {
        let at=V(-1.89+i as f32*1.11,0.34,1.4+0.21*shock);
        w.ellipsoid(at,V(0.39,0.32,0.28),EBONY,11);
        w.ball(at+Y*0.27,0.212,INK,8);
    }
    aim(w,t,V(0.10+shock*1.12,1.54,0.12),-0.09,0.07,3.39-0.78*shock);
}

fn keeper(w:&mut Art,t:Motion) {
    w.room([8,24,28]);
    let lift=ease((t.u-0.16)*1.47);
    for i in -4..=4 {
        let x=i as f32*0.87;
        w.rod(V(x,-0.1,-2.),V(x,3.6,-2.),0.044,[42,86,75],1);
        w.rod(V(x,3.6,-2.),V(0.,5.,-2.),0.038,[81,125,105],1);
    }
    for i in 0..52 {
        let p=V((noise(i*87)-0.5)*7.,noise(i*177)*3.,-1.-noise(i)*0.61);
        let u=xy(noise(i*19)*2.6);
        w.add(Kind::Sphere,p,u*0.41,Z.cross(u)*0.111,Z*0.061,[18,81,58],2);
    }
    let face_pos=figure(w,Cut::Stage,O,1.15,[40,34,61],BONE,0.06,0.36,[V(-0.49,1.11,0.44),V(0.62,1.52,0.38)]);
    for s in TWO {
        let root=V(0.25*s,1.66,-0.16);
        for i in 0..14 {
            let f=i as f32/13.;
            let u=xy(0.79-0.98*f+0.17*(TAU*t.u).sin());
            let v=V(u.0*s,u.1,0.);
            let len=1.09-0.48*f;
            w.add(Kind::Sphere,root+v*len+Y*(0.47-0.95*f),v*(len+0.09),Z.cross(v)*0.168,Z*0.092,
                blend([23,46,49],[103,147,134],1.-f),1);
        }
    }
    let lantern=V(0.72,1.56,0.44);
    for y in [-0.29,0.29] {plate(w,lantern+Y*y,0.236,0.043,BRASS,9);}
    w.ellipsoid(lantern,V(0.161,0.265,0.161),blend(SALMON,SUNSET,lift),4);
    w.control("Beacon",lantern,0.26,2);
    for i in 0..18 {
        let u=(lift-0.23*noise(i)).max(0.);
        let side=if i%2==0 {-1.}else{1.};
        let close=ease((u-0.61)*5.);
        let x=side*(0.35+0.24*noise(361*i))+0.09;
        w.ball(V(0.713*(1.-close)+x*close,1.58+u*(0.65+0.51*noise(73*i)),0.43+noise(i*8)*0.21),0.016+0.009*t.hits[2],BRASS,4);
    }
    aim(w,t,V(0.,1.42,0.).mix(face_pos,lift*0.92),-0.6+0.78*t.u,0.09,3.76-2.26*lift);
}
const SUNSET: Color=[255,196,108];


fn opera(w:&mut Art,t:Motion) {
    w.room([28,12,23]);
    let vanish=ease((t.u-0.51)*8.);
    let flare=1.-ease(t.u*3.);
    for i in 0..7 {
        let f=i as f32;
        w.block(V(0.,-0.13+0.18*f,-0.59*f),V(4.,0.13,0.3),[72,23,41],11);
        w.block(V(0.,-0.02+0.18*f,0.3-0.59*f),V(4.,0.021,0.021),BRASS,9);
        for x in [-2.4,-1.7,1.3,2.] {
            w.block(V(x,0.52+0.18*f,-0.59*f),V(0.31,0.28,0.099),WINE,11);
            w.block(V(x,0.26+0.18*f,0.12-0.59*f),V(0.305,0.09,0.207),SALMON,11);
        }
    }
    beam(w,V(-0.83,0.71,1.),V(-0.83,2.1,-3.6),0.062,0.062,BRASS,9);
    let at=V(-0.07,0.,0.26);
    if vanish<0.98 {
        let head=figure(w,Cut::Visor,at,1.,INK,BONE,-0.13,0.28,[V(-0.56,1.08,0.22),V(0.32,1.31,0.45)]);
        for s in TWO {
            let p=head+V(0.126*s,0.031,0.243);
            face(w,p,0.126,0.041,BRASS,9);
            face(w,p+Z*0.047,0.104,0.019,blend([65,33,48],[169,85,58],flare),10);
            let reflection=p+V((flare-0.5)*0.084,0.,0.069);
            w.rod(reflection+V(-0.046,-0.036,0.),reflection+V(0.041,0.045,0.),0.008,BONE,4);
        }
    }
    let punch=V(0.25,1.29,0.89);
    for s in TWO { beam(w,punch-X*0.17,punch+V(0.16,0.095*s*(1.-t.hits[0]),0.),0.042,0.07,BRASS,9); }
    w.control("Punch",punch,0.19,0);
    aim(w,t,V(-0.17,1.92,0.49).mix(V(0.26,1.05,-0.64),vanish),-0.08+0.37*t.u,0.07,1.75+2.72*vanish);
}

fn captains(w:&mut Art,t:Motion) {
    w.room([15,31,76]); floor(w,[31,67,113],5);
    let answer=ease((t.u-0.46)*14.);
    for s in TWO {
        let p=V(s*1.49,0.,-0.19);
        let rise=if s<0. {1.-answer} else {answer};
        let phone=p+V(s*(0.29-0.161*rise),1.38+rise*0.33,0.32-0.149*rise);
        let grip=(phone-p)*(1./0.97);
        let off=V(-s*0.41,1.22+0.204*rise,0.32);
        let hands=if s<0. {[grip,off]}else{[off,grip]};
        let head=figure(w,Cut::Visor,p,0.97,[28,53,102],PEWTER,-0.14*s,0.24,hands);
        w.ellipsoid(head+Y*0.206,V(0.26,0.096,0.24),PEARL,11);
        w.ellipsoid(head+V(0.,0.138,0.139),V(0.247,0.034,0.186),INK,6);
        face(w,head+V(0.,0.221,0.218),0.049,0.021,BRASS,9);
        w.rod(phone-Y*0.26,phone+Y*0.23,0.071,TEAL,2);
        for k in TWO { face(w,phone+Y*(0.234*k),0.126,0.091,SKY,1); }
        curve(w,phone-Y*0.24,p+V(0.31,-0.23,0.86),p+V(0.34,0.87,0.61),0.027,INK,6);
        for i in 0..6 {
            let x=(i as f32+0.62)*s*0.68;
            w.rod(V(x,0.,-1.),V(x,1.13,-1.),0.04,PEWTER,1);
        }
    }
    let brake=V(0.,0.65,0.78);
    w.rod(brake-Y*0.6,brake+Y*0.14,0.25,INK,6);
    for i in 0..6 {plate(w,brake-Y*(i as f32*0.063),0.31,0.032,BONE,11);}
    let end=brake+V(0.52*(answer*2.-1.),0.41,0.03);
    w.rod(brake,end,0.054,PEWTER,1); w.ball(end,0.112,SALMON,2);
    w.control("Mooring brake",end,0.2,1);
    aim(w,t,V((answer-0.5)*0.47,1.24,0.19),0.14-0.31*answer,0.09,2.83+0.14*(TAU*t.u).sin());
}

fn quarry(w:&mut Art,t:Motion) {
    w.room([23,14,39]);
    let flash=(1.-(t.u-0.66).abs()*9.).max(0.);
    let page=V(-0.25+0.52*t.u,1.38,-0.16);
    w.block(page,V(2.28,1.38,0.05),[102,72,109],11);
    w.block(page+Z*0.06,V(2.19,1.29,0.041),blend([32,19,51],WINE,ease((t.u-0.55)*6.)),0);
    for i in 0..49 {
        let x=i as f32*0.084-2.;
        let a=page+V(x,-1.24,0.119);
        w.rod(a,a+V(-0.13,0.17+noise(i)*0.97,0.),0.011,LILAC,2);
        w.rod(a+Y*0.81,a+V(0.16,1.08,0.01),0.009,[93,46,89],1);
    }
    let p=V(-0.19,0.18,0.4);
    let head=figure(w,Cut::Mantle,p,1.,[76,61,83],PEWTER,0.156+0.16*(TAU*t.u).sin(),0.67,[V(0.46,1.52,0.38),V(0.62,1.24,0.35)]);
    for i in 0..13 {
        let f=i as f32/13.;
        beam(w,p+V(-0.14,1.68-f*0.16,0.),p+V(-1.83+f*0.79,1.28-f+0.29*(TAU*t.u*1.78+f*7.).sin(),-0.13),0.082,0.04,WINE,11);
    }
    let pen=head+X*0.42+Z*0.21;
    let bolt=[V(-0.39,3.,0.84),V(0.18,2.37,0.84),V(-0.05,2.34,0.84),V(0.82,1.51,0.84),V(0.48,1.47,0.84),V(1.38,0.32,0.84)];
    if flash>0.01 {stroke(w,&bolt,0.036*flash,LILAC,4);}
    w.rod(pen-Y*1.38,pen+Y*0.28,0.061,PEWTER,1);
    w.control("Page edge",pen,0.22,4);
    aim(w,t,page+X*(0.21-0.48*t.u)+Z*0.35,0.27-0.42*t.u,0.04,3.04-0.67*flash);
}

fn porter(w:&mut Art,t:Motion) {
    let rise=ease((t.u-0.31)*4.);
    let sway=(TAU*t.u*1.35).sin();
    let settle=0.11*(t.u*TAU*1.8).cos()+0.034*t.hits[1];
    let palm=V(0.51+0.12*sway,2.25+0.43*rise+settle,0.33);
    w.room(blend([3,50,24],[119,129,130],rise)); floor(w,[39,50,45],5);
    let head=figure(w,Cut::Visor,O,1.,[27,44,36],PEWTER,-0.06+0.071*sway,0.47-0.19*sway,[V(-0.48,1.31-settle,0.31),palm-Y*0.083]);
    w.rod(head+V(-0.128,0.01,0.237),head+V(0.12,0.02,0.237),0.025,LIME,4);
    for s in TWO {
        let jaw=head+X*(s*0.197);
        face(w,jaw,0.095,0.081,BRASS,9);
        beam(w,jaw,jaw+V(s*0.161,0.298,-0.097),0.053,0.066,PEWTER,1);
        w.block(palm+V(s*1.66,0.35,0.),V(0.29,0.144,0.45),PEWTER,8);
    }
    w.block(palm+Y*0.172,V(1.97,0.086,0.473),[141,146,126],8);
    w.block(palm,V(0.47,0.1,0.53),BRASS,9);
    for i in -10i32..=10 {
        let angle=i as f32*0.131;
        let normal=xy(angle+1.57);
        w.add(Kind::Box,palm+Y*0.03+normal*1.74,xy(angle)*0.113,normal*0.324,Z*0.47,
              blend([100,108,97],PEARL,0.41*noise((i+11) as u32)),8);
    }
    for i in 0..29 {
        let u=xz(i as f32*TAU/29.);
        let p=u*(1.9+0.9*rise);
        w.rod(p,p+Y*(0.14+noise(i)*1.42*rise),0.012,LIME,4);
    }
    w.control("Load",palm+Z*0.53,0.26,1);
    if rise<0.34 {w.control("Gaze",head+Z*0.24,0.133,1);}
    aim(w,t,head.mix(V(0.4,2.28,0.),rise),0.34-0.27*rise-0.64*t.u,-0.054+0.068*sway,1.03+4.82*rise);
}

fn foil(w:&mut Art,t:Motion) {
    let f=ease((t.u-0.12)*1.76);
    let sweep=(TAU*t.u).sin();
    let follow=ease((t.u-0.71)*3.42);
    w.room(if f<0.5 {[34,72,51]}else{[115,103,30]});
    let hand=V(-0.37+0.21*f-0.16*follow,0.79+0.185*sweep+0.165*follow,0.53);
    let dir=xy(1.19-f*1.31+follow*0.48+0.126*(TAU*t.u).cos());
    let n=Z.cross(dir);
    let pos=V(-1.19+0.174*f,-0.37,0.);
    let helmet=figure(w,Cut::Visor,pos,0.98,PEARL,INK,0.14+0.14*f,0.61+0.28*sweep,[V(-0.36,1.7-0.41*f,0.28),(hand-pos)*(1./0.98)]);
    w.ellipsoid(helmet+Z*0.137,V(0.209,0.267,0.156),PEWTER,5);
    w.ellipsoid(helmet-Y*0.196,V(0.252,0.109,0.233),PEARL,11);
    w.rod(hand-dir*0.29,hand+dir*0.32,0.093,INK,6);
    if f<0.5 {
        for i in 0..6 {
            let a=i as f32*TAU/6.;
            let v=n*a.sin()+Z*a.cos();
            curve(w,hand+dir*0.28,hand+dir*0.98+v*0.54,hand+dir*1.4,0.021,PEARL,1);
        }
    } else {
        w.rod(hand+dir*0.29,hand+dir*0.38,0.3,PEARL,1);
        w.rod(hand+dir*0.38,hand+dir*2.31,0.023,PEARL,4);
        w.ball(hand+dir*2.31,0.051,LEMON,4);
    }
    arc(w,hand-Z*0.12,1.36,1.48,-0.16-f*1.53+follow*0.41,0.027,LIME,4);
    for i in 0..17 {
        let p=hand+dir*(1.54+noise(i)*0.82);
        w.rod(p,p+n*(0.09+noise(37*i)*0.74),0.012,LIME,4);
    }
    w.control("Grip",hand+Z*0.09,0.2,0);
    aim(w,t,V(-0.39+0.72*f,1.49-0.47*f,0.23),-0.23+0.41*f-0.18*follow,0.05,3.38-0.41*f-0.14*t.hits[0]);
}


// S061–070. The uncanny detail is small. Let the architecture do the cut.
fn meadow(w:&mut Art,t:Motion) {
    let chill=ease((t.u-0.42)*3.2);
    w.room(blend([234,182,114],[59,102,152],chill)); floor(w,blend([171,175,63],TEAL,chill),11);
    for i in 0..79 {
        let p=V(noise(i*29)*10.-5.,0.,noise(i*107)*5.-3.);
        w.rod(p,p+V(0.061*(i as f32+t.u*TAU).cos(),0.085+noise(i)*0.27,0.),0.017,[125,163,36],0);
    }
    for i in 0..12 {
        let drift=(t.u*2.).fract();
        let cloud=V(-6.+drift*12.+1.8*noise(i),2.6+0.45*noise(i*73),-2.22);
        w.ellipsoid(cloud,V(0.66,0.32,0.54),blend(BONE,PEARL,chill),8);
    }
    let center=V(0.,1.43+0.06*(t.u*TAU).sin(),0.);
    for s in TWO {
        w.block(center+X*(s*0.87),V(0.067,1.14,0.135),BONE,7);
        w.block(center+Y*(s*1.11),V(0.9,0.061,0.14),BONE,7);
    }
    let dir=xz(TAU*t.u+0.21);
    for u in [dir,dir.cross(Y)] {
        slat(w,center,u,V(0.78,1.058,0.026),blend(WINE,INDIGO,chill),2);
        for s in TWO {
            let p=center+u*(s*0.61);
            w.rod(p-Y*0.44,p+Y*0.42,0.044,BRASS,9);
        }
    }
    plate(w,center-Y*1.16,0.94,0.045,PEARL,8);
    w.control("Carousel",center,0.47,3);
    aim(w,t,center,0.26,-0.036,3.54-0.25*chill);
}
fn numeral(w:&mut Art,p:V,k:f32,n:usize,c:Color) {
    let mask=[63,6,91,79,102,109,125,7,127,111][n%10];
    for (i,(x,y)) in [(0.,2.),(1.,1.),(1.,-1.),(0.,-2.),(-1.,-1.),(-1.,1.),(0.,0.)].into_iter().enumerate() {
        if mask&(1<<i)==0 {continue;}
        let size=if x==0. {V(0.93,0.141,0.09)}else{V(0.141,0.93,0.09)};
        w.block(p+V(x,y,0.)*k,size*k,c,4);
    }
}
fn pantry(w:&mut Art,t:Motion) {
    w.room([28,11,45]);
    let u=ease((t.u-0.53)*3.7);
    for row in 0..3 {
        let y=0.3+row as f32*0.89;
        w.block(V(0.,y,-0.64),V(3.,0.07,0.59),[159,85,57],7);
        for j in -5i32..=5 {
            let p=V(0.51*j as f32,y+0.31,-0.42);
            plate(w,p,0.182,0.239,[TEAL,BRASS,WINE][row],8);
            plate(w,p+Y*0.27,0.196,0.03,PEARL,1);
            w.block(p+Z*0.18,V(0.1,0.078,0.015),BONE,0);
        }
    }
    let phase=t.u*TAU;
    let orb=V(-1.44+0.224*t.u,1.42+0.211*phase.sin(),0.49+0.15*phase.cos());
    w.ball(orb,0.73,PEARL,8);
    for i in 0..12 {
        let d=xy(i as f32*2.39+phase)*(0.21+0.42*noise(i));
        w.ball(orb+d+Z*(0.71-d.dot(d)).sqrt()*0.86,0.047+0.071*noise(i*27),PEWTER,0);
    }
    let prompt=V(0.76,1.41+0.037*phase.cos(),0.84);
    w.block(prompt,V(1.02,0.504,0.045),INDIGO,2);
    for i in 0..4 {numeral(w,prompt+X*(i as f32*0.422-0.65)+Z*0.073,0.122,[2,0,2,6][i],PEARL);}
    for i in 0..(u*7.) as usize {
        numeral(w,V(0.09+0.26*i as f32,1.98+0.27*noise(i as u32*7),1.),0.064,i,PINK);
    }
    let press=(-phase.sin()).max(0.);
    let enter=V(1.2,0.59,0.78-0.162*press-0.05*t.hits[4]);
    let cursor=prompt+V(-0.67+1.34*t.u,-0.354,0.064);
    w.block(cursor,V(0.121,0.014,0.028),MINT,4);
    w.block(enter-Z*0.137,V(0.57,0.214,0.066),blend(EBONY,LIME,press),2);
    w.block(enter,V(0.52,0.17,0.13),SALMON,2);
    stroke(w,&[enter+V(0.31,0.1,0.14),enter+V(0.31,-0.03,0.14),enter+V(-0.22,-0.03,0.14)],0.026,PEARL,4);
    w.control("Moon return",enter+Z*0.128,0.24,4);
    aim(w,t,V(0.,1.35,0.27),-0.232+0.39*t.u+0.3*u,0.122+0.078*phase.sin(),3.17);
}

fn natatorium(w:&mut Art,t:Motion) {
    w.room([162,206,216]);
    floor(w,[46,131,152],5);
    w.block(V(0.,2.8,-6.8),V(11.,2.8,0.12),[214,189,178],8);
    for s in TWO {
        w.block(V(4.09*s,0.21,-1.),V(1.09,0.21,7.),[230,210,177],8);
        for j in 0..6 {
            let z=j as f32*1.91-6.49;
            w.block(V(3.43*s,1.82,z),V(0.17,1.81,0.17),PEARL,8);
            arc(w,V(0.,3.55,z),3.43,if s<0. {1.57}else{0.},1.57,0.087,PEARL,8);
        }
    }
    for j in -2i32..=2 {
        let x=j as f32*1.18;
        w.block(V(x,0.014,0.),V(0.058,0.013,6.6),[INDIGO,PINK,LEMON,SKY,TEAL][(j+2) as usize],2);
    }
    for i in 0..26 {
        let p=V(noise(i)*5.6-2.8,0.042,noise(i*43)*9.-6.);
        w.block(p,V(0.08+0.27*noise(i*7),0.008,0.016),SKY,4);
    }
    for x in [-2.4,2.4] {
        let p=V(x,1.44,-6.58);
        w.block(p,V(0.88,1.43,0.052),INK,6);
        w.block(p+X*(0.05+0.77*t.gain[4])+Z*0.09,V(0.78,1.39,0.034),TEAL,2);
        w.block(p+Y*1.63,V(0.44,0.07,0.07),MINT,4);
    }
    w.control("Pump door",V(2.4,1.6,-6.39),0.72,4);
    let at=V(-0.62+t.u*2.24,2.39,-3.6);
    w.camera(V(-2.39+t.u*5.14,1.31,4.7-t.u*3.),at,0.86);
}

fn trolley(w:&mut Art,t:Motion) {
    let u=(2.*t.u).fract();
    let swing=ease((u-0.61)/0.39);
    w.room([158,133,44]); floor(w,[125,109,46],11);
    for i in -3..=3 { w.block(V(0.,3.65,2.4*i as f32),V(6.,0.12,1.2),[158,149,92],5); }
    for j in 0..6 {
        let z=5.-j as f32*2.69;
        for s in TWO {
            let p=V(s*3.2,1.75,z);
            w.block(p,V(0.22,1.75,1.25),[201,173,63],11);
            w.block(p+Y*(-1.64),V(0.24,0.09,1.25),[111,81,30],7);
            w.block(p-X*(1.9*s)+Y*1.77,V(0.49,0.032,0.24),[255,235,144],4);
        }
    }
    w.block(V(-1.66,1.78,-3.24),V(2.84,1.78,0.44),[207,179,73],11);
    let cart=V(0.45+1.69*swing,0.,0.4-2.55*u);
    for i in 0..3 {w.block(cart+Y*(0.3+0.44*i as f32),V(0.658,0.045,0.36),TEAL,2);}
    for s in TWO {for z in TWO {
        let p=cart+V(0.54*s,0.156,0.29*z);
        w.rod(p,p+Y*1.32,0.031,PEWTER,1);
        face(w,p,0.139,0.043,INK,6);
        let tint=if t.u>0.5&&s>0.&&z>0. {SALMON}else{BONE};
        face(w,p+Z*0.055,0.09,0.028,tint,2);
        w.ball(p+Z*0.084+xy(TAU*u*3.)*0.051,0.019,BRASS,9);
    }}
    let caster=cart+V(0.54,0.156,0.38);
    w.control("Caster",caster,0.19,0);
    w.camera(V(-0.67+2.*swing,1.21,4.7-u*3.8),cart+V(0.55*swing,0.97,0.),0.82);
}

fn forecast(w:&mut Art,t:Motion) {
    let glitch=ease((t.u-0.52)*26.);
    let warning=ease((t.u-0.68)*18.);
    let color=blend([37,54,164],[167,12,43],warning);
    w.room(INK);
    w.block(O,V(2.78,1.56,0.31),EBONY,6);
    w.block(V(-0.26,0.,0.33),V(2.31,1.36,0.1),color,2);
    for j in 0..31 {
        w.block(V(-0.26,1.29-0.086*j as f32,0.445),V(2.29,0.007,0.01),blend(color,INK,0.23),0);
    }
    for i in 0..8 {
        w.block(V(2.44,-1.24+0.089*i as f32,0.324),V(0.19,0.019,0.02),INK,6);
    }
    let dial=V(2.41,0.67,0.39);
    keycap(w,dial,0.237,t.gain[3],PEWTER);
    w.control("Station",dial,0.24,3);
    let clock=V(-1.25,0.04,0.5);
    for i in 0..12 {
        let v=xy(i as f32*TAU/12.);
        w.rod(clock+v*0.78,clock+v*0.87,0.026,PEARL,4);
    }
    w.rod(clock,clock+xy(2.29-TAU*t.u)*0.71,0.017,LEMON,4);
    w.rod(clock,clock+xy(0.87+glitch*0.105)*0.56,0.044,PEARL,4);
    for (i,n) in [2,3,5,9-glitch as usize].into_iter().enumerate() {
        numeral(w,V(0.06+0.48*i as f32,0.12,0.46),0.139,n,PEARL);
    }
    for i in 0..3 {w.block(V(0.74,-0.49-0.094*i as f32,0.48),V(0.83-0.138*i as f32,0.014,0.013),PEARL,4);}
    aim(w,t,V(0.14*glitch,0.,0.),0.14-0.13*t.u,0.02,3.67-0.46*glitch);
}

fn organ(w:&mut Art,t:Motion) {
    let rise=ease((t.u-0.18)*1.48);
    w.room([47,56,65]); floor(w,[57,52,55],8);
    let rose=V(0.,3.28,-1.36);
    face(w,rose,1.43,0.09,[65,84,108],10);
    w.ring(rose+Z*0.12,Z,1.48,0.085,PEWTER,8);
    for i in 0..12 {
        let dir=xy(i as f32*TAU/12.);
        let p=rose+Z*0.12+dir*0.85;
        w.add(Kind::Sphere,p,dir*0.558,Z.cross(dir)*0.185,Z*0.065,blend(INDIGO,SKY,rise),10);
        w.rod(rose+Z*0.19,p+dir*0.48,0.023,BONE,8);
        w.ball(rose+Z*0.16+dir*0.34,0.086,BRASS,9);
    }
    for s in TWO {
        for j in 0..10 {
            let p=V(s*(1.42+0.167*j as f32),0.14,-0.6);
            let l=2.19+0.246*j as f32;
            w.rod(p,p+Y*l,0.079,PEWTER,1);
            w.rod(p+Y*(l-0.28),p+Y*(l-0.22),0.081,BRASS,9);
        }
    }
    w.block(V(0.,0.55,0.37),V(1.54,0.48,0.44),[95,50,37],7);
    for i in 0..24 {
        let x=i as f32*0.12-1.38;
        w.block(V(x,1.07,0.65),V(0.057,0.045,0.26),BONE,8);
        if !matches!(i%7,2|6) {w.block(V(x+0.061,1.14,0.52),V(0.039,0.042,0.154),INK,6);}
    }
    for i in -4..=4 {face(w,V(i as f32*0.268,1.32,0.14),0.074,0.12,BRASS,9);}
    w.control("Choir stop",V(0.,1.32,0.27),0.155,2);
    let y=1.27+1.15*rise;
    w.camera(V(0.41*t.turn,y,2.96+2.35*rise),V(0.,y,-0.29),1.1);
}


fn floodgate(w:&mut Art,t:Motion) {
    w.room([39,22,25]); floor(w,[54,45,46],1);
    let advance=ease((t.u-0.18)*1.46);
    for j in -5i32..6 {
        let p=V(j as f32*0.6,0.01,-1.7);
        let h=1.96+noise((j+7) as u32)*1.89;
        w.rod(p,p+Y*h,0.15,[78,66,59],6);
        for i in 0..3 {
            w.block(p+Y*(0.37+i as f32*0.85),V(0.28,0.11,0.21),[102,76,62],8);
        }
    }
    let base=V(-0.88+1.32*advance,0.,0.56*advance);
    figure(w,Cut::Crest,base,1.14,[82,69,67],BRASS,0.094,(t.u*TAU*2.).sin(),[V(-0.33,1.17,0.37),V(0.44,1.35,0.3)]);
    let crest=base+V(0.34,1.29,0.53);
    face(w,crest,0.613,0.077,BRASS,9); face(w,crest+Z*0.089,0.558,0.034,[59,53,60],6);
    for i in 0..16 {w.ball(crest+xy(i as f32*TAU/16.)*0.48+Z*0.134,0.056,BRASS,9);}
    for s in TWO {beam(w,crest+V(0.28*s,0.2,0.162),crest+V(0.,-0.25,0.162),0.073,0.024,SALMON,4);}
    w.control("Shield boss",crest+Z*0.16,0.34,4);
    for i in 0..47 {
        let q=(t.u+noise(i*17)).fract();
        w.ball(V(noise(i*86)*5.-2.5,q*3.86,noise(i*28)-0.13),0.011+0.031*noise(i),SALMON,4);
    }
    aim(w,t,crest,0.42-0.8*t.u,0.11,3.55-1.72*ease((t.u-0.71)*6.));
}

fn black_ice(w:&mut Art,t:Motion) {
    let cross=ease((t.u-0.14)*1.82);
    w.room([51,65,84]);
    for i in 0..3 {
        let p=V(0.,0.46*i as f32,-1.53-i as f32);
        w.block(p,V(5.,0.13,0.53),INDIGO,6);
        crowd(w,p,9,0.84,0.68,if i==0 {WINE}else{EBONY},t.u+i as f32*0.23);
    }
    let serving=V(0.,1.16,0.58);
    figure(w,Cut::Cap,O,1.,[104,28,54],PEARL,0.14,0.12,[V(-0.67,1.15,0.44),V(0.67,1.15,0.44)]);
    w.block(serving,V(1.05,0.05,0.6),PEWTER,1);
    for i in 0..4 {
        let a=i as f32*TAU*0.25+0.8*(1.-cross);
        let pos=serving+xz(a)*0.35+Y*0.165;
        slat(w,pos,xz(a+1.42*(1.-cross)),V(0.21,0.132,0.178),INK,10);
        let p=pos+Y*0.138;
        let v=xz(a);
        w.rod(p,p+v.cross(Y)*0.157-v*0.213,0.024,LILAC,4);
        w.rod(p,p-v.cross(Y)*0.157-v*0.213,0.024,LILAC,4);
    }
    let knob=serving+V(0.,0.,0.62);
    face(w,knob,0.112,0.04,PINK,9);
    w.control("Ice tray",knob,0.17,3);
    aim(w,t,serving+Y*0.18-Z*(0.267*cross),0.29-0.37*t.u,0.31+0.616*cross,3.07-0.43*cross);
}

fn strings(w:&mut Art,p:V,angle:f32,k:f32,c:Color) {
    let u=xy(angle);
    let n=Z.cross(u);
    let at=|x:f32,y:f32,z:f32| p+(u*x+n*y+Z*z)*k;
    for (x,r) in [(-0.22,0.39),(0.15,0.303)] {
        w.add(Kind::Sphere,at(x,0.02,0.),u*(r*k),n*(r*0.87*k),Z*(0.105*k),c,2);
    }
    beam(w,at(0.,0.,0.),at(1.76,0.,0.),0.081*k,0.058*k,[96,53,31],7);
    beam(w,at(1.7,0.,0.),at(2.07,0.04,0.),0.122*k,0.049*k,c,2);
    w.add(Kind::Box,at(-0.21,0.,0.103),u*(0.043*k),n*(0.111*k),Z*(0.023*k),PEWTER,1);
    for i in 0..11 {
        let x=0.39+0.115*i as f32;
        w.rod(at(x,0.078,0.062),at(x,-0.078,0.062),0.01*k,BONE,9);
    }
    for i in 0..4 {
        let y=(i as f32-1.5)*0.032;
        w.rod(at(-0.23,y,0.129),at(1.83,y,0.077),0.005*k,PEARL,1);
        w.ball(at(1.78+i as f32*0.076,0.158,0.),0.041*k,PEARL,1);
    }
}
fn depot(w:&mut Art,t:Motion) {
    w.room([143,165,170]); floor(w,[70,83,89],8);
    let ask=(t.u*TAU*0.5).sin().powi(4);
    for i in -3..=3 {
        w.block(V(i as f32*1.72,1.91,-3.04),V(0.16,2.,0.22),PEWTER,8);
    }
    w.block(V(0.,3.15,-3.),V(7.,0.21,0.69),[75,94,101],8);
    let bus=V(12.*t.u-6.,1.22,-1.68);
    w.block(bus,V(2.7,0.89,0.67),[127,164,157],2);
    for i in -3..=3 {w.block(bus+V(0.73*i as f32,0.29,0.69),V(0.334,0.35,0.022),INK,10);}
    for s in TWO { face(w,bus+V(1.65*s,-0.79,0.65),0.37,0.132,INK,6); }
    figure(w,Cut::Band,V(-0.5,0.,0.),1.,[42,51,60],BONE,0.02,0.1,[V(-0.2,0.96,0.43),V(0.83,1.29,0.33)]);
    let p=V(-0.73,0.94,0.46);
    strings(w,p,0.39,1.,[87,91,92]);
    let pin=p+xy(0.39)*1.93+V(-0.065,0.149,0.046);
    w.control("Route peg",pin,0.145,1);
    aim(w,t,V(0.,1.16,0.).mix(pin,0.89*ask),-0.22+0.44*ask,0.064,2.77-1.69*ask);
}
fn stairwell(w:&mut Art,t:Motion) {
    w.room([32,39,86]);
    for j in 0..3 {
        let u=t.u*TAU+j as f32*2.094;
        let c=[PINK,SKY,LEMON][j];
        for i in -5..=5 {
            let at=V(0.51*i as f32+0.36*u.cos(),1.44+0.29*i as f32+0.32*u.sin(),-1.4+j as f32*0.45);
            w.block(at,V(0.257,0.12,0.19),c,10);
            w.block(at+Y*0.131,V(0.258,0.011,0.191),PEARL,4);
        }
    }
    let head=figure(w,Cut::Earphones,V(-0.62,0.,0.31),1.,INDIGO,LILAC,0.12,0.48,[V(-0.44,1.32,0.37),V(0.12,1.81,0.32)]);
    let p=head+V(0.04,-0.15,0.32);
    mic(w,p,1.,PINK); w.control("Frost",p,0.18,4);
    for j in 0..13 {
        let f=j as f32/13.;
        let u=(f+t.u).fract();
        let x=-3.2+6.4*u;
        if (x-head.0).abs()<0.23 {continue;}
        w.block(V(x,1.38,0.97),V(0.026+0.059*t.hits[4],1.45,0.026),blend(LILAC,SKY,f),10);
    }
    aim(w,t,V(-0.11,1.41,0.2),-0.23+0.31*t.u,0.09,3.21-0.56*(TAU*t.u).sin());
}

fn comb(w:&mut Art,t:Motion) {
    let reveal=ease((t.u-0.26)*2.36);
    w.room([234,159,83]); floor(w,[147,94,48],7);
    for j in 0..9 {
        let x=j as f32*0.66-2.61;
        let c=[PINK,INDIGO,TEAL][j%3];
        w.block(V(x,1.72,-1.24),V(0.306,0.84,0.049),c,11);
        for k in 0..6 {face(w,V(x,1.26+k as f32*0.18,-1.17),0.034,0.025,PEARL,1);}
    }
    let wave=(TAU*t.u).sin();
    let slide=ease((t.u-0.64)*2.8);
    let comb_at=V(0.04+0.23*wave+0.78*slide,2.35+0.47*reveal-0.56*slide+0.076*wave,0.346);
    let head=figure(w,Cut::Visor,O,1.,INK,BONE,-0.09+0.055*wave,0.11+0.132*wave,
        [V(-0.48,1.,0.28),comb_at+X*(0.265-0.44*slide)]);
    for j in 0..20 {
        let u=j as f32/19.;
        let p=head+V(u*0.48-0.26,0.14,0.02);
        let q=p+V(0.14-0.44*u-0.096*wave,0.38+0.52*reveal*(1.-u)+0.062*(u*5.+TAU*t.u).sin(),0.04);
        beam(w,p,q,0.062,0.069,if j%4==0 {PINK}else{EBONY},11);
    }
    let spine=comb_at;
    w.block(spine,V(0.51,0.037,0.036),LIME,10);
    for i in -8..=8 {
        let p=spine+X*(0.05*i as f32);
        w.rod(p,p-Y*0.163,0.012,LIME,4);
    }
    w.control("Neon comb",spine,0.21,3);
    aim(w,t,head+Y*(0.31-0.53*reveal),0.12+0.32*t.u,0.36-0.156*reveal,1.44+2.29*reveal);
}

fn closet(w:&mut Art,t:Motion) {
    let open=ease((t.u-0.25)*2.56);
    w.room([112,55,33]); floor(w,[105,63,38],7);
    for row in 0..3 {
        let shelf=V(0.,0.96*row as f32,-1.42);
        w.block(shelf,V(3.2,0.047,0.18),BONE,7);
        for j in 0..18 {
            w.block(shelf+V(-2.81+j as f32*0.32,0.374,0.06),V(0.124,0.29+0.078*noise(j),0.13),
                    [WINE,TEAL,INK,BONE,BRASS][j as usize%5],11);
        }
    }
    for s in TWO {
        w.block(V(s*(1.71+open*2.06),1.46,-0.08),V(1.09,1.43,0.062),[143,77,45],7);
    }
    for i in 0..3 {
        let p=V([-1.57,-0.78,1.14][i],0.,-0.59);
        figure(w,Cut::Stage,p,0.94+0.15*noise(i as u32),[WINE,TEAL,INDIGO][i],BONE,0.18*(1.-i as f32),0.14,
            [V(-0.35,1.26,0.24),V(0.39,1.65,0.21)]);
    }
    let tilt=-0.14*t.hits[3];
    let head=figure(w,Cut::Stage,V(0.13,0.,0.5),1.,SALMON,BONE,tilt,0.38,[V(-0.34,1.46+0.33*open,0.31),V(0.157+tilt,1.539,0.337)]);
    let p=head+V(0.157,-0.202,0.307);
    mic(w,p,0.691,BRASS); w.rod(p-Y*0.321,V(p.0,0.,p.2),0.024,INK,1);
    w.control("Unison collar",p-Y*0.12,0.167,2);
    aim(w,t,head-Y*(0.11+open*0.68),0.26*(1.-open),0.069,1.15+1.84*open);
}


fn crash(w:&mut Art,t:Motion) {
    w.room([77,38,27]); floor(w,[115,69,37],7);
    for i in -3..=3 {
        w.block(V(i as f32*1.1,1.8,-1.7),V(0.034,1.8,0.14),INK,6);
        face(w,V(i as f32*1.1,2.48,-1.56),0.194,0.047,SUNSET,4);
    }
    let whip=(t.u*TAU*1.5).sin();
    let head=figure(w,Cut::Visor,V(-0.55,0.,0.),1.,[98,62,46],BONE,0.34*whip,0.81,
        [V(-0.18,1.01,0.36),V(0.79,1.33,0.36)]);
    for i in 0..15 {
        let p=head+xy(i as f32*0.213)*0.185;
        w.rod(p,p+V(0.65*whip*(0.63+noise(i)),0.31*whip-0.45,-0.04),0.026,[89,54,31],11);
    }
    let p=V(-0.66,1.,0.51);
    strings(w,p,0.26+0.16*whip,1.04,WINE);
    let knob=p+V(0.08,-0.167,0.135);
    face(w,knob,0.069,0.038,BRASS,9); w.control("Fuzz",knob,0.154,3);
    let cymbal=V(1.58,2.016,-0.11);
    w.rod(cymbal-Y*2.016,cymbal,0.031,PEWTER,1);
    let n=xy(0.22*t.hits[0]*(TAU*t.beat).sin());
    w.add(Kind::Sphere,cymbal,n*0.56,Z.cross(n)*0.039,Z*0.56,BRASS,9);
    w.ball(cymbal,0.088,BRASS,9);
    for i in 0..21 {w.ball(V(noise(i)*6.-3.,(noise(i*67)+t.u).fract()*3.,-0.53),0.019,SUNSET,4);}
    let push=ease((t.u-0.31)*6.)-0.36*ease((t.u-0.53)*7.);
    aim(w,t,p+X*(0.92-0.46*push)+Y*0.303,-0.43+0.4*push,-0.083,3.32-1.06*push);
}
fn curb(w:&mut Art,t:Motion) {
    let second=t.u>0.58;
    let u=if second {0.39+(t.u-0.58)*1.44} else {t.u/0.58};
    let jump=(1.-((u-0.48)*3.26).powi(2)).max(0.);
    let nose=(0.5-u)*jump*2.35;
    w.room([151,198,235]); floor(w,[194,176,145],8);
    for i in -6..=6 {w.block(V(i as f32,0.,-0.64),V(0.012,0.036,4.),PEWTER,1);}
    let rail=V(0.,0.61,-0.068);
    for s in TWO {w.rod(rail+Z*s,rail+Z*s-Y*0.61,0.056,INK,6);}
    w.rod(rail-Z,rail+Z,0.069,SALMON,2);
    let p=V(5.34*(u-0.48),0.243+jump*1.09,0.13);
    let a=xy(nose);
    let b=Z.cross(a);
    w.add(Kind::Box,p,a*0.76,b*0.052,Z*0.259,INK,6);
    for side in TWO {
        let tail=p+a*(side*0.76);
        beam(w,tail,tail+a*(0.23*side)+b*0.105,0.049,0.259,BRASS,7);
        let axle=p+a*(0.48*side)-b*0.12;
        w.rod(axle-Z*0.32,axle+Z*0.32,0.033,PEWTER,1);
        for z in TWO {
            let at=axle+Z*(0.276*z);
            face(w,at,0.124,0.053,PEARL,8);face(w,at+Z*0.062,0.06,0.02,SALMON,9);
            w.ball(at+Z*0.091+xy(-u*41.)*0.046,0.012,INK,6);
        }
    }
    w.control("Front truck",p+a*0.48-b*0.12+Z*0.344,0.16,0);
    let tip=ease((u-0.81)*9.);
    let cup=V(1.97,0.23-0.1*tip,0.86);
    w.rod(cup-xy(1.57-tip)*0.21,cup+xy(1.57-tip)*0.21,0.135,SALMON,2);
    aim(w,t,p+Y*0.29,if second {-0.52}else{0.47},if second {0.086}else{0.315},if second {1.89}else{2.72});
}
fn fan_duel(w:&mut Art,t:Motion) {
    let solo=t.u>0.54;
    let open=ease((t.u*2.).fract()*2.2);
    w.room([12,11,19]); floor(w,[29,26,38],1);
    let head=figure(w,Cut::Visor,V(-0.62,0.,-0.05),1.08,PEARL,INK,-0.09,0.7,[V(-0.33,0.88,0.43),V(0.81,1.23,0.41)]);
    for i in 0..8 {
        let p=head+X*(i as f32*0.05-0.18);
        let q=p+V(-0.34+0.084*i as f32,0.36+0.17*noise(i),-0.11);
        beam(w,p,q,0.055,0.07,PEARL,8);
    }
    let hub=V(-0.966,0.934,0.5);
    beam(w,hub,hub+V(2.218,0.42,0.),0.081,0.067,PEWTER,1);
    beam(w,hub+Z*0.061,hub+V(2.218,0.42,0.061),0.061,0.012,EBONY,6);
    for i in 0..16 {
        let p=hub+V(0.52+i as f32*0.104,0.122+0.019*i as f32,0.071);
        w.rod(p-Y*0.08,p+Y*0.08,0.009,PEARL,1);
    }
    for i in 0..15 {
        let a=1.84+i as f32*(0.021+0.11*open);
        let u=xy(a);let end=hub+u*(0.93+0.055*t.hits[3]);
        beam(w,hub,end,0.03+0.042*open,0.044,if i%2==0{PEARL}else{EBONY},8);
        w.ball(end,0.047,PEWTER,1);
    }
    face(w,hub+Z*0.08,0.116,0.048,SALMON,9);
    w.control("Fan hinge",hub+Z*0.124,0.154,3);
    aim(w,t,if solo {hub+X*0.42+Y*0.478}else{V(-0.2,1.23,0.23)},0.24-0.52*open,0.064,if solo {2.55}else{3.1});
}
fn veil(w:&mut Art,t:Motion) {
    w.room([8,12,19]); floor(w,[16,29,25],1);
    let angle=TAU*t.u;
    let head=figure(w,Cut::Mantle,O,1.08,[34,43,59],BONE,0.17*angle.sin(),angle.cos(),
        [V(-0.66,1.12+0.47*angle.sin(),0.39),V(0.63,1.23-0.45*angle.sin(),0.41)]);
    for i in 0..16 {
        let a=i as f32*0.3927+angle;
        let p=head+xz(a)*0.251;
        if a.sin()>0.59 {continue;}
        let q=p-Y*(1.65+0.21*(a*3.).sin())+xz(a)*(0.49+0.17*angle.cos());
        let green=blend([21,45,36],[107,162,94],noise(i));
        curve(w,p,p.mix(q,0.48)+V(0.154*(a*2.).sin(),0.073,0.026),q,0.017,green,11);
        for j in 0..3 {
            let b=p.mix(q,0.19+j as f32*0.219);
            w.rod(b,b+V(0.17*(a*3.).sin(),0.154,0.07),0.022,green,11);
        }
    }
    for i in -5..=5 {
        let x=i as f32*0.61;
        w.rod(V(x,0.,-1.61),V(x+0.4,3.29,-1.6),0.089,[42,71,55],7);
    }
    let heel=V(0.19+0.16*angle.cos().abs(),0.071+0.19*angle.cos().max(0.),0.26*angle.cos())*1.08;
    w.block(heel,V(0.137,0.044,0.18),LILAC,4);
    w.control("Heel plate",heel,0.17,1);
    aim(w,t,V(0.,1.16,0.1),-0.71+0.98*t.u,0.11,2.95+0.23*angle.sin());
}

fn lockers(w:&mut Art,t:Motion) {
    let open=ease(t.u*2.61)-ease((t.u-0.53)*9.)+ease((t.u-0.64)*6.);
    w.room([56,69,65]);floor(w,[110,118,117],5);
    for j in -5i32..=5 {
        let x=0.653*j as f32;
        if j.abs()<2 {continue;}
        w.block(V(x,1.39,-0.74),V(0.318,1.39,0.31),TEAL,2);
        for i in 0..4 {w.block(V(x,2.16+0.073*i as f32,-0.416),V(0.19,0.012,0.021),INK,6);}
        face(w,V(x+0.19,1.34,-0.39),0.057,0.042,PEWTER,1);
    }
    for s in TWO {
        let p=V(0.97*s,1.36,-0.46);
        let u=V(-s*(1.42*open).cos(),0.,(1.42*open).sin());
        slat(w,p+u*0.48,u,V(0.48,1.36,0.049),[47,113,116],2);
        let facing=V(s*(1.42*open).sin(),0.,(1.42*open).cos());
        let latch=p+u*0.81+facing*0.095;
        for shift in [-0.76,0.76] {
            slat(w,p+u*0.475+facing*0.053+Y*shift,u,V(0.402,0.053,0.012),BONE,2);
            slat(w,p+u*0.475+facing*0.053+Y*(shift+0.081),u,V(0.402,0.015,0.013),SALMON,2);
        }
        slat(w,latch-Y*0.148,u,V(0.059,0.176,0.027),PEARL,1);
        face(w,latch,0.073,0.058,BRASS,9);
        if s>0. { w.control("Locker",latch,0.17,1); }
    }
    let player=V(0.,0.,-1.52);
    w.block(V(0.,1.36,-2.67),V(1.83,1.36,0.063),[174,61,44],2);
    for j in -5..=5 {
        let c=if j%2==0 {LEMON}else{SALMON};
        w.block(V(j as f32*0.297,1.36,-2.577),V(0.023,0.87+0.38*t.hits[1],0.023),c,4);
    }
    let bounce=(t.u*TAU*2.5).sin();
    let head=figure(w,Cut::Visor,player,1.,LEMON,BONE,-0.105+0.094*bounce,0.71*t.hits[1],
        [V(-0.51,1.462+0.11*bounce,0.41),V(0.51,1.462-0.11*bounce,0.41)]);
    for s in TWO {face(w,head+X*(s*0.208),0.104,0.097,SALMON,2);}
    for s in TWO {
        let p=player+V(0.346*s,0.99,0.43);
        plate(w,p,0.341,0.23,WINE,2);
        plate(w,p+Y*0.25,0.35,0.03,BONE,8);
        let hand=player+V(0.51*s,1.462-0.11*s*bounce,0.41);
        let tip=p+Y*(0.29+0.28*(1.-t.hits[0])*(0.5-s*0.5*bounce))+Z*0.132;
        w.rod(hand.mix(tip,-0.53),tip,0.026,BONE,7);
    }
    aim(w,t,V(0.18,1.34,-0.36),0.37-0.58*t.u,0.07,1.92+1.4*ease((t.u-0.36)*2.12));
}

fn breakdown(w:&mut Art,t:Motion) {
    let hinge=ease(t.u*2.2);
    let slam=ease((t.u-0.67)*11.);
    w.room([23,20,19]);floor(w,[69,53,43],7);
    for s in TWO {
        let u=V(s*(1.56*hinge).sin(),0.,(1.56*hinge).cos());
        let panel=V(0.,1.42,-0.45)+u*1.53;
        slat(w,panel,u,V(1.53,1.4,0.108),INK,11);
        slat(w,panel+u.cross(Y)*(0.146*s),u,V(1.41,1.29,0.033),BONE,8);
        for i in 0..8 {
            let p=panel+u.cross(Y)*(0.198*s)+Y*(0.93-0.084*i as f32);
            w.rod(p-u*0.94,p+u*0.94,0.013,EBONY,0);
        }
    }
    let spine=V(0.,1.43,-0.23);
    w.rod(spine-Y*1.36,spine+Y*1.36,0.137,BRASS,9);
    if hinge>0.44 {
        for s in TWO {
            let stack=V(s*1.69,0.75,0.19);
            w.block(stack,V(0.46,0.742,0.33),INK,6);
            for y in [-0.34,0.34] {face(w,stack+V(0.,y,0.34),0.301,0.04,PEWTER,5);}
        }
    }
    let boot=V(0.44,0.286+(1.-slam)*1.04,1.17);
    let knee=boot+V(0.629-0.374*slam,1.32,-0.206);
    w.rod(boot+Y*0.31,knee,0.236,[74,57,43],11);
    w.ball(knee,0.255,EBONY,11);
    w.rod(knee,knee+V(1.44,2.08,-0.57),0.267,[74,57,43],11);
    w.ellipsoid(boot+Z*0.32,V(0.444,0.226,0.398),[88,66,55],7);
    for j in 0..4 {
        let v=boot+V(0.,0.187+0.071*j as f32,0.414-0.044*j as f32);
        w.rod(v-X*0.21,v+X*0.21,0.021,BRASS,9);
    }
    w.ellipsoid(boot,V(0.48,0.257,0.494),EBONY,11);
    w.block(boot-Y*0.195+Z*0.101,V(0.49,0.081,0.59),INK,6);
    w.rod(boot+Y*0.04,boot+Y*0.53,0.291,INK,11);
    for i in -4..=4 {w.block(boot+V(i as f32*0.101,-0.234,0.687),V(0.028,0.052,0.04),PEWTER,1);}
    w.control("Spine",spine+Y*0.16,0.23,0);
    aim(w,t,V(0.1,1.34-0.43*slam,0.32+0.77*slam),0.93-1.31*hinge,0.147,3.62-0.65*slam);
}

fn icing(w:&mut Art,t:Motion) {
    let hit=t.hits[0].max((1.-t.beat.fract()*3.).max(0.));
    w.room([255,170,197]);floor(w,[121,211,213],8);
    for i in 0..21 {
        let c=[PINK,MINT,BONE,LILAC][i%4];
        let p=V(-3.+0.31*i as f32,1.74+0.68*(i as f32*1.57).sin(),-1.27);
        w.rod(p-Y*1.64,p,0.026,PEARL,2);face(w,p,0.213,0.071,c,10);
    }
    let piston=V(0.49,1.57-0.65*hit,0.18);
    w.block(V(0.49,2.55,0.),V(1.31,0.17,0.39),INK,6);
    for s in TWO {
        let p=V(0.49+s*0.91,0.,0.18);
        w.rod(p,p+Y*2.54,0.063,PEWTER,1);
    }
    w.rod(piston,piston+Y*1.14,0.167,PEWTER,1);
    plate(w,piston,0.61,0.144,WINE,2);
    let cake=V(0.49,0.39,0.2);
    plate(w,cake,0.66,0.368,BONE,8);
    for i in 0..22 {
        let p=cake+xz(i as f32*TAU/22.)*0.61;
        w.ellipsoid(p+Y*0.22,V(0.131,0.124+0.124*noise(i),0.123),PINK,2);
    }
    figure(w,Cut::Stage,V(-1.48,0.,0.),1.,MINT,PEARL,0.14,0.12,[V(-0.24,1.52,0.38),V(0.61,1.81-0.48*hit,0.45)]);
    let tip=V(-0.81,1.53-0.47*hit,0.58);
    for i in 0..7 {plate(w,tip+Y*(0.076*i as f32),0.041+0.029*i as f32,0.048,PEARL,8);}
    w.control("Icing",tip,0.24,3);
    aim(w,t,V(-0.23,1.39-0.087*hit,0.23),-0.41+0.78*t.u,0.154,3.76-0.13*hit);
}


// S081–089. One mechanical action carries the rhythmic figure in each room.
fn vault(w:&mut Art,t:Motion) {
    w.room([28,12,65]);floor(w,[46,28,95],1);
    let leap=(1.-((t.u-0.64)*3.69).powi(2)).max(0.);
    let spring=0.424-0.086*t.hits[0]+0.31*leap;
    for j in 0..3 {
        let p=V(0.,2.05+0.24*j as f32,-0.87-j as f32*0.89);
        arc(w,p,2.38,0.,3.142,0.069,[LILAC,SKY,PINK][j],4);
        for s in TWO {w.rod(p+X*(2.38*s),p+X*(2.38*s)-Y*p.1,0.063,SKY,4);}
    }
    let disk=Y*spring;
    plate(w,disk,0.86,0.072,PEWTER,1);
    for i in 0..38 {
        let pos=|n:f32| xz(n*TAU/9.)*0.49+Y*(spring*n/38.);
        w.rod(pos(i as f32),pos((i+1) as f32),0.036,BONE,9);
    }
    let foot=disk+Y*(0.084+leap*0.78);
    let head=figure(w,Cut::Earphones,foot,1.,PINK,PEARL,0.068,0.8*leap,[V(-0.64,1.31+leap,0.25),V(0.23,1.75,0.34)]);
    mic(w,head+V(0.126,-0.08,0.32),0.85,PEWTER);
    let lever=V(-0.92,0.26,0.54);
    w.rod(lever,lever+xy(2.-t.gain[3])*0.34,0.035,PEWTER,1);
    let grip=lever+xy(2.-t.gain[3])*0.34;
    w.ball(grip,0.101,PINK,4);
    w.control("Register",grip,0.175,3);
    w.control("Solo mic",head+V(0.126,-0.08,0.32),0.14,3);
    aim(w,t,V(0.,1.42+0.51*leap,0.),-0.39+0.59*t.u,0.074,3.42+1.05*leap);
}

fn vowels(w:&mut Art,t:Motion) {
    let inflate=(t.u*3.14159).sin();
    w.room([65,32,115]);floor(w,[66,37,91],1);
    for j in -5i32..=5 {
        let p=V(j as f32*0.96,1.8,-1.7);
        w.block(p,V(0.42,1.88,0.17),INDIGO,6);
        w.block(p+Z*0.19,V(0.021,1.88,0.019),if j%2==0{PINK}else{SKY},4);
    }
    let p=V(0.,1.59,0.);
    w.rod(Y*0.08,p,0.068,PEWTER,1);
    face(w,p,1.26,0.084,INK,6);face(w,p+Z*0.09,1.19,0.04,[138,89,204],10);
    w.ring(p+Z*0.15,Z,1.17,0.045,PINK,4);
    for s in TWO {
        let x=(1.34+0.281*inflate)*s;
        let h=p+V(x,0.,0.26);
        for r in TWO { w.rod(h+V(r*0.22,-0.43,0.),h+V(r*0.22,0.43,0.),0.089,MINT,10); }
        w.rod(h-X*0.23,h+X*0.23,0.092,MINT,10);
    }
    let letter=p+Z*(0.37+0.39*inflate);
    for i in 0..36 {
        let u=i as f32*TAU/36.;
        let pos=|a:f32| letter+V((0.28+0.47*inflate)*a.cos(),(0.46+0.23*inflate)*a.sin(),0.16*inflate*(3.*a).sin());
        w.rod(pos(u),pos(u+TAU/36.),0.136+0.073*inflate,SALMON,10);
        w.ball(pos(u),0.14+0.073*inflate,PINK,2);
    }
    w.control("Vowel",letter+Y*(0.46+0.23*inflate),0.235,3);
    aim(w,t,p,0.44-0.81*t.u,0.061,3.29-0.92*inflate);
}

fn slices(w:&mut Art,t:Motion) {
    w.room([26,23,26]);
    let center=V(0.,1.61,0.);
    face(w,center,1.413,0.152,EBONY,6);
    face(w,center+Z*0.171,1.34,0.039,PEWTER,1);
    let angle=(t.u*16.).floor()*TAU/16.;
    for i in 0..16 {
        let a=i as f32*TAU/16.+angle;
        let dir=xy(a);let tangent=Z.cross(dir);
        let move_out=if i==5 {0.37} else {t.hits[0]*noise(i*197)*0.41};
        let tone=if i==5 {SALMON} else if i%4==0 {LEMON} else if i%2==0 {BONE} else {INK};
        let head=center+dir*(0.94+move_out)+Z*(0.274+0.41*move_out);
        w.add(Kind::Box,head,dir*0.327,tangent*0.141,Z*0.099,tone,if i%2==0 {9}else{6});
        w.add(Kind::Box,head+dir*0.178+Z*0.109,dir*0.019,tangent*0.094,Z*0.018,PEARL,4);
        w.ball(head-dir*0.191+Z*0.116,0.036,PEWTER,1);
    }
    let spindle=center+Z*0.61;
    face(w,spindle,0.354,0.114,PEWTER,1);
    keycap(w,spindle+Z*0.08,0.262,t.gain[0],BRASS);
    w.rod(spindle+Y*0.23+Z*0.17,spindle+Y*1.42+Z*0.17,0.026,PEARL,4);
    w.control("Break wheel",spindle+Z*0.23,0.34,0);
    aim(w,t,center,0.36*(TAU*t.u).cos(),0.14,4.27-0.18*t.hits[0]);
}

fn gates(w:&mut Art,t:Motion) {
    w.room([18,37,54]);floor(w,[27,50,73],1);
    let sprint=t.u*(0.65+0.35*t.u);
    let run=V(0.51*(TAU*t.u).sin(),0.11,4.-9.*sprint);
    for i in 0..5 {
        let p=V(0.,1.46,3.-2.23*i as f32);
        if p.2-run.2>0.88 {continue;}
        w.ring(p,Z,1.51,0.051,if (p.2-run.2).abs()<0.73{MINT}else{SKY},4);
        for s in TWO {
            w.block(p+V(1.8*s,-0.61,0.),V(0.12,0.89,0.1),PEWTER,1);
            w.block(p+V(2.06*s,-1.439,0.),V(0.05,0.022,1.09),SKY,4);
        }
    }
    let step=(TAU*t.u*6.).sin();
    let head=figure(w,Cut::Cap,run,0.94,[40,55,64],PEARL,0.08,step,[V(-0.3,1.25,0.25*step),V(0.31,1.45,-0.26*step)]);
    let parcel=head-Y*0.58+Z*0.28;
    w.block(parcel,V(0.286,0.29,0.118),TEAL,2);
    w.block(parcel+Z*0.13,V(0.176,0.03,0.021),MINT,4);
    w.control("Retrigger",parcel+Z*0.156,0.22,0);
    let (a,h)=if t.u<0.31 {(-0.43,3.54)} else if t.u<0.66 {(0.57,2.65)} else {(-0.12,3.43)};
    aim(w,t,run+Y*1.14,a,0.1,h);
}

fn sole(w:&mut Art,p:V,yaw:f32,lift:f32,upper:Color) {
    let u=xz(yaw);
    let v=u.cross(Y);
    let center=p+Y*lift;
    w.add(Kind::Sphere,center+Y*0.131,u*0.225,Y*0.136,v*0.446,upper,11);
    slat(w,center+Y*0.064,u,V(0.201,0.054,0.394),PEARL,8);
    w.rod(center-v*0.17+Y*0.14,center-v*0.17+Y*0.38,0.156,upper,11);
    for i in 0..4 {
        let a=center+Y*0.251+v*(0.07*i as f32-0.05);
        w.rod(a-u*0.124,a+u*0.124,0.016,PEARL,8);
    }
    for i in -3..=3 {slat(w,center+v*(0.104*i as f32)+Y*0.018,u,V(0.194,0.018,0.036),INK,6);}
}

fn shuffle(w:&mut Art,t:Motion) {
    w.room([172,196,45]);floor(w,[142,93,51],7);
    for s in TWO {
        w.block(V(s*3.,1.62,-1.3),V(0.09,1.63,3.02),[148,190,43],2);
        w.block(V(s*2.83,0.061,-1.3),V(0.1,0.06,3.02),PEARL,8);
    }
    for i in -7..8 {w.block(V(i as f32*0.53,0.009,0.),V(0.005,0.009,6.),[66,40,22],7);}
    let beat=(t.u*TAU*4.).sin();
    let waist=V(0.133*beat,1.308-0.119*beat.abs(),-0.121);
    let collar=waist+V(-0.263*beat,0.792,0.14);
    let head=collar+V(0.098*beat,0.244,0.);
    let up=(collar-waist).unit();
    w.add(Kind::Sphere,waist.mix(collar,0.51),up.cross(Z)*0.42,up*0.55,Z*0.308,PEARL,11);
    w.ellipsoid(waist,V(0.32,0.213,0.228),INDIGO,11);
    w.ellipsoid(head,V(0.228,0.289,0.221),BONE,8);
    w.ellipsoid(head+V(0.,0.043,0.133),V(0.227,0.114,0.133),INDIGO,6);
    w.ellipsoid(head+Y*0.173,V(0.274,0.166,0.251),INDIGO,11);
    w.ellipsoid(head+V(-0.084,0.156,0.238),V(0.289,0.036,0.217),INDIGO,11);
    for s in TWO {
        let shoulder=collar+V(s*0.312,-0.114,0.);
        let elbow=shoulder+V(0.288*s,0.317*beat*s-0.347,0.142);
        let fist=elbow+V(-0.244*s,0.08-0.345*beat*s,0.268);
        w.rod(shoulder,elbow,0.139,PEARL,11);
        w.ball(elbow,0.142,INDIGO,2);
        w.rod(elbow,fist,0.108,PEARL,11);
        w.ball(fist,0.124,BONE,8);
        let hit=(beat*s).max(0.);
        let at=V(s*(0.29+0.17*hit),0.,0.12*beat);
        sole(w,at,0.23*s-0.51*beat,0.27*hit,INDIGO);
        let knee=waist+V(0.251*s,-0.534+0.23*hit,0.206+0.255*hit);
        w.rod(at+Y*(0.3+0.27*hit)-Z*0.15,knee,0.128,INDIGO,11);
        w.ball(knee,0.146,INDIGO,11);
        w.rod(knee,waist+X*(0.153*s),0.159,INDIGO,11);
        if s>0. {w.control("Heel",at+Y*(0.145+0.27*hit),0.227,0);}
        for i in 0..2 {
            sole(w,V(s*(1.29+0.5*i as f32),0.,-0.56),0.27*s,0.,if s<0. {WINE}else{TEAL});
        }
    }
    let room=ease((t.u-0.56)*5.);
    aim(w,t,V(0.06,0.48+0.862*room,0.),-0.31+0.5*room,0.234-0.106*room,1.56+1.87*room);
}

fn field(w:&mut Art,t:Motion) {
    w.room([103,163,203]);floor(w,[100,127,61],11);
    let leap=(1.-((t.u-0.46)*3.72).powi(2)).max(0.);
    let contact=ease((t.u-0.71)*11.);
    for j in 0..3 {
        crowd(w,V(0.,0.16*leap-0.06*contact,-1.11-j as f32*0.73),10,0.69,0.76,[TEAL,WINE,INDIGO][j],t.u);
    }
    let deck=V(0.,0.39-0.11*contact+0.06*t.hits[0],0.57);
    w.block(deck,V(2.02,0.16,0.71),EBONY,6);
    w.block(deck+Z*0.73,V(1.81,0.041,0.045),PINK,4);
    for i in 0..8 {
        let x=-2.51+0.702*i as f32;
        let p=V(x,1.87+0.38*noise(i*61)+leap*(0.81+0.34*noise(i)),0.3+0.38*noise(i));
        let c=[PINK,LEMON,MINT,LILAC][i as usize%4];
        w.ball(p,0.35,c,10);
        for j in 0..5 {w.ball(p+xy(TAU*j as f32/5.)*0.229+Z*0.249,0.057,PEARL,8);}
        w.rod(p-Y*0.34,deck+X*(x*0.62),0.008,BONE,8);
    }
    let valve=deck+V(0.12,0.246,0.51);
    plate(w,valve,0.212,0.109,SALMON,9);w.control("Inflation",valve,0.223,2);
    aim(w,t,V(0.,1.58+0.39*leap-0.201*contact,0.),0.36-0.61*t.u,0.21-0.32*contact,4.07+0.55*leap-0.41*contact);
}

fn warning(w:&mut Art,t:Motion) {
    w.room([30,58,43]);floor(w,[48,77,53],5);
    for i in 0..8 {
        let p=V(i as f32*0.73-2.67,0.,-0.98);
        w.rod(p,p+Y*3.42,0.173,[41,87,68],1);
        for j in 0..4 {plate(w,p+Y*(0.52+j as f32*0.74),0.225,0.059,PEWTER,1);}
    }
    let base=V(-0.86,1.02,0.);
    let throw=ease((t.u-0.37)*8.)-ease((t.u-0.68)*5.);
    let angle=1.18-throw*(0.96+0.12*t.hits[1])+0.11*(TAU*t.u*2.2).sin();
    let point=base+xy(angle)*1.99+Z*0.48;
    face(w,base,0.46,0.181,EBONY,6);
    for s in TWO {beam(w,base+V(0.,s*0.099,0.18),point+Y*(s*0.099),0.039,0.07,SALMON,2);}
    for i in 0..32 {
        let spring=|j:f32| base.mix(point,j/32.)+Z*0.21+xy(angle+1.57)*(0.157*(j*1.36-TAU*t.u*2.).sin());
        w.rod(spring(i as f32),spring((i+1) as f32),0.024,BRASS,9);
    }
    face(w,point,0.291,0.129,WINE,2);
    face(w,point+Z*0.142,0.21,0.03,SALMON,4);
    w.control("Alarm spring",point+Z*0.17,0.28,1);
    aim(w,t,V(-0.21,1.79,0.21).mix(point,0.41*throw),-0.47+0.43*throw+0.36*t.u,0.08,3.99-1.21*throw);
}


fn cabin(w:&mut Art,t:Motion) {
    w.room([48,30,19]); floor(w,[87,51,24],7);
    for j in -5i32..=5 {w.block(V(j as f32*0.6,1.58,-1.34),V(0.29,1.6,0.15),[97,59,32],7);}
    let lamp=V(0.25,1.6,0.38);
    let buzz=(t.u*t.u*111.).sin();
    for i in -3..=3 {
        let c=V(i as f32*0.61,0.61,-0.58);
        let b=(i as f32*1.7+t.u*t.u*34.).sin();
        plate(w,c,0.27,0.54,EBONY,6);
        w.rod(c,c+Y*(0.93+0.26*b),0.132,PEWTER,1);
        plate(w,c+Y*(0.93+0.26*b),0.225,0.101,BRASS,9);
    }
    for i in 0..10 {
        let q=lamp+xz(TAU*i as f32*0.1)*0.38;
        w.rod(q-Y*0.52,q+Y*0.52,0.018,BRASS,9);
    }
    for s in TWO {plate(w,lamp+Y*(0.53*s),0.401,0.062,EBONY,6);}
    w.ellipsoid(lamp,V(0.255,0.391,0.255),[238,151,73],10);
    for i in -2..=2 {w.rod(lamp+V(-0.13,i as f32*0.079,0.26),lamp+V(0.13,i as f32*0.079+0.029*buzz,0.26),0.018,LEMON,4);}
    w.control("Throttle",lamp,0.37,1);
    let change=ease(t.u*2.7)-0.16*ease((t.u-0.42)*3.);
    aim(w,t,lamp,-0.88+1.62*change,0.22,2.77-0.54*change);
}
fn climb(w:&mut Art,t:Motion) {
    w.room([222,112,39]);floor(w,[92,53,35],7);
    let travel=4.37*t.u;
    let position=|u:f32| xz(u)*2.12+Y*(0.77*u+0.85);
    for i in -4..=27 {
        let a=i as f32*0.2;
        let p=position(a);
        slat(w,p,xz(a),V(0.77,0.079,0.219),BONE,8);
        let rail=p+xz(a)*0.69;
        w.rod(rail,rail+Y*0.83,0.021,EBONY,6);
        w.rod(rail+Y*0.83,position(a+0.2)+xz(a+0.2)*0.69+Y*0.83,0.051,BRASS,9);
        if i%2==0 {w.rod(p-xz(a)*0.7,p-xz(a)*0.7-Y*3.1,0.08,[155,83,44],7);}
    }
    let hand=position(travel)+xz(travel)*0.69+Y*0.83;
    w.ball(hand,0.184,LEMON,4);w.control("Rail",hand,0.219,3);
    aim(w,t,position(travel)+Y*0.31,1.98-travel,0.51,3.98-0.85*ease((t.u-0.66)*4.));
}

// A coach-built car uses a moving basis for trim, lamp sockets and hubs.
// Wheel centres, the dashboard and the two camera anchors share that basis.
#[derive(Clone,Copy)]
struct Auto { p:V, u:V, v:V, k:f32 }
impl Auto {
    fn new(p:V,heading:f32,k:f32)->Self {
        let u=xz(heading); Self{p,u,v:u.cross(Y),k}
    }
    fn at(self,x:f32,y:f32,z:f32)->V {self.p+(self.u*x+self.v.cross(self.u)*y+self.v*z)*self.k}
    fn panel(self,w:&mut Art,xyz:V,h:V,c:Color,m:u8) {
        w.add(Kind::Box,self.at(xyz.0,xyz.1,xyz.2),self.u*(h.0*self.k),
            self.v.cross(self.u)*(h.1*self.k),self.v*(h.2*self.k),c,m);
    }
    fn rake(self,w:&mut Art,from:V,to:V,r:f32,c:Color,m:u8) {
        let chord=(to-from)*0.5;
        w.add(Kind::Box,from+chord,chord,self.v.cross(chord).unit()*(r*self.k),self.v*(0.534*self.k),c,m);
    }
    fn body(self,w:&mut Art,c:Color,roof:f32,spin:f32) {
        let k=self.k;
        self.panel(w,V(0.,0.39,0.),V(1.63,0.19,0.648),c,2);
        self.panel(w,V(-0.091,0.555,0.),V(1.441,0.086,0.626),c,2);
        let cabin=roof>0.01;
        let nose=if roof<0.3 {0.164}else{0.371};
        let tail=if roof<0.3 {-0.65}else{-0.919};
        if cabin {
            let high=0.687+roof;
            self.panel(w,V((tail+nose)*0.5,0.65+roof*0.5,0.),V((nose-tail)*0.5,roof*0.5,0.526),[38,58,77],10);
            self.panel(w,V((tail+nose)*0.5,high,0.),V((nose-tail)*0.5+0.043,0.042,0.551),c,2);
            for (top,base) in [(nose,if roof<0.3 {0.968}else{0.779}),(tail,-1.272)] {
                self.rake(w,self.at(top,high,0.),self.at(base,0.63,0.),0.027,[55,78,101],10);
                for s in TWO {
                    w.rod(self.at(top,high,s*0.538),self.at(base,0.63,s*0.538),0.035*k,c,2);
                }
            }
        } else {
            self.panel(w,V(-0.36,0.652,0.),V(0.51,0.058,0.493),INK,6);
            self.panel(w,V(-0.76,0.848,0.),V(0.086,0.219,0.391),EBONY,11);
            self.rake(w,self.at(0.139,0.912,0.),self.at(0.52,0.632,0.),0.031,SKY,10);
            self.panel(w,V(0.14,0.91,0.),V(0.031,0.023,0.541),PEWTER,1);
        }
        self.panel(w,V(1.634,0.379,0.),V(0.046,0.089,0.42),INK,6);
        for s in TWO {
            if cabin {
                self.panel(w,V(-0.363,0.663+roof*0.5,0.537*s),V(0.039,roof*0.51,0.027),c,1);
                self.panel(w,V(-0.411,0.523,0.659*s),V(0.116,0.018,0.021),PEWTER,1);
            }
            self.panel(w,V(0.613,0.729,s*0.682),V(0.131,0.053,0.079),c,2);
            self.panel(w,V(1.61,0.511,0.439*s),V(0.055,0.058,0.164),PEARL,4);
            self.panel(w,V(-1.63,0.473,0.44*s),V(0.046,0.062,0.141),SALMON,4);
            self.panel(w,V(0.,0.296,0.662*s),V(1.56,0.024,0.016),PEWTER,1);
            for x in [-1.08,1.08] {
                let p=self.at(x,0.254,s*0.636);
                let out=self.v*(k*s);
                w.rod(p-out*0.143,p+out*0.099,k*0.263,INK,6);
                w.rod(p+out*0.10,p+out*0.134,k*0.173,PEWTER,1);
                let hub=p+out*0.146;
                for j in 0..3 {
                    let u=spin+j as f32*TAU/6.;
                    let d=(self.u*u.cos()+self.v.cross(self.u)*u.sin())*(0.152*k);
                    w.rod(hub-d,hub+d,0.019*k,INK,6);
                }
                w.ball(hub,0.051*k,BRASS,9);
            }
        }
    }
}
fn pedal_cars(w:&mut Art,t:Motion) {
    w.room([163,194,221]); floor(w,[102,109,113],8);
    let rise=ease((t.u-0.36)*3.94);
    for i in 0..21 {
        let a=i as f32*0.15;
        let p=xz(a)*3.7;
        slat(w,p,xz(a),V(0.139,0.21,0.272),if i%2==0 {PEARL}else{SALMON},2);
    }
    let mut pedal=O;
    for i in 0..2 {
        let angle=2.49-1.64*t.u+0.39*i as f32;
        let p=xz(angle)*(2.91-i as f32*0.92);
        let car=Auto::new(p,angle-1.57,0.45);
        car.body(w,if i==0 {PEARL}else{WINE},0.,t.u*31.);
        for s in TWO {
            car.panel(w,V(0.878,0.65,0.184*s),V(0.536,0.014,0.078),if i==0{WINE}else{PEARL},2);
            w.rod(car.at(-1.43,0.57,0.34*s),car.at(-1.81,0.815,0.34*s),0.024,PEWTER,1);
        }
        let grip=|s:f32| car.at(-1.81,0.815,0.34*s);
        w.rod(grip(-1.17),grip(1.17),0.029,INK,6);
        let runner=car.at(-2.37,0.,0.);
        let side=if car.v.0>0. {1.}else{-1.};
        let hands=[(grip(-side)-runner)*(1./0.411),(grip(side)-runner)*(1./0.411)];
        figure(w,Cut::Hardhat,runner,0.411,TEAL,BONE,0.282*car.u.0,(TAU*t.u*4.).sin(),hands);
        if i==0 {pedal=car.at(0.23,0.44,0.74);}
    }
    w.control("Pedals",pedal,0.22,1);
    aim(w,t,pedal+V(-0.36*rise,0.15,-0.34*rise),0.41-0.72*rise,0.12+0.86*rise,1.81+1.63*rise);
}
// Inside shots use the same metre scale as the shell. The road falls away
// below the windscreen and the hands share the steering wheel's local angle.
fn onboard(w:&mut Art,t:Motion,snow:bool,steer:f32) {
    w.room(if snow {[187,204,217]}else{[105,162,192]});
    let ground=if snow {PEARL}else{PEWTER};
    for j in 0..7 {
        let depth=(j as f32-t.u*11.).rem_euclid(7.)*1.77;
        w.block(V(0.,-0.13,-depth),V(14.,0.129,0.89),ground,0);
        let bend=steer*depth*0.47;
        for side in TWO {
            let marker=V(bend+side*2.08,0.,-depth);
            if snow {
                w.ellipsoid(marker,V(0.48,1.57,0.48),[56,94,83],11);
                w.ellipsoid(marker+Y*1.104,V(0.382,0.858,0.41),PEARL,8);
            }else{
                for i in 0..3 {
                    plate(w,marker+Y*(0.109+0.196*i as f32),0.198-0.049*i as f32,0.101,
                        if i==1 {PEARL}else{SALMON},2);
                }
            }
        }
        w.block(V(bend,0.014,-depth),V(0.056,0.013,0.484),if snow {PEWTER}else{PEARL},0);
    }
    w.block(V(0.,0.713,0.02),V(2.,0.349,0.225),INK,6);
    w.block(V(0.,0.969,0.251),V(1.96,0.032,0.024),PEWTER,1);
    for s in TWO {
        beam(w,V(1.132*s,1.02,0.051),V(0.834*s,2.13,0.37),0.095,0.138,EBONY,6);
        let dial=V(-0.175+0.157*s,0.955,0.289);
        face(w,dial,0.137,0.037,PEWTER,1);
        face(w,dial+Z*0.046,0.119,0.021,EBONY,6);
        for j in 0..9 {
            face(w,dial+xy(-0.31+j as f32*0.467)*0.093+Z*0.069,0.008,0.004,PEARL,4);
        }
        let needle=dial+Z*0.083;
        w.rod(needle,needle+xy(2.42-1.6*t.hits[1]-0.54*s)*0.095,0.009,SALMON,4);
    }
    let center=V(-0.17,0.82,0.611);
    w.ring(center,Z,0.341,0.036,INK,6);
    for j in 0..3 {
        let grip=center+xy(steer+[0.183,2.958,4.71][j])*0.34;
        beam(w,center,grip,0.033,0.021,PEWTER,1);
        if j==2 {continue;}
        let s=if j==0 {1.}else{-1.};
        let cuff=grip+V(0.213*s,-0.315,0.166);
        w.rod(cuff+V(0.213*s,-0.402,0.219),cuff,0.112,if snow {INDIGO}else{TEAL},11);
        w.rod(cuff,grip,0.071,EBONY,11);
        w.ellipsoid(grip,V(0.077,0.109,0.094),if snow {SALMON}else{BONE},11);
        w.ball(grip+V(-0.047*s,0.052,0.043),0.047,INK,11);
    }
    face(w,center,0.114,0.039,EBONY,6);
    face(w,center+Z*0.055,0.053,0.021,if snow {SALMON}else{TEAL},2);
    if snow {
        let p=V(0.493,1.149,0.421);
        mic(w,p,0.579,SALMON);
        w.block(p+V(0.,-0.273,-0.088),V(0.084,0.073,0.107),PEWTER,1);
        curve(w,p-Y*0.262,p+V(0.219,-0.618,0.121),p+V(0.384,-0.262,-0.143),0.012,INK,6);
        w.control("Cab mic",p,0.132,4);
    }else{
        w.control("Steering",center,0.307,4);
    }
    aim(w,t,V(0.014,1.141,0.387),0.113*steer,0.171,1.45+0.042*t.hits[0]);
}
fn snow(w:&mut Art,t:Motion) {
    if t.u>0.78 {onboard(w,t,true,0.42*(TAU*t.u*2.67).sin());return;}
    w.room([172,194,211]);floor(w,[229,234,232],8);
    for i in 0..19 {
        let p=V(i as f32*0.79-6.,0.12,-2.61-0.95*noise(i));
        let r=0.47+noise(i*72);
        w.ellipsoid(p,V(0.61,r,0.77),[52,88,84],11);
        w.ellipsoid(p+Y*(r*0.69),V(0.46,0.51*r,0.52),PEARL,8);
    }
    let jump=(1.-((t.u-0.42)*3.27).powi(2)).max(0.);
    let p=V(8.*t.u-4.,1.24*jump,0.);
    let mut car=Auto::new(p,0.13,1.);
    let pitch=jump*(0.42-t.u)*1.61;
    car.u=car.u*pitch.cos()+Y*pitch.sin();
    car.body(w,[21,72,148],0.351,-39.*t.u);
    car.panel(w,V(-1.53,0.81,0.),V(0.124,0.044,0.679),SALMON,2);
    for s in TWO {
        car.panel(w,V(0.02,0.474,0.67*s),V(0.46,0.124,0.012),PEARL,8);
        car.panel(w,V(-1.486,0.658,0.47*s),V(0.033,0.128,0.022),INK,6);
        for j in 0..2 {
            let lens=car.at(1.64,0.627,s*(0.092+0.205*j as f32));
            w.rod(lens,lens+car.u*0.109,0.092,PEWTER,1);
            w.rod(lens+car.u*0.109,lens+car.u*0.122,0.069,LEMON,4);
        }
    }
    car.panel(w,V(0.983,0.663,0.),V(0.214,0.046,0.263),INK,6);
    for i in 0..31 {
        let f=(noise(i)+t.u*2.).fract();
        w.ball(p+V(-1.-2.4*f,0.7*f*(1.-f)+0.23,0.9*noise(i*9)),0.039+0.101*f,PEARL,8);
    }
    let receiver=car.at(0.26,0.933,0.629);
    mic(w,receiver,0.46,SALMON); w.control("Cab mic",receiver,0.166,4);
    aim(w,t,V(p.0*0.82,0.98+jump*0.42,0.),0.42-0.55*t.u,0.117-0.099*jump,3.65);
}
fn archive(w:&mut Art,t:Motion) {
    w.room([175,175,158]);floor(w,[131,124,111],8);
    for s in TWO {
        for j in 0..9 {
            let at=V(-6.+j as f32*1.36,0.,s*1.98);
            w.rod(at,at+Y*0.53,0.027,EBONY,7);
            w.rod(at+Y*0.44,at+V(1.36,0.44,0.01),0.016,BONE,11);
        }
    }
    crowd(w,V(0.1,0.,-2.71),11,0.62,0.75,[74,74,73],0.14*t.u);
    let p=V(-4.11+9.32*t.u,0.,0.58*(TAU*t.u).sin());
    let car=Auto::new(p,0.46*(TAU*t.u).cos(),1.);
    car.body(w,[200,198,181],0.483,-TAU*t.u*6.);
    for s in TWO {
        let lamp=car.at(1.568,0.583,0.486*s);
        w.rod(lamp,lamp+car.u*0.138,0.115,EBONY,1);
        w.rod(lamp+car.u*0.138,lamp+car.u*0.153,0.084,BONE,8);
        for x in [-1.079,1.079] {
            let ax=car.at(x,0.276,0.671*s);
            w.add(Kind::Sphere,ax+Y*0.181,car.u*0.432,Y*0.144,car.v*0.107,[178,172,146],2);
        }
    }
    for i in -3..=3 {car.panel(w,V(1.683,0.381,i as f32*0.081),V(0.014,0.093,0.017),PEWTER,1);}
    car.panel(w,V(0.02,0.472,0.664),V(0.37,0.121,0.023),INK,0);
    for i in 0..54 {
        let f=(noise(i)+t.u*1.835).fract();
        let at=p+V(-1.-f*4.83,0.113+f*noise(i*71),1.21-2.2*noise(i*26));
        w.ellipsoid(at,V(0.053+0.174*f,0.023+0.077*f,0.049),blend([129,117,95],[180,171,153],noise(841*i)),0);
    }
    let window=car.at(0.46,0.85,0.58);
    w.control("Wheel mic",window,0.286,4);
    let cab=ease((t.u-0.48)*13.)-ease((t.u-0.66)*14.);
    let pass=ease((t.u-0.71)*6.);
    if pass>0.1 {
        let trackside=V(-0.56,0.556,1.98);
        mic(w,trackside,0.66,PEWTER);
        w.control("Track mic",trackside,0.24,4);
    }
    aim(w,t,V(p.0*0.56,0.86,0.).mix(window,cab).mix(V(-0.35,0.67,0.),pass),
        -0.31-0.26*cab+0.34*pass,0.26-0.14*cab,4.14-2.72*cab-0.65*pass);
}
fn cones(w:&mut Art,t:Motion) {
    w.room([115,159,186]);floor(w,[137,141,148],8);
    let lap=(t.u*1.38).fract()*TAU;
    if t.u>0.76 {onboard(w,t,false,0.874*(lap*1.98).sin());return;}
    let steering=ease((t.u-0.62)*6.);
    for s in TWO {
        for j in 0..13 {
            let p=xz(j as f32*TAU/13.)*1.26+X*(2.18*s);
            plate(w,p,0.19,0.032,INK,6);
            for i in 0..3 {plate(w,p+Y*(0.093+i as f32*0.122),0.128-0.033*i as f32,0.062,if i==1 {PEARL}else{SALMON},2);}
        }
    }
    let p=V(4.12*lap.cos(),0.,2.34*(2.*lap).sin());
    let car=Auto::new(p,(4.68*(2.*lap).cos()).atan2(-4.12*lap.sin()),0.62);
    car.body(w,TEAL,0.348,-lap*7.);
    let wheel=car.at(0.31,0.922,0.495);
    for s in TWO {car.panel(w,V(0.982,0.661,0.237*s),V(0.344,0.023,0.063),LEMON,2);}
    w.control("Steering",wheel,0.194,4);
    aim(w,t,O.mix(wheel,0.64*steering),-0.17+0.29*steering,1.33-0.58*steering,6.94-3.57*steering);
}

fn coupe(w:&mut Art,t:Motion) {
    w.room([14,21,45]);floor(w,[27,38,53],1);
    for i in 0..14 {
        let x=i as f32*0.66-4.1;
        w.block(V(x,1.71,-1.85),V(0.299,1.69,0.13),if i%3==0{INDIGO}else{TEAL},10);
        for j in 0..4 {
            w.block(V(x,0.56+j as f32*0.66,-1.7),V(0.29,0.017,0.024),if i%2==0 {MINT}else{PINK},4);
        }
        w.block(V(x,2.6,-1.08),V(0.326,0.041,0.86),if i%2==0 {PEARL}else{PINK},2);
    }
    let car=Auto::new(O,0.16,1.17);
    car.body(w,[163,180,201],0.238,0.12);
    car.panel(w,V(1.556,0.208,0.),V(0.219,0.048,0.686),INK,6);
    car.panel(w,V(-1.489,0.712,0.),V(0.167,0.028,0.653),PEWTER,1);
    for s in TWO {
        car.panel(w,V(-1.49,0.632,0.534*s),V(0.083,0.074,0.028),EBONY,6);
        car.panel(w,V(0.17,0.192,0.656*s),V(0.849,0.05,0.052),INK,6);
        for i in 0..3 {
            let slot=car.at(-0.731+0.088*i as f32,0.487,0.671*s);
            w.rod(slot,slot+car.u*0.079-Y*0.153,0.027,EBONY,6);
        }
        let pipe=car.at(-1.573,0.239,0.277*s);
        w.rod(pipe,pipe-car.u*0.184,0.073,PEWTER,1);
        w.rod(pipe-car.u*0.184,pipe-car.u*0.196,0.054,INK,6);
    }
    for j in 0..6 {
        let x=-1.24+(2.51*t.u+0.037*j as f32)%2.51;
        car.panel(w,V(x,0.44,0.661),V(0.017,0.113,0.016),if j<3 {SKY}else{PINK},if j==0||j==3{4}else{10});
    }
    let button=car.at(0.14,0.66,0.658);
    car.panel(w,V(0.14,0.66,0.658),V(0.131,0.033,0.023),PEWTER,1);
    w.control("Window",button,0.173,1);
    let glide=ease((t.u-0.34)*3.11)-ease((t.u-0.736)*3.79);
    aim(w,t,V(0.11,0.87,0.13).mix(button,glide),0.78-0.9*glide-1.14*t.u,0.112,3.21-1.72*glide);
}


// S095–102. Pass a prop through several musical answers.
fn roof(w:&mut Art,t:Motion) {
    w.room([95,85,91]);floor(w,[60,60,64],5);
    for j in -5i32..=5 {
        let p=V(j as f32*0.81,0.82,-3.47);
        w.block(p,V(0.39,0.91+noise((j+7) as u32),0.39),[54,47,52],6);
        for i in 0..4 {w.block(p+V(0.086,0.251*i as f32,0.408),V(0.143,0.049,0.014),BONE,4);}
    }
    let reply=ease((t.u-0.42)*5.);
    let knot=V((reply-0.5)*0.961,1.52+0.229*(reply*3.14).sin(),0.47);
    for s in TWO {
        let p=V(s*0.91,0.,s*(reply-0.5)*0.49);
        let reach=if s<0. {1.-ease((reply-0.54)*2.21)}else{ease(reply*2.19)};
        let grip=V(-0.429*s,1.137,0.25).mix((knot-p)*(1./1.05),reach);
        let microphone=V(0.029*s,1.49,0.356);
        let hands=if s<0. {[microphone,grip]}else{[grip,microphone]};
        let cap=if s<0. {Cut::Cap}else{Cut::Earphones};
        let head=figure(w,cap,p,1.05,if s<0. {INK}else{PEWTER},BONE,-0.136*s,0.22,hands);
        mic(w,head+V(0.168*s,-0.171,0.33),0.786,PEWTER);
        crowd(w,V((1.91+0.49*reply)*s,0.,-1.11),5,0.51,0.86,EBONY,t.u);
    }
    for i in 0..13 {
        let q=|j:f32| knot+V((0.47-reply)*j*0.112+0.018*j*(TAU*t.u*2.-j*0.369).sin(),
            -0.079*j,0.012*j*(TAU*t.u+j*0.46).sin());
        beam(w,q(i as f32),q((i+1) as f32),0.103,0.04,SALMON,11);
    }
    w.control("Scarf",knot,0.21,3);
    aim(w,t,V(knot.0*0.71,1.36,0.25),0.29-0.53*reply,0.07,2.52+0.63*reply);
}
fn cassette(w:&mut Art,t:Motion) {
    w.room([26,38,81]);
    for j in 0..17 {
        let x=j as f32*0.58-4.68;
        let h=0.72+2.31*noise(j*31);
        w.block(V(x,h*0.5,-2.14),V(0.276,h*0.5,0.34),INDIGO,6);
        for i in 0..4 {w.block(V(x,h-0.16*i as f32,-1.78),V(0.185,0.015,0.022),if j%3==0{PINK}else{SUNSET},4);}
    }
    for j in 0..9 {
        let at=V(-4.+8.*(t.u*2.+noise(j)).fract(),0.25+0.39*noise(j*61),-0.87);
        w.block(at,V(0.38,0.022,0.035),if j%2==0{SALMON}else{BONE},4);
    }
    let p=V(0.17*(TAU*t.u).sin(),1.18,0.42);
    w.block(p,V(1.81,1.03,0.185),[23,22,47],6);
    w.block(p+Z*0.19,V(1.61,0.798,0.042),[73,82,132],10);
    for s in TWO {
        let reel=p+V(s*0.772,0.044,0.241);
        face(w,reel,0.598,0.047,INK,6);
        face(w,reel+Z*0.061,0.414,0.034,PEARL,8);
        for i in 0..6 {
            let at=reel+xy(TAU*(t.u*4.+i as f32/6.))*0.279+Z*0.106;
            face(w,at,0.069,0.021,if i==0{PINK}else{INDIGO},2);
        }
        face(w,reel+Z*0.14,0.128,0.029,INK,6);
        if s>0. {w.control("Take-up spool",reel+Z*0.14,0.37,3);}
    }
    for y in [-0.63,0.65] {w.rod(p+V(-0.79,y,0.316),p+V(0.79,y,0.316),0.021,EBONY,11);}
    for i in 0..11 {w.block(p+V(-0.39+0.079*i as f32,-0.914,0.196),V(0.036,0.054,0.03),BRASS,9);}
    aim(w,t,p+Y*0.457,0.138*(TAU*t.u).sin(),0.06,3.43+1.23*ease((t.u-0.427)*3.));
}
fn tandem(w:&mut Art,t:Motion) {
    w.room([12,36,52]);floor(w,[32,50,53],8);
    for j in 0..25 {
        let x=j as f32*0.41-5.;
        let p=V(x,0.034,1.49*(x*0.89).sin());
        for s in TWO {w.block(p+Z*(2.08*s),V(0.208,0.027,0.049),if j%3==0 {SKY}else{BONE},4);}
    }
    let mut hub=O;
    for i in 0..2 {
        let x=-3.27+t.u*7.7-2.37*i as f32;
        let a=x*0.89;
        let car=Auto::new(V(x,0.,1.49*a.sin()),0.74*a.cos()-0.33*a.sin(),0.68);
        car.body(w,if i==0{PEARL}else{TEAL},0.346,-t.u*57.);
        if i==0 {
            hub=car.at(1.08,0.264,0.798);
            for s in TWO {car.panel(w,V(-1.41,0.671,0.538*s),V(0.042,0.191,0.031),INK,6);}
            car.panel(w,V(-1.41,0.887,0.),V(0.138,0.034,0.778),INK,6);
        }else{
            car.panel(w,V(0.948,0.687,0.),V(0.31,0.058,0.273),INK,6);
            for s in TWO {car.panel(w,V(0.01,0.49,0.668*s),V(0.52,0.072,0.036),LEMON,2);}
        }
        for j in 0..12 {
            let p=car.at(-1.36-0.219*j as f32,0.16+0.49*noise(j),0.55);
            w.ball(p,0.079+0.16*noise(j*57),[77,105,117],0);
        }
    }
    w.control("Axle",hub,0.218,1);
    let slice=(t.u*8.).floor() as i32;
    if matches!(slice,0|4) {aim(w,t,hub+V(-0.41,0.16,-0.28),0.87,0.271,1.63);}
    else if slice==1 {aim(w,t,hub+V(-0.59,0.281,-0.36),-0.139,0.32,1.39);}
    else {
        let x=-4.455+t.u*7.7;
        let center=V(x,0.427,0.741*(x*0.89).sin());
        aim(w,t,center,-0.41+0.84*t.u,0.54+0.224*(TAU*t.u).sin(),5.37);
    }
}

fn circle(w:&mut Art,t:Motion) {
    let reply=ease((t.u-0.47)*7.);
    w.room([125,158,138]);floor(w,[171,131,92],8);
    for i in 0..9 {
        let p=V(-3.31+0.82*i as f32,1.7,-2.73);
        w.block(p,V(0.41,1.64,0.26),[WINE,TEAL,BRASS][i%3],2);
        w.block(p+Z*0.28,V(0.24,0.47,0.03),INK,6);
    }
    for s in TWO {
        crowd(w,V(1.83*s,0.12*reply*t.hits[0],-0.82),5,0.53,0.78,if s<0. {TEAL}else{WINE},reply*t.u*4.);
    }
    let step=(TAU*t.u*3.).sin();
    figure(w,Cut::Band,O,1.05,SALMON,BONE,0.23*step,step,[V(-0.57,1.41-0.37*step,0.21),V(0.54,1.55+0.47*step,0.23)]);
    for s in TWO {
        let foot=V(s*(0.19+0.16*step.abs()),0.24+(s*0.19*step).max(0.),s*0.26*step)*1.05;
        plate(w,foot,0.132,0.055,if step*s>0.{LEMON}else{MINT},4);
        if s>0. {w.control("Ankle cuff",foot,0.21,0);}
    }
    w.ring(V(0.,0.019,0.),Y,1.13,0.036,PEARL,8);
    aim(w,t,V(0.,1.13,0.04),0.41*(t.u*TAU).cos(),0.08,2.75+1.12*reply);
}
fn ember(w:&mut Art,t:Motion) {
    w.room([37,20,47]);floor(w,EBONY,6);
    let fourth=ease((t.u-0.62)*8.);
    let age=(t.u*4.44).fract();
    let height=if t.u>0.903 {0.}else{(age*3.14159).sin()*(0.142+0.36*t.u+0.639*fourth)};
    let pos=V(-0.69+fourth*1.41,height,0.);
    for i in 0..3 {
        let p=V((i as f32-1.)*1.92,1.74,-1.25+0.19*i as f32);
        w.block(p,V(1.046,1.46,0.032),[WINE,INDIGO,TEAL][i],11);
        for j in 0..9 {
            let x=j as f32*0.213-0.93;
            beam(w,p+V(x,-1.51,0.036),p+V(x+0.57,0.36+noise(j),0.068),0.042,0.016,[SALMON,SKY,LEMON][i],2);
        }
    }
    let head=figure(w,Cut::Crest,pos,1.,INK,BONE,0.213-0.124*fourth,0.63*(1.-ease((t.u-0.858)*19.)),[V(-0.61,1.29,0.21),V(0.69,1.76,0.31)]);
    for i in 0..38 {
        let u=noise(i*37);let p=head+V(-1.84*u,0.45*noise(i)-u*0.64,0.22);
        w.rod(p,p+V(0.07+0.28*u,0.12*noise(i*83),0.),0.019+0.026*u,if i%3==0{LEMON}else{SALMON},4);
    }
    face(w,head+Z*0.249,0.087,0.03,LEMON,4);
    w.control("Flare",head+Z*0.26,0.16,3);
    let flash=(1.-age*3.).max(0.)*(1.-fourth);
    aim(w,t,head-Y*((0.74+0.162*fourth)*(1.-flash)),0.44-0.72*fourth,0.08,3.16-1.87*flash);
}
fn mango(w:&mut Art,t:Motion) {
    w.room([233,159,153]);floor(w,[121,78,61],7);
    let spin=TAU*t.u;
    let lift=ease((t.u-0.21)*2.34)-ease((t.u-0.82)*9.);
    for i in -1i32..=1 {
        let high=if i==0 {0.57+0.39*lift}else{0.36};
        let p=V(1.54*i as f32,high,0.);
        w.block(p,V(0.717,high,0.57),if i==0{BRASS}else{PEWTER},9);
        numeral(w,p+Z*0.59,0.116,[2,1,3][(i+1) as usize],PEARL);
    }
    let c=Y*(1.18+0.78*lift);
    for i in 0..11 {plate(w,c+Y*(0.032*i as f32),0.33+0.041*i as f32,0.028,PEWTER,1);}
    w.ring(c+Y*0.364,Y,0.77,0.033,PEARL,1);
    let p=c+Y*(0.63+0.41*lift)+xz(2.*spin)*0.097;
    let u=xz(spin*2.);
    let major=(Y+u*0.44).unit();
    w.add(Kind::Sphere,p,major*0.486,major.cross(u).unit()*0.325,major.cross(major.cross(u)).unit()*0.35,[154,209,38],2);
    w.rod(p+major*0.41,p+major*0.57,0.034,[105,67,34],7);
    w.ellipsoid(p+major*0.53+X*0.136,V(0.207,0.034,0.073),TEAL,2);
    w.control("Bowl rim",c+V(0.,0.32,0.731),0.231,3);
    for i in 0..23 {
        let x=3.12-6.24*noise(i);
        if (x-(x/1.54).round()*1.54).abs()>0.37 {w.ball(V(x,0.164+0.147*noise(i*31),1.18),0.154,[152,188,42],2);}
    }
    aim(w,t,c+Y*(0.038-0.188*lift),0.196*(spin*0.5).sin(),0.181,3.33+1.18*lift);
}

fn ushers(w:&mut Art,t:Motion) {
    let catch=ease((t.u-0.32)*3.2);
    let reply=ease((t.u-0.67)*19.);
    w.room(blend([212,169,121],[182,17,28],reply));floor(w,[73,44,37],7);
    for i in -6..=6 {w.block(V(0.47*i as f32,1.54,-1.73),V(0.226,1.54,0.136),blend([125,83,45],WINE,reply),11);}
    for s in TWO {
        let response=if s>0.{catch}else{1.-catch};
        let p=V(s*1.32,0.,0.096*response);
        let head=p+V(-0.19*s*response,2.07+0.13*response,0.);
        w.rod(p+Y*0.84,head,0.078,BONE,8);
        w.ellipsoid(head,V(0.336,0.334,0.291),BONE,8);
        w.block(head-Y*0.263+Z*0.064,V(0.208,0.118,0.168),BONE,8);
        for side in TWO {
            face(w,head+V(side*0.128,0.013,0.225),0.093,0.052,INK,6);
            let toe=p+V(side*0.26,0.09,0.19*side*response);
            w.rod(p+V(side*0.11,0.96,0.),toe,0.073,BONE,8);
            w.ellipsoid(toe+Z*0.069,V(0.092,0.077,0.154),BONE,8);
            let shoulder=p+V(side*0.34,1.58,0.);
            let elbow=shoulder+V(0.114*side,-0.39,0.076);
            let hand=if side*s<0. {p+V(-0.49*s,1.17+0.24*response,0.387)}else{elbow+V(0.229*s,0.25*response,0.28)};
            stroke(w,&[head-Y*0.46,shoulder,elbow,hand],0.063,BONE,8);
            w.ball(hand,0.086,BONE,8);
        }
        for i in 0..5 {
            let root=p+Y*(1.04+0.103*i as f32);
            w.ellipsoid(root,V(0.22+i as f32*0.029,0.048,0.155),BONE,8);
        }
        for i in -2..=2 {w.block(head+V(i as f32*0.063,-0.241,0.238),V(0.012,0.036,0.012),INK,6);}
    }
    let token=V(-0.83+catch*1.66,1.41+4.*catch*(1.-catch),0.49);
    face(w,token,0.204,0.062,BRASS,9);
    face(w,token+Z*0.072,0.065,0.014,INK,6);
    w.control("Coat token",token,0.218,3);
    aim(w,t,V((catch-0.5)*0.81,1.32-0.043*reply,0.1),-0.28+0.53*catch,0.073,3.37-0.14*reply);
}


// S104–110. The punchline is the last change of direction, not a title card.
fn sieve(w:&mut Art,t:Motion) {
    w.room([45,25,40]);floor(w,[73,44,37],7);
    let voice=ease((t.u-0.18)*4.);
    for i in 0..21 {
        let x=i as f32*0.237-2.37;
        let f=(t.u*2.+i as f32*0.067).fract();
        let on=if f<0.23 && voice>0.05 {1.} else {0.};
        w.block(V(x,0.23-0.069*on,0.81),V(0.114,0.071,0.51),PEARL,8);
        if !matches!(i%7,2|6) {w.block(V(x+0.11,0.34,0.57),V(0.064,0.091,0.268),INK,6);}
        if voice>0.04 {
            let drift=(x-0.74*(t.u*TAU).cos()).signum()*0.674*ease(f*2.1);
            w.ellipsoid(V(x+drift,0.34+f*2.35*voice,0.893-1.56*f),V(0.037,0.096,0.037),if i%2==0{SKY}else{PINK},4);
        }
    }
    let p=V(0.74*(t.u*TAU).cos(),1.69+0.14*t.hits[3],0.);
    for j in 0..9 {plate(w,p+Y*(0.071*j as f32),0.39+0.05*j as f32,0.049,PEWTER,1);}
    for i in -4..=4 {
        for j in 0..4 {
            let at=p+Y*(0.145+0.11*j as f32)+xz(1.57+i as f32*0.249)*(0.51+0.076*j as f32);
            w.ball(at,0.051,INK,6);
        }
    }
    for s in TWO {
        let leg=p+X*(s*0.28);
        let shoe=V(leg.0+s*0.081,0.47+0.26*((TAU*t.u*3.).sin()*s).max(0.),0.43);
        stroke(w,&[leg,leg+V(0.07*s,-0.6,0.24),shoe],0.049,BRASS,9);
        w.ellipsoid(shoe,V(0.117,0.092,0.271),EBONY,6);
        w.ring(p+V(0.807*s,0.4,0.),Z,0.177,0.034,PEWTER,1);
    }
    plate(w,p+Y*0.64,0.419,0.056,INK,6);plate(w,p+Y*0.854,0.279,0.201,INK,11);
    plate(w,p+Y*0.751,0.287,0.047,BRASS,9);
    plate(w,p+Y*1.052,0.282,0.014,PEWTER,1);
    w.control("Colanderino",p+Z*0.649,0.37,3);
    aim(w,t,V(0.,1.4,0.29),-0.11+0.24*t.u,0.21,3.54);
}
fn splice(w:&mut Art,t:Motion) {
    let cut=ease((t.u-0.47)*21.);
    w.room([80,103,114]);floor(w,[120,73,53],7);
    let line=V(0.,1.44,0.08);
    w.block(line,V(2.48,1.14,0.11),[73,86,99],6);
    for s in TWO {
        let reel=line+V(1.46*s,0.35,0.21);
        face(w,reel,0.68,0.066,INK,6);
        face(w,reel+Z*0.09,0.414,0.034,PEWTER,1);
        for i in 0..5 {face(w,reel+xy(TAU*(i as f32/5.+t.u))*0.279+Z*0.134,0.099,0.022,INK,6);}
    }
    let strip=line+V(0.,-0.59,0.29);
    w.block(strip,V(2.26,0.28,0.033),BONE,8);
    for i in 0..54 {
        let x=-2.18+4.36*(i as f32/54.+t.u*0.36+0.19*cut).fract();
        w.block(strip+V(x,0.,0.05),V(0.023,0.039+0.154*noise(i*27),0.017),if i%9==0{SALMON}else{INK},0);
    }
    let nib=strip+V(0.16,0.19-0.38*cut,0.11);
    w.block(strip+V(0.16,0.,0.079),V(0.013,0.247,0.008),SALMON,4);
    let tail=nib+V(0.68,1.34,0.056);
    w.rod(nib,tail,0.062,SALMON,2); w.rod(nib,nib-Y*0.12,0.028,EBONY,7);
    w.rod(tail,tail+Y*0.13,0.072,BRASS,9);w.control("Splice",nib,0.183,3);
    if t.u>0.46&&t.u<0.52 {
        for i in 0..31 {w.block(V(-1.+2.*noise(i),0.51+noise(i*17)*1.31,0.84),V(0.72,0.016,0.018),PEARL,4);}
    }
    aim(w,t,V(0.23,1.33-0.124*cut,0.16),0.23-0.45*cut,0.116,2.88-0.756*cut);
}
fn bakery(w:&mut Art,t:Motion) {
    w.room([228,197,165]);floor(w,[121,77,43],7);
    let reply=if t.u<0.52 {ease((t.u-0.21)*17.)}else{0.5+0.5*(TAU*t.u*4.).sin()};
    for s in TWO {
        let p=V(1.09*s,0.05,0.);
        let head=figure(w,Cut::Visor,p,1.06,if s<0. {SALMON}else{PEWTER},BONE,
            -0.13*s+0.134*(reply-0.5),0.09,[V(-0.49,1.29+0.29*reply,0.52),V(0.41,1.62-0.28*reply,0.4)]);
        if s>0. {
            w.ellipsoid(head+Y*0.21,V(0.275,0.132,0.259),INK,11);
            w.ellipsoid(head+V(-0.093,0.165,0.196),V(0.237,0.032,0.17),INK,11);
        } else {
            w.block(p+V(0.,1.21,0.224),V(0.242,0.432,0.054),[248,104,23],11);
            for i in -1i32..=1 {w.ball(head+V(0.146*i as f32,0.266,0.),0.181,PEARL,11);}
        }
    }
    w.block(V(0.,0.53,0.81),V(2.48,0.53,0.42),[152,81,39],7);
    for i in 0..6 {
        let p=V(-1.95+0.37*i as f32,1.19,0.814);
        w.ellipsoid(p,V(0.171,0.15,0.328),[208,121,42],8);
        for j in -1..=1 {w.ellipsoid(p+V(0.018,0.126,0.112*j as f32),V(0.086,0.024,0.044),BONE,8);}
    }
    let register=V(0.186,1.281,0.931);
    w.block(register,V(0.368,0.218,0.224),TEAL,2);
    for i in 0..9 {
        let p=register+V((i%3) as f32*0.179-0.18,(i/3) as f32*0.125-0.124,0.254);
        face(w,p,0.052,0.041,if i==(reply*8.) as i32{LEMON}else{PEARL},8);
    }
    w.control("Price keys",register+Z*0.31,0.271,3);
    aim(w,t,V((reply-0.5)*0.8,1.59,0.48),-0.19+0.39*reply,0.09,2.63-0.43*ease((t.u-0.62)*6.));
}

fn umbrella(w:&mut Art,t:Motion) {
    w.room([17,46,29]);floor(w,[65,119,76],1);
    let fall=ease((t.u-0.43)*3.2);
    let roll=ease((t.u-0.69)*3.8);
    for s in TWO {
        w.block(V(s*2.93,1.56,-0.52),V(0.046,1.53,0.061),LIME,4);
        w.block(V(0.,1.56+s*1.52,-0.52),V(2.96,0.041,0.046),LIME,4);
    }
    let flutter=(TAU*t.u*1.81).sin();
    let panic=fall-0.51*roll;
    let head=figure(w,Cut::Visor,V(-1.54+0.81*roll,0.,0.),1.06,INDIGO,PEARL,
        0.15+0.054*flutter+0.22*panic,0.26+0.61*roll,
        [V(-0.315-0.24*panic,1.2+0.67*panic,0.27),V(0.69+0.26*panic,1.42+0.188*flutter+0.256*panic,0.34)]);
    plate(w,head+Y*0.173,0.254,0.026,WINE,11);
    plate(w,head+Y*0.244,0.173,0.087,WINE,11);
    let stand=V(-0.36,0.74,0.36);
    plate(w,stand,0.421,0.084,BRASS,9);w.rod(stand-Y*0.74,stand,0.096,PEWTER,1);
    let dir=xy(1.57-1.41*fall+0.137*flutter*(1.-0.83*fall));
    let center=stand+dir*1.51+V(0.49*fall+1.16*roll,-0.12*fall,0.016);
    let ribs=Z.cross(dir);
    w.rod(center-dir*1.49,center+dir*0.43,0.034,EBONY,6);
    for i in 0..22 {
        let a=i as f32*TAU/22.+3.28*roll+1.78*t.u;
        let out=ribs*a.sin()+Z*a.cos();
        let top=center+dir*0.34;
        let rim=center+out*0.739;
        let u=(rim-top).unit();
        let v=u.cross(dir).unit();
        w.add(Kind::Sphere,top.mix(rim,0.51),u*0.47,v*0.126,u.cross(v)*0.09,if i%2==0 {PINK}else{WINE},11);
        w.ball(rim,0.039,BRASS,9);
    }
    let seal=stand+Z*0.43;
    face(w,seal,0.169,0.049,SALMON,9); w.control("Evidence stamp",seal,0.19,2);
    aim(w,t,V(-0.17+0.95*roll,1.42-0.085*fall,0.16),-0.31+0.46*fall+0.22*t.u,0.14,3.48+0.38*roll);
}

fn bank_shot(w:&mut Art,t:Motion) {
    let fade=ease((t.u-0.79)*9.);
    let dim=|c|blend(c,INK,fade);
    w.room(dim([62,114,213]));floor(w,dim([55,79,132]),5);
    for i in -4..=4 {
        let x=i as f32*0.68;
        w.block(V(x,1.31,-0.82),V(0.326,1.34,0.161),dim(INDIGO),10);
        w.block(V(x,2.63,-0.69),V(0.271,0.058,0.081),dim(MINT),4);
    }
    let origin=V(-2.01,0.36,0.33);
    let bank=V(0.42,2.56,0.33);
    let goal=V(1.93,1.05,0.33);
    let r=((t.u-0.11)/0.66).clamp(0.,1.);
    let point=|u:f32| if u<0.61 {origin.mix(bank,u/0.61)}else{bank.mix(goal,(u-0.61)/0.39)};
    w.ring(goal,Z,0.49,0.078,dim(if r>=1.{LEMON}else{MINT}),4);
    for s in TWO {
        w.rod(goal+X*(s*0.48),goal+V(0.48*s,1.77,0.),0.034,dim(PEARL),1);
    }
    let p=point(r);
    for i in 1..16 {
        let u=r-0.011*i as f32;
        if u>0. {w.ball(point(u),0.078-0.004*i as f32,dim(SKY),4);}
    }
    face(w,p,0.178,0.068,dim(PINK),2); face(w,p+Z*0.086,0.073,0.021,dim(PEARL),4);
    w.control("Disc",p,0.21,0);
    if fade>0.51 {
        // A three-part end mark falls still as the arena goes dark.
        for i in -1i32..=1 {w.block(V(0.114*i as f32,1.39,0.51),V(0.034,0.12,0.038),PEARL,4);}
    }
    aim(w,t,V(0.09,1.37,0.185).mix(p,0.17),-0.12+0.27*r,0.074,3.38);
}

fn peace(w:&mut Art,t:Motion) {
    // Hand-laid Arabic "salaam". The three teeth join the lam-alif from
    // the right. The final mim is isolated, with its tail below the line.
    w.room([5,8,18]);
    let phrase=ease((t.u-0.19)*5.);
    let ink=blend([18,30,61],[68,155,192],phrase);
    let face_color=blend([149,109,91],[29,34,52],phrase);
    let head=V(-1.53-0.11*phrase,1.62,-0.13);
    w.ellipsoid(head,V(0.58,0.811,0.51),face_color,8);
    w.ellipsoid(head+V(-0.267,0.186,-0.04),V(0.56,0.88,0.57),INK,11);
    w.ellipsoid(head+V(0.543,-0.064,0.19),V(0.124,0.087,0.085),face_color,8);
    w.ellipsoid(head+V(0.338,0.16,0.34),V(0.145,0.033,0.071),INK,6);
    w.ellipsoid(head-Y*0.92,V(0.96,0.53,0.44),INDIGO,11);
    let line=V(0.53,1.33+0.07*t.hits[3],0.56);
    let pt=|x:f32,y:f32| line+V(x,y,0.);
    for i in 0..3 {
        let x=1.29-0.326*i as f32;
        curve(w,pt(x,0.22),pt(x-0.13,-0.17),pt(x-0.326,0.22),0.042,ink,4);
    }
    stroke(w,&[pt(0.312,0.22),pt(0.258,0.036),pt(0.03,0.022),pt(-0.133,0.26),pt(-0.171,0.826)],0.041,ink,4);
    curve(w,pt(0.089,0.73),pt(-0.116,-0.036),pt(-0.474,0.018),0.042,ink,4);
    arc(w,pt(-0.842,0.071),0.142,0.,TAU,0.046,ink,4);
    curve(w,pt(-0.746,-0.021),pt(-1.26,0.12),pt(-1.026,-0.49),0.046,ink,4);
    let handle=pt(1.44,-0.23);
    w.ball(handle,0.076,BRASS,9);w.control("Phrase",handle,0.146,3);
    aim(w,t,V(-0.145,1.34,0.04),0.13-0.176*t.u,0.018,3.32-0.116*phrase);
}

fn terrace(w:&mut Art,t:Motion) {
    w.room([37,77,77]);floor(w,[30,111,66],11);
    let second=t.u>0.51;
    let u=if second {(t.u-0.51)/0.49}else{t.u/0.51};
    let impact=ease((u-0.34)*8.);
    let chant=ease((u-0.59)*4.);
    for row in 0..3 {
        let p=V(0.,0.53*row as f32,-1.34-0.82*row as f32);
        w.block(p,V(5.1,0.08,0.51),[70,97,97],8);
        if impact>0.05 {crowd(w,p,11,0.717,0.58,[TEAL,WINE,PEARL][row],chant*0.44);}
    }
    w.block(V(0.,0.017,0.76),V(5.,0.017,0.044),PEARL,4);
    let foot=V(-0.54,0.02,0.28);
    let kit=if second {WINE}else{PEARL};
    let step=-0.84+impact*1.84;
    figure(w,Cut::Band,foot,1.,kit,BONE,0.28-0.46*impact,step,[V(-0.72,1.23+0.82*chant,0.09),V(0.61,1.56+0.61*chant,0.07)]);
    let goal=ease((u-0.445)*2.16);
    let ball=V(0.041+2.35*goal,0.251+1.4*goal-0.43*goal*goal,0.658-0.32*goal);
    w.ball(ball,0.213,PEARL,8);
    for i in 0..7 {
        let p=ball+xy(i as f32*TAU/7.+8.*goal)*0.162+Z*0.114;
        w.ball(p,0.048,INK,6);
    }
    w.control("Volley",ball,0.222,0);
    let stand=V(-1.37,1.21,-0.74);
    w.rod(stand-Y*0.46,stand+Y*0.39,0.061,PEWTER,1);
    w.ball(stand+Y*0.39,0.089,SALMON,4);
    w.control("Terrace",stand+Y*0.39,0.196,4);
    aim(w,t,V(-0.18+goal*0.63,1.046+0.376*chant,0.193),-0.289+0.58*impact,0.117,3.34+1.08*chant);
}

pub(super) fn build(id:u32,w:&mut Art,t:Motion) {
    // Studio's faders are linear from silence through unity to double gain.
    let t=Motion { gain:t.gain.map(|x| (x*0.5).clamp(0.,1.)), ..t };
    match id {
        52 => harbour(w,t),
        53 => relay(w,t),
        54 => night_class(w,t),
        55 => keeper(w,t),
        56 => opera(w,t),
        57 => captains(w,t),
        58 => quarry(w,t),
        59 => porter(w,t),
        60 => foil(w,t),
        61 => meadow(w,t),
        62 => pantry(w,t),
        63 => natatorium(w,t),
        64 => trolley(w,t),
        65 => forecast(w,t),
        66 => organ(w,t),
        67 => floodgate(w,t),
        68 => black_ice(w,t),
        69 => depot(w,t),
        70 => stairwell(w,t),
        71 => comb(w,t),
        72 => closet(w,t),
        73 => crash(w,t),
        74 => curb(w,t),
        75 => fan_duel(w,t),
        76 => veil(w,t),
        78 => lockers(w,t),
        79 => breakdown(w,t),
        80 => icing(w,t),
        81 => vault(w,t),
        82 => vowels(w,t),
        83 => slices(w,t),
        84 => gates(w,t),
        85 => shuffle(w,t),
        86 => field(w,t),
        87 => warning(w,t),
        88 => cabin(w,t),
        89 => climb(w,t),
        90 => pedal_cars(w,t),
        91 => snow(w,t),
        92 => archive(w,t),
        93 => cones(w,t),
        94 => coupe(w,t),
        95 => roof(w,t),
        96 => cassette(w,t),
        97 => tandem(w,t),
        98 => circle(w,t),
        99 => ember(w,t),
        100 => mango(w,t),
        102 => ushers(w,t),
        104 => sieve(w,t),
        105 => splice(w,t),
        106 => bakery(w,t),
        107 => umbrella(w,t),
        108 => bank_shot(w,t),
        109 => peace(w,t),
        110 => terrace(w,t),
        _ => return,
    }
}
