//! Sweeping the floor becomes sweeping a pick. The last beat restores the
//! original prop, but its owner has kept the stage pose. All motion samples
//! the project clock directly, including the delayed cloth and jaw motion.
use super::*;
use std::f64::consts::{PI, TAU};

type Pt = (f64,f64);
const INK: &str = "#0e1020";
const IRON: &str = "#23243d";
const VIOLET: &str = "#44375e";
const INDIGO: &str = "#25255a";
const BLUE: &str = "#254ad9";
const ARC: &str = "#56dce9";
const MINT: &str = "#a3fdd1";
const BONE: &str = "#ffebbd";
const SHADE: &str = "#b2968d";
const WHITE: &str = "#fff8de";
const FIRE: &str = "#ff5a29";
const RED: &str = "#cc2245";
const WINE: &str = "#751c3c";
const AMBER: &str = "#ffbd41";

fn salt(i: usize) -> f64 {
    let v=(i as u32).wrapping_mul(0x9e37_79b9);
    let u=(v^(v>>16)).wrapping_mul(0x7feb_352d);
    (u^(u>>15)) as f64/u32::MAX as f64
}
fn add(a: Pt, b: Pt) -> Pt { (a.0+b.0,a.1+b.1) }
fn rotate(a: Pt, theta: f64) -> Pt {
    let (s,c)=theta.sin_cos();
    (a.0*c-a.1*s,a.0*s+a.1*c)
}
fn lerp(a: f64, b: f64, u: f64) -> f64 { a+(b-a)*u }
fn smooth(x: f64) -> f64 {
    let v=x.clamp(0.,1.);
    v*v*(3.-2.*v)
}
fn struck(t: f64, start: f64, span: f64) -> f64 {
    if t<start { 0. } else { (1.-(t-start)/span).max(0.).powi(2) }
}
fn stroke(d: &mut Canvas<'_>, col: &str, w: f64) {
    d.c.set_stroke_color(col); d.c.set_stroke_width(w); d.c.stroke();
}
fn shape(d: &mut Canvas<'_>, col: &str, outline: f64, p: Pt, path: &[[f64;6]]) {
    d.c.begin_path(); d.c.move_to(p.0,p.1);
    for &[a,b,c,e,x,y] in path { d.c.bezier_curve_to(a,b,c,e,x,y); }
    d.c.close_path(); d.c.set_fill_color(col); d.c.fill();
    if outline>0. { stroke(d,INK,outline); }
}
fn arc(d: &mut Canvas<'_>, col: &str, w: f64, p: Pt, q: [f64;6]) {
    d.c.begin_path(); d.c.move_to(p.0,p.1);
    d.c.bezier_curve_to(q[0],q[1],q[2],q[3],q[4],q[5]);
    stroke(d,col,w);
}
fn oval(d: &mut Canvas<'_>, col: &str, p: Pt, rx: f64, ry: f64, angle: f64) {
    d.c.begin_path(); d.c.ellipse(p.0,p.1,rx,ry,angle,0.,TAU);
    d.c.set_fill_color(col); d.c.fill();
}
fn enamel(d: &mut Canvas<'_>, r: Rect, radius: f64, colors: &[(f32,&str)]) {
    d.c.begin_path(); d.c.rounded_rect(r.x,r.y,r.width,r.height,radius);
    d.c.fill_linear_gradient(colors,r.x,r.y,r.x,r.bottom());
}
fn flash(d: &mut Canvas<'_>, x: f64, y: f64, r: f64, col: &str) {
    d.path(col,&[(x-r,y),(x-r*0.12,y-r*0.12),(x,y-r*1.25),(x+r*0.12,y-r*0.12),
        (x+r,y),(x+r*0.12,y+r*0.12),(x,y+r*1.25),(x-r*0.12,y+r*0.12)],0.);
}

struct Band {
    t: f64,
    electric: bool,
    fire: bool,
    energy: f64,
    orbit: f64,
    level: [f64;5],
    clack: f64,
    accent: f64,
    pick: f64,
    fret: f64,
    string: usize,
    muted: [bool;5],
}

impl Band {
    fn new(s: &Studio, shot: &Shot) -> Self {
        let t=s.time.beat(s.frame).rem_euclid(24.);
        let level=s.mix.levels[s.frame as usize].map(f64::from);
        let clack=[0.58,1.,1.58,2.58,3.,3.58,5.,7.,9.,11.,12.58,13.,14.58,15.58,17.,19.,21.58]
            .into_iter().map(|at| struck(t,at,0.28)).fold(0.,f64::max);
        let accent=[4.,8.,12.,13.58,15.,16.,20.,20.58,21.,22.].into_iter()
            .map(|at| struck(t,at,0.51)).fold(0.,f64::max);
        // Use the written shuffle offsets. Scan the current bar for the
        // latest sounding note, including any pads the player has changed.
        let bar=s.time.step(s.frame) as usize/16;
        let mut pick=0.;
        let mut note=64;
        for i in 0..16 {
            let at=i as f64*0.25+[0.,0.04,0.08,0.04][i%4];
            if shot.cells[3][i]==0 || at>t%4. { continue; }
            note=model::pitch(&s.score,bar*16+i).unwrap_or(64);
            let dir=if i%4==0 {1.} else {-1.};
            pick=dir*struck(t%4.,at,0.37);
        }
        let (open,string)=if note>=64 {(64,0)} else if note>=59 {(59,1)}
            else if note>=55 {(55,2)} else {(50,3)};
        let fret=(note as f64-open as f64).clamp(0.,16.);
        let muted=CHANNELS.map(|key|s.score["mute"][key]==true);
        let clack=if muted[4] {0.} else {clack*(0.6+0.6*level[4])};
        Self {
            t, electric: (4.0..22.).contains(&t), fire: (16.0..22.).contains(&t),
            energy: 0.37+1.26*s.live_param(9), orbit: s.live_param(8)-0.5,
            level, clack, accent, pick: if muted[3] {0.} else {pick}, fret, string, muted,
        }
    }
}

fn fret_position(fret: f64) -> f64 { -46.+440.*(-fret/12.).exp2() }

struct Pose {
    hip: Pt,
    skull: Pt,
    tilt: f64,
    neck: f64,
    swing: f64,
    width: f64,
    body: Pt,
    angle: f64,
    left: Pt,
    right: Pt,
}

impl Pose {
    fn new(b: &Band) -> Self {
        let t=b.t;
        let sweep=(PI*t).sin();
        let change=smooth((t-2.57)/1.34);
        let solo=smooth((t-7.5)/0.88)-smooth((t-11.52)/0.48);
        let end=smooth((t-21.62)/0.39);
        let bob=(TAU*t).cos();
        let recoil=b.energy*(0.6*b.accent+0.32*b.level[0]);
        let tilt=lerp(-0.15+0.095*sweep,0.048+0.13*sweep+0.13*solo-0.18*end,change)+0.05*recoil;
        let hip=(665.+sweep*18.+b.orbit*38.,502.+lerp(0.,-23.,change)+14.*recoil-6.*bob);
        let skull=add(hip,rotate((0.,-323.+13.*bob+8.*recoil),tilt));
        let neck=tilt+lerp(0.23+0.03*bob,0.12*(TAU*t-0.38).cos()-0.25*end,change)
            +0.19*recoil+0.11*b.clack;
        let swing=0.16*(PI*t-0.63).sin()+0.18*(TAU*t-0.84).cos();
        let width=lerp(117.,228.+17.*sweep,change);
        let body=(lerp(543.+87.*sweep,hip.0-75.+20.*sweep,change),
            lerp(632.,hip.1-20.+16.*bob-30.*end,change));
        let angle=lerp(-1.06+0.12*sweep,-0.295+0.104*sweep-0.24*solo-0.17*recoil-0.34*end,change);
        // On the last chord the hands grip the shaft in the same wide stance.
        let left=add(body,rotate((17.,if t>=22. {0.} else {lerp(0.,5.+29.*b.pick+7.*bob,change)}),angle));
        let contact=fret_position((b.fret-0.48).max(0.)).min(375.);
        let right=add(body,rotate((lerp(272.,contact,change),if t>=22. {0.} else {17.*change}),angle));
        Self { hip, skull, tilt, neck, swing, width, body, angle, left, right }
    }
    fn torso(&self,p: Pt) -> Pt { add(self.hip,rotate(p,self.tilt)) }
}

// The lens cuts on the three tutti attacks. Remap action locations before
// entering the art transform, so even the insert remains a live instrument.
struct Lens { focus: Pt, zoom: f64, roll: f64 }
impl Lens {
    fn new(b: &Band, p: &Pose) -> Self {
        let (focus,zoom,roll) = if (12.0..13.58).contains(&b.t) {
            (p.left,2.12,-0.13)
        } else if (13.58..15.).contains(&b.t) {
            (p.right,2.36,0.18)
        } else if (15.0..16.).contains(&b.t) {
            (p.skull,2.43,-0.09)
        } else {
            ((673.-b.orbit*48.,407.),1.+b.accent*0.035,0.014*p.swing)
        };
        Self {focus,zoom,roll}
    }
    fn enter(&self,d: &mut Canvas<'_>) {
        d.c.translate(662.,407.); d.c.rotate(self.roll); d.c.scale(self.zoom,self.zoom);
        d.c.translate(-self.focus.0,-self.focus.1);
    }
    fn project(&self,p: Pt) -> Pt {
        let (x,y)=rotate((p.0-self.focus.0,p.1-self.focus.1),self.roll);
        (662.+self.zoom*x,407.+self.zoom*y)
    }
    fn hit(&self,d: &mut Canvas<'_>, action: Action, p: Pt, r: f64) -> bool {
        let (x,y)=self.project(p);
        let half=r*self.zoom;
        let left=(x-half).max(90.);
        let top=(y-half).max(0.);
        let w=(x+half).min(1100.)-left;
        let h=(y+half).min(810.)-top;
        w>4. && h>4. && d.hit(action,left,top,w,h)
    }
}

// Orthographic two-joint solve. The projected elbow shortens towards the
// viewer as the wrist approaches the shoulder. Feet and hands stay planted.
fn joint(a: Pt, b: Pt, len: f64, side: f64) -> Pt {
    let v=(b.0-a.0,b.1-a.1);
    let r=v.0.hypot(v.1).max(0.01);
    let h=(len*len-r*r*0.25).max(0.).sqrt().min(0.78*r+19.)*side/r;
    ((a.0+b.0)*0.5-v.1*h,(a.1+b.1)*0.5+v.0*h)
}

fn bone(d: &mut Canvas<'_>, a: Pt, b: Pt, r: f64) {
    let v=(b.0-a.0,b.1-a.1);
    let l=v.0.hypot(v.1);
    d.c.save();
    d.c.translate(a.0,a.1);
    d.c.rotate(v.1.atan2(v.0));
    shape(d,BONE,4.2,(-r,0.),&[
        [-1.4*r,-2.*r,r,-1.7*r,1.58*r,-r],
        [0.26*l,-0.4*r,0.74*l,-0.4*r,l-1.6*r,-r],
        [l-r,-1.7*r,l+1.4*r,-2.*r,l+r,0.],
        [l+1.4*r,1.7*r,l-r,1.7*r,l-1.6*r,r],
        [0.76*l,0.62*r,0.27*l,0.37*r,1.45*r,r],
        [r,1.66*r,-1.5*r,1.7*r,-r,0.],
    ]);
    shape(d,SHADE,0.,(-r,0.),&[
        [r,0.72*r,l-r,-0.05*r,l+r,0.5*r],
        [l+r,1.5*r,l-r,1.4*r,l-1.6*r,0.81*r],
        [0.8*l,0.4*r,0.28*l,0.33*r,1.4*r,0.8*r],
        [r,1.46*r,-r,1.5*r,-r,0.],
    ]);
    arc(d,WHITE,0.34*r,(0.,-0.8*r),[r,-0.9*r,2.*r,-0.38*r,l*0.57,-0.35*r]);
    d.c.restore();
}

fn limb(d: &mut Canvas<'_>, base: Pt, goal: Pt, leg: bool, side: f64) {
    let k=joint(base,goal,if leg {164.} else {172.},side);
    let v=(goal.0-k.0,goal.1-k.1);
    let theta=v.1.atan2(v.0);
    let r=if leg {15.} else {11.6};
    bone(d,base,k,r);
    for f in [-1.,1.] {
        bone(d,add(k,rotate((0.,f*0.74*r),theta)),
            add(goal,rotate((-3.,f*0.46*r),theta)),if f<0. {r*0.62} else {r*0.43});
    }
    d.dot(INK,k.0,k.1,r*1.35);
    oval(d,BONE,k,r*1.06,r*0.91,theta);
    oval(d,WHITE,add(k,(-4.,-4.)),r*0.5,r*0.29,-0.45);
    if !leg {
        d.c.save();
        d.c.translate(goal.0,goal.1); d.c.rotate(theta);
        d.rect(INK,-43.,-20.,34.,40.,7.);
        d.rect(IRON,-40.,-17.,27.,34.,5.);
        for t in [-10.,0.,10.] {
            d.path(SHADE,&[(-33.,t),(-27.,t-5.),(-21.,t),(-27.,t+5.)],0.);
            d.path(WHITE,&[(-33.,t),(-27.,t-5.),(-26.,t)],0.);
        }
        d.c.restore();
    }
}

fn boots(d: &mut Canvas<'_>, p: &Pose) {
    for f in [-1.,1.] {
        let foot=(p.hip.0+f*p.width,691.);
        limb(d,p.torso((f*47.,7.)),foot,true,-f);
        d.c.save(); d.c.translate(foot.0,foot.1); d.c.scale(f,1.);
        shape(d,IRON,6.,(-29.,48.),&[
            [-36.,22.,-28.,0.,-35.,-39.],[-12.,-30.,6.,-31.,24.,-43.],
            [27.,21.,95.,-4.,81.,48.],[46.,55.,1.,49.,-29.,48.],
        ]);
        d.rect(INK,-34.,37.,119.,19.,6.);
        d.rect(SHADE,-30.,37.,111.,4.,2.);
        d.path(INK,&[(-31.,-15.),(22.,-26.),(29.,-8.),(-32.,-1.)],0.);
        d.path(AMBER,&[(-3.,-21.),(11.,-23.),(17.,-11.),(-1.,-7.),(-3.,-21.)],3.);
        d.path(VIOLET,&[(-27.,7.),(8.,6.),(22.,32.),(-27.,32.)],0.);
        arc(d,SHADE,4.,(42.,12.),[57.,11.,67.,17.,70.,24.]);
        for i in 0..3 {
            let x=i as f64*7.;
            d.path(BONE,&[(15.+x,3.+x),(29.+x,1.+x)],3.);
        }
        d.c.restore();
    }
}

fn chest(d: &mut Canvas<'_>, p: &Pose, b: &Band) {
    d.c.save(); d.c.translate(p.hip.0,p.hip.1); d.c.rotate(p.tilt);
    d.rect(INK,-13.,-259.,26.,269.,10.);
    for i in 0..17 {
        let y=-(i as f64)*15.;
        let x=2.2*(i as f64*0.38+p.swing).cos();
        d.rect(SHADE,x-16.,y-9.,32.,12.,4.);
        d.rect(BONE,x-8.,y-9.,24.,10.,4.);
    }
    for f in [-1.,1.] {
        d.c.save(); d.c.scale(f,1.);
        shape(d,BONE,5.,(0.,-12.),&[
            [26.,-15.,64.,-52.,73.,-26.],[79.,-11.,54.,7.,48.,29.],
            [46.,47.,18.,45.,0.,29.],[5.,21.,5.,8.,0.,-12.],
        ]);
        oval(d,INK,(29.,19.),12.,15.,-0.3);
        arc(d,SHADE,7.,(64.,-19.),[58.,-10.,46.,-15.,35.,-5.]);
        for i in (0..5).rev() {
            let y= -174.+i as f64*20.;
            let w=[75.,93.,100.,92.,76.][i]+b.level[1]*9.;
            let h=[16.,16.,12.,2.,-7.][i];
            let seg=[w*0.46,y-17.,w+10.,y-12.,w,y+26.];
            let front=[w*0.96,y+40.,w*0.65,y+36.,8.,y+h];
            for (col,r) in [(INK,19.),(SHADE,12.)] {
                arc(d,col,r,(4.,y),seg);
                arc(d,col,r,(w,y+26.),front);
            }
            arc(d,BONE,10.,(w,y+24.),front);
            arc(d,WHITE,3.,(w-1.,y+21.),[w-2.,y+33.,w*0.68,y+31.,11.,y-3.+h]);
        }
        bone(d,(8.,-181.),(96.,-192.),10.);
        d.c.restore();
    }
    shape(d,BONE,5.,(-15.,-186.),&[
        [-6.,-199.,8.,-193.,17.,-188.],[13.,-166.,17.,-134.,4.,-97.],
        [-12.,-108.,-10.,-159.,-15.,-186.],
    ]);
    d.c.restore();
}

fn skull(d: &mut Canvas<'_>, p: &Pose, b: &Band, hot: bool) {
    let rage=if b.electric {1.} else {0.};
    let jaw=4.+(10.*b.clack+26.*b.level[3]*rage+6.*b.accent)*b.energy.min(1.3);
    let glance=if b.t>=22. {-7.} else {3.+3.*(PI*b.t).sin()};
    let light=if b.fire {AMBER} else {ARC};
    d.c.save(); d.c.translate(p.skull.0,p.skull.1); d.c.rotate(p.neck);
    // Cloth trails the head by a fraction of a beat.
    for i in [0.,1.] {
        let k= -103.-i*38.;
        let y= -31.+i*26.+34.*p.swing;
        shape(d,if i==0. {WINE} else {RED},5.,(-62.,-40.),&[
            [-108.,y-58.,k-44.,y-25.,k-75.,y-35.],
            [k-58.,y-16.,k-34.,y-24.,k-23.,y+1.],
            [k-45.,y+7.,-103.,y-25.,-66.,-21.],
        ]);
        arc(d,FIRE,4.,(-80.,-37.),[-106.,y-28.,k-33.,y-22.,k-45.,y-27.]);
    }
    shape(d,INK,4.,(-60.,21.),&[
        [-56.,44.,-55.,85.+jaw,3.,87.+jaw],
        [49.,90.+jaw,52.,63.,61.,17.],[42.,-6.,-50.,2.,-60.,21.],
    ]);
    d.c.save(); d.c.translate(1.,jaw);
    shape(d,SHADE,5.,(-57.,24.),&[
        [-57.,51.,-49.,94.,8.,88.],[37.,87.,52.,76.,55.,27.],
        [32.,81.,-36.,79.,-57.,24.],
    ]);
    arc(d,BONE,11.,(-36.,66.),[-18.,86.,26.,84.,41.,66.]);
    for i in -3..=3 {
        let x=i as f64*10.8;
        d.rect(BONE,x-4.,59.-x*x*0.006,9.,12.,3.);
    }
    d.c.restore();
    shape(d,if hot {WHITE} else {BONE},6.,(0.,-88.),&[
        [66.,-93.,94.,-35.,67.,10.],[88.,35.,56.,46.,41.,40.],
        [28.,64.,-30.,66.,-43.,40.],[-67.,48.,-87.,30.,-70.,8.],
        [-102.,-42.,-56.,-94.,0.,-88.],
    ]);
    shape(d,SHADE,0.,(-71.,-28.),&[
        [-79.,-9.,-56.,8.,-60.,25.],[-54.,37.,-51.,31.,-39.,37.],
        [-46.,29.,-64.,53.,-72.,23.],[-61.,7.,-78.,-8.,-71.,-28.],
    ]);
    arc(d,WHITE,7.,(-47.,-68.),[-28.,-84.,4.,-82.,23.,-78.]);
    d.path(INK,&[(23.,-84.),(15.,-70.),(28.,-67.),(21.,-56.)],3.1);
    for i in -3..=3 {
        let x=i as f64*10.9;
        let y=42.-x*x*0.006;
        d.rect(INK,x-6.,y,12.,17.,3.);
        d.rect(WHITE,x-4.7,y-1.,9.4,15.,3.);
    }
    for f in [-1.,1.] {
        d.c.save(); d.c.scale(f,1.);
        // The socket becomes a slanted eye on the first overdriven note.
        let lid= -19.+17.*rage;
        shape(d,INK,0.,(8.,lid),&[
            [28.,lid-2.,47.,-26.,61.,-22.],[72.,14.,51.,34.,22.,24.],
            [11.,20.,5.,7.,8.,lid],
        ]);
        arc(d,SHADE,3.,(15.,lid-7.),[32.,lid-10.,44.,-34.,59.,-25.]);
        oval(d,VIOLET,(36.,15.),15.,7.,-0.34);
        if b.electric {
            flash(d,32.+glance*f,9.,9.+b.accent*7.,light);
            d.dot(WHITE,32.+glance*f,9.,3.7);
        } else {
            oval(d,MINT,(34.+glance*f,6.),6.,9.,0.);
        }
        d.path(INK,&[(1.,18.),(11.,33.),(3.,36.),(1.,33.)],0.);
        d.c.restore();
    }
    shape(d,RED,5.,(-82.,-56.),&[
        [-30.,-49.,38.,-78.,74.,-54.],[82.,-41.,83.,-33.,76.,-22.],
        [26.,-45.,-44.,-6.,-84.,-31.],[-86.,-42.,-81.,-42.,-82.,-56.],
    ]);
    arc(d,FIRE,5.,(-79.,-49.),[-34.,-37.,32.,-70.,73.,-49.]);
    d.path(BONE,&[(5.,-55.),(-8.,-40.),(2.,-41.),(-3.,-30.),(16.,-47.),(7.,-45.),(14.,-55.)],0.);
    d.c.restore();
}

fn broom(d: &mut Canvas<'_>, p: &Pose, b: &Band) {
    d.rect(INK,-83.,-11.,509.,22.,11.);
    d.rect("#b95531",-78.,-7.,500.,14.,7.);
    d.rect(AMBER,-78.,-6.,500.,6.,3.);
    d.rect(RED,368.,-10.,56.,21.,6.);
    d.c.save(); d.c.translate(-73.,0.);
    d.c.rotate(-p.angle+0.086*(PI*b.t).sin());
    d.path(INK,&[(-61.,0.),(61.,0.),(81.,46.),(-83.,46.)],0.);
    for i in 0..28 {
        let q=i as f64/27.-0.5;
        let y=40.+4.*salt(i);
        d.path([AMBER,"#c47a3e",BONE][i%3],&[(q*113.,3.),(q*151.,y)],4.);
    }
    d.rect(INK,-72.,-13.,144.,25.,8.);
    d.rect(RED,-68.,-9.,136.,16.,6.);
    d.rect(FIRE,-62.,-7.,124.,5.,2.);
    d.c.restore();
}

fn guitar(d: &mut Canvas<'_>, b: &Band) {
    // Strings are tuned E B G D A E. Measured from the bridge, the
    // distance remaining to each fret halves at every octave.
    d.path(INK,&[(-11.,-30.),(409.,-23.),(418.,23.),(-11.,30.)],0.);
    d.path(BONE,&[(18.,-26.),(411.,-19.),(408.,19.),(18.,26.)],0.);
    d.path(IRON,&[(18.,-22.),(410.,-16.),(410.,16.),(18.,22.)],0.);
    for i in 0..=19 {
        let x=fret_position(i as f64);
        d.rect(if i==0 {WHITE} else {SHADE},x-1.,-18.,if i==0 {6.} else {1.8},36.,1.);
        if [3,5,7,9,12,15,17,19].contains(&i) {
            let x=(x+fret_position((i-1) as f64))*0.5;
            if i==12 {
                for y in [-7.,7.] { d.dot(MINT,x,y,3.8); }
            } else {
                d.path(MINT,&[(x-5.,0.),(x,-5.),(x+5.,0.),(x,5.)],0.);
            }
        }
    }
    d.path(INK,&[(399.,-23.),(531.,-38.),(484.,22.),(399.,24.)],0.);
    d.path(RED,&[(403.,-19.),(520.,-32.),(480.,17.),(403.,19.)],0.);
    for i in 0..6 {
        let x=411.+i as f64*15.;
        let y= -19.-(x-402.)*0.106;
        d.rect(INK,x-2.,y-13.,5.,16.,1.);
        d.rect(BONE,x-6.,y-14.,12.,8.,3.);
        d.dot(INK,x,y+11.,6.);
        d.dot(SHADE,x,y+11.,4.);
        d.dot(WHITE,x-1.,y+9.,1.9);
        d.path(BONE,&[(399.,13.-i as f64*5.),(x,y+11.)],1.);
    }

    // Offset, double-cutaway body with a bevel, a cream guard and two
    // exposed humbuckers. All hardware sits in the same rotating space.
    let contour=[
        [-156.,-72.,-134.,-105.,-174.,-133.],[-62.,-106.,-43.,-60.,6.,-83.],
        [47.,-102.,110.,-87.,138.,-68.],[58.,-63.,44.,-24.,108.,-21.],
        [115.,-9.,109.,9.,111.,22.],[58.,19.,49.,63.,115.,59.],
        [51.,110.,33.,74.,-6.,84.],[-68.,94.,-129.,121.,-174.,134.],
        [-125.,77.,-139.,18.,-158.,4.],[-153.,-5.,-149.,-22.,-148.,-47.],
    ];
    d.c.save();d.c.translate(-4.,9.);
    shape(d,WINE,7.,(-148.,-47.),&contour);
    d.c.restore();
    shape(d,RED,6.,(-148.,-47.),&contour);
    shape(d,FIRE,0.,(-153.,-118.),&[
        [-60.,-95.,-43.,-54.,9.,-76.],[50.,-93.,78.,-83.,111.,-72.],
        [36.,-70.,-71.,-3.,-153.,-118.],
    ]);
    d.path(WINE,&[(-165.,120.),(-95.,23.),(-123.,77.),(-8.,54.),(54.,56.)],0.);
    d.path(AMBER,&[(-154.,-113.),(-84.,-87.),(-119.,-81.)],0.);
    shape(d,BONE,3.,(-96.,-45.),&[
        [-42.,-43.,18.,-41.,74.,-55.],[53.,-37.,67.,-24.,101.,-23.],
        [106.,-10.,98.,21.,99.,22.],[52.,23.,31.,32.,57.,66.],
        [-23.,44.,-55.,61.,-96.,65.],[-73.,40.,-29.,-23.,-96.,-45.],
    ]);
    d.path(INK,&[(-103.,-27.),(-73.,-27.),(-73.,27.),(-103.,27.)],0.);
    for x in [-46.,-7.,55.] {
        let w=if x< -30. {15.} else {25.};
        d.rect(INK,x-w/2.,-30.,w,60.,3.);
        d.rect(if x< -30. {SHADE} else {VIOLET},x-w/2.+2.,-28.,w*0.5,56.,2.);
        for i in 0..6 { d.dot(BONE,x-3.,-17.5+7.*i as f64,1.9); }
    }
    for i in 0..6 {
        let y=13.-5.2*i as f64;
        let active=i==b.string&&!b.muted[3];
        let bend=if active {b.energy*b.level[3]*4.3*(TAU*b.t*3.2).sin()} else {0.};
        let contact=fret_position(b.fret);
        let c=if active {WHITE} else {SHADE};
        let w=if active {1.95} else {0.74+i as f64*0.10};
        arc(d,c,w,(-99.,y*1.35),[-42.,y*1.31,24.,y+bend,contact,y]);
        d.path(c,&[(contact,y),(399.,y)],w);
    }
    d.path(WHITE,&[(-143.,-62.),(-91.,-31.),(-118.,-37.),(-87.,-9.),(-135.,-31.),(-111.,-29.)],0.);
    d.dot(INK,-103.,57.,12.); d.dot(WHITE,-103.,57.,8.); d.dot(IRON,-103.,57.,6.);
    if b.accent>0.02 { flash(d,-129.,-83.,23.*b.accent,WHITE); }
}

fn palm(d: &mut Canvas<'_>, p: &Pose, b: &Band, pick: bool) {
    let pos=if pick {p.left} else {p.right};
    d.c.save(); d.c.translate(pos.0,pos.1); d.c.rotate(p.angle);
    if pick {
        d.c.rotate(0.35+0.17*b.pick);
        if b.electric {
            d.path(INK,&[(7.,-17.),(39.,0.),(12.,17.)],0.);
            d.path(ARC,&[(12.,-12.),(33.,0.),(14.,11.)],0.);
        }
        d.c.rotate(PI*0.5);
    }
    oval(d,INK,(0.,2.),26.,15.,-0.09);
    oval(d,BONE,(-2.,3.),22.,11.,-0.09);
    let g=if pick || !b.electric {1.} else {1.48};
    for i in 0..4 {
        let x=(i as f64-1.5)*12.;
        let contact=if !pick&&b.electric&&i==1 { b.string as f64*5.2-13. } else {0.};
        let y=(-23.+(i as f64-1.5).powi(2)*2.9)*g-contact;
        let q=[(x*0.83,6.),(x,-10.),(x-3.,y+8.),(x-1.,y)];
        for (c,w) in [(INK,12.),(BONE,7.8)] {
            d.path(c,&q,w);
            for (a,e) in q { d.dot(c,a,e,w/2.); }
        }
        d.path(SHADE,&[(x-5.,y+8.),(x+1.,y+7.)],1.9);
    }
    for (col,w) in [(INK,14.),(WHITE,9.)] {
        arc(d,col,w,(-15.,8.),[-31.,5.,-28.,-8.,-13.,-11.]);
        d.dot(col,-13.,-11.,w/2.);
    }
    d.c.restore();
}

fn player(d: &mut Canvas<'_>, p: &Pose, b: &Band, hot: bool) {
    oval(d,INK,(p.hip.0,747.),p.width+125.,18.,0.);
    boots(d,p); chest(d,p,b);
    if b.electric {
        let anchor=p.torso((-87.,-196.));
        for (col,w) in [(INK,29.),(WINE,21.),(RED,10.)] {
            arc(d,col,w,anchor,[anchor.0+66.,anchor.1-20.,p.body.0+97.,p.body.1-31.,p.body.0+67.,p.body.1]);
        }
    }
    limb(d,p.torso((-96.,-192.)),p.left,false,1.);
    limb(d,p.torso((96.,-192.)),p.right,false,1.);
    skull(d,p,b,hot);
    d.c.save(); d.c.translate(p.body.0,p.body.1); d.c.rotate(p.angle);
    if b.electric { guitar(d,b); } else { broom(d,p,b); }
    d.c.restore();
    palm(d,p,b,false); palm(d,p,b,true);
}

// The washer windows and the speaker cones occupy the exact same circles.
fn washer(d: &mut Canvas<'_>, x: f64, b: &Band) {
    d.rect("#325164",x-170.,266.,340.,386.,19.);
    enamel(d,Rect::new(x-164.,266.,328.,370.),13.,
        &[(0.,WHITE),(0.14,"#d1e5d6"),(0.8,"#9abeba"),(1.,"#699899")]);
    d.rect("#58828c",x-162.,312.,324.,5.,1.);
    for i in 0..15 { d.rect("#4b7282",x-111.+i as f64*15.,606.,10.,5.,2.); }
    for (r,c) in [(141.,WHITE),(137.,"#58828c"),(128.,INK),(118.,"#699899"),(110.,INDIGO)] {
        d.dot(c,x,459.,r);
    }
    d.c.save();
    d.c.begin_path(); d.c.ellipse(x,459.,109.,109.,0.,0.,TAU); d.c.clip();
    d.c.translate(x,459.);
    d.c.rotate(if x<700. {b.t*2.6} else {-b.t*2.6});
    for i in 0..3 {
        d.c.rotate(TAU/3.);
        shape(d,[RED,ARC,AMBER][i],4.,(-46.,-81.),&[
            [-10.,-110.,39.,-82.,67.,-50.],[99.,9.,26.,28.,21.,-4.],
            [-1.,-59.,-44.,8.,-46.,-81.],
        ]);
        arc(d,BONE,5.,(-30.,-78.),[-14.,-77.,-10.,-55.,10.,-59.]);
    }
    d.c.restore();
    for i in 0..23 {
        let v=salt(i+37);
        let y=532.-(v*128.+b.t*19.).rem_euclid(129.);
        let u=x+144.*(salt(i)-0.5)+7.*(TAU*v+b.t).cos();
        d.dot(MINT,u,y,4.+7.*v);
        d.dot(WHITE,u-3.,y-2.,2.);
    }
    arc(d,WHITE,6.,(x-94.,435.),[x-87.,390.,x-46.,367.,x-32.,367.]);
}

fn laundry(d: &mut Canvas<'_>, b: &Band) {
    enamel(d,Rect::new(0.,0.,1440.,810.),0.,&[(0.,"#538991"),(0.5,"#78b6b5"),(1.,MINT)]);
    for j in 0..9 {
        let y=j as f64*72.;
        for i in -1..11 {
            let x=i as f64*144.+72.*(j%2) as f64;
            d.rect(if (i+3*j)%7==0 {"#8ecac2"} else {"#7db8b5"},x+2.,y+2.,140.,68.,4.);
            d.rect("#9ed6c8",x+5.,y+4.,134.,3.,1.);
        }
    }
    for x in [188.,1175.] { washer(d,x,b); }
    arc(d,INK,4.,(0.,51.),[503.,97.,825.,180.,1440.,36.]);
    for (x,y,col) in [(125.,64.,WHITE),(352.,85.,RED),(927.,101.,AMBER),(1260.,72.,WHITE)] {
        d.c.save(); d.c.translate(x,y);
        d.c.rotate(0.053*(2.5*b.t+x).cos());
        d.path(INK,&[(-55.,0.),(55.,0.),(72.,48.),(43.,56.),(43.,133.),(-44.,133.),
            (-44.,54.),(-74.,45.)],0.);
        d.path(col,&[(-51.,4.),(51.,4.),(66.,44.),(39.,50.),(39.,128.),(-40.,128.),
            (-40.,48.),(-68.,42.)],0.);
        d.path(INDIGO,&[(-1.,62.),(-23.,91.),(-4.,87.),(-12.,111.),(21.,74.),(4.,79.),(17.,62.)],0.);
        for a in [-36.,36.] { d.rect(INK,a-4.,-10.,9.,31.,2.); d.rect(AMBER,a-2.,-7.,5.,25.,1.); }
        d.c.restore();
    }
    d.rect("#497679",0.,649.,1440.,161.,0.);
    for j in 0..3 {
        let y=[650.,681.,731.,814.];
        let w=[85.,121.,178.,245.];
        for i in -9..9 {
            let x=i as f64;
            d.path(if (i+j as i32)%2==0 {"#c7ddd4"} else {"#628c93"},
                &[(720.+w[j]*x,y[j]),(720.+w[j]*(x+1.)-2.,y[j]),
                    (720.+w[j+1]*(x+1.)-2.,y[j+1]-2.),(720.+w[j+1]*x,y[j+1]-2.)],0.);
        }
    }
}

fn cabinet(d: &mut Canvas<'_>, x: f64, b: &Band) {
    let k=if x<700. {1} else {2};
    let hot=!(12.0..16.).contains(&b.t) &&
        d.hit(Action::Deck(Op::Mute(k)),x-100.,355.,200.,if k==1 {206.} else {125.});
    let light=if hot {WHITE} else if b.muted[k] {SHADE} else if b.fire {FIRE} else {ARC};
    d.rect(INK,x-173.,235.,346.,421.,19.);
    d.rect(if b.fire {WINE} else {INDIGO},x-164.,243.,328.,401.,11.);
    for i in 0..40 {
        let y=i as f64*9.;
        d.path(IRON,&[(x-157.,263.+y),(x+156.,263.+y)],3.);
    }
    for f in [-1.,1.] {
        for y in [258.,629.] { d.dot(SHADE,x+150.*f,y,5.); }
        d.rect(INK,x+67.*f-54.,268.,108.,35.,12.);
        d.rect(IRON,x+67.*f-50.,273.,100.,25.,10.);
        d.path(light,&[(x+67.*f-42.,295.),(x+67.*f+42.,295.)],2.);
    }
    let kick=b.level[k];
    let pulse=if b.muted[k] {0.} else {(kick*13.+b.accent*4.)*b.energy};
    for (r,c) in [(149.,INK),(143.,SHADE),(139.,INK),(130.,VIOLET),(125.,INK),
        (120.,IRON),(114.,INK),(111.,IRON),(91.+pulse*0.23,INK),(86.,VIOLET),(83.,IRON),
        (47.+pulse,INK),(39.+pulse,if b.fire {WINE} else {INDIGO})] {
        d.dot(c,x,459.,r);
    }
    for i in 0..8 {
        let (s,c)=(i as f64*TAU/8.).sin_cos();
        d.dot(INK,x+c*140.,459.+s*140.,6.);
        d.dot(SHADE,x+c*140.,459.+s*140.,3.);
    }
    arc(d,light,4.+kick*3.,(x-101.,455.),[x-94.,390.,x-59.,361.,x-10.,357.]);
    arc(d,light,3.,(x+19.,490.+pulse),[x+27.,489.+pulse,x+39.+pulse,470.,x+34.+pulse,451.]);
}

fn bonfire(d: &mut Canvas<'_>, b: &Band) {
    for k in 0..3 {
        let r=483.-95.*k as f64+35.*b.accent;
        let c=[RED,FIRE,AMBER][k];
        d.dot(c,659.,406.,r*0.93);
        for i in 0..26 {
            let a=TAU*(i as f64+0.28*k as f64)/26.;
            let s=salt(i+8*k);
            let wind=(s*9.+b.t*5.).sin();
            let h=r+(36.+63.*s+35.*wind)*(0.8+0.7*b.level[2])*b.energy;
            let tip=145.*wind;
            d.c.save(); d.c.translate(659.,406.); d.c.rotate(a+0.08*b.t);
            shape(d,c,0.,(-77.,-r*0.77),&[
                [-54.,-r*0.9,-58.+tip,-h+75.,tip,-h],
                [tip-18.,-h+60.,68.,-r*0.96,86.,-r*0.77],
            ]);
            d.c.restore();
        }
    }
    for i in 0..104 {
        let x=1440.*salt(i+942);
        let y=704.-(salt(i+841)*768.+b.t*(70.+77.*salt(i))).rem_euclid(772.);
        let v=(b.t+4.*salt(i)).sin()*14.;
        d.path(if i%3==0 {WHITE} else {AMBER},&[(x+v,y),(x+v+6.,y+1.),(x,y-28.)],0.);
    }
}

fn concert(d: &mut Canvas<'_>, b: &Band) {
    let light=if b.fire {AMBER} else {ARC};
    let backdrop=if b.fire {[(0.,INK),(0.5,WINE),(1.,RED)]}
        else {[(0.,INDIGO),(0.45,BLUE),(1.,"#4fa4f6")]};
    enamel(d,Rect::new(0.,0.,1440.,810.),0.,&backdrop);
    if b.fire { bonfire(d,b); }
    else {
        for i in 0..28 {
            let a=TAU*i as f64/28.+0.07*b.t;
            let u=add((661.,395.),rotate((230.-120.*b.accent,0.),a));
            let x=add((661.,395.),rotate((934.,0.),a-0.037));
            let y=add((661.,395.),rotate((934.,0.),a+0.021+0.041*salt(i)));
            d.path(if i%3==0 {"#327be6"} else {"#3363dc"},&[u,x,y],0.);
        }
        for i in 0..69 {
            let x=1440.*salt(i+86);
            let y=(748.*salt(i)+42.*b.t).rem_euclid(727.);
            flash(d,x,y,1.3+6.*salt(i+300),if i%3==0 {WHITE} else {ARC});
        }
    }
    d.rect(INK,0.,638.,1440.,172.,0.);
    for j in 0..8 {
        let y=653.+j as f64*21.;
        d.rect(if b.fire {WINE} else {INDIGO},0.,y,1440.,18.,0.);
        d.rect(if b.fire {FIRE} else {BLUE},0.,y,1440.,3.,0.);
    }
    for x in [188.,1175.] { cabinet(d,x,b); }
    d.rect(INK,0.,6.,1440.,8.,0.);
    d.rect(INK,0.,48.,1440.,8.,0.);
    for i in 0..15 {
        let x=i as f64*104.;
        d.path(INK,&[(x,7.),(x+52.,49.),(x+104.,7.)],6.);
    }
    for (x,sign) in [(87.,1.),(378.,1.),(1001.,-1.),(1332.,-1.)] {
        let shift=sign*(230.+148.*(b.t*2.+x).sin())+89.*b.orbit;
        d.c.save();
        d.c.set_global_alpha(0.10+b.level[0]*0.1);
        d.path(WHITE,&[(x-37.,81.),(x+37.,81.),(x+shift+178.,694.),(x+shift-178.,694.)],0.);
        d.c.restore();
        d.rect(INK,x-48.,26.,96.,61.,10.);
        d.rect(IRON,x-41.,35.,82.,34.,6.);
        oval(d,light,(x,86.),47.,14.+b.level[0]*7.,0.);
        oval(d,WHITE,(x,84.),37.,11.,0.);
        if b.accent>0.15 { flash(d,x,85.,39.*b.accent,WHITE); }
    }
}

fn pedal_knob(d: &mut Canvas<'_>, x: f64, action: Action, label: &str, value: f64) {
    let y=557.;
    let hot=d.hit(action,x-35.,y-43.,70.,97.);
    for i in 0..11 {
        let a=PI*(0.75+0.15*i as f64);
        d.path(INK,&[add((x,y),rotate((28.,0.),a)),add((x,y),rotate((33.,0.),a))],2.7);
    }
    d.dot(WINE,x+1.,y+5.,26.);
    d.dot(INK,x,y,25.);
    d.dot(SHADE,x,y,20.);
    d.dot(if hot {VIOLET} else {IRON},x,y-1.,18.);
    let a=PI*(0.75+1.5*value.clamp(0.,1.));
    d.path(if hot {MINT} else {WHITE},&[add((x,y),rotate((6.,0.),a)),add((x,y),rotate((23.,0.),a))],4.);
    d.mid(label,x,598.,13,INK);
}

fn pedal(d: &mut Canvas<'_>, s: &Studio, shot: &Shot, b: &Band) {
    // All faceplate controls are regular Studio controls. On a project
    // without a synthesizer recipe the outer bands of the EQ take over.
    let x=1233.;
    d.rect(INK,1104.,491.,258.,292.,22.);
    d.rect(WINE,1110.,493.,246.,279.,17.);
    enamel(d,Rect::new(1110.,485.,246.,274.),16.,
        &[(0.,BONE),(0.033,AMBER),(0.47,"#ff8b38"),(0.5,FIRE),(1.,RED)]);
    d.rect(INK,1117.,614.,232.,137.,11.);
    for i in 0..15 {
        d.rect(IRON,1126.,625.+i as f64*8.,214.,4.,1.);
    }
    for a in [-1.,1.] {
        for y in [501.,736.] {
            d.dot(INK,x+106.*a,y,5.7); d.dot(SHADE,x+106.*a,y,4.2);
            d.path(INK,&[(x+106.*a-3.,y+3.),(x+106.*a+3.,y-3.)],1.6);
        }
    }
    d.mid("SPIN CYCLE",x,503.,17,INK);
    for i in 0..2 {
        let (op,caption,v)=if s.score["composer"].is_object() {
            let k=1-i;
            (Action::Deck(Op::Engine(k)),["DRIVE","TONE"][i],(s.engine(k)-0.5)/1.1)
        } else {
            let k=3+2*i;
            let op=Action::Deck(Op::Dial(k));
            let v=match s.drag {
                Some((a,u)) if a==op=>u,
                _=>s.mix.knobs[s.frame as usize][k],
            };
            (op,["LOW","HIGH"][i],v)
        };
        pedal_knob(d,x-76.+76.*i as f64,op,caption,v);
    }
    pedal_knob(d,x+76.,Action::Fader(3),"LEVEL",shot.trims[3]*0.5);
    let hot=d.hit(Action::Deck(Op::Mute(3)),1117.,614.,232.,137.);
    for f in [-1.,1.] {
        let xx=x+f*72.;
        d.path(if b.muted[3] {WINE} else {AMBER},&[(xx,647.),(xx-16.,684.),(xx-3.,682.),
            (xx-9.,711.),(xx+15.,671.),(xx+3.,676.),(xx+10.,647.)],0.);
    }
    d.dot(INK,x,634.,12.);
    d.dot(if b.muted[3] {RED} else {ARC},x,634.,7.+3.*b.level[3]);
    d.dot(WHITE,x-2.,631.,2.);
    d.mid(if b.muted[3] {"MUTED"} else {"KILL"},x,730.,13,WHITE);
    let y=if b.muted[3] {690.} else {682.};
    for (r,c) in [(36.,INK),(32.,SHADE),(29.,WHITE),(26.,IRON)] { d.dot(c,x,687.,r); }
    d.dot(SHADE,x,y+5.,22.); d.dot(if hot {MINT} else {WHITE},x,y,22.);
    d.dot("#aeb6bc",x,y,18.);
    arc(d,WHITE,3.,(x-12.,y-2.),[x-12.,y-12.,x-2.,y-15.,x+7.,y-11.]);
}

fn cable(d: &mut Canvas<'_>, lens: &Lens, p: &Pose) {
    let jack=lens.project(add(p.body,rotate((-103.,57.),p.angle)));
    for (col,w) in [(INK,16.),(VIOLET,6.)] {
        arc(d,col,w,jack,[jack.0-88.,jack.1+123.,366.,773.,755.,778.]);
        arc(d,col,w,(755.,778.),[1097.,788.,936.,663.,1094.,663.]);
    }
    d.rect(INK,1068.,650.,49.,26.,7.);
    d.rect(SHADE,1081.,653.,31.,20.,2.);
    d.rect(WHITE,1082.,655.,29.,5.,1.);
}

pub(super) fn draw(d: &mut Canvas<'_>, s: &Studio, shot: &Shot) {
    let b=Band::new(s,shot);
    let p=Pose::new(&b);
    let lens=Lens::new(&b,&p);
    d.hit(Action::Deck(Op::Live(8)),0.,0.,82.,810.);
    d.hit(Action::Deck(Op::Live(9)),1365.,0.,75.,810.);
    let hot=lens.hit(d,Action::Play,p.skull,72.);
    d.c.save();
    d.c.begin_path(); d.c.rect(0.,0.,1440.,810.); d.c.clip();
    if b.electric { concert(d,&b); } else { laundry(d,&b); }
    d.c.save();
    lens.enter(d);
    player(d,&p,&b,hot);
    d.c.restore();
    if b.electric { cable(d,&lens,&p); }
    pedal(d,s,shot,&b);
    d.c.restore();
}
