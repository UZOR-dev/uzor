//! Ten-second scores. Grid edits replace individual attacks, while the written
//! articulations, harmony and room remain part of the arrangement.
use super::{Grid, Parts, cuts::N, dsp::{self, Pair, Rng, SR, hz, samples}};
use serde_json::{Value, json};
use std::f64::consts::TAU;

#[derive(Clone, Copy, PartialEq)]
enum Band { Blue, Dust, Spring, Cinder, Nod, Glass }
use Band::*;

pub(super) fn blue(seed:u64, tone:f64, drive:f64, grid:Grid) -> (Parts,Value) {
    play(Blue, 144, seed, tone, drive, grid)
}
pub(super) fn dust(seed:u64, tone:f64, drive:f64, grid:Grid) -> (Parts,Value) {
    play(Dust, 96, seed, tone, drive, grid)
}
pub(super) fn spring(seed:u64, tone:f64, drive:f64, grid:Grid) -> (Parts,Value) {
    play(Spring, 144, seed, tone, drive, grid)
}
pub(super) fn cinder(seed:u64, tone:f64, drive:f64, grid:Grid) -> (Parts,Value) {
    play(Cinder, 168, seed, tone, drive, grid)
}
pub(super) fn nod(seed:u64, tone:f64, drive:f64, grid:Grid) -> (Parts,Value) {
    play(Nod, 120, seed, tone, drive, grid)
}
pub(super) fn glass(seed:u64, tone:f64, drive:f64, grid:Grid) -> (Parts,Value) {
    play(Glass, 120, seed, tone, drive, grid)
}

// The onset index is a sixteenth, the gate is in beats. Swing is applied
// after grid lookup, keeping a delayed eighth on its original button.
type Note = (usize, i32, f64);
type Mask = &'static [u8;16];
struct Bar {
    kit: [Mask;3],
    hook: &'static [Note],
    bass: &'static [Note],
    harmony: [i32;4],
    comp: &'static [(usize,f64)],
}

fn chart(band:Band, n:usize) -> Bar {
    match band {
        Blue => {
            // Dm9, G13, Em7b5, A7b9, Dm9, Dm6/9. Winds answer on the
            // skipped beat of the ride. Everyone takes the same breath in bar 3.
            let (kit,hook,bass,comp):([Mask;3], &'static [Note], &'static [Note], &'static [(usize,f64)]) = match n {
                0 => ([b"X.......x.....x.",b"....x.....x.X...",b"X...X.x.x...X.x."],
                    &[(0,62,0.52),(2,65,0.32),(4,69,0.50),(6,68,0.32),(8,67,0.46)],
                    &[(0,38,0.93),(4,41,0.88),(8,45,0.91),(12,44,0.82)], &[(10,0.22),(14,0.23)]),
                1 => ([b"x.....x.X.......",b"..x.X.......x.X.",b"x...X.x.X...X.x."],
                    &[(0,71,0.58),(2,69,0.32),(4,65,0.94),(8,64,0.46),(10,62,0.32),(12,59,0.43)],
                    &[(0,43,0.90),(4,41,0.89),(8,38,0.94),(12,39,0.85)], &[(4,0.36),(14,0.24)]),
                2 => ([b"X.x.X...........",b"..x.X...........",b"X.x.X..........."],
                    &[(0,67,0.30),(2,70,0.25),(4,74,0.35),(14,64,0.31)],
                    &[(0,40,0.32),(2,46,0.24),(4,40,0.36)], &[(0,0.27),(2,0.23),(4,0.32)]),
                3 => ([b"X.......x....x..",b"....X..x..x.X...",b"x...X.x.X...X.x."],
                    &[(0,67,0.52),(2,70,0.32),(4,69,0.55),(6,73,0.32),(8,76,0.56),
                      (10,79,0.32),(12,82,0.53),(14,81,0.32)],
                    &[(0,33,0.81),(4,37,0.90),(8,40,0.91),(12,37,0.91)], &[(2,0.24),(8,0.38),(14,0.22)]),
                4 => ([b"X.....x.x.......",b"..x.X.....x.X.x.",b"X...X.x.x...X.x."],
                    &[(0,77,0.48),(2,76,0.32),(4,74,0.87),(8,69,0.54),(10,68,0.30),(12,67,0.44)],
                    &[(0,38,0.91),(4,41,0.95),(8,43,0.90),(12,45,0.89)], &[(0,0.31),(6,0.24),(14,0.21)]),
                _ => ([b"X.x.X...X.......",b"..x.X...X.......",b"X.x.X...X......."],
                    &[(0,65,0.35),(2,69,0.26),(4,71,0.32),(8,74,1.59)],
                    &[(0,38,0.42),(2,45,0.25),(4,47,0.30),(8,38,1.54)], &[(0,0.34),(2,0.25),(4,0.29),(8,1.12)]),
            };
            let harmony = [[53,60,64,69],[53,59,64,69],[55,58,62,67],
                [55,58,61,64],[53,60,64,69],[53,59,64,69]][n];
            Bar {kit, hook, bass, harmony, comp}
        }
        Dust => {
            // A pair of handwritten lines, with the key clicks left space
            // to answer each line in the second half of its even bar.
            let (kit,hook,bass,comp):([Mask;3], &'static [Note], &'static [Note], &'static [(usize,f64)]) = match n {
                0 => ([b"X.....x..X...x..",b"....X......xX...",b"x.x...X.x.xx..x."],
                    &[(2,76,0.77),(6,72,0.39),(8,71,0.68),(11,67,1.13)],
                    &[(0,36,1.34),(6,43,0.62),(9,35,0.40),(11,36,1.01)], &[(0,2.52),(11,1.12)]),
                1 => ([b"X..x...X.....x..",b"....X.......x...",b"X.x.x..x..x...x."],
                    &[(0,69,0.71),(3,72,0.46),(5,76,0.72)],
                    &[(0,33,1.41),(7,40,0.74),(13,35,0.48)], &[(0,1.92)]),
                2 => ([b"X.....x..X....x.",b"....X...x...X...",b"x.x..xX.x.x..xx."],
                    &[(2,76,0.77),(6,72,0.37),(8,71,0.64),(11,74,1.13)],
                    &[(0,38,1.34),(6,45,0.62),(9,36,0.40),(11,38,1.10)], &[(0,2.55),(11,1.11)]),
                _ => ([b"X..x...X........",b"....X...........",b"X.x.x..x..x....."],
                    &[(0,71,0.64),(3,67,0.46),(5,64,1.04)],
                    &[(0,36,1.44),(7,43,0.88)], &[(0,2.40)]),
            };
            let harmony = [[52,55,59,62],[48,55,59,64],[53,60,64,69],[52,55,59,62]][n];
            Bar {kit,hook,bass,harmony,comp}
        }
        Spring => {
            // E shuffle. The second guitar leans on the sixth of each chord.
            let (kit,hook):([Mask;3], &'static [Note]) = match n {
                0 => ([b"X.......x.......",b"....x.......x...",b"..x...x...x...x."],
                    &[(0,52,0.42),(2,55,0.30),(4,57,0.33),(6,58,0.33),(8,59,0.78),(12,52,0.58),(14,55,0.33)]),
                1 => ([b"X.....x.X.x.....",b"....X......xX...",b"X.x.X.x.X.x.X.X."],
                    &[(0,64,1.22),(6,67,0.32),(8,69,0.76),(12,67,0.52),(14,64,0.39)]),
                2 => ([b"X.x.....X.....x.",b"....X.....x.X...",b"X.x.X.x.x.x.X.X."],
                    &[(0,69,0.96),(4,72,0.55),(6,73,0.33),(8,76,0.51),(10,73,0.33),(12,69,0.83)]),
                3 => ([b"X.....X.....X...",b"X.....X.....X...",b"X.....x.....X..."],
                    &[(0,71,0.91),(4,67,0.54),(6,64,0.37),(8,62,0.49),(10,59,0.39),(12,64,0.81)]),
                4 => ([b"X.....x.X.x...x.",b"....X.......X.xx",b"X.x.x.x.X.x.X.x."],
                    &[(0,76,1.26),(6,74,0.37),(8,71,0.55),(10,67,0.33),(12,69,0.46),(14,67,0.35)]),
                _ => ([b"X.x.X...X.......",b"..x.X...X.......",b"X.x.X...X......."],
                    &[(0,64,0.33),(2,67,0.27),(4,69,0.40),(8,76,1.37)]),
            };
            let bass:&'static [Note] = match n {
                0 => &[(0,28,0.77),(4,32,0.78),(8,35,0.80),(12,37,0.43),(14,35,0.35)],
                2 => &[(0,33,0.48),(2,33,0.31),(4,37,0.79),(8,40,0.42),(10,42,0.32),(12,43,0.51),(14,42,0.32)],
                3 => &[(0,28,0.37),(6,35,0.25),(12,28,0.35)],
                4 => &[(0,35,0.47),(2,35,0.32),(4,39,0.64),(8,42,0.39),(10,40,0.32),(12,39,0.43),(14,35,0.32)],
                5 => &[(0,28,0.36),(2,31,0.26),(4,33,0.38),(8,28,1.51)],
                _ => &[(0,28,0.44),(2,28,0.32),(4,32,0.69),(8,35,0.44),(10,37,0.28),(12,38,0.52),(14,37,0.30)],
            };
            let root = [40,40,45,40,47,40][n];
            let comp:&'static [(usize,f64)] = match n {
                0 => &[(4,0.28),(12,0.31)],
                3 => &[(0,0.33),(6,0.22),(12,0.35)],
                5 => &[(0,0.32),(2,0.28),(4,0.29),(8,1.43)],
                _ => &[(0,0.43),(2,0.28),(4,0.38),(6,0.34),(8,0.51),(10,0.27),(12,0.38),(14,0.31)],
            };
            Bar {kit,hook,bass,comp,harmony:[root,root+7,root+12,root+19]}
        }
        Cinder => {
            let (kit,hook):([Mask;3], &'static [Note]) = match n {
                0 => ([b"X.......X.......",b"....X.......X...",b"..........X...xx"],
                    &[(8,43,0.58),(12,55,0.62)]),
                1 => ([b"X...X...X...X...",b"....X.......X...",b"..Xx..X...Xx..X."],
                    &[(2,43,0.33),(5,44,0.42),(10,43,0.33),(13,50,0.49)]),
                2 => ([b"X...X...X..xX...",b"....X.....x.X..x",b"x.X...Xxx.X...X."],
                    &[(2,43,0.36),(5,44,0.34),(8,55,0.40),(11,50,0.41),(14,49,0.38)]),
                3 => ([b"................",b"........x.x.xxxx",b"...........x.x.x"],
                    &[(0,31,1.46),(13,43,0.25),(14,44,0.22),(15,49,0.24)]),
                4 => ([b"X...X...X...X...",b"....X......xX...",b"x.Xx.xX.x.Xx.xX."],
                    &[(0,43,0.39),(2,55,0.38),(5,56,0.38),(10,55,0.31),(13,62,0.42)]),
                5 => ([b"X...X...X..xX...",b"....X..x..x.X..x",b"x.Xx.xX.x.Xx..Xx"],
                    &[(2,43,0.34),(5,44,0.39),(8,55,0.54),(11,50,0.35),(14,49,0.36)]),
                _ => ([b"X..xX.xxX.......",b"x.x.X.xxX.......",b".x.xxxxxX......."],
                    &[(0,55,0.38),(3,50,0.32),(6,44,0.33),(8,43,1.36)]),
            };
            let bass:&'static [Note] = match n {
                0 => &[(8,31,0.86),(14,31,0.36)],
                3 => &[],
                6 => &[(0,31,0.55),(3,38,0.34),(5,32,0.38),(8,31,1.40)],
                2|5 => &[(1,31,0.62),(5,31,0.41),(7,43,0.23),(9,32,0.43),(13,38,0.39),(15,32,0.22)],
                _ => &[(1,31,0.62),(5,31,0.42),(7,31,0.24),(9,31,0.63),(13,31,0.41),(15,32,0.22)],
            };
            let comp:&'static [(usize,f64)] = match n {
                0 => &[(4,0.84),(12,0.85)],
                3 => &[(0,1.89)],
                6 => &[(0,0.44),(4,0.37),(8,1.38)],
                _ => &[(0,0.36),(6,0.46),(12,0.47)],
            };
            Bar {kit,hook,bass,comp,harmony:[43,50,55,61]}
        }
        Nod => {
            // G minor / C9 call and response. A slap on the high string
            // answers each thumb stroke. The third bar leaves the mic open.
            let (kit,hook,bass,comp):([Mask;3], &'static [Note], &'static [Note], &'static [(usize,f64)]) = match n {
                0 => ([b"X..x..X..X....x.",b"....X..x...xX...",b"x.X.xxX.x.X.xxX."],
                    &[(0,67,0.42),(3,70,0.24),(6,74,0.28),(9,72,0.28),(11,70,0.21),(14,65,0.29)],
                    &[(0,31,0.59),(3,43,0.21),(6,38,0.39),(9,31,0.33),(11,41,0.21),(14,34,0.25),(15,35,0.21)],
                    &[(2,0.23),(5,0.20),(8,0.32),(13,0.21)]),
                1 => ([b"X.....X.x..X....",b"....X.x..x..X..x",b"x.Xx.xX.x.X.xxX."],
                    &[(2,72,0.63),(10,76,0.72)],
                    &[(0,36,0.75),(4,43,0.29),(6,48,0.29),(8,36,0.47),(11,34,0.22),(14,31,0.32)],
                    &[(0,0.25),(6,0.23),(8,0.21),(13,0.21)]),
                2 => ([b"X...............",b"....X.xXX.......",b"X..............."],
                    &[(14,74,0.46)], &[(0,31,0.32)], &[(0,0.33)]),
                3 => ([b"X..x..X..X.X..x.",b"....X..x...xX..x",b"x.X.xxXxx.X.xxXx"],
                    &[(0,67,0.42),(3,70,0.24),(6,74,0.28),(9,72,0.28),(11,70,0.21),(14,77,0.39)],
                    &[(0,31,0.59),(3,43,0.21),(6,38,0.39),(9,31,0.33),(11,41,0.21),(14,34,0.25),(15,35,0.21)],
                    &[(2,0.23),(5,0.20),(8,0.32),(13,0.21)]),
                _ => ([b"X..x..X.X...X...",b"....X.xxX.......",b"x.X.xXxxX......."],
                    &[(0,76,0.32),(3,74,0.21),(6,70,0.33),(8,67,0.34),(11,86,0.20)],
                    &[(0,36,0.49),(3,48,0.21),(6,34,0.32),(8,31,0.41),(12,31,0.78)],
                    &[(0,0.30),(4,0.28),(8,0.36)]),
            };
            let harmony = if n==1 || n==4 {[52,58,62,67]} else {[53,58,62,69]};
            Bar {kit,hook,bass,harmony,comp}
        }
        Glass => {
            // Fmaj9, Am11, Dm9, Bbmaj9, F6/9. Each trip through the
            // waterline changes register and the rate of the arpeggios.
            let (kit,hook,bass):([Mask;3], &'static [Note], &'static [Note]) = match n {
                0 => ([b"X.......x....x..",b"......x.....X...",b"..x..x.x..X...xx"],
                    &[(0,53,0.91),(2,60,0.82),(4,64,0.85),(6,69,0.76),(8,72,0.82),
                      (9,76,0.64),(10,79,0.73),(13,84,1.28)],
                    &[(0,29,1.63),(8,36,1.11),(13,41,0.61)]),
                1 => ([b"X..x..X...x..X..",b"....X....x..X..x",b".xX..x.x..Xx..x."],
                    &[(0,57,0.74),(2,64,0.68),(3,67,0.54),(6,71,0.77),(8,74,0.86),
                      (11,79,0.61),(12,83,0.73),(14,88,0.83)],
                    &[(0,33,1.09),(6,40,0.68),(10,43,0.56),(13,33,0.69)]),
                2 => ([b"X.............x.",b"............x...",b"..........x..xxx"],
                    &[(0,81,0.89),(1,76,0.88),(2,72,0.94),(4,65,0.99),(6,57,1.17),
                      (10,62,0.65),(12,69,0.67),(13,72,0.59),(14,76,0.54),(15,81,0.43)],
                    &[(0,38,0.77),(4,26,1.91),(14,33,0.41)]),
                3 => ([b"X..x..X.X..x..X.",b"....X..x....X.xx",b".xXx.x.X..Xxx.X."],
                    &[(0,58,0.54),(1,62,0.57),(2,65,0.48),(3,69,0.59),(4,72,0.73),
                      (6,77,0.69),(7,81,0.52),(8,70,0.65),(9,74,0.49),(10,77,0.61),
                      (11,81,0.66),(12,84,0.83),(14,89,0.89)],
                    &[(0,34,1.15),(6,41,0.76),(10,46,0.55),(14,36,0.46)]),
                _ => ([b"X..x..x.X.......",b"....X...........",b"..X..xx........."],
                    &[(0,84,0.67),(1,81,0.57),(2,79,0.63),(3,74,0.63),(4,72,0.75),
                      (6,69,0.84),(8,65,1.75)],
                    &[(0,41,0.88),(4,36,0.74),(8,29,1.41)]),
            };
            let harmony = [[57,60,64,67],[55,60,62,71],[53,57,60,64],[53,57,60,62],[57,60,62,67]][n];
            let comp:&'static [(usize,f64)] = if n==4 {&[(0,3.54)]} else {&[(0,4.27)]};
            Bar {kit,hook,bass,harmony,comp}
        }
    }
}

// A damped resonator excited by a single impulse. Inharmonic mode spacing
// distinguishes the snare shell, wood blocks and forged steel.
fn ring(out:&mut [f64], freq:f64, amp:f64, tau:f64) {
    let a = TAU*freq/SR;
    let r = (-1./(SR*tau)).exp();
    let (b,c) = (2.*a.cos()*r, r*r);
    let (mut prev,mut now) = (0., amp*a.sin());
    for x in out {
        *x += now;
        (prev,now) = (now,b*now-c*prev);
    }
}

fn noise(rng:&mut Rng, len:f64, lo:f64, hi:f64) -> Vec<f64> {
    let mut y:Vec<_> = (0..samples(len)).map(|_|rng.noise()).collect();
    dsp::band(&mut y,lo,hi,2);
    y
}

// The heel of the hand damps the membrane while the fingers rebound.
// Each conga strike has a different head tension and delayed fingertip noise.
fn conga(open:bool, tone:f64, rng:&mut Rng) -> Vec<f64> {
    let f = rng.uniform(182.,211.)*if open {1.31} else {1.};
    let mut y = noise(rng,0.213,1070.,8060.*tone);
    for (i,x) in y.iter_mut().enumerate() {
        let t = i as f64/SR;
        let env = (-t*92.).exp()+0.58*(-(t-0.009).abs()*215.).exp();
        let palm = TAU*f*(t+0.0025*(1.-(-t*95.).exp()));
        *x = *x*env+0.78*palm.sin()*(-t*24.).exp();
    }
    ring(&mut y,1.58*f,0.38,0.055);
    ring(&mut y,2.13*f,0.31,0.023);
    ring(&mut y,3.83*f,0.19,0.016);
    dsp::fade(&mut y,0.00055,0.018);
    y
}

fn washroom(k:usize, open:bool, tone:f64, rng:&mut Rng) -> Vec<f64> {
    let mut y = noise(rng,0.143,if k==1 {1720.} else {5150.},(13380.*tone).min(18800.));
    let f = if k==1 {rng.uniform(577.,613.)} else {rng.uniform(2150.,2580.)};
    for (i,x) in y.iter_mut().enumerate() {
        let t = i as f64/SR;
        *x *= (-t*if open {62.} else {122.}).exp();
    }
    let g = if k==1 {0.64} else {0.29};
    ring(&mut y,f,g,0.026);
    ring(&mut y,2.71*f,0.57*g,0.018);
    ring(&mut y,4.52*f,0.34*g,0.039);
    dsp::fade(&mut y,0.00027,0.008);
    y
}

// The plucked key loses its bright partials as the damper closes. The reply
// uses a single oscillator through moving formants without a vocal sample.
fn funk(key:i32, len:f64, vowel:bool, tone:f64, rng:&mut Rng) -> Vec<f64> {
    let f = hz(key as f64)*rng.uniform(0.998,1.002);
    let mut y = noise(rng,len,1760.,6450.);
    let mut p = 0.0_f64;
    for (i,x) in y.iter_mut().enumerate() {
        let t = i as f64/SR;
        let u = t/len;
        if vowel {
            let glide = 1.075-0.32*(-u*14.).exp()-0.31*u.powi(3)+0.012*(t*49.).sin();
            p += TAU*f*glide/SR;
            let open = (0.5-0.5*(TAU*u).cos()).sqrt();
            let a = 485.+635.*open;
            let b = 2870.-977.*u;
            let mut voice = 0.;
            for n in 1..=8 {
                let h = n as f64;
                let v = h*f*glide/tone;
                let w = 0.22+1.17*(-((v-a)/425.).powi(2)).exp()+0.79*(-((v-b)/470.).powi(2)).exp();
                voice += (h*p).sin()*w/h;
            }
            *x = (voice+*x*0.049)*(0.35+0.65*open);
        } else {
            p += TAU*f/SR;
            let snap = (-t*19.).exp();
            let a = tone*(0.62+1.36*snap);
            let edge = (p+0.59*a*(p*2.002).sin()).sin();
            *x = (edge+0.48*(p*2.).sin()+0.23*snap*(p*5.).sin()+*x*0.31*(-t*130.).exp())*(-t*8.).exp();
        }
    }
    dsp::low(&mut y,3380.*tone,2);
    dsp::fade(&mut y,if vowel {0.019} else {0.0016},0.023);
    y
}

fn marimba(key:i32, len:f64, tone:f64, rng:&mut Rng) -> Vec<f64> {
    let mut y = noise(rng,len,730.,5460.*tone);
    let f = hz(key as f64);
    for (i,x) in y.iter_mut().enumerate() { *x *= 0.58*(-250.*i as f64/SR).exp(); }
    let sustain = 0.17*(330./f).powf(0.39);
    ring(&mut y,f,0.96,sustain);
    ring(&mut y,f*3.998,0.27*tone,0.047);
    ring(&mut y,f*10.07,0.139*tone,0.011);
    ring(&mut y,f*1.011,0.23,sustain*0.82);
    dsp::fade(&mut y,0.0017,0.042);
    y
}

fn halo(key:i32, len:f64, tone:f64, rng:&mut Rng) -> Vec<f64> {
    let f = hz(key as f64)*rng.uniform(0.9991,1.0009);
    let mut y = noise(rng,len,720.,3950.);
    let init = rng.uniform(0.,TAU);
    for (i,x) in y.iter_mut().enumerate() {
        let t = i as f64/SR;
        let p = TAU*f*t;
        let bell = 0.42+0.27*(TAU*0.41*t+init).sin();
        *x = 0.58*(p+init).sin()+0.38*(p*1.005+init).sin()
            +tone*bell*(0.31*(2.*p).sin()+0.17*(3.003*p).sin()+0.063* *x);
    }
    dsp::fade(&mut y,0.185,0.454);
    y
}

fn kit(band:Band, k:usize, open:bool, crash:bool, tone:f64, rng:&mut Rng) -> Vec<f64> {
    if band==Nod && k==1 { return conga(open,tone,rng); }
    if band==Glass && k!=0 { return washroom(k,open,tone,rng); }
    if band==Nod && k==2 {
        let mut y = noise(rng,0.088,4320.,(13220.*tone).min(17500.));
        dsp::fade(&mut y,0.009,if open {0.062} else {0.081});
        return y;
    }
    let (base, tail, snap, wire, wash) = match band {
        Blue => (76.,0.068,218.,0.089,0.189),
        Dust => (55.,0.087,181.,0.061,0.033),
        Spring => (60.,0.092,187.,0.086,0.058),
        Cinder => (49.,0.118,324.,0.077,0.033),
        Nod => (62.,0.081,0.,0.,0.),
        Glass => (57.,0.064,0.,0.,0.),
    };
    let tint = if band==Dust {0.64*tone} else {tone};
    let mut y = match k {
        0 => {
            let mut y = noise(rng,tail*4.,560.,5100.*tint);
            let thump = if band==Cinder {2.05} else {1.36};
            for (i,x) in y.iter_mut().enumerate() {
                let t = i as f64/SR;
                let p = TAU*(base*t+thump*(1.-(-t*79.).exp())+0.29*(1.-(-t*815.).exp()));
                let body = p.sin()+0.16*(p*1.94).sin()*(-t*24.).exp();
                *x = (body*(-t/tail).exp()*1.52+*x*0.64*(-t*282.).exp()).tanh();
            }
            if band==Cinder {
                ring(&mut y,694.,0.29,0.007);
                ring(&mut y,166.,0.23,0.023);
            }
            y
        }
        1 => {
            let mut y = noise(rng,wire*4.6,1120.,(10900.*tint).min(16900.));
            let f = snap*rng.uniform(0.962,1.04);
            for (i,x) in y.iter_mut().enumerate() {
                let t = i as f64/SR;
                let s = (-t/wire).exp();
                *x *= (0.50+0.41*(-t*130.).exp())*s*(1.+0.23*(TAU*t*91.).sin());
            }
            ring(&mut y,f,0.64,0.041);
            ring(&mut y,f*1.61,0.33,0.028);
            ring(&mut y,f*4.32,0.27,0.011);
            if band==Cinder {
                ring(&mut y,f*3.13,0.31,0.079);
                ring(&mut y,f*6.92,0.15,0.049);
                ring(&mut y,f*8.14,0.094,0.041);
            }
            y
        }
        _ => {
            let tau = if crash {0.30} else if open {wash*1.89} else {wash};
            let mut y = noise(rng,4.2*tau,if band==Blue||crash {3300.} else {4750.},
                (13200.*tint).clamp(6700.,18500.));
            for (i,x) in y.iter_mut().enumerate() {
                let t = i as f64/SR;
                *x *= (0.45+0.29*(-t*178.).exp())*(-t/tau).exp();
            }
            for f in [3130.,4281.,5720.,6861.,8734.,11110.] {
                ring(&mut y,f*rng.uniform(0.991,1.009),0.065,tau*rng.uniform(0.27,0.83));
            }
            if band==Blue { ring(&mut y,2192.,0.21,0.039); }
            y
        }
    };
    if band==Dust { dsp::low(&mut y, [1780.,5350.,7440.][k]*tone, 3); }
    dsp::fade(&mut y,0.00031,0.012);
    y
}

fn bass(band:Band, key:i32, len:f64, tone:f64, rng:&mut Rng) -> Vec<f64> {
    let mut y = if band==Glass {vec![0.;samples(len)]} else {noise(rng,len,730.,4800.*tone)};
    let freq = hz(key as f64);
    let mut p = 0.0_f64;
    let (fall,pick) = match band {
        Blue => (3.15,0.32), Dust => (1.29,0.038), Spring => (2.53,0.19), Cinder => (1.94,0.08),
        Nod => if key>=40 {(4.18,0.69)} else {(2.83,0.23)},
        Glass => (0.61,0.),
    };
    for (i,x) in y.iter_mut().enumerate() {
        let t = i as f64/SR;
        p += TAU*freq/SR*(1.+0.028*(-t*48.).exp());
        let v = match band {
            Blue => p.sin()+0.53*(2.001*p).sin()+0.27*(3.003*p).sin()
                +0.34*(5.01*p).sin()*(-t*15.).exp()+0.33*(7.04*p).sin()*(-t*44.).exp(),
            Dust => p.sin()+0.28*(2.*p).sin()+0.06*(3.*p).sin(),
            Spring => (1.35*p.sin()+0.56*(2.*p).sin()+0.34*(3.*p).sin()
                +0.36*(4.*p).sin()*(-t*12.).exp()).tanh(),
            Cinder => 0.79*p.sin()+0.48*(2.4*(p+tone*0.72*(3.*p).sin()*(-t*11.).exp()).sin()).tanh(),
            Nod => {
                let pop = if key>=40 {1.17} else {0.47};
                let bridge = 0.46*(4.011*p).sin()+0.27*(7.04*p).sin()+0.17*(12.11*p).sin();
                let body = p.sin()+0.48*(2.003*p).sin()+0.21*(3.007*p).sin();
                (body+bridge*pop*tone*(-t*18.).exp()).tanh()*1.23
            }
            Glass => (TAU*freq*t).sin(),
        };
        *x = v*(-t*fall).exp()+*x*pick*(-t*123.).exp();
    }
    if band==Glass {
        dsp::fade(&mut y,0.012,0.058);
    } else {
        dsp::low(&mut y,if band==Dust {620.*tone} else {3130.*tone},2);
        dsp::fade(&mut y,if band==Dust {0.009} else {0.0021},0.026);
    }
    y
}

// The common pitch drift follows absolute tape position, so notes struck at
// different moments share wow. The higher tine partial dies before the bar.
fn keys(key:i32, len:f64, at:usize, lead:bool, tone:f64, rng:&mut Rng) -> Vec<f64> {
    let f = hz(key as f64)*rng.uniform(0.9988,1.0012);
    let mut p = 0.0_f64;
    let mut y = vec![0.;samples(len)];
    for (i,x) in y.iter_mut().enumerate() {
        let t = i as f64/SR;
        let s = TAU*(i+at) as f64/SR;
        p += TAU*f/SR*(1.+0.0032*(s*0.78).sin()+0.00077*(s*6.17).sin());
        let strike = (-t*8.).exp();
        let phase = (p*2.003).sin()*(0.175+strike*if lead {1.13} else {0.58})*tone;
        let tine = (p+phase).sin()+0.19*(p*3.994).sin()*(-t*4.7).exp()
            +0.11*(p*6.82).sin()*(-t*16.).exp();
        *x = (tine+0.26*(p*0.998).sin())*(-t*1.41).exp()*(0.94+0.06*(s*3.6).sin());
    }
    dsp::low(&mut y,2450.*tone,2);
    dsp::fade(&mut y,0.005,0.164_f64.min(len*0.41));
    y
}

// A tongue transient, two formants and a soft attack scoop differentiate a
// single reed from the answering brass. Vibrato only grows on held notes.
fn wind(key:i32, len:f64, sax:bool, tone:f64, rng:&mut Rng) -> Vec<f64> {
    let f = hz(key as f64)*rng.uniform(0.997,1.003);
    let len = if !sax && len<0.24 {len*0.80} else {len};
    let mut y = noise(rng,len,1190.,6280.);
    let vib = TAU*rng.uniform(4.93,5.63);
    let lift = if sax {0.043} else {0.022};
    let mut phase = 0.0_f64;
    let weights:[f64;14] = std::array::from_fn(|i| {
        let m = (i+1) as f64;
        let v = m*f/tone;
        let nasal = (-((v-930.)/480.).powi(2)).exp();
        let edge = (-((v-2380.)/630.).powi(2)).exp();
        let reed = if sax && i%2==1 {0.71} else {1.};
        if m*f>16400. {0.} else {reed*(0.70+0.63*nasal+0.73*edge)/m}
    });
    for (i,x) in y.iter_mut().enumerate() {
        let t = i as f64/SR;
        let breath = (-t*53.).exp();
        let hold = (t*4.4).min(1.);
        let fall = if sax && len>0.50 {((t-len+0.21)/0.21).clamp(0.,1.).powi(2)} else {0.};
        phase += TAU*f/SR*(1.-lift*breath+0.010*hold*(vib*t).sin()-0.088*fall);
        let (s,c) = phase.sin_cos();
        let (mut a,mut b) = (0.,s);
        let mut pressure = 0.;
        let mut shade = 1.;
        let roll = if sax {0.915-0.11*breath-0.09*fall} else {0.956+0.038*breath};
        for &weight in &weights {
            pressure += weight*shade*b;
            (a,b) = (b,2.*c*b-a);
            shade *= roll;
        }
        let tongue = if sax {1.-0.84*(-t*115.).exp()} else {1.+0.19*(-t*110.).exp()};
        let air = if sax {0.111+0.81*breath+0.23*fall} else {0.062+0.25*breath};
        *x = (pressure*tongue+*x*air)*(1.-0.21*t/len);
    }
    let release:f64 = if sax && len>0.50 {0.164} else if sax {0.044} else {0.024};
    dsp::fade(&mut y,if sax {0.0038} else {0.0024},release.min(len*0.38));
    y
}

// Picked string pairs are summed *before* the amplifier. The distorted
// difference tones follow the fretted interval rather than a fixed chord pad.
fn guitar(key:i32, len:f64, bend:bool, palm:bool, rng:&mut Rng) -> Vec<f64> {
    let mut y = noise(rng,len,1110.,5540.);
    let f = hz(key as f64)*rng.uniform(0.998,1.002);
    let mut p = 0.0_f64;
    let pick = rng.uniform(0.33,0.53);
    for (i,x) in y.iter_mut().enumerate() {
        let t = i as f64/SR;
        let lift = if bend {0.114*(t*9.).min(1.)} else {0.};
        p += TAU*f/SR*(1.+lift+0.011*(-t*26.).exp()+0.0052*(34.*t).sin()*(t*6.).min(1.));
        let snap = (-t*10.).exp();
        let wave = p.sin()+pick*(p*2.0003).sin()+0.34*(p*3.001).sin()
            +0.23*(p*4.004).sin()+(0.13+0.22*snap)*(p*6.013).sin()+0.17*snap*(p*9.04).sin();
        let contact = (-t*269.).exp()+0.43*(-(t-0.0034).abs()*850.).exp();
        let scrape = (TAU*(1420.*t+2.6*(1.-(-t*413.).exp()))).sin();
        let mute = if palm {(-t*16.).exp()} else {1.};
        *x = wave*(-t*2.97).exp()*mute*(1.-(-t*448.).exp())+
            (*x*1.17+0.73*scrape)*contact;
    }
    dsp::fade(&mut y,0.00029,if palm {0.032} else {0.021});
    y
}

// Two low strings share the same nonlinear stage. Their difference tones
// supply weight above the sub. Damping changes at each palm-muted attack.
fn fifth(key:i32, len:f64, tone:f64, drive:f64, industrial:bool) -> Vec<f64> {
    let f = hz(key as f64);
    let mut y = vec![0.;samples(len)];
    for (i,x) in y.iter_mut().enumerate() {
        let t = i as f64/SR;
        let u = t/len;
        let p = TAU*f*(t+0.0016*(1.-(-t*56.).exp()));
        let buzz = if industrial {0.34*(p*2.03).sin()*(-t*10.).exp()} else {0.};
        let low = (p+buzz).sin()+0.34*(p*2.006).sin()+0.32*(p*3.01).sin();
        let high = (p*1.497).sin()+0.38*(p*4.508).sin();
        let gate = (-u*if industrial {1.32} else {1.89}).exp();
        *x = ((low+0.71*high)*gate*3.7*drive).tanh()*(1.-0.36*u);
    }
    dsp::band(&mut y,75.,if industrial {2790.*tone} else {1820.*tone},3);
    dsp::fade(&mut y,0.0012,0.033);
    y
}

fn metal(key:i32, len:f64, lead:bool, tone:f64, rng:&mut Rng) -> Vec<f64> {
    let mut y = noise(rng,len,1170.,7100.*tone);
    let f = hz(key as f64);
    for (i,x) in y.iter_mut().enumerate() {
        let t = i as f64/SR;
        let p = TAU*t*f;
        let shock = (-t*11.).exp();
        let buzz = (p+tone*(0.46+shock*2.4)*(p*2.87).sin()).sin();
        *x = *x*0.67*(-t*92.).exp()+0.53*buzz*shock;
    }
    for (ratio,gain,decay) in [(1.,0.70,0.19),(2.68,0.28,0.16),(5.19,0.17,0.13),
        (8.41,0.11,0.15),(11.79,0.08,0.09),(15.46,0.085,0.047)] {
        ring(&mut y,f*ratio*if lead {1.} else {0.991},gain,decay);
    }
    dsp::fade(&mut y,0.00031,0.043);
    y
}

type Stems = [Vec<Pair>;5];

// The fifth part gets its own gestures in addition to the room returns.
fn foley(band:Band, beat:f64, fx:&mut [Pair], events:&mut Vec<Value>, rng:&mut Rng) {
    let mut put = |b:f64, name:&str, y:&[f64], gain:f64, pan:f64| {
        let at = samples(b*beat);
        dsp::add(fx,at as isize,y,gain,pan);
        events.push(json!({"type":"fx","voice":name,"beat":b,"sample":at}));
    };
    match band {
        Blue => {
            for b in [1.32,3.37,5.25,7.34,13.43,15.29,17.42,19.36,21.5] {
                let mut y = noise(rng,0.44*beat,1400.,8040.);
                let n = y.len() as f64;
                for (i,x) in y.iter_mut().enumerate() {
                    let u = i as f64/n;
                    *x *= (0.5-0.5*(TAU*u).cos())*(0.6+0.38*(12.*u).sin());
                }
                put(b,"brush",&y,0.079,-0.36);
            }
        }
        Dust => {
            for pan in [-0.75,0.75] {
                let mut y = noise(rng,10.,370.,7200.);
                for x in &mut y { *x *= 0.0039; }
                for _ in 0..87 {
                    let at = rng.uniform(0.,(N-250) as f64) as usize;
                    let amp = 0.032*rng.uniform(0.,1.).powi(3);
                    ring(&mut y[at..at+240],rng.uniform(1170.,4840.),amp,0.00072);
                }
                put(0.,"tape",&y,1.,pan);
            }
            for b in [6.,6.25,6.75,7.5,14.,14.25,14.75,15.,15.5] {
                let mut y = noise(rng,0.043,1260.,5500.);
                for (i,x) in y.iter_mut().enumerate() { *x *= (-0.0045*i as f64).exp(); }
                let f = rng.uniform(468.,770.);
                ring(&mut y,f,0.62,0.010);
                ring(&mut y,f*2.9,0.41,0.004);
                ring(&mut y[549..],f*1.7,0.29,0.004);
                dsp::fade(&mut y,0.00023,0.009);
                put(b,"key",&y,0.112,rng.uniform(-0.54,0.48));
            }
        }
        Spring => {
            for (i,b) in [0.58,1.,1.58,2.58,3.,3.58,5.,7.,9.,11.,12.58,13.,14.58,15.58,17.,19.,21.58].into_iter().enumerate() {
                let f = if i%2==0 {854.} else {573.};
                let mut y = noise(rng,0.113,1410.,7790.);
                for (j,x) in y.iter_mut().enumerate() { *x *= 0.65*(-0.009*j as f64).exp(); }
                ring(&mut y,f,0.65,0.018);
                ring(&mut y,f*2.21,0.43,0.009);
                ring(&mut y[730..],f*1.33,0.27,0.014);
                dsp::fade(&mut y,0.00031,0.004);
                put(b,"bones",&y,0.20,if i%2==0 {-0.49} else {0.52});
            }
        }
        Cinder => {
            for (b,d) in [(0.,0.46),(2.,0.71),(3.,0.94),(12.,3.96),(16.,1.42),(26.,1.77)] {
                let mut y = noise(rng,d*beat,844.,9170.);
                let n = y.len() as f64;
                for (i,x) in y.iter_mut().enumerate() {
                    let u = i as f64/n;
                    let h = if b==12. {u*u} else {(-4.3*u).exp()};
                    *x *= h*(0.62+0.38*(TAU*u*(4.+12.*u)).sin());
                }
                dsp::fade(&mut y,0.003,0.026);
                put(b,"valve",&y,0.21,if b==12. {-0.45} else {0.3});
            }
            for i in 0..21 {
                let u = i as f64/21.;
                let mut y = vec![0.;1435];
                ring(&mut y,766.+476.*u,0.7,0.005);
                ring(&mut y,3180.+665.*u,0.38,0.004);
                put(14.+2.*(1.-(1.-u).powf(1.37)),"ratchet",&y,0.093+u*0.112,1.3*u-0.65);
            }
        }
        Nod => {
            for (i,b) in [0.5,1.25,2.0,2.75,3.5,4.0,5.25,5.75,7.,7.75,12.5,13.25,14.,14.75,15.5,16.75,17.5].into_iter().enumerate() {
                let f = if i%2==0 {149.} else {228.};
                let mut y = noise(rng,0.158,1260.,5980.);
                for (j,x) in y.iter_mut().enumerate() { *x *= (-0.0021*j as f64).exp(); }
                ring(&mut y,f,0.79,0.047);
                ring(&mut y,f*1.63,0.41,0.031);
                ring(&mut y,f*2.15,0.28,0.021);
                dsp::fade(&mut y,0.00052,0.013);
                put(b,"hand",&y,0.218,if i%2==0 {-0.42} else {0.41});
            }
            // The final thumb stroke slips off the string and bottoms out.
            let mut y = vec![0.;samples(0.399)];
            for (i,x) in y.iter_mut().enumerate() {
                let t = i as f64/SR;
                let p = TAU*(49.*t+6.48*(1.-(-t*14.).exp()));
                *x = (p+1.32*(p*2.).sin()).sin()*(-t*5.7).exp();
            }
            dsp::fade(&mut y,0.003,0.049);
            put(19.,"slide",&y,0.228,0.);
        }
        Glass => {
            // A bubble stiffens as it shrinks. Offset reflections from the
            // two walls cross the stereo field before the longer diffuse tail.
            for (b,key,pan) in [(0.,72,-0.47),(1.5,81,0.49),(3.25,84,0.13),(4.,64,-0.58),
                (5.75,79,0.59),(7.5,76,0.26),(8.,62,0.05),(8.5,53,-0.44),(9.5,57,0.32),
                (10.5,65,-0.42),(11.,69,0.23),(11.5,76,0.51),(12.,82,-0.12),(14.,77,0.38),
                (15.5,89,-0.32),(16.,84,0.24),(17.5,72,-0.18),(18.,65,0.)] {
                let f = hz(key as f64);
                let mut y = noise(rng,0.214,2170.,8780.);
                for (j,x) in y.iter_mut().enumerate() {
                    let t = j as f64/SR;
                    let p = TAU*f*(t-0.0071*(1.-(-t*80.).exp()));
                    *x = ((p+0.19*(2.*p).sin()).sin()+0.41* *x*(-t*130.).exp())*(-t*22.).exp();
                }
                dsp::fade(&mut y,0.0032,0.018);
                let g = if b==0. || b==8. || b==18. {0.224} else {0.128};
                put(b,"bubble",&y,g,pan);
                put(b+0.031,"tile",&y,-0.36*g,-0.86);
                put(b+0.067,"tile",&y,0.28*g,0.89);
            }
            let mut air = noise(rng,1.46*beat,1090.,10280.);
            for (j,x) in air.iter_mut().enumerate() {
                let u = j as f64/SR/(1.46*beat);
                *x = u*u*(*x+0.29*(TAU*u*(173.+513.*u)).sin());
            }
            dsp::fade(&mut air,0.01,0.031);
            put(10.5,"surface",&air,0.131,0.);
        }
    }
}

fn print(band:Band, beat:f64, mut p:Stems, kicks:&[(usize,f64)], tone:f64, drive:f64, rng:&mut Rng) -> Parts {
    if band==Spring {
        for k in [2,3] {
            for side in 0..2 {
                let mut speaker:Vec<_> = p[k].iter().map(|x|x[side]).collect();
                dsp::high(&mut speaker,if k==2 {63.} else {97.},2);
                // Pan the cabinets after clipping so saturation cannot pull
                // the two guitars back to centre at the loudest moments.
                let gain_out = if k==2 {[0.164,0.101][side]} else {[0.139,0.193][side]};
                for (i,x) in speaker.iter_mut().enumerate() {
                    let open = ((i as f64/SR-4.*beat)*145.).clamp(0.,1.);
                    let gain = 0.54+open*if k==2 {2.46} else {1.60};
                    *x = (*x*gain*drive).tanh()*gain_out;
                }
                let (lo,hi) = if k==2 {(69.,3570.)} else {(112.,4560.)};
                dsp::band(&mut speaker,lo,hi*tone,3);
                for (dst,s) in p[k].iter_mut().zip(speaker) { dst[side]=s; }
            }
        }
    }
    let (rt,room,slap,repeat,send,duck) = match band {
        Blue => (0.64,0.37,0.27,0.23,0.078,0.14),
        Dust => (1.55,0.53,0.75,0.41,0.20,0.32),
        Spring => (0.44,0.31,0.26,0.25,0.17,0.22),
        Cinder => (0.83,0.28,0.75,0.38,0.19,0.59),
        Nod => (0.31,0.25,0.24,0.19,0.092,0.26),
        Glass => (1.83,0.62,0.75,0.51,0.297,0.41),
    };
    let bus:Vec<Pair> = (0..N).map(|i| std::array::from_fn(|c| {
        0.31*p[0][i][c]+p[2][i][c]+0.72*p[3][i][c]
    })).collect();
    let space = dsp::room(&bus,rt,0.012,301.,if band==Dust {3700.} else {7680.},rng);
    let echo = dsp::echo(&p[3],SR*slap*beat,repeat,4,284.,4890.);
    dsp::mix(&mut p[4],0,&space,room);
    dsp::mix(&mut p[4],0,&echo,send);
    if band==Glass {
        let a = samples(8.*beat);
        let b = samples(12.*beat);
        for lane in &mut p {
            for c in 0..2 {
                let mut wet:Vec<_> = lane[a..b].iter().map(|x|x[c]).collect();
                dsp::low(&mut wet,720.*tone,3);
                for (i,x) in wet.into_iter().enumerate() {
                    let t = i as f64/SR/beat;
                    let mix = (t*3.).min((4.-t)/1.50).clamp(0.,1.);
                    let dry = lane[a+i][c];
                    lane[a+i][c] = dry+mix*(x-dry);
                }
            }
        }
    }
    let env = dsp::duck(kicks,0.004,0.021,0.081,duck);
    std::array::from_fn(|k| {
        let lane = &mut p[k];
        dsp::fade_pair(lane,0.0004,if band==Dust {0.205} else {0.096});
        let gain = if band==Spring && (k==2 || k==3) {1.} else {drive};
        lane.iter().enumerate().map(|(i,x)| {
            let pull = if k==1 || k==2 {env[i]} else {1.};
            x.map(|v| ((v*gain).tanh()*pull) as f32)
        }).collect()
    })
}

fn play(band:Band, bpm:usize, seed:u64, tone:f64, drive:f64, grid:Grid) -> (Parts,Value) {
    let beat = 60./bpm as f64;
    let mut p:Stems = std::array::from_fn(|_|vec![[0.;2];N]);
    let mut bars = Vec::new();
    let mut events = Vec::new();
    let mut kicks = Vec::new();
    let drum_gain = match band {
        Blue => [0.44,0.29,0.18], Dust => [0.60,0.32,0.23],
        Spring => [0.69,0.52,0.26], Cinder => [0.777,0.376,0.259],
        Nod => [0.684,0.485,0.112], Glass => [0.613,0.286,0.198],
    };
    for n in 0..bpm/24 {
        let bar = chart(band,n);
        let mut rows:[String;4] = Default::default();
        let start = 4.*n as f64;
        let clock = |j:usize| {
            let swing = match band {
                Blue => [0.,0.075,0.15,0.075][j%4],
                Spring => [0.,0.04,0.08,0.04][j%4],
                Dust => if j%2==1 {0.031} else {0.},
                Nod if n!=2 && n!=4 && j%2==1 => 0.026,
                Nod | Glass | Cinder => 0.,
            };
            start+j as f64*0.25+swing
        };
        // Isolated streams keep adjacent pitches, pick noise and the room
        // unchanged when a single grid cell is removed or added.
        let stream = |j:usize,k:usize| Rng::new(seed ^ (((16*n+j)*16+k+1) as u64).wrapping_mul(0x9e3779b97f4a7c15));
        for j in 0..16 {
            let written = bar.hook.iter().find(|e|e.0==j);
            for k in 0..4 {
                let base = if k<3 {bar.kit[k][j]} else if written.is_none() {b'.'}
                    else if j%4==0 {b'X'} else {b'x'};
                let hit = grid.hit(n*16+j,k,base);
                rows[k].push(hit as char);
                if hit==b'.' { continue; }
                let strong = hit==b'X';
                let mut rng = stream(j,k);
                let mut at = samples(clock(j)*beat);
                if (k==1 || k==2) && matches!(band,Blue|Dust|Spring) && j!=0 {
                    let late = if band==Dust && k==1 {0.014} else {0.};
                    at += samples(late+rng.uniform(0.,0.006));
                }
                let vel = if strong {1.} else if k==1 {0.42} else if k==3 {0.84} else {0.65};
                let mut e = json!({"sample":at,"beat":clock(j),"step":j,"bar":n+1,
                    "type":(["kick","clap","hat","hook"][k]),"accent":strong});
                if band==Cinder {
                    e["voice"] = json!(["piston","housing","escapement","lever"][k]);
                }
                let vowel = band==Nod && (n==1 || n==2 || n==4 && j==11);
                if band==Nod {
                    e["voice"] = json!(["foot","paw","shaker",if vowel {"reply"} else {"clav"}][k]);
                }
                if band==Glass {
                    e["voice"] = json!(["pulse","rim","tick","marimba"][k]);
                }
                if k<3 {
                    let crash = k==2 && (band==Spring && (j==0 && (n==1 || n==4) || n==5 && j==8)
                        || band==Cinder && n==4 && j==0 || band==Blue && n==5 && j==8);
                    let open = strong && j%4==2 || band==Nod && k==1 && j%8==4;
                    let y = kit(band,k,open,crash,tone,&mut rng);
                    let pan = match band {
                        Nod if k==1 => if j%8==4 {-0.29} else {0.26},
                        Glass if k!=0 => rng.uniform(-0.74,0.74),
                        _ => [0.,-0.087,0.32][k],
                    };
                    dsp::add(&mut p[0],at as isize,&y,vel*drum_gain[k]*rng.uniform(0.94,1.04),pan);
                    if k==0 { kicks.push((at,vel)); }
                } else {
                    let (_,key,g) = written.copied().unwrap_or((j,bar.harmony[0]+12,0.36));
                    let len = g*beat;
                    let (y,gain,pan) = match band {
                        Blue => (wind(key,len,true,tone,&mut rng),0.224,-0.12),
                        Dust => (keys(key,len,at,true,tone,&mut rng),0.149,0.19),
                        Spring => (guitar(key,len,g>=0.75 && (n==1||n==4),n==5 && j<8,&mut rng),1.32,0.07),
                        Cinder => (metal(key,len,true,tone,&mut rng),0.222,0.11),
                        Nod => (funk(key,len,vowel,tone,&mut rng),if vowel {0.244} else {0.169},0.12),
                        Glass => (marimba(key,len,tone,&mut rng),0.213,((key-72) as f64/31.).clamp(-0.58,0.58)),
                    };
                    dsp::add(&mut p[3],at as isize,&y,gain*vel,pan);
                    e["midi"] = json!(key);
                }
                events.push(e);
            }
        }
        for &(j,key,g) in bar.bass {
            let at = samples(clock(j)*beat);
            let mut rng = stream(j,4);
            let y = bass(band,key,g*beat,tone,&mut rng);
            let gain = match band {Blue=>0.326,Dust=>0.258,Spring=>0.334,Cinder=>0.378,Nod=>0.383,Glass=>0.277};
            dsp::add(&mut p[1],at as isize,&y,gain,0.);
            events.push(json!({"type":"bass","sample":at,"midi":key,"bar":n+1,"step":j,"beat":clock(j)}));
        }
        for &(j,g) in bar.comp {
            for (i,mut key) in bar.harmony.into_iter().enumerate() {
                if band==Spring && i==3 { continue; }
                if band==Spring && i==1 && j%8>=4 && n!=5 { key+=2; }
                if band==Nod && n==4 && j==8 { key=[53,58,62,69][i]; }
                let mut rng = stream(j,5+i);
                let delay = match band {Blue=>84,Dust=>549,Spring=>174,Cinder=>67,Nod=>122,Glass=>885};
                let at = samples(clock(j)*beat)+i*delay;
                let len = g*beat;
                let (y,gain) = match band {
                    Blue => (wind(key,len,false,tone,&mut rng),0.081),
                    Dust => (keys(key,len,at,false,tone,&mut rng),0.088),
                    Spring => (guitar(key,len,false,n==3 || n==5 && j<8 || n==1 && j%4==2,&mut rng),0.68),
                    Cinder => (metal(key,len,false,tone,&mut rng),0.087),
                    Nod => (funk(key,len,false,tone,&mut rng),0.091),
                    Glass => (halo(key,len,tone,&mut rng),0.075),
                };
                let pan = if band==Blue {[-0.06,0.33,0.12,0.51][i]} else {[-0.58,0.33,-0.32,0.59][i]};
                dsp::add(&mut p[2],at as isize,&y,gain,pan);
                events.push(json!({"type":"chord","sample":at,"midi":key,"bar":n+1,"step":j,"beat":clock(j)}));
            }
        }
        let riff:&[Note] = match (band,n) {
            (Spring,1) => &[(0,40,0.77),(4,40,0.38),(8,40,0.73),(12,40,0.41)],
            (Spring,2) => &[(0,45,0.71),(8,45,0.68)],
            (Cinder,4) => &[(0,43,0.65),(3,43,0.33),(5,44,0.68),(8,43,0.43),
                (10,43,0.58),(13,50,0.60)],
            (Cinder,5) => &[(0,43,0.65),(3,43,0.33),(5,44,0.68),(8,43,0.63),
                (11,50,0.56),(14,49,0.47)],
            _ => &[],
        };
        for &(j,key,g) in riff {
            let at = samples(clock(j)*beat);
            let y = fifth(key,g*beat,tone,drive,band==Cinder);
            let (gain,pan) = if band==Cinder {(0.251,-0.14)} else {(0.94,-0.30)};
            dsp::add(&mut p[2],at as isize,&y,gain,pan);
            events.push(json!({"type":"chord","voice":"fifth","sample":at,"midi":key,
                "bar":n+1,"step":j,"beat":clock(j)}));
        }
        bars.push(json!({"bar":n+1,"startSample":samples(start*beat),"kick":rows[0],
            "clap":rows[1],"hat":rows[2],"bell":rows[3]}));
    }
    foley(band,beat,&mut p[4],&mut events,&mut Rng::new(seed^0xebe39651));
    events.sort_by_key(|e|e["sample"].as_u64());
    let parts = print(band,beat,p,&kicks,tone,drive,&mut Rng::new(seed^0x4c0cd131));
    (parts,json!({"bars":bars,"events":events}))
}
