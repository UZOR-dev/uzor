//! PHASE 54 — 54 beats of acid dub at 135 BPM, in F-sharp minor.
//! Synthesize just the 24-second cut. The project owns the trailing half-bar.

use super::dsp::*;
use serde_json::{json, Value};
use std::f64::consts::TAU;

const TONIC: u8 = 42;
const BPM: f64 = 135.0;
const BEAT: f64 = SR * 60.0 / BPM;
const BARS: usize = 14;
const FOUR: &str = "X...X...X...X...";
const OFF: &str = "..X...X...X...X.";
const BACK: &str = "....x.......x...";
const REST: &str = "................";
const KICK: [&str; BARS] = [
    FOUR, FOUR, FOUR, FOUR, FOUR, FOUR, REST, FOUR, FOUR, FOUR, FOUR, FOUR,
    "X...X...X.x.XX..", "X...............",
];
const HAT: [&str; BARS] = [
    REST, REST, REST, REST, OFF, OFF, REST, OFF, OFF, "..X...X..xX...X.",
    "..X...X...X..xX.", OFF, "..X...X..xX..xx.", "X...............",
];
const CLAP: [&str; BARS] = [
    REST, REST, REST, REST, REST, "............x...", REST, REST, REST,
    BACK, "....x.......X...", BACK, "....X.......X.xx", REST,
];

// Semitones relative to F#2. A leading + accents, a trailing ~ slides forward.
const A: (&str, &str) = ("A", "0 0 +0 0 . 0 0 +0 0 0 +0 0 0 +3~ 0 0");
const FORM: [(&str, &str); BARS] = [
    A,
    ("B", "0 0 +0 0 . 0 0 +0 0 0 +0 0 0 0 0 +0"),
    A,
    ("C", "0 0 +0 0 . 0 0 +0 0 0 +0 0 0 +3~ 0 +10"),
    ("D", "0 0 +0 0 . 0 0 +0 0 0 +0 0 +7~ 10 0 +0"),
    ("E", "0 0 +0 0 . 0 0 +0 0 +0 0 0 +3~ 0 . ."),
    ("F", "+12~ 15 . +12 . 7 +10~ 12 . +3 0 +0 +12~ 19 . ."),
    A,
    ("G", "0 0 +0 0 . 0 0 +0 0 0 +0 0 +7~ 10 7 +3"),
    ("H", "0 +3~ 0 0 . 0 0 +0 0 0 +0 0 0 +3~ 0 0"),
    ("I", "0 0 +0 0 . +3~ 0 +0 0 0 +0 0 +7~ 10 0 +12"),
    ("J", "0 0 +12~ 15 . 0 0 +12 0 0 +12~ 10 0 +7~ 3 0"),
    ("L", "0 0 +12~ 15 0 +7 0 +10 0 +12~ 19 +22 +24 . . ."),
    ("Z", "+12~ 0 . . . . . . . . . . . . . ."),
];
const FILTER: &[(f64, f64)] = &[
    (0.0, 0.242), (0.8, 0.218), (3.1, 0.231), (4.5, 0.251), (6.0, 0.218),
    (8.0, 0.226), (10.7, 0.257), (12.0, 0.235), (15.1, 0.281), (16.0, 0.2),
    (18.7, 0.267), (20.0, 0.212), (22.5, 0.29), (23.9, 0.45), (24.0, 0.68),
    (24.8, 0.51), (25.7, 0.76), (26.3, 0.53), (27.3, 0.81), (27.8, 0.24),
    (28.0, 0.27), (29.75, 0.209), (31.6, 0.24), (33.85, 0.29), (35.2, 0.22),
    (36.1, 0.262), (37.35, 0.313), (39.65, 0.257), (40.1, 0.331), (42.7, 0.38),
    (43.82, 0.5), (44.1, 0.68), (45.31, 0.45), (46.4, 0.74), (47.57, 0.51),
    (48.0, 0.69), (50.2, 0.82), (51.2, 0.87), (51.89, 0.41), (52.0, 0.69),
    (52.7, 0.218), (54.0, 0.13),
];

// Avoid drift at the fractional 16000/3 samples per sixteenth.
fn grid(slot: usize) -> usize {
    (16_000 * slot + 1) / 3
}

fn curve(points: &[(f64, f64)], sample: usize) -> f64 {
    interp(points, sample as f64 / BEAT)
}

fn rounded(x: f64, scale: f64) -> f64 {
    (x * scale).round() / scale
}

struct Session {
    grid: super::Grid,
    rng: Rng,
    tone: f64,
    drive: f64,
    kicks: Vec<(usize, f64)>,
    events: Vec<Value>,
}

impl Session {
    fn mark(&mut self, kind: &str, at: usize, mut event: Value) {
        event["type"] = json!(kind);
        event["sample"] = json!(at);
        event["seconds"] = json!(rounded(at as f64 / SR, 1e6));
        event["frame30"] = json!(at as f64 / 1600.0);
        self.events.push(event);
    }

    fn noise(&mut self, n: usize, lo: f64, hi: f64) -> Vec<f64> {
        let mut x: Vec<_> = (0..n).map(|_| self.rng.noise()).collect();
        band(&mut x, lo, hi, 2);
        x
    }

    fn thump(&mut self, energy: f64) -> Vec<f64> {
        let n = samples(0.405);
        let root = hz(f64::from(TONIC - 12));
        let skin = self.noise(n, 630.0, 3900.0);
        let metal = self.noise(n, 3570.0, 11700.0);
        let mut body = Vec::with_capacity(n);
        let mut crush = Vec::with_capacity(n);
        // Three pitch time constants give the transient, knock and low tail.
        for i in 0..n {
            let t = i as f64 / SR;
            let ph = TAU * (root * t + 7.61 * (1.0 - (-t / 0.049).exp())
                + 0.62 * (1.0 - (-t / 0.0042).exp()) + 0.59 * (1.0 - (-t / 0.00059).exp()));
            let amp = (t / 0.00032).min(1.0) * (-(t - 0.022).max(0.0) / 0.115).exp();
            let direct = amp * ((ph + 0.055).sin() + 0.206 * (2.0 * ph - 0.54).sin()
                + 0.054 * (3.0 * ph + 0.68).sin());
            let tape = ((2.02 + 0.47 * energy) * direct * self.drive).atan() * 0.83;
            let beater = (0.295 * (4.09 * ph).sin() + 0.268 * (6.7 * ph).sin()) * (-t / 0.014).exp();
            let smack = (TAU * (176.0 * t + 0.45 * (1.0 - (-t / 0.006).exp()))).sin();
            body.push(0.64 * tape + 0.46 * direct + 0.88 * skin[i] * (-t / 0.012).exp()
                + 0.536 * metal[i] * (-t / 0.0027).exp() + beater + 0.39 * smack * (-t / 0.026).exp());
            crush.push((direct * 5.0 * self.drive).tanh());
        }
        band(&mut crush, 112.0, 2430.0, 2);
        for (i, x) in body.iter_mut().enumerate() {
            let grit = (1.7 * crush[i]).tanh() * (-(i as f64) / (SR * 0.151)).exp();
            *x = (1.47 * (*x + 0.127 * grit)).tanh();
        }
        high(&mut body, 27.0, 2);
        for (i, x) in body.iter_mut().enumerate() {
            let t = i as f64 / SR;
            *x *= 0.75 + 0.28 * (-t / 0.082).exp();
            if energy < 0.8 {
                *x *= (-t / 0.074).exp();
            }
        }
        fade(&mut body, 0.00014, 0.104);
        body
    }

    fn cymbal(&mut self, open: bool) -> Vec<f64> {
        let n = samples(if open { 0.273 } else { 0.066 });
        let mut ring = vec![0.0; n];
        for (carrier, modulator) in [
            (3291.0, 2267.0), (4201.0, 2433.0), (4986.0, 4347.0),
            (6049.0, 2905.0), (7195.0, 3217.0), (8829.0, 1542.0),
        ] {
            let w = TAU * carrier * self.rng.uniform(0.984, 1.016);
            let start = self.rng.uniform(0.0, TAU);
            for (i, x) in ring.iter_mut().enumerate() {
                let t = i as f64 / SR;
                *x += (w * t + start + 1.63 * (TAU * modulator * t).sin()).sin();
            }
        }
        band(&mut ring, 2790.0, 11900.0, 3);
        let mut air: Vec<_> = (0..n).map(|_| self.rng.noise()).collect();
        high(&mut air, 5300.0, 3);
        let decay = if open { 0.078 } else { 0.023 };
        for (i, x) in ring.iter_mut().enumerate() {
            let t = i as f64 / SR;
            let env = 0.54 * (-t / 0.005).exp() + 0.71 * (-t / decay).exp();
            *x = (0.886 * 0.38 * *x + 0.77 * air[i]) * env;
        }
        low(&mut ring, 13800.0, 2);
        fade(&mut ring, 0.00023, if open { 0.029 } else { 0.007 });
        ring
    }

    fn percussion(&mut self) -> (Vec<Pair>, Vec<Pair>) {
        let mut lo = vec![[0.0; 2]; N];
        let mut hi = vec![[0.0; 2]; N];
        for b in 0..BARS {
            for j in 0..16 {
                let s = grid(16 * b + j);
                let kick = self.grid.hit(16 * b + j, 0, KICK[b].as_bytes()[j]);
                if kick != b'.' {
                    let energy = if kick == b'x' { 0.58 } else if b >= 7 { 1.03 } else { 0.96 };
                    add(&mut lo, s as isize, &self.thump(energy), 0.87 * energy, 0.0);
                    self.kicks.push((s, energy));
                    self.mark("kick", s, json!({"velocity": energy}));
                }
                let hat = self.grid.hit(16 * b + j, 2, HAT[b].as_bytes()[j]);
                if hat != b'.' {
                    let open = hat == b'X';
                    let vel = (if open { 0.245 } else { 0.088 }) * self.rng.uniform(0.94, 1.05);
                    let at = s + self.rng.uniform(12.0, 106.0).round() as usize + 119 * (j % 2);
                    add(&mut hi, at as isize, &self.cymbal(open), vel, if open { -0.16 } else { 0.43 });
                    self.mark("hat", at, json!({"velocity": rounded(vel, 1e3), "open": open}));
                }
                let hand = self.grid.hit(16 * b + j, 1, CLAP[b].as_bytes()[j]);
                if hand != b'.' {
                    let vel = (if hand == b'X' { 0.145 } else { 0.101 }) * self.rng.uniform(0.95, 1.06);
                    let at = s + self.rng.uniform(35.0, 91.0).round() as usize;
                    add(&mut hi, at as isize, &clap(&mut self.rng, vel, j > 12), vel, 0.17);
                    self.mark(if j > 12 { "snare" } else { "clap" }, at, json!({"velocity": rounded(vel, 1e3)}));
                }
            }
        }
        let mut reflections = room(&hi, 0.46, 0.008, 570.0, 10400.0, &mut self.rng);
        let lows = room(&lo, 0.42, 0.009, 330.0, 5310.0, &mut self.rng);
        for i in 0..N {
            for ch in 0..2 {
                lo[i][ch] = 0.963 * ((lo[i][ch] + hi[i][ch]) * 1.24).tanh();
                reflections[i][ch] = reflections[i][ch] * 0.33 + lows[i][ch] * 0.119;
            }
        }
        (lo, reflections)
    }

    fn bass(&mut self) -> Vec<Pair> {
        let mut line = vec![0.0; N];
        for (b, row) in KICK.iter().take(13).enumerate() {
            if b == 6 {
                continue;
            }
            for (j, hit) in row.bytes().enumerate() {
                let hit = self.grid.hit(b * 16 + j, 0, hit);
                if j % 4 == 0 || hit != b'.' || (b == 12 && j >= 10) {
                    continue;
                }
                let at = grid(b * 16 + j) + 123 * (j % 2);
                let note = if matches!((b, j), (5, 13) | (10, 13) | (11, 5)) { TONIC - 9 } else { TONIC - 12 };
                let f = hz(f64::from(note));
                let mut pulse = Vec::with_capacity(samples(0.127));
                for i in 0..samples(0.127) {
                    let t = i as f64 / SR;
                    let ph = TAU * (f * t + 0.055 * (1.0 - (-t / 0.006).exp()));
                    let core = 0.92 * (ph + 0.16).sin() + 0.37 * (2.0 * ph + 0.43).sin()
                        + 0.127 * (3.0 * ph - 0.3).sin();
                    let edge = (2.01 * ph + 0.56 * ph.sin()).sin() * (-t / 0.054).exp();
                    let gate = (t / 0.0037).min(1.0) * (-t / 0.164).exp() * ((0.116 - t) / 0.018).clamp(0.0, 1.0);
                    pulse.push((drive(core, 1.18 * self.drive) + 0.21 * edge) * gate);
                }
                let vel = [0.23, 0.37, 0.325][j % 4 - 1] * self.rng.uniform(0.94, 1.03);
                fade(&mut pulse, 0.001, 0.012);
                for (out, x) in line[at..].iter_mut().zip(pulse) {
                    *out += vel * x;
                }
                self.mark("bass", at, json!({"midi": note, "velocity": rounded(vel, 1e3)}));
            }
        }
        band(&mut line, 32.0, 552.0, 2);
        let ducking = duck(&self.kicks, 0.012, 0.082, 0.043, 0.95);
        line.into_iter().zip(ducking).map(|(x, gain)| [x * gain; 2]).collect()
    }
}

struct Note {
    at: usize,
    end: usize,
    midi: u8,
    accent: bool,
    tied: bool,
}

impl Session {
    fn sequence(&mut self) -> (Vec<Note>, Vec<Value>) {
        let mut notes = Vec::new();
        let mut bars = Vec::with_capacity(BARS);
        let mut tied = false;
        for (b, (name, pattern)) in FORM.into_iter().enumerate() {
            let mut mask = String::with_capacity(16);
            for (j, token) in pattern.split_whitespace().enumerate() {
                let velocity = self.grid.note(16 * b + j, token);
                if velocity == b'.' {
                    mask.push('.');
                    tied = false;
                    continue;
                }
                let slot = 16 * b + j;
                let shuffle = if j == 0 { 0 } else {
                    self.rng.uniform(-13.0, 15.0).round() as isize + 113 * (j % 2) as isize
                };
                let at = (grid(slot) as isize + shuffle) as usize;
                let accent = velocity == b'X';
                let slide = token.ends_with('~');
                let token = if token == "." { "0" } else { token };
                let offset = token.trim_start_matches('+').trim_end_matches('~')
                    .parse::<u8>().expect("PHASE 54 semitone");
                let midi = TONIC + offset;
                let hold = if accent { 0.82 } else { self.rng.uniform(0.614, 0.721) };
                let end = if slide { grid(slot + 1) + 200 } else { at + (hold * BEAT / 4.0).round() as usize };
                notes.push(Note { at, end, midi, accent, tied });
                mask.push(if accent { 'X' } else { 'x' });
                self.mark("acid", at, json!({
                    "bar": b + 1, "step": j, "midi": midi, "accent": accent,
                    "slideIn": tied, "slideOut": slide,
                }));
                tied = slide;
            }
            let start = grid(b * 16);
            bars.push(json!({
                "bar": b + 1, "kick": self.grid.row(b, 0, KICK[b]),
                "hat": self.grid.row(b, 2, HAT[b]), "clap": self.grid.row(b, 1, CLAP[b]),
                "acid": mask, "bell": mask, "motif": name,
                "startSample": start, "startFrame": start as f64 / 1600.0,
            }));
        }
        (notes, bars)
    }

    fn ladder(&self, notes: &[Note], shape: &[f64]) -> Vec<f64> {
        const WAVE: &[(f64, f64)] = &[
            (0.0, 0.176), (8.0, 0.24), (19.0, 0.09), (24.0, 0.33), (27.0, 0.26),
            (28.0, 0.13), (36.0, 0.1), (45.0, 0.41), (51.0, 0.28),
        ];
        let mut source = Vec::with_capacity(N * 4);
        let mut next = 0;
        let mut gate_end = 0;
        let mut pitch = f64::from(TONIC);
        let mut target = pitch;
        let (mut env, mut emph, mut amp) = (0.0_f64, 0.0_f64, 0.0_f64);
        let (mut u1, mut u2, mut u3, mut u4) = (0.0, 0.0, 0.0, 0.0);
        let mut phase = 0.0;
        for (i, &ctrl) in shape.iter().enumerate() {
            if next < notes.len() && notes[next].at == i {
                let note = &notes[next];
                next += 1;
                target = f64::from(note.midi);
                gate_end = gate_end.max(note.end);
                if !note.tied {
                    pitch = target;
                    env = 1.0;
                } else if note.accent {
                    env = env.max(0.71);
                }
                if note.accent {
                    emph = (1.0 + 0.2 * emph).min(1.09);
                }
            }
            pitch += (target - pitch) * 0.00096;
            amp += if i < gate_end { (1.0 - amp) * 0.0145 } else { -amp * 0.0057 };
            env *= 0.999678 - 0.000062 * emph;
            emph *= 0.999705;
            let t = i as f64 / SR;
            let drift = 0.016 * (21.83 * t).sin() + 0.011 * (5.1 * t).sin();
            let f = hz(pitch + drift);
            let cutoff = 166.0 + 0.37 * f + 202.0 * ctrl * ctrl
                + env * (202.0 + 1405.0 * ctrl.powf(1.54)) * (1.0 + emph * 1.57) + 179.0 * emph;
            let a = (TAU * self.tone * cutoff.min(5980.0) / (8.0 * SR)).tan();
            let g = a / (1.0 + a);
            let res = 3.76 + 0.056 * (1.87 * t).cos() - 0.108 * emph - 0.072 * ctrl;
            let sw = curve(WAVE, i);
            let denom = 1.0 + res * g.powi(4);
            // Four integrators at 192 kHz. Blend the last stages for a softer
            // slope, and saturate inside the resonant feedback loop.
            for _ in 0..4 {
                phase += f / (4.0 * SR);
                if phase >= 1.0 {
                    phase -= 1.0;
                }
                let square = if phase > 0.531 { 0.91 } else { -0.803 };
                let x = (2.0 * phase - 1.0) * (1.0 - sw) + sw * square;
                let fb = (1.0 - g) * (u4 + g * (u3 + g * (u2 + g * u1)));
                let input = ((1.22 * x - res * fb) / denom).tanh();
                let v1 = g * (input - u1);
                let y1 = u1 + v1;
                u1 = y1 + v1;
                let v2 = g * (y1 - u2);
                let y2 = u2 + v2;
                u2 = y2 + v2;
                let v3 = g * (y2 - u3);
                let y3 = u3 + v3;
                u3 = y3 + v3;
                let v4 = g * (y3 - u4);
                let y4 = u4 + v4;
                u4 = y4 + v4;
                let color = 0.98 * y4 + 0.73 * y3 - 0.19 * y2;
                let z = color * amp * (0.67 + 0.12 * env + 0.53 * emph);
                source.push(((2.12 * z + 0.21 * z * z) * self.drive).tanh());
            }
        }
        downsample4(&source)
    }

    fn lead_dry(&self, notes: &[Note]) -> Vec<Pair> {
        const LEVEL: &[(f64, f64)] = &[
            (0.0, 0.99), (16.0, 0.97), (23.0, 0.99), (24.0, 1.02), (27.4, 1.11),
            (28.0, 1.0), (42.0, 0.97), (45.0, 0.96), (50.0, 0.98), (52.0, 1.03),
        ];
        let shape: Vec<_> = (0..N).map(|i| curve(FILTER, i)).collect();
        let mut y = self.ladder(notes, &shape);
        high(&mut y, 59.0, 2);
        let mut upper = y.clone();
        high(&mut upper, 507.0, 2);
        for i in 0..N {
            y[i] = drive(y[i], 1.52 * self.drive);
            upper[i] = drive(upper[i], 4.09 * self.drive);
        }
        band(&mut upper, 569.0, 6810.0, 2);
        // Bidirectional filtering keeps the presence band in phase with the dry voice.
        let mut sheen = y.clone();
        for _ in 0..2 {
            band(&mut sheen, 617.0, 4910.0, 2);
            sheen.reverse();
        }
        for i in 0..N {
            let bright = ((0.65 - shape[i]) * 2.63).clamp(0.0, 1.0);
            y[i] = 0.92 * y[i] + (0.14 + 0.61 * bright) * sheen[i]
                + (0.19 + 0.225 * bright) * upper[i];
        }
        low(&mut y, 9410.0, 2);
        high(&mut y, 83.0, 2);
        for (i, x) in y.iter_mut().enumerate() {
            *x *= curve(LEVEL, i);
        }
        let mut air = y.clone();
        band(&mut air, 780.0, 5970.0, 2);
        let mut stereo = vec![[0.0; 2]; N];
        add(&mut stereo, 0, &y, 1.0, 0.028);
        for (i, frame) in stereo.iter_mut().enumerate() {
            frame[0] += 0.143 * air[(i + N - 546) % N];
            frame[1] -= 0.143 * air[(i + N - 779) % N];
        }
        stereo
    }

    fn lead(&mut self, notes: &[Note]) -> Vec<Pair> {
        const SEND: &[(f64, f64)] = &[
            (0.0, 0.31), (15.0, 0.43), (23.0, 0.47), (24.0, 1.0), (27.0, 1.21),
            (28.0, 0.44), (38.0, 0.57), (45.0, 0.82), (52.0, 1.22),
        ];
        let mut voice = self.lead_dry(notes);
        let repeats = echo(&voice, 0.75 * BEAT, 0.44, 5, 542.0, 5720.0);
        let space = room(&voice, 0.98, 0.014, 705.0, 8140.0, &mut self.rng);
        let sidechain = duck(&self.kicks, 0.008, 0.024, 0.038, 0.52);
        for i in 0..N {
            let send = curve(SEND, i);
            for ch in 0..2 {
                let fx = repeats[i][ch] * 0.24 + space[i][ch] * 0.21;
                voice[i][ch] = (voice[i][ch] + send * fx) * sidechain[i] * 0.322;
            }
        }
        voice
    }
}

fn channels(x: &mut [Pair], process: impl Fn(&mut [f64])) {
    let mut mono = vec![0.0; x.len()];
    for ch in 0..2 {
        for (frame, sample) in x.iter().zip(&mut mono) {
            *sample = frame[ch];
        }
        process(&mut mono);
        for (frame, sample) in x.iter_mut().zip(&mono) {
            frame[ch] = *sample;
        }
    }
}

impl Session {
    fn stab(&mut self, notes: [u8; 4], decay: f64) -> Vec<Pair> {
        let n = samples(decay * 3.4);
        let mut chord = vec![[0.0; 2]; n];
        for (k, midi) in notes.into_iter().enumerate() {
            for side in [-1.0, 1.0] {
                let cents = side * 6.0 + self.rng.uniform(-3.0, 3.0);
                let w = TAU * hz(f64::from(midi)) * 2.0_f64.powf(cents / 1200.0);
                let mut part = Vec::with_capacity(n);
                for i in 0..n {
                    let t = i as f64 / SR;
                    let ph = w * (t + 0.00034 * (TAU * t * 4.3 + k as f64).sin());
                    let metal = (1.997 * ph + 0.41 * (3.96 * ph).sin()).sin() * (-t / 0.094).exp();
                    let p = ((ph + 0.26 * metal) / TAU).rem_euclid(1.0);
                    let saw = if p < 0.926 { 2.0 * p / 0.926 - 1.0 } else { 1.0 - 2.0 * (p - 0.926) / 0.074 };
                    part.push(saw + 0.64 * (ph + 1.24 * metal).sin());
                }
                add(&mut chord, 0, &part, 1.0, side * (0.21 + k as f64 * 0.09));
            }
        }
        let energy: f64 = chord.iter().flatten().map(|x| x * x).sum();
        let gain = (2.0 * n as f64 / energy).sqrt();
        channels(&mut chord, |x| {
            let mut mid = x.to_vec();
            let mut high_mid = x.to_vec();
            band(&mut mid, 405.0, 1800.0, 2);
            band(&mut high_mid, 1820.0, 4830.0, 2);
            for (i, sample) in x.iter_mut().enumerate() {
                let t = i as f64 / SR;
                let env = (1.0 - (-t / 0.003).exp()) * (-t / decay).exp();
                let color = 0.6 * *sample + 0.62 * mid[i] + 0.36 * high_mid[i];
                *sample = drive(color * env * gain, 1.21 * self.drive);
            }
            high(x, 260.0, 2);
        });
        fade_pair(&mut chord, 0.002, 0.04);
        chord
    }

    fn chords(&mut self) -> Vec<Pair> {
        const MINOR: [u8; 4] = [54, 61, 64, 69];
        const FOURTH: [u8; 4] = [52, 59, 64, 68];
        const FIFTH: [u8; 4] = [49, 56, 61, 64];
        let mut stabs = vec![[0.0; 2]; N];
        for (slot, chord, vel, decay) in [
            (92, MINOR, 0.34, 0.102), (96, FOURTH, 0.37, 0.11), (112, MINOR, 0.56, 0.14),
            (150, FIFTH, 0.41, 0.068), (158, FOURTH, 0.49, 0.079), (170, MINOR, 0.57, 0.091),
            (178, MINOR, 0.48, 0.104), (186, FOURTH, 0.41, 0.07), (191, FIFTH, 0.39, 0.066),
            (198, MINOR, 0.49, 0.097), (202, FOURTH, 0.57, 0.068), (208, MINOR, 0.93, 0.158),
        ] {
            let at = grid(slot);
            mix(&mut stabs, at as isize, &self.stab(chord, decay), vel);
            self.mark("stab", at, json!({"midi": chord, "velocity": vel}));
        }
        let repeats = echo(&stabs, 0.75 * BEAT, 0.57, 5, 490.0, 6360.0);
        let space = room(&stabs, 1.12, 0.021, 380.0, 6100.0, &mut self.rng);
        let sidechain = duck(&self.kicks, 0.007, 0.023, 0.042, 0.46);
        for i in 0..N {
            for ch in 0..2 {
                stabs[i][ch] = (stabs[i][ch] + 0.36 * repeats[i][ch] + 0.55 * space[i][ch])
                    * sidechain[i] * 0.141;
            }
        }
        stabs
    }

    fn effects(&mut self, mut reflections: Vec<Pair>) -> Vec<Pair> {
        let mut out = vec![[0.0; 2]; N];
        for (beat, vel) in [(16, 0.18), (24, 0.26), (28, 0.57), (44, 0.37), (52, 0.75)] {
            let at = grid(beat * 4);
            let n = samples(0.82);
            let spray = self.noise(n, 2760.0, 15100.0);
            let flash = self.noise(n, 1500.0, 7600.0);
            let mut splash = Vec::with_capacity(n);
            for i in 0..n {
                let t = i as f64 / SR;
                splash.push([spray[i] * (-t / 0.253).exp(), flash[i] * (-t / 0.136).exp()]);
            }
            fade_pair(&mut splash, 0.001, 0.031);
            mix(&mut out, at as isize, &splash, 0.162 * vel);
            self.mark("impact", at, json!({"velocity": vel}));
        }
        for (beat, beats, vel) in [
            (24.0, 1.2, 0.43), (27.63, 3.54, 0.9), (44.0, 1.77, 0.57), (51.8, 3.5, 0.71),
        ] {
            let at = (beat * BEAT).round() as usize;
            let n = (beats * BEAT).round() as usize;
            let mut riser = self.noise(n, 660.0, 9580.0);
            let mut ph = 0.0;
            let delta = TAU * hz(54.0) / SR;
            for (i, x) in riser.iter_mut().enumerate() {
                let q = i as f64 / (n - 1) as f64;
                ph += delta * (1.0 + 2.6 * q * q);
                let shiver = (ph + 0.37 * (2.07 * ph).sin()).sin() * 0.67 + 0.75 * (1.005 * ph).sin();
                *x = (0.079 * *x + 0.035 * shiver) * q * q;
            }
            fade(&mut riser, 0.008, 0.015);
            add(&mut out, (at - n) as isize, &riser, vel, 0.33);
            self.mark("riserEnd", at, json!({}));
        }
        let mut tail: Vec<_> = (0..samples(0.79)).map(|i| {
            let t = i as f64 / SR;
            let ph = TAU * (hz(30.0) * t + 4.1 * (1.0 - (-t / 0.063).exp()));
            ph.sin() * (-t / 0.274).exp()
        }).collect();
        fade(&mut tail, 0.059, 0.058);
        add(&mut out, grid(208) as isize, &tail, 0.178, 0.0);
        let space = room(&out, 1.1, 0.017, 392.0, 8530.0, &mut self.rng);
        mix(&mut out, 0, &space, 0.43);
        channels(&mut out, |x| high(x, 28.0, 2));
        mix(&mut reflections, 0, &out, 1.0);
        reflections
    }

    fn score(mut self, bars: Vec<Value>) -> Value {
        let mut milestones = Vec::new();
        for (name, beat) in [
            ("opening", 0), ("reprise", 8), ("openHats", 16), ("break", 24),
            ("drop", 28), ("answer", 36), ("highSlides", 44), ("fill", 48), ("button", 52),
        ] {
            let at = grid(beat * 4);
            self.mark("cue", at, json!({"name": name}));
            milestones.push(json!({
                "name": name, "beat": beat, "sample": at,
                "seconds": rounded(at as f64 / SR, 1e7), "frame30": at as f64 / 1600.0,
            }));
        }
        let mut motifs = json!({});
        for (name, text) in FORM {
            motifs[name] = json!(text);
        }
        let cutoff: Vec<_> = FILTER.iter().map(|&(beat, value)| [beat * 60.0 / BPM, value]).collect();
        let hits: Vec<_> = self.kicks.iter().map(|k| k.0).collect();
        self.events.sort_by_key(|event| event["sample"].as_u64());
        json!({
            "signature": [4, 4], "bars": bars, "fps": 30, "durationFrames": 720, "seconds": 24.0,
            "samplesPerSixteenth": BEAT / 4.0, "beats": 54, "key": "F# minor",
            "source": "Original synthesized voices only", "kickSamples": hits, "motifs": motifs,
            "filterShape": cutoff, "milestones": milestones, "events": self.events,
        })
    }
}

// Convert each finished bus immediately, keeping only the stereo stems and
// the percussion room return alive while subsequent voices are synthesized.
fn finish(mut stereo: Vec<Pair>, edit: &[f64]) -> Vec<[f32; 2]> {
    fade_pair(&mut stereo, 0.00016, 0.052);
    stereo.into_iter().zip(edit).map(|(frame, &gain)| {
        frame.map(|x| (x * gain).clamp(-1.0, 1.0) as f32)
    }).collect()
}

pub(super) fn compose(seed: u64, tone: f64, drive_scale: f64, grid: super::Grid) -> (super::Parts, Value) {
    const EDIT: &[(f64, f64)] = &[
        (0.0, 1.0), (27.47, 1.0), (27.69, 0.062), (27.98, 0.062), (28.0, 1.0),
        (53.01, 1.0), (53.54, 0.71), (53.88, 0.21), (54.0, 0.0),
    ];
    let mut session = Session {
        grid,
        rng: Rng::new(seed),
        tone: tone.clamp(0.5, 1.6),
        drive: drive_scale.clamp(0.5, 1.6),
        kicks: Vec::new(),
        events: Vec::new(),
    };
    let edit: Vec<_> = (0..N).map(|i| curve(EDIT, i)).collect();
    let (drums, reflections) = session.percussion();
    let drums = finish(drums, &edit);
    let bass = finish(session.bass(), &edit);
    let (notes, bars) = session.sequence();
    let lead = finish(session.lead(&notes), &edit);
    let chords = finish(session.chords(), &edit);
    let fx = finish(session.effects(reflections), &edit);
    ([drums, bass, chords, lead, fx], session.score(bars))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractional_clock_and_legato_match_the_cut() {
        let mut session = Session {
            grid: Default::default(),
            rng: Rng::new(540135),
            tone: 1.0,
            drive: 1.0,
            kicks: Vec::new(),
            events: Vec::new(),
        };
        let (notes, bars) = session.sequence();
        assert_eq!(grid(54 * 4), N);
        assert_eq!(bars.len(), 14);
        assert_eq!(bars[6]["startSample"], 512000);
        assert_eq!(bars[7]["startSample"], 597333);
        assert_eq!(bars[13]["acid"], "Xx..............");
        assert_eq!(notes.len(), 189);
        assert_eq!(notes.iter().filter(|n| n.accent).count(), 62);
        assert_eq!(notes.iter().filter(|n| n.tied).count(), 20);
        for pair in notes.windows(2) {
            assert!(pair[0].at < pair[1].at);
            assert_eq!(pair[0].end > pair[1].at, pair[1].tied);
        }
        assert!(notes.last().unwrap().end < N);
    }
}
