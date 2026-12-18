//! Night viaduct. Build the courier from shaped sections, solve both chains
//! of the rider and shade the wet road in the same camera as the triangle pass.
use super::*;
use super::super::super::ride::{self,GATES,Pose as Bike};
use serde_json::{json,Value};

const INK:Color=[16,18,33];
const RUBBER:Color=[24,24,36];
const SILVER:Color=[158,179,202];
const CERAMIC:Color=[213,230,252];
const LIME:Color=[217,255,36];
const FIRE:Color=[255,54,23];
const UV:Color=[95,106,255];
const MAT:u8=16;
const METAL:u8=17;
const GLASS:u8=18;
const LED:u8=19;
const PAINTED:u8=20;
const WINDOW:u8=21;
const TIRE:u8=22;
const KEVLAR:u8=23;
const BARRIER:u8=24;
const A: &str="#ddff2f";
const F: &str="#ff5535";
const PAPER:&str="#f4f4e9";
const I:&str="#090a15";

// Reflected strips on the canopy, a grazing film on the paint and a cool
// horizon. Interpolate this lighting across smooth rings, not flat panels.
pub(super) fn light(p:V,n:V,eye:V,tint:V,m:u8)->V{
    if m==LED{return tint*1.03;}
    if m==BARRIER{return tint*(0.39+n.1*0.14);}
    if m==WINDOW{return tint;}
    let v=n.dot(eye).abs().min(1.);
    let r=n*(2.*n.dot(eye))-eye;
    let rim=(1.-v).powi(3);
    let fresnel=match m{GLASS=>0.51,METAL=>0.61,PAINTED=>0.13,TIRE=>0.035,_=>0.065};
    let band=|v:f32|1./(1.+v*v);
    let key=V(0.52,0.8,0.32);
    let diffuse=(0.24+n.dot(key).max(0.)*0.68+n.dot(V(-0.74,0.28,-0.6)).max(0.)*0.41)
        *if m==METAL{0.25}else if m==GLASS{0.16}else{1.};
    let reflection=V(92.,120.,227.)*((r.1+0.12)*1.24).clamp(0.,1.)
        +V(188.,221.,255.)*(band((r.1-0.42-r.0*0.21)*13.)+band((r.1-0.6-r.0*0.21)*53.))
        +V(237.,81.,28.)*band((r.1+0.18+r.2*0.21)*20.)
        +V(152.,168.,255.)*band((r.0+0.78)*10.);
    let bounce=band((p.1-0.23)*6.)*(0.6+n.1.abs());
    let c=tint*diffuse+reflection*(fresnel+rim*0.29)+V(74.,101.,208.)*(rim*0.36)
        +V(100.,22.,12.)*(bounce*0.39)+V(50.,55.,109.)*n.dot(V(-0.3,0.3,0.85)).max(0.).powi(3);
    let knee=|a:f32|{let v=(a-145.).max(0.);a.min(145.)+v*110./(110.+v)};
    V(knee(c.0),knee(c.1),knee(c.2))
}

pub(super) fn facade(u:f32,v:f32,l:V)->V{
    let (a,b)=(u*15.,v*33.);
    let row=b.floor() as u32;
    let column=a.floor() as u32;
    let r=noise(row*6659+column*971+l.2.round() as u32*2177);
    let stripe=noise(row+l.2.round() as u32*31);
    if !(0.23..0.86).contains(&b.fract())||a.fract()<0.16||r>0.48+stripe*0.12{return l;}
    let glass=if stripe>0.89{V(255.,94.,58.)}else if r<0.13{V(127.,220.,255.)}else{V(147.,150.,255.)};
    l+glass*(0.08+0.72*r*r+0.33*stripe.powi(9))
}

fn view(s:&Studio,p:Bike,id:usize)->World{
    let [zoom,truck,crane,_,_,finish,_,_]=stagecraft::params(s).map(|p|p as f32);
    let b=p.beat;
    let lag=p.camera*0.57+p.x*0.43;
    let (eye,target,focal)=match id{
        57=>{
            let u=if b<7.{b/3.}else{(b-14.)/3.};
            (V(lag+2.42-0.36*u,0.52+0.53*u,0.64-1.42*u),V(lag,0.71,-0.08),0.92)
        }
        58=>{
            let u=((b-3.).rem_euclid(8.)/3.).min(1.);
            (V(lag*0.76+0.61-1.15*u,1.56-u*0.83,3.98-u*0.86),
                V(lag*0.64,0.82,-0.76),0.91+0.04*u)
        }
        59=>{
            let u=if b<14.{(b-8.)/3.}else{(b-22.)/2.};
            (V(lag-1.67+u*1.46,0.39+u*0.55,-2.36+u*0.54),V(lag,0.76,-0.27),0.96)
        }
        _=>(V(p.x+3.8,0.76,0.),V(p.x,0.73,0.),1.56),
    };
    let shake=(b*3.1).sin()*0.012+0.034*p.flash();
    World{sky:None,eye:a(eye+X*((truck-0.5)*1.56)+Y*((crane-0.5)*0.84+shake)),
        target:a(target),focal:focal*(1.+zoom*0.55),grain:finish,parts:Vec::with_capacity(600)}
}

fn lens_id(beat:f32)->usize{
    match beat.floor() as u32{0..=2|14..=16=>57,3..=5|11..=13|19..=21=>58,6..=7|17..=18=>60,_=>59}
}

pub(in super::super) fn report(s:&Studio)->Value{
    let p=ride::pose(s);
    let w=view(s,p,lens_id(p.beat));
    let mut r=ride::telemetry(s);
    r["eye"]=json!(w.eye);r["target"]=json!(w.target);r["focal"]=json!(w.focal);
    r
}

// Tubes with variable, rounded sections. Frames are orthogonal. An
// asymmetric top and bottom give the fairings their swept blade profile.
struct Tool<'a>{f:&'a mut Frame}
impl Tool<'_>{
    fn skin(&mut self,c:V,x:V,y:V,slices:&[[f32;4]],paint:Color,m:u8){
        let z=x.cross(y).unit();
        let data=Part{kind:Kind::Box,center:a(c),basis:[a(x),a(y),a(z)],tint:paint,surface:m};
        let ring=|k:usize,j:usize|{
            let [at,base,w,h]=slices[k];
            let angle=j as f32*TAU/36.;
            let (sin,cos)=angle.sin_cos();
            let next=slices[(k+1).min(slices.len()-1)];
            let prev=slices[k.saturating_sub(1)];
            let tangent=z*(next[0]-prev[0])+y*(next[1]-prev[1]+(next[3]-prev[3])*sin)
                +x*((next[2]-prev[2])*cos);
            let across=y*(h*cos)-x*(w*sin);
            (c+z*at+y*(base+h*sin)+x*(w*cos),across.cross(tangent).unit())
        };
        for k in 0..slices.len()-1{
            let (mut l,mut r)=(ring(k,0),ring(k+1,0));
            for j in 1..=36{
                let (u,v)=(ring(k,j),ring(k+1,j));
                let q=[l,u,v,r];
                if q.iter().any(|(p,n)|n.dot(self.f.camera.position()-*p)>0.){
                    self.f.quad(&data,q.map(|e|e.0),q.map(|e|e.1));
                }
                (l,r)=(u,v);
            }
        }
    }

    fn tyre(&mut self,c:V,x:V,y:V,z:V,r:f32,w:f32){
        let data=Part{kind:Kind::Cylinder,center:a(c),basis:[a(x),a(y),a(z)],tint:RUBBER,surface:TIRE};
        let rim=|i:usize,j:usize|{
            let (sa,ca)=(TAU*i as f32/64.).sin_cos();
            let (sb,cb)=(TAU*j as f32/16.).sin_cos();
            let axis=y*ca+z*sa;
            (c+axis*(r-0.066+0.066*cb)+x*(w*sb),(axis*cb+x*(sb*0.78)).unit())
        };
        for i in 0..64{
            for j in 0..16{
                let q=[rim(i,j),rim(i+1,j),rim(i+1,j+1),rim(i,j+1)];
                self.f.quad(&data,q.map(|e|e.0),q.map(|e|e.1));
            }
        }
    }
}

fn courier(w:&mut World,brush:&mut Tool<'_>,p:Bike,t:f32,kick:f32){
    let (roll,level)=p.lean.sin_cos();
    let (swivel,forward)=(p.speed*0.061).sin_cos();
    let z=V(-swivel,0.,forward);
    let x=V(forward*level,-roll,swivel*level);
    let y=z.cross(x);
    let center=X*p.x+Y*(0.315*(1.-level));
    let at=|side:f32,h:f32,d:f32|center+x*side+y*h+z*d;
    let heave=0.011*(t*34.).sin()-kick*0.02;
    let shell=|w:&mut World,c:V,dim:V,col:Color,m|w.add(Kind::Sphere,c,x*dim.0,y*dim.1,z*dim.2,col,m);
    let axle=|w:&mut World,c:V,len:f32,r:f32,col:Color,m|w.rod(c-x*len,c+x*len,r,col,m);
    let mut wheels=[V::default();2];
    for (i,&d) in [0.755,-0.72].iter().enumerate(){
        let c=at(0.,0.315,d);
        wheels[i]=c;
        brush.tyre(c,x,y,z,0.315,if i==0{0.116}else{0.087});
        axle(w,c,0.061,0.209,INK,MAT);
        axle(w,c,0.064,0.202,SILVER,METAL);
        axle(w,c,0.067,0.192,INK,MAT);
        axle(w,c,0.071,0.129,[130,134,157],METAL);
        axle(w,c,0.075,0.108,RUBBER,MAT);
        axle(w,c,0.13,0.052,SILVER,METAL);
        axle(w,c,0.135,0.026,FIRE,LED);
        for side in [-1.,1.]{
            let hub=c+x*(0.083*side);
            for j in 0..32{
                let point=|u:f32,r:f32|{
                    let (sn,cs)=(u*TAU/32.-t*39.).sin_cos();
                    hub+(y*cs+z*sn)*r
                };
                if j%8<6{w.rod(point(j as f32,0.222),point(j as f32+1.07,0.222),0.0065,if i==0{FIRE}else{LIME},LED);}
                if j%4==0{w.rod(point(j as f32,0.07),point(j as f32+1.8,0.198),0.014,SILVER,METAL);}
            }
        }
    }
    let body=center+y*heave;
    brush.skin(body,x,y,&[[-0.74,0.78,0.01,0.03],[-0.61,0.72,0.155,0.119],[-0.41,0.54,0.218,0.29],
        [-0.29,0.493,0.247,0.293],[0.06,0.425,0.206,0.238],[0.31,0.417,0.14,0.17],[0.46,0.46,0.01,0.02]],INK,METAL);
    brush.skin(body,x,y,&[[-0.75,0.791,0.027,0.014],[-0.67,0.806,0.144,0.052],[-0.45,0.766,0.223,0.129],
        [-0.22,0.753,0.226,0.156],[-0.02,0.72,0.17,0.096],[0.22,0.687,0.02,0.032]],SILVER,METAL);
    brush.skin(body,x,y,&[[0.02,0.68,0.04,0.02],[0.17,0.684,0.172,0.068],[0.4,0.704,0.172,0.081],
        [0.76,0.81,0.113,0.052],[0.88,0.826,0.05,0.02]],FIRE,PAINTED);
    brush.skin(body,x,y,&[[-0.76,0.82,0.024,0.016],[-0.625,0.91,0.113,0.066],
        [-0.50,0.966,0.108,0.051],[-0.39,1.035,0.009,0.008]],INK,GLASS);
    for side in [-1.,1.]{
        let pt=|dx,h,d|at(side*dx,h+heave,d);
        let link=|w:&mut World,a,b,r,c|w.rod(a,b,r,c,METAL);
        let bottom=wheels[0]+x*(0.131*side);
        link(w,bottom,pt(0.138,0.436,0.064),0.036,SILVER);
        link(w,bottom,pt(0.14,0.58,0.19),0.019,SILVER);
        w.rod(pt(0.155,0.66,0.51),pt(0.123,0.332,0.33),0.027,FIRE,PAINTED);
        link(w,wheels[1]+x*(0.116*side),pt(0.126,0.86,-0.477),0.029,[245,178,61]);
        link(w,pt(0.126,0.86,-0.477),pt(0.33,0.882,-0.46),0.024,INK);
        brush.skin(body+x*(0.207*side),x,y,&[[-0.584,0.761,0.009,0.012],[-0.39,0.634,0.07,0.14],
            [-0.202,0.536,0.058,0.198],[0.11,0.625,0.04,0.071],[0.21,0.67,0.005,0.012]],LIME,PAINTED);
        w.rod(pt(0.27,0.59,-0.415),pt(0.259,0.484,-0.112),0.018,INK,MAT);
        for j in 0..4{
            let q=j as f32*0.046;
            w.rod(pt(0.247,0.352,-0.27+q),pt(0.252,0.414,-0.238+q),0.009,SILVER,METAL);
        }
        w.rod(pt(0.155,0.755,-0.68),pt(0.031,0.746,-0.751),0.014,COOL,LED);
        w.rod(pt(0.13,0.811,0.769),pt(0.,0.817,0.888),0.018,FIRE,LED);
        w.rod(pt(0.148,0.39,0.23),pt(0.194,0.45,0.543),0.049,IRON,METAL);
        w.rod(pt(0.194,0.45,0.543),pt(0.21,0.465,0.61),0.042,INK,MAT);
    }
    // Reverse the longitudinal axis of the suit sections to keep their
    // normal field outward. Neck, elbows and knees move in rider space.
    let tuck=heave+0.024*(t*2.9).sin()-0.05*p.flash();
    let sway=x*(p.lean*0.153);
    let hip=at(0.,0.821+heave,0.249);
    let spine=at(0.,1.099+tuck,-0.146)+sway;
    let vertical=(spine-hip).unit();
    let suit_y=vertical.cross(x).unit();
    brush.skin(hip,x,suit_y,&[[-0.105,0.,0.04,0.04],[-0.065,0.,0.152,0.09],[0.094,0.,0.173,0.128],
        [0.20,0.,0.16,0.103],[0.362,0.,0.197,0.132],[0.48,0.,0.203,0.102],[0.536,0.,0.09,0.055]],INK,KEVLAR);
    let pack=hip.mix(spine,0.59)-suit_y*0.138;
    brush.skin(pack,x,suit_y,&[[-0.165,0.,0.06,0.025],[-0.104,0.,0.138,0.072],[0.104,0.,0.14,0.088],
        [0.174,0.,0.106,0.054],[0.188,0.,0.06,0.02]],FIRE,PAINTED);
    for e in [-1.,1.]{
        let anchor=spine+x*(0.186*e);
        let glove=at(e*0.302,0.9+heave,-0.446);
        let leg=hip+x*(0.121*e);
        let boot=at(0.223*e,0.363+heave,0.254);
        let elbow=two_link(anchor,glove,at(e*0.54,0.729,0.256),0.249,0.274).unwrap().0;
        let knee=two_link(leg,boot,at(e*0.49,0.61,-0.49),0.385,0.371).unwrap().0;
        for (start,end,r,col) in [(leg,knee,0.099,RUBBER),(knee,boot,0.077,INK),
            (anchor,elbow,0.074,LIME),(elbow,glove,0.064,RUBBER)]{
            let axis=(end-start).unit();
            let a=axis.cross(Y).unit();
            let h=(end-start).dot(axis);
            brush.skin(start,a,axis.cross(a),&[[-0.016,0.,r*0.52,r*0.52],[0.,0.,r*0.93,r*0.93],
                [h*0.41,0.,r,r],[h*0.83,0.,r*0.75,r*0.75],[h,0.,r*0.55,r*0.55]],col,KEVLAR);
        }
        w.ball(elbow,0.068,RUBBER,PAINTED);w.ball(knee,0.086,RUBBER,PAINTED);
        w.ball(anchor,0.088,LIME,PAINTED);w.ball(glove,0.058,INK,KEVLAR);
        w.rod(knee+x*(0.081*e),boot+x*(0.055*e),0.009,CERAMIC,PAINTED);
        w.rod(elbow.mix(glove,0.64),elbow.mix(glove,0.74),0.062,FIRE,PAINTED);
        shell(w,boot-z*0.03,V(0.071,0.066,0.128),INK,PAINTED);
        for j in 0..2{
            let stripe=pack-suit_y*0.091-vertical*(0.021+0.053*j as f32);
            w.rod(stripe,stripe+x*(0.079*e)+vertical*0.058,0.009,if j==0{LAMP}else{INK},if j==0{LED}else{MAT});
        }
        w.rod(pack+x*(0.123*e)-suit_y*0.047-vertical*0.089,
            pack+x*(0.123*e)-suit_y*0.047+vertical*0.105,0.012,INK,MAT);
        let hinge=leg.mix(knee,0.54)+x*(e*0.093);
        w.rod(hinge,hinge+(knee-leg)*0.13,0.012,CERAMIC,PAINTED);
        w.rod(hinge-(knee-leg)*0.14,hinge-(knee-leg)*0.028,0.012,FIRE,PAINTED);
    }
    let head=spine-z*0.148+y*0.117;
    w.rod(spine,head,0.106,INK,KEVLAR);
    shell(w,head,V(0.166,0.178,0.194),LIME,PAINTED);
    shell(w,head-z*0.068-y*0.011,V(0.173,0.107,0.17),[22,29,53],GLASS);
    for e in [-1.,1.]{
        let ear=head+x*(e*0.159)-y*0.018;
        w.rod(ear,ear+x*(e*0.014),0.046,INK,MAT);
        w.rod(ear+x*(e*0.015),ear+x*(e*0.021),0.03,SILVER,METAL);
        w.rod(head+z*0.19-y*0.028,ear+z*0.041,0.012,INK,MAT);
        w.rod(head+z*0.184+y*0.062,head+z*0.153+y*0.076+x*(0.089*e),0.007,LAMP,LED);
    }
}

fn highway(w:&mut World,p:Bike,travel:f32,id:usize,gravity:f32,bounce:f32){
    let eye=v(w.eye);
    let f=(v(w.target)-eye).unit();
    // Two parallax planes of towers. Hash in road coordinates so a seek
    // reproduces every window and the skyline never swims with the camera.
    for e in [-1.,1.]{
        for ring in [0,1]{
            let spacing=if ring==0{7.}else{13.};
            for j in -15..=15{
                let ix=j-(travel/spacing).floor() as i32;
                let seed=(ix as u32).wrapping_add(200).wrapping_mul(2917)
                    .wrapping_add(ring*991+if e>0.{0}else{491});
                let x=e*(14.+ring as f32*21.+5.*noise(seed));
                let z=travel+ix as f32*spacing;
                let h=2.3+noise(seed.wrapping_add(1))*16.+ring as f32*8.;
                let c=V(x,h*0.5-2.,z);
                if (c-eye).dot(f)< -6.{continue;}
                let color=[13,16,(26.+noise(seed.wrapping_add(2))*38.) as u8];
                let r=0.32*spacing;
                w.block(c,V(r,h*0.5,spacing*0.465),color,WINDOW);
                if ring==0{
                    w.block(c+Y*(h*0.5+0.23),V(1.81,0.27,1.97),INK,MAT);
                    let edge=c-X*(r*e);
                    if ix%3==0{
                        w.block(edge+Z*1.6,V(0.022,h*0.48,0.103),if ix%2==0{FIRE}else{UV},LED);
                    }
                    w.ball(edge+Y*(h*0.5),0.087,FIRE,LED);
                }
            }
        }
        for h in [0.15,0.73]{
            w.block(V(4.37*e,h,0.),V(0.064,0.079,85.),[52,58,77],BARRIER);
            w.block(V(4.3*e,h+0.068,0.),V(0.016,0.009,85.),if h>0.5{[85,120,207]}else{[222,39,14]},LED);
        }
        for j in -19..=19{
            let z=j as f32*3.6+travel.rem_euclid(3.6);
            let root=V(4.42*e,0.,z);
            if (root-eye).dot(f)< -1.{continue;}
            w.block(root+Y*0.41,V(0.104,0.41,0.092),IRON,METAL);
            w.block(root+Y*0.50-X*(e*0.086),V(0.031,0.11,0.064),COOL,LED);
            if (j-(travel/3.6).floor() as i32)%4==0{
                let tip=root+Y*4.74;
                w.rod(root,tip,0.088,IRON,METAL);
                w.rod(tip,tip-X*(e*1.7)+Y*0.49,0.062,IRON,METAL);
                w.rod(tip-X*(e*0.60)+Y*0.113,tip-X*(e*1.7)+Y*0.429,0.049,COOL,LED);
            }
        }
    }
    for (i,&(beat,offset)) in GATES.iter().enumerate(){
        let z=(p.beat-beat)*4.4;
        if z>10.&&id!=59||z< -54.{continue;}
        // Gate sparks have a short persistence in the moving reference
        // frame. Their launch phase belongs to the contact, not wall time.
        if p.hit(i)&&(0.0..1.35).contains(&(p.beat-beat)){
            for j in 0..68{
                let side=if j%2==0{1.}else{-1.};
                let age=(p.beat-beat)/2.9;
                let particle=Ball{position:V(offset+side*0.91,0.12,0.),
                    velocity:V((3.7*noise(j*31)-1.96)*side,2.1+noise(j*23)*4.8,2.6+noise(j*11)*4.8)};
                let at=|t:f32|particle.at(t,10.+gravity*22.,0.015,bounce).position;
                let start=at(age);
                if start.2<2.8{
                    w.rod(start,at(age+0.013),0.006,if j%3==0{LIME}else{LAMP},LED);
                }
            }
        }
        let glow=if p.gates[i].is_some()&&!p.hit(i){FIRE}else if p.hit(i){COOL}else if i==2{FIRE}else{LIME};
        let base=V(offset,0.,z);
        for e in [-1.,1.]{
            let foot=base+X*(e*1.09);
            let top=foot+Y*1.92;
            let peak=base+V(0.67*e,2.38,0.);
            let beam=base+Y*2.38;
            for (a,b) in [(foot,top),(top,peak),(peak,beam)]{
                w.rod(a,b,0.083,INK,PAINTED);
                w.rod(a-X*(e*0.05)-Y*0.04+Z*0.067,b-X*(e*0.05)-Y*0.04+Z*0.067,0.037,glow,LED);
                w.rod(a-Z*0.078,b-Z*0.078,0.019,glow,LED);
                w.ball(b,0.083,SILVER,METAL);
            }
            w.block(foot+Y*0.13,V(0.15,0.13,0.26),INK,MAT);
            for j in 0..4{
                w.block(foot+Y*(j as f32*0.078+0.34),V(0.091,0.014,0.088),glow,LED);
            }
        }
        for j in 0..=i{w.block(base+V((j as f32-i as f32*0.5)*0.146,2.607,0.),V(0.046,0.119,0.042),glow,LED);}
    }
}

// A view ray hits y=0 at one distance per scanline. Project its reflected
// direction through the same lens. Tamper only with the reflected sample,
// never the actual contact depth. Vertical spread simulates wet aggregate.
fn street(f:&mut Frame,w:&World,p:Bike,travel:f32,finish:f32){
    let eye=v(w.eye);
    let forward=f.forward;
    let right=forward.cross(Y).unit();
    let up=right.cross(forward).unit();
    let lens=w.focal*f.h as f32;
    let road=|u:f32|1./(1.+u*u);
    let mid=f.w as f32*0.5;
    let active=GATES.iter().min_by(|a,b|(p.beat-a.0).abs().total_cmp(&(p.beat-b.0).abs())).unwrap();
    let gz=4.4*(p.beat-active.0);
    for j in 0..f.h{
        let y=(f.h as f32*0.5-j as f32-0.5)/lens;
        let r=forward+up*y;
        if r.1>= -0.00001{continue;}
        let d= -eye.1/r.1;
        let flat=eye+r*d;
        let span=right*(d/lens);
        let refl=r-Y*(r.1*2.);
        let scale=1./refl.dot(forward).max(0.01);
        let ry=f.h as f32*0.5-lens*refl.dot(up)*scale;
        let far=(d*0.017).min(1.);
        for x in 0..f.w{
            let i=j*f.w+x;
            if f.depth[i]>1./d{continue;}
            let dx=x as f32+0.5-mid;
            let V(a,_,z)=flat+span*dx;
            let tex=(a*174.).floor() as i32 as u32;
            let tile=((z-travel)*42.).floor() as i32 as u32;
            let grit=noise(tex.wrapping_mul(1291)^tile.wrapping_mul(59));
            let wet=noise((tex>>3).wrapping_mul(2819)^(tile>>1));
            let roughness=0.16+finish*(0.2+wet);
            let mut mirror=V::default();
            let rx=mid+dx*scale+(wet-0.5)*roughness*3.1;
            for k in -2..=2{
                let tint=(grit-0.5+k as f32)*roughness;
                let sy=(ry+tint*(0.026*f.h as f32+5.)) as i32;
                let sx=(rx+tint*3.) as i32;
                if sy>=0&&sy<j as i32&&sx>=0&&sx<f.w as i32{
                    let a=(sy as usize*f.w+sx as usize)*4;
                    mirror=mirror+V(f.buf[a] as f32,f.buf[a+1] as f32,f.buf[a+2] as f32);
                }
            }
            let mut color=V(11.,13.,26.)+mirror*((0.048+wet*0.063+0.056*far)*(0.82+grit*0.36));
            let along=(travel-z).rem_euclid(5.);
            let aa=(d/lens).clamp(0.001,0.12);
            let mark=|v:f32,half:f32|((half+aa-v.abs())/aa).clamp(0.,1.);
            let lane=mark(a.abs()-0.71,0.032)*if along<2.1{1.}else{0.};
            let edge=mark(a.abs()-3.97,0.044)+mark(a.abs()-3.79,0.012);
            color=color+V(124.,156.,219.)*((edge+lane)*(0.43+0.44*grit));
            if along<0.042&&a.abs()<4.25{color=color*0.48;}
            let mark=road((a.abs()-4.24)*3.3);
            color=color+V(170.,38.,32.)*((0.47+0.63*grit)*mark);
            let x=a-p.x;
            let strip=road(((a-active.1).abs()-1.09)*3.3)*road((z-gz)*0.43);
            let gloss=0.46+grit*0.26+wet*0.29;
            let col=if active.0>18.{V(255.,48.,8.)}else{V(178.,240.,25.)};
            color=color+col*(gloss*strip*0.77);
            color=color+V(248.,27.,9.)*(gloss*road(x*3.2)*road((z-1.11)*1.59))
                +V(117.,176.,251.)*(gloss*road(x*1.6)*road((z+2.01)*0.92));
            let shade=road(x*3.36)*road(z*1.01);
            let contact=road(x*9.)*road((z.abs()-0.74)*8.);
            color=color*((1.-shade*0.91)*(1.-contact*0.96));
            let c=color.mix(V(49.,55.,116.),far);
            f.buf[i*4..i*4+4].copy_from_slice(&[c.0 as u8,c.1 as u8,c.2 as u8,255]);
        }
    }
}

fn grade(f:&mut Frame,p:Bike,power:f32,print:bool){
    let (a,b)=(f.w.div_ceil(4),f.h.div_ceil(4));
    let mut glow=vec![V::default();a*b];
    if !print{
        for y in 0..f.h{
            for x in 0..f.w{
                let j=4*(y*f.w+x);
                let l=V(f.buf[j] as f32,f.buf[j+1] as f32,f.buf[j+2] as f32);
                let i=y/4*a+x/4;
                glow[i]=glow[i]+l*((l.0.max(l.1).max(l.2)-174.).clamp(0.,80.)/1280.);
            }
        }
        let mut dest=glow.clone();
        for step in [1,a,1,a]{
            for j in 0..glow.len(){
                let tap=|k:usize|glow[j.saturating_sub(k*step)]+glow[(j+k*step).min(glow.len()-1)];
                dest[j]=glow[j]*0.26+tap(1)*0.21+tap(2)*0.108+tap(3)*0.052;
            }
            std::mem::swap(&mut glow,&mut dest);
        }
    }
    let flash=p.flash();
    let last_print=p.beat>=14.;
    for y in 0..f.h{
        let v=y as f32/f.h as f32-0.5;
        let streak=f.w/30+(f.w as f32*0.025*(p.beat*TAU*0.5).sin()).abs() as usize;
        for x in 0..f.w{
            let u=x as f32/f.w as f32-0.5;
            let j=x+f.w*y;
            let l=V(f.buf[4*j] as f32,f.buf[4*j+1] as f32,f.buf[4*j+2] as f32);
            let grain=noise(j as u32*971)-0.5;
            let c=if print{
                // Screen-print registration and a genuine second exposure.
                let ink=V(8.,11.,27.);
                let paper=if last_print{V(255.,91.,53.)}else{V(221.,255.,42.)};
                let off=(j+streak).min(f.depth.len()-1);
                let half=((x+y)%5<2)&&(y%5<3);
                let stock=if f.depth[j]>0.{
                    let lum=l.dot(V(0.29,0.58,0.13));
                    if lum>151.||lum>79.&&half{paper}else if lum>106.{V(87.,96.,134.)}else{ink}
                }else if x+streak<f.w&&f.depth[off]>0.{
                    if last_print{V(235.,244.,212.)}else{V(255.,79.,37.)}
                }else if (x+y)%21<2&&v.abs()<0.26{paper*0.86}else{paper};
                stock+V(1.,1.,1.)*(grain*12.)
            }else{
                let g=glow[(y/4)*a+x/4];
                let vignette=1.04-0.69*u*u-0.66*v*v;
                let gain=(0.6+power*0.33)*(1.+flash*0.67);
                let scene=l*vignette+g*gain;
                let grain=(grain*7.+17.*flash)*f.grain;
                V(scene.0*1.03-4.,scene.1-3.,scene.2*1.055-2.)+V(1.,1.,1.)*grain
            };
            f.buf[j*4..j*4+4].copy_from_slice(&[c.0 as u8,c.1 as u8,c.2 as u8,255]);
        }
    }
}

fn frame(s:&Studio,p:Bike,id:usize,width:usize)->Vec<u8>{
    let h=width*9/16;
    let print=id==60;
    let t=s.frame as f32/s.time.fps as f32;
    let mut w=view(s,p,id);
    let mut f=Frame{camera:w.lens(),forward:(v(w.target)-v(w.eye)).unit(),
        w:width,h,grain:w.grain,buf:vec![0;width*h*4],depth:vec![0.;width*h]};
    let levels=s.mix.levels[s.frame as usize];
    let travel=p.beat*4.4;
    if !print{
        for y in 0..h{
            let r=y as f32/h as f32;
            let c=V(13.,12.,31.).mix(V(70.,74.,148.),(r*1.97).min(1.));
            for b in f.buf[y*width*4..(y+1)*width*4].chunks_exact_mut(4){
                b.copy_from_slice(&[c.0 as u8,c.1 as u8,c.2 as u8,255]);
            }
        }
        let rig=stagecraft::params(s);
        highway(&mut w,p,travel,id,rig[3] as f32,rig[4] as f32);
    }
    courier(&mut w,&mut Tool{f:&mut f},p,t,levels[0]);
    let eye=v(w.eye);
    let horizontal=f.forward.cross(Y).unit();
    let spread=0.5*width as f32/(w.focal*h as f32);
    let edge=(1.+spread*spread).sqrt();
    for part in &w.parts{
        let delta=v(part.center)-eye;
        let radius=part.basis.iter().map(|&r|v(r).dot(v(r))).sum::<f32>().sqrt();
        let ahead=delta.dot(f.forward);
        if ahead+radius>0.08&&delta.dot(horizontal).abs()<ahead*spread+edge*radius{f.part(part);}
    }
    if !print{street(&mut f,&w,p,travel,w.grain);}
    grade(&mut f,p,levels[3],print);
    f.buf
}

// Seven slanted, single line racing glyphs. The same paths expand for
// the two process-colour cuts without scaling the instrument's hit boxes.
fn mark(d:&mut Canvas<'_>,left:f64,top:f64,s:f64,c:&str,ink:&str){
    let letters:[&[(f64,f64)];7]=[
        &[(0.,0.),(2.4,10.),(4.8,10.),(8.7,0.)],
        &[(1.,0.),(7.,0.),(8.,1.),(8.,9.),(7.,10.),(1.,10.),(0.,9.),(0.,1.),(1.,0.)],
        &[(0.,0.),(0.,10.),(7.,10.)],
        &[(0.,0.),(9.,0.),(4.5,0.),(4.5,10.)],
        &[(0.,10.),(0.,0.),(7.,0.),(8.,1.),(8.,4.),(7.,5.),(2.,5.),(8.,10.)],
        &[(0.,0.),(0.,9.),(1.,10.),(7.,10.),(8.,9.),(8.,0.)],
        &[(0.,10.),(0.,0.),(1.,0.),(7.,10.),(8.,10.),(8.,0.)],
    ];
    for (i,points) in letters.iter().enumerate(){
        let a=left+[0.,12.,24.,32.,47.,59.,71.][i]*s;
        let poly=points.iter().map(|(x,y)|(a+s*(x+2.6-y*0.26),top+s*y)).collect::<Vec<_>>();
        d.path(if i<4{c}else{ink},&poly,2.52*s);
    }
}

fn hud(d:&mut Canvas<'_>,s:&Studio,shot:&Shot,p:Bike,print:bool){
    let on=if print{I}else{A};
    let text=if print{I}else{PAPER};
    let dim=if print{"#454c23"}else{"#a7afce"};
    if print{
        let k=(p.beat.fract() as f64*1.7).min(1.);
        mark(d,45.,61.-10.*k,10.6,I,if p.beat>=14.{PAPER}else{F});
        let sweep=1.-(p.beat.fract() as f64).powi(2);
        for i in 0..6{
            let line=100.+(i as f64*61.+420.*sweep)%360.;
            let level=s.mix.levels[s.frame as usize][i%5] as f64;
            let x=if i<3{42.}else{1158.};
            let y=176.+line;
            d.path(I,&[(x,y),(x+50.+152.*level,y)],2.+level*4.);
        }
        d.label(if p.beat>=14.{"03   /   FINAL"}else{"02   /   APEX"},44.,619.,25,I);
    }else{
        mark(d,47.,45.,3.16,PAPER,A);
        d.label("SLALOM    /    084",46.,104.,15,dim);
    }
    for i in 0..3{
        let x=1180.+i as f64*76.;
        let result=if p.hit(i){on}else if p.gates[i].is_some(){F}else{dim};
        let now=(GATES[i].0-p.beat).clamp(0.,5.) as f64;
        d.path(result,&[(x,75.),(x+8.,46.),(x+65.,46.),(x+57.,75.),(x,75.)],if now==0.{0.}else{2.});
        d.mid(if p.hit(i){"OK"}else if p.gates[i].is_some(){"X"}else{["01","02","03"][i]},
            x+32.,60.,17,if now==0.{if print{A}else{I}}else{text});
        d.rect(result,x,84.,60.*(1.-now/5.),3.,0.);
    }
    d.end(&format!("GATES    {} / 3",p.wins()),1395.,110.,15,text);
    let next=GATES.iter().enumerate().find(|(k,_)|p.gates[*k].is_none());
    if let Some((_,&(b,x)))=next{
        let progress=1.-((b-p.beat)/8.).clamp(0.,1.);
        let tx=720.+x as f64*67.;
        let px=720.+p.x as f64*67.;
        d.path(text,&[(584.,643.),(856.,643.)],1.6);
        d.rect(on,tx-24.,639.,48.,8.,0.);
        d.path(F,&[(px-7.,628.),(px+7.,628.),(px,639.)],0.);
        d.path(on,&[(584.,649.),(584.+progress as f64*272.,649.)],1.5);
    }
    // A real 16-step hook editor, lane mute, input and transport.
    d.rect("#090b16",30.,684.,1380.,96.,7.);
    let hot=d.hit(Action::Play,44.,700.,58.,64.);
    d.rect(if hot{PAPER}else{A},47.,701.,56.,60.,4.);
    if s.transport_running(){
        for x in [65.,78.]{d.rect(I,x,720.,6.,22.,1.);}
    }else{d.path(I,&[(68.,718.),(86.,731.),(68.,744.)],0.);}
    let muted=s.score["mute"][CHANNELS[3]]==true;
    let hot=d.hit(Action::Deck(Op::Mute(3)),115.,699.,108.,65.);
    d.label(if muted{"MUTED"}else if super::super::super::air::active(&s.score){"HOOK"}else{"ACID"},126.,718.,20,if hot||muted{F}else{PAPER});
    d.label(&format!("{} BPM",s.score["bpm"]),126.,746.,14,"#a0a9c8");
    let step=s.time.step(s.frame) as usize%16;
    for i in 0..16{
        let x=229.+i as f64*46.+(i/4) as f64*7.;
        let hot=d.hit(Action::Cell(3,i),x,696.,45.,73.);
        let v=shot.cells[3][i];
        let live=if muted{"#505568"}else{[I,A,F][v as usize]};
        d.rect("#02040b",x-1.,701.,42.,62.,5.);
        d.rect(if hot{PAPER}else if i==step{"#586083"}else{"#25293e"},x,703.,40.,55.,4.);
        d.rect(if hot{PAPER}else{"#465066"},x+2.,703.,36.,1.4,0.);
        d.rect(live,x+4.,707.,32.,18.,2.);
        if v>0&&!muted{d.rect(if v==1{"#eefe92"}else{"#ff9b72"},x+5.,708.,30.,2.,1.);}
        d.mid(&format!("{:02}",i+1),x+20.,742.,13,if hot{I}else{PAPER});
        if i==step{d.rect(A,x,765.,40.,3.,1.);}
    }
    for (i,label) in ["L","0","R","AUTO"].into_iter().enumerate(){
        let x=1018.+i as f64*89.;
        let width=if i==3{106.}else{80.};
        let chosen=p.mode==i;
        let hot=d.hit(Action::Deck(Op::Steer(i)),x,697.,width,69.);
        d.rect(if hot{PAPER}else if chosen{A}else{"#25293e"},x,702.,width,58.,4.);
        d.mid(label,x+width/2.,721.,18,if chosen||hot{I}else{PAPER});
        d.mid(["Z","S","X","E"][i],x+width/2.,746.,12,if chosen||hot{I}else{"#abb0d1"});
    }
}

pub(in super::super) fn draw(d:&mut Canvas<'_>,s:&Studio,shot:&Shot,id:usize){
    let p=ride::pose(s);
    let clean=id==61;
    let id=if clean||id==56{lens_id(p.beat)}else{id};
    if let Some(t)=d.c.image_painter(){
        let width=if d.scale<0.58||s.playing{
            if cfg!(target_arch="wasm32"){480}else{640}
        }else{1440};
        let key=ride::Stamp{frame:s.frame,view:id,width,pose:p,
            levels:s.mix.levels[s.frame as usize],camera:stagecraft::params(s)};
        let mut cache=s.ride_cache.borrow_mut();
        if !cache.as_ref().is_some_and(|(k,_)|*k==key){
            *cache=Some((key,frame(s,p,id,width)));
        }
        let pixels=&cache.as_ref().unwrap().1;
        *s.backend.borrow_mut()="CPU / loft + wet pass".into();
        t.draw_image_rgba(pixels,width as u32,(width*9/16) as u32,0.,0.,1440.,810.);
    }
    if !clean{hud(d,s,shot,p,id==60);}
}
