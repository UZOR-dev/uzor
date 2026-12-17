//! Six bars of cut-paper jazz. The horn is hinged at the embouchure.
//! The wrists, fingertips, valve targets and flare all use that same pivot.
use super::*;
use std::f64::consts::{PI, TAU};

type Point = (f64, f64);
const NIGHT: &str = "#090e23";
const NAVY: &str = "#131f44";
const SEA: &str = "#153f78";
const BLUE: &str = "#2584d5";
const ICE: &str = "#8cd7ec";
const MILK: &str = "#fff1c9";
const OCHRE: &str = "#d87a24";
const HONEY: &str = "#ffc844";
const ROUGE: &str = "#f24737";
const BURGUNDY: &str = "#822239";
const SKIN: &str = "#bd5633";
const SHADOW: &str = "#65273b";
const LIGHT: &str = "#ffad62";
const KEYS: [usize; 6] = [0, 3, 4, 7, 8, 11];

fn ease(t: f64) -> f64 {
    let v = t.clamp(0., 1.);
    v*v*(3.-2.*v)
}
fn kick(t: f64, at: f64, span: f64) -> f64 {
    if t >= at { (1.-(t-at)/span).max(0.).powi(2) } else { 0. }
}

fn ink(d: &mut Canvas<'_>, col: &str, width: f64) {
    d.c.set_stroke_width(width);
    d.c.set_stroke_color(col);
    d.c.stroke();
}
fn shape(d: &mut Canvas<'_>, col: &str, p: Point, path: &[[f64; 6]]) {
    d.c.begin_path();
    d.c.move_to(p.0, p.1);
    for &[a,b,c,e,x,y] in path { d.c.bezier_curve_to(a,b,c,e,x,y); }
    d.c.close_path();
    d.c.set_fill_color(col);
    d.c.fill();
}
fn stroke(d: &mut Canvas<'_>, col: &str, width: f64, p: Point, q: [f64; 6]) {
    d.c.begin_path();
    d.c.move_to(p.0,p.1);
    d.c.bezier_curve_to(q[0],q[1],q[2],q[3],q[4],q[5]);
    ink(d,col,width);
}
fn oval(d: &mut Canvas<'_>, col: &str, p: Point, w: f64, h: f64, angle: f64) {
    d.c.begin_path();
    d.c.ellipse(p.0,p.1,w,h,angle,0.,TAU);
    d.c.set_fill_color(col);
    d.c.fill();
}
fn flash(d: &mut Canvas<'_>, x: f64, y: f64, r: f64, col: &str) {
    d.path(col,&[(x-r,y),(x-r*0.17,y-r*0.12),(x,y-r*1.25),(x+r*0.13,y-r*0.12),
        (x+r,y),(x+r*0.13,y+r*0.11),(x,y+r*1.25),(x-r*0.13,y+r*0.11)],0.);
}
fn turn((x,y): Point, a: f64) -> Point {
    let (s,c) = a.sin_cos();
    (x*c-y*s,x*s+y*c)
}

struct Phrase {
    t: f64,
    energy: f64,
    orbit: f64,
    brass: f64,
    bass: f64,
    drums: f64,
    sax: f64,
    accent: f64,
    swing: f64,
    look: f64,
    hold: bool,
    muted: [bool; 5],
    step: usize,
}

impl Phrase {
    fn at(s: &Studio, frame: u32) -> Self {
        let t = s.time.beat(frame).rem_euclid(24.);
        let hold = (9.5..11.65).contains(&t);
        let hit = [8.,8.65,9.,11.65,20.,20.65,21.,22.].into_iter()
            .map(|at| kick(t,at,0.42)).fold(0.,f64::max);
        let energy = 0.45+1.1*s.live_param(9);
        let levels = s.mix.levels[frame as usize].map(f64::from);
        let solo = &s.score["solo"];
        let muted = CHANNELS.map(|name| s.score["mute"][name] == true ||
            (!solo.is_null() && solo.as_str() != Some(name)));
        let phase = if hold { 9.5 } else { t };
        let within = phase.fract();
        let swing = phase.floor()+if within<0.65 { within/1.3 } else { 0.5+(within-0.65)/0.70 };
        Self {
            t, energy, orbit: s.live_param(8)-0.5, hold, muted,
            brass: levels[2], bass: levels[1], drums: levels[0], sax: levels[3],
            accent: if hold { 0. } else { hit*energy },
            swing, look: ease((t-9.46)/0.36)-ease((t-11.33)/0.32),
            step: (s.time.step(frame)%16) as usize,
        }
    }
}

struct Solo {
    mouth: Point,
    size: f64,
    tilt: f64,
    neck: f64,
    eyes: f64,
}
impl Solo {
    fn pose(p: &Phrase) -> Self {
        let rise = ease((p.t-11.6)/1.1)-ease((p.t-15.35)/0.65);
        let lift = p.energy*(p.sax*0.63 + rise*0.32 + 0.23*p.brass);
        let lean = (PI*p.swing).sin();
        let sway = 0.41*p.energy*lean;
        let nod = (TAU*p.swing).cos();
        let opening = if p.t < 2.65 || (12.0..16.).contains(&p.t) || p.t >= 22. { 1. } else { 0. };
        let moving = if p.hold { 0. } else { lift };
        Self {
            mouth: (699.+53.*sway+84.*p.orbit-16.*p.accent,
                279.+10.*nod-27.*moving+11.*p.accent),
            size: 1.04+opening*0.105+0.013*p.bass,
            tilt: -0.02+0.098*lean-0.19*moving+0.12*p.accent+0.16*p.orbit,
            neck: 0.05*nod-0.073*moving-0.1*p.look,
            eyes: 1.-(1.-((p.t-9.79)/0.102).abs()).max(0.),
        }
    }
    fn from_mouth(&self, point: Point, angle: f64) -> Point {
        let (x,y) = turn(point,angle);
        (self.mouth.0+x*self.size,self.mouth.1+y*self.size)
    }
    fn controls(&self, d: &mut Canvas<'_>, p: &Phrase) -> [bool; 6] {
        let (x,y) = self.from_mouth((-64.,-52.),self.neck);
        d.hit(Action::Play,x-60.,y-43.,120.,86.);
        if p.hold { return [false;6]; }
        let (x,y) = self.from_mouth((324.,173.),self.tilt);
        d.hit(Action::Deck(Op::Mute(3)),x-82.,y-39.,164.,78.);
        std::array::from_fn(|i| {
            let (x,y) = self.from_mouth(pearl(i), self.tilt);
            let r = 11.6*self.size;
            d.hit(Action::Pad(3,KEYS[i]),x-r,y-r,2.*r,2.*r)
        })
    }
}

// One profile is reused for the glance insert. Both the pupil and the
// spectacles move while the held pose keeps the contour of the face still.
fn portrait(d: &mut Canvas<'_>, p: &Phrase, solo: &Solo) {
    d.c.save();
    d.c.rotate(solo.neck);
    let hair = 6.*(PI*(p.swing-0.19)).sin()*p.energy;
    for (x,y,r) in [(-210.,-113.,57.),(-232.,-63.,45.),(-202.,-42.,41.),(-168.,-77.,52.)] {
        d.dot(NIGHT,x,y+hair,r);
    }
    stroke(d,SEA,8.,(-251.,-104.+hair),[-249.,-145.,-215.,-166.,-186.,-148.]);
    stroke(d,BLUE,3.,(-257.,-66.+hair),[-260.,-97.,-230.,-125.,-208.,-120.]);
    d.path(ROUGE,&[(-213.,-150.),(-185.,-143.),(-159.,-70.),(-190.,-77.)],0.);
    d.path(HONEY,&[(-252.,-172.),(-150.,-53.)],4.);
    d.dot(HONEY,-252.,-172.,9.);
    d.dot(MILK,-255.,-175.,3.);
    shape(d,SKIN,(-148.,-65.),&[
        [-167.,-154.,-56.,-173.,-29.,-111.],[-22.,-92.,-28.,-72.,-17.,-55.],
        [-11.,-43.,8.,-36.,8.,-29.],[7.,-23.,-2.,-24.,-5.,-20.],
        [-11.,-10.,3.,-4.,-4.,2.],[-14.,14.,-10.,31.,-25.,32.],
        [-47.,34.,-99.,13.,-122.,-4.],[-147.,-20.,-152.,-43.,-148.,-65.],
    ]);
    shape(d,SHADOW,(-151.,-86.),&[
        [-130.,-103.,-102.,-95.,-78.,-80.],[-109.,-27.,-76.,3.,-33.,30.],
        [-82.,24.,-144.,-7.,-151.,-86.],
    ]);
    d.path(LIGHT,&[(-31.,-87.),(-17.,-54.),(8.,-29.),(-3.,-29.),(-11.,-36.)],0.);
    d.path(SHADOW,&[(-28.,-27.),(-6.,-26.),(-14.,-21.)],0.);
    d.path(LIGHT,&[(-82.,-29.),(-30.,-33.),(-54.,-17.)],0.);
    d.path(BURGUNDY,&[(-38.,-7.),(-8.,-11.),(3.,-3.),(-1.,3.),(-19.,6.)],0.);
    d.path(ROUGE,&[(-28.,0.),(-3.,0.),(-9.,6.),(-17.,6.)],0.);
    d.path(NIGHT,&[(-33.,-6.),(-7.,-3.),(0.,0.)],2.7);

    shape(d,NIGHT,(-165.,-19.),&[
        [-236.,-118.,-152.,-186.,-68.,-161.],[-9.,-152.,7.,-114.,-5.,-70.],
        [-8.,-90.,-25.,-102.,-43.,-112.],[-58.,-95.,-96.,-89.,-110.,-58.],
        [-123.,-48.,-126.,-19.,-165.,-19.],
    ]);
    shape(d,SEA,(-183.,-86.),&[
        [-173.,-156.,-81.,-183.,-32.,-126.],[-87.,-162.,-141.,-124.,-183.,-86.],
    ]);
    for i in 0..4 {
        let q = i as f64*7.;
        stroke(d,BLUE,2.,(-177.+q,-106.+q*0.2),[-151.+q,-159.,-92.,-167.+q*0.5,-59.,-145.+q*0.25]);
    }
    oval(d,SKIN,(-121.,-38.),17.,22.,-0.42);
    stroke(d,SHADOW,5.,(-132.,-44.),[-129.,-60.,-108.,-38.,-123.,-33.]);
    let ring = 6.*(PI*(p.swing-0.21)).sin();
    d.c.begin_path();
    d.c.ellipse(-126.+ring,-1.,16.,26.,-0.24,0.,TAU);
    ink(d,HONEY,4.);
    d.dot(MILK,-123.,-21.,5.);
    d.path(NIGHT,&[(-90.,-77.),(-60.,-85.),(-35.,-80.),(-45.,-75.),(-72.,-77.)],0.);

    let drop = 23.*p.look;
    let eye = solo.eyes;
    shape(d,MILK,(-80.,-55.),&[
        [-66.,-55.-17.*eye,-49.,-55.-10.*eye,-39.,-55.],
        [-55.,-55.+8.*eye,-65.,-55.+11.*eye,-80.,-55.],
    ]);
    let pupil = -51.-14.*p.look;
    oval(d,NIGHT,(pupil,-56.),6.3,7.8*eye+0.1,0.);
    d.dot(MILK,pupil+1.9,-58.,1.7*eye);
    stroke(d,NIGHT,3.,(-87.,-59.),[-64.,-55.-14.*eye,-53.,-55.-13.*eye,-38.,-54.]);
    d.c.save();
    d.c.translate(0.,drop);
    d.path(HONEY,&[(-120.,-49.-drop),(-91.,-62.),(-19.,-57.),(-11.,-62.)],4.);
    shape(d,NIGHT,(-103.,-68.),&[
        [-83.,-66.,-53.,-72.,-25.,-61.],[-23.,-32.,-57.,-32.,-76.,-40.],
        [-87.,-45.,-91.,-55.,-103.,-68.],
    ]);
    d.path(ICE,&[(-84.,-61.),(-67.,-62.),(-48.,-42.),(-58.,-43.)],0.);
    d.path(ICE,&[(-61.,-62.),(-56.,-62.),(-39.,-46.),(-43.,-44.)],0.);
    d.c.restore();
    d.c.restore();
}

fn coat(d: &mut Canvas<'_>, p: &Phrase) {
    d.path(SHADOW,&[(-160.,-50.),(-83.,0.),(-87.,63.),(-27.,113.),
        (-131.,156.),(-217.,73.),(-155.,44.)],0.);
    d.path(SKIN,&[(-119.,-4.),(-81.,7.),(-86.,61.),(-49.,95.),(-94.,99.)],0.);
    let sway = 21.*(p.swing*PI).cos();
    shape(d,NIGHT,(-165.,35.),&[
        [-232.,71.,-350.,48.,-366.,190.],[-384.,282.,-342.+sway,451.,-417.+sway,594.],
        [-262.,614.,-65.,617.,-2.,580.],[-61.,483.,-48.,364.,-37.,284.],
        [-15.,175.,-36.,116.,-40.,91.],[-71.,78.,-131.,73.,-165.,35.],
    ]);
    d.path(NAVY,&[(-200.,67.),(-326.,116.),(-351.,218.),(-292.,270.),(-204.,167.),
        (-129.,307.),(-47.,438.)],0.);
    d.path(MILK,&[(-172.,55.),(-85.,95.),(-61.,82.),(-42.,109.),(-65.,284.)],0.);
    d.path(BLUE,&[(-169.,34.),(-216.,105.),(-169.,112.),(-199.,139.),(-62.,302.)],0.);
    d.path(ICE,&[(-171.,52.),(-185.,81.),(-70.,281.)],0.);
    d.path(ROUGE,&[(-131.,91.),(-80.,99.),(-60.,75.),(-42.,119.),(-78.,108.),(-111.,130.)],0.);
    d.dot(BURGUNDY,-79.,103.,12.);
    for i in 0..3 {
        d.dot(HONEY,-77.-i as f64*7.,340.+i as f64*52.,6.);
    }
    shape(d,ROUGE,(-151.,39.),&[
        [-251.,85.,-345.,20.+sway,-443.,118.+sway],[-337.,81.+sway,-285.,154.,-151.,39.],
    ]);
    d.path(BURGUNDY,&[(-143.,53.),(-323.,117.+sway),(-411.,188.+sway),(-278.,147.+sway)],0.);
}

fn sleeve(d: &mut Canvas<'_>, origin: Point, wrist: Point, near: bool) {
    let (a,b) = origin;
    let (x,y) = wrist;
    let pivot = if near { (-161., y+82.) } else { (-36., y+72.) };
    let (dx,dy) = (x-pivot.0,y-pivot.1);
    let r = dx.hypot(dy).max(0.01);
    let cuff = (x-dx/r*38.,y-dy/r*38.);
    let w = if near { 48. } else { 33. };
    for (col,radius) in [(NIGHT,w+4.),(if near {NAVY} else {SEA},w)] {
        d.path(col,&[origin,pivot,cuff],2.*radius);
        d.dot(col,a,b,radius);
        d.dot(col,pivot.0,pivot.1,radius);
    }
    d.path(if near { SEA } else { BLUE },
        &[(a-w*0.52,b-w*0.7),(a+w*0.9,b),(pivot.0+25.,pivot.1-20.),
          (pivot.0,pivot.1-45.)],0.);
    d.path(BLUE,&[(a-w,b),(pivot.0-33.,pivot.1+27.),(pivot.0-49.,pivot.1+20.)],0.);
    d.path(NIGHT,&[(pivot.0-21.,pivot.1+8.),(pivot.0+29.,pivot.1-54.),cuff],12.);
    d.path(SKIN,&[cuff,wrist],39.);
    d.c.save();
    d.c.translate(cuff.0,cuff.1);
    d.c.rotate(dy.atan2(dx));
    d.rect(MILK,-8.,-w*0.78,15.,w*1.56,2.);
    d.dot(OCHRE,0.,w*0.46,4.);
    for i in 0..3 { d.dot(HONEY,-25.-i as f64*15.,w*0.57,3.8); }
    d.c.restore();
}

fn pearl(i: usize) -> Point {
    let y = 103.+i as f64*26.+if i>=3 { 34. } else { 0. };
    (91.+0.41*(y-81.), y)
}

fn fingers(d: &mut Canvas<'_>, p: &Phrase, base: usize, active: &[bool; 6]) {
    let (x,y) = pearl(base+1);
    oval(d,SHADOW,(x-38.,y+6.),28.,37.,-0.44);
    oval(d,SKIN,(x-35.,y+2.),23.,34.,-0.39);
    for j in (0..3).rev() {
        let i = base+j;
        let (a,b) = pearl(i);
        let tap = p.step == KEYS[i] && !p.hold;
        let press = if tap || active[i] { 1. } else { 0.26+0.22*(p.swing*TAU+i as f64).sin() };
        let tip = (a-17.+16.*press,b-8.+8.*press);
        let start = (x-49.,y-13.+j as f64*16.);
        let bend = [a-37.,b-19.,a-25.,b-22.+11.*press,tip.0,tip.1];
        stroke(d,SHADOW,17.,start,bend);
        stroke(d,SKIN,13.,start,bend);
        stroke(d,LIGHT,3.,(start.0,start.1-3.),bend);
        d.dot(SKIN,tip.0,tip.1,6.6);
        oval(d,ROUGE,(tip.0+1.,tip.1-1.),4.,3.,0.4);
    }
}

// Gold engraving is layered behind the pearl keywork. Flare and bell
// belong to the same rigid instrument as the mouthpiece.
fn horn(d: &mut Canvas<'_>, p: &Phrase, shot: &Shot, active: &[bool; 6]) {
    let muted = p.muted[3];
    let gold = if muted { SEA } else { HONEY };
    let edge = if muted { NAVY } else { OCHRE };
    for (w,color) in [(24.,NIGHT),(18.,edge),(9.,gold),(3.,MILK)] {
        stroke(d,color,w,(30.,-1.),[99.,-26.,65.,53.,92.,88.]);
    }
    d.path(NIGHT,&[(-7.,-4.),(44.,-14.),(48.,0.),(1.,4.)],0.);
    d.path(MILK,&[(7.,-4.),(36.,-11.)],2.);
    d.path(gold,&[(32.,-9.),(35.,3.)],6.);
    shape(d,NIGHT,(64.,72.),&[
        [122.,219.,165.,390.,207.,420.],[272.,462.,383.,392.,340.,279.],
        [318.,230.,350.,208.,406.,190.],[377.,153.,282.,131.,228.,156.],
        [280.,222.,250.,304.,266.,336.],[252.,408.,217.,329.,206.,298.],
        [191.,237.,127.,117.,106.,65.],
    ]);
    shape(d,edge,(69.,75.),&[
        [114.,213.,172.,386.,211.,415.],[277.,459.,372.,381.,336.,281.],
        [327.,239.,345.,205.,391.,186.],[336.,161.,266.,153.,236.,160.],
        [284.,224.,264.,287.,271.,339.],[254.,412.,216.,348.,202.,303.],
        [173.,228.,122.,118.,102.,69.],
    ]);
    shape(d,gold,(80.,79.),&[
        [149.,241.,179.,371.,218.,400.],[267.,444.,338.,380.,320.,300.],
        [306.,235.,340.,213.,368.,179.],[353.,166.,284.,148.,256.,162.],
        [311.,270.,248.,332.,286.,338.],[274.,412.,208.,379.,183.,287.],
        [153.,202.,118.,122.,96.,69.],
    ]);
    stroke(d,MILK,6.,(96.,79.),[134.,183.,176.,284.,203.,350.]);
    stroke(d,MILK,5.,(234.,403.),[311.,425.,337.,287.,296.,201.]);
    d.path(edge,&[(280.,208.),(300.,343.),(286.,361.)],0.);
    d.path(NIGHT,&[(76.,84.),(105.,73.)],5.);
    for i in 0..4 {
        let y=92.+i as f64*70.;
        let x=82.+(y-80.)*0.4;
        d.path(edge,&[(x-8.,y+6.),(x+32.,y-10.)],7.);
        d.path(MILK,&[(x-8.,y+5.),(x+32.,y-11.)],2.);
    }
    for k in 0..2 {
        let x=75.+37.*k as f64;
        d.path(NIGHT,&[(x,103.),(x+85.,311.)],7.);
        d.path(gold,&[(x,103.),(x+85.,311.)],3.);
    }
    for (i,&slot) in KEYS.iter().enumerate() {
        let (x,y)=pearl(i);
        let strength = shot.cells[3][slot];
        d.dot(NIGHT,x,y,12.);
        d.dot(if active[i] || p.step == slot { MILK } else if strength>0 { gold } else { edge },x,y,9.5);
        d.dot(if strength==2 { ROUGE } else { MILK },x+2.,y-2.,4.);
    }
    for (width,h,color) in [(99.,30.,NIGHT),(94.,26.,gold),(84.,19.,edge),(72.,14.,NIGHT)] {
        oval(d,color,(324.,173.),width,h,0.22);
    }
    if !muted {
        stroke(d,MILK,4.,(234.,155.),[259.,137.,352.,165.,390.,177.]);
        flash(d,405.,184.,9.+18.*p.sax+15.*p.accent,MILK);
    }
    fingers(d,p,0,active);
    fingers(d,p,3,active);
}

fn player(d: &mut Canvas<'_>, p: &Phrase, solo: &Solo, shot: &Shot, keys: &[bool; 6]) {
    d.c.save();
    d.c.translate(solo.mouth.0,solo.mouth.1);
    d.c.scale(solo.size,solo.size);
    coat(d,p);
    for (origin,index,near) in [((-90.,146.),1,false),((-273.,165.),4,true)] {
        let (x,y) = pearl(index);
        sleeve(d,origin,turn((x-49.,y+6.),solo.tilt),near);
    }
    portrait(d,p,solo);
    d.c.rotate(solo.tilt);
    horn(d,p,shot,keys);
    d.c.restore();
}

// The rhythm section occupies two different masks. A string release and
// the two sticks are offset from each other by the swing clock.
fn bass(d: &mut Canvas<'_>, p: &Phrase) {
    d.c.save();
    d.c.begin_path(); d.c.rect(0.,0.,321.,810.); d.c.clip();
    d.rect(if p.muted[1] {NAVY} else {ROUGE},0.,0.,320.,810.,0.);
    let bow = 12.*(PI*p.swing).sin();
    d.dot(BURGUNDY,100.,260.,197.);
    d.c.save();
    d.c.translate(84.+bow,235.);
    d.c.rotate(-0.15+bow*0.006);
    d.path(NIGHT,&[(-118.,127.),(-18.,58.),(-15.,12.),(25.,2.),(35.,65.),(96.,146.),
        (74.,396.),(-122.,453.)],0.);
    oval(d,NIGHT,(7.,-17.),52.,66.,0.);
    d.path(NIGHT,&[(38.,-46.),(73.,2.),(45.,9.)],0.);
    d.path(MILK,&[(41.,-36.),(56.,-32.),(45.,-30.)],0.);
    d.path(NIGHT,&[(-58.,-55.),(-41.,-118.),(25.,-136.),(47.,-77.)],0.);
    oval(d,NIGHT,(-7.,-60.),102.,14.,-0.18);
    d.path(OCHRE,&[(-53.,-76.),(43.,-94.)],8.);
    d.path(MILK,&[(-15.,65.),(41.,73.),(21.,147.)],0.);
    d.c.restore();
    d.c.translate(185.,510.);
    d.c.rotate(0.17+0.026*(PI*p.swing).cos());
    for (col,w) in [(NIGHT,1.08),(BURGUNDY,1.)] {
        d.c.save(); d.c.scale(w,w);
        shape(d,col,(0.,-163.),&[
            [-71.,-171.,-116.,-141.,-111.,-82.],[-67.,-42.,-68.,3.,-114.,27.],
            [-194.,174.,-83.,245.,0.,223.],[99.,247.,192.,137.,114.,27.],
            [73.,3.,64.,-36.,111.,-82.],[130.,-142.,70.,-167.,0.,-163.],
        ]);
        d.c.restore();
    }
    stroke(d,HONEY,4.,(-98.,-91.),[-61.,-57.,-53.,-3.,-102.,29.]);
    stroke(d,ROUGE,7.,(105.,25.),[166.,145.,77.,209.,21.,217.]);
    d.path(NIGHT,&[(-11.,-409.),(14.,-409.),(34.,7.),(-31.,7.)],0.);
    d.path(NIGHT,&[(-29.,94.),(31.,94.),(5.,222.),(-4.,222.)],0.);
    d.rect(HONEY,-45.,53.,91.,10.,3.);
    d.dot(NIGHT,0.,-423.,21.);
    for sign in [-1.,1.] {
        let w = sign*64.;
        stroke(d,NIGHT,8.,(w+4.,-25.),[w+35.,-23.,w-29.,47.,w,61.]);
        for i in 0..2 {
            d.dot(MILK,sign*25.,-396.+i as f64*22.,6.);
        }
    }
    for i in 0..4 {
        let x = i as f64*9.-13.5;
        let release = if i==p.step%4 { 6.*p.bass*(p.t*40.).sin() } else { 0. };
        d.path(MILK,&[(x*0.5,-406.),(x+release,23.),(x,103.)],1.7);
    }
    let y = -259.+32.*(PI*p.swing).sin();
    d.path(NIGHT,&[(-110.,-237.),(-52.,y+64.),(-12.,y)],25.);
    for i in 0..3 {
        d.path(MILK,&[(-18.,y+11.*i as f64),(13.,y+9.*i as f64)],5.);
    }
    d.path(NIGHT,&[(-163.,-104.),(-120.,13.),(-23.,0.)],31.);
    d.path(MILK,&[(-41.,-8.),(8.-13.*p.bass,5.)],7.);
    d.c.restore();
    d.hit(Action::Deck(Op::Mute(1)),85.,81.,203.,658.);
}

fn drums(d: &mut Canvas<'_>, p: &Phrase) {
    d.c.save();
    d.c.begin_path(); d.c.rect(1121.,0.,319.,810.); d.c.clip();
    d.c.translate(1121.,0.);
    d.rect(if p.muted[0] {NAVY} else {HONEY},0.,0.,319.,810.,0.);
    d.dot(OCHRE,232.,298.,223.);
    let nod = (p.swing*PI).cos()*13.;
    d.path(NIGHT,&[(95.,552.),(121.,316.),(186.,280.),(216.,227.),
        (254.,231.),(265.,283.),(347.,357.),(304.,540.)],0.);
    oval(d,NIGHT,(214.,217.+nod),54.,67.,0.19);
    for j in 0..6 {
        let a = 0.6*j as f64;
        d.dot(NIGHT,209.+46.*a.cos(),181.+nod-41.*a.sin(),32.);
    }
    d.path(MILK,&[(165.,217.+nod),(180.,219.+nod),(179.,223.+nod)],0.);
    for j in 0..2 {
        let q = (p.swing + j as f64*0.5).fract();
        let lift = (q*PI).sin()*88.;
        let u = 77.+j as f64*91.;
        d.path(NIGHT,&[(236.+j as f64*23.,351.),(u+68.,446.-lift*0.4),(u,413.-lift)],27.);
        d.path(MILK,&[(u+15.,407.-lift),(u-52.,480.-lift*1.95)],6.);
    }
    for (x,y,w) in [(58.,493.,86.),(222.,494.,78.)] {
        d.rect(NIGHT,x-w,y,w*2.,104.,3.);
        oval(d,MILK,(x,y),w,14.,0.);
        d.path(ROUGE,&[(x-w,y+26.),(x+w,y+26.)],7.);
    }
    d.dot(NIGHT,175.,693.,150.);
    d.dot(MILK,175.,693.,128.);
    d.dot(BURGUNDY,175.,693.,34.+9.*p.drums);
    d.path(NIGHT,&[(52.,262.),(52.,755.)],6.);
    oval(d,NIGHT,(52.,276.),94.,7.,0.17+0.14*p.drums);
    d.c.restore();
    d.hit(Action::Deck(Op::Mute(0)),1176.,222.,179.,555.);
}

fn answer(d: &mut Canvas<'_>, p: &Phrase, j: usize) {
    let y=63.+j as f64*292.;
    let start = [2.65,3.65][j];
    let x = 995.+376.*(1.-ease((p.t-start)/0.15));
    let bg = if p.muted[2] {SEA} else if j == 0 {ROUGE} else {HONEY};
    d.c.save();
    d.c.translate(x,y);
    d.c.begin_path(); d.c.rect(0.,0.,479.,259.); d.c.clip();
    d.rect(bg,0.,0.,474.,259.,0.);
    d.c.translate(365.,143.);
    d.c.rotate(0.14*p.brass-0.18*j as f64);
    oval(d,NIGHT,(43.,-45.),61.,84.,0.07);
    d.path(NIGHT,&[(3.,-79.),(-32.,-19.),(-9.,-21.),(11.,17.),(23.,127.),(100.,136.),(95.,-3.)],0.);
    d.path(MILK,&[(9.,-57.),(32.,-65.),(11.,-51.)],0.);
    d.path(NIGHT,&[(0.,0.),(-262.,-12.)],14.);
    d.rect(NIGHT,-189.,-6.,130.,53.,16.);
    d.rect(bg,-181.,3.,113.,36.,10.);
    d.path(NIGHT,&[(-239.,-7.),(-322.,-78.),(-322.,57.)],0.);
    oval(d,MILK,(-323.,-11.),9.,67.,0.);
    for i in 0..3 {
        let h = if p.step%3 == i { -20. } else { -30. };
        let x = -137.+22.*i as f64;
        d.path(NIGHT,&[(x,h),(x,53.)],9.);
        d.path(NIGHT,&[(x-9.,h),(x+9.,h)],5.);
        d.path(MILK,&[(x,h-2.),(x+16.,h-16.),(x+28.,h+3.)],6.);
    }
    d.path(NIGHT,&[(-108.,32.),(-158.,140.)],34.);
    d.c.restore();
    let w=(1365.-x).min(333.);
    if w>1. { d.hit(Action::Deck(Op::Mute(2)),x,y,w,245.); }
}

// The reprise answers with two delayed details from the same instrument.
// Evaluate each pose at its own source frame even when scrubbing backwards.
fn insert(d: &mut Canvas<'_>, s: &Studio, bell: bool) {
    let frame=s.frame.saturating_sub(if bell {3} else {2});
    let p=Phrase::at(s,frame);
    let shot=Shot::at(&s.score,&s.time,frame);
    let mut solo=Solo::pose(&p);
    let (left,focus,center,scale,tilt)=if bell {
        (1121.,(324.,173.),(1235.,327.),2.20,-0.51)
    } else {
        (0.,(116.,186.),(150.,406.),2.91,0.35)
    };
    solo.size=scale;
    solo.tilt=tilt+solo.tilt*0.52;
    let (u,v)=turn(focus,solo.tilt);
    solo.mouth=(center.0-u*scale,center.1-v*scale);
    let mut keys=[false;6];
    if bell {
        d.hit(Action::Deck(Op::Mute(3)),1129.,center.1-88.,229.,177.);
    } else {
        for (i,key) in keys.iter_mut().enumerate() {
            let (x,y)=solo.from_mouth(pearl(i),solo.tilt);
            *key=d.hit(Action::Pad(3,KEYS[i]),x-31.,y-31.,62.,62.);
        }
    }
    d.c.save();
    d.c.begin_path(); d.c.rect(left,0.,320.,810.); d.c.clip();
    d.rect(if bell {NAVY} else {BURGUNDY},left,0.,320.,810.,0.);
    d.dot(if bell {BLUE} else {ROUGE},center.0,center.1,258.+18.*p.accent);
    if bell && !p.muted[3] {
        for j in 0..6 {
            let x=1131.+j as f64*54.;
            let y=267.-j as f64*16.;
            d.path(if j%2==0 {MILK} else {ICE},
                &[(x,y),(x-87.,y-163.-121.*p.sax),(x-49.,y-156.-112.*p.sax)],0.);
        }
    }
    player(d,&p,&solo,&shot,&keys);
    d.c.restore();
}

fn stage(d: &mut Canvas<'_>, p: &Phrase, solo: &Solo, s: &Studio) {
    let amber = p.t>=20. || (8.0..9.5).contains(&p.t);
    let backdrop = if p.hold { NIGHT } else if amber { BURGUNDY } else { SEA };
    d.rect(backdrop,0.,0.,1440.,810.,0.);
    let x = 618.+74.*p.orbit;
    if p.hold {
        d.path(HONEY,&[(0.,211.),(1440.,78.),(1440.,566.),(0.,677.)],0.);
        for i in 0..6 {
            let y=166.+12.*i as f64;
            d.path(OCHRE,&[(1111.,y),(1440.,y-36.)],3.);
        }
        return;
    }
    let spot = if amber { ROUGE } else { BLUE };
    d.path(spot,&[(0.,111.),(1124.,0.),(1440.,0.),(1440.,462.),(0.,807.)],0.);
    for i in 0..15 {
        let u=i as f64*104.-36.+p.orbit*58.;
        let h=532.+49.*(i as f64*3.48).sin();
        d.rect(NAVY,u,h,101.,810.-h,0.);
        for j in 0..5 {
            if (i+j)%3 != 1 { d.rect(spot,u+14.,h+23.+j as f64*44.,56.,9.,0.); }
        }
    }
    let r = 238.+14.*p.bass+18.*p.accent;
    d.dot(if amber {HONEY} else {MILK},x,284.,r);
    // Regular dot screens and offset registration echo a printed sleeve.
    for j in 0..23 {
        for i in 0..13 {
            let u = 136.+i as f64*16.+8.*(j%2) as f64;
            let v = 124.+j as f64*16.;
            d.dot(NAVY,u,v,(1.+(i as f64*0.43)).min(6.));
        }
    }
    for i in 0..6 {
        let v = 103.+i as f64*31.+19.*p.orbit;
        d.path(NIGHT,&[(1021.,v),(1470.,v-164.)],6.);
    }
    if (4.0..9.5).contains(&p.t) || (16.0..22.).contains(&p.t) {
        if p.t>=16. {
            insert(d,s,false);
            insert(d,s,true);
        } else {
            bass(d,p);
            drums(d,p);
        }
        for x in [316.,1114.] { d.rect(NIGHT,x,0.,12.,810.,0.); }
    } else if (2.65..4.).contains(&p.t) {
        answer(d,p,0);
        if p.t>=3.65 { answer(d,p,1); }
    } else {
        d.c.save();
        d.c.translate(solo.mouth.0,solo.mouth.1);
        d.c.scale(solo.size,solo.size);
        d.c.rotate(solo.tilt);
        for i in 0..5 {
            let f=i as f64;
            let height = 120.+120.*p.sax+f*10.;
            let u=289.+42.*f;
            let v=-83.+f*42.;
            d.path(if i%2==0 {HONEY} else {ICE},&[(u,126.),(u+v,126.-height),
                (u+v+37.,116.-height)],0.);
        }
        d.c.restore();
    }
}

pub(super) fn draw(d: &mut Canvas<'_>, s: &Studio, shot: &Shot) {
    let p=Phrase::at(s,s.frame);
    let mut solo=Solo::pose(&p);
    if p.hold {
        solo.mouth=(911.+92.*p.orbit,583.);
        solo.size=3.25;
    }
    d.hit(Action::Deck(Op::Live(8)),0.,0.,78.,810.);
    d.hit(Action::Deck(Op::Live(9)),1368.,0.,72.,810.);
    d.c.save();
    d.c.begin_path(); d.c.rect(0.,0.,1440.,810.); d.c.clip();
    if (16.0..22.).contains(&p.t) {
        // Keep the full bell inside the centre panel at every orbit setting.
        solo.size*=0.91;
        solo.mouth.0=solo.mouth.0.min(1105.-456.*solo.size);
    }
    stage(d,&p,&solo,s);
    let keys=solo.controls(d,&p);
    if p.hold {
        d.c.begin_path();
        d.c.move_to(0.,211.); d.c.line_to(1440.,78.);
        d.c.line_to(1440.,566.); d.c.line_to(0.,677.);
        d.c.close_path(); d.c.clip();
        d.c.translate(solo.mouth.0,solo.mouth.1);
        d.c.scale(solo.size,solo.size);
        portrait(d,&p,&solo);
    } else {
        d.c.save();
        if (16.0..22.).contains(&p.t) {
            d.c.begin_path(); d.c.rect(328.,0.,786.,810.); d.c.clip();
        }
        player(d,&p,&solo,shot,&keys);
        d.c.restore();
        // Print one short diagonal wipe per unison attack, then clear it.
        for at in [8.,8.65,9.,20.,20.65,21.] {
            if (at..at+0.29).contains(&p.t) {
                let x = -200.+1970.*(p.t-at)/0.29;
                d.path(MILK,&[(x,0.),(x+97.,0.),(x-142.,810.),(x-206.,810.)],0.);
            }
        }
    }
    d.c.restore();
}
