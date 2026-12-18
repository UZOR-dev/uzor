use crate::{model,race::{Run,Bike,GATES,DIST},surface::Surface};
use uzor::render::RenderContext;
use uzor_simulation::{texture::Image,contact::P};
use std::f64::consts::TAU;

pub const W:f64=1280.;
pub const H:f64=720.;
pub const X:f64=316.;
pub const Y:f64=528.;
pub const UNIT:f64=81.;
pub const WIDTH:f64=304.;
pub const SCALE:f64=UNIT/model::PPM as f64;
pub const ANCHOR:f64=(model::GROUND as f64-model::SIZE as f64*0.5)*SCALE;
pub const LIME:&str="#deff48";
pub const WHITE:&str="#faf7ff";
const RED:&str="#ff6047";
const INK:&str="#0b0c1e";
const ICE:&str="#66fff1";
pub type Draw<'a>=Surface<'a,()>;

fn hash(mut k:u32)->f64{
    k^=k>>16;k=k.wrapping_mul(0x7feb352d);k^=k>>15;k=k.wrapping_mul(0x846ca68b);
    (k^(k>>16)) as f64/u32::MAX as f64
}

pub struct Art {sky:Image,frames:Vec<Image>}

impl Art {
    pub fn new()->Self {
        let sky=Image::from_fn(1280,540,|i,j|{
            let x=i as f64;
            let y=j as f64;
            let d=(x-898.).hypot(y-265.);
            let mut k=0;
            let stops=[(0.,[15.,14.,48.]),(101.,[44.,34.,102.]),(237.,[130.,64.,159.]),
                (345.,[250.,108.,136.]),(418.,[255.,165.,108.]),(550.,[60.,35.,92.])];
            while stops[k+1].0<y{k+=1;}
            let t=(y-stops[k].0)/(stops[k+1].0-stops[k].0);
            let dust=(hash((j*1280+i) as u32)-0.5)*7.;
            let mut col=[0;4];
            for channel in 0..3 {
                let v=stops[k].1[channel]*(1.-t)+stops[k+1].1[channel]*t;
                let haze=[78.,18.,4.][channel]*(-d*d/88600.).exp();
                let disc=if d<131. && (y<245. || (j%14)>((y-235.)*0.055) as usize) {
                    [255.,(267.-(y-130.)*0.48).min(251.),172.-(y-130.)*0.37][channel]
                }else{v+haze};
                col[channel]=(disc+dust) as u8;
            }
            col[3]=255;
            col
        });
        Self{sky,frames:(0..12).map(|i|model::sprite(i as f32/30.)).collect()}
    }

    pub fn rider(&self,c:&mut dyn RenderContext,b:&Bike,x:f64,y:f64) {
        let image=&self.frames[(b.tick/4) as usize%self.frames.len()];
        c.save();
        c.translate(x,y);
        c.rotate(-b.pitch);
        let width=image.width as f64*SCALE;
        if let Some(target)=c.image_painter(){
            target.draw_image_rgba(&image.pixels,image.width as u32,image.height as u32,-width*0.5,-width*0.5,width,width);
        }
        c.restore();
    }

    pub fn road(&self,d:&mut Draw,run:&Run,b:&Bike) {
        if let Some(target)=d.c.image_painter(){
            target.draw_image_rgba(&self.sky.pixels,1280,540,0.,0.,1280.,540.);
        }
        let world=b.x*UNIT;
        for i in 0..56{
            let x=(hash(i)*1340.-world*0.014).rem_euclid(1340.);
            let y=hash(i+1)*212.;
            d.dot("#ffe2ec",x,y,0.4+hash(i+500)*0.88);
        }
        for (k,color) in ["#87518f","#553c85","#302861"].into_iter().enumerate() {
            let start=world*[0.013,0.028,0.048][k];
            for j in -2..19 {
                let x=j as f64*94.-start%94.;
                let i=j+(start/94.) as i32;
                let top=|i:i32|346.+k as f64*26.-hash((i+200*k as i32+55) as u32)*89.;
                d.path(color,&[(x,top(i)),(x+94.5,top(i+1)),(x+94.5,436.),(x,436.)],0.);
            }
        }
        for (i,color) in ["#342958","#1c1c43","#121631"].into_iter().enumerate() {
            let start=world*[0.063,0.118,0.181][i];
            let size=[32.,55.,91.][i];
            let width=size-3.;
            for j in -1..(W/size) as i32+2 {
                let x=j as f64*size-start%size;
                let id=(j+(start/size) as i32+90*(i as i32+1)) as u32;
                let h=24.+hash(id)*[184.,145.,98.][i];
                d.rect(color,x,433.-h,width,h+1.,0.);
                d.rect(color,x+width*0.2,420.-h,width*0.49,16.,0.);
                if id%4==0{
                    d.rect(color,x+width*0.32,393.-h,2.,43.,0.);
                    d.dot("#ff825d",x+width*0.32+1.,393.-h,2.);
                }
                let neon=if id%5==1 {"#fc8868"}else{"#8378ee"};
                if id%3==0{d.rect(neon,x,434.-h,2.,h*0.7,0.);}
                for a in 0..4 {
                    for q in 0..(h/11.) as u32 {
                        if hash(id*483+a*31+q)>0.67 {
                            d.rect(neon,x+4.+a as f64*width*0.225,428.-q as f64*11.,width*0.103,2.,0.);
                        }
                    }
                }
            }
        }
        d.rect("#30266a",0.,433.,W,96.,0.);
        for i in 0..72{
            let y=434.+hash(i+984)*70.;
            let x=(hash(i)*1400.-world*0.3).rem_euclid(1400.)-89.;
            d.rect(if i%4==0 {"#de7093"}else{"#5f4baf"},x,y,18.+hash(i+2)*118.,1.4,0.);
        }
        for k in -1..4 {
            let x=k as f64*560.-(world*0.48)%560.;
            let tone="#191639";
            d.path(tone,&[(x,482.),(x+210.,94.),(x+562.,482.)],4.);
            for j in 0..14 {
                let f=j as f64/14.;
                let start=if f<0.375 {482.-f/0.375*388.}else{94.+(f-0.375)/0.625*388.};
                d.rect(tone,x+560.*f,start,1.5,485.-start,0.);
            }
            d.path(tone,&[(x+184.,486.),(x+205.,81.),(x+214.,81.),(x+238.,486.)],0.);
            d.rect("#ff9575",x+207.,82.,6.,13.,1.);
            d.dot(RED,x+209.,77.,3.);
        }
        d.rect("#12132c",0.,480.,W,11.,0.);
        d.rect("#6f5ad3",0.,483.,W,2.,0.);
        for i in 0..22 {d.rect("#0e1028",i as f64*64.-world%64.,472.,6.,66.,0.);}
        d.rect(INK,0.,Y,W,H-Y,0.);
        let y=|x:f64|Y-run.ground(b.x+(x-X)/UNIT)*UNIT;
        for k in 0..128 {
            let x=k as f64*10.;
            let (a,t)=(y(x),y(x+10.));
            d.path(INK,&[(x,a),(x+10.5,t),(x+10.5,Y+2.),(x,Y+2.)],0.);
            for (off,col,width) in [(0.,"#ffc5a4",3.),(5.,"#f56186",4.),(12.,"#7948a9",5.),(36.,"#322682",2.)] {
                d.path(col,&[(x,a+off),(x+10.4,t+off)],width);
            }
        }
        for k in 0..16 {
            let x=k as f64*100.-world%100.;
            d.path("#574aff",&[(x,y(x)+25.),(x+48.,y(x+48.)+25.)],4.);
            d.path("#222346",&[(x,Y+40.),(x+86.,Y+121.)],9.);
        }
        for (i,&gate) in GATES.iter().enumerate(){
            let x=X+(gate-b.x)*UNIT;
            if !(-70.0..W+70.).contains(&x){continue;}
            if x>X-48. {
                let cy=Y-2.51*UNIT;
                for (rad,alpha) in [(52.,0.1),(43.,0.13),(36.,0.23)] {
                    d.c.set_global_alpha(alpha);
                    d.dot(LIME,x,cy,rad);
                }
                d.c.set_global_alpha(1.);
                d.dot(LIME,x,cy,29.);
                d.dot(INK,x,cy,25.);
                d.path(LIME,&[(x-4.,cy-17.),(x+9.,cy-17.),(x+2.,cy-3.),(x+12.,cy-3.),
                    (x-7.,cy+18.),(x-2.,cy+3.),(x-11.,cy+3.)],0.);
                d.mid(&format!("0{}",i+1),x,cy-53.,16,WHITE);
            }
            d.rect("#ff544a",x-28.,Y-61.,56.,61.,4.);
            d.rect(INK,x-24.,Y-56.,48.,48.,2.);
            for j in 0..3{
                let p=x-22.+j as f64*14.;
                d.path(RED,&[(p,Y-16.),(p+11.,Y-45.)],6.);
            }
            d.rect("#ffd8ad",x-25.,Y-60.,50.,4.,0.);
        }
        let y0=y(X);
        d.c.set_global_alpha(0.55);
        d.rect("#02041a",X-99.,y0-3.,195.,9.,4.);
        d.c.set_global_alpha(1.);
        for j in 0..9 {
            let f=j as f64;
            let x=X-78.-(f*39.+world).rem_euclid(265.);
            let h=Y-40.-b.y*UNIT-b.pitch*(x-X)*0.42+f*2.;
            d.rect(if j%2==0 {"#ee487e"}else{"#fc9759"},x,h,28.+f*5.,2.,1.);
        }
        let flash=b.recent("pickup").max(b.recent("hit"));
        if flash>0. {
            for j in 0..22 {
                let a=TAU*j as f64/22.;
                let r=(1.-flash)*(80.+hash(j)*121.);
                let x=X-50.+r*a.cos();
                let y=Y-65.-b.y*UNIT+r*a.sin();
                d.dot(if b.recent("hit")>0. {RED} else {LIME},x,y,flash*4.);
            }
        }
    }
}

pub fn meter(d:&mut Draw,b:&Bike,x:f64,y:f64) {
    d.rect(INK,x,y,398.,68.,16.);
    for i in 0..3 {
        let px=x+30.+39.*i as f64;
        d.dot(if i<b.cells {LIME}else{"#414361"},px,y+34.,14.);
        d.path(INK,&[(px+3.,y+24.),(px-4.,y+34.),(px+4.,y+34.),(px-2.,y+43.)],3.);
    }
    d.label(&format!("{} / 3",b.cells),x+140.,y+34.,23,WHITE);
    d.rect("#393b57",x+216.,y+13.,1.,42.,0.);
    d.label(&format!("{:05.2} с",b.tick as f64/120.),x+237.,y+34.,24,ICE);
    d.end(&format!("×{}",b.hits),x+380.,y+34.,18,if b.hits==0 {WHITE}else{RED});
}

pub fn strip(d:&mut Draw,run:&Run,b:&Bike,stroke:&[P]) {
    d.rect(INK,0.,600.,W,120.,0.);
    d.rect("#222543",41.,608.,1198.,62.,8.);
    let at=|x:f64|48.+x/DIST*1184.;
    for g in GATES {
        d.rect(RED,at(g)-4.,648.,8.,15.,0.);
        d.dot(LIME,at(g),624.,5.);
    }
    let pts=(0..=296).map(|i|{let x=DIST*i as f64/296.;(at(x),663.-run.ground(x)*21.)}).collect::<Vec<_>>();
    d.path(ICE,&pts,2.);
    d.path(LIME,&stroke.iter().map(|p|(at(p.0),663.-p.1*21.)).collect::<Vec<_>>(),3.);
    d.rect(WHITE,at(b.x)-1.,609.,2.,60.,0.);
    d.dot(WHITE,at(b.x),663.-b.y*21.,5.);
}
