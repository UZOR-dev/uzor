//! Original percussion patches and stereo dynamics for the live rack.
//! Prepare one-shots off the audio thread. The compressor runs in each
//! render block with no allocation, no look-ahead and one linked gain.

use std::f32::consts::{LN_2, PI, TAU};

type Pair = [f32; 2];
const RATE: f32 = 48_000.;
const OS: f32 = 2. * RATE;

fn norm(x: f32) -> f32 {
    if x.is_finite() { x.clamp(0., 1.) } else { 0.5 }
}

/// Semitones, duration multiplier, colour %, drive %, dBFS, ratio,
/// attack ms and release ms. Time controls use logarithmic travel.
pub(super) fn units(k: usize, v: f32) -> f32 {
    let v = norm(v);
    match k {
        0 => 24. * v - 12.,
        1 => (2. * v - 1.).exp2(),
        2 | 3 => 100. * v,
        4 => 40. * (v - 1.),
        5 => (4. * v).exp2(),
        6 => 0.1 * 1000_f32.powf(v),
        7 => 20. * 100_f32.powf(v),
        _ => v,
    }
}

struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as i32) as f32 * (1. / 2_147_483_648.)
    }
}

struct Decay {
    value: f32,
    factor: f32,
}

impl Decay {
    fn new(seconds: f32) -> Self {
        Self { value: 1., factor: (-1. / (OS * seconds)).exp() }
    }

    fn next(&mut self) -> f32 {
        let v = self.value;
        self.value = if v > 1e-25 { v * self.factor } else { 0. };
        v
    }
}

// Phase is in turns, including FM offsets. Fold onto [-pi/2, pi/2]
// before evaluating the polynomial so the error stays under 4e-6.
fn sine(phase: f32) -> f32 {
    let q = phase + 0.25;
    let x = TAU * (0.25 - (q - q.floor() - 0.5).abs());
    let t = -x * x;
    x * (1. + t * (1. / 6. + t * (1. / 120. + t * (1. / 5040. + t / 362880.))))
}

fn advance(phase: &mut f32, step: f32) -> f32 {
    let p = *phase;
    *phase += step;
    if *phase >= 1. { *phase -= 1.; }
    p
}

// Polynomial band-limited step correction at both edges of a pulse.
fn blep(p: f32, dt: f32) -> f32 {
    if p < dt {
        -(p / dt - 1.).powi(2)
    } else if p > 1. - dt {
        ((p - 1.) / dt + 1.).powi(2)
    } else { 0. }
}

fn pulse(phase: &mut f32, dt: f32) -> f32 {
    let p = advance(phase, dt);
    if p < 0.5 { 1. + blep(p, dt) - blep(p + 0.5, dt) }
    else { -1. + blep(p, dt) - blep(p - 0.5, dt) }
}

// Topology-preserving state-variable filter. Band gain is unity at centre.
struct Band {
    a: f32, b: f32, c: f32, k: f32,
    s1: f32, s2: f32,
}

impl Band {
    fn new(freq: f32, q: f32) -> Self {
        let g = (PI * freq / OS).tan();
        let k = 1. / q;
        let a = 1. / (1. + g * (g + k));
        Self { a, b: g * a, c: g * g * a, k, s1: 0., s2: 0. }
    }

    fn filter(&mut self, input: f32) -> (f32, f32) {
        let u = input - self.s2;
        let band = self.a * self.s1 + self.b * u;
        let low = self.s2 + self.b * self.s1 + self.c * u;
        self.s1 = 2. * band - self.s1;
        self.s2 = 2. * low - self.s2;
        (low, self.k * band)
    }
}

fn saturate(x: f32) -> f32 {
    let x = x.clamp(-3., 3.);
    let square = x * x;
    x * (27. + square) / (27. + 9. * square)
}

struct Patch {
    kit: usize,
    pitch: f32,
    time: f32,
    color: f32,
    drive: f32,
    velocity: f32,
}

const KICKS: [(f32, f32, f32); 3] = [(49., 0.190, 1.15), (54., 0.108, 2.0), (46.25, 0.140, 1.4)];
const BELLS: [f32; 3] = [0.098, 0.063, 0.177];

fn length(kit: usize, k: usize, time: f32) -> usize {
    let seconds = match k {
        0 => 5.5 * KICKS[kit].1 * time,
        1 => 0.032 + 0.4 * time,
        2 => 0.19 * time,
        _ => BELLS[kit] * time * 5.2,
    };
    (seconds * RATE).ceil() as usize
}

pub(super) fn tails(kit: usize, params: [f32; 10]) -> [usize; 4] {
    let time = units(1, params[1]);
    std::array::from_fn(|k| length(kit, k, time))
}

impl Patch {
    // All oscillators, nonlinearities and noise bands run at 96 kHz.
    // Symmetric 33-tap Blackman half-band decimator, centre weight 1/2.
    // Skip zero even taps and discard group delay before returning the hit.
    fn render(&self, voice_id: usize, level: f32, mut voice: impl FnMut(usize) -> Pair) -> Vec<Pair> {
        const SIDE: [f32; 8] = [
            0.3132741, -0.09191101, 0.042468064, -0.020170804,
            0.008789361, -0.0032289997, 0.0008539396, -0.00007463903,
        ];
        let frames = length(self.kit, voice_id, self.time);
        let mut out = Vec::with_capacity(frames);
        let mut ring = [[0.; 2]; 32];
        let gain = self.velocity * level;
        for i in 0..2 * frames + 16 {
            ring[i & 31] = if i < 2 * frames {
                voice(i).map(|v| saturate(v * self.drive))
            } else { [0.; 2] };
            if i < 16 || i % 2 != 0 { continue; }
            let center = i - 16;
            let mut y = ring[center & 31].map(|s| 0.5 * s);
            for (j, tap) in SIDE.iter().enumerate() {
                let k = 2 * j + 1;
                let a = ring[(center + 32 - k) & 31];
                let b = ring[(center + k) & 31];
                y[0] += tap * (a[0] + b[0]);
                y[1] += tap * (a[1] + b[1]);
            }
            let t = center / 2;
            let edge = (t as f32 / 9.).min((frames - 1 - t) as f32 / 384.).min(1.);
            let gain = gain * edge * edge * (3. - 2. * edge);
            out.push(y.map(|s| gain * s));
        }
        out
    }

    fn kick(&self, rng: &mut Noise) -> Vec<Pair> {
        let (root, seconds, bend) = KICKS[self.kit];
        let mut body = Decay::new(seconds * self.time);
        let mut pitch = Decay::new([0.021, 0.029, 0.014][self.kit]);
        let mut snap = Decay::new(0.0028);
        let mut punch = Decay::new(0.036);
        let mut grain = Band::new(1200. + 6800. * self.color, 0.92);
        let (mut carrier, mut partial) = (0., 0.14);
        self.render(0, 0.78, |_| {
            let click = snap.next();
            let edge = punch.next();
            let ratio = 1. + bend * pitch.next() + (1.9 + 4.1 * self.color) * click;
            let dt = root * self.pitch * ratio / OS;
            let p = advance(&mut carrier, dt);
            let harmonic = advance(&mut partial, dt * [2., 2.73, 1.618][self.kit]);
            let over = sine(harmonic);
            let core = match self.kit {
                0 => sine(p) + self.color * 0.25 * over * edge,
                1 => saturate(1.7 * sine(p) + 0.56 * edge * sine(3. * p)) + 0.33 * edge * over,
                _ => sine(p + (0.18 + 0.54 * self.color) * edge * over),
            };
            let noise = grain.filter(rng.next()).1;
            let impact = click * ((0.35 + self.color) * noise + 0.22 * sine(6. * p));
            [core * body.next() + impact; 2]
        })
    }

    fn snare(&self, rng: &mut Noise) -> Vec<Pair> {
        let mut shell = Decay::new([0.043, 0.070, 0.083][self.kit] * self.time);
        let mut pitch = Decay::new(0.009);
        let mut tail = Decay::new(0.066 * self.time);
        let mut burst = Decay::new(0.0055);
        let mut crack = Band::new(self.pitch * (870. + 670. * self.color), 2.1);
        let mut wires = Band::new(2400. + 5600. * self.color, 0.87);
        let mut space = Band::new(2950. + 4100. * self.color, 0.94);
        let (mut a, mut b) = (0., 0.12);
        let mut count = 0;
        let mut next = 0;
        self.render(1, 0.54, |i| {
            if self.kit == 0 && count < 4 && i == next {
                burst.value = 1.;
                tail.value = 1.;
                next += ((0.0097 + 0.0012 * rng.next()) * OS) as usize;
                count += 1;
            }
            let air = rng.next();
            let snap = crack.filter(air).1;
            let wide = wires.filter(air).1;
            let side = space.filter(rng.next()).1;
            let head = pitch.next();
            let dt = [172., 193., 221.][self.kit] * self.pitch * (1. + 0.56 * head) / OS;
            let p = advance(&mut a, dt);
            let q = advance(&mut b, dt * [1.73, 1.82, 2.61][self.kit]);
            let (tone, hiss) = match self.kit {
                0 => (0.25 * sine(p), if count == 4 { tail.next() } else { burst.next() }),
                1 => (0.69 * sine(p) + 0.31 * sine(q), tail.next() + 0.72 * burst.next()),
                _ => (0.84 * sine(p + (0.08 + 0.51 * head) * sine(q)), 0.72 * tail.next()),
            };
            let mid = tone * shell.next() + hiss * (2.2 * snap + (0.62 + self.color) * wide);
            let spread = 0.44 * hiss * side;
            [mid + spread, mid - spread]
        })
    }

    fn hat(&self, rng: &mut Noise) -> Vec<Pair> {
        let c = self.color;
        let mut tick = Decay::new(0.0048);
        let mut tail = Decay::new([0.025, 0.035, 0.029][self.kit] * self.time);
        let mut shimmer = Band::new(6700. + 5500. * c, 1.65);
        let mut air = Band::new(7800. + 6200. * c, 1.17);
        let mut width = Band::new(8600. + 5300. * c, 1.5);
        let mut phases: [f32; 6] = std::array::from_fn(|_| 0.5 + 0.49 * rng.next());
        let freq = match self.kit {
            0 => [211., 313., 373., 521., 557., 797.],
            1 => [3067., 3973., 4817., 5940., 6722., 7943.],
            _ => [3150., 1513., 4213., 2136., 5027., 1107.],
        };
        let rates = freq.map(|f| f * self.pitch / OS);
        self.render(2, 0.36, |_| {
            let click = tick.next();
            let mut metal = 0.;
            match self.kit {
                0 => for j in 0..6 { metal += pulse(&mut phases[j], rates[j]); },
                1 => for j in 0..6 { metal += 0.27 * sine(advance(&mut phases[j], rates[j])); },
                _ => for j in [0, 2, 4] {
                    let p = advance(&mut phases[j], rates[j]);
                    let q = advance(&mut phases[j + 1], rates[j + 1]);
                    metal += 0.57 * sine(p + (0.28 + 0.17 * click) * sine(q));
                },
            }
            let tone = shimmer.filter(metal).1;
            let hiss = air.filter(rng.next()).1;
            let side = width.filter(rng.next()).1 * 0.26;
            let env = 0.54 * click + 0.74 * tail.next();
            let mid = [1.32, 0.77, 1.][self.kit] * tone + [0.59, 1.64, 0.74][self.kit] * hiss;
            [env * (mid + side), env * (mid - side)]
        })
    }

    fn bell(&self, rng: &mut Noise) -> Vec<Pair> {
        let seconds = BELLS[self.kit] * self.time;
        let mut ring = Decay::new(seconds);
        let mut edge = Decay::new(0.013);
        let mut index = Decay::new(seconds * 0.46);
        let mut hollow = Band::new((820. + 1250. * self.color) * self.pitch, 1.63);
        let mut air = Band::new(3900., 0.9);
        let mut phases = [0., 0.25, 0.12];
        let base = [542., 694., 523.25][self.kit] * self.pitch / OS;
        self.render(3, 0.46, |_| {
            let impact = edge.next();
            let tint = index.next();
            let c = self.color;
            let (tone, width) = match self.kit {
                0 => {
                    let pair = pulse(&mut phases[0], base) + 0.78 * pulse(&mut phases[1], base * 1.48);
                    let (low, band) = hollow.filter(pair);
                    (0.42 * low + (0.76 + 0.48 * c) * band, 0.)
                }
                1 => {
                    let body = sine(advance(&mut phases[0], base * (1. + 0.22 * impact)));
                    let rim = sine(advance(&mut phases[1], base * 2.71));
                    let ping = sine(advance(&mut phases[2], base * 4.13));
                    (body + tint * (0.47 * rim + 0.62 * c * ping), 0.08 * rim)
                }
                _ => {
                    let p = advance(&mut phases[0], base);
                    let q = advance(&mut phases[1], base * 1.414);
                    let glint = sine(advance(&mut phases[2], base * 3.018));
                    let modulation = (0.08 + (0.21 + 0.52 * c) * tint) * sine(q);
                    (sine(p + modulation) + 0.19 * glint * tint, 0.12 * glint)
                }
            };
            let mid = tone * (0.71 + 0.39 * impact) + impact * air.filter(rng.next()).1 * 0.65;
            let env = ring.next();
            [env * (mid + width), env * (mid - width)]
        })
    }
}

/// Render one 48 kHz stereo voice. Kits: deep electro, hard rave and FM.
/// Rows: kick, clap/snare, hat, bell/rim. Only the first four controls apply.
pub(super) fn hit(kit: usize, voice: usize, accent: bool, seed: u32, params: [f32; 10]) -> Vec<Pair> {
    let patch = Patch {
        kit: kit.min(2),
        pitch: (units(0, params[0]) / 12.).exp2(),
        time: units(1, params[1]),
        color: norm(params[2]),
        drive: (0.78 + 2.14 * norm(params[3]).powi(2)) * if accent { 1.15 } else { 1. },
        velocity: if accent { 1. } else { 0.76 },
    };
    let mut rng = Noise(if seed == 0 { 0xa57d_1903 } else { seed });
    match voice {
        0 => patch.kick(&mut rng),
        1 => patch.snare(&mut rng),
        2 => patch.hat(&mut rng),
        3 => patch.bell(&mut rng),
        _ => Vec::new(),
    }
}

// Separate the binary exponent and evaluate log(m) via the atanh series
// on [0,1/3]. The key is squared amplitude, hence 10*log10(power).
fn key_db(power: f32) -> f32 {
    let bits = power.max(1e-16).to_bits();
    let exponent = (bits >> 23) as i32 - 127;
    let m = f32::from_bits((bits & 0x7f_ffff) | 0x3f80_0000);
    let z = (m - 1.) / (m + 1.);
    let z2 = z * z;
    let log = z * (1. + z2 * (1. / 3. + z2 * (1. / 5. + z2 / 7.)));
    3.010_3 * exponent as f32 + 8.685_89 * log
}

// 10^(-reduction/20), with the polynomial restricted to [-ln(2),0].
fn attenuation(db: f32) -> f32 {
    let octaves = (db / 6.020_6).min(120.);
    let whole = octaves as u32;
    let t = -LN_2 * (octaves - whole as f32);
    let partial = 1. + t * (1. + t * (0.5 + t * (1. / 6. + t * (1. / 24. + t * (1. / 120. + t / 720.)))));
    f32::from_bits((127 - whole) << 23) * partial
}

/// Model 1 rectifies peak amplitude, model 2 integrates stereo energy and
/// models two optical recovery speeds, model 3 uses a short bus RMS key.
/// A clone preserves the envelopes at a block or seek boundary.
#[derive(Clone, Default)]
pub(super) struct Compressor {
    model: usize,
    knobs: [f32; 4],
    threshold: f32,
    slope: f32,
    knee: f32,
    attack: f32,
    release: f32,
    power: f32,
    fast: f32,
    memory: f32,
    db: f32,
}

impl Compressor {
    fn configure(&mut self, model: usize, knobs: [f32; 4]) {
        if self.model != model {
            *self = Self::default();
            self.model = model;
        } else if self.knobs == knobs {
            return;
        }
        self.knobs = knobs;
        self.threshold = units(4, knobs[0]);
        self.slope = 1. - 1. / units(5, knobs[1]);
        self.knee = [0., 1.5, 12., 5.][model];
        let coeff = |ms: f32| 1. - (-1000. / (RATE * ms)).exp();
        self.attack = coeff(units(6, knobs[2]));
        self.release = coeff(units(7, knobs[3]));
    }

    /// Stereo-linked feed-forward gain with no automatic makeup. Bypass
    /// returns the input unchanged and clears any prior envelope.
    pub(super) fn process(&mut self, model: usize, p: [f32; 10], sample: Pair) -> Pair {
        if !(1..=3).contains(&model) {
            if self.model != 0 { *self = Self::default(); }
            return sample;
        }
        self.configure(model, [p[4], p[5], p[6], p[7]]);
        let [l, r] = sample.map(|s| s * s);
        let mean = 0.5 * (l + r);
        self.power = match model {
            // Short peak hold smooths rectifier ripple between waveform peaks.
            1 => l.max(r).max(self.power * 0.9948),
            2 => self.power + 0.00277 * (mean - self.power),
            _ => self.power + 0.01379 * (mean - self.power),
        };
        if !self.power.is_finite() || self.power < 1e-16 { self.power = 0.; }
        let over = key_db(self.power) - self.threshold;
        let half = self.knee * 0.5;
        let target = self.slope * if over <= -half {
            0.
        } else if over < half {
            (over + half).powi(2) / (2. * self.knee)
        } else { over };
        let rate = if target > self.fast { self.attack } else { self.release };
        self.fast += rate * (target - self.fast);
        if self.fast < 1e-7 { self.fast = 0.; }
        self.db = if model == 2 {
            // Light-dependent memory builds over sustained notes. Short
            // transients predominantly follow the front-panel release.
            let k = if self.fast > self.memory { 0.00029 } else { self.release * 0.28 };
            self.memory += k * (self.fast - self.memory);
            if self.memory < 1e-7 { self.memory = 0.; }
            0.68 * self.fast + 0.32 * self.memory
        } else { self.fast };
        let gain = attenuation(self.db);
        [sample[0] * gain, sample[1] * gain]
    }

    /// Current positive gain reduction in dB, after attack and recovery.
    pub(super) fn reduction(&self) -> f32 { self.db }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twelve_voices_are_finite_tapered_and_seeded() {
        let p = [0.5; 10];
        for kit in 0..3 {
            for voice in 0..4 {
                let x = hit(kit, voice, false, 77, p);
                assert_eq!(x.first(), Some(&[0.; 2]));
                assert_eq!(x.last(), Some(&[0.; 2]));
                assert!(x.iter().flatten().all(|v| v.is_finite() && v.abs() < 1.));
                assert!(x.iter().any(|pair| pair[0].abs() > 0.05));
                if voice == 0 { assert!(x.iter().all(|s| s[0] == s[1])); }
            }
        }
        let x = hit(0, 2, false, 123, p);
        assert_eq!(x, hit(0, 2, false, 123, p));
        assert_ne!(x, hit(0, 2, false, 124, p));
        let energy = |x: &[Pair]| x.iter().map(|s| s[0] * s[0]).sum::<f32>();
        assert!(energy(&hit(0, 2, true, 123, p)) > energy(&x));
    }

    #[test]
    fn tuning_and_decay_change_the_sound_at_the_sample_clock() {
        let mut p = [0.5; 10];
        let base = hit(0, 0, false, 1, p);
        p[0] = 1.;
        p[1] = 0.;
        let higher = hit(0, 0, false, 1, p);
        assert_eq!(higher.len(), base.len().div_ceil(2));
        let cycles = |x: &[Pair]| x[7200..21600].windows(2)
            .filter(|w| w[0][0] <= 0. && w[1][0] > 0.).count();
        assert!((14..=15).contains(&cycles(&base)));
        assert!((29..=30).contains(&cycles(&higher)));
    }

    #[test]
    fn dynamics_reach_the_authored_reference_curve_and_recover() {
        let mut p = [0.5; 10];
        p[4] = 0.7; // -12 dBFS, 4:1
        p[7] = 0.;  // 20 ms
        let peak = 10_f32.powf(-4. / 20.);
        for model in 1..=3 {
            let mut c = Compressor::default();
            let x = [peak, -peak];
            for _ in 0..48000 { c.process(model, p, x); }
            let y = c.process(model, p, x);
            assert!((c.reduction() - 6.).abs() < 0.02);
            assert!((20. * y[0].log10() + 10.).abs() < 0.02);
            assert_eq!(y[0], -y[1]);
            let mut restored = c.clone();
            for _ in 0..24000 {
                assert_eq!(c.process(model, p, [0.; 2]), restored.process(model, p, [0.; 2]));
            }
            assert!(c.reduction() < 0.02);
            assert_eq!(c.process(model, p, x), restored.process(model, p, x));
            assert_eq!(c.process(0, p, x), x);
            assert_eq!(c.reduction(), 0.);
        }
    }

    #[test]
    fn peak_and_rms_react_differently_to_a_short_impulse() {
        let p = [0.5; 10];
        let action = |model| {
            let mut c = Compressor::default();
            for _ in 0..24 { c.process(model, p, [0.8, 0.4]); }
            c.reduction()
        };
        assert!(action(1) > action(3) && action(3) > action(2));
    }
}
