//! Read-only scene renderer. Both lenses consume the exact same world samples.
use crate::contact::{Contact, P, Wall};
use crate::lab::Lab;
use crate::replay::{Trace, RADIUS, START};
use crate::sketch::{View, HEIGHT, WIDTH};
use crate::ui::{Draw, INK, LIME, MUTE, ORANGE, WHITE};

fn xy(p: P) -> (f64, f64) { (p.0, p.1) }

fn arrow(d: &mut Draw, a: P, b: P, color: &str, width: f64) {
    let v = (b - a) * (1. / (b - a).len().max(0.01));
    let back = b - v * (3.5 * width);
    let r = v.perp() * (2.1 * width);
    d.path(color, &[xy(a), xy(back)], width);
    d.path(color, &[xy(back + r), xy(b), xy(back - r)], 0.);
}

fn field(d: &mut Draw, view: View) {
    let ground = |x, z| xy(view.project(P(x, z), 0.));
    let deck = [ground(-7., -4.), ground(7., -4.), ground(7., 4.), ground(-7., 4.)];
    if view == View::Perspective {
        // A bank of small runway lights gives the far edge a depth reference.
        for i in 0..31 {
            let x = 9. + i as f64 * 19.4;
            let h = (i * 13 % 19) as f64;
            d.rect("#1c3041", x, 72. - h, 17., 42. + h, 1.);
            d.rect("#375063", x + 3., 75. - h, 8., 2., 0.);
        }
        for i in 0..4 {
            let z = -4.35 - i as f64 * 0.33;
            d.path("#365064", &[ground(-9., z), ground(9., z)], 1.);
        }
        let lip = |x| xy(view.project(P(x, 4.), -0.5));
        d.path("#090f18", &[deck[2], deck[3], lip(-7.), lip(7.)], 0.);
        for i in 0..28 {
            let x = i as f64 * 0.5 - 7.;
            d.path("#344e62", &[ground(x, 4.), lip(x + 0.2)], 3.);
        }
    }
    d.path("#203b4b", &deck, 0.);
    for i in -14..=14 {
        let x = i as f64 * 0.5;
        let color = if i % 2 == 0 { "#325264" } else { "#274453" };
        d.path(color, &[ground(x, -4.), ground(x, 4.)], 1.);
    }
    for i in -8..=8 {
        let z = i as f64 * 0.5;
        let color = if i % 2 == 0 { "#325264" } else { "#274453" };
        d.path(color, &[ground(-7., z), ground(7., z)], 1.);
    }
    for ix in -3..=3 {
        for iz in -1..=1 {
            let (x, z) = (ix as f64 * 2., iz as f64 * 2.);
            d.path("#648799", &[ground(x - 0.08, z), ground(x + 0.08, z)], 1.2);
            d.path("#648799", &[ground(x, z - 0.08), ground(x, z + 0.08)], 1.2);
        }
    }
    for z in [-4., 4.] {
        d.path("#6b8c9a", &[ground(-7., z), ground(7., z)], 2.);
        for i in 0..14 {
            let x = i as f64 - 7.;
            d.path(if i % 2 == 0 { "#98c8da" } else { "#101e2b" },
                &[ground(x, z), ground(x + 0.96, z)], 4.);
        }
    }
    for x in [-6., 6.] {
        let color = if x < 0. { "#598689" } else { "#83aabe" };
        for i in -15..15 {
            let z = i as f64 * 0.25;
            let a = x + (i % 2 == 0) as u8 as f64 * 0.12;
            d.path(color, &[ground(a, z), ground(a, z + 0.25)], 3.);
        }
    }
    for x in [-4.6, -2.6, 2.6, 4.6] {
        for z in [-3.1, 3.1] {
            for j in [0., 0.19] {
                d.path("#477082", &[ground(x + j, z - 0.18), ground(x + j + 0.17, z),
                    ground(x + j, z + 0.18)], 2.3);
            }
        }
    }
}

fn lane(d: &mut Draw, v: View, trace: &Trace, t: usize, color: &str, width: f64) {
    let mut pts: Vec<_> = (0..t).step_by(3).map(|k| xy(v.project(trace.poses[k].p, 0.))).collect();
    pts.push(xy(v.project(trace.poses[t].p, 0.)));
    d.path(color, &pts, width);
}

fn wall(d: &mut Draw, v: View, w: &Wall, preview: bool, selected: Option<usize>) {
    let color = if preview { "#ffc776" } else { ORANGE };
    let q = |p| v.project(p, 0.);
    for e in w.edges() {
        let (a, b) = (q(e.a), q(e.b));
        let offset = e.normal * RADIUS;
        let front = [xy(q(e.a + offset)), xy(q(e.b + offset))];
        d.path("#80d2f227", &[xy(a), front[0], front[1], xy(b)], 0.);
        d.c.set_line_dash(&[4., 4.]);
        d.path("#ade1f5", &front, 1.4);
        d.c.set_line_dash(&[]);
        let back = [xy(q(e.a - offset)), xy(q(e.b - offset))];
        d.path("#ff6a493c", &[xy(a), back[0], back[1], xy(b)], 0.);
        let steps = ((e.b - e.a).len() / 0.8).ceil() as usize;
        for i in 0..steps {
            let p = e.a + (e.b - e.a) * ((i as f64 + 0.5) / steps as f64);
            arrow(d, q(p), q(p - e.normal * 0.5), color, 1.8);
        }
        if v == View::Perspective {
            let top = |p| xy(v.project(p, 0.48));
            d.path("#a64435ca", &[xy(a), top(e.a), top(e.b), xy(b)], 0.);
            d.path("#ffc491", &[top(e.a), top(e.b)], 2.);
        }
        d.path("#ff6f482d", &[xy(a), xy(b)], 11.);
        d.path(color, &[xy(a), xy(b)], 4.);
    }
    for (i, &p) in w.points.iter().enumerate() {
        let P(x, y) = q(p);
        if selected == Some(i) { d.dot(WHITE, x, y, 10.); }
        d.dot(INK, x, y, 7.);
        d.dot(color, x, y, 5.);
        d.dot(INK, x, y, 2.);
    }
}

fn disc(d: &mut Draw, v: View, p: P, ghost: bool) {
    let ring = |r: f64, h: f64| {
        (0..=32).map(|i| {
            let a = std::f64::consts::TAU * i as f64 / 32.;
            xy(v.project(p + P(a.cos(), a.sin()) * r, h))
        }).collect::<Vec<_>>()
    };
    if ghost {
        d.path("#b0d6ed91", &ring(RADIUS, 0.), 1.6);
        return;
    }
    d.path("#091722a0", &ring(RADIUS * 1.32, -0.05), 0.);
    d.path("#8be3a333", &ring(RADIUS * 1.65, 0.), 0.);
    d.path("#121e2c", &ring(RADIUS, 0.), 0.);
    d.path("#78a136", &ring(RADIUS, 0.055), 0.);
    d.path(LIME, &ring(RADIUS, 0.14), 0.);
    d.path("#edffc9", &ring(RADIUS * 0.91, 0.14), 1.2);
    let mark = |x, y| xy(v.project(p + P(x, y), 0.15));
    d.path(INK, &[mark(-0.12,-0.17), mark(0.18,0.), mark(-0.12,0.17), mark(-0.03,0.)], 0.);
}

fn impact(d: &mut Draw, v: View, c: Contact) {
    let a = v.project(c.point, 0.);
    let b = v.project(c.point + c.normal * 1.12, 0.);
    arrow(d, a, b, WHITE, 2.3);
    d.dot("#ff704454", a.0, a.1, 12.);
    d.dot(ORANGE, a.0, a.1, 7.);
    d.dot(WHITE, a.0, a.1, 4.);
}

pub fn render(d: &mut Draw, lab: &Lab, v: View) {
    let t = lab.clock.tick;
    let pose = lab.trace.poses[t];
    d.c.save();
    d.c.clip_rect(0., 0., WIDTH, HEIGHT);
    d.c.begin_path();
    d.c.rect(0., 0., WIDTH, HEIGHT);
    d.c.fill_radial_gradient(300., 200., 355., &[(0., "#29455c"), (1., "#101e2b")],
        0., 0., WIDTH, HEIGHT);
    field(d, v);
    let end = lab.baseline.poses.len() - 1;
    d.c.set_line_dash(&[6., 6.]);
    lane(d, v, &lab.baseline, end, "#c2dae6b0", 1.8);
    d.c.set_line_dash(&[]);
    if lab.scene.stroke.is_some() {
        lane(d, v, &lab.trace, end, "#b7f46766", 2.);
    }
    lane(d, v, &lab.trace, t, "#a9f5492b", 9.);
    lane(d, v, &lab.trace, t, LIME, 2.8);
    let p = v.project(START, 0.);
    d.dot(LIME, p.0, p.1, 3.);
    if let Some(s) = lab.stroke() {
        if let Some(w) = &s.wall {
            wall(d, v, w, lab.draft.is_some(), lab.selected);
        } else if s.view == v {
            d.path(ORANGE, &s.raw.iter().copied().map(xy).collect::<Vec<_>>(), 2.);
        }
    }
    let before = lab.baseline.poses[t].p;
    if (pose.p - before).len() > 0.1 { disc(d, v, before, true); }
    disc(d, v, pose.p, false);
    if lab.draft.is_none() {
        if let Some(c) = pose.support.or_else(|| lab.trace.events.iter().rev()
            .find(|e| e.start && e.tick <= t && t - e.tick < 20).map(|e| e.hit)) {
            impact(d, v, c);
        }
    }
    let top = v == View::Top;
    d.label(if top { "01    ВИД СВЕРХУ" } else { "02    ПЕРСПЕКТИВА" }, 18., 20., 13, WHITE);
    d.end(if top { "Шаг сетки  0,5 м" } else { "Наклон  48°" }, WIDTH - 18., 20., 13, MUTE);
    if top {
        d.label(&format!("X  {:+.2}       Z  {:+.2}", pose.p.0, pose.p.1), 18., 380., 14, WHITE);
        d.end("disc-01", WIDTH - 18., 380., 13, MUTE);
    } else {
        d.label(if lab.draft.is_some() { "Предпросмотр" } else if pose.support.is_some() {
            "Контакт" } else { "Свободный ход" }, 18., 380., 14, WHITE);
        if lab.wall().is_some() { d.end("wall-01", WIDTH - 18., 380., 13, ORANGE); }
    }
    d.c.restore();
}
