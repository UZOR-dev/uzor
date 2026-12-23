//! Offline parts are decoded and relit exactly once per resolution change.
#[cfg(feature="oasis-plates")]
use super::{tiny_skia, usvg};

pub(super) struct Paint {
    pub pixels:Vec<u8>,
    pub width:u32,
    pub height:u32,
}
impl Paint {
    #[cfg(not(feature="oasis-plates"))]
    pub fn sample(self,w:u32,h:u32)->Self {
        if (w,h)==(self.width,self.height) {return self}
        let mut pixels=Vec::with_capacity((4*w*h) as usize);
        let (sx,sy)=(self.width as f32/w as f32,self.height as f32/h as f32);
        for j in 0..h {
            let (top,bot)=(j as f32*sy,(j+1) as f32*sy);
            for i in 0..w {
                let (left,right)=(i as f32*sx,(i+1) as f32*sx);
                let mut col=[0.;3];
                let mut mass=0.;
                for y in top.floor() as u32..(bot.ceil() as u32).min(self.height) {
                    for x in left.floor() as u32..(right.ceil() as u32).min(self.width) {
                        let offset=((y*self.width+x)*4) as usize;
                        let p=&self.pixels[offset..offset+4];
                        let m=p[3] as f32*(right.min(x as f32+1.)-left.max(x as f32))
                            *(bot.min(y as f32+1.)-top.max(y as f32));
                        for k in 0..3{col[k]+=m*p[k] as f32}
                        mass+=m;
                    }
                }
                for c in col {pixels.push((c/mass.max(0.001)).round() as u8)}
                pixels.push((mass/(sx*sy)).round() as u8);
            }
        }
        Self{pixels,width:w,height:h}
    }
    #[cfg(feature="oasis-plates")]
    pub fn vector(svg:&str,w:u32,h:u32)->Self {
        let tree=usvg::Tree::from_str(svg,&usvg::Options::default()).expect("layer syntax");
        let mut image=tiny_skia::Pixmap::new(w,h).unwrap();
        resvg::render(&tree,tiny_skia::Transform::identity(),&mut image.as_mut());
        let mut pixels=image.take();
        uzor_framework::offscreen::unpremultiply(&mut pixels);
        Self{pixels,width:w,height:h}
    }
    #[cfg(not(feature="oasis-plates"))]
    pub fn paper(&mut self,print:bool) {
        let mut seed=1259167_u32;
        for (i,p) in self.pixels.chunks_exact_mut(4).enumerate() {
            seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);
            if p[3]<24 {continue;}
            let mut n=((seed>>24) as i32-128) as f32 * if print {0.112}else{0.035};
            if print && (i+i/self.width as usize*3)%11==0 {n-=6.;}
            for c in &mut p[..3] {*c=(*c as f32+n).clamp(0.,255.) as u8}
        }
    }
}

pub(super) fn decode(bytes:&[u8])->Paint {
    let mut reader=png::Decoder::new(bytes).read_info().expect("rider png");
    let mut pixels=vec![0;reader.output_buffer_size()];
    let info=reader.next_frame(&mut pixels).unwrap();
    assert_eq!((info.color_type,info.bit_depth),(png::ColorType::Rgba,png::BitDepth::Eight));
    Paint{pixels,width:info.width,height:info.height}
}
fn pixel(master:&Paint,x:i32,y:i32)->&[u8] {
    if x<0 || y<0 || x>=master.width as i32 || y>=master.height as i32 {return &[0;4];}
    let start=((y*master.width as i32+x)*4) as usize;
    &master.pixels[start..start+4]
}
fn relight(master:&Paint,x:i32,y:i32,p:&[u8],print:bool)->[f32;3] {
    let (r,g,b)=(p[0] as f32,p[1] as f32,p[2] as f32);
    let lum=0.36*r+0.48*g+0.16*b;
    let edge=1.-pixel(master,x+6,y-5)[3] as f32/255.;
    let rim=if print{edge*0.42}else{edge*0.67+0.15*(1.-pixel(master,x+12,y-11)[3] as f32/255.)};
    if master.width==1120 && y<115 && b>r+15. && g>80. {return [r,g,b]}
    let hood=if print{y<133 && (620..689).contains(&x)}
        else{y<119 && (565..646).contains(&x)};
    if hood && b>r+15. && g>92. {return [r,g,b]}
    let red=(r-g).max(0.);
    let lamp=if print || master.width==1120{0.}else{
        let d=((x-364).pow(2)+(y-635).pow(2)) as f32;
        1./(1.+d/6600.)+0.42/(1.+d/600.)
    };
    let ice=(lum-106.).max(0.)*0.43;
    let mut night=if print{
        [6.+lum*0.14+red*0.83+ice,6.+g*0.48+ice*0.88,
            22.+lum*0.72+red*0.06+ice]
    }else{
        [3.+lum*0.36+red*0.13+ice,9.+lum*0.50+ice,22.+lum*0.66+ice]
    };
    for (i,out) in night.iter_mut().enumerate(){
        *out+=rim*[95.,134.,144.][i]*(0.39+lum/350.);
        *out+=lamp*([r,g,b][i]*[1.23,0.68,0.14][i]-*out*0.29);
    }
    night
}

// Area filtering preserves the small ink marks and the narrow line of the reins.
pub(super) fn joint(id:&str)->bool{
    matches!(id,"nomad"|"traveler"|"mantle"|"poll"|"switch"|"upper"|"shin"|"pad")
}

// The articulated plates overlap under folds and at the joints.
fn belongs(x:i32,y:i32,print:bool,source:bool,id:&str)->bool{
    if source {
        let scarf=x<459-(y-140)/3 && y>114 && y<281;
        let neck=x>=699 && y<610;
        let cloak=y<302+(x-486)/5 && x<689;
        return match id {
            "poll"=>x>751 && y<369+(x-801)/6,
            "mantle"=>scarf,
            "traveler"=>cloak && (!scarf || x>448-(y-140)/3),
            _=>!neck && !(cloak && y<286+(x-486)/5) && !scarf,
        }
    }
    if print && id=="poll"{return x>=891 && y<441-(x-1041).min(0).abs()/4;}
    if print && id=="nomad" && x>=819 && y<802{return false;}
    let (root,knee,ankle)=if print{(887,1022,1171)}else{(847,974,1156)};
    let line=if print{662}else{643-(y-851).clamp(0,200)/8};
    let left=if print && y<930{540}else{472};
    let foreleg=x>left && x<line;
    if matches!(id,"upper"|"shin"|"pad"){
        return foreleg && match id{
            "upper"=>y>root-12 && y<=knee+14,
            "shin"=>y>=knee-14 && y<=ankle+9,
            _=>y>=ankle-11,
        }
    }
    if id=="nomad" && foreleg && y>=root+10 {return false;}
    let edge=if print{420-(y-253)/3}else{424-(y-213)/3};
    let hood=if print{202}else{155};
    let cloak=(x-edge).max(hood-y);
    let coat=if print{332+(x-487)/8}else{313+(x-460)/5};
    let neck=if print{428+(x-919)/6}else{427+(x-915)/6};
    let end=if print{996}else{952};
    let tail=if print {
        190-(y-780).clamp(0,90)/16-(y-884).max(0)/3
    } else {
        219+(y-774).clamp(0,51)/7-(y-866).max(0)/3
    };
    match id {
        "mantle"=>cloak<6 && y<446 && x<479,
        "traveler"=>x<823 && y<coat+8 && cloak>=-4,
        "switch"=>y>=644 && x<tail && y<end,
        "poll"=>x>=827 && y<neck+13,
        _=>!(x<823 && y<coat-4 || cloak< -7 && y<446 || x>=827 && y<neck-8
            || y>664 && x<tail && y<end),
    }
}
pub(super) fn nomad(master:&Paint,w:u32,h:u32,night:bool,print:bool,rect:[f64;4],id:&str)->Paint {
    let mut pixels=Vec::with_capacity((4*w*h) as usize);
    let (sx,sy)=(rect[2] as f32/w as f32,rect[3] as f32/h as f32);
    let (a,b)=(rect[0] as f32,rect[1] as f32);
    for j in 0..h {
        let (top,bot)=(b+j as f32*sy,b+(j+1) as f32*sy);
        for i in 0..w {
            let (left,right)=(a+i as f32*sx,a+(i+1) as f32*sx);
            let mut col=[0.;3];
            let mut mass=0.;
            for y in top.floor() as i32..bot.ceil() as i32 {
                for x in left.floor() as i32..right.ceil() as i32 {
                    let p=pixel(master,x,y);
                    if p[3]<5 || !belongs(x,y,print,master.width==1120,id) {continue;}
                    let coverage=(right.min(x as f32+1.)-left.max(x as f32))
                        *(bot.min(y as f32+1.)-top.max(y as f32));
                    let m=p[3] as f32*coverage;
                    let mut rgb=if night {relight(master,x,y,p,print)}
                        else {[p[0] as f32,p[1] as f32,p[2] as f32]};
                    if !print && master.width==1254 {
                        // Flat gouache midtones with a little of the original linework.
                        // Quantise luminance before the night treatment, never boost ink.
                        let value=|p:&[u8]|0.36*p[0] as f32+0.51*p[1] as f32+0.13*p[2] as f32;
                        let v=value(p);
                        let mut local=v*2.;
                        for (dx,dy) in [(0,2),(0,-2),(2,0),(-2,0)]{
                            let q=pixel(master,x+dx,y+dy);
                            local+=if q[3]<32{v}else{value(q)};
                        }
                        let soft=if v<20.{v}else{local/6.};
                        let tone=match soft as i32 {0..=23=>0,24..=71=>1,72..=119=>2,120..=166=>3,167..=205=>4,_=>5};
                        let face=y<156 && (544..658).contains(&x) && (p[2]>p[0] || v<23.);
                        if y<489 && x<788 && !face {
                            let palette=if night{
                                [[8.,11.,25.],[20.,27.,49.],[42.,50.,80.],[72.,87.,129.],[117.,151.,186.],[183.,216.,248.]]
                            }else{
                                [[30.,21.,34.],[67.,52.,68.],[117.,84.,86.],[172.,117.,86.],[218.,166.,102.],[255.,215.,132.]]
                            };
                            for k in 0..3{rgb[k]=palette[tone][k]*0.79+rgb[k]*0.21;}
                        }else if !face {
                            let lift=[10.,51.,102.,151.,193.,230.][tone]-v;
                            for k in 0..3{
                                let ink=if night{[0.31,0.43,0.53][k]}else{[0.94,0.83,0.73][k]};
                                rgb[k]=(rgb[k]+ink*lift*0.86).clamp(0.,255.);
                            }
                        }
                    }
                    for k in 0..3{col[k]+=m*rgb[k]}
                    mass+=m;
                }
            }
            for c in col {pixels.push((c/mass.max(0.001)).round() as u8)}
            pixels.push((mass/(sx*sy)).round() as u8);
        }
    }
    Paint{pixels,width:w,height:h}
}

// Project the silhouette away from the key. Occlusion softens with height.
// The four short, individually registered foot contacts are separate plates.
pub(super) fn umbra(master:&Paint,w:u32,h:u32,night:bool,rect:[f64;4],print:bool)->Paint {
    let mut pixels=Vec::with_capacity((4*w*h) as usize);
    for j in 0..h {
        let y=rect[1]+(j as f64+0.5)*rect[3]/h as f64;
        for i in 0..w {
            let x=rect[0]+(i as f64+0.5)*rect[2]/w as f64;
            let original=master.width==1120;
            let (foot,scale)=if original{(862.,0.26)}else{(1209.,0.245)};
            let height=(y-foot)/scale;
            let blur=4.+height.max(0.)*0.028;
            let mut occ=0.;
            for k in 0..43 {
                let t=k as f64*2.399963;
                let b=blur*(k as f64/43.).sqrt();
                let z=height+b*t.sin();
                let q=x+b*t.cos();
                if (original && q>=699. && foot-z<610.) || (print && q>=819. && foot-z<802.) {continue;}
                occ+=pixel(master,q as i32,(foot-z) as i32)[3] as f64/255.;
            }
            let value=(occ/43.*(1.-0.56*(height/1209.).clamp(0.,1.))).clamp(0.,1.);
            let a=(if night{144.}else{173.}*value) as u8;
            pixels.extend_from_slice(if night {&[5,7,27]}else{&[75,28,40]});
            pixels.push(a);
        }
    }
    Paint{pixels,width:w,height:h}
}
