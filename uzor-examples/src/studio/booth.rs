//! Native performance surfaces. All state belongs to Studio. Every frame,
//! including the rotating portrait, can be rendered by seeking straight to it.
use super::*;
use super::super::machines::units;
use std::f64::consts::{PI, TAU};
use uzor::render::{TextAlign, TextBaseline};

const BLACK: &str = "#0e1012";
const IVORY: &str = "#f4edd7";
const HOT: &str = "#ff693c";
const AMBER: &str = "#ffad59";
const INK: &str = "#19191c";
const STEEL: &str = "#a9b5b3";
const AQUA: &str = "#77f7db";

pub(super) fn draw(d: &mut Canvas<'_>, s: &Studio, shot: &Shot, id: usize) {
    match id {
        31 => machine(d, s, shot),
        32 => tracker(d, s, shot),
        33 => compressor(d, s),
        34 => portrait(d, s),
        _ => {}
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
    d.c.fill_linear_gradient(stops, x - r * 0.4, y - r, x + r * 0.4, y + r);
}

fn lamp(d: &mut Canvas<'_>, x: f64, y: f64, r: f64, lit: bool) {
    d.dot("#131218", x, y, r + 1.8);
    if lit {
        d.c.save();
        for (scale, opacity) in [(2.8, 0.08), (2., 0.16), (1.3, 0.33)] {
            d.c.set_global_alpha(opacity);
            d.dot("#ff3516", x, y, r * scale);
        }
        d.c.restore();
        d.dot("#ff3215", x, y, r);
        d.dot("#ffbe6c", x, y - r * 0.1, r * 0.68);
        d.dot("#fff9d6", x - r * 0.15, y - r * 0.23, r * 0.37);
    } else {
        d.dot("#54201a", x, y, r);
        d.dot("#9a5146", x - r * 0.3, y - r * 0.44, r * 0.28);
    }
}

fn fasteners(d: &mut Canvas<'_>) {
    for x in [24., 1380.] {
        for y in [25., 695.] {
            d.dot("#0b0c0d", x, y + 1., 10.);
            disc(d, x, y, 8., &[(0., "#c2beb6"), (0.32, "#777775"), (1., "#242528")]);
            d.path("#1d2020", &[(x - 4.5, y + 3.), (x + 4.5, y - 3.)], 2.8);
        }
    }
}

fn mono(d: &mut Canvas<'_>, text: &str, x: f64, y: f64, size: i32, color: &str) {
    d.c.set_font(&format!("{size}px \"JetBrains Mono\""));
    d.c.set_text_align(TextAlign::Left);
    d.c.set_text_baseline(TextBaseline::Middle);
    d.c.set_fill_color(color);
    d.c.fill_text(text, x, y);
}

fn voice(s: &Studio, k: usize) -> String {
    let name = s.score["rowLabels"][k].as_str().unwrap_or(TRACKS[k]);
    clip(&name.to_uppercase(), 8)
}

fn available(s: &Studio, column: usize) -> bool {
    let slot = (s.time.step(s.frame) as usize / 16) * 16 + column;
    if s.time.frame(slot as f64 / 4.) >= s.time.frames { return false; }
    !s.score["composer"].is_object() || slot < model::list(&s.score["transcription"]["steps"]).len()
}

fn value_label(k: usize, v: f64) -> String {
    let u = units(k, v as f32);
    match k {
        0 => format!("{u:+.1} st"),
        1 => format!("× {u:.2}"),
        2 | 3 => format!("{u:.0}%"),
        4 => format!("{u:.1} dB"),
        5 => format!("{u:.1}:1"),
        6 if u < 10. => format!("{u:.2} ms"),
        _ => format!("{u:.0} ms"),
    }
}

// Both machines use the same normalized vertical drag, painted with two
// different caps, graduations and readouts. Tick marks follow the pointer.
fn rotor(d: &mut Canvas<'_>, s: &Studio, k: usize, x: f64, y: f64, r: f64) {
    let metal = k >= 4;
    let v = s.live_param(k);
    let extent = r * 1.38;
    let hot = d.hit(Action::Deck(Op::Live(k)), x - extent, y - extent, 2. * extent, 2. * extent);
    let hue = if metal { AQUA } else { HOT };
    let point = |t: f64, dist: f64| {
        let a = PI * (0.75 + 1.5 * t);
        (x + dist * r * a.cos(), y + dist * r * a.sin())
    };
    for i in 0..=32 {
        let t = i as f64 / 32.;
        let full = i % 4 == 0;
        let c = if t <= v { hue } else if full { IVORY } else { "#7b8282" };
        d.path(c, &[point(t, 1.14), point(t, if full { 1.37 } else { 1.25 })], if full { 3. } else { 1.6 });
    }
    d.dot("#151619", x + 3., y + 6., r * 1.055);
    d.dot(if hot { hue } else { BLACK }, x, y, r * 1.04);
    disc(d, x, y, r, &[(0., "#a6acaf"), (0.2, "#525759"), (0.71, "#1c2022"), (1., BLACK)]);
    for n in 0..48 {
        let a = TAU * n as f64 / 48.;
        let mark = |f: f64| (x + f * r * a.cos(), y + f * r * a.sin());
        d.path("#141718", &[mark(0.82), mark(0.98)], 2.);
    }
    d.dot("#101215", x, y, 0.855 * r);
    if metal {
        disc(d, x, y, r * 0.81, &[(0., "#fdfaf0"), (0.23, "#b8bdb9"), (0.48, "#757d7f"),
            (0.79, "#d4d7cf"), (1., "#666e72")]);
        disc(d, x, y, r * 0.71, &[(0., "#eff1ec"), (0.66, "#a9b2b4"), (1., "#747c80")]);
        d.path("#142128", &[point(v, 0.21), point(v, 0.78)], 7.);
        d.path(AQUA, &[point(v, 0.27), point(v, 0.74)], 2.4);
    } else {
        disc(d, x, y, 0.81 * r, &[(0., "#5d6060"), (0.24, "#34383c"), (1., "#131517")]);
        let cap = if k == 0 || k == 3 { ("#ffae79", "#e64520") } else { ("#fff8dd", "#afa695") };
        disc(d, x, y, r * 0.57, &[(0., cap.0), (1., cap.1)]);
        d.path(INK, &[point(v, 0.23), point(v, 0.58)], 6.);
        d.path(IVORY, &[point(v, 0.6), point(v, 0.85)], 5.);
    }
}

fn switch(d: &mut Canvas<'_>, action: Action, label: &str, r: Rect, active: bool, hue: &str) {
    let over = d.hit(action, r.x, r.y, r.width, r.height);
    let down = active || over;
    d.rect("#090b0f", r.x - 2., r.y - 2., r.width + 4., r.height + 5., 6.);
    if down {
        d.rect(hue, r.x, r.y + 2., r.width, r.height - 2., 4.);
        d.rect(IVORY, r.x + 3., r.y + 3., r.width - 6., 1., 0.);
    } else {
        enamel(d, r, 4., &[(0., "#858b8e"), (0.08, "#464d50"), (0.88, "#30363b"), (1., "#1d2126")]);
    }
    d.mid(label, r.x + r.width / 2., r.y + r.height / 2. + if down { 1. } else { 0. },
        if r.height > 50. { 18 } else { 15 }, if down { BLACK } else { IVORY });
}

fn digits(d: &mut Canvas<'_>, bpm: u64) {
    let masks = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];
    for (i, factor) in [100, 10, 1].into_iter().enumerate() {
        let mask = if bpm < factor { 0 } else { masks[(bpm / factor % 10) as usize] };
        let x = 68. + i as f64 * 42.;
        for (k, (dx, dy, w, h)) in [
            (5., 0., 24., 5.), (30., 5., 5., 22.), (30., 33., 5., 22.),
            (5., 55., 24., 5.), (0., 33., 5., 22.), (0., 5., 5., 22.), (5., 27.5, 24., 5.),
        ].into_iter().enumerate() {
            let on = mask & (1 << k) != 0;
            if on { d.rect("#833320", x + dx - 1.5, 132. + dy - 1.5, w + 3., h + 3., 2.); }
            d.rect(if on { "#ff8243" } else { "#38201a" }, x + dx, 132. + dy, w, h, 2.);
        }
    }
}

fn machine(d: &mut Canvas<'_>, s: &Studio, shot: &Shot) {
    let step = s.time.step(s.frame) as usize;
    let col = step % 16;
    d.rect("#101214", 0., 0., 1404., 720., 15.);
    enamel(d, Rect::new(9., 7., 1386., 706.), 10., &[
        (0., "#9a9790"), (0.012, "#414343"), (0.15, "#333636"), (0.7, "#272a2a"),
        (0.98, "#1c2021"), (1., "#434544"),
    ]);
    fasteners(d);
    for i in 0..4 {
        let x = 54. + i as f64 * 14.;
        d.path(HOT, &[(x, 35.), (x + 9., 35.), (x - 1., 66.), (x - 10., 66.)], 0.);
    }
    d.label("RHYTHM   16", 127., 49., 37, HOT);
    d.label("UZOR    /    DRUM MACHINE", 413., 51., 17, IVORY);
    for (i, (id, name)) in [(32, "PATTERN CODE"), (33, "DYNAMICS"), (34, "SCOPE")].into_iter().enumerate() {
        switch(d, Action::Deck(Op::Focus(id)), name, Rect::new(863. + 167. * i as f64, 29., 152., 38.), false, AMBER);
    }
    d.rect(IVORY, 45., 84., 1314., 3., 0.);
    d.rect("#111215", 46., 107., 283., 120., 8.);
    enamel(d, Rect::new(52., 112., 271., 109.), 5., &[(0., "#401f18"), (0.45, "#22120f"), (1., "#100d0b")]);
    digits(d, s.score["bpm"].as_u64().unwrap_or(0));
    mono(d, "BPM", 111., 208., 13, AMBER);
    d.rect("#683623", 206., 128., 1., 77., 0.);
    mono(d, "BAR  STEP", 222., 143., 16, AMBER);
    d.mid(&format!("{:02} · {:02}", step / 16 + 1, col + 1), 265., 178., 24, IVORY);
    switch(d, Action::Play, if s.playing { "PAUSE" } else { "START" },
        Rect::new(49., 244., 277., 55.), true, AMBER);
    for (k, name) in ["TUNING", "DECAY", "COLOR", "DRIVE"].iter().enumerate() {
        let x = 436. + k as f64 * 171.;
        d.rect("#626360", x - 86., 106., 1., 197., 0.);
        d.mid(name, x, 118., 17, IVORY);
        rotor(d, s, k, x, 202., 54.);
        d.mid(&value_label(k, s.live_param(k)), x, 289., 18, AMBER);
    }
    d.rect("#626360", 1035., 106., 1., 197., 0.);
    d.label("SOUND BANK", 1064., 120., 16, IVORY);
    for (k, name) in ["ANALOG", "HARD", "FM", "ORIGINAL"].into_iter().enumerate() {
        let x = 1065. + 153. * (k % 2) as f64;
        let y = 148. + 83. * (k / 2) as f64;
        switch(d, Action::Deck(Op::KitMode(k)), name, Rect::new(x, y, 136., 64.), s.live_kit() == k, HOT);
    }
    d.rect("#999b93", 45., 317., 1314., 1.5, 0.);
    d.label("INSTRUMENT", 50., 345., 15, IVORY);
    let colors = [
        ("#ff927a", "#f85539", "#a72c23"), ("#ffb56a", "#f58a32", "#9d481e"),
        ("#fff39a", "#edd354", "#a69335"), ("#fffae7", "#e9e1c4", "#9f9989"),
    ];
    for k in 0..4 {
        let y = 374. + 74. * k as f64;
        switch(d, Action::Deck(Op::Voice(k)), &voice(s, k),
            Rect::new(49., y, 135., 58.), s.deck.voice == k, IVORY);
    }
    for j in 0..16 {
        let x = 202. + j as f64 * 71. + (j / 4) as f64 * 8.;
        let (light, face, edge) = colors[j / 4];
        let available = available(s, j);
        let cursor = j == col;
        let hot = available && d.hit(Action::Deck(Op::Step(j)), x, 323., 63., 42.);
        d.mid(&format!("{:02}", j + 1), x + 31.5, 341., 17, if hot || cursor { HOT } else { IVORY });
        d.rect(if cursor { HOT } else { "#111416" }, x + 7., 356., 49., 5., 2.);
        for k in 0..4 {
            let y = 374. + 74. * k as f64;
            let vel = shot.cells[k][j];
            let hit = available && d.hit(Action::Pad(k, j), x, y, 63., 61.);
            d.rect("#0e1011", x - 2., y - 2., 67., 66., 7.);
            if !available {
                d.rect("#272a2c", x, y, 63., 60., 4.);
                continue;
            }
            let top = if cursor && vel > 0 { y + 4. } else { y };
            d.rect(edge, x, y + 5., 63., 56., 4.);
            enamel(d, Rect::new(x, top, 63., 55.), 4.,
                &[(0., light), (0.06, face), (0.42, face), (0.45, light), (0.51, face), (1., face)]);
            if hit { d.rect(IVORY, x + 2., top + 1., 59., 4., 1.); }
            lamp(d, x + 31.5, top + 13., if cursor { 6.7 } else { 5.4 }, vel > 0 || hit);
            for z in 0..vel {
                d.rect(INK, x + 21., top + 36. + z as f64 * 7., 21., 3., 1.);
            }
        }
        d.rect(face, x, 674., 63., 4., 0.);
    }
}

const CODE: [&str; 4] = ["#fc8695", "#ffcb75", "#58e7d2", "#b99aff"];
const TERM: &str = "#10111b";
const GREEN: &str = "#c2ff76";
const MUTED: &str = "#77829c";

fn command(d: &mut Canvas<'_>, action: Action, label: &str, r: Rect, hue: &str, active: bool) {
    let bright = d.hit(action, r.x, r.y, r.width, r.height) || active;
    d.rect(if bright { hue } else { "#2b3045" }, r.x, r.y, r.width, r.height, 5.);
    d.mid(label, r.x + r.width / 2., r.y + r.height / 2., 16, if bright { TERM } else { hue });
}

fn code_line(d: &mut Canvas<'_>, s: &Studio, shot: &Shot, k: usize) {
    let y = 116. + k as f64 * 119.;
    let editing = s.deck.editor.as_ref().filter(|v| v.0 == k);
    let code = editing.map_or(shot.pattern[k].as_str(), |v| v.1.as_str());
    let valid = uzor_framework::production::pattern(code).is_ok();
    let c = CODE[k];
    mono(d, &format!("{:02}", k + 1), 27., y + 22., 18, MUTED);
    command(d, Action::Deck(Op::Voice(k)), &voice(s, k), Rect::new(72., y, 108., 43.), c, s.deck.voice == k);
    let hot = d.hit(Action::Deck(Op::Code(k)), 196., y, 548., 44.);
    d.rect(if editing.is_some() { "#2b3146" } else if hot { "#21283c" } else { "#181b2b" },
        196., y, 548., 44., 5.);
    let warning = if valid { c } else { "#ff535b" };
    if editing.is_some() || !valid { d.rect(warning, 196., y + 42., 548., 2., 1.); }
    // A fixed glyph advance keeps syntax and the playhead aligned on both renderers.
    let len = code.chars().count();
    let start = if editing.is_some() { len.saturating_sub(38) } else { 0 };
    let mut x = 209.;
    let col = s.time.step(s.frame) as usize % 16;
    for (n, ch) in code.chars().enumerate().skip(start).take(38) {
        let color = match ch {
            'X' | 'x' => c,
            '0'..='9' => "#fcd88b",
            '(' | ')' | '|' | ',' => "#a189f8",
            '.' => MUTED,
            _ => "#d5e0f9",
        };
        let playing = code.starts_with("mask(") && n == col + 5;
        if playing { d.rect(c, x - 1., y + 6., 14., 31., 2.); }
        mono(d, &ch.to_string(), x, y + 22., 22, if playing { TERM } else { color });
        x += 13.2;
    }
    if editing.is_some() {
        d.rect(warning, x + 1., y + 9., 2., 26., 0.);
    } else if len > 38 {
        mono(d, "…", x, y + 22., 19, MUTED);
    }
    command(d, Action::Deck(Op::Run(k)), if editing.is_some() { "RUN" } else { "NEXT" },
        Rect::new(758., y, 87., 43.), warning, editing.is_some());
    for (j, &vel) in shot.cells[k].iter().enumerate() {
        let x = 72. + j as f64 * 48.5;
        let on = available(s, j);
        let hit = on && d.hit(Action::Pad(k, j), x, y + 55., 44., 39.);
        let face = if !on { TERM } else if hit { IVORY } else if vel > 0 { c }
            else if j == col { "#51596b" } else if j / 4 % 2 == 0 { "#292d43" } else { "#202438" };
        d.rect(face, x, y + 55., 44., 39., 3.);
        if on {
            let code = [".", "x", "X"][usize::from(vel.min(2))];
            mono(d, code, x + 15., y + 73., 22, if vel == 0 && !hit { MUTED } else { TERM });
        }
        if j == col { d.rect(c, x, y + 98., 44., 3., 1.); }
    }
}

fn tracker(d: &mut Canvas<'_>, s: &Studio, shot: &Shot) {
    let step = s.time.step(s.frame) as usize;
    let col = step % 16;
    let phase = (4. * s.time.beat(s.frame) - step as f64).clamp(0., 1.);
    d.rect(TERM, 0., 0., 1404., 720., 0.);
    d.rect("#171a29", 875., 0., 529., 606., 0.);
    d.rect("#353a51", 0., 91., 1404., 1., 0.);
    d.path(GREEN, &[(31., 32.), (47., 46.), (31., 60.)], 4.);
    d.rect(GREEN, 49., 59., 22., 4., 0.);
    mono(d, "signal.loop", 89., 47., 32, "#e6ebff");
    mono(d, &format!("{} bpm  /  cycle {:02}", s.score["bpm"], step / 16 + 1), 361., 48., 18, GREEN);
    command(d, Action::Deck(Op::Focus(31)), "MACHINE", Rect::new(617., 25., 109., 42.), TEXT, false);
    command(d, Action::Play, if s.playing { "PAUSE" } else { "PLAY" },
        Rect::new(740., 25., 105., 42.), GREEN, true);
    for k in 0..4 { code_line(d, s, shot, k); }
    mono(d, "STEP", 900., 49., 16, MUTED);
    for k in 0..4 {
        d.mid(&clip(&voice(s, k), 6), 1012. + k as f64 * 101., 49., 16, CODE[k]);
    }
    // Rotate the editable 16-step cycle through a fixed reading window.
    for offset in -7_i32..=8 {
        let j = (col as i32 + offset).rem_euclid(16) as usize;
        let y = 345. + (offset as f64 - phase) * 29.;
        let on = available(s, j);
        let hit = on && d.hit(Action::Deck(Op::Step(j)), 891., y - 14., 493., 28.);
        let current = j == col;
        if current || hit {
            d.rect(if current { GREEN } else { "#42475f" }, 891., y - 14., 493., 28., 3.);
        } else if j % 4 == 0 {
            d.rect("#262a40", 891., y - 14., 493., 28., 0.);
        }
        let fg = if current { TERM } else if j % 4 == 0 { TEXT } else { MUTED };
        mono(d, &format!("{j:02X}"), 912., y, 17, fg);
        for k in 0..4 {
            let vel = if on { shot.cells[k][j] } else { 0 };
            let x = 998. + k as f64 * 101.;
            let color = if current { TERM } else if vel > 0 { CODE[k] } else { "#58627d" };
            mono(d, ["---", " x ", " X "][usize::from(vel.min(2))], x, y, 18, color);
        }
    }
    d.rect("#292e43", 0., 605., 1404., 1., 0.);
    let hot = d.hit(Action::Seek, 33., 624., 1183., 73.);
    for i in 0..236 {
        let f = i * (s.mix.peaks.len().saturating_sub(1)) / 235;
        let a = 1. + 33. * f64::from(s.mix.peaks[f]).min(1.);
        let c = if hot { IVORY } else if f <= s.frame as usize { GREEN } else { "#4a536d" };
        d.rect(c, 33. + i as f64 * 5., 660. - a, 3., 2. * a, 1.);
    }
    let head = 33. + 1181. * s.frame as f64 / s.time.frames.saturating_sub(1).max(1) as f64;
    d.rect(TEXT, head - 1., 618., 2., 83., 0.);
    command(d, Action::Deck(Op::Focus(34)), "SCOPE", Rect::new(1240., 638., 132., 44.), AQUA, false);
}

fn meter(d: &mut Canvas<'_>, x: f64, value: f64, reduction: bool) {
    let y = 110.;
    let screen = Rect::new(x - 238., y + 11., 476., 216.);
    enamel(d, Rect::new(x - 249., y, 498., 240.), 14., &[
        (0., "#060c10"), (0.72, "#151f26"), (0.94, "#070e13"), (1., "#6c7880"),
    ]);
    enamel(d, screen, 6., &[(0., "#bc9260"), (0.09, "#efcf9b"), (0.62, "#fff0c7"), (1., "#ceaa78")]);
    let pos = |u: f64, radius: f64| {
        let a = 1.54 * (u - 0.5);
        (x + radius * a.sin(), y + 336. - radius * a.cos())
    };
    let norm = |db: f64| {
        if reduction { 1. - (db / 24.).clamp(0., 1.).sqrt() }
        else { ((db + 48.) / 48.).clamp(0., 1.).powf(1.55) }
    };
    let marks = if reduction { [24, 18, 12, 9, 6, 3, 1, 0] } else { [-48, -36, -24, -18, -12, -6, -3, 0] };
    for (i, &db) in marks.iter().enumerate() {
        let u = norm(db as f64);
        let red = if reduction { db > 9 } else { db > -6 };
        let color = if red { "#b23118" } else { "#2b2117" };
        let (mx, my) = pos(u, 295.);
        d.mid(&db.to_string(), mx, my, 17, color);
        d.path(color, &[pos(u, 260.), pos(u, 279.)], 2.8);
        if i == 7 { break; }
        let v = norm(marks[i + 1] as f64);
        let band_color = if (reduction && db > 9) || (!reduction && db >= -6) { "#bd3b22" } else { "#3c332b" };
        let arc: [_; 12] = std::array::from_fn(|j| pos(u + (v - u) * j as f64 / 11., 260.));
        d.path(band_color, &arc, 3.8);
        for j in 1..5 {
            let at = u + (v - u) * j as f64 / 5.;
            d.path(band_color, &[pos(at, 260.), pos(at, 270.)], 1.6);
        }
    }
    d.mid(if reduction { "GAIN REDUCTION" } else { "OUTPUT PEAK" }, x, y + 129., 17, "#61472d");
    let label = if reduction { format!("{value:.1} dB") }
        else if value < -95. { "— dBFS".into() } else { format!("{value:.1} dBFS") };
    d.mid(&label, x, y + 163., 28, INK);
    // The pivot is below the aperture. Keep the shadow and needle inside the glass.
    d.c.save();
    d.c.begin_path();
    d.c.rect(screen.x, screen.y, screen.width, screen.height);
    d.c.clip();
    let (a, b) = pos(norm(value), 284.);
    d.path("#b99263", &[(x + 5., y + 336.), (a + 5., b + 3.)], 4.);
    d.path("#33221c", &[(x, y + 336.), (a, b)], 3.6);
    d.path("#e34622", &[pos(norm(value), 246.), (a, b)], 3.4);
    d.dot("#374045", x, y + 264., 58.);
    d.dot("#1d2428", x, y + 264., 53.);
    d.c.restore();
}

fn compressor(d: &mut Canvas<'_>, s: &Studio) {
    enamel(d, Rect::new(0., 0., 1404., 720.), 14., &[
        (0., "#778692"), (0.012, "#394d59"), (0.18, "#283d4c"),
        (0.55, "#182936"), (0.94, "#101c28"), (1., "#33434b"),
    ]);
    for x in [9., 1354.] {
        enamel(d, Rect::new(x, 6., 41., 708.), 7., &[(0., "#5a6770"), (0.5, "#27323b"), (1., "#101923")]);
        d.rect("#0c141c", x + 7., 192., 27., 333., 12.);
        enamel(d, Rect::new(x + 10., 197., 19., 320.), 8., &[
            (0., "#929e9f"), (0.05, "#4e595f"), (0.19, "#a2aab0"), (0.96, "#303c46"), (1., "#132127"),
        ]);
    }
    fasteners(d);
    d.label("Arc", 83., 49., -55, IVORY);
    d.label("STEREO   /   COMPRESSOR", 213., 55., 19, IVORY);
    d.rect("#617785", 78., 88., 1248., 1., 0.);
    let reduction = f64::from(s.live_reduction()).max(0.);
    let output = 20. * f64::from(s.mix.peaks[s.frame as usize]).max(1e-6).log10();
    d.label("GR", 558., 55., 16, STEEL);
    for j in 0..24 {
        let lit = (j as f64) < reduction;
        let color = if !lit { "#0d1822" } else if j < 8 { AQUA } else if j < 14 { AMBER } else { HOT };
        d.rect(color, 596. + j as f64 * 10., 42., 7., 23., 2.);
    }
    d.label(&format!("{reduction:.1} dB"), 850., 54., 17, AQUA);
    switch(d, Action::Deck(Op::Focus(31)), "MACHINE", Rect::new(1008., 33., 144., 39.), false, AQUA);
    switch(d, Action::Play, if s.playing { "PAUSE" } else { "PLAY" },
        Rect::new(1174., 33., 144., 39.), s.playing, AQUA);
    meter(d, 329., reduction, true);
    meter(d, 1075., output, false);
    for (k, name) in ["BYPASS", "FET", "OPTICAL", "VCA"].into_iter().enumerate() {
        let on = k == s.live_comp();
        switch(d, Action::Deck(Op::CompMode(k)), name,
            Rect::new(615., 114. + 61. * k as f64, 174., 48.), on, if k == 0 { AMBER } else { AQUA });
    }
    d.rect("#4a5b67", 78., 375., 1248., 1., 0.);
    for (j, label) in ["THRESHOLD", "RATIO", "ATTACK", "RELEASE"].into_iter().enumerate() {
        let x = 231. + j as f64 * 314.;
        if j != 0 { d.rect("#415360", x - 157., 413., 1., 246., 0.); }
        d.mid(label, x, 406., 19, IVORY);
        rotor(d, s, j + 4, x, 527., 78.);
        d.rect("#0b171d", x - 77., 628., 154., 41., 4.);
        d.mid(&value_label(j + 4, s.live_param(j + 4)), x, 649., 21, AQUA);
    }
}

// A front surface of revolution with a tapered jaw, paired eye sockets,
// cheekbones, lips and a projecting nose. Rotate in 3D before perspective
// projection. Mouth and eyelids share that surface with the wire grid.
struct Face {
    yaw: f64,
    pitch: f64,
    roll: f64,
    open: f64,
    lift: f64,
}

fn gauss(x: f64, y: f64) -> f64 { (-(x*x + y*y)).exp() }

impl Face {
    fn project(&self, u: f64, v: f64, depth: f64) -> (f64, f64) {
        let q = u.abs();
        let brow = gauss((q - 0.39) / 0.28, (v + 0.23 + self.lift) / 0.079);
        let socket = gauss((q - 0.39) / 0.24, (v + 0.115) / 0.115);
        let cheek = gauss((q - 0.52) / 0.28, (v - 0.095) / 0.19);
        let bridge = gauss(u / 0.122, (v - 0.01) / 0.262);
        let nose = gauss(u / 0.136, (v - 0.143) / 0.088);
        let mouth = gauss(u / 0.285, (v - 0.38) / 0.12);
        let lip = gauss(u / 0.215, (v - 0.393) / 0.042);
        let chin = gauss(u / 0.36, (v - 0.675) / 0.18);
        let face = (depth * 4.).clamp(0., 1.);
        let z = 187. * depth + face * (15. * brow - 30. * socket + 24. * cheek
            + 41. * bridge + 48. * nose + 22. * mouth - 18. * lip + 31. * chin);
        let x = 201. * u * (1. - 0.32 * v.max(0.));
        let y = 257. * v + 80. * self.open * v.max(0.);
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let (sr, cr) = self.roll.sin_cos();
        let horizontal = x * cy + z * sy;
        let forward = z * cy - x * sy;
        let vertical = y * cp - forward * sp;
        let lens = 1320. / (1320. - (y * sp + forward * cp));
        (702. + lens * (horizontal * cr - vertical * sr), 345. + lens * (horizontal * sr + vertical * cr))
    }

    fn ring(&self, angle: f64, height: f64) -> (f64, f64) {
        let (sn, cs) = (angle - self.yaw).sin_cos();
        let r = (1. - height * height).max(0.).sqrt();
        self.project(r * sn, height, r * cs)
    }

    fn front(&self, u: f64, v: f64) -> (f64, f64) {
        self.project(u, v, (1. - u * u - v * v).max(0.).sqrt())
    }

    fn paint(&self, d: &mut Canvas<'_>) {
        let mut outline = Vec::with_capacity(164);
        for i in 0..=80 { outline.push(self.ring(-PI / 2., (i as f64 * PI / 80. - PI / 2.).sin())); }
        for i in (0..=80).rev() { outline.push(self.ring(PI / 2., (i as f64 * PI / 80. - PI / 2.).sin())); }
        d.path("#071725", &outline, 0.);
        d.path("#276b92", &outline, 3.);
        // Longitude lines stay anchored to the rotating mesh.
        for i in -28..=28 {
            let a = i as f64 * PI / 36. + self.yaw;
            if a.abs() >= PI / 2. { continue; }
            let points: [_; 65] = std::array::from_fn(|j| self.ring(a, (j as f64 * PI / 64. - PI / 2.).sin()));
            let c = if i == 0 { "#8ddadc" } else if a < -0.87 { "#734db6" } else { "#236382" };
            d.path(c, &points, if i % 4 == 0 { 1.55 } else { 0.95 });
        }
        for i in 1..50 {
            let v = (i as f64 * PI / 50. - PI / 2.).sin();
            let points: [_; 65] = std::array::from_fn(|j| self.ring(j as f64 * PI / 64. - PI / 2., v));
            d.path(if i % 3 == 0 { "#ba82ff" } else { "#845bd6" }, &points[..23], 1.6);
            d.path(if i % 3 == 0 { "#8af6f3" } else { "#3ba6c8" }, &points[22..], 1.45);
        }
        for side in [-1., 1.] {
            let lids = |j: usize| {
                let t = j as f64 * TAU / 48.;
                let u = 0.39 + 0.203 * t.cos();
                self.front(side * u, -0.11 - 0.014 * t.cos() + (0.046 + self.lift) * t.sin())
            };
            let eye: [_; 49] = std::array::from_fn(lids);
            d.path("#080e1a", &eye, 0.);
            d.path("#246c8e", &eye, 6.);
            d.path("#b8fef2", &eye, 2.);
            let (x, y) = self.front(side * 0.39, -0.11);
            d.dot(AQUA, x, y, 5. + self.lift * 90.);
            d.dot(IVORY, x, y - 1., 2.4);
            let brow: [_; 21] = std::array::from_fn(|j| {
                let t = j as f64 / 20.;
                self.front(side * (0.155 + 0.493 * t), -0.216 - 0.056 * (PI * t).sin() - self.lift)
            });
            d.path(AQUA, &brow, 2.);
            let nostril: [_; 17] = std::array::from_fn(|j| {
                let t = PI * j as f64 / 16.;
                self.front(side * (0.105 + 0.066 * t.cos()), 0.206 - 0.022 * t.sin())
            });
            d.path("#64c2cd", &nostril, 1.6);
        }
        let lips: [_; 65] = std::array::from_fn(|j| {
            let a = TAU * j as f64 / 64.;
            let u = a.cos();
            self.front(0.284 * u, 0.391 + a.sin() * self.open - 0.017 * u * u)
        });
        d.path("#090b16", &lips, 0.);
        d.path("#9a57dc", &lips, 4.);
        d.path("#edccff", &lips, 1.4);
    }
}

fn rail(d: &mut Canvas<'_>, s: &Studio, k: usize, x: f64, name: &str, color: &str) {
    let v = s.live_param(k);
    let hot = d.hit(Action::Deck(Op::Live(k)), x - 49., 171., 98., 355.);
    d.mid(name, x, 141., 16, color);
    d.rect("#253348", x - 2., 171., 4., 355., 1.);
    let at = 526. - v * 355.;
    d.rect(color, x - 2., at, 4., 526. - at, 1.);
    for i in 0..=32 {
        let width = if i % 4 == 0 { 15. } else { 6. };
        d.rect("#506279", x - width - 10., 171. + i as f64 * 355. / 32., width, 1., 0.);
    }
    d.rect(if hot { IVORY } else { color }, x - 22., at - 5., 44., 10., 3.);
    d.mid(&format!("{:.0}%", v * 100.), x, 557., 18, color);
}

fn portrait(d: &mut Canvas<'_>, s: &Studio) {
    let beat = s.time.beat(s.frame);
    let sec = s.frame as f64 / s.time.fps as f64;
    let orbit = s.live_param(8);
    let energy = s.live_param(9);
    let wave = s.mix.scope(s.frame, s.time.hop());
    let bins = s.mix.spectrum(s.frame, s.time.hop());
    let rms = (wave.iter().map(|x| x * x).sum::<f64>() / wave.len() as f64).sqrt();
    let pulse = (rms * (0.8 + 4.1 * energy)).clamp(0., 1.);
    let violet = "#bb85ff";
    d.rect("#050914", 0., 0., 1404., 720., 0.);
    d.c.begin_path();
    d.c.rect(0., 0., 1404., 720.);
    d.c.fill_radial_gradient(698., 340., 606., &[
        (0., "#173759"), (0.34, "#112746"), (0.7, "#0b1125"), (1., "#050914"),
    ], 0., 0., 1404., 720.);
    for j in -8..=8 {
        let x = 702. + j as f64 * 68.;
        for i in -4..=4 {
            let y = 345. + i as f64 * 68.;
            d.rect("#233049", x - 3., y, 6., 1., 0.);
            d.rect("#233049", x, y - 3., 1., 6., 0.);
        }
    }
    // A real spectrum mirrored around the head, behind a stack of PCM traces.
    for i in 0..120 {
        let a = TAU * i as f64 / 120.;
        let u = i % 60;
        let mag = bins[if u < 30 { u } else { 59 - u }];
        let tick = |r: f64| (702. + a.cos() * r, 345. + a.sin() * r);
        let len = 4. + mag * (8. + 24. * energy);
        let c = if a.cos() > 0. { "#387f93" } else { "#744cb7" };
        d.path(if i % 10 == 0 { AQUA } else { c }, &[tick(293.), tick(293. + len)], 2.3);
    }
    d.c.save();
    for j in -9_i32..=9 {
        let dr = j as f64;
        let points: [_; 144] = std::array::from_fn(|i| {
            let u = i as f64 / 143.;
            let env = (PI * u).sin().max(0.).sqrt();
            let lift = wave[i] * (89. + 195. * energy) * (1. - dr.abs() * 0.045);
            let y = 345. + env * (lift + dr * (14. + 5. * (u * 20. + sec).sin()));
            (131. + u * 1142., y)
        });
        d.c.set_global_alpha(1. - dr.abs() * 0.088);
        let width = if j == 0 { 3. } else { 1.45 };
        d.path(if j == 0 { "#eefffc" } else if j < 0 { violet } else { AQUA }, &points, width);
    }
    d.c.restore();
    Face {
        yaw: (orbit - 0.5) * 1.47 + 0.16 * (beat * 0.43).sin(),
        pitch: 0.005 + 0.084 * (beat * PI).cos() * (0.3 + pulse),
        roll: 0.048 * (beat * 0.96).sin(),
        open: 0.014 + 0.09 * pulse,
        lift: 0.023 * bins[19] * (0.2 + energy),
    }.paint(d);
    for sign in [-1., 1.] {
        let x = 702. + sign * 242.;
        for vertical in [-1., 1.] {
            let y = 345. + vertical * 270.;
            d.path(if sign < 0. { violet } else { AQUA },
                &[(x - 23. * sign, y), (x, y), (x, y - vertical * 23.)], 2.);
        }
    }
    rail(d, s, 8, 77., "ORBIT", violet);
    rail(d, s, 9, 1327., "ENERGY", AQUA);
    mono(d, "AUDIO PORTRAIT", 40., 51., 25, TEXT);
    mono(d, &format!("F {:05}   /   {} BPM", s.frame, s.score["bpm"]), 41., 86., 15, violet);
    command(d, Action::Deck(Op::Focus(33)), "DYNAMICS", Rect::new(1090., 37., 141., 43.), AQUA, false);
    command(d, Action::Play, if s.playing { "PAUSE" } else { "PLAY" },
        Rect::new(1245., 37., 118., 43.), AQUA, true);
    let db = if rms > 0.00001 { format!("{:.1}", 20. * rms.log10()) } else { "—".into() };
    mono(d, &format!("RMS  {db} dBFS"), 40., 669., 18, AQUA);
    mono(d, &format!("BAR {:02}   /   {:02}", s.time.step(s.frame) / 16 + 1,
        s.time.step(s.frame) % 16 + 1), 1180., 669., 18, violet);
    let over = d.hit(Action::Seek, 251., 677., 902., 34.);
    let pos = 902. * s.frame as f64 / s.time.frames.saturating_sub(1).max(1) as f64;
    d.rect("#2a3657", 251., 691., 902., 3., 1.);
    d.rect(AQUA, 251., 691., pos, 3., 1.);
    d.dot(if over { IVORY } else { AQUA }, 251. + pos, 692., 6.);
}
