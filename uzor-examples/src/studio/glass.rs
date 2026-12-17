//! S033 – A spring made of keys. All positions, including the moving play
//! target, are evaluated from the score clock so capture and scrubbing agree.
use super::*;
use std::f32::consts::TAU;
use uzor_framework::production::geometry::V3 as C;

const WHITE: C = C(255., 255., 255.);
const ICE: C = C(190., 251., 255.);
const SUN: C = C(255., 251., 209.);
const LINE: f32 = 457.;
const SURFACE: f32 = 516.;

fn sq(x: f32) -> f32 { x*x }
fn sat(x: f32) -> f32 { x.clamp(0., 1.) }
fn smooth(x: f32) -> f32 {
    let a = sat(x);
    a*a*(3.-2.*a)
}
fn peak(d: f32) -> f32 { 1./(1.+d*d) }
fn hash(mut h: u32) -> f32 {
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
    (h ^ (h >> 16)) as f32 * (1./4294967296.)
}
fn noise(x: f32, y: f32) -> f32 {
    let (a,b) = (x.floor(), y.floor());
    let (u,v) = (smooth(x-a),smooth(y-b));
    let i = (a as i32 as u32).wrapping_add((b as i32 as u32).wrapping_mul(4099));
    let row = |k: u32| hash(k)*(1.-u) + hash(k.wrapping_add(1))*u;
    row(i)*(1.-v) + row(i.wrapping_add(4099))*v
}

#[derive(Clone, Copy)]
struct Orb {
    x: f32, y: f32, r: f32, stretch: f32, hot: bool,
}
impl Orb {
    fn target(&mut self, d: &mut Canvas<'_>, action: Action) {
        let w = self.r*0.9;
        let h = w*self.stretch;
        self.hot = d.hit(action, (self.x-w) as f64, (self.y-h) as f64, 2.*w as f64, 2.*h as f64);
    }
}
#[derive(Clone, Copy)]
struct Key {
    x: f32, y: f32, w: f32, h: f32,
    age: f32, velocity: u8, lit: f32, hot: bool,
}
struct Song {
    t: f32, phase: f32, gravity: f32, bounce: f32, finish: f32,
    bass: f32, voice: f32, plunge: f32, playing: bool,
    sliders: [f32; 2], globes: [Orb; 3], keys: [Key; 16],
}
impl Song {
    fn pose(d: &mut Canvas<'_>, s: &Studio, shot: &Shot) -> Self {
        let [_,_,_,gravity,bounce,finish,_,_] = super::super::stagecraft::params(s).map(|p| p as f32);
        let t = s.time.beat(s.frame).rem_euclid(20.) as f32;
        let phase = t*TAU/20.;
        let meter = s.mix.levels[s.frame as usize];
        let bass = sat(meter[0] + meter[1]*0.55);
        let voice = sat(meter[3]*1.3);
        // Initial acceleration is gravity-controlled. The rising edge always
        // clears the water on the doubled figure at beat twelve.
        let fall = sat((t-8.)/(1.03-0.44*gravity));
        let rise = smooth((t-10.5)/1.4);
        let plunge = smooth(fall*fall)*(1.-rise);
        let age = (t-11.65).max(0.);
        let spring = (age*5.5).sin()*(-age*(2.-bounce)).exp()*bounce;
        let lift = smooth(t*0.32)-smooth((t-16.)*0.44);
        let mut globes = [
            Orb { x: 718.+47.*phase.sin()+24.*(phase*3.).sin(),
                  y: 313.-53.*lift+16.*(phase*3.).cos()+317.*plunge-96.*spring-10.*voice,
                  r: (169.+6.*bass+4.*voice)*(1.-0.39*plunge),
                  stretch: 1.+0.065*(TAU*fall).sin()-0.12*spring-0.025*bass, hot: false },
            Orb { x: 365.+36.*(phase*2.).cos(), y: 324.+58.*(phase*2.).sin()-16.*meter[2],
                  r: 82.+6.*meter[2], stretch: 1., hot: false },
            Orb { x: 1068.-35.*phase.sin(), y: 281.+61.*(phase*2.+1.9).sin()-14.*voice,
                  r: 95.+6.*voice, stretch: 1., hot: false },
        ];
        globes[1].target(d, Action::Fader(2));
        globes[2].target(d, Action::Fader(3));
        globes[0].target(d, Action::Play);
        let keys = std::array::from_fn(|i| {
            let f = i as f32;
            let u = (f-7.5)/7.5;
            let x = 720.+u*(556.+15.*phase.sin())+6.*(i/4) as f32-9.;
            let age = (t-0.25*f).rem_euclid(4.);
            let velocity = shot.cells[3][i];
            let lit = if velocity == 0 { 0. } else { (-age*6.4).exp() };
            let rebound = lit*(age*17.-0.72).sin();
            let y = 686.-89.*u*u + 10.*(u*4.+phase*3.).sin()
                - rebound*(19.+bounce*32.) - 23.*smooth((t-11.7)*3.)*(1.-smooth(t-15.8));
            let (w,h) = (30.+2.*(1.-u*u), 50.+16.*(1.-u*u)+4.*(f*1.6).cos());
            let hot = d.hit(Action::Pad(3,i), (x-w) as f64, (y-h) as f64, 2.*w as f64, 2.*h as f64);
            Key { x,y,w,h,age,velocity,lit,hot }
        });
        Self { t,phase,gravity,bounce,finish,bass,voice,plunge,playing:s.playing,
               sliders:[shot.trims[2] as f32*0.5, shot.trims[3] as f32*0.5], globes,keys }
    }
}

// Geometry is always in stage pixels. Only the sample density changes in a
// small nested feed. Colour stays floating point through all optical passes.
#[derive(Clone)]
struct Pool {
    w: usize, h: usize, scale: f32, p: Vec<C>,
}
impl Pool {
    fn new(w: usize) -> Self {
        let h = w*9/16;
        Self { w,h,scale:w as f32/1440.,p:vec![C::default();w*h] }
    }
    fn patch(&mut self, x: f32, y: f32, w: f32, h: f32, f: impl Fn(f32,f32,C)->C) {
        let px = 1./self.scale;
        let x0 = ((x-w)*self.scale) as usize;
        let y0 = ((y-h)*self.scale) as usize;
        let x1 = (((x+w)*self.scale).ceil() as usize).min(self.w);
        let y1 = (((y+h)*self.scale).ceil() as usize).min(self.h);
        for j in y0..y1 {
            let v = (j as f32+0.5)*px-y;
            for i in x0..x1 {
                let k = j*self.w+i;
                self.p[k] = f((i as f32+0.5)*px-x,v,self.p[k]);
            }
        }
    }
    fn sample(&self, x: f32, y: f32) -> C {
        let u = (x*self.scale-0.5).clamp(0.,(self.w-2) as f32);
        let v = (y*self.scale-0.5).clamp(0.,(self.h-2) as f32);
        let i = v as usize*self.w+u as usize;
        let row = |k:usize| self.p[k].mix(self.p[k+1],u.fract());
        row(i).mix(row(i+self.w),v.fract())
    }
    fn line(&mut self, a: (f32,f32), b: (f32,f32), r: f32, ink: C, alpha: f32) {
        let (x,y) = (b.0-a.0,b.1-a.1);
        let inv = 1./(x*x+y*y).max(0.001);
        let k = self.scale;
        self.patch(a.0+x*0.5,a.1+y*0.5,x.abs()*0.5+r+2.,y.abs()*0.5+r+2., |u,v,c| {
            let f = ((x*u+y*v)*inv).clamp(-0.5,0.5);
            let d = (sq(u-f*x)+sq(v-f*y)).sqrt();
            c.mix(ink,sat(0.5+k*(r-d))*alpha)
        });
    }
    fn flare(&mut self, x: f32, y: f32, r: f32, power: f32) {
        self.patch(x,y,r,r,|u,v,c| {
            let (a,b) = ((u+0.18*v)/r,(v-0.18*u)/r);
            let f = peak(47.*a)*sq(sat(1.-b.abs()))+peak(41.*b)*sq(sat(1.-a.abs()));
            c + SUN*(power*(f+0.44/(1.+87.*(a*a+b*b))))
        });
    }
    fn garden(&mut self, song: &Song) {
        let px = 1./self.scale;
        let sun = 208.+29.*song.phase.sin();
        let cloud_shift = 48.*song.phase.sin();
        // Sample a turbulent cumulus field on a coarser lattice. Two profiles
        // give a sunlit lip over the lavender underside of each bank.
        let field = |x:f32,y:f32| {
            let u = (x-cloud_shift)/138.;
            let v = y/74.;
            let n = 0.54*noise(u+3.1,v)+0.26*noise(2.3*u,2.1*v)
                +0.135*noise(u*5.3,v*5.07)+0.065*noise(u*12.,v*12.);
            let d = (y-267.+51.*(x*0.005).sin())/157.;
            let tail = sq(sat(1.-(x-701.).abs()/510.));
            n - 0.485 - 0.20*d*d - 0.21*tail
        };
        let stride: usize = 362;
        let clouds:Vec<_> = (0..stride*118).map(|i| {
            field((i%stride) as f32*4.,(i/stride) as f32*4.)
        }).collect();
        let bank = |x:f32,y:f32| {
            let (u,v) = (x*0.25,y*0.25);
            let i = v as usize*stride+u as usize;
            let row = |j:usize| clouds[j]*(1.-u.fract())+clouds[j+1]*u.fract();
            row(i)*(1.-v.fract())+row(i+stride)*v.fract()
        };
        let ridges:Vec<_> = (0..self.w).map(|i| {
            let x = (i as f32+0.5)*px;
            [330.+45.*(x*0.0072+1.6).cos()+6.*(x*0.023).sin(),
             376.+71.*(x*0.0059-0.45).cos(),
             394.-82.*(x*0.0048-0.56).cos(),
             436.-43.*(x*0.006+0.33).cos()]
        }).collect();
        for j in 0..(self.scale*LINE).ceil() as usize {
            let y = (j as f32+0.5)*px;
            let u = y/LINE;
            let zenith = C(5.,87.,201.).mix(C(22.,186.,253.),sat(u*2.35));
            let sky = zenith.mix(C(235.,255.,254.),smooth((u-0.19)*1.21));
            let dy = y-111.;
            for (i,hills) in ridges.iter().enumerate() {
                let x = (i as f32+0.5)*px;
                let dx = x-sun;
                let r2 = dx*dx+dy*dy;
                let glow = 1./(1.+r2*0.000039);
                let mut c = sky.mix(ICE,glow*0.64);
                let f = bank(x,y);
                if f > -0.07 {
                    let shadow = sat(0.79+3.9*(f-bank(x+4.,y+8.))-0.46*f);
                    c = c.mix(C(138.,187.,227.).mix(WHITE,shadow),smooth((f+0.07)*8.));
                }
                c = c + SUN*(0.43*sq(glow)*glow+sat((1480.-r2)*0.004));
                for (n,&edge) in hills.iter().enumerate() {
                    if y < edge-1. { continue; }
                    let f = sat((y-edge)/(LINE+2.-edge).max(1.));
                    let stripe = noise(x*0.009,0.014*y);
                    let grain = hash((i+j*self.w) as u32)-0.5;
                    let g = match n {
                        0 => C(78.,173.,175.).mix(ICE,0.35+0.42*f),
                        1 => C(170.,235.,65.).mix(C(15.,142.,101.),sat(f+stripe*0.22)),
                        2 => C(188.,245.,39.).mix(C(1.,135.,67.),sat(f*0.93+stripe*0.24)),
                        _ => C(105.,206.,30.).mix(C(3.,109.,71.),sat(f*1.09)),
                    };
                    let ground = g*(0.91+0.17*stripe+0.084*grain)+SUN*(0.19*peak((y-edge)/3.));
                    c = c.mix(ground,sat(y-edge+0.5));
                }
                self.p[j*self.w+i] = c;
            }
        }
        self.flare(sun,111.,165.,0.55);
        // A wind farm gives the landscape a scale and a second moving clock.
        for (i,(x,y,h)) in [(85.,320.,77.),(161.,322.,111.),(244.,336.,67.),(1265.,336.,52.)]
            .into_iter().enumerate() {
            let hub = y-h;
            self.line((x+1.8,y),(x+1.,hub),1.9,C(89.,152.,175.),0.8);
            self.line((x,y),(x,hub),1.65,WHITE,0.98);
            for j in 0..3 {
                let phi = 3.*song.phase+1.71*i as f32+TAU*j as f32/3.;
                let (s,c) = phi.sin_cos();
                let p = |r:f32| (x+h*c*r,hub+h*s*r);
                self.line(p(0.),p(0.19),2.,WHITE,0.99);
                self.line(p(0.19),p(0.47),1.2,WHITE,0.96);
            }
        }
        for i in 0..68 {
            let x = 1440.*hash(i*63+86);
            let y = 439.-12.*hash(i*159+7);
            let h = 6.+21.*hash(i*191+2);
            self.line((x,y),(x,y-h*0.65),h*0.15,C(8.,111.,65.),0.84);
            self.line((x-h*0.07,y-h*0.29),(x-h*0.07,y-h*0.74),h*0.086,C(112.,193.,42.),0.94);
        }
    }
    fn lagoon(&mut self, song: &Song) {
        let water = (self.scale*LINE).ceil() as usize;
        let px = 1./self.scale;
        let sun = 208.+29.*song.phase.sin();
        let phase = song.phase;
        let hero = song.globes[0];
        let plunge = song.plunge;
        let (age,power) = if song.t < 8.15 { (song.t,0.43) }
            else if song.t < 11.41 { (song.t-8.15,1.) }
            else if song.t < 18. { (song.t-11.41,1.) }
            else { (song.t-18.,0.78) };
        let swell = sat(1.-age*0.39)*power;
        let wake = age*(164.+56.*song.bounce);
        for j in water..self.h {
            let y = (j as f32+0.5)*px;
            let v = (y-LINE)/(810.-LINE);
            let surface = C(13.,162.,216.).mix(C(22.,227.,217.),v);
            let arc = 42.*(1.+6.*v).ln();
            let luma = (arc*1.52-6.*phase).sin();
            let swell_y = sq((y-SURFACE)*3.9);
            let segment = hash(j as u32*37)-0.5;
            for i in 0..self.w {
                let x = (i as f32+0.5)*px;
                let r = (sq(x-hero.x)+swell_y).sqrt();
                let wave = if swell > 0. {
                    let d = r-wake;
                    swell*(peak(d/7.)-0.8*peak((d+12.)/7.)+0.62*peak((d+27.)/7.))
                } else {0.};
                let a = (x*0.053+arc*0.82+3.*phase).sin();
                let b = noise(x*0.020+0.4*phase.sin(),y*0.27)-0.5;
                let bend = (6.*luma+7.*a+36.*b+7.*segment)*(0.23+v)+wave*49.;
                let sx = ((x+bend*0.53)*self.scale).clamp(0.,(self.w-1) as f32) as usize;
                let sy = ((LINE-3.-v*388.+bend)*self.scale).clamp(0.,(water-1) as f32) as usize;
                let reflection = self.p[sy*self.w+sx];
                let glint = sat((a+2.7*b+luma-1.42)*1.8);
                let path = peak((x-sun+bend*2.)/(52.+105.*v));
                let depth = sat((y-LINE)*0.024);
                let caustic = peak(9.*(a+0.34*luma+(0.027*x+arc-4.*phase+0.6*b).sin()));
                let mut c = surface.mix(reflection,0.68-0.47*depth+0.05*a+0.12*b);
                c = c + ICE*(caustic*v*0.24+glint*0.18+0.26*wave)
                    + SUN*(path*(0.1+1.5*glint)+sat(wave-0.52)*1.14);
                c = c.mix(C(0.,99.,143.),peak(r/154.)*0.48*(1.-plunge));
                self.p[j*self.w+i] = c;
            }
        }
        // Diffraction traces crossing behind the lenses, with an echo below.
        for j in 0..3 {
            let mut last = (0.,0.);
            for i in 0..=180 {
                let x = i as f32*8.;
                let (s,c) = (x*0.0044+phase+j as f32*0.13).sin_cos();
                let p = (x,336.+126.*s+36.*c+23.*j as f32+35.*song.plunge);
                if i > 0 {
                    self.line(last,p,if j==1 {3.8}else{0.95},WHITE,0.09+0.17*c.abs());
                }
                last = p;
            }
        }
    }

    fn lens(&mut self, base: &Pool, song: &Song, id: usize) {
        let orb = song.globes[id];
        let (r,h) = (orb.r,orb.r*orb.stretch);
        let dye = [C(8.,128.,241.), C(75.,199.,10.), C(4.,197.,206.)][id];
        let pigment = [C(0.,62.,163.),C(17.,139.,61.),C(0.,109.,173.)][id];
        let gain = if id == 0 { 0. } else { song.sliders[id-1] };
        let finish = song.finish;
        let phase = song.phase;
        let scale = self.scale;
        let wet = if id == 0 {song.plunge} else {0.};
        let spec = -0.37+0.075*phase.cos();
        self.patch(orb.x,orb.y,r+2.,h+2., |u,v,bg| {
            let x = u/r;
            let surface = orb.y+v-SURFACE;
            let water = if id == 0 { smooth((surface+2.)/5.) } else { 0. };
            let dy = water*(3.25*(u*0.062+v*0.17+phase*6.).sin()
                +2.*(u*0.02-v*0.21+phase*3.).sin());
            let y = (v+dy)/h;
            let radial = x*x+y*y;
            if radial > 1.034 { return bg; }
            let z = sat(1.-radial).sqrt();
            let rho = radial.sqrt();
            let edge = (1.-rho)*r;
            let cover = sat(0.5+edge*scale);
            if cover <= 0. {return bg;}
            // Trace through both sides of a water sphere (n = 1.34).
            // Project the emergent ray onto the scenery behind the shell.
            let eta = 0.746+water*0.116;
            let refr = (1.-eta*eta*radial).max(0.).sqrt();
            let bend = (refr-z*eta)*(z*refr+eta*radial);
            let mag = 2.*eta*refr-1.-4.65*bend;
            let source = base.sample(orb.x+u*mag,orb.y+v*mag);
            let reflected = base.sample(720.+1380.*x*z,LINE+820.*y*z);
            let level = if id==0 {0.} else { smooth((y-(1.-2.*gain)+0.01)*44.) };
            let mut c = source.mix(dye,0.33+0.17*level+0.11*song.voice)
                .mix(pigment,sat(0.38+0.18*y-0.33*radial+0.13*x));
            c = c.mix(reflected,0.12+0.34*sq(1.-z));
            // A soft focus of refracted light reaches the lower hemisphere.
            let arc = sq((y-0.62)*2.3)+sq((x-0.14)*1.26);
            let caustic = sat(1.-arc)*(0.6+0.4*z);
            c = c + ICE*(caustic*(0.48+0.33*finish)+0.09*level);
            if id>0 { c = c+ICE*(0.55*peak((y-1.+2.*gain)*r)); }
            let icon = match id {
                0 if song.playing => (x.abs()-0.159).abs().max(0.0).max(y.abs()-0.189)-0.079,
                0 => (-x-0.166).max((x+1.66*y.abs()-0.333)*0.517),
                1 => {
                    let xx = (x*5.2).round().clamp(-1.,1.);
                    (x-xx*0.192).abs().max(y.abs()-0.25+xx.abs()*0.126)-0.057
                }
                _ => {
                    let stem = (x-0.109).abs().max((y+0.029).abs()-0.183)-0.036;
                    let head = ((sq(x+0.015)+sq((y-0.165)*1.17)).sqrt()-0.16).min(stem);
                    head.min((x-0.192).abs().max((y+0.181+x*0.27).abs()+0.028)-0.111)
                }
            };
            let glyph = sat(0.5-icon*r*scale);
            c = c.mix(pigment,0.47*peak((icon*r-2.)/3.));
            c = c.mix(WHITE,0.91*glyph);
            // Convex highlight with a hard lower boundary, two studio
            // reflections, a narrow meniscus and a travelling solar glint.
            let sheen = sat((-y-0.21-0.16*x*x+0.09*x)*r)
                *smooth((1.-rho)*7.5)*sat(-y*0.72-0.08*x);
            let band = sat(1.-sq((x+0.73)*13.)-sq((y+0.32)*3.9));
            let sun = 1./(1.+(sq(x-spec)+sq(y+0.61))*(140.+finish*220.));
            let rim = peak((edge-2.)/1.26)+0.64*peak((edge-6.2)/1.54);
            c = c.mix(WHITE,sat(0.49*sheen+0.19*band+0.32*sq(1.-z)));
            c = c+WHITE*((0.26+0.55*finish)*rim+sun*1.34)
                + ICE*((if orb.hot {0.35}else{0.})+0.32*song.voice*caustic);
            c = c.mix(C(0.,146.,190.),water*(0.27+0.21*wet));
            c = c+WHITE*(0.52*peak(surface/1.36)*wet);
            bg.mix(c,cover)
        });
        // The reflection uses the resolved icon and specular highlights. It
        // shortens as the object passes through the plane of the water.
        let y0 = if id == 0 { SURFACE } else { LINE+18. };
        let limit = (2.*y0-orb.y+h).min(810.);
        for j in ((y0*self.scale).ceil() as usize)..((limit*self.scale) as usize) {
            let y = (j as f32+0.5)/self.scale;
            let dist = y-y0;
            let jitter = ((y*0.29+phase*5.).sin()+hash(j as u32*91)-0.5)*8.;
            let yr = 2.*y0-y+jitter;
            let alpha = (1.-wet)*sat(0.45-dist*0.0014);
            let start = ((orb.x-r-22.)*self.scale) as usize;
            let stop = (((orb.x+r+22.)*self.scale) as usize).min(self.w);
            for i in start..stop {
                let x = (i as f32+0.5)/self.scale;
                let xr = x+jitter+4.*(x*0.057+y*0.49+phase*5.).sin();
                if sq((xr-orb.x)/r)+sq((yr-orb.y)/h) < 1. && yr < y0 {
                    let b = self.sample(xr,yr);
                    let k = j*self.w+i;
                    self.p[k] = self.p[k].mix(b,alpha);
                }
            }
        }
        let glint = (0.46+finish*0.44)*(0.51+0.58*song.voice)*(1.-wet);
        self.flare(orb.x+spec*r,orb.y-0.61*h,r*0.36,glint);
        self.flare(orb.x+0.826*r,orb.y+0.53*h,r*0.18,glint*0.86);
    }
    fn keyboard(&mut self, base: &Pool, song: &Song) {
        let scale = self.scale;
        for (i,key) in song.keys.iter().enumerate() {
            let Key {x,y,w,h,velocity,lit,hot,..} = *key;
            let on = velocity > 0;
            let hit = if hot { 1. } else { lit };
            let dye = if on {C(21.,194.,127.)} else {C(29.,136.,228.)};
            let lamp = if velocity == 2 { SUN } else { C(194.,255.,76.) };
            let shine = song.finish;
            let cursor = ((song.t*4.) as usize)%16 == i;
            self.patch(x+5.,y+h+11.,w*1.7,31.,|u,v,c| {
                let d = sq(u/(w*1.7))+sq(v/29.);
                c.mix(C(0.,81.,125.),sq(sat(1.-d))*0.54)
                    + ICE*(peak((d-0.44)*12.)*0.36*lit)
            });
            self.patch(x,y+6.,w+5.,h+10., |u,v,bg| {
                let radius = w*0.58;
                let axis = |v:f32| {
                    let a = u.abs()-w+radius;
                    let b = v.abs()-h+radius;
                    (sq(a.max(0.))+sq(b.max(0.))).sqrt()+a.max(b).min(0.)-radius
                };
                let edge = -axis(v+6.);
                let side = sat((0.5-axis(v-5.)*scale).max(0.));
                let rim = sat(0.5+edge*scale);
                let body = C(0.,71.,132.).mix(ICE,0.12+0.29*peak((u+w-9.)*0.4));
                let back = bg.mix(body,side*0.85);
                if rim <= 0. { return back; }
                let a = u/w;
                let b = (v+6.)/h;
                let lens = sat(1.-edge/13.);
                let image = base.sample(x+u*(0.68-0.45*lens), y+(v+6.)*(0.73-0.46*lens));
                let mut c = image.mix(dye,if on {0.64}else{0.51});
                c = c.mix(C(0.,78.,147.),0.34*sq(sat(1.-b*b))+0.18*sat(a));
                let top = smooth((-b-0.19-0.15*a*a)*44.)*sat(-b+0.17);
                c = c.mix(WHITE,0.41*top);
                c = c + ICE*(0.24*peak((a+0.764)*6.)+0.36*peak((a-0.84)*9.)
                    + 0.31*sat(b)+0.23*lamp_energy(a,b));
                c = c.mix(lamp,0.07*velocity as f32+0.15*hit);
                let stone = (u*u+sq(v-h*0.26)).sqrt();
                let mut dot = C(1.,81.,131.);
                if on { dot = lamp.mix(WHITE,0.19*lit); }
                c = c.mix(dot,sat(7.5-stone));
                let focus = if cursor { 0.46*peak((edge-3.4)/2.1) } else { 0. };
                let bloom = 0.54*peak((stone-8.3)/0.88)+0.86*peak((edge-1.6)/1.07)*shine
                    + 0.28*peak((edge-5.2)/1.5)+focus;
                c = c.mix(WHITE,(bloom+0.15*hit).min(0.93));
                back.mix(c,rim)
            });
            if hot || lit > 0.08 {
                self.flare(x-w*0.62,y-h*0.89,20.+hit*19.,0.27+0.48*hit);
            }
        }
    }

    fn bead(&mut self, base: &Pool, x: f32, y: f32, r: f32, stretch: f32) {
        if r < 0.58 { return; }
        let scale = self.scale;
        self.patch(x,y,r+2.,r*stretch+2.,|u,v,bg| {
            let a = u/r;
            let b = v/(r*stretch);
            let d = (a*a+b*b).sqrt();
            let mask = sat(0.5+(1.-d)*r*scale);
            if mask == 0. {return bg;}
            let n = sat(1.-d*d).sqrt();
            let zoom = 0.35+1.6*(1.-n);
            let c = base.sample(x-u*zoom,y-v*zoom);
            let lip = peak((d-0.91)*18.);
            let spec = sat(1.-16.*sq(a+0.35)-29.*sq(b+0.51));
            let spot = sat(1.-3.*sq(a-0.16)-18.*sq(b-0.68));
            let glass = c.mix(C(0.,99.,141.),0.16+0.36*sq(d))
                + WHITE*(0.68*lip+0.99*spec+0.62*spot+0.15*sat(-b));
            bg.mix(glass,mask)
        });
    }

    fn spray(&mut self, base: &Pool, song: &Song) {
        let hero = song.globes[0];
        let phase = song.phase;
        // The large transparent bead passes across and through the player
        // before breaking free on the upper side. Change of apparent size
        // and lateral position follows the curvature of that first lens.
        let q = (song.t-8.25)/3.98;
        if (0.0..1.).contains(&q) {
            let angle = q*TAU;
            let yy = (0.5-q)*3.2;
            let inside = smooth((1.-yy.abs())*4.);
            let x = hero.x+hero.r*(0.33*angle.sin()-0.17)*(1.-0.45*inside);
            let y = hero.y+hero.r*yy;
            let r = (29.+18.*inside)*(0.5*angle).sin();
            self.bead(base,x,y,r,1.+0.08*(angle*5.).sin());
        }
        let clock = song.t;
        // Pan positions and attacks of the bubble voice in composer/venues.
        for (i,(when,pan)) in [(0.,-0.47),(1.5,0.49),(3.25,0.13),(4.,-0.58),
            (5.75,0.59),(7.5,0.26),(8.,0.05),(8.5,-0.44),(9.5,0.32),(10.5,-0.42),
            (11.,0.23),(11.5,0.51),(12.,-0.12),(14.,0.38),(15.5,-0.32),(16.,0.24),
            (17.5,-0.18),(18.,0.)].into_iter().enumerate() {
            let age = clock-when;
            let main = i == 0 || i == 6 || i == 12 || i == 17;
            let x: f32 = 720.+pan*840.;
            let duration = if main {1.8} else {1.17};
            let q = age/duration;
            if !(-0.3..1.).contains(&q) { continue; }
            if q < 0. {
                if main {
                    let height = 308.*sq(q/0.3);
                    self.bead(base,x,SURFACE-height,17.*sat((q+0.3)*28.),1.33);
                }
                continue;
            }
            let count = if main {24} else {9};
            for j in 0..count {
                let seed = i as u32*304+j*31;
                let life = 0.48+0.52*hash(seed+2);
                let v = q/life;
                if v>=1. { continue; }
                let speed = (hash(seed+7)-0.5)*if main {572.} else {246.};
                let h = (32.+152.*hash(seed+12))*(0.55+0.74*song.bounce)
                    *(1.31-0.67*song.gravity)*if main {1.14} else {0.53};
                let dx = v*speed;
                let dy = 4.*h*v*(v-1.);
                let r = (1.1+8.*sq(hash(seed+9)))*sat((1.-v)*5.);
                self.bead(base,x+dx,SURFACE+dy+13.*hash(seed+3),r,1.+0.33*sq(2.*v-1.));
            }
            self.flare(x,SURFACE,if main {165.}else{63.},sat(1.-q*5.)*0.96);
        }
        for key in &song.keys {
            if key.age < 0.73 && key.velocity > 0 {
                let q = key.age/0.73;
                self.bead(base,key.x+q*13.,key.y-key.h-8.-(46.+song.bounce*43.)*4.*q*(1.-q),
                          8.5*sat(2.-2.*q),1.+0.15*sq(2.*q-1.));
            }
        }
        // Sparse near-field beads and out-of-focus sun points at the edges.
        for i in 1..=49 {
            let u = (hash(342*i)+song.t*0.05).fract();
            let coast = 29.+296.*hash(i*79)+32.*(TAU*u+phase*2.).sin();
            let x = if i%2==0 {coast} else {1440.-coast};
            let y = 604.-650.*u;
            let r = (2.+26.*hash(i*9).powi(4))*smooth((1.-u)*8.)*smooth(u*7.);
            self.bead(base,x,y,r,1.);
            if i%6==0 { self.flare(x,y,1.9*r,0.32+0.41*song.bass); }
        }
    }

    fn finish(&self, d: &mut Canvas<'_>) {
        let mut bytes = vec![255u8;self.p.len()*4];
        for (i,b) in bytes.chunks_exact_mut(4).enumerate() {
            let u = (i%self.w) as f32/self.w as f32-0.5;
            let v = (i/self.w) as f32/self.h as f32-0.5;
            let c = self.p[i]*(1.-0.22*(u*u+v*v));
            let grain = (hash(i as u32)-0.5)*3.;
            b[0] = (c.0+grain) as u8;
            b[1] = (c.1+grain) as u8;
            b[2] = (c.2+grain) as u8;
        }
        if let Some(target) = d.c.image_painter() {
            target.draw_image_rgba(&bytes,self.w as u32,self.h as u32,0.,0.,1440.,810.);
        }
    }
}

fn lamp_energy(x: f32,y: f32) -> f32 {
    sat(1.-sq(1.3*x)-sq((y-0.64)*3.5))
}

pub(super) fn draw(d: &mut Canvas<'_>, s: &Studio, shot: &Shot) {
    // Cut on the glint of step 13, then track the bead crossing the submerged
    // player. The outer scene lens clips both the image and the projected hits.
    let t = s.time.beat(s.frame).rem_euclid(20.) as f32;
    let pad = 1.9*(smooth((t-2.8)/0.2)*(1.-smooth((t-3.94)/0.2))) as f64;
    let bead = 2.52*(smooth((t-9.36)/0.3)*(1.-smooth((t-10.67)/1.33))) as f64;
    let zoom = 1.+pad+bead;
    let left = -1356.*pad-710.*bead;
    let top = -688.*pad-614.*bead;
    let (x,y,scale) = (d.x,d.y,d.scale);
    d.c.save();
    d.c.translate(left,top);
    d.c.scale(zoom,zoom);
    d.x += left*scale;
    d.y += top*scale;
    d.scale *= zoom;
    let song = Song::pose(d,s,shot);
    if d.c.image_painter().is_some() {
        let width = if d.scale < 0.52 {640} else if s.playing && d.scale < 1.4 {960} else {1440};
        let mut pool = Pool::new(width);
        pool.garden(&song);
        pool.lagoon(&song);
        let mut base = pool.clone();
        for i in [1,2,0] { pool.lens(&base,&song,i); }
        base.p.copy_from_slice(&pool.p);
        pool.keyboard(&base,&song);
        base.p.copy_from_slice(&pool.p);
        pool.spray(&base,&song);
        pool.finish(d);
    }
    d.c.restore();
    d.x = x;
    d.y = y;
    d.scale = scale;
}
