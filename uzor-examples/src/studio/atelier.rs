//! Two self-contained instruments. The sampler reads the assigned stereo
//! PCM and the synth uses the same note and dynamics controls as the desk.
use super::*;
use super::super::{bank, machines};
use std::f64::consts::{PI, TAU};
use uzor::render::{TextAlign, TextBaseline};

const IVORY: &str = "#fff8e6";
const NICKEL: &str = "#797c78";
const DARK: &str = "#192326";
const BRASS: &str = "#ebc388";
const FELT: &str = "#163430";

fn tint(a: &str, b: &str, amount: f64) -> String {
    let rgb = |s: &str| u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0);
    let (a, b) = (rgb(a), rgb(b));
    let channel = |shift: u32| {
        let c = ((a >> shift) & 255) as f64;
        (c + amount * (((b >> shift) & 255) as f64 - c)).round() as u8
    };
    format!("#{:02x}{:02x}{:02x}", channel(16), channel(8), channel(0))
}

struct Finish {
    backdrop: String,
    paper: String,
    hit: String,
    signal: String,
    ink: String,
}

impl Finish {
    fn new(s: &Studio, wood: bool) -> Self {
        // Preserve the instrument material even when a director's dark ink
        // and light paper are reversed. Only accept six-digit sRGB swatches.
        let swatch = |k: usize, base: &str, amount| {
            let code = s.score["director"]["palette"][k].as_str().filter(|v| {
                v.len() == 7 && v.starts_with('#') && v[1..].bytes().all(|c| c.is_ascii_hexdigit())
            });
            code.map_or_else(|| base.to_owned(), |v| tint(base, v, amount))
        };
        Self {
            backdrop: swatch(0, if wood { "#312a29" } else { "#607b82" }, 0.6),
            paper: swatch(1, if wood { "#f8e9c9" } else { "#edebe2" }, 0.15),
            hit: swatch(2, if wood { "#f69357" } else { "#ff8351" }, 0.58),
            signal: swatch(3, if wood { "#a4f5c0" } else { "#99f2dc" }, 0.4),
            ink: swatch(4, DARK, 0.15),
        }
    }
}

fn enamel(d: &mut Canvas<'_>, r: Rect, radius: f64, stops: &[(f32, &str)]) {
    d.c.begin_path();
    d.c.rounded_rect(r.x, r.y, r.width, r.height, radius);
    d.c.fill_linear_gradient(stops, r.x, r.y, r.x, r.bottom());
}

fn disc(d: &mut Canvas<'_>, x: f64, y: f64, r: f64, stops: &[(f32, &str)]) {
    d.c.begin_path();
    d.c.arc(x, y, r, 0., TAU);
    d.c.fill_linear_gradient(stops, x - r * 0.55, y - r, x + r * 0.55, y + r);
}

fn mono(d: &mut Canvas<'_>, text: &str, x: f64, y: f64, size: i32, color: &str) {
    d.c.set_font(&format!("{size}px \"JetBrains Mono\""));
    d.c.set_text_align(TextAlign::Left);
    d.c.set_text_baseline(TextBaseline::Middle);
    d.c.set_fill_color(color);
    d.c.fill_text(text, x, y);
}

fn table(d: &mut Canvas<'_>, f: &Finish) {
    let high = tint(&f.backdrop, "#f5eadc", 0.21);
    let dark = tint(&f.backdrop, "#101419", 0.58);
    d.c.begin_path();
    d.c.rect(0., 0., 1440., 810.);
    d.c.fill_radial_gradient(277., 49., 1260., &[(0., &high), (0.63, &f.backdrop), (1., &dark)],
        0., 0., 1440., 810.);
    // The full-size feed is also mounted in miniature, so these concentric
    // shadow edges use no offscreen bitmap, filter or resolution-specific blur.
    d.c.save();
    d.c.set_global_alpha(0.068);
    for i in 0..15 {
        let z = i as f64 * 2.8;
        d.rect("#050812", 74. - z, 63. - 0.4 * z, 1310. + 2. * z, 714. + z, 35. + z);
    }
    d.c.restore();
}

fn screw(d: &mut Canvas<'_>, x: f64, y: f64, gold: bool) {
    d.dot("#131818", x, y + 1., 8.);
    disc(d, x, y, 7., &[(0., IVORY), (0.45, if gold { BRASS } else { "#a6aaac" }), (1., "#3d3f3c")]);
    let a = (x + y) * 0.031;
    let (dx, dy) = (4.8 * a.cos(), 4.8 * a.sin());
    d.path(DARK, &[(x - dx, y - dy), (x + dx, y + dy)], 2.1);
}

fn rocker(d: &mut Canvas<'_>, r: Rect, a: Action, label: &str, on: bool, color: &str) {
    let over = d.hit(a, r.x, r.y, r.width, r.height);
    let top = if on { r.y + 3. } else { r.y };
    d.rect("#161d20", r.x - 2., r.y - 2., r.width + 4., r.height + 5., 8.);
    d.rect("#454548", r.x, r.y + 3., r.width, r.height - 2., 6.);
    let (light, fill, bottom, text) = if on || over {
        ("#fff0c8", color, color, DARK)
    } else {
        ("#737978", "#343c3e", "#252b2b", IVORY)
    };
    enamel(d, Rect::new(r.x, top, r.width, r.height - 4.), 5.,
        &[(0., light), (0.09, fill), (0.89, bottom), (1., "#202422")]);
    d.mid(label, r.center_x(), top + r.height * 0.5 - 2., 16, text);
}

fn dial_value(s: &Studio, k: usize) -> f64 {
    match s.drag {
        Some((Action::Deck(Op::Dial(i)), v)) if k == i => v,
        _ => s.mix.knobs[s.frame as usize][k],
    }
}

fn dial_text(k: usize, v: f64) -> String {
    match k {
        0 => format!("{:.2}", 4.8 * v),
        1 => format!("{:.0} ms", 45. + 950. * v * v),
        2 => format!("{:.0}%", 100. * v),
        _ => format!("{:+.1} dB", (v - 0.5) * 24.),
    }
}

fn knob(d: &mut Canvas<'_>, s: &Studio, f: &Finish, op: Op, x: f64, y: f64, wood: bool) {
    let (name, value, label) = match op {
        Op::Dial(k) => {
            let v = dial_value(s, k);
            (["INDEX", "RELEASE", "LEVEL", "LOW", "MID", "HIGH"][k], v, dial_text(k, v))
        }
        Op::Live(k) => {
            let v = s.live_param(k);
            let u = machines::units(k, v as f32);
            match k {
                0 => ("TUNE", v, format!("{u:+.1} st")),
                1 => ("DECAY", v, format!("× {u:.2}")),
                3 => ("DRIVE", v, format!("{u:.0}%")),
                4 => ("THRESHOLD", v, format!("{u:.1} dB")),
                5 => ("RATIO", v, format!("{u:.1}:1")),
                _ => return,
            }
        }
        _ => return,
    };
    let r = if wood { 42. } else { 51. };
    let over = d.hit(Action::Deck(op), x - r * 1.4, y - r * 1.4, r * 2.8, r * 2.8);
    let ink = if wood { IVORY } else { &f.ink };
    let scale = if wood { "#9aa993" } else { "#777d7c" };
    d.mid(name, x, y - r * 1.65, 16, ink);
    d.mid(&label, x, y + r * 1.4, 17, if wood { BRASS } else { ink });
    let edge = |v: f64, radius: f64| {
        let a = PI * (0.76 + 1.48 * v);
        (x + radius * r * a.cos(), y + radius * r * a.sin())
    };
    for n in 0..=24 {
        let u = n as f64 / 24.;
        let big = n % 6 == 0;
        d.path(if big { ink } else { scale }, &[edge(u, 1.13), edge(u, if big { 1.37 } else { 1.27 })],
            if big { 2.6 } else { 1.4 });
    }
    d.c.save();
    d.c.set_global_alpha(0.14);
    for i in 1..=6 {
        let v = i as f64;
        d.dot("#121715", x + v * 0.82, y + 3. + v * 1.12, r + v * 0.45);
    }
    d.c.restore();
    d.dot(if over { &f.hit } else { DARK }, x, y, r + 2.);
    if wood {
        disc(d, x, y, r, &[(0., "#ffeab8"), (0.38, "#c98f56"), (0.72, "#f0d7a1"), (1., "#56381f")]);
        disc(d, x, y, 0.9 * r, &[(0., "#5d5547"), (0.45, "#2c2d2a"), (1., "#121619")]);
        disc(d, x, y, 0.7 * r, &[(0., IVORY), (0.67, "#dbc594"), (1., "#a2784d")]);
        d.path("#291c13", &[edge(value, 0.21), edge(value, 0.68)], 5.);
        d.path(IVORY, &[edge(value, 0.72), edge(value, 0.99)], 4.5);
    } else {
        disc(d, x, y, r, &[(0., "#697076"), (0.19, "#363f42"), (0.7, "#272d31"), (1., "#0d1010")]);
        for i in 0..44 {
            let a = TAU * i as f64 / 44.;
            let rib = |v: f64| (x + v * r * a.cos(), y + v * r * a.sin());
            d.path("#11171a", &[rib(0.84), rib(0.99)], 2.4);
        }
        disc(d, x, y, 0.84 * r, &[(0., "#fdfcf4"), (0.39, "#a9afb0"), (0.7, "#737c80"), (1., "#d6d7ce")]);
        disc(d, x, y, 0.76 * r, &[(0., "#535d60"), (1., "#23272a")]);
        d.path(&f.hit, &[edge(value, 0.37), edge(value, 0.82)], 6.);
        d.path(IVORY, &[edge(value, 0.37), edge(value, 0.75)], 2.);
    }
}

// Scan a bounded number of points per column. Source length may be eight
// seconds and the display must remain cheap inside a nested stage.
fn one_shot(wav: &[[f32; 2]], columns: usize) -> Vec<[f32; 2]> {
    let count = columns.min(wav.len());
    (0..count).map(|i| {
        let span = &wav[i * wav.len() / count..(i + 1) * wav.len() / count];
        let stride = span.len().div_ceil(12);
        let mut range = [0_f32; 2];
        for pair in span.iter().step_by(stride).chain(span.last()) {
            range[0] = range[0].min(pair[0]).min(pair[1]);
            range[1] = range[1].max(pair[0]).max(pair[1]);
        }
        range
    }).collect()
}

fn wave_screen(d: &mut Canvas<'_>, s: &Studio, shot: &Shot, f: &Finish) {
    let k = s.deck.voice;
    let step = s.time.step(s.frame) as usize;
    let base = step / 16 * 16;
    let (bins, name, cursor, description) = if let Some(wav) = s.mix.assigned(k).filter(|x| !x.is_empty()) {
        let at = (0..=step % 16).rev().find(|&j| shot.cells[k][j] != 0)
            .map(|j| s.time.sample((base + j) as f64 / 4.) as usize);
        let position = at.map(|start| s.sample().saturating_sub(start) as f64 / wav.len() as f64);
        (one_shot(wav, 260), bank::label(&s.score, k), position.filter(|&u| u < 1.),
            format!("48 kHz   /   {:.0} ms", wav.len() as f64 / 48.))
    } else {
        let a = s.time.sample(base as f64 / 4.);
        let b = s.time.sample((base + 16) as f64 / 4.).min(s.length());
        let position = (s.sample() as u32).saturating_sub(a) as f64 / b.saturating_sub(a).max(1) as f64;
        (s.mix.detail(&s.score, &s.time, 0, a, b, 260), "DRUM BUS".to_owned(),
            Some(position.clamp(0., 1.)), "48 kHz   /   STEREO".to_owned())
    };
    d.rect("#fffdf4", 748., 133., 588., 200., 14.);
    enamel(d, Rect::new(748., 130., 588., 200.), 13.,
        &[(0., "#14191b"), (0.32, "#5b6466"), (0.95, "#31383b"), (1., "#6d7575")]);
    enamel(d, Rect::new(755., 137., 574., 186.), 8.,
        &[(0., "#152825"), (0.18, "#163737"), (0.87, "#0b2427"), (1., "#08161a")]);
    mono(d, &clip(&name, 24), 774., 164., 22, &f.signal);
    d.end(&description, 1311., 165., 15, "#9fbdac");
    for i in 0..=16 { d.rect("#25484a", 775. + i as f64 * 33.25, 192., 1., 102., 0.); }
    for y in [192., 217., 244., 271., 294.] { d.rect("#285051", 775., y, 532., 1., 0.); }
    let peak = bins.iter().fold(0.25_f64, |m, p| m.max(f64::from(p[1].max(-p[0]))));
    let dx = 532. / bins.len().max(1) as f64;
    let after = tint(&f.signal, "#18494c", 0.26);
    for (i, p) in bins.iter().enumerate() {
        let u = i as f64 / bins.len() as f64;
        let x = 775. + i as f64 * dx;
        let y = 244. - 49. * f64::from(p[1].max(0.)) / peak;
        let h = 244. - 49. * f64::from(p[0].min(0.)) / peak - y;
        let color = if cursor.is_some_and(|head| u > head) { &after } else { &f.signal };
        d.rect(color, x, y, (dx - 0.5).max(1.), h.max(1.), 0.);
    }
    if let Some(u) = cursor {
        let x = 775. + 532. * u;
        d.rect(&f.hit, x - 1., 188., 2., 112., 0.);
        d.path(IVORY, &[(x - 6., 186.), (x + 6., 186.), (x, 194.)], 0.);
    }
}

fn pad(d: &mut Canvas<'_>, f: &Finish, k: usize, j: usize, vel: u8, current: bool, enabled: bool) {
    let x = 116. + (j % 4) as f64 * 149.;
    let y = 147. + (3 - j / 4) as f64 * 142.;
    let hot = enabled && d.hit(Action::Pad(k, j), x, y, 136., 129.);
    let active = enabled && vel > 0;
    let pressed = active && current;
    let top = y + if pressed { 5. } else { 0. };
    let skin = if !enabled { "#676e70" } else if hot { IVORY }
        else if vel == 2 { &f.hit } else if active { &f.signal }
        else if current { "#d8d8d0" } else { "#afb3b1" };
    let light = tint(skin, "#fffef3", if active { 0.5 } else { 0.26 });
    let edge = tint(skin, "#17242a", 0.36);
    let outer = if pressed { IVORY } else if current { &f.hit } else { "#212729" };
    d.rect(outer, x - 4., y - 3., 144., 137., 16.);
    d.rect("#101719", x - 1., y, 138., 132., 14.);
    d.rect(&edge, x, y + 6., 136., 121., 13.);
    enamel(d, Rect::new(x, top, 136., 119.), 13.,
        &[(0., &light), (0.19, skin), (0.9, skin), (1., &edge)]);
    d.c.begin_path();
    d.c.rounded_rect(x + 5., top + 5., 126., 107., 10.);
    d.c.fill_radial_gradient(x + 51., top + 27., 124., &[(0., &light), (0.75, skin), (1., &edge)],
        x + 5., top + 5., 126., 107.);
    if !enabled { return; }
    let engraving = if active { &f.ink } else { "#545c5f" };
    mono(d, &format!("{:02}", j + 1), x + 15., top + 21., 18, engraving);
    if active || current {
        d.dot(engraving, x + 112., top + 21., 6.);
        d.dot(if current { IVORY } else { skin }, x + 112., top + 20., 3.5);
    }
    for i in 0..vel {
        let py = top + 94. - i as f64 * 9.;
        d.rect(engraving, x + 47., py, 42., 4., 1.5);
    }
}

pub(super) fn pads(d: &mut Canvas<'_>, s: &Studio, shot: &Shot) {
    let f = Finish::new(s, false);
    let step = s.time.step(s.frame) as usize;
    let row = s.deck.voice;
    let count = model::list(&s.score["bank"]).len();
    table(d, &f);
    enamel(d, Rect::new(62., 32., 1316., 740.), 46., &[
        (0., "#787f80"), (0.78, "#a9aaa5"), (0.94, "#767f82"), (0.97, "#555d60"), (1., "#30383d"),
    ]);
    d.rect("#a5a9a7", 63., 34., 1314., 724., 43.);
    let lower = tint(&f.paper, "#817d73", 0.24);
    enamel(d, Rect::new(62., 28., 1316., 718.), 42., &[
        (0., "#fffef6"), (0.025, &f.paper), (0.64, &f.paper), (0.949, &lower), (0.988, &f.paper), (1., "#888d8c"),
    ]);
    for x in [87., 1353.] {
        for y in [57., 717.] { screw(d, x, y, false); }
    }
    for i in 0..4 {
        let x = 122. + (i % 2) as f64 * 20.;
        let y = 61. + (i / 2) as f64 * 20.;
        d.rect(if i == 1 { &f.hit } else { &f.ink }, x, y, 17., 17., 3.);
    }
    d.label("UZOR", 181., 80., 32, &f.ink);
    d.rect(NICKEL, 299., 61., 1.5, 37., 0.);
    d.label("SAMPLE PAD", 321., 80., 20, &f.ink);
    mono(d, &format!("{} WAV", count), 611., 82., 16, &f.ink);
    mono(d, &format!("{} BPM   /   {:02}.{:02}", s.score["bpm"], step / 16 + 1, step % 16 + 1), 753., 82., 20, &f.ink);
    rocker(d, Rect::new(1049., 57., 141., 48.), Action::Deck(Op::Focus(43)), "FM KEYS", false, &f.signal);
    rocker(d, Rect::new(1206., 57., 126., 48.), Action::Play,
        if s.playing { "PAUSE" } else { "PLAY" }, true, &f.hit);
    d.rect("#fffdf6", 96., 132., 622., 594., 24.);
    enamel(d, Rect::new(96., 128., 622., 593.), 24.,
        &[(0., "#0e1518"), (0.032, "#343d41"), (0.75, "#30363a"), (1., "#454b4d")]);
    for j in 0..16 {
        let beat = (step / 16 * 16 + j) as f64 / 4.;
        pad(d, &f, row, j, shot.cells[row][j], step % 16 == j, s.time.frame(beat) < s.time.frames);
    }
    wave_screen(d, s, shot, &f);
    for (k, track) in TRACKS.iter().enumerate() {
        let y = 347. + k as f64 * 45.;
        let name = s.score["rowLabels"][k].as_str().unwrap_or(track);
        rocker(d, Rect::new(751., y, 138., 36.), Action::Deck(Op::Voice(k)),
            &clip(&name.to_uppercase(), 9), row == k, &f.hit);
        let over = count > 0 && d.hit(Action::Kit(k), 903., y - 1., 430., 39.);
        d.rect(if over { IVORY } else if k == row { "#efefe7" } else { "#cecec6" }, 903., y, 430., 36., 5.);
        let file = bank::label(&s.score, k);
        mono(d, &clip(&file, 30), 916., y + 18., 16, &f.ink);
        if count > 0 {
            d.end("NEXT", 1290., y + 18., 13, &f.ink);
            d.path(&f.ink, &[(1304., y + 12.), (1310., y + 18.), (1304., y + 24.)], 2.2);
        }
    }
    for x in [753., 1130.] { d.rect(NICKEL, x, 540., 201., 1., 0.); }
    d.mid("SAMPLE SHAPE", 1042., 540., 15, &f.ink);
    for (j, k) in [0, 1, 3].into_iter().enumerate() {
        knob(d, s, &f, Op::Live(k), 842. + j as f64 * 199., 642., false);
    }
}

fn walnut(d: &mut Canvas<'_>, r: Rect, vertical: bool) {
    d.c.save();
    d.c.begin_path();
    d.c.rounded_rect(r.x, r.y, r.width, r.height, 15.);
    d.c.clip();
    d.c.begin_path();
    d.c.rect(r.x, r.y, r.width, r.height);
    let (a, b) = if vertical { (r.right(), r.y) } else { (r.x, r.bottom()) };
    d.c.fill_linear_gradient(&[
        (0., "#321911"), (0.06, "#94512f"), (0.12, "#be784a"), (0.25, "#935333"),
        (0.72, "#6e321f"), (0.94, "#421f17"), (1., "#1d1210"),
    ], r.x, r.y, a, b);
    // Flow along the timber instead of repeating a texture tile.
    for i in 0..40 {
        let v = i as f64 / 39.;
        let points: [_; 55] = std::array::from_fn(|j| {
            let u = j as f64 / 54.;
            let f = u * TAU + v * 3.;
            let t = v + 0.063 * (f * 0.81).sin() + 0.027 * (f * 2.8 + v).cos()
                + 0.018 * (v * 78. + u * 7.).sin();
            let (x, y) = if vertical { (t, u) } else { (u, t) };
            (r.x + r.width * x, r.y + r.height * y)
        });
        d.c.set_global_alpha(0.13 + (i % 5) as f64 * 0.038);
        d.path(if i % 3 == 0 { "#f0ac71" } else { "#341714" }, &points, 0.8 + (i % 4) as f64 * 0.35);
    }
    d.c.restore();
}

fn fm_screen(d: &mut Canvas<'_>, s: &Studio, shot: &Shot, f: &Finish) {
    enamel(d, Rect::new(611., 143., 316., 151.), 15.,
        &[(0., "#a77a4b"), (0.26, "#edcb88"), (0.75, "#704422"), (1., "#f6d29a")]);
    d.rect("#081618", 614., 146., 310., 145., 12.);
    enamel(d, Rect::new(619., 151., 300., 135.), 11.,
        &[(0., "#122c25"), (0.61, "#1a392e"), (1., "#122922")]);
    for i in 0..=10 { d.rect("#294c3d", 633. + i as f64 * 25., 196., 1., 75., 0.); }
    for i in 0..=4 { d.rect("#294c3d", 633., 196. + i as f64 * 18.5, 250., 1., 0.); }
    let at = s.sample() as u32;
    let end = at.saturating_add(740).min(s.length());
    let signal = s.mix.detail(&s.score, &s.time, 3, at, end, 150);
    let length = signal.len().saturating_sub(1).max(1) as f64;
    let trace = signal.iter().enumerate().map(|(i, v)| {
        let level = (v[0] + v[1]) as f64 * 0.5;
        (633. + 250. * i as f64 / length, 233. - (level * 179.).clamp(-37., 37.))
    }).collect::<Vec<_>>();
    d.path("#285b46", &trace, 6.);
    d.path(&f.signal, &trace, 2.);
    mono(d, "LEAD  /  FM", 634., 175., 15, &f.signal);
    mono(d, &format!("GAIN {:3.0}%", shot.trims[3] * 100.), 792., 175., 15, &f.signal);
    let power = s.mix.levels[s.frame as usize][3];
    for i in 0..12 {
        let c = if power * 12. <= i as f32 { "#294c3d" } else if i > 9 { &f.hit } else { &f.signal };
        d.rect(c, 895., 267. - i as f64 * 6.4, 9., 4.5, 0.);
    }
}

fn master_eq(d: &mut Canvas<'_>, s: &Studio, f: &Finish) {
    enamel(d, Rect::new(1054., 485., 235., 211.), 9.,
        &[(0., "#0e1e1e"), (0.5, "#273f37"), (1., "#122620")]);
    d.mid("MASTER    EQ", 1172., 506., 14, BRASS);
    for j in 0..3 {
        let x = 1095. + j as f64 * 77.;
        let hot = d.hit(Action::Deck(Op::Dial(j + 3)), x - 30., 548., 60., 107.);
        let v = dial_value(s, j + 3);
        d.mid(["LOW", "MID", "HIGH"][j], x, 533., 14, IVORY);
        d.rect("#050e11", x - 4., 548., 8., 107., 4.);
        for n in 0..=8 {
            let y = 548. + n as f64 * 107. / 8.;
            let w = if n % 4 == 0 { 14. } else { 6. };
            d.rect(if n == 4 { BRASS } else { "#788c79" }, x + 8., y, w, 1.2, 0.);
        }
        let y = 655. - v * 107.;
        d.rect("#0c1715", x - 19., y - 9., 38., 25., 4.);
        enamel(d, Rect::new(x - 18., y - 11., 36., 22.), 3.,
            &[(0., IVORY), (0.35, &f.paper), (0.85, "#c8ac7b"), (1., "#654629")]);
        d.rect(if hot { &f.hit } else { DARK }, x - 17., y - 1., 34., 3., 0.);
        d.mid(&dial_text(j + 3, v), x, 678., 13, IVORY);
    }
}

fn dynamics(d: &mut Canvas<'_>, s: &Studio, f: &Finish) {
    d.rect("#4f6454", 160., 308., 1120., 1., 0.);
    d.label("BUS", 163., 346., 16, BRASS);
    for (k, name) in ["BYPASS", "FET", "OPTICAL", "VCA"].into_iter().enumerate() {
        rocker(d, Rect::new(230. + 112. * k as f64, 328., 101., 40.),
            Action::Deck(Op::CompMode(k)), name, s.live_comp() == k, &f.hit);
    }
    let gr = s.live_reduction().max(0.);
    d.label("REDUCTION", 717., 346., 15, BRASS);
    for i in 0..24 {
        let x = 841. + i as f64 * 14.;
        let c = if (i as f32) >= gr { "#0d1d19" } else if i < 9 { &f.signal } else { &f.hit };
        d.rect(c, x, 335., 10., 21., 2.);
    }
    d.end(&format!("{gr:.1} dB"), 1278., 346., 18, IVORY);
    d.rect("#4f6454", 160., 385., 1120., 1., 0.);
}

const KEYS: [&str; 8] = ["D5", "C#5", "B4", "A4", "G4", "F#4", "E4", "D4"];

fn keyboard(d: &mut Canvas<'_>, s: &Studio, f: &Finish) {
    let step = s.time.step(s.frame) as usize;
    let col = step % 16;
    let line = model::notes(&s.score, &s.time, s.frame);
    for (j, &midi) in line.iter().enumerate() {
        let x = 161. + j as f64 * 70.5;
        let slot = (step / 16 * 16 + j) as f64 / 4.;
        let enabled = s.time.frame(slot) < s.time.frames;
        let hot = enabled && d.hit(Action::Deck(Op::Step(j)), x, 395., 62., 74.);
        let current = col == j;
        let text = if !enabled { "#718479" } else if current || hot { IVORY } else { "#c8c0aa" };
        d.mid(&format!("{:02}", j + 1), x + 31., 407., 14, text);
        d.rect("#091411", x, 423., 62., 42., 5.);
        let face = if current { &f.hit } else if hot { &f.paper } else if midi > 0 && enabled {
            &f.signal
        } else { "#33473d" };
        d.rect(face, x + 2., 425., 58., 34., 4.);
        let note = model::NOTES.iter().position(|&n| n == midi);
        let name = note.filter(|_| enabled).map_or("–", |i| KEYS[i]);
        d.mid(name, x + 31., 442., 17, if current || hot || midi > 0 && enabled { DARK } else { text });
    }
    // Eight independently addressable octave keys. Each key changes the
    // currently selected step. Pressing the programmed pitch clears it.
    d.rect("#090e0e", 151., 485., 882., 216., 10.);
    for n in 0..8 {
        let row = 7 - n;
        let x = 159. + 109. * n as f64;
        let sharp = row == 1 || row == 5;
        let selected = line[col] == model::NOTES[row];
        let hot = d.hit(Action::Deck(Op::Note(row, col)), x, 495., 103., 198.);
        let y = 495. + if selected { 8. } else { 0. };
        d.rect(if sharp { "#513d2b" } else { "#967952" }, x, 500., 103., 193., 7.);
        if sharp {
            enamel(d, Rect::new(x, y, 103., 186.), 6., &[
                (0., "#0b1112"), (0.14, "#454641"), (0.27, "#272d2b"),
                (0.87, "#222827"), (0.95, "#383c38"), (1., "#0b1012"),
            ]);
        } else {
            enamel(d, Rect::new(x, y, 103., 186.), 6., &[
                (0., "#967e59"), (0.17, "#dac8a6"), (0.31, &f.paper),
                (0.87, &f.paper), (0.96, IVORY), (1., "#c7ac82"),
            ]);
        }
        d.rect(if sharp { "#6f715f" } else { IVORY }, x + 2., y + 29., 1.3, 134., 0.);
        let lamp = if selected { &f.hit } else if hot { &f.signal }
            else if sharp { "#656c61" } else { "#bba989" };
        if selected || hot { d.rect(lamp, x + 2., y + 1., 99., 10., 2.); }
        d.dot(lamp, x + 51., y + 57., if selected { 8. } else { 4. });
        d.mid(KEYS[row], x + 51., y + 148., 19, if sharp { IVORY } else { DARK });
    }
}

pub(super) fn synth(d: &mut Canvas<'_>, s: &Studio, shot: &Shot) {
    let f = Finish::new(s, true);
    table(d, &f);
    d.rect("#231814", 57., 39., 1326., 735., 28.);
    walnut(d, Rect::new(69., 39., 1301., 72.), false);
    walnut(d, Rect::new(69., 708., 1301., 62.), false);
    enamel(d, Rect::new(117., 49., 1206., 672.), 8., &[
        (0., "#556951"), (0.02, "#314b40"), (0.19, FELT),
        (0.79, "#102623"), (0.96, "#142722"), (1., "#071311"),
    ]);
    d.rect(BRASS, 117., 53., 1206., 2., 0.);
    d.rect("#af8853", 117., 715., 1206., 2., 0.);
    for x in [55., 1307.] {
        walnut(d, Rect::new(x, 26., 78., 749.), true);
        for y in [63., 732.] { screw(d, x + 39., y, true); }
    }
    d.label("Uzor", 161., 88., -44, IVORY);
    d.label("F M    K E Y S", 307., 92., 19, BRASS);
    let step = s.time.step(s.frame);
    mono(d, &format!("{} BPM   /   {:02}.{:02}", s.score["bpm"], step / 16 + 1, step % 16 + 1),
        507., 91., 18, &f.signal);
    if !model::list(&s.score["transcription"]["steps"]).is_empty() {
        let source = s.score["rescore"] == true;
        rocker(d, Rect::new(801., 71., 173., 41.), Action::Deck(Op::Rescore),
            if source { "USE KEYBOARD" } else { "USE SOURCE" }, source, BRASS);
    }
    rocker(d, Rect::new(993., 71., 147., 41.), Action::Deck(Op::Focus(42)), "SAMPLE PAD", false, BRASS);
    rocker(d, Rect::new(1157., 71., 125., 41.), Action::Play,
        if s.playing { "PAUSE" } else { "PLAY" }, true, &f.hit);
    d.rect("#8d956f", 160., 124., 1120., 1., 0.);
    for j in 0..3 { knob(d, s, &f, Op::Dial(j), 225. + j as f64 * 150., 218., true); }
    fm_screen(d, s, shot, &f);
    knob(d, s, &f, Op::Live(4), 1030., 218., true);
    knob(d, s, &f, Op::Live(5), 1202., 218., true);
    dynamics(d, s, &f);
    keyboard(d, s, &f);
    master_eq(d, s, &f);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_stereo_samples_use_both_channels_and_keep_the_final_hit() {
        assert!(one_shot(&[], 260).is_empty());
        let wav = [[0.25, -0.5], [0.1, 0.3], [0., 0.], [-0.75, 0.9]];
        assert_eq!(one_shot(&wav, 2), [[-0.5, 0.3], [-0.75, 0.9]]);
        let mut long = vec![[0.0; 2]; 48_000 * 8];
        long.last_mut().unwrap()[1] = 0.94;
        assert_eq!(one_shot(&long, 260).last(), Some(&[0., 0.94]));
    }
}
