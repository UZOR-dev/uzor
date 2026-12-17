//! An oversensitive duplicator. Ten seconds of trouble, one very long clap.
//! The cue sheet uses the transport clock. Rebuilding a frame never integrates
//! a previous pose or consumes a random stream.

use super::*;
use std::f64::consts::{PI, TAU};

type XY = (f64, f64);
const INK: &str = "#21142c";
const PAPER: &str = "#fff4d8";
const PINK: &str = "#ff497c";
const LEMON: &str = "#efff4b";
const BLUEBERRY: &str = "#7155ed";
const MINT: &str = "#48efd2";
const CLAPS: [f64; 12] = [4., 5., 6., 7., 7.5, 7.75, 13., 15., 17., 19., 19.5, 19.75];

fn ease(t: f64) -> f64 {
    let v = t.clamp(0., 1.);
    v * v * (3. - 2. * v)
}

fn ramp(t: f64, a: f64, b: f64) -> f64 { ease((t - a) / (b - a)) }
fn lerp(a: f64, b: f64, t: f64) -> f64 { a + (b - a) * t }

// Fixed hash for print speckles and the one-time launch direction of a copy.
fn salt(n: usize) -> f64 {
    let a = (n as u32).wrapping_mul(0x9e37_79b9);
    let b = (a ^ (a >> 16)).wrapping_mul(0x7feb_352d);
    ((b ^ (b >> 15)) & 65535) as f64 / 65535.
}

fn stroke(d: &mut Canvas<'_>, col: &str, width: f64) {
    d.c.set_stroke_width(width);
    d.c.set_stroke_color(col);
    d.c.stroke();
}

fn fill(d: &mut Canvas<'_>, col: &str, border: f64) {
    d.c.set_fill_color(col);
    d.c.fill();
    if border > 0. { stroke(d, INK, border); }
}

fn oval(d: &mut Canvas<'_>, x: f64, y: f64, rx: f64, ry: f64, col: &str, border: f64) {
    d.c.begin_path();
    d.c.ellipse(x, y, rx, ry, 0., 0., TAU);
    fill(d, col, border);
}

fn star(d: &mut Canvas<'_>, x: f64, y: f64, r: f64, phase: f64, tips: usize, col: &str) {
    d.c.begin_path();
    for i in 0..2 * tips {
        let a = phase + PI * i as f64 / tips as f64;
        let l = if i % 2 == 0 { r } else if tips > 6 { 0.72 * r } else { 0.34 * r };
        let (sin, cos) = a.sin_cos();
        if i == 0 { d.c.move_to(x + l * cos, y + l * sin); }
        else { d.c.line_to(x + l * cos, y + l * sin); }
    }
    d.c.close_path();
    fill(d, col, (r * 0.09).clamp(2., 8.));
}

// Single-line punch-cut lettering. A second impression supplies the hard
// shadow and the paper edge. All counters and marks are drawn in the kit.
fn glyph(c: char) -> &'static [(i8, i8)] {
    match c {
        'О' => &[(1,2),(3,0),(7,0),(9,2),(9,10),(7,12),(3,12),(1,10),(1,2)],
        'Д' => &[(0,14),(0,12),(10,12),(10,14),(-1,0),(1,12),(3,8),(3,0),(8,0),(8,12)],
        'И' => &[(1,0),(1,12),(9,0),(9,12)],
        'Н' => &[(1,0),(1,12),(-1,0),(9,0),(9,12),(-1,0),(1,6),(9,6)],
        'Х' | '×' => &[(1,0),(9,12),(-1,0),(9,0),(1,12)],
        'Л' => &[(0,12),(2,10),(3,0),(9,0),(9,12)],
        'П' => &[(1,12),(1,0),(9,0),(9,12)],
        'К' => &[(1,0),(1,12),(-1,0),(9,0),(3,6),(9,12),(-1,0),(1,6),(3,6)],
        'Я' => &[(9,12),(9,0),(3,0),(1,2),(1,5),(3,7),(9,7),(-1,0),(6,7),(1,12)],
        'Ж' => &[(0,0),(5,6),(0,12),(-1,0),(10,0),(5,6),(10,12),(-1,0),(5,0),(5,12)],
        'Е' => &[(9,0),(1,0),(1,12),(9,12),(-1,0),(1,6),(7,6)],
        'Р' | 'P' => &[(1,12),(1,0),(7,0),(9,2),(9,5),(7,7),(1,7)],
        'А' | 'A' => &[(0,12),(4,0),(6,0),(10,12),(-1,0),(2,8),(8,8)],
        'З' => &[(1,1),(3,0),(7,0),(9,2),(9,4),(7,6),(4,6),(7,6),(9,8),(9,10),(7,12),(3,12),(1,11)],
        'C' => &[(9,2),(7,0),(3,0),(1,2),(1,10),(3,12),(7,12),(9,10)],
        'L' => &[(1,0),(1,12),(9,12)],
        '!' => &[(5,0),(5,7),(-1,0),(5,12),(5,13)],
        '1' => &[(1,3),(6,0),(6,12),(-1,0),(2,12),(9,12)],
        '2' => &[(1,2),(3,0),(7,0),(9,2),(9,4),(1,11),(1,12),(9,12)],
        '3' => glyph('З'),
        '4' => &[(6,0),(0,8),(10,8),(-1,0),(8,4),(8,12)],
        '6' => &[(8,0),(5,0),(1,5),(1,10),(3,12),(7,12),(9,10),(9,7),(7,5),(1,5)],
        '8' => &[(3,6),(1,4),(1,2),(3,0),(7,0),(9,2),(9,4),(7,6),(3,6),(1,8),(1,10),(3,12),(7,12),(9,10),(9,8),(7,6)],
        _ => &[],
    }
}

fn word(d: &mut Canvas<'_>, text: &str, at: XY, size: XY, tilt: f64, col: &str) {
    let n = text.chars().count() as f64;
    let (sx, sy) = (size.0 / (14. * n), size.1 / 15.);
    d.c.save();
    d.c.translate(at.0, at.1);
    d.c.rotate(tilt);
    d.c.begin_path();
    for (j, c) in text.chars().enumerate() {
        let mut start = true;
        for &(u, v) in glyph(c) {
            if u < 0 { start = true; continue; }
            let x = sx * (14. * (j as f64 - n / 2.) + 2. + u as f64 - 0.146 * (v as f64 - 6.));
            let y = sy * (v as f64 - 6.);
            if start { d.c.move_to(x, y); start = false; } else { d.c.line_to(x, y); }
        }
    }
    let pen = sx.min(sy * 1.18);
    d.c.save();
    d.c.translate(pen * 0.73, pen * 1.26);
    stroke(d, INK, 5.38 * pen);
    d.c.restore();
    stroke(d, PAPER, 5.45 * pen);
    stroke(d, INK, 4.24 * pen);
    stroke(d, col, 2.55 * pen);
    d.c.restore();
}

#[derive(Clone, Copy)]
struct Beat {
    t: f64,
    energy: f64,
    orbit: f64,
    peak: f64,
    punch: f64,
    wind: f64,
    drop: f64,
    freeze: bool,
    jam: bool,
    reset: f64,
}

impl Beat {
    fn new(time: f64, orbit: f64, energy: f64, peak: f64) -> Self {
        let time = time.rem_euclid(24.);
        let freeze = (20.0..23.0).contains(&time);
        let reset = ease(time - 23.);
        let t = if freeze { 20. } else { time };
        let jam = (8.0..10.0).contains(&t);
        let mut punch: f64 = 0.;
        let mut wind: f64 = 0.;
        let mut contact = |at: f64| {
            let age = t - at;
            if (-0.16..0.41).contains(&age) {
                let v = if age < 0. { ease(1. + age / 0.16) } else { 1. - ease(age / 0.41) };
                punch = punch.max(v);
            }
            if (-0.72..0.).contains(&age) { wind = wind.max((-PI * age / 0.72).sin()); }
        };
        for at in CLAPS { contact(at); }
        for i in 0..8 { contact(10. + i as f64 * 0.25); }
        if t >= 20. { punch = 0.; wind = 0.; }
        Self { t, orbit: 2. * orbit - 1., energy, peak, punch, wind,
            drop: ramp(t, 11.6, 12.) * (1. - reset), freeze, jam, reset }
    }

    fn key(&self) -> Rect {
        if self.jam {
            let fall = (self.t - 8.).fract();
            let bump = 18. * (fall * 18.).sin() * (-fall * 4.).exp();
            return Rect::new(379., 243. + bump, 682., 286.);
        }
        let squeeze = self.punch * (0.72 + 0.28 * self.energy);
        let width = 498. - 87. * self.drop + 23. * squeeze;
        let height = 172. - 64. * self.drop - 14. * squeeze;
        let x = 995. - 275. * self.drop;
        let y = 403. + 206. * self.drop + squeeze * (34. - 9. * self.drop);
        Rect::new(x - width / 2., y, width, height)
    }
}

// Elbow or knee from the two end points of a two-link chain. Fold toward
// the outside. At full extension the ink tube stretches like rubber.
fn limb(d: &mut Canvas<'_>, a: XY, b: XY, length: f64, bend: f64, width: f64) {
    let (x, y) = (b.0 - a.0, b.1 - a.1);
    let span = x.hypot(y).max(0.01);
    let h = (length * length - 0.25 * span * span).max(0.).sqrt() * bend / span;
    let elbow = (a.0 + x * 0.5 - h * y, a.1 + y * 0.5 + h * x);
    d.c.begin_path();
    d.c.move_to(a.0, a.1);
    d.c.quadratic_curve_to(elbow.0, elbow.1, b.0, b.1);
    stroke(d, INK, width + 10.);
    stroke(d, PAPER, width);
}

fn boot(d: &mut Canvas<'_>, toe: XY, dir: f64, angle: f64, col: &str) {
    d.c.save();
    d.c.translate(toe.0, toe.1);
    d.c.rotate(angle);
    d.c.scale(dir, 1.);
    d.c.begin_path();
    d.c.move_to(-27., 8.);
    d.c.line_to(-22., -19.);
    d.c.bezier_curve_to(-15., -36., 10., -31., 17., -20.);
    d.c.bezier_curve_to(45., -27., 63., -1., 53., 10.);
    d.c.close_path();
    fill(d, col, 7.);
    d.rect(INK, -31., 3., 90., 23., 10.);
    d.rect(PAPER, -25., 8., 78., 12., 6.);
    for x in [9., 21.] { d.path(PAPER, &[(x,-18.),(x-4.,-10.)], 4.); }
    d.c.restore();
}

fn glove(d: &mut Canvas<'_>, wrist: XY, dir: f64, tilt: f64) {
    d.c.save();
    d.c.translate(wrist.0, wrist.1);
    d.c.rotate(tilt);
    d.c.scale(dir, 1.);
    d.c.begin_path();
    d.c.move_to(-20., 14.);
    d.c.bezier_curve_to(-41., 4., -38., -19., -22., -17.);
    d.c.line_to(-17., -14.);
    d.c.bezier_curve_to(-16., -34., -2., -34., 3., -24.);
    d.c.bezier_curve_to(7., -37., 26., -28., 24., -16.);
    d.c.bezier_curve_to(43., -17., 42., 15., 22., 21.);
    d.c.bezier_curve_to(4., 29., -16., 26., -20., 14.);
    d.c.close_path();
    fill(d, PAPER, 7.);
    d.path(INK, &[(-17.,-13.),(-7.,-4.),(-13.,6.)], 3.6);
    d.c.restore();
}

#[derive(Clone, Copy, PartialEq)]
enum Mood { Intent, Panic, Boogie, Stunned }

struct Sprite {
    x: f64,
    y: f64,
    scale: f64,
    tilt: f64,
    phase: f64,
    dance: f64,
    squash: f64,
    mood: Mood,
    skin: &'static str,
}

impl Sprite {
    fn body(&self, d: &mut Canvas<'_>, close: bool) {
        d.c.save();
        d.c.scale(1. + self.squash, 1. / (1. + self.squash));
        // Two leaves, a bent stem and an asymmetric peel with a dimple.
        d.c.save();
        d.c.translate(-6., -94.);
        d.c.rotate(0.31 * (self.phase + 0.8).sin() + self.squash);
        d.path(INK, &[(0.,5.),(2.,-23.),(-9.,-39.)], 9.);
        for dir in [-1.,1.] {
            d.c.save();
            d.c.scale(dir, 1.);
            d.c.begin_path();
            d.c.move_to(0.,-23.);
            d.c.quadratic_curve_to(25.,-60.,68.,-46.);
            d.c.quadratic_curve_to(48.,-9.,0.,-23.);
            d.c.close_path();
            fill(d, if dir < 0. { MINT } else { "#4eb979" }, 6.);
            d.c.restore();
        }
        d.c.restore();
        d.c.begin_path();
        d.c.move_to(-131., 6.);
        d.c.bezier_curve_to(-134., -60., -73., -114., -11., -102.);
        d.c.bezier_curve_to(55., -128., 110., -87., 121., -28.);
        d.c.bezier_curve_to(152., -17., 151., 9., 128., 23.);
        d.c.bezier_curve_to(122., 84., 62., 109., 4., 102.);
        d.c.bezier_curve_to(-64., 111., -121., 76., -131., 6.);
        d.c.close_path();
        if close { stroke(d, PAPER, 22.); }
        fill(d, self.skin, 9.);
        d.c.begin_path();
        d.c.move_to(-116., 18.);
        d.c.bezier_curve_to(-83., 76., 6., 99., 100., 51.);
        d.c.bezier_curve_to(56., 120., -92., 104., -116., 18.);
        d.c.close_path();
        fill(d, if self.skin == LEMON { "#f8b840" } else { "#f48380" }, 0.);
        // Candy headphones, each cup nested in a dark gasket.
        for side in [-1., 1.] {
            oval(d, side * 124., -5., 25., 50., INK, 4.);
            oval(d, side * 133., -7., 17., 40., PINK, 6.);
            d.path(PAPER, &[(side*135.,-28.),(side*139.,-14.)], 4.);
        }
        if close {
            d.c.begin_path();
            d.c.move_to(-85., -61.);
            d.c.quadratic_curve_to(-67., -84., -39., -79.);
            stroke(d, PAPER, 10.);
            for i in 0..9 {
                let x = -76. + 13. * i as f64;
                d.dot(INK, x, 66. + 11. * (i as f64 * 0.35).sin(), if i%2==0 {1.8} else {1.1});
            }
        }
        let gaze = if self.mood == Mood::Intent { 14. } else { 6. * self.phase.sin() };
        for side in [-1., 1.] {
            let x = side * 44. + 0.53 * gaze;
            let y = -24. + side * 4.;
            if self.mood == Mood::Boogie {
                d.path(INK, &[(x - 20.,y + 6.), (x,y - 14.), (x + 19.,y + 6.)], 11.);
            } else {
                let alarm = self.mood == Mood::Panic;
                let r = if alarm { 36. } else { 30. };
                oval(d, x, y, r, r + 5., PAPER, 7.);
                let pupil = if self.mood == Mood::Stunned { 4.8 } else if alarm { 10. } else { 15. };
                oval(d, x + gaze, y + 3., pupil, pupil * 1.21, INK, 0.);
                if pupil > 9. { d.dot(PAPER, x + gaze + 4., y - 4., 4.); }
                if alarm { d.path(INK, &[(x - side*12.,y - 58.),(x + side*20.,y - 45.)], 6.); }
            }
            oval(d, side * 81., 18., 15., 7., PINK, 0.);
        }
        match self.mood {
            Mood::Intent => d.path(INK, &[(-6., 30.), (8., 36.), (22., 27.)], 7.),
            Mood::Stunned => d.path(INK, &[(-17., 37.), (17., 37.)], 7.),
            Mood::Panic => oval(d, 1., 35., 15., 22., INK, 3.),
            Mood::Boogie => {
                d.c.begin_path();
                d.c.move_to(-37., 17.);
                d.c.line_to(38., 17.);
                d.c.quadratic_curve_to(28., 91., -37., 17.);
                d.c.close_path();
                fill(d, INK, 6.);
                oval(d, 7., 40., 15., 6., PINK, 0.);
            }
        }
        d.c.restore();
    }

    fn draw(&self, d: &mut Canvas<'_>, key: Option<Rect>, punch: f64, wind: f64) {
        let close = key.is_some();
        let (sin, cos) = self.tilt.sin_cos();
        d.c.save();
        d.c.translate(self.x, self.y);
        d.c.rotate(self.tilt);
        d.c.scale(self.scale, self.scale);
        let sway = self.phase.sin();
        let mut hands = [(0., 0.); 2];
        for (i, dir) in [-1., 1.].into_iter().enumerate() {
            let kick = (sway * dir).max(0.) * self.dance;
            let foot = (dir * (68. + 55. * kick) + 18. * sway,
                174. - 64. * kick - 67. * dir * sin - 79. * self.squash);
            limb(d, (dir * 49., 61.), foot, 75., -dir, 15.);
            boot(d, foot, dir, -self.tilt - dir * 0.61 * kick, if i == 0 { BLUEBERRY } else { PINK });
            let lift = self.dance * (0.5 + 0.5 * (self.phase - 0.9).sin() * dir);
            let mut hand = (dir * (164. + 49. * lift), 72. - 223. * lift);
            if let Some(target) = key {
                if i == 1 {
                    let dx = (target.x + target.width * 0.28 - self.x) / self.scale;
                    let dy = (target.y + target.height * 0.13 - self.y) / self.scale;
                    hand.0 = lerp(hand.0 + 34. * wind, dx * cos + dy * sin, punch);
                    hand.1 = lerp(hand.1 - 217. * wind, dy * cos - dx * sin, punch);
                } else {
                    hand.1 -= punch * 122.;
                }
            }
            limb(d, (dir * 101., 9.), hand, 87., dir, 14.);
            hands[i] = hand;
        }
        self.body(d, close);
        glove(d, hands[0], -1., 0.44 * sway);
        glove(d, hands[1], 1., -0.5 * sway + punch * 1.6);
        d.c.restore();
    }
}

fn paper(d: &mut Canvas<'_>, b: Beat) {
    let base = if b.jam { "#beadff" } else if b.freeze { "#ffdd71" } else if b.drop > 0. {
        ["#aa9bff", "#ff9bb2", "#98ecd3", "#ffbd89"][(b.t * 0.5) as usize % 4]
    } else { "#ffebbf" };
    d.rect(base, 0., 0., 1440., 810., 0.);
    let ox = 866. - 142. * b.drop;
    let oy = 450. + 44. * b.drop;
    let rotation = b.t.min(20.) * (0.034 + 0.021 * b.orbit) * (1. - b.reset);
    // Two inks, including the unprinted gap between adjacent rays.
    d.c.set_global_alpha(0.39 + 0.21 * b.punch);
    for j in 0..21 {
        let a = TAU * j as f64 / 21. + rotation;
        let ray = |v: f64, r: f64| (ox + r * (a + v).cos(), oy + r * (a + v).sin());
        let col = if j % 3 == 1 { PAPER } else { "#ffcc7c" };
        d.path(col, &[ray(0.,38.),ray(0.018,1380.),ray(0.137,1380.),ray(0.091,220.)], 0.);
    }
    // Screen-print dots on a rotated plate, two different screen densities.
    d.c.set_global_alpha(0.17);
    for corner in [0., 1.] {
        d.c.begin_path();
        for row in 0..20 {
            for j in 0..(32 - row) {
                let x = 20. * j as f64 + (row % 2) as f64 * 10.;
                let y = 17. * row as f64;
                let size = (6.2 - x * 0.007 - y * 0.011).max(0.7);
                d.c.ellipse(lerp(x, 1440. - x, corner), lerp(y, 810. - y, corner), size, size, 0., 0., TAU);
            }
        }
        fill(d, INK, 0.);
    }
    d.c.set_global_alpha(1.);
    // A perspective checkerboard recedes beneath the pad.
    let top = 645. - 106. * b.drop;
    d.rect(INK, 0., top - 7., 1440., 817. - top, 0.);
    for row in 0..5 {
        let plane = |j: i32, i: i32| {
            let z = i as f64 / 5.;
            (720. + (j as f64 + 0.12 * rotation) * (58. + 91. * z), top + (810. - top) * z * (0.4 + z * 0.6))
        };
        for j in -14..14 {
            if (j + row) % 2 == 0 {
                d.path(if row == 0 { "#b09ed7" } else { PAPER }, &[
                    plane(j,row), plane(j+1,row), plane(j+1,row+1), plane(j,row+1),
                ], 0.);
            }
        }
    }
}

fn flecks(d: &mut Canvas<'_>, b: Beat) {
    // Paper scratches occupy the same sheet on every seek. No temporal snow.
    d.c.set_global_alpha(0.18);
    d.c.begin_path();
    for i in 0..480 {
        let x = 1440. * salt(4 * i);
        let y = 810. * salt(4 * i + 1);
        d.c.move_to(x,y);
        d.c.line_to(x + 1. + 6. * salt(4 * i + 2).powi(5), y - 0.75);
    }
    stroke(d, INK, 1.1);
    d.c.set_global_alpha(1.);
    // Ballistic confetti starts at the actuator. Each strip has a different
    // initial velocity, gravity is shared and the history is analytic.
    if b.t < 4. || b.jam { return; }
    let time = b.t.min(20.);
    let origin = b.key();
    for i in 0..62 {
        let age = (time - 4. - 1.83 * salt(i + 14)).rem_euclid(2.);
        if time - 4. < age { continue; }
        let x = origin.center_x() + (salt(3*i+210) - 0.5) * 1570. * age;
        let y = origin.y - (465. + 754. * salt(3*i+211)) * age + 626. * age * age;
        if !(52.0..1388.0).contains(&x) || !(30.0..762.0).contains(&y) { continue; }
        let (sin, cos) = (age * (8. + 12. * salt(i+42))).sin_cos();
        let size = (10. + b.energy * 17.) * (1. - b.reset);
        let target = (x + cos * size, y + sin * size);
        d.path(INK, &[(x,y),target], 8.);
        d.path([PINK,LEMON,MINT,BLUEBERRY][i%4], &[(x,y),target], 4.);
    }
}

fn tint(d: &mut Canvas<'_>, rect: Rect, radius: f64, stops: &[(f32, &str)]) {
    d.c.begin_path();
    d.c.rounded_rect(rect.x, rect.y, rect.width, rect.height, radius);
    d.c.fill_linear_gradient(stops, rect.x, rect.y, rect.x, rect.bottom());
}

fn pad(d: &mut Canvas<'_>, b: Beat, shot: &Shot) {
    let r = b.key();
    let travel = if b.jam { 39. } else { (56. - 24. * b.drop) * (1. - 0.73 * b.punch) };
    let hot = d.hit(Action::Pad(1,0), r.x,r.y,r.width,r.height);
    let col = if hot || b.punch > 0.6 { LEMON } else if b.jam { MINT } else { PINK };
    let led = shot.cells[1][0];
    d.rect(INK,r.x-29.,r.y+17.,r.width+58.,r.height+travel+24.,42.);
    tint(d, Rect::new(r.x-21.,r.y+19.,r.width+42.,r.height+travel+12.),35., &[
        (0.,"#e3cfde"),(0.67,"#9885dc"),(0.82,"#705eb6"),(0.94,"#d4c6ff"),(1.,"#7c6499"),
    ]);
    d.rect(INK,r.x-8.,r.y-9.,r.width+16.,r.height+travel+18.,33.);
    d.rect(if b.jam { "#158e83" } else { "#9a2250" },r.x,r.y,r.width,r.height+travel,27.);
    d.rect(INK,r.x,r.y+4.,r.width,r.height,28.);
    d.rect(col,r.x,r.y,r.width,r.height,25.);
    d.rect(PAPER,r.x+20.,r.y+6.,r.width-40.,5.,2.5);
    d.path(PAPER,&[(r.x+9.,r.y+29.),(r.x+9.,r.y+55.)],4.);
    d.c.set_global_alpha(0.2);
    d.path(PAPER,&[(r.x+r.width*0.19,r.y+12.),(r.x+r.width*0.35,r.bottom()-1.),
        (r.x+r.width*0.56,r.bottom()-1.),(r.x+r.width*0.4,r.y+12.)],0.);
    d.c.set_global_alpha(1.);
    for j in 0..2 {
        d.dot(INK,r.right()-26.,r.y+28.+19.*j as f64,7.);
        if j < led || hot { d.dot(MINT,r.right()-26.,r.y+28.+19.*j as f64,4.); }
    }
    let label = if b.jam { "×2" } else { "CLAP" };
    let width = if b.jam { 359. } else { r.width * 0.68 };
    word(d,label,(r.center_x(),r.center_y()),(width,r.height * 0.63),0.,if hot { PINK } else { PAPER });
    let y = r.bottom()+travel+19.;
    for i in 0..12 {
        d.rect(INK,r.center_x()+(i as f64-5.5)*15.-3.,y-6.,6.,12.,3.);
    }
}

fn machine(d: &mut Canvas<'_>, b: Beat) {
    let dt = b.t - 8.;
    for i in 0..2 {
        let side = 2. * i as f64 - 1.;
        let x = 720. + side * 389.;
        let y = 383. + side * 35.;
        let a = side * (0.65 * dt + 0.09 * (dt * TAU * 3.).sin());
        star(d, x,y,223.,a,16,BLUEBERRY);
        d.dot(INK,x,y,127.);
        d.dot(PINK,x,y,104.);
        for k in 0..6 {
            let theta = a + k as f64 * TAU / 6.;
            d.dot(INK,x + 71.*theta.cos(),y + 71.*theta.sin(),16.);
        }
    }
    for y in [71., 684.] {
        d.rect(INK,0.,y-9.,1440.,94.,0.);
        d.rect(LEMON,0.,y,1440.,76.,0.);
        for i in -1..17 {
            let x = 91. * (i as f64 - (dt * 2.).fract());
            d.path(INK,&[(x,y),(x+40.,y),(x+81.,y+76.),(x+41.,y+76.)],0.);
        }
    }
}

fn copies(d: &mut Canvas<'_>, b: Beat) {
    if b.t < 5. || b.jam { return; }
    let time = b.t.min(20.);
    let key = b.key();
    let mut group = Vec::with_capacity(14);
    for i in 0..14 {
        let start = if i < 5 { CLAPS[i+1] } else { 10. + (i-5) as f64 * 0.25 };
        if time < start { continue; }
        let age = time - start;
        let f = ramp(age,0.,0.68) * (1. - b.reset);
        if f < 0.015 { continue; }
        let p = (time - 12.).max(0.);
        let theta = i as f64 * 2.4 + (0.32 + 0.42 * b.orbit) * p;
        let (sin,cos) = theta.sin_cos();
        let kick = TAU * time * if i % 2 == 0 { 0.5 } else { 1. } + i as f64 * PI * 0.5;
        let distance = 0.5 + 0.5 * sin;
        let rise = (age / 0.68).min(1.);
        let x = lerp(key.center_x(),720. + (465. + 102. * (i % 3) as f64) * cos,f);
        let y = lerp(key.center_y(),395. + 232. * sin + 39. * kick.sin(),f)
            - 4. * rise * (1. - rise) * (222. + 127. * salt(i+70));
        let scale = f * (0.28 + distance * 0.31 + 0.09 * b.peak);
        group.push(Sprite {
            x,y,scale,tilt: (1. - rise) * TAU + 0.34 * kick.cos(), phase:kick,
            dance:0.87,squash:0.086 * kick.sin(),
            mood:if b.freeze { Mood::Stunned } else if i%3==0 { Mood::Panic } else { Mood::Boogie },
            skin:[MINT,LEMON,"#ff9bbf","#c6b8ff"][i%4],
        });
    }
    group.sort_unstable_by(|a,b| a.y.total_cmp(&b.y));
    for copy in &group { copy.draw(d,None,0.,0.); }
}

fn lead(d: &mut Canvas<'_>, b: Beat) {
    let time = b.t.min(20.);
    let approach = ramp(time,0.6,3.8) * (1. - b.reset);
    let wave = if b.drop > 0. { PI * time } else { PI * time * 0.5 };
    let step = (time + 0.5).fract();
    let hop = 4. * step * (1. - step);
    let swing = (0.52 + 0.48 * b.energy) * b.drop;
    let x = lerp(369. + 167. * approach + 54. * b.punch, 720., b.drop)
        + 89. * swing * wave.sin() + 16. * b.orbit * (wave * 2.).sin();
    let y = lerp(475., 389., b.drop) - hop * (12. + swing * 83.) + 26. * b.punch;
    let scale = 1.28 - 0.13 * b.drop + 0.044 * b.peak;
    let mood = if b.t >= 20. && b.reset < 0.48 { Mood::Stunned }
        else if b.drop > 0.8 { Mood::Boogie }
        else if b.t >= 5. && b.reset < 0.5 { Mood::Panic } else { Mood::Intent };
    let tilt = (0.07 + 0.28 * swing) * wave.sin() - 0.18 * b.wind + 0.23 * b.punch;
    let squash = 0.13 * b.punch - b.wind * 0.07 + 0.062 * (wave * 2.).cos();
    let dance = if b.freeze { 0.04 } else { 0.16 + swing * 0.84 };
    let figure = Sprite { x,y,scale,tilt,phase:wave,dance,squash,mood,skin:LEMON };
    oval(d, x, lerp(711.,574.,b.drop), (164. - hop * 37.) * scale, 21., INK, 0.);
    figure.draw(d,Some(b.key()),b.punch,b.wind);
    if b.punch > 0.22 {
        let r = b.key();
        let xx = r.x + 0.28 * r.width;
        for i in 0..4 {
            let a = -2.13 + i as f64 * 0.53;
            let tick = |l: f64| (xx + l * a.cos(), r.y + l * a.sin());
            let pts = [tick(67.), tick(69. + b.punch * (44. + 25. * (i%2) as f64))];
            d.path(INK,&pts,14.);
            d.path(LEMON,&pts,6.);
        }
    }
}

fn poster(d: &mut Canvas<'_>, b: Beat) {
    let t = b.t;
    let jab = b.punch;
    if t < 4. || b.reset > 0.48 {
        let turn = if t < 4. { (PI * t * 0.5).sin() } else { 0. };
        word(d,"ОДИН",(372.,131. + 10. * turn),(440.,139. + 16. * turn),-0.09,LEMON);
        word(d,"ХЛОПОК",(961.,140. - 19. * turn),(696.,147. - 17. * turn),0.042,PINK);
        star(d,1310.,286.,44.,turn*0.3,4,MINT);
        star(d,713.,294.,25.,0.24-turn*0.3,4,LEMON);
        // A handwritten hook aimed directly at the actuator.
        d.c.begin_path();
        d.c.move_to(947.,295.);
        d.c.bezier_curve_to(1130.,240.,1076.,369.,1034.,322.);
        d.c.bezier_curve_to(1004.,289.,1144.,264.,1173.,373.);
        stroke(d,INK,9.);
        d.path(INK,&[(1143.,356.),(1174.,374.),(1186.,339.)],9.);
    } else if t < 8. || (10.0..12.0).contains(&t) {
        let n = CLAPS.iter().take(6).filter(|&&at|t>=at).count();
        let nth = if t < 8. { n.saturating_sub(1) } else { 1 + ((t - 10.) * 4.) as usize % 5 };
        star(d,1057.,205.,159. + 36. * jab,0.14*t,12,MINT);
        word(d,["×1","×2","×4","×8","×16","×32"][nth],(1057.,208.),(267.,106. + 29. * jab),0.09,LEMON);
        word(d,"ХЛОП!",(457.,151.),(559. + 109. * jab,139. + 48. * jab),-0.11,PINK);
    } else if t >= 20. {
        word(d,"Я ЖЕ",(267.,101.),(332.,100.),-0.11,PINK);
        word(d,"ОДИН",(697.,111.),(434.,135.),0.04,LEMON);
        word(d,"РАЗ!",(1140.,117.),(379.,117.),-0.095,PINK);
    } else if !b.jam {
        let tick = (t - 12.).fract();
        let grow = 0.9 + 0.14 * (1. - tick).powi(3) + 0.11 * jab;
        word(d,"ХЛОП!",(720. + 246. * (t * PI / 2.).sin(),121.),
            (684. * grow,137. * grow),0.086 * (t * PI).cos(),if t as usize % 2 == 0 { MINT } else { PINK });
    }
}

fn rail(d: &mut Canvas<'_>, x: f64, k: usize, v: f64) {
    let hot = d.hit(Action::Deck(Op::Live(k)),x-33.,248.,66.,284.);
    let col = if k == 8 { MINT } else { LEMON };
    d.rect(PAPER,x-17.,230.,34.,320.,17.);
    d.rect(INK,x-12.,236.,24.,308.,12.);
    d.rect(col,x-5.,527.-284.*v,10.,10.+284.*v,5.);
    for i in 0..=8 {
        d.rect(INK,x+20.,247.+35.5*i as f64,if i%4==0 {13.}else{7.},3.,1.);
    }
    let y = 532. - v*284.;
    star(d,x,y,if hot {40.} else {32.},PI*v,8,if hot {PINK}else{col});
    d.dot(INK,x,y,10.);
    d.dot(PAPER,x-3.,y-3.,3.);
}

pub(super) fn draw(d: &mut Canvas<'_>, s: &Studio, shot: &Shot) {
    let t = s.time.beat(s.frame);
    let frame = if (20.0..23.0).contains(&t.rem_euclid(24.)) {
        s.time.frame(t - t.rem_euclid(24.) + 20.).min(s.time.frames-1)
    } else { s.frame };
    let b = Beat::new(t,s.live_param(8),s.live_param(9),s.mix.peaks[frame as usize] as f64);
    d.c.save();
    // The standalone recorder already owns a 1440 x 810 surface. A redundant
    // full-frame mask there would be copied on every CPU stroke and fill.
    // Keep an explicit boundary for letterboxed and nested views.
    let direct = s.deck.output.and_then(|i| super::super::deck::NAMES.get(i)).copied()
        == Some("desk/story/echo") && d.x == 0. && d.y == 0. && d.scale == 1.;
    if !direct {
        d.c.begin_path();
        d.c.rect(0.,0.,1440.,810.);
        d.c.clip();
    }
    d.c.set_line_cap("round");
    d.c.set_line_join("round");
    paper(d,b);
    if b.jam {
        machine(d,b);
        pad(d,b,shot);
    } else {
        copies(d,b);
        flecks(d,b);
        pad(d,b,shot);
        lead(d,b);
        poster(d,b);
    }
    rail(d,51.,8,s.live_param(8));
    rail(d,1383.,9,s.live_param(9));
    let hot = d.hit(Action::Play,1325.,24.,86.,86.);
    d.dot(PAPER,1368.,67.,42.);
    d.dot(INK,1368.,67.,37.);
    let col = if hot { PINK } else { LEMON };
    if s.playing {
        for x in [1357.,1371.] { d.rect(col,x,52.,8.,30.,2.); }
    } else {
        d.path(col,&[(1358.,49.),(1385.,67.),(1358.,85.)],0.);
    }
    d.c.restore();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clap_targets_follow_cues_and_the_freeze_holds() {
        for t in CLAPS {
            let b = Beat::new(t,0.5,0.5,0.5);
            assert_eq!(b.punch,1.);
            assert!(b.key().height > 90.);
        }
        let first = Beat::new(0.,0.5,0.5,0.).key();
        for f in 0..=300 {
            let b = Beat::new(f as f64 * 24. / 300.,0.5,0.5,0.);
            let r = b.key();
            assert!(r.x > 86. && r.right() < 1350. && r.y > 112. && r.bottom() < 810.);
            assert_eq!(b.freeze,(250..288).contains(&f));
            if f == 300 { assert_eq!((r.x,r.y),(first.x,first.y)); }
        }
    }
}
