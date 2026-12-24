//! The caravan scene. Authoring dimensions use 400 units per metre, Y down.
//! All exported meshes, bones, anchors and collision data are in Y-up metres.
mod sculpt;
mod camel;
mod rider;
mod motion;
mod world;
mod game;
pub use game::Ride;
pub use world::{Landscape,ground,POOL,POOL_R,TRAIL};
pub use motion::{Skeleton,Joint};
use crate::mesh::Mesh;
use glam::{Vec3 as V,Quat};
use std::f32::consts::{PI,TAU};
use sculpt::{Form,Bind};
use Mat::*;

pub const WIDTH:f32=400.;
fn point(p:V)->V { V::new(p.x-500.,1206.-p.y,p.z)/WIDTH }
fn v(x:f32,y:f32,z:f32)->V {V::new(x,y,z)}

// The same swatches drive the game shader and the importable PBR scene.
macro_rules! pigments {
    ($($name:ident = $a:literal / $b:literal / $c:literal),+ $(,)?) => {
        #[derive(Clone,Copy,Debug,PartialEq,Eq)]
        #[repr(u8)]
        pub enum Mat { $($name),+ }
        pub const PAINT:&[Mat]=&[$($name),+];
        impl Mat {
            pub fn name(self)->&'static str { match self {$(Self::$name=>stringify!($name)),+} }
            pub fn rgb(self,style:usize)->u32 {
                if style==3 { return GOUACHE[self as usize] }
                match self {$(Self::$name=>[$a,$b,$c][style.min(2)]),+}
            }
        }
    }
}
pigments!{
    Fur=0xe6a45e/0xffb235/0xb88ba7, Down=0xffd393/0xffdf8b/0xfbc1ad,
    Mane=0x9b4726/0x9f3643/0x633469, Ink=0x21121a/0x29121b/0x110e2a,
    Sole=0x69362b/0x92353a/0x3e2347, Leather=0x6a2d21/0x571b2d/0x361843,
    Brass=0xf5a131/0xffbb33/0xf59652, Gilt=0xffd971/0xffeba1/0xffcd83,
    Carpet=0xa82629/0xe03c32/0x8b2371, Jade=0x158080/0x1e9189/0x159baa,
    Cream=0xffd89d/0xffdf99/0xe2c8ea, Hood=0xab562d/0xa82747/0x473278,
    Lining=0x4c2423/0x56172f/0x24184b, Robe=0xd28a46/0xff8025/0x247296,
    Pants=0x7d3b27/0xc94030/0x312c5d, Dark=0x090b16/0x180f19/0x0b0926,
    Eyes=0x59fbff/0x53ffed/0x7efff3, Flame=0xffcf67/0xffd638/0xff9763,
    Sand=0xe7a364/0xf19a49/0x756198, Ridge=0xe68c4b/0xd65438/0x6e4c87,
    Rock=0x9a4933/0x983044/0x513069, Palm=0x285248/0x145355/0x1d2953,
    Frond=0x5e803f/0x239477/0x276485, Bark=0x633431/0x692439/0x341e41,
    Adobe=0xe2814b/0xe15637/0x654371, Lime=0xffd596/0xffda7a/0xca99b3,
    Tile=0x146e78/0x1f8991/0x163b66, Lake=0x188187/0x159499/0x245d86,
    Rune=0x68ffff/0xfff0a3/0x5cffff, Wave=0xb6efe0/0xffed96/0x57cde4,
    Scarf=0x903d26/0xca324b/0x823594, Ember=0xff501a/0xff491a/0xff3062,
}
// A separate set of pigments for the stepped light pass. Ordering follows Mat.
const GOUACHE:[u32;PAINT.len()]=[
    0xf2b65b,0xffde8a,0x9f4f2c,0x241528,0x652e2a,0x783626,0xf3a131,0xffdf84,
    0xc03c27,0x168780,0xffe399,0x9e2941,0x411932,0xe57927,0x9d4529,0x090b20,
    0x49fffe,0xffcf53,0xeeb671,0xe68444,0xa34547,0x164249,0x428170,0x653233,
    0xdb6644,0xffcb82,0x147e7d,0x136179,0x64ffea,0xe1eee1,0xda4140,0xff5e18,
];
impl Mat {
    pub fn glow(self)->f32 {
        match self {Eyes=>3.5,Flame|Rune=>2.1,Ember=>1.9,Wave=>0.45,_=>0.}
    }
    pub fn metal(self)->f32 {
        match self {Brass|Gilt=>0.58,_=>0.}
    }
}

#[derive(Default)]
pub struct Geometry {
    pub mesh:Mesh,
    pub material:Vec<Mat>,
    pub bones:Vec<[u16;2]>,
    pub mix:Vec<f32>,
}
pub struct Caravan {
    pub geo:Geometry,
    pub bind:Skeleton,
}
impl Caravan {
    pub fn new()->Self {
        let bind=Skeleton::sample(0.,0.,0.);
        let mut f=Form::default();
        camel::build(&mut f,&bind);
        rider::build(&mut f,&bind);
        Self{geo:f.finish(),bind}
    }

    /// The caller can reuse the output mesh across frames. No triangle rebuild.
    pub fn skin(&self,pose:&Skeleton,out:&mut Mesh){
        use glam::Affine3A;
        let transforms:Vec<_>=self.bind.joints.iter().zip(&pose.joints).map(|(rest,b)|{
            Affine3A::from_rotation_translation(b.rot,b.pos-b.rot*rest.pos)
        }).collect();
        if out.vertices.len()!=self.geo.mesh.vertices.len(){out.clone_from(&self.geo.mesh)}
        for (i,(dst,src)) in out.vertices.iter_mut().zip(&self.geo.mesh.vertices).enumerate(){
            let [a,b]=self.geo.bones[i].map(|id|transforms[id as usize]);
            let t=self.geo.mix[i];
            dst.position=a.transform_point3(src.position).lerp(b.transform_point3(src.position),t);
            dst.normal=a.transform_vector3(src.normal).lerp(b.transform_vector3(src.normal),t).normalize_or_zero();
        }
    }
}
impl Default for Caravan { fn default()->Self {Self::new()} }

// Overlapping brush dabs. The bristles follow the long axis and end in
// staggered tips. Repeat in texture space so marks stay on moving skin.
fn daubs(dst:&mut [u8],side:usize,channel:usize,count:i32,length:f32,thickness:f32,tilt:f32){
    for i in 0..count {
        let rng=|j|crate::texture::noise(1905+channel as u32,i,j);
        let x=(rng(0)*side as f32) as i32;
        let y=(rng(1)*side as f32) as i32;
        let l=(length*(0.36+0.69*rng(2))*side as f32).max(1.0);
        let r=(thickness*(0.33+0.83*rng(3))*side as f32).max(0.65);
        let angle=tilt+(rng(4)-0.5)*0.55;
        let bend=(rng(5)-0.5)*r;
        let paint=(rng(6)-0.47)*97.;
        let range=(r*1.6).ceil() as i32;
        for dx in -(l as i32)..=l as i32{
            let t=dx as f32/l;
            let mid=angle*dx as f32+bend*t*t;
            for dy in -range..=range{
                let z=dy+mid.round() as i32;
                let b=(z as f32-mid)/r;
                let bristle=rng(14+(b*8.).floor() as i32);
                let weight=((1.-b*b-t*t*(0.74+bristle*0.68))*3.4).clamp(0.,1.);
                if weight==0. {continue}
                let px=(x+dx).rem_euclid(side as i32) as usize;
                let py=(y+z).rem_euclid(side as i32) as usize;
                let value=&mut dst[4*(py*side+px)+channel];
                *value=(*value as f32+paint*weight*(0.47+bristle*0.65)) as u8;
            }
        }
    }
}

/// Tileable material layers, shared between Godot and the browser. The four
/// channels store sand ripples, brushed hair, cross weave and brocade.
pub fn textile(quality:u32)->(usize,Vec<u8>){
    use crate::texture::{noise,tile};
    let n=[32,128,512][quality.min(2) as usize];
    let mut tex=Vec::with_capacity(n*n*4);
    for y in 0..n{for x in 0..n{
        let u=x as f32/n as f32;
        let w=y as f32/n as f32;
        let raw=noise(64,x as i32,y as i32)-0.5;
        let bend=tile(9,u,w,4)-0.5;
        let wave=(10.*w+u+bend*1.6)*TAU;
        let a=0.70+0.055*wave.sin()+0.025*(wave*2.).cos()+raw*0.13+0.27*bend;
        let hair=tile(11,2.*u+0.13*bend,w*8.+u,24);
        let b=0.51+0.30*hair+0.29*bend+0.14*raw;
        let c=0.67+0.094*(48.*u*TAU).cos()*(52.*w*TAU).sin()+0.18*raw+0.25*bend;
        let d=((u*4.).fract()-0.5).abs()+((w*4.).fract()-0.5).abs();
        let d=if (d-0.42).abs()<0.046||d<0.10 {0.98}
            else if (d-0.29).abs()<0.05||d>0.79 {0.25}else{0.56+0.12*raw};
        tex.extend([a,b,c,d].map(|v|(v*255.) as u8))
    }}
    if quality>0 {
        daubs(&mut tex,n,0,500,0.078,0.019,-0.18);
        daubs(&mut tex,n,1,700,0.057,0.014,-0.33);
        daubs(&mut tex,n,1,1600,0.046,0.003,-0.27);
        daubs(&mut tex,n,2,520,0.112,0.016,0.33);
    }
    (n,tex)
}
