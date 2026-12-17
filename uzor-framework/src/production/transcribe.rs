//! Offline, device-independent transcription of a stereo mix.
//!
//! The five signals are estimates, not recovered studio multitracks. A local
//! spectrogram separates broad attacks from persistent partials. Low tones,
//! a salient harmonic family, the remaining harmonies and spatial residual
//! have separate destinations. No model files or source-specific templates.

use super::RATE;
use std::collections::VecDeque;
use std::f32::consts::TAU;

/// One sixteenth on a constant-tempo grid starting at source sample zero.
#[derive(Clone, Debug)]
pub struct Step {
    /// Inclusive position in samples per channel, rounded from absolute musical time.
    pub sample: u32,
    /// Linear stereo RMS for drums, bass, chords, lead and FX over this cell.
    pub levels: [f32; 5],
    /// Dominant pitched component as a MIDI note. None for uncertain or quiet cells.
    pub pitch: Option<u8>,
    /// Kick, clap, hat and tonal onset. Zero is empty, one regular, two accented.
    pub velocity: [u8; 4],
}

/// Measurements and editable parts at the original 48 kHz sample clock.
#[derive(Debug)]
pub struct Analysis {
    /// Explicit quarter-note tempo, or the strongest integer candidate in 60..=200.
    pub bpm: u32,
    /// Normalized attack recurrence at this tempo (0..=1), not a probability.
    pub confidence: f32,
    /// Synchronized drums, bass, chords, lead, residual. Sum at unity before effects.
    pub parts: [Vec<[f32; 2]>; 5],
    /// Sixteenths including a partial final cell, without adding trailing silence.
    pub steps: Vec<Step>,
    /// Estimated transient positions before grid quantization, in samples per channel.
    pub attacks: Vec<u32>,
}

type Stereo = [f32; 2];
const TICK: usize = RATE as usize / 200; // 5 ms
const SIXTEENTH: u64 = RATE as u64 * 15;

struct Hit {
    at: usize,
    strength: f32,
    bands: [f32; 3],
}

// One parallel pair of short low-pass filters per channel. Separate channel
// energies preserve attacks even when a stereo recording cancels in mono.
fn transients(pcm: &[Stereo]) -> Vec<Hit> {
    let (mut lo, mut lp) = ([0.; 2], [0.; 2]);
    let mut history = [0f32; 3];
    let mut window = [[0f32; 3]; 3];
    let mut changes = Vec::with_capacity(pcm.len().div_ceil(TICK));
    let mut maximum = 0f32;
    for (i, chunk) in pcm.chunks(TICK).enumerate() {
        let mut energy = [0.; 3];
        for pair in chunk {
            for c in 0..2 {
                lo[c] += 0.022 * (pair[c] - lo[c]); // ~170 Hz
                lp[c] += 0.41 * (pair[c] - lp[c]);  // ~4 kHz
                let bands = [lo[c], lp[c] - lo[c], pair[c] - lp[c]];
                for j in 0..3 { energy[j] += bands[j] * bands[j]; }
            }
        }
        window[i % 3] = energy;
        let mut delta = [0.; 3];
        for j in 0..3 {
            let power = window[0][j] + window[1][j] + window[2][j];
            let rms = (power / (6 * TICK) as f32).sqrt();
            delta[j] = (rms - history[j] * 1.12).max(0.);
            history[j] = rms.max(history[j] * 0.925);
        }
        let strength = 1.45 * delta[0] + delta[1] + 0.8 * delta[2];
        maximum = maximum.max(strength);
        changes.push((strength, delta));
    }
    let mut out: Vec<Hit> = vec![];
    for (i, &(strength, _)) in changes.iter().enumerate() {
        if strength <= (0.035 * maximum).max(0.00005) { continue; }
        let neighbourhood = &changes[i.saturating_sub(3)..(i + 4).min(changes.len())];
        if neighbourhood.iter().any(|&(v, _)| v > strength) { continue; }
        let mut bands = [0f32; 3];
        for (_, delta) in neighbourhood {
            for j in 0..3 { bands[j] = bands[j].max(delta[j]); }
        }
        let at = edge(pcm, i * TICK);
        if let Some(last) = out.last() {
            if at < last.at + TICK * 6 {
                if last.strength >= strength { continue; }
                out.pop();
            }
        }
        out.push(Hit { at, strength, bands });
    }
    out
}

// Compare short adjacent windows at sample resolution. The last equal
// maximum on a plateau gives the first sample of an isolated impulse.
fn edge(pcm: &[Stereo], anchor: usize) -> usize {
    const R: usize = TICK / 2;
    let a = anchor.saturating_sub(TICK * 2);
    let b = (anchor + TICK).min(pcm.len());
    let energy = |i: usize| {
        let Some(&[l, r]) = pcm.get(i) else { return 0.; };
        let [x, y] = if i == 0 { [0.; 2] } else { pcm[i - 1] };
        ((l - x).powi(2) + (r - y).powi(2) + 0.04 * (l * l + r * r)) as f64
    };
    let mut change = (a..a + R).map(energy).sum::<f64>() - (a.saturating_sub(R)..a).map(energy).sum::<f64>();
    let (mut best, mut pos) = (change, a);
    for i in a..b.saturating_sub(1) {
        change += energy(i + R) - 2. * energy(i) + if i >= R { energy(i - R) } else { 0. };
        if change >= best { best = change; pos = i + 1; }
    }
    pos
}

// Autocorrelate a sparse attack train at the beat, two beats and one bar.
// Normalization includes unmatched attacks. A slow submultiple loses its
// unmatched leading/trailing events, a fast multiple loses its first lag.
fn tempo_fit(hits: &[Hit], bpm: u32) -> f32 {
    if hits.len() < 3 { return 0.; }
    let period = RATE as f64 * 60. / bpm as f64;
    let tolerance = (period * 0.07).min(RATE as f64 * 0.035);
    let mut score = 0.;
    let total: f64 = hits.iter().map(|h| h.strength as f64).sum();
    for (multiple, weight) in [(1., 0.65), (2., 0.23), (4., 0.12)] {
        let mut j = 0;
        for h in hits {
            let target = h.at as f64 + multiple * period;
            while j + 1 < hits.len() && hits[j + 1].at as f64 + hits[j].at as f64 <= 2. * target {
                j += 1;
            }
            let error = (hits[j].at as f64 - target) / tolerance;
            if error.abs() < 1. {
                score += weight * (1. - error * error) * ((h.strength * hits[j].strength) as f64).sqrt();
            }
        }
    }
    (score / total).clamp(0., 1.) as f32
}

fn tempo(hits: &[Hit], requested: Option<u32>) -> (u32, f32) {
    if let Some(bpm) = requested { return (bpm, tempo_fit(hits, bpm)); }
    let mut best = (120, 0.);
    for bpm in 60..=200 {
        let fit = tempo_fit(hits, bpm);
        if fit > best.1 { best = (bpm, fit); }
    }
    best
}

const N: usize = 4096;
const HOP: usize = N / 4;
const BINS: usize = N / 2 + 1;
const BIN_HZ: f32 = RATE as f32 / N as f32;
const RADIUS: usize = 5;

#[derive(Clone, Copy, Default)]
struct Complex { re: f32, im: f32 }

impl Complex {
    fn power(self) -> f32 { self.re * self.re + self.im * self.im }
    fn scale(self, gain: f32) -> Self { Self { re: self.re * gain, im: self.im * gain } }
}

// One complex transform holds two real channels (mid and side).
struct Plan {
    swaps: Vec<(usize, usize)>,
    roots: Vec<Complex>,
    window: Vec<f32>,
}

impl Plan {
    fn new() -> Self {
        let swaps = (0..N).filter_map(|i| {
            let j = i.reverse_bits() >> (usize::BITS - N.trailing_zeros());
            (j > i).then_some((i, j))
        }).collect();
        let roots = (0..N / 2).map(|k| {
            let (im, re) = (-TAU * k as f32 / N as f32).sin_cos();
            Complex { re, im }
        }).collect();
        let window = (0..N).map(|k| 0.5 - 0.5 * (TAU * k as f32 / N as f32).cos()).collect();
        Self { swaps, roots, window }
    }

    fn fft(&self, x: &mut [Complex], inverse: bool) {
        for &(i, j) in &self.swaps { x.swap(i, j); }
        let mut width = 2;
        while width <= N {
            let stride = N / width;
            for chunk in x.chunks_exact_mut(width) {
                let (left, right) = chunk.split_at_mut(width / 2);
                for (j, (a, b)) in left.iter_mut().zip(right).enumerate() {
                    let w = self.roots[j * stride];
                    let im = if inverse { -w.im } else { w.im };
                    let r = b.re * w.re - b.im * im;
                    let i = b.im * w.re + b.re * im;
                    *b = Complex { re: a.re - r, im: a.im - i };
                    a.re += r;
                    a.im += i;
                }
            }
            width *= 2;
        }
    }

    fn read(&self, pcm: &[Stereo], center: isize) -> Spectrum {
        let mut bins = vec![Complex::default(); N];
        let (input, window, count) = support(pcm.len(), center);
        for i in 0..count {
            let [l, r] = pcm[input + i];
            let gain = 0.5 * self.window[window + i];
            bins[window + i] = Complex { re: (l + r) * gain, im: (l - r) * gain };
        }
        self.fft(&mut bins, false);
        let magnitude = (0..BINS).map(|k| {
            ((bins[k].power() + bins[(N - k) % N].power()) * 0.5).sqrt()
        }).collect();
        Spectrum { bins, magnitude }
    }
}

fn support(len: usize, center: isize) -> (usize, usize, usize) {
    let start = center - (N / 2) as isize;
    let input = start.max(0) as usize;
    let window = (-start).max(0) as usize;
    (input, window, (len - input).min(N - window))
}

struct Spectrum { bins: Vec<Complex>, magnitude: Vec<f32> }

fn median(values: &mut [f32]) -> f32 {
    let n = values.len();
    *values.select_nth_unstable_by(n / 2, f32::total_cmp).1
}

// Independent horizontal (sustained) and vertical (broadband) median
// filters. The residual also receives diffuse energy and side-heavy bins.
fn masks(frames: &VecDeque<Spectrum>, at: usize, masks: &mut [[f32; 4]], tones: &mut [f32]) {
    let spectrum = &frames[at];
    let mag = &spectrum.magnitude;
    let mut time = [0.; 2 * RADIUS + 1];
    let mut band = [0.; 9];
    for k in 0..BINS {
        let a = mag[k];
        if a < 1e-7 {
            masks[k] = [0.; 4];
            tones[k] = 0.;
            continue;
        }
        for (slot, f) in time.iter_mut().zip(frames) { *slot = f.magnitude[k]; }
        let stable = median(&mut time[..frames.len()]);
        let left = k.saturating_sub(4).min(BINS - 9);
        band.copy_from_slice(&mag[left..left + 9]);
        let broad = median(&mut band);
        let fresh = (1. - stable / a).max(0.);
        let spread = (broad / a).min(1.);
        let mut drum = broad * broad / (broad * broad + 1.6 * stable * stable + 0.005 * a * a);
        drum *= 0.6 + 0.4 * fresh;
        let low = ((205. - k as f32 * BIN_HZ) / 75.).clamp(0., 1.);
        drum = drum.max(0.8 * low * fresh * fresh);
        let x = spectrum.bins[k];
        let y = spectrum.bins[(N - k) % N];
        let side = 0.25 * ((x.re - y.re).powi(2) + (x.im + y.im).powi(2)) / (a * a);
        let direct = 1. - 0.94 * side.clamp(0., 1.).powi(2);
        let tonal = direct * (1. - drum) * (1. - 0.6 * spread);
        masks[k] = [direct * drum, tonal * low, tonal * (1. - low), 0.];
        tones[k] = a * tonal * (1. - spread);
    }
}

// Score the harmonic family at each equal-tempered pitch. A resonant
// filter can make a partial louder than the fundamental. A single loud
// peak with no evidence at the root must not create subharmonics.
const FIRST: u8 = 39;
const KEYS: usize = 55;
type Votes = [f32; KEYS];

fn melody(masks: &mut [[f32; 4]], tones: &[f32], spectrum: &Spectrum) -> Option<Votes> {
    let mut peaks = [(0f32, 0f32); 1210];
    let mag = &spectrum.magnitude;
    let mut strongest = 0f32;
    let mut energy = 0.;
    let mut partial = 0f32;
    for k in 6..peaks.len() {
        let v = mag[k];
        if k <= 151 { energy += v * v; }
        if v < 0.02 || v < mag[k-1] || v <= mag[k+1] { continue; }
        let [l, x, r] = [k - 1, k, k + 1].map(|i| mag[i].max(1e-8).ln());
        let offset = (0.5 * (l - r) / (l - 2. * x + r).min(-1e-6)).clamp(-0.5, 0.5);
        // Prefer a centred signal when the side channel has a strong tone.
        let a = spectrum.bins[k];
        let b = spectrum.bins[N-k];
        let center = 0.5 * ((a.re+b.re).powi(2) + (a.im-b.im).powi(2)).sqrt();
        let height = (x - 0.25 * offset * (l-r)).exp() * (center / v).min(1.);
        peaks[k] = (k as f32 + offset, height);
        if k <= 151 {
            strongest = strongest.max(height);
            partial = partial.max(tones[k]);
        }
    }
    if strongest < 0.02 || strongest * strongest < 0.032 * energy || partial < 0.002 { return None; }
    let mut votes = [0.; KEYS];
    let (mut best, mut fundamental, mut rival) = (0f32, 0f32, 0f32);
    for (i, vote) in votes.iter_mut().enumerate() {
        let root = 440. * 2f32.powf((FIRST as f32 + i as f32 - 69.) / 12.) / BIN_HZ;
        let mut score = 0.;
        let mut present = false;
        for h in 1..=8 {
            let at = root * h as f32;
            let Some(&(freq, height)) = peaks.get(at.round() as usize) else { break; };
            if height == 0. { continue; }
            let error = (freq-at) / (0.36 + 0.008 * at);
            let support = height * (-0.5 * error * error).exp();
            if h == 1 { present = support > strongest * 0.03; }
            score += support / (h as f32).sqrt().sqrt();
        }
        if !present { score *= 0.42; }
        if root < 13. { score *= 0.97; }
        *vote = score;
        if score > best {
            rival = best;
            best = score;
            fundamental = root;
        } else if (root-fundamental).abs() > 0.65 {
            rival = rival.max(score);
        }
    }
    if best < 0.02 { return None; }
    let weight = 0.98 - 0.6 * (rival / best).powi(2);
    for (k, m) in masks.iter_mut().enumerate().skip(1) {
        let harmonic = (k as f32 / fundamental).round();
        if !(1.0..=10.0).contains(&harmonic) { continue; }
        let distance = (k as f32 - harmonic * fundamental).abs();
        let coverage = (3.4 + 0.004 * k as f32 - distance).clamp(0., 1.);
        m[3] = m[2] * weight * coverage;
        m[2] -= m[3];
    }
    Some(votes)
}

fn separate(pcm: &[Stereo], parts: &mut [Vec<Stereo>; 5]) -> Vec<(u32, Votes)> {
    let fft = Plan::new();
    let mut frames = VecDeque::new();
    let mut weights = vec![[0.; 4]; BINS];
    let mut tones = vec![0.; BINS];
    let mut work = vec![Complex::default(); N];
    let mut notes = Vec::new();
    let count = pcm.len().div_ceil(HOP) + 3;
    let center = |i: usize| (i as isize - 1) * HOP as isize;
    let mut loaded = 0;
    for i in 0..count {
        while loaded < (i + RADIUS + 1).min(count) {
            frames.push_back(fft.read(pcm, center(loaded)));
            loaded += 1;
        }
        let at = i.min(RADIUS);
        masks(&frames, at, &mut weights, &mut tones);
        let time = center(i);
        if let Some(votes) = melody(&mut weights, &tones, &frames[at]) {
            if time >= 0 && (time as usize) < pcm.len() {
                notes.push((time as u32, votes));
            }
        }
        let (input, window, n) = support(pcm.len(), time);
        for (j, out) in parts.iter_mut().take(4).enumerate() {
            for (k, (dest, src)) in work.iter_mut().zip(&frames[at].bins).enumerate() {
                *dest = src.scale(weights[k.min(N - k)][j]);
            }
            fft.fft(&mut work, true);
            // Four overlapping squared Hann windows sum to 3/2. The
            // inverse transform was unnormalized, so divide by N too.
            for k in window..window + n {
                let v = work[k].scale(fft.window[k] * (2. / (3. * N as f32)));
                let dst = &mut out[input + (k - window)];
                dst[0] += v.re + v.im;
                dst[1] += v.re - v.im;
            }
        }
        if i >= RADIUS { frames.pop_front(); }
    }
    // Compute the residual in the sample domain, in the same summation
    // order as a unity-gain reconstruction, including both padded edges.
    for (i, frame) in pcm.iter().enumerate() {
        for c in 0..2 {
            let dry = parts[0][i][c] + parts[1][i][c] + parts[2][i][c] + parts[3][i][c];
            parts[4][i][c] = frame[c] - dry;
        }
    }
    notes
}

fn score(parts: &[Vec<Stereo>; 5], bpm: u32, hits: &[Hit], notes: &[(u32, Votes)]) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut note_cursor = 0;
    let mut accents = vec![];
    let len = parts[0].len();
    let boundary = |i: usize| ((i as u64 * SIXTEENTH + bpm as u64 / 2) / bpm as u64).min(len as u64) as usize;
    let mut start = 0;
    let mut previous_pitch = None;
    let mut previous_energy = 0.;
    while start < len {
        let end = boundary(steps.len() + 1);
        let levels: [f32; 5] = std::array::from_fn(|k| {
            let sum: f64 = parts[k][start..end].iter().map(|[l, r]| (l * l + r * r) as f64).sum();
            (sum / (2 * (end - start)) as f64).sqrt() as f32
        });
        let mut votes = [0f32; KEYS];
        let mut pitch = None;
        let mut best = 0.;
        while let Some((at, weights)) = notes.get(note_cursor) {
            if *at as usize >= end { break; }
            for (i, v) in votes.iter_mut().enumerate() {
                *v += weights[i];
                if *v > best { best = *v; pitch = Some(i as u8 + FIRST); }
            }
            note_cursor += 1;
        }
        let energy = levels[2] + levels[3];
        if energy + levels[1] < 0.0001 { pitch = None; }
        let mut accent = [0.; 4];
        if pitch.is_some() && (pitch != previous_pitch || energy > 1.5 * previous_energy) {
            accent[3] = energy;
        }
        previous_pitch = pitch;
        previous_energy = energy;
        accents.push(accent);
        steps.push(Step { sample: start as u32, levels, pitch, velocity: [0; 4] });
        start = end;
    }
    for hit in hits {
        let slot = (hit.at as u64 * bpm as u64 + SIXTEENTH / 2) / SIXTEENTH;
        let i = (slot as usize).min(steps.len() - 1);
        let [drums, bass, chords, lead, _] = steps[i].levels;
        let [low, mid, high] = hit.bands;
        let max = low.max(mid).max(high);
        let accent = &mut accents[i];
        if drums >= 0.15 * (bass + chords + lead) || steps[i].pitch.is_none() {
            if low >= max * 0.45 { accent[0] = accent[0].max(low); }
            if mid >= max * 0.55 { accent[1] = accent[1].max(mid); }
            if high >= max * 0.68 { accent[2] = accent[2].max(high); }
        }
    }
    for k in 0..4 {
        let top = accents.iter().map(|a| a[k]).fold(0., f32::max);
        for (step, a) in steps.iter_mut().zip(&accents) {
            let v = a[k];
            step.velocity[k] = if v <= (top * 0.07).max(0.00005) { 0 } else if v >= top * 0.65 { 2 } else { 1 };
        }
    }
    steps
}

/// Split finite, interleaved-by-frame stereo PCM on the 48 kHz production
/// clock. Samples may exceed unity up to the Studio stem limit of 32.
/// Supply 40..=240 BPM to lock tempo. Automatic mode tests 60..=200 BPM
/// and uses 120 BPM with zero confidence when no recurrence is found.
/// The grid is anchored at sample zero. Silence, tempo changes, swing and
/// masked onsets can make a single tempo or pitch estimate ambiguous.
pub fn analyze(pcm: &[[f32; 2]], tempo: Option<u32>) -> Result<Analysis, &'static str> {
    if pcm.is_empty() || pcm.len() > u32::MAX as usize { return Err("invalid source length"); }
    if tempo.is_some_and(|b| !(40..=240).contains(&b)) { return Err("tempo outside 40..240 BPM"); }
    if pcm.iter().flatten().any(|v| !v.is_finite() || v.abs() > 32.) { return Err("invalid PCM amplitude"); }
    let mut parts = std::array::from_fn(|_| Vec::new());
    for part in &mut parts {
        part.try_reserve_exact(pcm.len()).map_err(|_| "insufficient memory for source parts")?;
        part.resize(pcm.len(), [0.; 2]);
    }
    let hits = transients(pcm);
    let (bpm, confidence) = self::tempo(&hits, tempo);
    let notes = separate(pcm, &mut parts);
    let steps = score(&parts, bpm, &hits, &notes);
    Ok(Analysis { bpm, confidence, parts, steps, attacks: hits.into_iter().map(|h| h.at as u32).collect() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reconstruct(pcm: &[Stereo], a: &Analysis) {
        for p in &a.parts { assert_eq!(p.len(), pcm.len()); }
        for (i, pair) in pcm.iter().enumerate() {
            for c in 0..2 {
                let value: f32 = a.parts.iter().map(|p| p[i][c]).sum();
                assert!((value - pair[c]).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn click_train_finds_the_beat_and_keeps_unrounded_attacks() {
        let mut pcm = vec![[0.; 2]; 90000];
        for i in 0..5 { pcm[i * 18000] = [0.8; 2]; }
        let a = analyze(&pcm, None).unwrap();
        assert_eq!(a.bpm, 160);
        assert!(a.confidence > 0.5);
        assert_eq!(a.attacks, [0, 18000, 36000, 54000, 72000]);
        assert_eq!(a.steps.len(), 20);
        assert_eq!(a.steps[4].sample, 18000);
        assert!(a.parts[0][18000][0] > 0.6);
        reconstruct(&pcm, &a);
    }

    #[test]
    fn resonant_third_partial_does_not_replace_the_root() {
        let pcm: Vec<_> = (0..18000).map(|i| {
            let t = TAU * 110. * i as f32 / RATE as f32;
            [0.19*t.sin() + 0.13*(2.*t).sin() + 0.28*(3.*t).sin(); 2]
        }).collect();
        let a = analyze(&pcm, Some(120)).unwrap();
        assert_eq!(a.steps[1].pitch, Some(45));
        reconstruct(&pcm, &a);
    }

    #[test]
    fn steady_bass_melody_and_opposite_phase_have_separate_destinations() {
        let pcm: Vec<_> = (0..36001).map(|i| {
            let t = TAU * i as f32 / RATE as f32;
            let mid = 0.24 * (93.75 * t).sin() + 0.3 * (440. * t).sin();
            let side = 0.18 * (3000. * t).sin();
            [mid + side, mid - side]
        }).collect();
        let a = analyze(&pcm, Some(120)).unwrap();
        let step = &a.steps[3];
        assert_eq!(step.pitch, Some(69));
        assert!(step.levels[1] > 0.12 && step.levels[3] > 0.12 && step.levels[4] > 0.09);
        assert!(step.levels[0] < 0.04);
        assert_eq!(a.steps.last().unwrap().sample, 36000);
        reconstruct(&pcm, &a);
    }

    #[test]
    fn a_low_thump_and_a_bright_noise_burst_trigger_different_rows() {
        let mut pcm = vec![[0.; 2]; 36000];
        for (i, v) in pcm[6000..12000].iter_mut().enumerate() {
            let t = i as f32 / RATE as f32;
            *v = [(TAU * 65. * t).sin() * (-32. * t).exp(); 2];
        }
        let mut state = 4u32;
        let mut prev = 0.;
        for v in &mut pcm[24000..25100] {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            let next = state as i32 as f32 / i32::MAX as f32;
            *v = [0.3 * (next - prev); 2];
            prev = next;
        }
        let a = analyze(&pcm, Some(120)).unwrap();
        assert!(a.steps[1].velocity[0] > 0);
        assert!(a.steps[4].velocity[2] > 0);
        assert!(a.steps[4].levels[0] > 0.025);
        reconstruct(&pcm, &a);
    }

    #[test]
    fn silence_and_invalid_sources_do_not_invent_events() {
        let a = analyze(&[[0.; 2]], None).unwrap();
        assert_eq!((a.bpm, a.confidence), (120, 0.));
        assert!(a.attacks.is_empty());
        assert_eq!(a.steps[0].pitch, None);
        assert_eq!(a.steps[0].velocity, [0; 4]);
        assert!(analyze(&[], None).is_err());
        assert!(analyze(&[[f32::NAN, 0.]], None).is_err());
        assert!(analyze(&[[0.; 2]], Some(0)).is_err());
    }
}
