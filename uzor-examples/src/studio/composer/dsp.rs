//! Offline DSP shared by the authored Studio arrangements. All positions are
//! sample frames at 48 kHz unless a parameter explicitly uses seconds.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

pub(super) type Pair = [f64; 2];
pub(super) const SR: f64 = 48_000.;
pub(super) const N: usize = 1_152_000;

pub(super) fn samples(seconds: f64) -> usize {
    (seconds * SR).round_ties_even() as usize
}

pub(super) fn hz(midi: f64) -> f64 {
    440. * ((midi - 69.) / 12.).exp2()
}

pub(super) fn drive(x: f64, amount: f64) -> f64 {
    if amount == 0. { x } else { (x * amount).tanh() / amount.tanh() }
}

/// Sorted automation knots with constant extensions at both ends.
pub(super) fn interp(points: &[(f64, f64)], at: f64) -> f64 {
    let n = points.partition_point(|&(t, _)| t <= at);
    if n == 0 { return points.first().map_or(0., |p| p.1); }
    let (a, x) = points[n - 1];
    let Some(&(b, y)) = points.get(n) else { return x; };
    x + (at - a) * (y - x) / (b - a)
}

/// A local SplitMix64 stream. The spare polar sample belongs to the stream,
/// so a track can be regenerated independently of other sessions and devices.
pub(super) struct Rng {
    state: u64,
    spare: Option<f64>,
}

impl Rng {
    pub(super) fn new(seed: u64) -> Self {
        Self { state: seed, spare: None }
    }

    pub(super) fn uniform(&mut self, lo: f64, hi: f64) -> f64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = self.state;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        let fraction = ((x ^ (x >> 31)) >> 11) as f64 / (1_u64 << 53) as f64;
        lo + (hi - lo) * fraction
    }

    /// Marsaglia polar transform, zero mean and unit variance.
    pub(super) fn noise(&mut self) -> f64 {
        if let Some(y) = self.spare.take() { return y; }
        loop {
            let x = self.uniform(-1., 1.);
            let y = self.uniform(-1., 1.);
            let r = x * x + y * y;
            if r > 0. && r < 1. {
                let scale = (-2. * r.ln() / r).sqrt();
                self.spare = Some(y * scale);
                return x * scale;
            }
        }
    }
}

// Transposed direct form II. Each pass starts at rest, as for a fresh voice.
fn section(x: &mut [f64], b: [f64; 3], a1: f64, a2: f64) {
    let (mut s, mut t) = (0., 0.);
    for sample in x {
        let v = *sample;
        let y = b[0] * v + s;
        s = b[1] * v - a1 * y + t;
        t = b[2] * v - a2 * y;
        *sample = y;
    }
}

fn warp(hz: f64) -> f64 {
    (PI * hz / SR).tan()
}

// Butterworth poles in conjugate pairs, ordered from low to high Q.
fn butterworth(x: &mut [f64], cut: f64, order: usize, high: bool) {
    let k = warp(cut);
    let sign = if high { -1. } else { 1. };
    let num = if high { 1. } else { k };
    if order % 2 == 1 {
        let g = num / (1. + k);
        section(x, [g, sign * g, 0.], (k - 1.) / (k + 1.), 0.);
    }
    for j in (0..order / 2).rev() {
        let angle = FRAC_PI_2 * (2 * j + 1) as f64 / order as f64;
        let slope = 2. * k * angle.sin();
        let d = 1. + slope + k * k;
        let g = num * num / d;
        section(x, [g, sign * 2. * g, g], 2. * (k * k - 1.) / d, (1. - slope + k * k) / d);
    }
}

pub(super) fn low(x: &mut [f64], cut: f64, order: usize) {
    butterworth(x, cut, order, false);
}

pub(super) fn high(x: &mut [f64], cut: f64, order: usize) {
    butterworth(x, cut, order, true);
}

// One conjugate pole pair, from width*s / (s*s + slope*s + product)
// via s = (1-z^-1)/(1+z^-1). Zeros lie at both DC and Nyquist.
fn band_section(x: &mut [f64], width: f64, slope: f64, product: f64) {
    let d = 1. + slope + product;
    let g = width / d;
    section(x, [g, 0., -g], 2. * (product - 1.) / d, (1. - slope + product) / d);
}

/// An order-n low-pass prototype yields a band-pass of order 2n. Transform
/// both prewarped edges together to keep even narrow formant bands at unity.
pub(super) fn band(x: &mut [f64], lo: f64, hi: f64, order: usize) {
    let (l, h) = (warp(lo), warp(hi));
    let (width, center2) = (h - l, h * l);
    if order % 2 == 1 { band_section(x, width, width, center2); }
    for j in (0..order / 2).rev() {
        let (sin, cos) = (FRAC_PI_2 * (2 * j + 1) as f64 / order as f64).sin_cos();
        // Solve s^2 - p*width*s + center2 = 0 for prototype pole p.
        // Take the larger root first, then use their product to avoid
        // cancellation at low frequencies and wide bandwidths.
        let (u, v) = (-0.5 * width * sin, 0.5 * width * cos);
        let (re, im) = (u * u - v * v - center2, 2. * u * v);
        let imag = ((re.hypot(im) - re) * 0.5).sqrt();
        let real = u + im / (2. * imag);
        let power = real * real + (v + imag).powi(2);
        let ratio = center2 / power;
        band_section(x, width, -2. * real, power);
        band_section(x, width, -2. * real * ratio, center2 * ratio);
    }
}

// Modified Bessel function on [0,5] for a Kaiser window.
fn i0(x: f64) -> f64 {
    let mut term = 1.;
    let mut sum = 1.;
    for i in 1..=20 {
        term *= (x / (2 * i) as f64).powi(2);
        sum += term;
    }
    sum
}

/// Centered 81-tap Kaiser (beta 5) anti-alias filter with zero extension.
/// Symmetry removes the group delay before picking every fourth frame.
pub(super) fn downsample4(x: &[f64]) -> Vec<f64> {
    let h: [f64; 41] = std::array::from_fn(|i| {
        let a = PI * i as f64 / 4.;
        let sinc = if i == 0 { 1. } else { a.sin() / a };
        sinc * i0(5. * (1. - (i as f64 / 40.).powi(2)).sqrt())
    });
    let gain = 1. / (h[0] + 2. * h[1..].iter().sum::<f64>());
    (0..x.len()).step_by(4).map(|p| {
        let mut sum = x[p] * h[0];
        for (i, &weight) in h.iter().enumerate().skip(1) {
            let left = if p >= i { x[p - i] } else { 0. };
            let right = x.get(p + i).copied().unwrap_or(0.);
            sum += weight * (left + right);
        }
        sum * gain
    }).collect()
}

fn edges(len: usize, start: f64, end: f64, mut scale: impl FnMut(usize, f64)) {
    let a = samples(start).min(len);
    let b = samples(end).min(len);
    for i in 0..a {
        let t = FRAC_PI_2 * i as f64 / (a - 1).max(1) as f64;
        scale(i, t.sin().powi(2));
    }
    for i in 0..b {
        let t = FRAC_PI_2 * i as f64 / (b - 1).max(1) as f64;
        scale(len - b + i, t.cos().powi(2));
    }
}

pub(super) fn fade(x: &mut [f64], start: f64, end: f64) {
    edges(x.len(), start, end, |i, gain| x[i] *= gain);
}

pub(super) fn fade_pair(x: &mut [Pair], start: f64, end: f64) {
    edges(x.len(), start, end, |i, gain| {
        x[i][0] *= gain;
        x[i][1] *= gain;
    });
}

// Negative placements trim the beginning of a voice, including any attack.
fn overlap<'a, T>(out: &'a mut [Pair], at: isize, x: &'a [T]) -> impl Iterator<Item = (&'a mut Pair, &'a T)> {
    let dest = at.max(0) as usize;
    let src = at.min(0).unsigned_abs();
    out.iter_mut().skip(dest).zip(x.iter().skip(src))
}

/// Constant power across the panorama, unity on both channels at center.
pub(super) fn add(out: &mut [Pair], at: isize, x: &[f64], gain: f64, pan: f64) {
    let p = pan.clamp(-1., 1.);
    let left = gain * (1. - p).sqrt();
    let right = gain * (1. + p).sqrt();
    for (dst, &src) in overlap(out, at, x) {
        dst[0] += left * src;
        dst[1] += right * src;
    }
}

pub(super) fn mix(out: &mut [Pair], at: isize, x: &[Pair], gain: f64) {
    for (dst, src) in overlap(out, at, x) {
        dst[0] += gain * src[0];
        dst[1] += gain * src[1];
    }
}

/// Wet ping-pong return. Each tap is rounded independently to avoid drift
/// for delay times defined at non-integral beat positions.
pub(super) fn echo(x: &[Pair], delay_samples: f64, feedback: f64, count: usize, low: f64, high: f64) -> Vec<Pair> {
    let mut wet = vec![[0.; 2]; x.len()];
    for side in 0..2 {
        let mut dry: Vec<_> = x.iter().map(|s| s[side]).collect();
        band(&mut dry, low, high, 2);
        let mut gain = 1.;
        for tap in 1..=count {
            let at = (tap as f64 * delay_samples).round_ties_even() as usize;
            if at >= wet.len() { break; }
            let dst = side ^ (tap % 2);
            let weight = if tap % 2 == 1 { [1.13, 0.53] } else { [0.57, 1.08] };
            let amp = gain * weight[dst];
            for (p, &s) in wet[at..].iter_mut().zip(&dry) {
                p[dst] += s * amp;
            }
            if tap < count { self::low(&mut dry, high * 0.84, 2); }
            gain *= feedback;
        }
    }
    wet
}

/// Kick-keyed gain at every project sample. Attacks anticipate the beat,
/// the release follows a Gaussian, and the strongest overlapping cut wins.
pub(super) fn duck(kicks: &[(usize, f64)], attack: f64, hold: f64, release: f64, depth: f64) -> Vec<f64> {
    let mut env = vec![1_f64; N];
    let advance = samples(attack);
    let length = samples(hold + release * 2.7 + attack);
    for &(at, velocity) in kicks {
        let skip = advance.saturating_sub(at);
        let start = at.saturating_sub(advance).min(N);
        let count = length.saturating_sub(skip).min(N - start);
        let depth = depth * velocity.clamp(0., 1.);
        for (i, dst) in env[start..start + count].iter_mut().enumerate() {
            let t = (i + skip) as f64 / SR - attack;
            let g = if t < 0. {
                (1. + t / attack).clamp(0., 1.)
            } else if t <= hold {
                1.
            } else {
                (-((t - hold) / release).powi(2)).exp()
            };
            *dst = (*dst).min(1. - depth * g);
        }
    }
    env
}

/// Four staggered bursts for a handclap, or a tight snare for rolls.
/// The arrangement applies the event power once, when mixing the voice.
pub(super) fn clap(rng: &mut Rng, _power: f64, roll: bool) -> Vec<f64> {
    let mut x: Vec<_> = (0..samples(0.32)).map(|_| rng.noise()).collect();
    let starts: [f64; 4] = std::array::from_fn(|i| i as f64 * 0.0108 + rng.uniform(0., 0.0013));
    let mut narrow = Vec::new();
    if roll {
        band(&mut x, 570., 9400., 2);
    } else {
        narrow.clone_from(&x);
        band(&mut x, 640., 8800., 2);
        band(&mut narrow, 1050., 1560., 2);
    }
    for (i, sample) in x.iter_mut().enumerate() {
        let t = i as f64 / SR;
        let shell = (TAU * (182. * t + 0.67 * (1. - (-t / 0.009).exp()))).sin()
            + 0.34 * (TAU * 343. * t + 0.55).sin();
        let decay = (-t / 0.052).exp();
        *sample = if roll {
            drive((0.68 * shell + 0.58 * *sample) * decay, 2.)
        } else {
            let mut env = 0.;
            for (j, &start) in starts.iter().enumerate() {
                if t < start { continue; }
                let (amp, tail) = if j < 3 { (0.8, 0.0068) } else { (1., 0.064) };
                env += amp * ((start - t) / tail).exp();
            }
            drive((0.42 * *sample + 0.71 * narrow[i]) * env + 0.5 * shell * decay, 1.65)
        };
    }
    high(&mut x, if roll { 118. } else { 145. }, 2);
    fade(&mut x, if roll { 0.0004 } else { 0.00035 }, 0.022);
    x
}

#[derive(Clone)]
struct Delay {
    ring: Vec<f64>,
    head: usize,
}

impl Delay {
    fn new(len: usize) -> Self {
        Self { ring: vec![0.; len], head: 0 }
    }

    fn read(&self) -> f64 { self.ring[self.head] }

    fn push(&mut self, value: f64) {
        self.ring[self.head] = value;
        self.head += 1;
        if self.head == self.ring.len() { self.head = 0; }
    }
}

// One independent feedback delay network per output channel. Short all-pass
// sections soften the onset before the four circulating delays. A normalized
// Hadamard matrix preserves energy, leaving decay to the individual loops.
#[derive(Clone)]
struct Field {
    diffuse: [Delay; 5],
    tank: [Delay; 4],
    gain: [f64; 4],
}

impl Field {
    fn new(decay: f64, rng: &mut Rng) -> Self {
        let mut line = |len: usize| Delay::new((len as f64 * rng.uniform(0.94, 1.06)) as usize | 1);
        let diffuse = [17, 29, 53, 83, 139].map(&mut line);
        let tank = [113, 211, 397, 641].map(line);
        // Each feedback path decays by 60 dB over the requested duration.
        let gain = std::array::from_fn(|i| (-6.91 * tank[i].ring.len() as f64 / (SR * decay)).exp());
        Self { diffuse, tank, gain }
    }

    fn process(&mut self, mut value: f64) -> f64 {
        for (line, g) in self.diffuse.iter_mut().zip([0.63, -0.61, 0.57, 0.54, -0.58]) {
            let out = line.read() - g * value;
            line.push(value + g * out);
            value = out;
        }
        let [a, b, c, d] = std::array::from_fn(|j| self.tank[j].read() * self.gain[j]);
        self.tank[0].push(0.5 * (value + a + b + c + d));
        self.tank[1].push(0.5 * (value + a - b + c - d));
        self.tank[2].push(0.5 * (-value + a + b - c - d));
        self.tank[3].push(0.5 * (value - a + b + c - d));
        a - b - c + d
    }

    // Calibrate the actual diffuse impulse before adding wall returns.
    fn scale(&self, decay: f64) -> f64 {
        let mut probe = self.clone();
        let mut energy = probe.process(1.).powi(2);
        for _ in 1..samples(decay * 1.25).min(N) {
            energy += probe.process(0.).powi(2);
        }
        0.72 / energy.sqrt().max(1e-12)
    }
}

/// Wet-only room with crossfeed, jittered early reflections and a diffuse
/// feedback tail. Time parameters are in seconds. Output never wraps around.
pub(super) fn room(x: &[Pair], decay: f64, pre: f64, low: f64, high: f64, rng: &mut Rng) -> Vec<Pair> {
    const WALLS: [f64; 8] = [0.003, 0.009, 0.0125, 0.021, 0.029, 0.043, 0.055, 0.070];
    let mut wet = vec![[0.; 2]; x.len()];
    let start = samples(pre);
    if start >= x.len() || decay <= 0. { return wet; }
    for side in 0..2 {
        let send: Vec<_> = x[..x.len() - start].iter()
            .map(|s| 0.72 * s[side] + 0.28 * s[1 - side]).collect();
        let mut field = Field::new(decay, rng);
        let gain = field.scale(decay);
        let mut out: Vec<_> = send.iter().map(|&s| gain * field.process(s)).collect();
        for (i, delay) in WALLS.into_iter().enumerate() {
            let offset = samples(delay + rng.uniform(-0.001, 0.001));
            let sign = if (side + i) % 2 == 0 { 1. } else { -1. };
            let amp = sign * 0.15 * (-0.12 * i as f64).exp();
            for (dst, &src) in out.iter_mut().skip(offset).zip(&send) {
                *dst += amp * src;
            }
        }
        band(&mut out, low, high, 2);
        for (i, (dst, src)) in wet[start..].iter_mut().zip(out).enumerate() {
            let gate = (((start + i) as f64 / SR - pre) * 400.).clamp(0., 1.);
            dst[side] = src * gate;
        }
    }
    wet
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_orders_and_decimation_match_reference_impulses() {
        // Sample 32 from a unit impulse through a 350..2680 Hz
        // scipy.signal.butter(..., output="sos") band-pass at 48 kHz.
        let reference = [-0.013671631948168525, -0.015582267533972769, -0.010660888589679125,
            0.0015812835514839125, 0.01807239756449036, 0.02758061392982588];
        for (i, expected) in reference.into_iter().enumerate() {
            let mut x = [0.; 33];
            x[0] = 1.;
            band(&mut x, 350., 2680., i + 1);
            assert!((x[32] - expected).abs() < 1e-10);
            let mut step = [1.; 4096];
            low(&mut step, 700., i + 1);
            assert!((step[4095] - 1.).abs() < 1e-10);
            high(&mut step, 700., i + 1);
            assert!(step[4095].abs() < 1e-10);
        }
        let mut x = [0.; 161];
        x[80] = 1.;
        let y = downsample4(&x);
        assert_eq!(y.len(), 41);
        assert!((y[20] - 0.25015914127227795).abs() < 1e-12);
        assert!(y[19].abs() < 1e-12 && y[21].abs() < 1e-12);
    }

    #[test]
    fn clipped_mix_and_delay_use_sample_offsets() {
        let mut bus = [[0.; 2]; 512];
        add(&mut bus, -2, &[1., 2., 3.], 0.5, 0.);
        mix(&mut bus, 511, &[[1., 2.], [3., 4.]], 2.);
        assert_eq!(bus[0], [1.5; 2]);
        assert_eq!(bus[511], [2., 4.]);
        bus[0][1] = 0.;
        let y = echo(&bus, 80.4, 0.5, 2, 460., 6400.);
        assert!(y[..80].iter().all(|v| *v == [0.; 2]));
        assert!(y[80][1] > 0. && y[160][0] == 0. && y[161][0] > 0.);
    }

    #[test]
    fn duck_trims_preroll_and_does_not_stack_overlaps() {
        let env = duck(&[(0, 1.), (480, 0.5)], 0.005, 0.02, 0.1, 0.8);
        assert_eq!(env.len(), N);
        assert!((env[0] - 0.2).abs() < 1e-12);
        assert!((env[480] - 0.2).abs() < 1e-12);
        assert!(env[4800] > 0.2 && env[4800] < 1.);
        assert_eq!(env[N - 1], 1.);
    }

    #[test]
    fn seeded_percussion_and_decorrelated_room_are_causal() {
        let mut rng = Rng::new(54);
        let x = clap(&mut rng, 0.14, false);
        assert_eq!(x, clap(&mut Rng::new(54), 0.14, false));
        assert!(x.iter().any(|v| v.abs() > 0.1));
        let mut pulse = vec![[0.; 2]; samples(0.5)];
        pulse[0] = [1.; 2];
        let wet = room(&pulse, 0.25, 0.01, 280., 7600., &mut rng);
        assert!(wet[..480].iter().all(|v| *v == [0.; 2]));
        assert!(wet.iter().any(|v| (v[0] - v[1]).abs() > 1e-4));
        assert!(wet[18000..].iter().flatten().all(|v| v.abs() < 1e-4));
    }
}
