//! Lost signal / incoming call / contact / orbital reply.
//! Angles, pulse trains and the LCD are functions of one immutable shot.
//! The transmitter is a stack of curved cross-sections, including the back
//! shell. Its projected key positions drive both the artwork and the controls.
use super::*;
use std::f32::consts::TAU;
use std::ops::{Add, Mul};
use uzor::render::{TextAlign, TextBaseline};

const MINT: &str = "#c8ff6a";
const BLUE_GLASS: &str = "#70f9ff";
const ICE: &str = "#ecf9ff";

#[derive(Clone, Copy, Default)]
struct Rgb(f32, f32, f32);
impl Add for Rgb {
    type Output = Self;
    fn add(self, b: Self) -> Self { Self(self.0+b.0, self.1+b.1, self.2+b.2) }
}
impl Mul<f32> for Rgb {
    type Output = Self;
    fn mul(self, k: f32) -> Self { Self(self.0*k, self.1*k, self.2*k) }
}
impl Rgb {
    fn blend(self, b: Self, k: f32) -> Self {
        let f = k.clamp(0., 1.);
        self*(1.-f) + b*f
    }
    fn bytes(self) -> [u8; 4] { [self.0 as u8, self.1 as u8, self.2 as u8, 255] }
}
const SNOW: Rgb = Rgb(239., 253., 255.);
const CYAN: Rgb = Rgb(52., 240., 246.);
const LIME: Rgb = Rgb(189., 255., 95.);
const BLACK: Rgb = Rgb(4., 10., 25.);

fn hash(i: u32) -> f32 {
    let n = (i ^ (i >> 16)).wrapping_mul(0x21f0_aaad);
    let n = (n ^ (n >> 15)).wrapping_mul(0x735a_2d97);
    (n ^ (n >> 15)) as f32 * (1. / 4294967296.)
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t*t*(3.-2.*t)
}

fn band(x: f32, r: f32) -> f32 { (1. - x.abs()/r).max(0.) }

fn capsule(x: f32, y: f32, a: f32, b: f32, r: f32) -> f32 {
    let dx = x.abs() - a + r;
    let dy = y.abs() - b + r;
    if dx < 0. || dy < 0. { dx.max(dy)-r }
    else { (dx*dx + dy*dy).sqrt()-r }
}

#[derive(Clone, Copy)]
struct ShotTime {
    t: f32,
    shot: usize,
    gain: f32,
    orbit: f32,
    bass: f32,
    hats: f32,
    voice: f32,
    close: f32,
    answer: f32,
    step: usize,
}

impl ShotTime {
    fn moment(t: f32) -> Self {
        Self {
            t, shot: if t < 8. { 0 } else if t < 16. { 1 } else if t < 20. { 2 } else { 3 },
            close: smooth((t-15.35)/0.82) - smooth((t-19.32)/0.93),
            answer: smooth((t-19.66)/0.7), gain: 1., bass: 0., hats: 0.,
            orbit: 0., voice: 0., step: 0,
        }
    }
    fn read(s: &Studio) -> Self {
        let t = s.time.beat(s.frame).rem_euclid(28.) as f32;
        let gain = 0.32 + s.live_param(9) as f32*1.36;
        let levels = s.mix.levels[s.frame as usize];
        Self {
            gain, orbit: s.live_param(8) as f32 - 0.5,
            bass: (0.67*levels[1] + 0.33*levels[0])*gain,
            voice: levels[3]*gain,
            step: (s.time.step(s.frame) % 16) as usize,
            ..Self::moment(t)
        }
    }
}

#[derive(Clone, Copy)]
struct Pose {
    cx: f32,
    cy: f32,
    zoom: f32,
    roll: f32,
    sin: f32,
    cos: f32,
}

impl Pose {
    fn at(clock: ShotTime) -> Self {
        let ShotTime { t, orbit, close, bass, shot, .. } = clock;
        let ring = if shot == 1 { (1.-(t*0.5).fract()).powi(3) } else { 0. };
        let drift = (t*0.27).sin();
        let yaw = (0.49*(t*0.44-0.8).sin() + 0.78*orbit + 0.38*(1.-smooth(t/3.)))
            * (1.-0.74*close);
        let roll = (0.24*(t*0.31+0.9).cos() + 0.11*drift + 0.16*orbit
            + ring*0.061*(t*17.).sin()) * (1.-0.73*close);
        let (sin, cos) = yaw.sin_cos();
        // Fit the aerial as well as the shell until the intentional push-in.
        let (s,c) = roll.sin_cos();
        let above = 393.*c - 83.*cos*s;
        let below = 201.*c + ((79.*c).powi(2) + (151.*s).powi(2)).sqrt();
        let zoom = (1.015 + 0.047*drift + 0.041*bass).min(751./(above+below));
        let cy = 440. + 17.*(t*0.61).sin() + ring*7.*(t*19.).cos();
        let fitted = cy.clamp(31. + zoom*above, 789. - zoom*below);
        Self {
            cx: 990. + 59.*drift - 150.*close + 46.*orbit + 54.*(1.-smooth(t/3.)),
            cy: fitted + (cy+229.-fitted)*close,
            zoom: zoom + 1.57*close,
            roll, sin, cos,
        }
    }
    fn project(self, x: f32, y: f32, z: f32) -> (f64, f64) {
        let u = x*self.cos + z*self.sin;
        let (s, c) = self.roll.sin_cos();
        ((self.cx + self.zoom*(u*c-y*s)) as f64, (self.cy + self.zoom*(u*s+y*c)) as f64)
    }
    fn front(self, x: f32, y: f32) -> (f64, f64) {
        let (a, b) = section(y);
        let k = (x/a).abs().min(1.);
        self.project(x, y, b*(1.-k.powi(4)).sqrt().sqrt())
    }
    fn antenna(self) -> (f64, f64) { self.project(83., -386., 0.) }
}

// A laminated, waisted body with a superelliptical section (x/a)^4+(z/b)^4=1.
fn section(y: f32) -> (f32, f32) {
    let cap = ((y.abs()-201.)/79.).clamp(0., 1.);
    let edge = (1.-cap*cap).sqrt();
    let grip = (0.013*y+0.47).cos();
    ((136.-11.*grip)*edge, (37.-3.3*grip)*edge)
}

fn key(i: usize) -> (f32, f32) {
    if i < 12 {
        let u = (i%3) as f32-1.;
        (u*76., 82. + (i/3) as f32*45. - 5.*u.abs())
    } else {
        (if i%2 == 0 { -81. } else { 81. }, if i < 14 { -1. } else { 36. })
    }
}

fn targets(d: &mut Canvas<'_>, pose: Pose, row: usize) -> [bool; 17] {
    d.hit(Action::Deck(Op::Live(8)), 0., 0., 250., 810.);
    d.hit(Action::Deck(Op::Live(9)), 1290., 0., 150., 810.);
    std::array::from_fn(|i| {
        let (x, y, w, h, action) = if i == 16 {
            (0., 18., 51., 51., Action::Play)
        } else {
            let (x, y) = key(i);
            (x, y, 52., if i < 12 { 31. } else { 27. }, Action::Pad(row, i))
        };
        let (u, v) = pose.front(x, y);
        let half_x = (0.5*w*pose.zoom*pose.cos) as f64;
        let half_y = (0.5*h*pose.zoom) as f64;
        let left = (u-half_x).max(0.);
        let top = (v-half_y).max(0.);
        let width = (u+half_x).min(1440.)-left;
        let height = (v+half_y).min(810.)-top;
        width > 1. && height > 1. && d.hit(action, left, top, width, height)
    })
}

// Column masks for the LCD and the laser-etched legends below it.
fn glyph(c: u8) -> [u8; 5] {
    match c {
        b'0' => [62,65,65,65,62], b'1' => [0,66,127,64,0], b'2' => [98,81,73,73,70],
        b'3' => [34,65,73,73,54], b'4' => [24,20,18,127,16], b'5' => [39,69,69,69,57],
        b'6' => [62,73,73,73,50], b'7' => [1,97,17,9,7], b'8' => [54,73,73,73,54],
        b'9' => [6,73,73,73,62], b'*' => [20,8,62,8,20], b'#' => [20,127,20,127,20],
        b'A' => [126,9,9,9,126], b'B' => [127,73,73,73,54], b'C' => [62,65,65,65,34],
        b'D' => [127,65,65,34,28], b'E' => [127,73,73,73,65], b'F' => [127,9,9,9,1],
        b'G' => [62,65,73,73,122], b'H' => [127,8,8,8,127], b'I' => [0,65,127,65,0],
        b'J' => [32,64,65,63,1], b'K' => [127,8,20,34,65], b'L' => [127,64,64,64,64],
        b'M' => [127,2,12,2,127], b'N' => [127,4,8,16,127], b'O' => [62,65,65,65,62],
        b'P' => [127,9,9,9,6], b'Q' => [62,65,81,33,94], b'R' => [127,9,25,41,70],
        b'S' => [38,73,73,73,50], b'T' => [1,1,127,1,1], b'U' => [63,64,64,64,63],
        b'V' => [31,32,64,32,31], b'W' => [63,64,56,64,63], b'X' => [99,20,8,20,99],
        b'Y' => [3,4,120,4,3], b'Z' => [97,81,73,69,67], b'.' => [0,96,96,0,0],
        b':' => [0,54,54,0,0], b'/' => [96,16,8,4,3], _ => [0; 5],
    }
}

fn legend(text: &[u8], x: f32, y: f32, pitch: f32) -> bool {
    let u = (x/pitch + 3.*text.len() as f32 - 0.5).floor() as i32;
    let v = (y/pitch + 3.5).floor() as i32;
    if !(0..7).contains(&v) || u < 0 || u%6 == 5 { return false; }
    text.get(u as usize/6).is_some_and(|&ch| glyph(ch)[u as usize%6] & (1 << v) != 0)
}

const LW: usize = 152;
const LH: usize = 102;
struct Lcd {
    dots: [u8; LW*LH],
    glow: Rgb,
}

impl Lcd {
    fn text(&mut self, text: &str, x: usize, y: usize, scale: usize) {
        let start = x - (6*text.len()-1)*scale/2;
        for (i, c) in text.bytes().enumerate() {
            for (j, bits) in glyph(c).into_iter().enumerate() {
                for k in 0..7 {
                    if bits & (1<<k) == 0 { continue; }
                    for row in 0..scale {
                        let at = (y+k*scale+row)*LW + start + (i*6+j)*scale;
                        self.dots[at..at+scale].fill(245);
                    }
                }
            }
        }
    }

    fn new(s: &Studio, clock: ShotTime) -> Self {
        let glow = [Rgb(150., 213., 233.), Rgb(197., 255., 119.), Rgb(218., 255., 150.),
            Rgb(129., 255., 205.)][clock.shot];
        let mut lcd = Self { dots: [0; LW*LH], glow: glow*(0.89 + 0.16*clock.hats + 0.08*clock.voice) };
        let sec = s.frame / s.time.fps;
        lcd.text(&format!("{:02}:{:02}", (sec/60)%100, sec%60), 129, 5, 1);
        lcd.text(&TRACKS[s.deck.voice].to_ascii_uppercase(), 75, 5, 1);
        let power = s.mix.peaks[s.frame as usize];
        for i in 0..6 {
            for y in 10-i..=11 {
                let x = y*LW + 8 + i*4;
                lcd.dots[x..x+3].fill(if power*8. > i as f32 { 245 } else { 51 });
            }
        }
        lcd.dots[15*LW+6..16*LW-6].fill(127);

        // A rotating radar gate acquires a return, then the return sends a
        // reply from its own position. Fine transients modulate persistence.
        let angle = clock.t*TAU/4.;
        let (sweep, axis) = angle.sin_cos();
        let phase = (clock.t*0.5).fract();
        for j in 17..59 {
            for i in 5..LW-5 {
                let x = i as f32 - 75.;
                let y = j as f32 - 38.;
                let r = (x*x+y*y).sqrt();
                let mut ink = 0.;
                if r <= 20. {
                    let arc = x*axis + y*sweep;
                    let side = x*sweep - y*axis;
                    if arc > 0. && side >= 0. {
                        ink = 180.*band(side, arc + 0.8);
                    }
                    if x == 0. || y == 0. { ink += 52.; }
                    if (r-19.).abs() < 0.64 || (r-10.).abs() < 0.5 { ink += 108.; }
                    if clock.shot >= 1 && (x-10.).powi(2)+(y+6.).powi(2) < 7. {
                        ink += 188. + 55.*clock.hats;
                    }
                } else if clock.shot != 0 {
                    let v = ((x.abs()-21.)*0.0625 + y*y*0.00165 - phase).rem_euclid(1.);
                    ink = 215. * band(v-0.5, 0.068) * (1.-y.abs()/24.);
                }
                lcd.dots[j*LW+i] = ink as u8;
            }
        }
        let status = ["NO SIGNAL", "CALLING", "CONTACT", "HELLO"][clock.shot];
        lcd.text(status, 76, 61, 2);
        let wave = s.mix.scope(s.frame, s.time.hop());
        let mut prev = 88;
        for (i, v) in wave.into_iter().enumerate() {
            let y = (88. + v*12.).round().clamp(78., 98.) as usize;
            for k in y.min(prev)..=y.max(prev) {
                lcd.dots[k*LW+i+4] = if clock.shot == 0 { 103 } else { 215 };
            }
            prev = y;
        }
        lcd
    }

    fn sample(&self, x: f32, y: f32) -> Rgb {
        let u = (x/200. + 0.5)*LW as f32;
        let v = (y/136. + 0.5)*LH as f32;
        let ink = self.dots[(v as usize).min(LH-1)*LW + (u as usize).min(LW-1)];
        let grid = if u.fract()<0.12 || v.fract()<0.12 { 0.91 } else { 1. };
        let shade = (0.99 - 0.18*(x*0.01).powi(4) - 0.11*(y/68.).powi(4))*grid;
        (self.glow*shade).blend(Rgb(13., 39., 37.), ink as f32 / 255.)
    }
}

// Continuous value noise. Sampling the same time and position is independent
// of the direction of playback, including in the rotating atmosphere.
fn cloud(x: f32, y: f32) -> f32 {
    let a = x.floor();
    let b = y.floor();
    let i = (a as i32 as u32).wrapping_add((b as i32 as u32).wrapping_mul(1501));
    let f = smooth(x-a);
    let g = smooth(y-b);
    let row = |j: u32| hash(j)*(1.-f) + hash(j.wrapping_add(1))*f;
    row(i)*(1.-g) + row(i.wrapping_add(1501))*g
}

struct Planet { x: f32, y: f32, r: f32, t: f32, tilt: f32, reply: f32 }

impl Planet {
    fn new(clock: ShotTime) -> Self {
        let t = clock.t;
        Self {
            x: 104. + 13.*t + clock.orbit*153. - clock.close*210.,
            y: 932. - 36.*(t*0.23).cos() + 100.*clock.close,
            r: 486. + 26.*(t*0.2).sin() + 28.*clock.answer,
            t, tilt: 0.39 + 0.105*(t*0.21).cos() + clock.orbit*0.16,
            reply: clock.answer,
        }
    }

    fn beacon(&self) -> (f64, f64) {
        ((self.x+self.r*0.555) as f64, (self.y-self.r*0.705) as f64)
    }

    fn color(&self, x: f32, y: f32, nebula: f32) -> Rgb {
        let u = (x-self.x)/self.r;
        let v = (y-self.y)/self.r;
        let d = u*u + v*v;
        let sky = Rgb(3., 6., 23.) + Rgb(13., 27., 69.)*(1.-y/875.).max(0.);
        let veil = band((x + y*1.03)*0.001-1.267, 0.72);
        let mut col = sky + Rgb(37., 52., 124.)*(veil*nebula) + Rgb(67., 14., 75.)*(nebula*nebula);
        let dusk = VIOLET.blend(CYAN, self.reply*0.7);
        if d < 1. {
            let z = (1.-d).sqrt();
            let facing = (0.66*u - 0.74*v - 0.45*z).clamp(0., 1.);
            let longitude = 2.8*u - 0.084*self.t + z*0.4;
            let latitude = v + 0.31*u + 0.18*z;
            let storm = cloud(longitude*3., latitude*18.);
            let w = 88.*latitude + 2.3*storm;
            let jet = (w + 1.4*(w*0.37).sin()).cos();
            let filaments = cloud(longitude*15., latitude*283.+storm*6.);
            let gas = 0.5 + 0.28*jet + 0.12*(w*4.3).sin() + 0.27*filaments - 0.07*storm;
            let sunset = Rgb(127., 53., 109.).blend(Rgb(255., 166., 92.), gas);
            let ice = Rgb(40., 67., 140.).blend(Rgb(101., 219., 248.), gas);
            let geology = sunset.blend(ice, self.reply*0.62);
            let shadow = if (1.25..1.38).contains(&(latitude+1.6)) { 0.77 } else { 1. };
            let rim = 1.-z;
            col = BLACK + geology*(facing*shadow*(0.62 + filaments*0.37))
                + dusk*(rim.powi(4)*1.06) + SNOW*(rim.powi(12)*0.92);
        } else {
            let halo = (1.+(d-1.)*7.).recip();
            col = col + dusk*(0.84*halo*halo) + SNOW*(halo.powi(8)*0.44);
        }
        // Intersect a tilted ring plane. Only the near band can cover the disc.
        let a = u-v*self.tilt;
        let b = (v+u*self.tilt)*4.34;
        let rho = a*a + b*b;
        if rho > 1.6 && rho < 3.92 && (b < 0. || d > 1.) {
            let dust = 0.27 + 0.13*(rho*59.).cos() + 0.11*(rho*214.).sin();
            let op = band(rho-2.25, 0.6)*dust + band(rho-3.07, 0.13)*0.42
                + band(rho-3.44, 0.018) + band(rho-2.93, 0.012)*0.77;
            col = col.blend(Rgb(255., 203., 167.).blend(CYAN, 0.56*self.reply), op);
        }
        col
    }

    fn space(&self, d: &mut Canvas<'_>) {
        const W: usize = 960;
        const H: usize = 540;
        let mut rgba = Vec::with_capacity(W*H*4);
        for j in 0..H {
            let y = j as f32 * 1.5;
            for k in 0..W/4 {
                let x = k as f32 * 6.;
                let u = x*0.003 + self.t*0.007;
                let v = y*0.007;
                let mist = cloud(u, v)*0.53 + cloud(u*4., v*3.)*0.27 + cloud(u*13., v*11.)*0.20;
                for l in 0..4 {
                    let i = j*W + k*4 + l;
                    let dust = (hash(i as u32)-0.5)*5.;
                    let color = self.color(x+l as f32*1.5, y, mist*mist) + Rgb(dust,dust,dust);
                    rgba.extend_from_slice(&color.bytes());
                }
            }
        }
        if let Some(img) = d.c.image_painter() {
            img.draw_image_rgba(&rgba, W as u32, H as u32, 0., 0., 1440., 810.);
        }
    }
}

const VIOLET: Rgb = Rgb(128., 112., 255.);

fn star(d: &mut Canvas<'_>, x: f64, y: f64, r: f64, ink: &str) {
    d.path(ink, &[(x-r,y),(x-r*0.17,y-r*0.13),(x,y-r*0.84),(x+r*0.17,y-r*0.13),
        (x+r,y),(x+r*0.17,y+r*0.13),(x,y+r*0.84),(x-r*0.17,y+r*0.13)], 0.);
}

fn light(d: &mut Canvas<'_>, x: f64, y: f64, r: f64, ink: &str, gain: f64) {
    for k in (1..=16).rev() {
        let factor = k as f64/16.;
        d.c.set_global_alpha((gain*0.092*(1.-factor)).min(1.));
        d.dot(ink, x, y, r*factor);
    }
    d.c.set_global_alpha(1.);
}

fn stars(d: &mut Canvas<'_>, clock: ShotTime, world: &Planet) {
    for i in 0..315 {
        let layer = hash(i+29);
        let x = (hash(731+i)*1500. - clock.t*(0.9 + layer*3.1)
            + clock.orbit*84.*layer).rem_euclid(1500.) - 30.;
        let y = hash(i+434)*810.;
        if (x-world.x).powi(2)+(y-world.y).powi(2) < world.r*world.r { continue; }
        let sparkle = (0.66 + 0.31*(i as f32 + clock.t*1.35).sin()) as f64;
        d.c.set_global_alpha(sparkle);
        if i % 23 == 0 {
            star(d, x as f64, y as f64, 4. + 8.*layer as f64, ICE);
        } else {
            d.dot(ICE, x as f64, y as f64, 0.52 + layer as f64*1.12);
        }
    }
    d.c.set_global_alpha(1.);
}

// Broad soft boxes, curved black flags and a very narrow white strip are
// reflected in the same polished alloy on the rim, rocker and antenna.
fn alloy(y: f32) -> Rgb {
    let v = y.clamp(-1., 1.);
    let base = if v < -0.02 {
        Rgb(60., 86., 137.).blend(SNOW, 0.94*band(v+0.54, 0.55))
    } else {
        Rgb(20., 33., 64.).blend(Rgb(136., 188., 206.), band(v-0.64, 0.61))
    };
    base + SNOW*(0.68*band(v+0.19, 0.055) + 0.81*band(v-0.71, 0.067))
}

struct Phone {
    pose: Pose,
    clock: ShotTime,
    lcd: Lcd,
    hits: [bool; 17],
    row: [u8; 16],
    playing: bool,
}

impl Phone {
    fn button(&self, index: usize, x: f32, y: f32, base: Rgb) -> Rgb {
        const LETTERS: [&[u8]; 12] = [
            b"", b"ABC", b"DEF", b"GHI", b"JKL", b"MNO", b"PQRS", b"TUV", b"WXYZ", b"", b"", b"",
        ];
        let value = self.row[index];
        let pressed = self.hits[index] || (self.clock.step == index && value > 0);
        let y = y - if pressed { 1.4 } else { 0. };
        let height = if index < 12 { 16.3 } else { 13.7 };
        let d = capsule(x, y, 31.7, height, height-1.6);
        if d > 5. { return base; }
        let lamp = if pressed { SNOW } else if value == 2 { LIME } else { CYAN };
        let power = if pressed { 1. } else if value > 0 { 0.73 } else { 0.15 };
        if d > 1.1 {
            let shade = base.blend(BLACK, 1.-(d-1.)*0.17);
            return shade + lamp*(power*band(d-2.1, 1.3));
        }
        let v = y/height;
        let u = x/32.;
        let mut shell = Rgb(10., 29., 68.).blend(Rgb(62., 97., 137.), 0.52-0.46*v);
        shell = shell + lamp*(power*(0.43 + v*0.13));
        if d > -1.6 { return alloy(v*0.84+u*0.11)*0.84; }
        let ch = b"123456789*0#ABCD"[index];
        let short = index >= 12 || LETTERS[index].is_empty();
        let digit = legend(&[ch], x + if short { 0. } else { 12. }, y, 2.45);
        let sub = !short && legend(LETTERS[index], x-9., y+0.6, 1.08);
        if digit || sub {
            return if pressed || value == 2 { BLACK } else { SNOW };
        }
        let spec = band(v + 0.62 - 0.21*u*u, 0.155);
        shell + SNOW*(spec*spec*0.57 + 0.19*band(v+0.49, 0.37)) + lamp*(0.14*band(d+2.7, 1.3))
    }

    fn rocker(&self, x: f32, y: f32, base: Rgb) -> Rgb {
        let r = (x*x + y*y).sqrt();
        let accent = if self.hits[16] { SNOW } else { LIME };
        if r > 43. { return base; }
        if r > 39. { return BLACK + CYAN*band(r-40.3, 0.8)*0.7; }
        if r > 29. {
            let k = (r-34.)/5.;
            let face = (y*0.88-x*0.39)/r;
            return alloy(face*0.81+k*0.31) + SNOW*(0.47*band(r-37.3, 0.8));
        }
        if r > 23. { return BLACK + accent*(0.91*band(r-25.6, 1.66)); }
        let icon = if self.playing {
            (x.abs()-4.3).abs() < 2.2 && y.abs() <= 9.
        } else {
            x >= -5.7 && x < 10.1 && y.abs() < (10.1-x)*0.63
        };
        if icon { return accent*1.16; }
        let specular = band(y+14.-x*x*0.011, 5.);
        BLACK + Rgb(69., 119., 164.)*(0.36-y*0.014)
            + SNOW*(specular*specular*0.52) + accent*(0.16*band(r-20., 2.8))
    }

    fn front(&self, x: f32, y: f32, shell: Rgb) -> Rgb {
        let ax = x.abs();
        if y < -211. {
            // Machined sound apertures with a recessed lip and mesh.
            let slot = capsule(x, y+239., 37., 6., 6.);
            if slot < 2. {
                if slot > 0. { return alloy((y+239.)/8.); }
                return BLACK + CYAN*(0.19*band(x.rem_euclid(5.)-2., 1.3));
            }
            if legend(b"ASTRA", x, y+219.5, 1.36) { return SNOW; }
            return shell;
        }
        let screen_y = y+120.;
        let d = capsule(x, screen_y, 100., 68., 10.);
        if d < 19. {
            if d > 14.5 { return alloy(screen_y/88. + x/512.); }
            let v = 0.32*x + screen_y + 57. - 19.*self.pose.sin;
            let reflection = SNOW*(0.13*band(v, 21.) + 0.16*band(v-21., 3.));
            if d > 0. {
                return BLACK + Rgb(18., 36., 51.)*band(d-10., 7.) + CYAN*band(d-3., 1.)*0.43 + reflection;
            }
            let shadow = 1.-0.34*band(d, 5.5);
            return self.lcd.sample(x, screen_y)*shadow + reflection;
        }
        if (-28.0..61.).contains(&y) {
            if ax < 44. { return self.rocker(x, y-18., shell); }
            let i = 12 + (x>0.) as usize + 2*(y>17.5) as usize;
            let (kx, ky) = key(i);
            return self.button(i, x-kx, y-ky, shell);
        }
        if (56.0..239.).contains(&y) {
            let col = if x < -38. { 0 } else if x > 38. { 2 } else { 1 };
            let row = ((y-82.+if col == 1 { 0. } else { 5. })/45.).round().clamp(0.,3.) as usize;
            let i = row*3 + col;
            let (kx, ky) = key(i);
            return self.button(i, x-kx, y-ky, shell);
        }
        if y > 239. && ax < 21. {
            let dx = (x+4.).rem_euclid(8.)-4.;
            let r = (dx*dx + (y-249.).powi(2)).sqrt();
            if r < 2.8 { return if r < 2.1 { BLACK } else { SNOW }; }
        }
        shell
    }

    fn glass(&self, x: f32, y: f32, u: f32, h: f32, nx: f32, ny: f32, nz: f32) -> Rgb {
        let face = h > 0.;
        let edge = u.abs();
        let side = h.abs();
        let rim = (1.-nz.clamp(0., 1.)).powi(3);
        let refraction = 7.*nx + 1.5*ny;
        let board_x = x + refraction;
        let board_y = y + 5.*ny;
        let trace = (board_x.abs()-0.52*(board_y*0.049).sin()*12.).rem_euclid(12.);
        let chip = (board_x.abs()-72.).rem_euclid(27.);
        let solder = (board_y+7.).rem_euclid(21.);
        let substrate = Rgb(8., 33., 93.) + CYAN*(0.21*band(trace-2., 0.91));
        let copper = if chip<12. && solder<6. {
            Rgb(110., 137., 161.)
        } else if chip<17. && solder<12. {
            BLACK
        } else { substrate };
        let dye = 0.32 + 0.16*(0.019*y+0.003*x).sin() + 0.46*edge.powi(6);
        let core = Rgb(3., 24., 72.) + Rgb(5., 124., 157.)*dye;
        let mut shell = core.blend(copper, 0.47*band(edge-0.83,0.22) + 0.19);
        shell = shell + CYAN*(0.38*band(edge-0.93,0.08) + 0.24*band(side-0.86,0.07));
        if side < 0.17 { shell = alloy(h*5.7)*0.68; }
        if !face { shell = shell*0.59; }
        let under = if face { self.front(x, y, shell) } else { shell };

        // A broad moving soft box and hairline kickers wrap with the normal.
        let reflected_x = 2.*nz*nx;
        let reflected_y = 2.*nz*ny;
        let sweep = 0.28*(self.clock.t*0.65).sin();
        let a = reflected_x + 0.22*reflected_y + 0.00072*y - sweep;
        let b = reflected_y - 0.13*reflected_x + 0.00059*x;
        let narrow = band(a-0.86, 0.065).powi(2) + band(a+0.67, 0.025);
        let highlight = 0.39*band(a+0.78, 0.18).powi(2) + 0.74*narrow
            + 0.83*band(b+0.76, 0.12).powi(2) + 0.57*band(b-0.64, 0.047);
        let coat = if face && x.abs()<114. && y.abs()<231. { 0.15 } else { 0.99 };
        let caustic = band(side-0.28, 0.037) + band(side-0.61, 0.047);
        under + SNOW*(highlight*coat + 0.87*rim + caustic*0.39)
            + CYAN*(0.48*band(a-0.61,0.23)*coat + 0.31*rim)
    }
}

impl Phone {
    fn body(&self, d: &mut Canvas<'_>) {
        // A per-row turning profile removes hidden spans analytically.
        // Parameterize the rim densely so the silhouette stays smooth in
        // the contact close-up. The outer normal is the implicit gradient.
        const CUTS: usize = 196;
        let section_points: [(f32, f32); CUTS+1] = std::array::from_fn(|i| {
            let (s,c) = (TAU*i as f32/CUTS as f32).sin_cos();
            (s, c.signum()*((1.+s*s)*c*c).sqrt().sqrt())
        });
        let density = (1.39*self.pose.zoom*(d.scale as f32).clamp(0.61,1.)).clamp(1.15, 2.85);
        let width = (344.*density).ceil() as usize;
        let height = (560.*density).ceil() as usize;
        let sx = width as f32 / 344.;
        let sy = height as f32 / 560.;
        let mut pixels = vec![0u8; width*height*4];
        let Pose { sin, cos, .. } = self.pose;
        for j in 0..height {
            let y = (j as f32+0.5)/sy-280.;
            let (a,b) = section(y);
            let above = section(y-0.5);
            let below = section(y+0.5);
            let (da,db) = (below.0-above.0, below.1-above.1);
            let px = |(u, h): (f32,f32)| (a*u*cos + b*h*sin + 172.)*sx - 0.5;
            for segment in section_points.windows(2) {
                let (u0,h0) = segment[0];
                let (u1,h1) = segment[1];
                let left = px(segment[0]);
                let right = px(segment[1]);
                if right <= left { continue; }
                let end = (right.ceil() as usize).min(width);
                let inv = 1./(right-left);
                for i in left.ceil() as usize..end {
                    let k = (i as f32-left)*inv;
                    let u = u0 + (u1-u0)*k;
                    let h = h0 + (h1-h0)*k;
                    let dx = u*u*u/a;
                    let dz = h*h*h/b;
                    let dy = -u*dx*da - h*dz*db;
                    let len = (dx*dx + dy*dy + dz*dz).sqrt().max(1e-8).recip();
                    let nx = (dx*cos + dz*sin)*len;
                    let nz = (dz*cos - dx*sin)*len;
                    let color = self.glass(a*u, y, u, h, nx, dy*len, nz);
                    let at = 4*(j*width+i);
                    pixels[at..at+4].copy_from_slice(&color.bytes());
                }
            }
        }
        if let Some(img) = d.c.image_painter() {
            img.draw_image_rgba(&pixels, width as u32, height as u32, -172., -280., 344., 560.);
        }
    }

    fn draw(&self, d: &mut Canvas<'_>) {
        let p = self.pose;
        d.c.save();
        d.c.translate(p.cx as f64, p.cy as f64);
        d.c.rotate(p.roll as f64);
        d.c.scale(p.zoom as f64, p.zoom as f64);
        let x = 83.*p.cos as f64;
        let tube = |d: &mut Canvas<'_>, top: f64, length: f64, r: f64| {
            d.c.begin_path();
            d.c.rounded_rect(x-r, top, 2.*r, length, r.min(length*0.42));
            d.c.fill_linear_gradient(&[
                (0., "#121831"), (0.13, "#80a5c7"), (0.23, "#fbffff"),
                (0.31, "#8bdbe7"), (0.55, "#15486b"), (0.78, "#101c39"),
                (0.91, "#66bae5"), (1., "#232d4a"),
            ], x-r, top, x+r, top);
        };
        tube(d,-386.,118.,7.6);
        tube(d,-351.,94.,10.);
        tube(d,-309.,60.,14.5);
        for i in 0..6 { tube(d, -304.+i as f64*5.7, 4., 15.); }
        tube(d,-392.,24.,10.);
        let lamp = if self.clock.shot >= 2 { MINT } else { "#ff7d59" };
        d.dot(lamp, x, -386., 6.7);
        d.dot(ICE, x-2.1, -388., 2.4);
        self.body(d);
        d.c.restore();

        let (x,y) = p.antenna();
        let k = (1.-(self.clock.t*2.).fract()).powi(3) as f64;
        let power = k + self.clock.hats as f64;
        light(d,x,y,49.,lamp,0.65+power);
        star(d,x,y,8.+power*16.,ICE);
        let (x,y) = p.front(-108., -197.);
        let gleam = (0.76*self.clock.t).sin().max(0.).powi(4) as f64;
        star(d,x,y,0.3 + gleam*19.,ICE);
    }
}

fn orbit(d: &mut Canvas<'_>, clock: ShotTime, world: &Planet, pose: Pose) {
    let (a,b) = world.beacon();
    let (x,y) = pose.antenna();
    let t = clock.t as f64;
    let reply = clock.shot >= 3;
    let ink = if reply { MINT } else { BLUE_GLASS };
    let path = |f: f64, k: f64| {
        let g = 1.-f;
        (a*g*g + 2.*f*g*(a-63.+k*77.) + x*f*f,
         b*g*g + 2.*f*g*(y-159.+k*31.) + y*f*f)
    };
    for lane in -1..=1 {
        let points: [_; 81] = std::array::from_fn(|i| path(i as f64/80., lane as f64));
        d.c.set_global_alpha(if lane == 0 { 0.42 } else { 0.14 });
        d.path(ink, &points, if lane == 0 { 1.32 } else { 0.84 });
    }
    d.c.set_global_alpha(1.);
    for j in 0..3 {
        let f = (t/4. + j as f64/3.).fract();
        let weight = if clock.shot == 0 { 1.-smooth(f as f32*1.6) as f64 } else { 1. };
        let at = |u: f64| path(if reply { u } else { 1.-u }, j as f64-1.);
        let (sx,sy) = at(f);
        for i in 0..12 {
            let u = f-i as f64*0.009;
            if u < 0.009 { break; }
            d.c.set_global_alpha(weight*(1.-i as f64/12.));
            d.path(ink, &[at(u),at(u-0.009)], 2.7);
        }
        d.c.set_global_alpha(weight);
        star(d,sx,sy,7.+4.*clock.hats as f64,ICE);
    }
    d.c.set_global_alpha(1.);
    let (u,v) = if reply { (a,b) } else { (x,y) };
    for j in 0..3 {
        let phase = (t/4. + j as f64/3.).fract();
        let r = 28. + phase * (136.+85.*clock.gain as f64);
        let points: [_; 97] = std::array::from_fn(|i| {
            let angle = i as f64 * std::f64::consts::TAU/96.;
            let dx = r * angle.cos();
            (u+dx, v + r*angle.sin()*if reply {0.24} else {0.74} - 0.23*dx)
        });
        d.c.set_global_alpha((1.-phase).powi(2)*if reply {0.92} else {0.62});
        d.path(ink, &points, 2.);
    }
    d.c.set_global_alpha(1.);
    light(d,a,b,120.,ink,if reply {1.7} else {0.57});
    star(d,a,b,if reply {39.} else {12.},ICE);
}

fn lettering(d: &mut Canvas<'_>, clock: ShotTime) {
    let (a,b,aw,bw) = [
        ("LOST", "SIGNAL", 380., 546.),
        ("INCOMING", "CALL", 597., 393.),
        ("HELLO?", "", 362., 0.),
        ("ORBIT", "ANSWERS", 448., 604.),
    ][clock.shot];
    let age = clock.t - [0., 8., 16., 20.][clock.shot];
    let arrive = if clock.shot == 0 { 1. } else { smooth(age*1.95) as f64 };
    let x = 81. - (1.-arrive)*56.;
    let y = if clock.shot == 2 { 288. } else { 183. };
    let bloom = 1. + 0.021 * clock.bass as f64;
    let line = |d: &mut Canvas<'_>, title: &str, x: f64, y: f64, width: f64, height: f64, color: &str| {
        d.c.save();
        d.c.set_font("italic 900 144px Inter");
        d.c.set_text_align(TextAlign::Left);
        d.c.set_text_baseline(TextBaseline::Middle);
        let advance = d.c.measure_text(title).max(1.);
        d.c.translate(x,y);
        d.c.scale(width*bloom/advance, height*bloom/144.);
        d.c.set_fill_color("#100f30");
        d.c.fill_text(title, 0., 3.8);
        d.c.set_fill_color(color);
        d.c.fill_text(title, 0., 0.);
        d.c.restore();
    };

    d.c.set_global_alpha(0.55 + 0.45*arrive);
    line(d, a, x, y+28., aw, if b.is_empty() { 109. } else { 139. }, ICE);
    if !b.is_empty() {
        line(d, b, x-3., y+142., bw, 136., if clock.shot == 1 { BLUE_GLASS } else { MINT });
        // The small chrome orbit reappears as a luminous point in the reply.
        let cx = x + 47.;
        let cy = y - 79.;
        let arc = |phase: f64| {
            let (s,c) = phase.sin_cos();
            (cx + 45.*c, cy + 10.*s - 11.*c)
        };
        let orbit: [_; 61] = std::array::from_fn(|i| arc(i as f64*std::f64::consts::TAU/60.));
        d.path(ICE, &orbit, 2.);
        let (u,v) = arc(clock.t as f64*1.43);
        star(d, u, v, 9.5, MINT);
        d.dot(ICE, cx, cy, 5.+clock.bass as f64*2.);
    }
    d.c.set_global_alpha(1.);
}

pub(super) fn draw(d: &mut Canvas<'_>, s: &Studio, shot: &Shot) {
    let mut clock = ShotTime::read(s);
    let pose = Pose::at(clock);
    let hits = targets(d, pose, s.deck.voice);
    if d.c.image_painter().is_none() { return; }
    let spectrum = s.mix.spectrum(s.frame, s.time.hop());
    clock.hats = spectrum[21..].iter().sum::<f64>() as f32 / 9.*clock.gain;
    let planet = Planet::new(clock);
    let phone = Phone {
        clock, pose, hits, lcd: Lcd::new(s, clock),
        row: shot.cells[s.deck.voice], playing: s.playing,
    };
    d.c.save();
    d.c.begin_path();
    d.c.rect(0., 0., 1440., 810.);
    d.c.clip();
    planet.space(d);
    stars(d, clock, &planet);
    orbit(d, clock, &planet, pose);
    light(d, pose.cx as f64, pose.cy as f64-71., 327., BLUE_GLASS, 0.33);
    lettering(d, clock);
    phone.draw(d);
    d.c.restore();
}

#[cfg(test)]
mod tests {
    use super::*;
    use uzor::testing::NullRenderContext;

    #[test]
    fn projected_keys_follow_the_call_and_leave_the_frame_during_the_push_in() {
        let mut ctx = NullRenderContext;
        let mut d = Canvas {
            c: &mut ctx, x: 0., y: 0., scale: 1.,
            hits: Vec::new(), hot: None, geometry: None,
        };
        for frame in 0..300 {
            let t = frame as f32 * 28./300.;
            let pose = Pose::at(ShotTime { bass: 0.5, ..ShotTime::moment(t) });
            d.hits.clear();
            targets(&mut d, pose, 2);
            assert!(d.hits.iter().all(|(_,r)| r.x >= 0. && r.y >= 0.
                && r.right() <= 1440.001 && r.bottom() <= 810.001));
            let count = d.hits.iter().filter(|(a,_)| matches!(a, Action::Pad(2,_))).count();
            if t < 15. || t > 21. { assert_eq!(count, 16); }
            if (16.5..19.).contains(&t) { assert!(count < 16); }
            let (x,y) = pose.front(0.,18.);
            if (0.0..810.).contains(&y) {
                assert!(d.hits.iter().any(|(a,r)| *a == Action::Play &&
                    x >= r.x && x <= r.right() && y >= r.y && y <= r.bottom()));
            }
        }
    }
}
