//! VOLTA 16. Sixteen authored bars of acid techno at 160 BPM.
//! Synthesize in playback order per instrument, recording the same onsets
//! used by the oscillators. Each bus is printed separately before mastering.

use super::dsp::*;
use serde_json::{json, Value};
use std::f64::consts::{PI, TAU};

const STEP: usize = 4_500;
const BAR: usize = STEP * 16;
const REST: &str = "................";
const FOUR: &str = "X...X...X...X...";
const BACK: &str = "....x.......x...";
const OFF: &str = "..X...X...X...X.";
const KICK: [&str; 16] = [
    FOUR, FOUR, FOUR, "X...X...X...X..x",
    FOUR, "X...X...X..x....", "X...............", REST,
    FOUR, FOUR, FOUR, "X...X...X..x.X..",
    FOUR, "X...X...X...X..x", "X...X..xX.x.X...", "X...............",
];
const CLAP: [&str; 16] = [
    REST, REST, REST, "............x...",
    BACK, "....x.......X...", REST, "x.x.x.x.x.x.XX..",
    REST, REST, "............x...", BACK,
    "....x.......X...", "....x.......X...", "....X.......X.xx", "X...............",
];
const HAT: [&str; 16] = [
    REST, REST, REST, "..x...x...x...x.",
    OFF, "..X...X...X.....", REST, REST,
    OFF, OFF, OFF, "..X...X...X..xx.",
    ".xX...X..xX...X.", "..X..xX...X..xX.", ".xX..xX...X.x.xx", "X...............",
];

// Semitones above G2. '+' accents a note, '~' ties the filter and gate
// through the next pitch change.
const MOTIFS: [(&str, &str); 10] = [
    ("A", "0 0 +0 0 0 0 0 +0 0 0 +0 0 0 0 0 +0"),
    ("B", "0 0 +0 0 0 0 0 +0 0 0 +0 0 0 0 +3~ 0"),
    ("C", "0 0 +0 0 0 0 0 +0 0 0 +0 0 +12~ 10 0 +0"),
    ("D", "0 0 +0 0 0 0 0 +0 0 0 +0 0 0 +3~ 0 ."),
    ("E", "0 . +0 . . . . +0 . . +0 . . . . +0"),
    ("F", "0 0 +0 0 0 0 0 +0 0 0 +0~ 12 . . . ."),
    ("G", "+12~ 15 . 12 7~ 10 . 0 +7 . +12~ 19~ 24 . . ."),
    ("I", "0 0 +12~ 10 0 0 0 +3~ 7 0 +0 0 0 +12~ 15 7"),
    ("J", "0 0 +12~ 10 0 0 +0 3~ 7 +10 0 +12 . . . ."),
    ("Z", "+12~ 0 . . . . . . . . . . . . . ."),
];
const ORDER: [&str; 16] = [
    "A", "A", "A", "B", "C", "F", "E", "G", "A", "A", "A", "D", "I", "I", "J", "Z",
];
const SHAPE: &[(f64, f64)] = &[
    (0., 0.27), (0.24, 0.25), (1.2, 0.27), (1.8, 0.29), (2.84, 0.26),
    (3., 0.31), (4.1, 0.28), (4.5, 0.30), (5.4, 0.31), (5.92, 0.37),
    (6., 0.32), (7.13, 0.37), (7.5, 0.36), (8.33, 0.46), (8.9, 0.27),
    (9., 0.24), (10.1, 0.23), (10.9, 0.4), (11.74, 0.94), (11.81, 0.22),
    (12., 0.35), (13.1, 0.32), (13.45, 0.34), (14.6, 0.32), (14.97, 0.36),
    (15.3, 0.33), (16.5, 0.35), (17.65, 0.53), (17.94, 0.39), (18., 0.72),
    (19.28, 0.6), (19.78, 0.83), (20.82, 0.57), (21., 0.79), (22.05, 0.89),
    (22.43, 0.43), (22.5, 0.81), (22.94, 0.2), (24., 0.),
];
const CUES: [(&str, f64); 12] = [
    ("opening", 0.), ("acid", 3.), ("response", 6.), ("break", 9.),
    ("snareRise", 10.5), ("intake", 11.8125), ("drop", 12.), ("answer", 15.),
    ("highSlides", 18.), ("lastFill", 21.), ("button", 22.5), ("tail", 23.25),
];

struct Session {
    grid: super::Grid,
    rng: Rng,
    tone: f64,
    drive: f64,
    kicks: Vec<(usize, f64)>,
    bars: Vec<Value>,
    events: Vec<Value>,
}

fn rounded(x: f64, scale: f64) -> f64 {
    (x * scale).round_ties_even() / scale
}

impl Session {
    fn event(&mut self, kind: &str, at: usize, mut data: Value) {
        // Preserve the intended grid slot when an offbeat lands a few samples early.
        let slot = (at + STEP / 2) / STEP;
        data["type"] = json!(kind);
        data["sample"] = json!(at);
        data["bar"] = json!(slot / 16 + 1);
        data["step"] = json!(slot % 16);
        data["seconds"] = json!(rounded(at as f64 / SR, 1e6));
        data["frame30"] = json!(rounded(at as f64 / 1600., 1e5));
        self.events.push(data);
    }

    fn pattern(mut self) -> Value {
        let mut milestones = Vec::new();
        for (name, seconds) in CUES {
            let at = samples(seconds);
            self.event("cue", at, json!({"name": name}));
            milestones.push(json!({
                "name": name, "beat": at as f64 / (4 * STEP) as f64,
                "seconds": seconds, "frame30": seconds * 30., "sample": at
            }));
        }
        self.events.sort_by_key(|e| e["sample"].as_u64());
        let keys: Vec<_> = self.kicks.iter().map(|k| k.0).collect();
        let motifs: serde_json::Map<String, Value> = MOTIFS.iter()
            .map(|&(key, notes)| (key.to_owned(), json!(notes))).collect();
        json!({
            "signature": [4, 4], "fps": 30, "seconds": N as f64 / SR,
            "durationFrames": N / 1600, "beats": N / (4 * STEP),
            "samplesPerSixteenth": STEP, "key": "G minor with Ab passing tone",
            "source": "Original synthesized voices only",
            "kickSamples": keys, "motifs": motifs, "filterShape": SHAPE,
            "bars": self.bars, "milestones": milestones, "events": self.events,
        })
    }
}

fn seconds(i: usize) -> f64 {
    i as f64 / SR
}

fn decay(t: f64, tau: f64) -> f64 {
    (-t / tau).exp()
}

fn pan(pos: f64) -> Pair {
    [(1. - pos).sqrt(), (1. + pos).sqrt()]
}

fn noise(rng: &mut Rng, n: usize) -> Vec<f64> {
    (0..n).map(|_| rng.noise()).collect()
}

fn band_noise(rng: &mut Rng, n: usize, lo: f64, hi: f64) -> Vec<f64> {
    let mut x = noise(rng, n);
    band(&mut x, lo, hi, 2);
    x
}

fn channels(x: &mut [Pair], mut process: impl FnMut(&mut [f64], usize)) {
    let mut mono = vec![0.; x.len()];
    for side in 0..2 {
        for (sample, frame) in mono.iter_mut().zip(x.iter()) {
            *sample = frame[side];
        }
        process(&mut mono, side);
        for (frame, sample) in x.iter_mut().zip(&mono) {
            frame[side] = *sample;
        }
    }
}

fn kick(rng: &mut Rng, strong: bool, v: f64, saturation: f64) -> Vec<f64> {
    let n = samples(0.38);
    let crash = band_noise(rng, n, 3150., 12300.);
    let knock = band_noise(rng, n, 590., 3190.);
    let tone = if strong { 1. } else { 0. };
    let root = hz(31.);
    let mut x = Vec::with_capacity(n);
    let mut rough = Vec::with_capacity(n);
    for i in 0..n {
        let t = seconds(i);
        let phi = TAU * (root * t + 1.86 * (1. - decay(t, 0.032))
            + 0.91 * (1. - decay(t, 0.006)) + 0.48 * (1. - decay(t, 0.0011)));
        let wave = phi.sin() + 0.218 * (2. * phi + 0.45).sin() + 0.084 * (3. * phi - 0.82).sin();
        let body = wave * (1. - decay(t, 0.00034)) * decay(t, 0.116);
        let throat = drive(body, (1.65 + tone * 0.42) * saturation);
        rough.push(drive(wave * decay(t, 0.125), 5.6 * saturation));
        let snap = 0.19 * (4.03 * phi).sin() * decay(t, 0.013)
            + 0.13 * (7.01 * phi).sin() * decay(t, 0.007);
        let knock_phase = TAU * (158. * t + 0.46 * (1. - decay(t, 0.007)));
        x.push(0.47 * throat + 0.54 * body + 0.63 * crash[i] * decay(t, 0.0026)
            + 0.39 * knock[i] * decay(t, 0.011) + snap + 0.28 * knock_phase.sin() * decay(t, 0.029));
    }
    band(&mut rough, 98., 2300., 2);
    for (i, sample) in x.iter_mut().enumerate() {
        let grit = drive(rough[i], 1.35 * saturation) * decay(seconds(i), 0.185);
        *sample = ((*sample + (0.169 + 0.041 * tone) * grit) * 1.37).tanh();
    }
    high(&mut x, 24., 2);
    for (i, sample) in x.iter_mut().enumerate() {
        let t = seconds(i);
        *sample *= 0.71 + 0.31 * decay(t, 0.067);
        if v < 0.9 {
            *sample *= decay(t, 0.072);
        }
    }
    fade(&mut x, 0.00018, 0.077);
    x
}

fn hat(rng: &mut Rng, open: bool, ride: bool) -> Vec<f64> {
    let len = if ride { 0.71 } else if open { 0.23 } else { rng.uniform(0.026, 0.075) };
    let n = samples(len);
    let mut metal = vec![0.; n];
    for partial in [338., 471., 667., 724., 861., 1024., 1707., 2140., 2906., 3450.] {
        let pitch = TAU * partial * rng.uniform(0.971, 1.035);
        let phase = rng.uniform(0., 6.);
        for (i, sample) in metal.iter_mut().enumerate() {
            let w = seconds(i) * pitch;
            *sample += (5. * (w + phase + 0.45 * (3.2 * w).sin()).sin()).tanh();
        }
    }
    let mut air = noise(rng, n);
    high(&mut air, 6100., 3);
    if ride {
        let mut bell = vec![0.; n];
        for f in [987., 1869., 2312., 3221., 3993., 4672., 5833., 6164., 7875., 8045., 10116., 11220.] {
            let freq = TAU * f * rng.uniform(0.998, 1.002);
            let start = rng.uniform(0., TAU);
            let time = rng.uniform(0.11, 0.35);
            for (i, sample) in bell.iter_mut().enumerate() {
                let t = seconds(i);
                *sample += (freq * t + start).sin() * decay(t, time);
            }
        }
        for i in 0..n {
            bell[i] = 0.15 * bell[i] + decay(seconds(i), 0.25) * (0.23 * metal[i] + 0.63 * air[i]);
        }
        band(&mut bell, 2100., 14300., 2);
        fade(&mut bell, 0.0014, 0.086);
        return bell;
    }
    for sample in &mut metal {
        *sample *= 0.24;
    }
    high(&mut metal, 5360., 4);
    for i in 0..n {
        let t = seconds(i);
        let env = 0.37 * decay(t, 0.006) + 0.68 * decay(t, if open { 0.068 } else { 0.022 });
        air[i] = (1.01 * air[i] + 0.98 * metal[i]) * env;
    }
    low(&mut air, 15100., 2);
    fade(&mut air, 0.00046, if open { 0.018 } else { 0.007 });
    air
}

fn rim(rng: &mut Rng, step: usize) -> Vec<f64> {
    let f = [705., 792., 625., 879.][(step / 3) % 4];
    let mut x = noise(rng, samples(0.117));
    for (i, sample) in x.iter_mut().enumerate() {
        let t = seconds(i);
        let body = (TAU * (f * t + 0.21 * (1. - decay(t, 0.003)))).sin()
            + 0.4 * (TAU * f * 1.527 * t).sin();
        *sample = (body + 0.56 * *sample) * decay(t, 0.021);
    }
    fade(&mut x, 0.0003, 0.006);
    high(&mut x, 350., 2);
    x
}

impl Session {
    fn percussion(&mut self) -> (Vec<Pair>, Vec<Pair>, Vec<Pair>) {
        let mut kicks = vec![[0.; 2]; N];
        let mut claps = vec![[0.; 2]; N];
        let mut hats = vec![[0.; 2]; N];
        for b in 0..16 {
            let strong = b >= 8;
            for step in 0..16 {
                let at = b * BAR + step * STEP;
                let k = self.grid.hit(16 * b + step, 0, KICK[b].as_bytes()[step]);
                let c = self.grid.hit(16 * b + step, 1, CLAP[b].as_bytes()[step]);
                let h = self.grid.hit(16 * b + step, 2, HAT[b].as_bytes()[step]);
                if k != b'.' {
                    let v = if k == b'x' { 0.58 } else if b == 6 { 0.83 } else { 1. };
                    self.kicks.push((at, v));
                    let hit = kick(&mut self.rng, strong, v, self.drive);
                    let gain = v * if strong { 0.84 } else { 0.812 };
                    add(&mut kicks, at as isize, &hit, gain, 0.);
                    self.event("kick", at, json!({"velocity": v}));
                }
                if c != b'.' {
                    let roll = b == 7 || matches!(step, 7 | 14 | 15);
                    let mut v = self.rng.uniform(0.93, 1.03) * if c == b'X' { 0.157 } else { 0.11 };
                    if b == 7 {
                        let scale = if c == CLAP[b].as_bytes()[step] { 1. } else if c == b'X' { 1.28 } else { 0.75 };
                        v = (0.065 + step as f64 * 0.009) * scale;
                    }
                    let a = at + self.rng.uniform(10., 125.).round() as usize;
                    let hit = clap(&mut self.rng, v, roll);
                    add(&mut claps, a as isize, &hit, v, self.rng.uniform(-0.11, 0.11));
                    let kind = if roll { "snare" } else { "clap" };
                    self.event(kind, a, json!({"velocity": rounded(v, 1e3)}));
                    if b == 7 && step >= 8 {
                        let after = a + if matches!(step, 8 | 10) { STEP } else { STEP / 2 };
                        let echo = clap(&mut self.rng, v, true);
                        add(&mut claps, after as isize, &echo, 0.8 * v, self.rng.uniform(-0.32, 0.32));
                        self.event("snareEcho", after, json!({"velocity": rounded(0.8 * v, 1e3)}));
                    }
                }
                if h != b'.' {
                    let open = h == b'X';
                    let a = (at as f64 + self.rng.uniform(-22., 130.).round()) as usize
                        + 186 * (step % 2);
                    let v = if open { self.rng.uniform(0.158, 0.172) } else { self.rng.uniform(0.038, 0.081) }
                        * if strong { 1.08 } else { 0.96 };
                    let hit = hat(&mut self.rng, open, false);
                    add(&mut hats, a as isize, &hit, v, if open { -0.15 } else { 0.38 });
                    self.event("hat", a, json!({"open": open, "velocity": rounded(v, 1e3)}));
                }
                if matches!(b, 12 | 13) && matches!(step, 3 | 6 | 9 | 15) {
                    let hit = rim(&mut self.rng, step);
                    let a = at + self.rng.uniform(100., 300.).round() as usize;
                    let v = self.rng.uniform(0.026, 0.049);
                    let pos = if matches!(step, 3 | 9) { 0.32 } else { -0.34 };
                    add(&mut claps, a as isize, &hit, v, pos);
                    self.event("rim", a, json!({"velocity": rounded(v, 1e3)}));
                }
            }
        }

        // Preserve the unsaturated kick bus for the sub return. Reuse the
        // clap bus as the drum sum once the early reflections have been sent.
        channels(&mut kicks, |x, _| high(x, 21., 2));
        let mut wet = room(&claps, 0.58, 0.007, 510., 9200., &mut self.rng);
        for p in &mut wet {
            p[0] *= 0.37;
            p[1] *= 0.37;
        }
        mix(&mut wet, 0, &room(&hats, 0.62, 0.013, 1200., 13500., &mut self.rng), 0.24);
        for i in 0..N {
            for side in 0..2 {
                let dry = kicks[i][side] + claps[i][side] + hats[i][side];
                claps[i][side] = 0.955 * (1.25 * dry).tanh();
            }
        }
        drop(hats);
        mix(&mut wet, 0, &room(&kicks, 0.45, 0.009, 215., 4700., &mut self.rng), 0.12);
        (claps, kicks, wet)
    }

    fn rolling(&mut self, kick_bus: Vec<Pair>) -> Vec<Pair> {
        let mut bus = vec![0.; N];
        for (b, row) in KICK.iter().enumerate().take(15) {
            if matches!(b, 6 | 7) {
                continue;
            }
            for (step, k) in row.bytes().enumerate() {
                let k = self.grid.hit(b * 16 + step, 0, k);
                if step % 4 == 0 || k != b'.' || (b == 5 && step >= 11)
                    || (b == 14 && step >= 13) || (step == 15 && matches!(b, 3 | 11))
                {
                    continue;
                }
                let at = b * BAR + step * STEP + if step % 2 == 1 { 132 } else { 18 };
                let midi = match (b, step) {
                    (13 | 14, 11) => 34,
                    (4 | 14, 7) => 32,
                    (4 | 12, 3) => 43,
                    (11, 7) => 38,
                    _ => 31,
                };
                let f = hz(midi as f64);
                let mut note = vec![0.; samples(0.113)];
                for (i, sample) in note.iter_mut().enumerate() {
                    let t = seconds(i);
                    let phase = TAU * (f * t + 0.061 * (1. - decay(t, 0.008)));
                    let sub = phase.sin() + 0.334 * (phase * 2. + 0.23).sin() + 0.078 * (phase * 3.).sin();
                    let grit = (phase * 2.002 + 0.85 * phase.sin()).sin() * decay(t, 0.092);
                    let bite = (3.2 * ((2. * phase).sin() + 0.28 * (4. * phase).sin())).tanh();
                    let env = (t / 0.003).min(1.) * decay(t, 0.13) * ((0.095 - t) / 0.018).clamp(0., 1.);
                    *sample = (drive(sub, 1.15 * self.drive) + 0.15 * grit + 0.094 * bite) * env;
                }
                fade(&mut note, 0.001, 0.012);
                let level = match step % 4 { 2 => 0.342, 3 => 0.33, _ => 0.219 };
                let v = level * self.rng.uniform(0.96, 1.06) * if b < 8 { 0.87 } else { 1. };
                for (dst, sample) in bus[at..].iter_mut().zip(note) {
                    *dst += v * sample;
                }
                self.event("bass", at, json!({"midi": midi, "velocity": rounded(v, 1e3)}));
            }
        }

        let mut rumble = room(&kick_bus, 0.51, 0.008, 74., 321., &mut self.rng);
        drop(kick_bus);
        let mut mono: Vec<_> = rumble.iter()
            .map(|p| drive((p[0] + p[1]) * 0.5, 5. * self.drive)).collect();
        band(&mut mono, 55., 283., 2);
        for (sample, sub) in bus.iter_mut().zip(mono) {
            *sample += 0.091 * sub;
        }
        low(&mut bus, 602., 2);
        high(&mut bus, 31., 2);
        let pump = duck(&self.kicks, 0.017, 0.041, 0.046, 0.99);
        for i in 0..N {
            rumble[i] = [bus[i] * pump[i]; 2];
        }
        rumble
    }
}

struct Note {
    at: usize,
    until: usize,
    pitch: f64,
    hot: bool,
    tied: bool,
}

impl Session {
    fn sequence(&mut self) -> Vec<Note> {
        let mut tied = false;
        let mut notes = Vec::with_capacity(256);
        for (b, key) in ORDER.into_iter().enumerate() {
            let (_, motif) = MOTIFS.iter().find(|m| m.0 == key).expect("known VOLTA motif");
            let mut mask = String::with_capacity(16);
            for (step, token) in motif.split_whitespace().enumerate() {
                let velocity = self.grid.note(16 * b + step, token);
                if velocity == b'.' {
                    mask.push('.');
                    tied = false;
                    continue;
                }
                let slide = token.ends_with('~');
                let hot = velocity == b'X';
                let token = if token == "." { "0" } else { token };
                let midi = 43 + token.trim_end_matches('~').parse::<i32>().expect("semitone offset");
                let grid = b * BAR + step * STEP + 69 * (step % 2);
                let jitter = if step == 0 { 0 } else { self.rng.uniform(-24., 30.) as isize };
                let at = (grid as isize + jitter) as usize;
                let length = if slide {
                    STEP + 320
                } else {
                    let gate = if hot { 0.794 } else { self.rng.uniform(0.57, 0.74) };
                    (STEP as f64 * gate).round_ties_even() as usize
                };
                notes.push(Note { at, until: at + length, pitch: midi as f64, hot, tied });
                mask.push(if hot { 'X' } else { 'x' });
                self.event("acid", at, json!({
                    "midi": midi, "accent": hot, "slideIn": tied, "slideOut": slide,
                    "gateSamples": length
                }));
                tied = slide;
            }
            self.bars.push(json!({
                "bar": b + 1, "startSample": b * BAR, "startFrame": b * 45,
                "motif": key, "kick": self.grid.row(b, 0, KICK[b]),
                "clap": self.grid.row(b, 1, CLAP[b]), "hat": self.grid.row(b, 2, HAT[b]),
                "bell": mask, "acid": mask
            }));
        }
        notes
    }

    fn acid(&mut self) -> Vec<Pair> {
        const DIM: &[(f64, f64)] = &[
            (0., 0.93), (1., 0.96), (3., 1.), (7., 0.98), (9., 1.01),
            (11.7, 1.12), (12., 1.04), (17.8, 1.05), (22.49, 1.06), (23., 0.77),
        ];
        const SEND: &[(f64, f64)] = &[
            (0., 0.41), (8., 0.62), (9., 1.21), (11.8, 1.),
            (12., 0.46), (17., 0.49), (18., 0.77), (22., 1.02),
        ];
        let notes = self.sequence();
        let mut y = ladder(&notes, self.tone, self.drive);
        high(&mut y, 65., 2);
        let mut wide = y.clone();
        high(&mut wide, 560., 2);
        for sample in &mut wide {
            *sample = drive(*sample, 3.15 * self.drive);
        }
        band(&mut wide, 580., 7000., 2);
        for (sample, sheen) in y.iter_mut().zip(&wide) {
            *sample = 0.91 * drive(*sample, 1.24 * self.drive) + 0.138 * sheen;
        }
        low(&mut y, 8900., 2);
        high(&mut y, 89., 2);
        for (i, sample) in y.iter_mut().enumerate() {
            *sample *= interp(DIM, seconds(i));
        }
        wide.copy_from_slice(&y);
        band(&mut wide, 690., 4400., 2);
        let p = pan(0.04);
        let mut bus: Vec<Pair> = y.into_iter().enumerate().map(|(i, v)| [
            v * p[0] + 0.081 * wide[(i + N - 520) % N],
            v * p[1] - 0.081 * wide[(i + N - 697) % N],
        ]).collect();
        drop(wide);

        let mut wet = echo(&bus, 3. * STEP as f64, 0.54, 6, 470., 6100.);
        for frame in &mut wet {
            frame[0] *= 0.19;
            frame[1] *= 0.19;
        }
        mix(&mut wet, 0, &room(&bus, 1.21, 0.021, 740., 7540., &mut self.rng), 0.16);
        let pump = duck(&self.kicks, 0.009, 0.015, 0.034, 0.42);
        for i in 0..N {
            let send = interp(SEND, seconds(i));
            for side in 0..2 {
                bus[i][side] = (bus[i][side] + send * wet[i][side]) * pump[i] * 0.341;
            }
        }
        bus
    }
}

// Control changes are evaluated on the session clock. Run the nonlinear
// feedback loop at 192 kHz and low-pass it before returning to 48 kHz.
fn ladder(notes: &[Note], tone: f64, saturation: f64) -> Vec<f64> {
    const PULSE: &[(f64, f64)] = &[
        (0., 0.03), (6., 0.27), (9., 0.06), (14., 0.12),
        (18., 0.41), (20., 0.08), (22., 0.32),
    ];
    let mut oversampled = Vec::with_capacity(N * 4);
    let mut poles = [0.; 4];
    let (mut phase, mut env, mut amp, mut emph) = (0., 0.0_f64, 0., 0.);
    let (mut pitch, mut target) = (43., 43.);
    let (mut next, mut gate_until) = (0_usize, 0_usize);
    for i in 0..N {
        if next < notes.len() && notes[next].at == i {
            let hit = &notes[next];
            target = hit.pitch;
            if !hit.tied {
                pitch = target;
                env = 1.;
            } else if hit.hot {
                env = env.max(0.76);
            }
            if hit.hot {
                emph = 1.;
            }
            gate_until = gate_until.max(hit.until);
            next += 1;
        }
        let t = seconds(i);
        env *= 0.99959 - 0.000071 * emph + 0.000016 * (1.7 * t).cos();
        emph *= 0.99943;
        amp += if i < gate_until { (1. - amp) * 0.014 } else { -amp * 0.005 };
        pitch += (target - pitch) * 0.00128;
        let drift = 0.033 * (31. * t).sin() + 0.011 * (8.7 * t).sin();
        let f = hz(pitch + drift);
        let ctrl = interp(SHAPE, t);
        let sweep = env * (97. + 2120. * ctrl.powf(1.95)) * (1. + emph * 1.98);
        let cutoff = tone * (170. + f * 0.37 + 350. * ctrl * ctrl + sweep + 114. * emph);
        let cut = (PI * cutoff.min(6100.) / (4. * SR)).tan();
        let g = cut / (1. + cut);
        let res = 3.57 + 0.092 * (2.55 * t).sin() - 0.074 * emph;
        let divisor = 1. + res * g.powi(4);
        let sw = interp(PULSE, t);
        for _ in 0..4 {
            phase += f / (4. * SR);
            if phase >= 1. {
                phase -= 1.;
            }
            let saw = 2. * phase - 1.;
            let pulse = if phase > 0.57 { 0.95 } else { -0.71 };
            let x = saw * (1. - sw) + sw * pulse;
            let [a, b, c, d] = poles;
            let feedback = (1. - g) * (d + g * (c + g * (b + g * a)));
            let mut stage = ((1.36 * saturation * x - res * feedback) / divisor).tanh();
            let mut third = 0.;
            for (p, state) in poles.iter_mut().enumerate() {
                let v = g * (stage - *state);
                stage = *state + v;
                *state = stage + v;
                if p == 2 {
                    third = stage;
                }
            }
            let y = (stage + 0.42 * third) * amp * (0.73 + 0.66 * emph + 0.14 * env);
            oversampled.push((2.17 * y).tanh());
        }
    }
    downsample4(&oversampled)
}

fn ramp(phase: f64, width: f64) -> f64 {
    let x = phase.rem_euclid(1.);
    if x < width {
        2. * x / width - 1.
    } else {
        1. - 2. * (x - width) / (1. - width)
    }
}

fn stab(rng: &mut Rng, pitches: [i32; 4], stretch: f64, saturation: f64) -> Vec<Pair> {
    let n = samples(0.68 * stretch);
    let mut voices = vec![[0.; 2]; n];
    for (j, midi) in pitches.into_iter().enumerate() {
        let root = hz(midi as f64);
        let volume = if j == 0 { 1.24 } else { 1. };
        for (k, spread) in [-13., -6., -2., 2., 7., 14.].into_iter().enumerate() {
            let f = root * ((spread + rng.uniform(-1., 1.)) / 1200.).exp2();
            let wobble = TAU * rng.uniform(2., 6.);
            let start = rng.uniform(0., 1.);
            let pos = 0.12 + 0.13 * k as f64;
            let p = pan(if k % 2 == 0 { pos } else { -pos });
            for (i, frame) in voices.iter_mut().enumerate() {
                let t = seconds(i);
                let phase = f * t + f * 0.0011 * (1. - decay(t, 0.016))
                    + 0.00045 * f * (wobble * t).sin() + start;
                let signal = volume * (ramp(phase, 0.955) - 0.43 * ramp(phase * 1.001, 0.12));
                frame[0] += p[0] * signal;
                frame[1] += p[1] * signal;
            }
        }
    }
    let energy: f64 = voices.iter().map(|p| p[0] * p[0] + p[1] * p[1]).sum();
    let rms = (energy / (2 * n) as f64).sqrt();
    channels(&mut voices, |x, side| {
        for sample in x.iter_mut() {
            *sample /= rms;
        }
        let mut vowels = vec![0.; n];
        let mut partial = vec![0.; n];
        for (lo, hi, gain) in [(625., 1010., 1.), (1550., 2010., 0.62), (2850., 3570., 0.31)] {
            partial.copy_from_slice(x);
            band(&mut partial, lo, hi, 2);
            for (v, p) in vowels.iter_mut().zip(&partial) {
                *v += gain * p;
            }
        }
        partial.copy_from_slice(x);
        low(&mut partial, 5310., 2);
        low(x, 1270., 2);
        let f = [1051., 1043.][side];
        for i in 0..n {
            let t = seconds(i);
            let chime = (TAU * f * t).sin() * decay(t, 0.104);
            let env = (1. - decay(t, 0.0054)) * decay(t, 0.092 * stretch)
                * (1. - 0.19 * (TAU * t * 10.67).sin());
            let bright = partial[i] * decay(t, 0.098 * stretch);
            let y = (0.53 * x[i] + 0.31 * bright + 0.55 * vowels[i] + 0.29 * chime) * env;
            x[i] = drive(y, 1.8 * saturation);
        }
        fade(x, 0.002, 0.01);
        high(x, 208., 2);
    });
    voices
}

impl Session {
    fn rave(&mut self) -> Vec<Pair> {
        const G: [i32; 4] = [55, 62, 67, 70];
        const F: [i32; 4] = [53, 60, 65, 69];
        const AB: [i32; 4] = [56, 63, 68, 72];
        const D: [i32; 4] = [50, 57, 62, 65];
        let mut bus = vec![[0.; 2]; N];
        for (b, step, chord, v, stretch) in [
            (4, 0, G, 0.56, 1.44), (5, 4, AB, 0.54, 1.14), (5, 10, F, 0.41, 0.66),
            (6, 0, G, 0.90, 2.52), (7, 2, F, 0.49, 1.10), (8, 0, G, 0.54, 1.14),
            (12, 0, G, 0.93, 1.41), (12, 6, G, 0.73, 0.68), (12, 12, F, 0.76, 1.10),
            (13, 3, G, 0.54, 0.64), (13, 10, AB, 0.74, 0.77), (13, 14, F, 0.62, 1.10),
            (14, 6, G, 0.81, 1.), (14, 10, G, 0.74, 0.72), (14, 12, D, 0.62, 0.94),
            (15, 0, G, 1.03, 1.86),
        ] {
            let at = b * BAR + step * STEP;
            let hit = stab(&mut self.rng, chord, stretch, self.drive);
            mix(&mut bus, at as isize, &hit, v);
            self.event("stab", at, json!({"midi": chord, "velocity": v, "stretch": stretch}));
        }
        channels(&mut bus, |x, _| band(x, 179., 9000., 2));
        let wet = room(&bus, 1.65, 0.018, 510., 9600., &mut self.rng);
        let delay = echo(&bus, 3. * STEP as f64, 0.44, 5, 670., 6120.);
        let pump = duck(&self.kicks, 0.007, 0.013, 0.046, 0.33);
        for i in 0..N {
            for side in 0..2 {
                bus[i][side] += 0.38 * wet[i][side] + 0.25 * delay[i][side];
                bus[i][side] *= 0.157 * pump[i];
            }
        }
        bus
    }

    fn atmosphere(&mut self, mut reflections: Vec<Pair>) -> Vec<Pair> {
        let mut fx = vec![[0.; 2]; N];
        for (at, v) in [(6., 0.38), (9., 0.55), (12., 0.75), (18., 0.57), (22.5, 0.68)] {
            let n = samples(1.62);
            let wash = band_noise(&mut self.rng, n, 2250., 14100.);
            let spray = band_noise(&mut self.rng, n, 1160., 11100.);
            let impact = band_noise(&mut self.rng, n, 350., 2680.);
            let mut splash = Vec::with_capacity(n);
            for i in 0..n {
                let t = seconds(i);
                let hit = 0.145 * impact[i] * decay(t, 0.19);
                splash.push([
                    0.072 * wash[i] * decay(t, 0.43) + hit,
                    0.072 * spray[i] * decay(t, 0.353) + hit,
                ]);
            }
            add(&mut splash, 0, &hat(&mut self.rng, true, true), 0.126, 0.);
            fade_pair(&mut splash, 0.002, 0.023);
            mix(&mut fx, samples(at) as isize, &splash, v);
            self.event("impact", samples(at), json!({"velocity": v}));
        }

        for (at, duration, v) in [
            (6., 0.44, 0.37), (9., 0.79, 0.59), (11.79, 2.54, 0.87),
            (18., 1.20, 0.42), (22.5, 1.31, 0.69),
        ] {
            let n = samples(duration);
            let riser = band_noise(&mut self.rng, n, 830., 6800.);
            let spray = band_noise(&mut self.rng, n, 1320., 12860.);
            let mut swell = Vec::with_capacity(n);
            let p = pan(-0.18);
            let f = hz(52.);
            let mut sum = 0.;
            for i in 0..n {
                let u = (seconds(i) / duration).powi(2);
                sum += f * (1. + u * 2.9);
                let phase = TAU * sum / SR;
                let whine = (phase + 0.24 * (2.07 * phase).sin()).sin() + 0.62 * (phase * 1.004).sin();
                let pulse = 0.65 + 0.35 * (TAU * i as f64 / STEP as f64).sin();
                let tone = 0.046 * whine * pulse;
                swell.push([
                    (tone * p[0] + riser[i] * 0.104) * u,
                    (tone * p[1] + spray[i] * 0.104) * u,
                ]);
            }
            fade_pair(&mut swell, 0.012, 0.013);
            mix(&mut fx, samples(at) as isize - n as isize, &swell, v);
            self.event("riserEnd", samples(at), json!({"durationSamples": n, "velocity": v}));
        }

        let mut fall = vec![0.; samples(1.26)];
        let f = hz(31.);
        for (i, sample) in fall.iter_mut().enumerate() {
            let t = seconds(i);
            let phase = TAU * (f * t + 4.8 * (1. - decay(t, 0.094)));
            *sample = (2.4 * phase.sin()).tanh() * decay(t, 0.38);
        }
        fade(&mut fall, 0.072, 0.062);
        for (at, level) in [(0., 0.043), (9., 0.14), (12., 0.043), (22.5, 0.14)] {
            add(&mut fx, samples(at) as isize, &fall, level, 0.);
        }

        // Metallic overtones spread across the stereo field during the break.
        let mut ring = vec![0.; samples(2.75)];
        for (j, key) in [50., 55., 62., 67., 70., 74.].into_iter().enumerate() {
            let f = hz(key);
            for (i, sample) in ring.iter_mut().enumerate() {
                let t = seconds(i);
                let phase = TAU * (f * t + 0.008 * f * (TAU * t * 0.45 + j as f64).sin());
                *sample = 0.031 * (phase + 0.95 * (phase * 2.001).sin()).sin();
            }
            fade(&mut ring, 0.17, 0.89);
            add(&mut fx, samples(9.) as isize, &ring, 1., if j % 2 == 0 { 0.61 } else { -0.61 });
        }
        let wet = room(&fx, 1.24, 0.023, 470., 8200., &mut self.rng);
        mix(&mut fx, 0, &wet, 0.37);
        drop(wet);
        channels(&mut fx, |x, _| high(x, 26., 2));
        mix(&mut reflections, 0, &fx, 1.);
        reflections
    }
}

// Apply the same intake and tail to all five buses before conversion.
// Never sum or limit the stems here. Studio owns playback and mastering.
fn print_stem(mut x: Vec<Pair>) -> Vec<[f32; 2]> {
    const STOP: &[(f64, f64)] = &[
        (0., 1.), (11.763, 1.), (11.828, 0.051), (11.991, 0.051), (12., 1.),
        (23.18, 1.), (23.58, 0.72), (23.82, 0.33), (24., 0.),
    ];
    fade_pair(&mut x, 0.00022, 0.071);
    x.into_iter().enumerate().map(|(i, p)| {
        let level = interp(STOP, seconds(i));
        [(p[0] * level) as f32, (p[1] * level) as f32]
    }).collect()
}

pub(super) fn compose(seed: u64, tone: f64, drive_scale: f64, grid: super::Grid) -> (super::Parts, Value) {
    let mut session = Session {
        grid,
        rng: Rng::new(seed),
        tone: tone.clamp(0.5, 1.6),
        drive: drive_scale.clamp(0.5, 1.6),
        kicks: Vec::new(),
        bars: Vec::with_capacity(16),
        events: Vec::with_capacity(600),
    };
    let (drums, kick_bus, reflections) = session.percussion();
    let drums = print_stem(drums);
    let bass = print_stem(session.rolling(kick_bus));
    let lead = print_stem(session.acid());
    let chords = print_stem(session.rave());
    let fx = print_stem(session.atmosphere(reflections));
    ([drums, bass, chords, lead, fx], session.pattern())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_grid_accents_and_legato_survive_humanization() {
        let mut session = Session {
            grid: Default::default(),
            rng: Rng::new(126160),
            tone: 1.,
            drive: 1.,
            kicks: Vec::new(),
            bars: Vec::new(),
            events: Vec::new(),
        };
        let notes = session.sequence();
        assert_eq!(BAR * session.bars.len(), N);
        assert_eq!(notes.len(), 216);
        assert_eq!(notes.iter().filter(|n| n.hot).count(), 60);
        assert_eq!(notes.iter().filter(|n| n.tied).count(), 17);
        for pair in notes.windows(2) {
            assert!(pair[0].at < pair[1].at);
            assert_eq!(pair[0].until > pair[1].at, pair[1].tied);
        }
        let score = session.pattern();
        assert_eq!(score["bars"][15]["acid"], "Xx..............");
        assert_eq!(score["milestones"][6]["name"], "drop");
        assert_eq!(score["milestones"][6]["sample"], 576000);
        for hit in score["events"].as_array().unwrap().iter().filter(|e| e["type"] == "acid") {
            let b = hit["bar"].as_u64().unwrap() as usize - 1;
            let step = hit["step"].as_u64().unwrap() as usize;
            let mark = score["bars"][b]["acid"].as_str().unwrap().as_bytes()[step];
            assert_eq!(mark, if hit["accent"] == true { b'X' } else { b'x' });
        }
    }
}
