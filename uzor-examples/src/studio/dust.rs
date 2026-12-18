//! Two pencilled phrases in a rainy studio. The cat waits for the end of
//! each line, then plays the answer. Contact times are in score beats.
use super::*;
use std::f64::consts::{PI, TAU};

type XY = (f64,f64);
const INK: &str = "#291e31";
const VELVET: &str = "#452737";
const PLUM: &str = "#633644";
const WOOD: &str = "#8c4640";
const COPPER: &str = "#c46b41";
const APRICOT: &str = "#ffad5c";
const HONEY: &str = "#ffda85";
const CREAM: &str = "#fff2bc";
const BLUE: &str = "#70b0c1";
const TEAL: &str = "#35666b";
const GREEN: &str = "#9ddeb7";
const FUR: &str = "#e48342";
const STRIPE: &str = "#a64731";
const BIB: &str = "#ffe1a0";

fn hash(i: usize) -> f64 {
    let v = (i as u32).wrapping_mul(0x9e37_79b9);
    let v = (v ^ (v>>16)).wrapping_mul(0x21f0_aaad);
    (v ^ (v>>15)) as f64 / u32::MAX as f64
}
fn ease(t: f64) -> f64 {
    let v = t.clamp(0.,1.);
    v*v*(3.-2.*v)
}
fn pulse(t: f64, center: f64, width: f64) -> f64 {
    (1.-((t-center)/width).abs()).max(0.).powi(2)
}
fn stroke(d: &mut Canvas<'_>, color: &str, w: f64) {
    d.c.set_stroke_width(w);
    d.c.set_stroke_color(color);
    d.c.stroke();
}
fn shape(d: &mut Canvas<'_>, col: &str, w: f64, start: XY, curves: &[[f64;6]]) {
    d.c.begin_path();
    d.c.move_to(start.0,start.1);
    for &[a,b,c,e,x,y] in curves { d.c.bezier_curve_to(a,b,c,e,x,y); }
    d.c.close_path();
    d.c.set_fill_color(col);
    d.c.fill();
    if w > 0. { stroke(d,INK,w); }
}
fn arc(d: &mut Canvas<'_>, col: &str, w: f64, p: XY, q: [f64;6]) {
    d.c.begin_path();
    d.c.move_to(p.0,p.1);
    d.c.bezier_curve_to(q[0],q[1],q[2],q[3],q[4],q[5]);
    stroke(d,col,w);
}
fn oval(d: &mut Canvas<'_>, col: &str, p: XY, rx: f64, ry: f64, w: f64) {
    d.c.begin_path(); d.c.ellipse(p.0,p.1,rx,ry,0.,0.,TAU);
    d.c.set_fill_color(col); d.c.fill();
    if w > 0. { stroke(d,INK,w); }
}
fn gradient(d: &mut Canvas<'_>, area: Rect, radius: f64, stops: &[(f32,&str)]) {
    d.c.begin_path();
    d.c.rounded_rect(area.x,area.y,area.width,area.height,radius);
    d.c.fill_linear_gradient(stops,area.x,area.y,area.x,area.bottom());
}
fn halo(d: &mut Canvas<'_>, x: f64, y: f64, r: f64, color: &str, amount: f64) {
    d.c.save();
    // Approximate the transmittance of the old twelve discs with one
    // continuous falloff. The source colours here are all six-digit RGB.
    let a=|n:f64|format!("{}{:02x}",color,(255.*(1.-(-amount*n).exp())) as u8);
    let stops=[a(0.68),a(0.37),a(0.15),a(0.032),a(0.)];
    d.c.begin_path();
    d.c.rect(x-r,y-r,2.*r,2.*r);
    d.c.fill_radial_gradient(x,y,r,&[(0.,&stops[0]),(0.25,&stops[1]),(0.5,&stops[2]),(0.75,&stops[3]),(1.,&stops[4])],x-r,y-r,2.*r,2.*r);
    d.c.restore();
}

struct Room {
    t: f64,
    energy: f64,
    orbit: f64,
    bass: f64,
    piano: f64,
    texture: f64,
    kick: f64,
    step: usize,
}

impl Room {
    fn new(s: &Studio) -> Self {
        let levels = s.mix.levels[s.frame as usize].map(f64::from);
        Self {
            t: s.time.beat(s.frame).rem_euclid(16.),
            energy: 0.3 + 1.4*s.live_param(9),
            orbit: s.live_param(8)-0.5,
            bass: levels[1], piano: levels[2], texture: levels[4], kick: levels[0],
            step: (s.time.step(s.frame)%16) as usize,
        }
    }
}

fn roofline(d:&mut Canvas<'_>,layer:usize,shift:f64){
    for j in 0..21 {
        let i = 83*layer+j;
        let x = 11.+59.*j as f64 + shift;
        let y = 158.+layer as f64*88.+hash(i)*109.;
        let color = ["#514467","#353557","#242743"][layer];
        d.rect(color,x,y,68.,290.,0.);
        if i%4 == 2 {
            d.rect(color,x+19.,y-13.,26.,15.,0.);
            d.path(color,&[(x+32.,y),(x+32.,y-39.)],2.);
            d.dot("#ff8e69",x+32.,y-38.,2.8);
        }
        for k in 0..16 {
            let v = hash(i*128+k+991);
            if v < 0.67 { continue; }
            d.rect(if v>0.81 { "#f8b573" } else { BLUE },
                x+9.+(k%3) as f64*15.,y+11.+(k/3) as f64*19.,8.,8.,1.);
        }
    }
}

fn skyline(d:&mut Canvas<'_>,layer:usize,shift:f64){
    if d.scale>1.01||d.c.image_painter().is_none(){return roofline(d,layer,shift);}
    // Each skyline is constant in its own coordinate system. Draw only the
    // vertical band touched by the roofs. The train moves between bands.
    thread_local!{
        static LAYERS:[std::cell::OnceCell<Vec<u8>>;3]=const{[const{std::cell::OnceCell::new()};3]};
    }
    let top=112+layer as u32*88;
    let height=454-top;
    LAYERS.with(|layers|{
        let bytes=layers[layer].get_or_init(||{
            use uzor::render::Painter;
            let mut ctx=uzor_render_tiny_skia::TinySkiaCpuRenderContext::new(1264,height,1.);
            ctx.translate(0.,-(top as f64));
            roofline(&mut Canvas{c:&mut ctx,x:0.,y:0.,scale:1.,hot:None,hits:vec![],geometry:None},layer,0.);
            let mut rgba=ctx.pixmap().data().to_vec();
            for px in rgba.chunks_exact_mut(4){
                let a=px[3] as u32;
                if a>0 && a<255{for c in &mut px[..3]{*c=((255*(*c as u32)+a/2)/a).min(255) as u8;}}
            }
            rgba
        });
        if let Some(t)=d.c.image_painter(){t.draw_image_rgba(bytes,1264,height,shift,top as f64,1264.,height as f64);}
    });
}

fn window(d: &mut Canvas<'_>, room: &Room) {
    background(d);
    d.c.save();
    d.c.begin_path(); d.c.rect(124.,0.,1014.,453.); d.c.clip();
    gradient(d,Rect::new(115.,-6.,1030.,470.),0.,&[
        (0.,"#25294f"),(0.49,"#455581"),(0.72,"#c37783"),(1.,"#ffab76"),
    ]);
    let drift = room.orbit*97. + 13.*(room.t*TAU/16.).sin();
    d.dot("#ffe7c0",707.+drift*0.23,128.,43.);
    halo(d,707.+drift*0.23,128.,141.,"#ffafa7",0.26);
    for j in 0..8 {
        let x = 373.+570.*hash(113+j) + drift*0.38;
        let y = 44.+164.*hash(j+328);
        d.c.set_global_alpha(0.23);
        oval(d,"#373656",(x,y),97.+64.*hash(j),3.+7.*hash(19+j),0.);
    }
    d.c.set_global_alpha(1.);
    // The distant roofs, lit viaduct and foreground flats have distinct
    // depths. Their baselines stay put while a late train glides through.
    for layer in 0..3 {
        skyline(d,layer,drift*(0.21+layer as f64*0.29));
        if layer==1 {
            let train = (room.t*94.+607.).rem_euclid(1504.)-332.;
            d.rect("#333047",106.,345.,1060.,14.,0.);
            for j in 0..4 {
                let x = train+77.*j as f64;
                d.rect("#b98478",x,318.,74.,26.,4.);
                d.rect("#45385a",x+2.,323.,70.,13.,2.);
                for i in 0..4 { d.rect(HONEY,x+6.+i as f64*16.,325.,10.,8.,1.); }
            }
        }
    }
    for i in 0..132 {
        let k = hash(68+i);
        let x = 121.+hash(371+i)*1025.;
        let y = (hash(i+81)*485. + room.t*(6.+k*47.)).rem_euclid(485.)-21.;
        let length = 11.+24.*k;
        d.c.set_global_alpha(0.12+0.18*k+0.11*room.texture);
        d.path("#ccd9ee",&[(x,y),(x-length*(0.12+0.15*room.orbit),y+length)],0.8+k*0.73);
    }
    d.c.set_global_alpha(1.);
    for i in 0..48 {
        let x = 169.+930.*hash(18+i);
        let y = (401.*hash(i+243)+room.t*(1.+5.*hash(i+34))).rem_euclid(455.);
        let r = 1.+2.5*hash(i+603);
        d.c.set_global_alpha(0.43);
        oval(d,"#232440",(x,y),r,r*1.35,0.);
        d.dot(CREAM,x+r*0.31,y+r*0.41,r*0.48);
    }
    d.c.restore();
    for x in [113.,465.,854.,1119.] {
        d.rect(INK,x,0.,29.,463.,0.);
        d.rect(PLUM,x+3.,0.,6.,453.,0.);
        d.rect(TEAL,x+24.,0.,3.,443.,0.);
    }
    d.rect(INK,114.,446.,1037.,55.,5.);
    d.rect(WOOD,119.,451.,1015.,8.,2.);
    d.rect(PLUM,121.,466.,1003.,13.,1.);
    arc(d,INK,4.,(134.,-9.),[408.,85.,781.,113.,1146.,-13.]);
    for i in 0..10 {
        let u = (i as f64+0.29)/10.;
        let a = 1.-u;
        let x = a*a*a*134. + 3.*a*a*u*408.+3.*a*u*u*781.+u*u*u*1146.;
        let y = -9.*a*a*a + 3.*a*a*u*85.+3.*a*u*u*113.-13.*u*u*u;
        let light = 0.69+0.19*(room.t*0.9+i as f64).sin();
        d.rect(INK,x-4.,y,8.,14.,2.);
        halo(d,x,y+18.,36.,APRICOT,light);
        oval(d,CREAM,(x,y+18.),5.6,7.8,0.);
    }
}

fn shelf(d: &mut Canvas<'_>) {
    d.rect(INK,1145.,0.,295.,521.,0.);
    for (row,y) in [144.,324.,498.].into_iter().enumerate() {
        d.rect(PLUM,1143.,y,301.,20.,2.);
        d.rect(WOOD,1143.,y,301.,4.,0.);
        if row == 1 { continue; }
        for j in 0..9 {
            let i = row*32+j;
            let x = 1162.+31.*j as f64;
            let h = 92.+hash(i+161)*42.;
            let width = 24.+hash(i+28)*6.;
            d.rect([TEAL,PLUM,WOOD,"#7e6564","#613747"][i%5],x,y-h,width,h,3.);
            d.rect("#a57260",x+4.,y-h+13.,width-8.,3.,0.);
            d.rect(VELVET,x+2.,y-22.,width-4.,5.,0.);
            d.rect("#a57260",x+7.,y-17.,width-14.,2.,0.);
        }
    }
    d.rect("#bd7661",1239.,181.,136.,143.,2.);
    d.dot("#36263e",1307.,252.,60.);
    d.dot("#232133",1307.,252.,51.);
    d.dot(APRICOT,1307.,252.,17.);
    d.dot(VELVET,1307.,252.,4.);
    d.path("#554158",&[(1290.,216.),(1302.,229.),(1288.,198.),(1264.,217.)],0.);
}

fn vines(d:&mut Canvas<'_>){
    // Trailing pothos over the side of the bookcase.
    for k in 0..3 {
        let x=1096.+k as f64*40.;
        let h=[132.,188.,103.][k];
        arc(d,"#304052",5.,(x,0.),[x+20.,51.,x-24.,h*0.65,x,h]);
        for i in 0..6 {
            let y=h*i as f64/6.;
            let side=if i%2==0 {1.} else {-1.};
            shape(d,if i%3==0 {TEAL} else {"#315359"},2.,(x,y),&[
                [x+37.*side,y-11.,x+47.*side,y+19.,x+36.*side,y+37.],
                [x+22.*side,y+32.,x+3.*side,y+27.,x,y],
            ]);
            d.path("#538176",&[(x,y),(x+27.*side,y+25.)],2.);
        }
    }
}

fn static_plate(d:&mut Canvas<'_>){
    gradient(d,Rect::new(0.,0.,1440.,810.),0.,&[(0.,"#251d37"),(0.7,"#754045"),(1.,INK)]);
    shelf(d);
    gradient(d,Rect::new(0.,509.,1440.,306.),0.,&[
        (0.,"#a85541"),(0.52,"#743541"),(1.,"#462539"),
    ]);
    for y in [533.,602.,701.,797.] {
        d.rect(VELVET,0.,y,1440.,3.,0.);
        d.rect(WOOD,0.,y+3.,1440.,2.,0.);
    }
    for i in 0..76 {
        let x=hash(i+811)*1450.;
        let y=hash(i+529)*290.+512.;
        let w=hash(i+17)*130.;
        arc(d,WOOD,1.3,(x,y),[x+w*0.23,y-5.,x+w*0.5,y+4.,x+w,y-2.]);
    }
}

// Cache only unchanging, opaque artwork. No scene time, UI state or
// picking lives here. Enlarged shots retain the original vector detail.
fn background(d:&mut Canvas<'_>){
    if d.scale>1.01 || d.c.image_painter().is_none(){return static_plate(d);}
    thread_local!{
        static PLATE:std::cell::OnceCell<Vec<u8>>=const{std::cell::OnceCell::new()};
    }
    PLATE.with(|slot|{
        let bytes=slot.get_or_init(||{
            let mut ctx=uzor_render_tiny_skia::TinySkiaCpuRenderContext::new(1440,810,1.);
            static_plate(&mut Canvas{c:&mut ctx,x:0.,y:0.,scale:1.,hot:None,hits:vec![],geometry:None});
            ctx.pixmap().data().to_vec()
        });
        if let Some(t)=d.c.image_painter(){t.draw_image_rgba(bytes,1440,810,0.,0.,1440.,810.);}
    });
}

fn table(d: &mut Canvas<'_>, room: &Room) {
    // Warm cone under a hinged reading lamp. The paper stays registered to
    // the table even when the light or the depth of the room is changed.
    let x = 299.+33.*room.orbit;
    d.c.save();
    d.c.set_global_alpha(0.41+0.07*room.piano);
    d.c.begin_path();
    d.c.move_to(x-91.,210.);
    d.c.line_to(x+88.,188.); d.c.line_to(719.,761.); d.c.line_to(-72.,760.);
    d.c.close_path();
    d.c.fill_linear_gradient(&[(0.,HONEY),(0.37,"#cc7641"),(1.,"#e08953")],x,203.,x,764.);
    d.c.restore();
    halo(d,x,249.,301.,APRICOT,0.64);
    for (w,col) in [(23.,INK),(13.,"#39505a"),(4.,TEAL)] {
        d.path(col,&[(73.,528.),(46.,206.),(x-22.,102.),(x,162.)],w);
    }
    for (x,y) in [(46.,206.),(x-22.,102.)] {
        d.dot(INK,x,y,18.); d.dot(TEAL,x,y,12.); d.dot(COPPER,x,y,6.);
    }
    oval(d,INK,(84.,533.),83.,20.,0.);
    oval(d,TEAL,(84.,526.),70.,14.,4.);
    d.c.save();
    d.c.translate(x,206.);
    d.c.rotate(-0.15);
    d.rect(INK,-27.,-84.,54.,54.,11.);
    shape(d,TEAL,6.,(-113.,19.),&[
        [-110.,-87.,83.,-114.,113.,19.],[65.,42.,-69.,43.,-113.,19.],
    ]);
    shape(d,"#629183",0.,(-90.,5.),&[
        [-74.,-44.,-33.,-58.,-6.,-54.],[-52.,-36.,-64.,-9.,-66.,7.],
    ]);
    oval(d,APRICOT,(0.,20.),114.,23.,5.);
    oval(d,CREAM,(0.,22.),103.,16.,0.);
    d.c.restore();
    halo(d,x,228.,176.,HONEY,0.82);
    for i in 0..32 {
        let x=102.+hash(i+196)*414.;
        let y=267.+(hash(i+73)*255. + 251.-room.t*(3.+hash(i+11)*9.)).rem_euclid(282.);
        let drift=(i as f64 + room.t*0.6).sin();
        d.c.set_global_alpha(0.19+0.27*hash(i+34));
        d.dot(CREAM,x+drift*14.,y,0.74+1.23*hash(i+61));
    }
    d.c.set_global_alpha(1.);
}

fn coffee(d: &mut Canvas<'_>, room: &Room) {
    oval(d,VELVET,(81.,686.),94.,24.,0.);
    oval(d,COPPER,(79.,675.),91.,23.,4.);
    oval(d,APRICOT,(79.,675.),69.,15.,0.);
    for (w,col) in [(22.,INK),(15.,COPPER)] {
        arc(d,col,w,(39.,586.),[-15.,572.,-6.,642.,49.,644.]);
    }
    shape(d,WOOD,5.,(29.,580.),&[
        [42.,673.,40.,671.,84.,673.],[144.,677.,134.,648.,148.,580.],
    ]);
    shape(d,COPPER,0.,(48.,586.),&[
        [56.,676.,76.,671.,115.,666.],[134.,657.,133.,623.,137.,588.],
    ]);
    oval(d,APRICOT,(88.,580.),60.,17.,4.);
    oval(d,VELVET,(88.,581.),52.,11.,0.);
    arc(d,HONEY,2.,(57.,579.),[72.,573.,108.,572.,124.,579.]);
    d.c.save();
    for i in 0..3 {
        let phase = (room.t*0.24+i as f64/3.).fract();
        let x=68.+16.*i as f64;
        let y=573.-phase*93.;
        let w=13.*(room.t+i as f64).sin();
        d.c.set_global_alpha(0.35*(1.-phase));
        arc(d,CREAM,2.+2.*phase,(x,y),[x+w,y-23.,x-31.,y-43.,x+w,y-77.]);
    }
    d.c.restore();
}

fn pad(i: usize) -> XY {
    (973.+(i%4) as f64*80., 708.-(i/4) as f64*46.)
}
const REPLIES: [(f64,usize); 9] = [
    (6.,8),(6.25,9),(6.75,11),(7.5,14),
    (14.,8),(14.25,9),(14.75,11),(15.,12),(15.5,14),
];

fn tape(d: &mut Canvas<'_>, room: &Room, playing: bool) {
    d.rect(INK,719.,548.,194.,103.,11.);
    gradient(d,Rect::new(723.,552.,186.,95.),8.,&[
        (0.,"#829c92"),(0.18,"#b8bca0"),(0.77,"#828980"),(1.,"#465964"),
    ]);
    d.rect("#4b4650",735.,564.,163.,57.,5.);
    let progress = room.t/16.;
    for i in 0..2 {
        let x = 772.+90.*i as f64;
        let r = if i==0 {25.-9.*progress} else {16.+9.*progress};
        d.dot(INK,x,592.,r);
        d.dot(HONEY,x,592.,13.);
        d.dot(INK,x,592.,7.);
        for j in 0..6 {
            let a = TAU*j as f64/6. + TAU*room.t*0.35;
            d.dot(INK,x+10.*a.cos(),592.+10.*a.sin(),2.);
        }
    }
    d.path(INK,&[(747.,614.),(885.,614.)],2.);
    d.rect(INK,744.,627.,145.,14.,4.);
    for i in 0..16 {
        let x = 750.+i as f64*8.4;
        d.rect(if room.step==i {HONEY} else { TEAL },x,630.,5.,8.,1.);
    }
    let hover=d.hit(Action::Play,719.,548.,194.,103.);
    let color=if hover {CREAM} else {GREEN};
    halo(d,817.,592.,23.,GREEN,0.12+room.kick*0.44);
    if playing {
        d.rect(color,809.,583.,5.,17.,1.);
        d.rect(color,819.,583.,5.,17.,1.);
    } else {
        d.path(color,&[(810.,582.),(826.,592.),(810.,602.)],0.);
    }
}

fn sampler(d: &mut Canvas<'_>, s: &Studio, shot: &Shot, room: &Room) {
    arc(d,INK,12.,(720.,592.),[604.,586.,636.,440.,769.,476.]);
    arc(d,INK,13.,(1312.,547.),[1349.,500.,1408.,503.,1459.,589.]);
    oval(d,VELVET,(1034.,759.),401.,42.,0.);
    d.rect(INK,674.,512.,702.,266.,27.);
    d.rect("#44303a",680.,541.,690.,230.,18.);
    gradient(d,Rect::new(681.,519.,688.,228.),18.,&[
        (0.,"#669297"),(0.04,"#557a82"),(0.94,"#355562"),(1.,"#233644"),
    ]);
    for x in [685.,1342.] {
        d.rect(PLUM,x,522.,23.,232.,7.);
        d.rect(COPPER,x+2.,523.,19.,219.,5.);
        d.rect(APRICOT,x+4.,526.,3.,211.,1.);
        for y in [540.,721.] {
            d.dot(INK,x+11.,y,4.);
            d.path(APRICOT,&[(x+8.,y+1.),(x+14.,y-1.)],1.2);
        }
    }
    tape(d,room,s.playing);
    for i in 0..3 {
        let x=755.+62.*i as f64;
        let y=696.;
        let op=Action::Deck(Op::Dial(i+3));
        let v=match s.drag { Some((a,v)) if a==op => v, _ => s.mix.knobs[s.frame as usize][i+3] };
        let over=d.hit(op,x-29.,658.,58.,80.);
        for mark in 0..11 {
            let a=PI*(0.78+1.44*mark as f64/10.);
            d.dot(if (mark as f64)<=10.*v {HONEY} else {INK},x+27.*a.cos(),y+27.*a.sin(),1.7);
        }
        d.dot(INK,x,y+3.,22.);
        d.dot("#a9b5a4",x,y,19.);
        d.dot(if over {APRICOT} else {INK},x,y+1.,16.);
        let a = PI*(0.78+1.44*v);
        d.path(CREAM,&[(x+6.*a.cos(),y+6.*a.sin()),(x+17.*a.cos(),y+17.*a.sin())],3.);
    }
    d.rect(INK,933.,540.,323.,198.,11.);
    let row=s.deck.voice;
    for i in 0..16 {
        let (x,y)=pad(i);
        let hit=d.hit(Action::Pad(row,i),x-37.,y-21.,74.,42.);
        let v=shot.cells[row][i];
        let contact=REPLIES.iter().filter(|(_,key)|*key==i)
            .map(|&(at,_)|pulse(room.t,at,0.15)).fold(0.,f64::max);
        let flash = hit || room.step==i || contact>0.;
        let color = if flash {HONEY} else {["#76828a",GREEN,"#ff8b57"][v.min(2) as usize]};
        let drop = 4.*contact + if hit {1.5} else {0.};
        d.rect("#343141",x-34.,y-17.,68.,38.,6.);
        d.rect(color,x-34.,y-18.+drop,68.,32.,6.);
        d.rect(if flash {CREAM} else {"#afc3b9"},x-29.,y-16.+drop,57.,2.,1.);
        if v>0 {
            d.rect(INK,x-7.,y-3.+drop,14.,2.,1.);
            if v==2 { d.rect(INK,x-7.,y+2.+drop,14.,2.,1.); }
        }
        if contact > 0.03 { halo(d,x,y,43.,APRICOT,contact); }
    }
    for k in 0..4 {
        let y=570.+k as f64*45.;
        let hover=d.hit(Action::Deck(Op::Voice(k)),1264.,y-20.,67.,40.);
        d.rect(INK,1270.,y-14.,55.,32.,6.);
        d.rect(if k==row || hover {APRICOT} else { "#b0aa95" },1271.,y-15.,53.,27.,6.);
        for j in 0..=k { d.dot(INK,1297.+(j as f64-k as f64*0.5)*7.,y-2.,2.2); }
    }
}

// The feet of the interpolation arcs are exactly the authored sample taps.
// Looking ahead moves the eyes first. Delayed evaluation supplies the tail,
// ears and bell with inertia without depending on the previous render.
fn paw(t: f64) -> (XY, f64) {
    const REST: XY = (1060.,520.);
    let mut previous = (0.,REST);
    for &(at,i) in &REPLIES {
        let p=pad(i);
        if at-previous.0 > 2. {
            if t < at-0.52 {
                if previous.1==REST { return (REST,0.); }
                let v=((t-previous.0)/0.42).clamp(0.,1.);
                let a=ease(v);
                return ((previous.1.0*(1.-a)+REST.0*a, previous.1.1*(1.-a)+REST.1*a-38.*(PI*v).sin()),1.-a);
            }
            previous=(at-0.52,REST);
        }
        if t <= at {
            let v=((t-previous.0)/(at-previous.0)).clamp(0.,1.);
            let a=ease(v);
            let lift = (at-previous.0).min(0.5)*93.*(PI*v).sin();
            return ((previous.1.0*(1.-a)+p.0*a,previous.1.1*(1.-a)+p.1*a-lift),
                if previous.1==REST { a } else { 1. });
        }
        previous=(at,p);
    }
    let v=((t-previous.0)/0.42).clamp(0.,1.);
    let a=ease(v);
    ((previous.1.0*(1.-a)+REST.0*a, previous.1.1*(1.-a)+REST.1*a-34.*(PI*v).sin()),1.-a)
}

fn tail(d: &mut Canvas<'_>, room: &Room) {
    let delayed=paw(room.t-0.17).1;
    let sweep=26.*(room.t*TAU/8.-0.65).sin()*room.energy;
    let tip=(1161.+sweep+26.*delayed,222.-12.*delayed+11.*(room.t*PI).cos());
    let spine=|v: f64| {
        let u=1.-v;
        (u.powi(3)*1023.+3.*u*u*v*1241.+3.*u*v*v*1327.+v.powi(3)*tip.0,
         u.powi(3)*511.+3.*u*u*v*460.+3.*u*v*v*154.+v.powi(3)*tip.1)
    };
    let path: [_; 49]=std::array::from_fn(|i|spine(i as f64/48.));
    d.path(INK,&path,64.);
    d.dot(INK,tip.0,tip.1,32.);
    d.path(FUR,&path,55.);
    for i in [8,17,26,34] { d.path(STRIPE,&path[i..i+4],55.); }
    d.path(BIB,&path[41..],55.);
    d.dot(BIB,tip.0,tip.1,27.5);
    d.path(APRICOT,&path[4..26],3.);
}

fn ear(d: &mut Canvas<'_>, right: bool, phase: f64) {
    d.c.save();
    d.c.translate(if right {80.} else {-87.},-65.);
    d.c.rotate(phase);
    if right { d.c.scale(-1.,1.); }
    shape(d,FUR,5.,(-29.,36.),&[
        [-44.,-17.,-49.,-72.,-38.,-90.],[-27.,-102.,20.,-58.,50.,-7.],[35.,19.,1.,44.,-29.,36.],
    ]);
    shape(d,PLUM,0.,(-25.,13.),&[
        [-33.,-18.,-35.,-50.,-31.,-71.],[-20.,-69.,12.,-28.,20.,-8.],
    ]);
    d.path("#df7e6a",&[(-21.,-26.),(-30.,-62.),(2.,-24.),(-6.,-20.),(-10.,-6.)],0.);
    d.path(BIB,&[(-18.,13.),(-29.,-13.),(-17.,-6.),(-20.,-22.),(-5.,-13.),(5.,-30.),(11.,-2.)],0.);
    d.c.restore();
}

fn face(d: &mut Canvas<'_>, room: &Room, look: f64, press: f64, bob: f64) {
    let t=room.t;
    let flick=(pulse(t,2.77,0.27)-pulse(t,2.94,0.2)+pulse(t,10.8,0.24))*room.energy;
    ear(d,false,-0.13+0.18*flick);
    ear(d,true,0.11-0.11*flick+0.06*bob);
    shape(d,FUR,5.,(-118.,9.),&[
        [-118.,-67.,-91.,-104.,-14.,-104.],[69.,-110.,110.,-79.,117.,-2.],
        [146.,79.,68.,99.,-10.,100.],[-92.,102.,-147.,66.,-118.,9.],
    ]);
    shape(d,APRICOT,0.,(-116.,4.),&[
        [-110.,-52.,-97.,-87.,-26.,-97.],[-60.,-52.,-39.,25.,-71.,65.],
        [-104.,85.,-138.,37.,-116.,4.],
    ]);
    shape(d,BIB,0.,(-115.,38.),&[
        [-102.,20.,-74.,35.,-50.,21.],[-39.,7.,-30.,-16.,-15.,-14.],
        [8.,-14.,8.,27.,56.,29.],[86.,30.,99.,42.,108.,48.],
        [94.,93.,-86.,132.,-115.,38.],
    ]);
    for (x,w,h) in [(-50.,13.,39.),(-18.,19.,57.),(22.,15.,42.)] {
        let y=if x< -40. {-97.} else {-102.};
        shape(d,STRIPE,0.,(x-w,y+3.),&[
            [x-w*0.57,y+23.,x-2.,y+h,x+6.,y+h],
            [x+12.,y+h-2.,x+7.,y+17.,x+w,y+3.],
        ]);
    }
    for dir in [-1.,1.] {
        d.path(STRIPE,&[(114.*dir,-23.),(86.*dir,-18.),(117.*dir,-6.)],0.);
        d.path(STRIPE,&[(120.*dir,-1.),(87.*dir,12.),(122.*dir,15.)],0.);
        d.path(STRIPE,&[(120.*dir,26.),(89.*dir,30.),(118.*dir,39.)],0.);
    }
    let blink = [3.42,7.77,11.44,15.78].into_iter()
        .map(|at|pulse(t,at,0.22)).fold(0.,f64::max);
    let gaze=paw((t+0.15).min(16.)).1;
    let eyes = (1.-blink*1.6).max(0.02);
    for (x,y) in [(-67.,-3.),(42.,-1.)] {
        let x=x+look*7.;
        let height=(19.+3.7*gaze)*eyes;
        oval(d,INK,(x,y),20.,height+2.,0.);
        if eyes>0.13 {
            oval(d,"#bc8748",(x,y+1.),16.7,height,0.);
            oval(d,HONEY,(x,y+6.*eyes),14.,height*0.59,0.);
            let px=x-6.+12.*look;
            oval(d,INK,(px,y+3.*eyes),8.6+2.*gaze,height*0.87,0.);
            d.dot(CREAM,px-4.,y-height*0.36,4.1*eyes);
            d.dot(CREAM,px+4.,y+height*0.35,1.8*eyes);
        }
        arc(d,INK,4.,(x-22.,y),[x-12.,y-24.*eyes,x+11.,y-29.*eyes,x+21.,y]);
        arc(d,STRIPE,4.,(x-16.,y-31.),[x-10.,y-37.,x+2.,y-36.,x+10.,y-33.]);
    }
    let nose=-16.+9.*look;
    oval(d,"#f7b487",(-76.,25.),18.,6.,0.);
    oval(d,"#f7b487",(58.,28.),18.,6.,0.);
    d.path(INK,&[(nose-9.,21.),(nose+9.,21.),(nose,31.)],0.);
    d.path("#eb8470",&[(nose-6.,22.),(nose+5.,22.),(nose,26.)],0.);
    for side in [-1.,1.] {
        arc(d,INK,3.,(nose,30.),[nose,43.+press*3.,nose+19.*side,45.,nose+22.*side,36.]);
        for i in 0..3 {
            let y=32.+i as f64*7.;
            let tip=side*(155.+9.*i as f64);
            arc(d,INK,1.8,(nose+side*54.,y),[side*87.,y-7.,tip*0.87,y-5.,tip,y+11.*(i as f64-1.)]);
            d.dot(STRIPE,nose+side*(35.+4.*(i%2) as f64),y,1.6);
        }
    }
}

fn cat(d: &mut Canvas<'_>, room: &Room) {
    let t=room.t;
    let anticipation=paw((t+0.16).min(16.)).1;
    let (pos,press)=paw(t);
    let follow=paw(t-0.083).0;
    let bob=room.energy*(1.9*(t*PI).sin()+room.bass*4.);
    let lean=(follow.0-1060.)*0.16 + 28.*anticipation;
    tail(d,room);
    shape(d,FUR,6.,(806.,543.),&[
        [820.,385.,865.,325.,1014.+lean*0.4,371.],
        [1116.+lean*0.5,402.,1111.,468.,1157.,552.],
    ]);
    shape(d,BIB,0.,(846.,546.),&[
        [835.,448.,870.,394.,948.+lean,402.],[1002.,477.,973.,501.,1006.,542.],
    ]);
    d.c.save();
    d.c.translate(929.+lean,321.+bob+8.*press);
    d.c.rotate(-0.09+0.14*anticipation+0.024*(t*PI*0.5).sin());
    shape(d,TEAL,4.,(-89.,69.),&[
        [-41.,96.,48.,104.,89.,69.],[134.,110.,57.,137.,-13.,125.],
        [-88.,120.,-109.,99.,-89.,69.],
    ]);
    arc(d,GREEN,3.,(-76.,96.),[-42.,112.,5.,121.,64.,105.]);
    let bell=-14.+4.*(t*PI).cos()+(pos.0-follow.0)*0.041;
    d.dot(INK,bell,126.,17.);
    d.dot(APRICOT,bell,125.,14.);
    d.dot(HONEY,bell-2.,121.,11.);
    d.path(INK,&[(bell-11.,128.),(bell+12.,128.)],3.);
    d.dot(INK,bell,131.,3.);
    let look=(0.2 + 0.18*(t%8.)/8. + 0.59*anticipation+(pos.0-1060.)*0.0007).clamp(0.,1.);
    face(d,room,look,press,bob*0.15);
    d.c.restore();
}

fn paws(d: &mut Canvas<'_>, room: &Room) {
    let ((x,y),reach)=paw(room.t);
    let press=REPLIES.iter().map(|&(at,_)|pulse(room.t,at,0.13)).fold(0.,f64::max);
    let shoulder=(1026.+reach*22.+0.21*(x-1060.),454.);
    let tip=(x,y-14.+press*4.);
    let line=[shoulder.0+22.,471.,x+11.,tip.1-41.,tip.0,tip.1];
    let shadow=[line[0],line[1]+11.,line[2],line[3]+11.,line[4],line[5]+11.];
    d.c.save();
    d.c.set_global_alpha(0.35);
    arc(d,INK,55.,(shoulder.0,shoulder.1+11.),shadow);
    oval(d,INK,(x,tip.1+11.),34.,23.,0.);
    d.c.restore();
    arc(d,INK,55.,shoulder,line);
    arc(d,FUR,48.,shoulder,line);
    // The paw touches the cap while the elbow continues into the downstroke.
    for i in 0..2 {
        let v=0.31+i as f64*0.19;
        let u=1.-v;
        let at=|q:f64,a:f64,b:f64,c:f64|u*u*u*q+3.*u*u*v*a+3.*u*v*v*b+v*v*v*c;
        let a=at(shoulder.0,line[0],line[2],line[4]);
        let b=at(shoulder.1,line[1],line[3],line[5]);
        d.path(STRIPE,&[(a+16.,b-7.),(a-13.,b),(a+15.,b+4.)],0.);
    }
    for (x,y,scale) in [(834.,509.,1.),(x,tip.1,1.+0.12*press)] {
        oval(d,BIB,(x,y),33.*scale,21./scale,4.);
        for dx in [-10.,9.] {
            arc(d,STRIPE,2.1,(x+dx,y+18.),[x+dx-2.,y+14.,x+dx-2.,y+10.,x+dx+2.,y+7.]);
        }
    }
}

fn notebook(d: &mut Canvas<'_>, s: &Studio, room: &Room) {
    d.path(VELVET,&[(193.,554.),(605.,556.),(653.,781.),(160.,802.)],0.);
    d.path(INK,&[(178.,543.),(608.,538.),(634.,774.),(141.,789.)],0.);
    d.path("#c98553",&[(182.,541.),(603.,539.),(631.,767.),(148.,778.)],0.);
    d.path("#f5d493",&[(184.,539.),(600.,537.),(627.,759.),(149.,772.)],0.);
    d.path(CREAM,&[(185.,540.),(597.,535.),(618.,738.),(162.,749.)],0.);
    for i in 0..18 {
        let q = i as f64/17.;
        let x=186.-26.*q;
        let y=551.+193.*q;
        d.dot(PLUM,x+9.,y,3.8);
        arc(d,INK,2.4,(x+9.,y),[x+6.,y-7.,x-11.,y-6.,x-11.,y+3.]);
    }

    // Pitch edits and microtiming are shared with the take. The step stores
    // a grid position, whereas the attack list contains the swung onset.
    let attacks=model::list(&s.score["transcription"]["attacks"]);
    let steps=model::list(&s.score["transcription"]["steps"]);
    let phrase=(room.t>=8.) as usize;
    let mut last=(8.*phrase as f64,232.,592.+84.*phrase as f64);
    let mut next=None;
    for row in 0..2 {
        let y=592.+row as f64*84.;
        for j in 0..5 {
            let at=y+8.*(j as f64-2.);
            d.path("#b88865",&[(196.,at),(572.,at-6.)],1.);
        }
        arc(d,WOOD,2.8,(209.,y+26.),[240.,y-4.,194.,y-15.,218.,y-37.]);
        arc(d,WOOD,2.8,(218.,y-37.),[241.,y-16.,181.,y-12.,212.,y+12.]);
        d.dot(WOOD,208.,y+25.,4.);
        for i in 0..32 {
            let step=row*32+i;
            let Some(midi)=model::pitch(&s.score,step) else { continue; };
            let beat=step as f64*0.25;
            let grid=steps.get(step).and_then(|v|v["sample"].as_u64())
                .unwrap_or_else(||s.time.sample(beat) as u64);
            let first=attacks.partition_point(|v|v.as_u64().unwrap_or(0)<grid);
            let span=(s.time.exact(beat+1.)-s.time.exact(beat)).max(1.);
            let offset=attacks.get(first).and_then(|v|v.as_u64())
                .map(|v|v.saturating_sub(grid) as f64/span).filter(|v|*v<0.125).unwrap_or(0.);
            let at=beat+offset;
            let x=233.+(at-row as f64*8.)*42.;
            // B4 sits on the middle line of the treble staff.
            let degree=(midi/12) as i32*7+[0,0,1,1,2,3,3,4,4,5,5,6][(midi%12) as usize];
            let dy=4.*(41-degree) as f64;
            let y=y-(x-196.)*6./376.+dy.clamp(-28.,28.);
            if room.t<at {
                if row==phrase {next=Some((at,x,y));}
                break;
            }
            if row==phrase {last=(at,x,y);}
            let u=ease((room.t-at)/0.17);
            if dy.abs()>=24. { d.path(PLUM,&[(x-8.,y),(x+8.,y)],1.2); }
            oval(d,PLUM,(x,y),6.,4.7,0.);
            d.path(PLUM,&[(x+5.,y),(x+5.,y-27.*u)],2.);
            arc(d,PLUM,1.9,(x+5.,y-27.*u),[x+14.,y-24.*u,x+15.,y-22.*u,x+12.,y-16.*u]);
        }
    }

    let complete=ease((room.t%8.-5.58)/0.38);
    let (a,x0,y0)=last;
    let (b,x1,y1)=next.unwrap_or(last);
    let travel=if b>a { ease((room.t-a-0.18)/(b-a-0.18).max(0.01)) } else {0.};
    let mark=((room.t-a)/0.33).clamp(0.,1.);
    let x=x0+(x1-x0)*travel+4.4*(mark*PI).sin()+19.*complete;
    let y=y0+(y1-y0)*travel-22.*pulse(mark,0.50,0.44)-19.*complete;
    let tilt=0.43+0.07*(room.t*4.).sin()+0.16*complete;

    d.c.save();
    d.c.translate(x,y);
    d.c.rotate(tilt);
    d.path(INK,&[(0.,0.),(-8.,-23.),(-8.,-201.),(8.,-201.),(8.,-23.)],0.);
    d.path(APRICOT,&[(0.,-4.),(-6.,-24.),(6.,-24.)],0.);
    d.rect("#f1ac55",-6.,-182.,12.,160.,0.);
    d.rect(CREAM,-5.,-182.,3.,160.,0.);
    d.rect(COPPER,3.,-182.,3.,160.,0.);
    d.rect("#abb6a2",-7.,-190.,14.,14.,1.);
    d.rect("#e27669",-7.,-201.,14.,11.,3.);
    d.c.restore();

    // A thumb and index finger close on the shaft while the cuff pivots
    // around the desk edge. The graphite tip and the latest note coincide.
    d.c.save();
    d.c.translate(x+20.,y-38.);
    let shadows = [
        [-16.,-28.,0.,-49.,22.,-41.],[54.,-38.,70.,-20.,80.,-5.],
        [97.,5.,101.,31.,108.,46.],[118.,63.,139.,74.,156.,94.],
        [129.,130.,90.,128.,60.,105.],[46.,63.,18.,45.,24.,16.],
    ];
    shape(d,"#c07250",4.,(2.,2.),&shadows);
    shape(d,"#f5ac77",3.,(-4.,-9.),&[
        [-22.,-28.,-3.,-40.,14.,-41.],[45.,-42.,63.,-21.,76.,-1.],
        [56.,-18.,29.,-23.,21.,-20.],[4.,-19.,12.,-7.,-4.,-9.],
    ]);
    shape(d,"#e69b68",3.,(-1.,15.),&[
        [-14.,-5.,0.,-14.,14.,-17.],[34.,-18.,42.,-9.,55.,1.],
        [41.,14.,35.,18.,19.,23.],[11.,28.,5.,26.,-1.,15.],
    ]);
    oval(d,"#ffc5a0",(8.,4.),7.,10.,0.);
    arc(d,WOOD,2.8,(19.,30.),[37.,18.,46.,26.,57.,10.]);
    arc(d,WOOD,2.8,(31.,47.),[40.,38.,55.,42.,66.,29.]);
    arc(d,APRICOT,5.,(78.,2.),[101.,22.,90.,45.,117.,55.]);
    d.c.translate(96.,79.);
    d.c.rotate(-0.36+0.3*ease((x-310.)/161.));
    d.rect(INK,-75.,-18.,162.,371.,32.);
    d.rect("#9a413c",-69.,-15.,150.,369.,29.);
    d.rect("#c75e46",-66.,-21.,144.,48.,11.);
    for j in 0..14 {
        let x=-59.+j as f64*10.;
        d.path(PLUM,&[(x,-17.),(x-1.,22.)],2.7);
    }
    arc(d,PLUM,6.,(-63.,45.),[-13.,33.,-10.,72.,11.,88.]);
    arc(d,WOOD,9.,(-58.,65.),[3.,54.,6.,104.,33.,112.]);
    d.c.restore();
}

pub(super) fn draw(d: &mut Canvas<'_>, s: &Studio, shot: &Shot) {
    let room=Room::new(s);
    d.hit(Action::Deck(Op::Live(8)),142.,0.,372.,427.);
    d.hit(Action::Deck(Op::Live(9)),1138.,0.,302.,486.);
    d.c.save();
    d.c.begin_path(); d.c.rect(0.,0.,1440.,810.); d.c.clip();
    window(d,&room);
    vines(d);
    table(d,&room);
    cat(d,&room);
    sampler(d,s,shot,&room);
    paws(d,&room);
    coffee(d,&room);
    notebook(d,s,&room);
    d.c.restore();
}
