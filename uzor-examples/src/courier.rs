//! Shared VOLT RUN motorcycle and articulated rider. Metres, +Y up, forward -Z.
//! The painter supplies its own surface sink. No transport, window or audio state.
use std::f32::consts::TAU;
use uzor_framework::production::{geometry::V3 as V,dynamics::two_link};
type Color=[u8;3];
const X:V=V(1.,0.,0.);
const Y:V=V(0.,1.,0.);
const IRON:Color=[79,102,111];
const LAMP:Color=[255,209,124];
const COOL:Color=[169,238,255];
pub(crate) const INK:Color=[16,18,33];
pub(crate) const RUBBER:Color=[24,24,36];
pub(crate) const SILVER:Color=[158,179,202];
pub(crate) const CERAMIC:Color=[213,230,252];
pub(crate) const LIME:Color=[217,255,36];
pub(crate) const FIRE:Color=[255,54,23];
pub(crate) const MAT:u8=16;
pub(crate) const METAL:u8=17;
pub(crate) const GLASS:u8=18;
pub(crate) const LED:u8=19;
pub(crate) const PAINTED:u8=20;
pub(crate) const WINDOW:u8=21;
pub(crate) const TIRE:u8=22;
pub(crate) const KEVLAR:u8=23;
pub(crate) const BARRIER:u8=24;

pub(crate) const AXLES:[f32;2]=[0.755,-0.72];
pub(crate) const WHEEL_RADIUS:f32=0.315;

pub(crate) trait Parts {
    fn wheel(&mut self, _index:Option<usize>) {}
    fn rod(&mut self,a:V,b:V,r:f32,color:Color,m:u8);
    fn ball(&mut self,p:V,r:f32,color:Color,m:u8);
    fn shell(&mut self,p:V,x:V,y:V,z:V,color:Color,m:u8);
}
pub(crate) trait Brush {
    fn skin(&mut self,c:V,x:V,y:V,slices:&[[f32;4]],paint:Color,m:u8);
    fn tyre(&mut self,index:usize,c:V,x:V,y:V,z:V,r:f32,w:f32);
}

// Reflected strips on the canopy, a grazing film on the paint and a cool
// horizon. Interpolate this lighting across smooth rings, not flat panels.
pub(crate) fn light(p:V,n:V,eye:V,tint:V,m:u8)->V{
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

pub(crate) fn draw<W: Parts>(w:&mut W,brush:&mut impl Brush,lean:f32,speed:f32,offset:f32,flash:f32,t:f32,kick:f32){
    let (roll,level)=lean.sin_cos();
    let (swivel,forward)=(speed*0.061).sin_cos();
    let z=V(-swivel,0.,forward);
    let x=V(forward*level,-roll,swivel*level);
    let y=z.cross(x);
    let center=X*offset+Y*(0.315*(1.-level));
    let at=|side:f32,h:f32,d:f32|center+x*side+y*h+z*d;
    let heave=0.011*(t*34.).sin()-kick*0.02;
    let shell=|w:&mut W,c:V,dim:V,col:Color,m|w.shell(c,x*dim.0,y*dim.1,z*dim.2,col,m);
    let axle=|w:&mut W,c:V,len:f32,r:f32,col:Color,m|w.rod(c-x*len,c+x*len,r,col,m);
    let mut wheels=[V::default();2];
    for (i,&d) in AXLES.iter().enumerate(){
        let c=at(0.,WHEEL_RADIUS,d);
        wheels[i]=c;
        w.wheel(Some(i));
        brush.tyre(i,c,x,y,z,WHEEL_RADIUS,if i==0{0.116}else{0.087});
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
    w.wheel(None);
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
        let link=|w:&mut W,a,b,r,c|w.rod(a,b,r,c,METAL);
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
    let tuck=heave+0.024*(t*2.9).sin()-0.05*flash;
    let sway=x*(lean*0.153);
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
