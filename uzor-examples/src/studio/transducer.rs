//! A four-bar kinetic score. The four strands are the real pad rows.
//! Everything, including the trails, is a function of musical time and the
//! current frame of audio. No particles or tweens survive a seek.

use super::*;
use std::f64::consts::{PI, TAU};

const PAPER: &str = "#fff4d8";
const BLACK: &str = "#080910";
const VOICES: [&str; 4] = ["#ff6748", "#ffc465", "#8df9c1", "#b19aff"];
const TOKENS: [&str; 16] = ["0x", ">>", "01", "fx", "+=", "{}", "..", "<>", "&&", "//", "10", "*", "++", "()", "||", "=>"];
const HEX: [&str; 16] = ["0","1","2","3","4","5","6","7","8","9","A","B","C","D","E","F"];

#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
    z: f64,
    // Amount of key, code, waveform and helix at this point on the strand.
    w: [f64; 4],
}

struct Scene {
    beat: f64,
    phase: f64,
    orbit: f64,
    energy: f64,
    peak: f64,
    scope: [f64; 144],
}

fn ease(t: f64) -> f64 {
    let v = t.clamp(0., 1.);
    v * v * (3. - 2. * v)
}

impl Scene {
    fn new(beat: f64, orbit: f64, energy: f64, peak: f64, scope: [f64; 144]) -> Self {
        let beat = beat.rem_euclid(16.);
        Self { beat, phase: beat * TAU / 16., orbit: 2. * orbit - 1., energy, peak, scope }
    }

    fn point(&self, k: usize, j: f64) -> Point {
        let row = k as f64;
        let r = row - 1.5;
        let t = j / 15.;
        let u = 2. * t - 1.;
        let bar = self.beat * 0.25;
        let from = bar as usize;
        let stagger = 0.72 * t + 0.28 * row / 3.;
        let delay = if from % 2 == 0 { stagger } else { 1. - stagger };
        let blend = ease((bar.fract() - 0.105 - 0.24 * delay) / 0.61);
        let mut w = [0.; 4];
        w[from] = 1. - blend;
        w[(from + 1) % 4] = blend;

        let p = self.phase;
        let flux = self.energy * (0.54 + 0.46 * self.peak);
        let angle = self.orbit * PI;
        let signal = self.scope[(t * 143.).round() as usize];
        let ripple = (TAU * t - 4. * p + angle).sin();
        // Keyboard: a shallow perspective fan and a travelling keybed flex.
        let key_x = 720. + (558. + 7. * r) * u + 8. * self.orbit * r;
        let key_y = 389. + 105. * r + 16. * self.orbit * u + ripple * (5. + 13. * flux);
        // Code streams fall in staggered columns without wrapping a hit target.
        let rain = (4. * p + t * 11.7 + 0.38 * row + angle).sin();
        let code_x = 720. + 561. * u + 12. * r * self.orbit;
        let code_y = 390. + 139. * r + (47. + 22. * flux) * rain;
        // Wave: offset the four voices vertically to keep the notes legible.
        let wave = (TAU * (1.7 + self.orbit * 0.42) * t - 4. * p + 0.1 * r).sin();
        let wave_y = 390. + 61. * r + (98. + 72. * flux) * wave + 22. * signal * self.energy;
        // Helix: rotate a four-voice cross section about its long axis,
        // then project onto the plane. Positive z is closer to the viewer.
        let theta = TAU * t * (2.12 + 0.45 * self.orbit) + row * PI / 2. - 5. * p + angle;
        let (sin, z) = theta.sin_cos();
        let radius = 150. + 61. * flux + 13. * ripple;
        let perspective = 1. / (1. - z * 0.18);
        let hx = 720. + (453. * u + 46. * z * self.orbit) * perspective;
        let hy = 390. + (radius * sin + 42. * u * (2. * p + angle).sin()) * perspective;
        let arc = 4. * blend * (1. - blend);
        Point {
            x: key_x * w[0] + code_x * w[1] + (720. + 565. * u) * w[2] + hx * w[3]
                + arc * (12. + flux * 17.) * (r + 3. * p + j * 0.4).sin(),
            y: key_y * w[0] + code_y * w[1] + wave_y * w[2] + hy * w[3]
                + arc * (18. + flux * 21.) * (r + 2. * p - 4. * t).cos(),
            z: 0.06 * r * w[0] + rain * w[1] * 0.5 + wave * w[2] * 0.5 + z * w[3],
            w,
        }
    }

    fn pulse(&self, j: usize) -> f64 {
        // A narrow anticipatory rise avoids a discontinuity at the bar seam.
        let age = (4. * self.beat - j as f64 + 0.5).rem_euclid(16.) - 0.5;
        if age < 0. { ease(1. + age * 2.) } else { 1. - ease(age / 1.65) }
    }
}

fn enamel(d: &mut Canvas<'_>, x: f64, y: f64, w: f64, h: f64, r: f64, stops: &[(f32, &str)]) {
    d.c.begin_path();
    d.c.rounded_rect(x, y, w, h, r);
    d.c.fill_linear_gradient(stops, x, y, x, y + h);
}

fn ground(d: &mut Canvas<'_>, s: &Scene) {
    enamel(d, 0., 0., 1440., 810., 0., &[
        (0., "#080910"), (0.36, "#171525"), (0.64, "#141422"), (1., "#060910")
    ]);
    // Concentric projection lines make the four musical planes readable
    // when the keys lift. Their vanishing point follows the orbit control.
    let p = s.phase;
    let cx = 720. + 124. * s.orbit + 38. * p.sin();
    let cy = 397. + 31. * (2. * p).cos();
    d.c.set_global_alpha(0.35);
    for j in -9..=9 {
        let delta = 142. * j as f64;
        d.path("#39304a", &[(cx + delta, 0.), (cx, cy), (cx + delta, 810.)], 0.82);
    }
    for i in 1..=8 {
        let q = (i as f64 / 8.).powi(2);
        for y in [cy * (1. - q), cy + q * (810. - cy)] {
            d.rect("#39304a", 0., y, 1440., 0.8, 0.);
        }
    }
    d.c.set_global_alpha(1.);
    // The top trace samples the actual stereo master, not the analytic wave.
    let pts: [_; 144] = std::array::from_fn(|i| {
        let u = i as f64 / 143.;
        (169. + 1102. * u, 58. + (PI * u).sin() * s.scope[i] * (21. + 31. * s.energy))
    });
    d.c.set_global_alpha(0.18);
    d.path(VOICES[2], &pts, 6.);
    d.c.set_global_alpha(0.78);
    d.path(VOICES[2], &pts, 1.4);
    d.c.set_global_alpha(1.);
    for j in 0..4 {
        let x = 45. + 16. * j as f64;
        let h = 18. + 9. * (s.beat * TAU - j as f64 * PI * 0.5).cos();
        d.path(VOICES[j], &[(x - 5., 58. + h / 2.), (x + 4., 58. - h / 2.)], 7.);
    }
}

fn strand(d: &mut Canvas<'_>, s: &Scene, k: usize) {
    let color = VOICES[k];
    let mut ribbon = [(0., 0.); 121];
    let mut opacity: f64 = 0.;
    let phase = (s.beat * 8.).floor() as usize;
    for (i, point) in ribbon.iter_mut().enumerate() {
        let p = s.point(k, i as f64 / 8.);
        *point = (p.x, p.y);
        let [_, _, wave, helix] = p.w;
        opacity += (wave + helix) / 121.;
        if i % 8 == 0 { continue; }
        if wave > 0.01 && i % 2 == 0 {
            let sound = s.scope[i];
            let glyph = if sound.abs() > 0.42 { "#" } else {
                [".", ":", "+", "*", "=", ":", "~", "/"][(phase + i / 2 + k) % 8]
            };
            d.c.set_global_alpha(wave * (0.55 + 0.4 * sound.abs()));
            d.mid(glyph, p.x, p.y, (19. + 9. * sound.abs()) as i32, color);
        }
        if helix > 0.01 {
            let front = 0.5 + 0.5 * p.z;
            let turn = i as f64 * 2.4 + k as f64 * 0.54 + 8. * s.phase;
            let radius = (8. + 32. * s.energy) * (1. + s.scope[i] * 0.8);
            d.c.set_global_alpha(helix * (0.24 + 0.73 * front));
            d.dot(color, p.x, p.y, 0.9 + 1.8 * front);
            if i % 2 == 0 {
                d.dot(color, p.x + radius * turn.sin(), p.y + radius * turn.cos(), 0.65 + front);
            }
        }
    }
    if opacity > 0.01 {
        d.c.set_global_alpha(opacity * 0.08);
        d.path(color, &ribbon, 9. + s.peak * 5.);
        d.c.set_global_alpha(opacity * 0.41);
        d.path(color, &ribbon, 1.25);
    }
    d.c.set_global_alpha(1.);
}

#[derive(Clone, Copy)]
struct Key {
    point: Point,
    k: usize,
    j: usize,
    velocity: u8,
}

impl Key {
    fn rain(self, d: &mut Canvas<'_>, s: &Scene) {
        let Point { x, y, w, .. } = self.point;
        if w[1] < 0.01 { return; }
        let tick = (s.beat * 4. + self.j as f64 * 0.13).rem_euclid(16.);
        let col = VOICES[self.k];
        let offset = self.j * 17 + self.k * 11;
        for i in 1..=4 {
            let dz = i as f64 - tick.fract();
            let token = TOKENS[(offset + i + tick as usize) % 16];
            d.c.set_global_alpha(w[1] * (0.75 - dz * 0.16) * ease(dz));
            d.mid(token, x, y - 16. - dz * 21., 16, col);
        }
        d.c.set_global_alpha(0.35 * w[1]);
        d.rect(col, x - 21., y - 94., 1., 110., 0.);
        d.c.set_global_alpha(1.);
    }

    fn bounds(self, pulse: f64) -> Rect {
        let Point { x, y, z, w: [key, code, wave, helix] } = self.point;
        let width = 64. * key + 40. * code + 38. * wave + (32. + 6. * z) * helix;
        let height = 88. * key + 43. * code + 38. * wave + (32. + 6. * z) * helix;
        let travel = (6. + self.velocity as f64 * 1.5) * key * pulse;
        Rect::new(x - width / 2., y - height / 2. + travel, width, height)
    }

    fn draw(self, d: &mut Canvas<'_>, s: &Scene) {
        let Point { x, z, w: [key, code, wave, helix], .. } = self.point;
        let flash = s.pulse(self.j);
        let rect = self.bounds(flash);
        let y = rect.center_y();
        let hot = d.hit(Action::Pad(self.k, self.j), rect.x, rect.y, rect.width, rect.height);
        let active = self.velocity > 0;
        let accent = self.velocity > 1;
        let col = VOICES[self.k];
        let light = if hot { PAPER } else { col };
        let face = if hot || (active && flash > 0.65) { PAPER } else { light };
        let bloom = if hot { 1. } else { flash * if active { 1. } else { 0.42 } };
        if key > 0.01 {
            let (left, top, w, h) = (rect.x, rect.y, rect.width, rect.height);
            let lip = key * (11. - 6. * flash);
            let radius = 6. + 6. * (1. - key);
            d.c.set_global_alpha(key);
            d.rect(BLACK, left - 3., top - 4., w + 6., h + lip + 8., radius + 3.);
            d.rect(if active { "#744739" } else { "#202331" }, left, top + lip, w, h, radius);
            if active || hot {
                d.rect(face, left, top, w, h, radius);
                d.c.set_global_alpha(key * if accent || hot { 0.08 } else { 0.30 });
                d.rect(BLACK, left, top, w, h, radius);
            } else {
                enamel(d, left, top, w, h, radius, &[
                    (0., "#676878"), (0.09, "#444554"), (0.72, "#242834"), (1., "#3d3f51"),
                ]);
            }
            d.c.set_global_alpha(key * 0.64);
            d.rect(if active { PAPER } else { "#9da1b3" }, left + 6., top + 2., w - 12., 1.4, 0.);
            let ink = if active || hot { BLACK } else { "#d5d4de" };
            d.mid(HEX[self.j], left + 11., top + 13., 11, ink);
            d.c.set_global_alpha(key);
            let led = if active || hot { BLACK } else { light };
            d.rect(led, x - 7., top + h - 12., 14., 3., 1.5);
            if accent { d.rect(led, x - 7., top + h - 17., 14., 2., 1.); }
        }
        let front = 0.5 + 0.5 * z;
        let radius = (9. + 5. * z + 4. * bloom) * helix;
        if helix > 0.01 {
            d.c.set_global_alpha(helix * (0.28 + 0.71 * front));
            d.dot(if active { light } else { BLACK }, x, y, radius + 1.);
            if !active {
                d.c.begin_path();
                d.c.arc(x, y, radius + 1., 0., TAU);
                d.c.set_stroke_color(light);
                d.c.set_stroke_width(1.7);
                d.c.stroke();
            }
            if accent { d.dot(PAPER, x - radius * 0.25, y - radius * 0.25, radius * 0.44); }
        }
        if code + wave > 0.01 {
            d.c.set_global_alpha((code + wave) * if active || hot { 0.95 } else { 0.36 });
            d.rect(if active || hot { face } else { BLACK }, x - 17., y - 17., 34., 34., 3. + 13. * wave);
        }
        if bloom > 0.01 || helix > 0.01 {
            d.c.set_global_alpha(0.08 * helix + 0.19 * bloom);
            d.dot(light, x, y, (24. + 12. * s.energy + 7. * bloom) * (1. + 0.15 * z));
        }
        let glyph = match self.velocity { 0 => ".", 1 => "x", _ => "X" };
        if helix < 0.99 {
            d.c.set_global_alpha(1. - helix);
            let font = (27. + 3. * key + 3. * bloom) as i32;
            d.mid(glyph, x, y - if active { 1. } else { 7. }, font, if active || hot { BLACK } else { light });
        }
        d.c.set_global_alpha(1.);
    }
}

fn rail(d: &mut Canvas<'_>, k: usize, x: f64, value: f64, color: &str, name: &str) {
    let hot = d.hit(Action::Deck(Op::Live(k)), x - 30., 248., 60., 286.);
    let col = if hot { PAPER } else { color };
    d.mid(name, x, 216., 12, col);
    for j in 0..=24 {
        let v = j as f64 / 24.;
        let reach = if j % 6 == 0 { 19. } else { 10. };
        d.rect(if v <= value { col } else { "#4a495b" }, x - reach, 533. - 286. * v, 2. * reach, 1.5, 0.);
    }
    d.rect(BLACK, x - 4., 242., 8., 298., 4.);
    if value > 0. { d.rect(col, x - 1., 534. - 286. * value, 2., 286. * value, 1.); }
    let y = 534. - 286. * value;
    enamel(d, x - 23., y - 10., 46., 20., 4., &[
        (0., "#e1ddc8"), (0.32, "#5a5260"), (0.53, "#110f1b"), (1., "#5d5963"),
    ]);
    d.rect(col, x - 20., y - 1., 40., 2., 1.);
}

fn transport(d: &mut Canvas<'_>, s: &Scene, playing: bool) {
    let over = d.hit(Action::Play, 1337., 27., 62., 62.);
    let ink = if over { VOICES[0] } else { PAPER };
    if playing {
        for x in [1358., 1371.] { d.rect(ink, x, 46., 7., 24., 1.); }
    } else {
        d.path(ink, &[(1359., 44.), (1381., 58.), (1359., 72.)], 0.);
    }
    for j in 0..16 {
        let x = 160. + 70. * j as f64;
        let over = d.hit(Action::Deck(Op::Step(j)), x, 735., 70., 45.);
        let pulse = s.pulse(j);
        let y = 760. - 4. * pulse;
        let col = if over { PAPER } else if pulse > 0.1 { VOICES[j / 4] } else { "#4d4d61" };
        d.rect(col, x + 3., y, 64., 2. + 4. * pulse, 1.);
        if j % 4 == 0 { d.rect(VOICES[j / 4], x + 3., y - 10., 9., 4., 0.); }
    }
}

pub(super) fn draw(d: &mut Canvas<'_>, s: &Studio, shot: &Shot) {
    let orbit = s.live_param(8);
    let energy = s.live_param(9);
    let scene = Scene::new(s.time.beat(s.frame), orbit, energy, s.mix.peaks[s.frame as usize] as f64,
        s.mix.scope(s.frame, s.time.hop()));
    d.c.save();
    d.c.begin_path();
    d.c.rect(0., 0., 1440., 810.);
    d.c.clip();
    ground(d, &scene);
    let mut keys: [Key; 64] = std::array::from_fn(|i| {
        let (k, j) = (i / 16, i % 16);
        Key { point: scene.point(k, j as f64), k, j, velocity: shot.cells[k][j] }
    });
    if scene.beat >= 4. {
        for k in 0..4 { strand(d, &scene, k); }
    }
    for key in &keys { key.rain(d, &scene); }
    // Register the frontmost action last, exactly as its face is painted.
    keys.sort_unstable_by(|a, b| a.point.z.total_cmp(&b.point.z)
        .then(a.k.cmp(&b.k)).then(a.j.cmp(&b.j)));
    for key in keys { key.draw(d, &scene); }
    rail(d, 8, 53., orbit, VOICES[3], "ORBIT");
    rail(d, 9, 1387., energy, VOICES[1], "ENERGY");
    transport(d, &scene, s.playing);
    d.c.restore();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loop_repeats_and_all_moving_pad_targets_stay_inside_the_stage() {
        for orbit in [0., 0.5, 1.] {
            for i in 0..256 {
                let t = i as f64 / 16.;
                let a = Scene::new(t, orbit, 1., 1., [1.; 144]);
                let b = Scene::new(t + 16., orbit, 1., 1., [1.; 144]);
                for k in 0..4 {
                    for j in 0..16 {
                        let p = a.point(k, j as f64);
                        let q = b.point(k, j as f64);
                        assert_eq!((p.x, p.y, p.z), (q.x, q.y, q.z));
                        let key = Key { k, j, point: p, velocity: 2 };
                        let rect = key.bounds(a.pulse(j));
                        assert!(rect.x >= 0. && rect.right() <= 1440.);
                        assert!(rect.y >= 0. && rect.bottom() <= 810.);
                    }
                }
            }
        }
    }
}
