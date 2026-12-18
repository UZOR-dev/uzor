//! Swept disc against a directed, open polyline on XZ. The wall is thin.
//! A normal points to the clear side. A motor can keep pushing into a wall.
use std::ops::{Add, Mul, Sub};
use serde::{Deserialize, Serialize};

pub const EPS: f64 = 1e-8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct P(pub f64, pub f64);

impl Add for P {
    type Output = Self;
    fn add(self, b: P) -> P { P(self.0 + b.0, self.1 + b.1) }
}
impl Sub for P {
    type Output = Self;
    fn sub(self, b: P) -> P { P(self.0 - b.0, self.1 - b.1) }
}
impl Mul<f64> for P {
    type Output = Self;
    fn mul(self, s: f64) -> P { P(self.0 * s, self.1 * s) }
}
impl P {
    pub fn dot(self, b: Self) -> f64 { self.0 * b.0 + self.1 * b.1 }
    pub fn len(self) -> f64 { self.dot(self).sqrt() }
    pub fn perp(self) -> Self { P(-self.1, self.0) }
    pub fn pair(self) -> [f64; 2] { [self.0, self.1] }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wall {
    pub points: Vec<P>,
    /// Left of the stroke as seen from above (+Z runs down the image).
    pub block_left: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Contact {
    pub point: P,
    pub normal: P,
    pub edge: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct Motion {
    pub to: P,
    /// Includes a grazing touch that starts and ends inside this step.
    pub first: Option<Contact>,
    pub resting: Option<Contact>,
}

#[derive(Clone, Copy)]
pub struct Edge {
    pub a: P,
    pub b: P,
    pub normal: P,
    axis: P,
    len: f64,
    index: usize,
}

impl Edge {
    pub fn closest(self, p: P) -> P {
        self.a + self.axis * (p - self.a).dot(self.axis).clamp(0., self.len)
    }

    fn contact(self, point: P, normal: P) -> Contact {
        Contact { point, normal, edge: self.index }
    }

    // The inflated finite segment has a straight face and two round ends.
    // The back is permeable, including the back half of each end cap.
    fn sweep(self, p: P, d: P, r: f64, mut visit: impl FnMut(f64, Contact)) {
        let v = d.dot(self.normal);
        if v < -EPS {
            let t = (r - (p - self.a).dot(self.normal)) / v;
            if (-EPS..=1. + EPS).contains(&t) {
                let x = (p + d * t - self.a).dot(self.axis);
                if (-EPS..=self.len + EPS).contains(&x) {
                    visit(t.clamp(0., 1.), self.contact(self.a + self.axis * x, self.normal));
                }
            }
        }
        let length = d.len();
        if length <= EPS { return; }
        let unit = d * (1. / length);
        for (c, sign) in [(self.a, -1.), (self.b, 1.)] {
            let offset = c - p;
            let gap = offset.dot(unit.perp());
            let chord = r * r - gap * gap;
            if chord < -EPS * EPS { continue; }
            let t = (offset.dot(unit) - chord.max(0.).sqrt()) / length;
            if !(-EPS..=1. + EPS).contains(&t) { continue; }
            let n = (p + d * t - c) * (1. / r);
            if n.dot(self.axis) * sign >= -EPS && n.dot(self.normal) >= -EPS {
                visit(t.clamp(0., 1.), self.contact(c, n));
            }
        }
    }
}

impl Wall {
    pub fn edges(&self) -> impl Iterator<Item = Edge> + '_ {
        self.points.windows(2).enumerate().filter_map(|(index, ab)| {
            let (a, b) = (ab[0], ab[1]);
            let len = (b - a).len();
            if len <= EPS { return None; }
            let axis = (b - a) * (1. / len);
            let normal = axis.perp() * if self.block_left { 1. } else { -1. };
            Some(Edge { a, b, normal, axis, len, index })
        })
    }

    fn support(&self, p: P, r: f64) -> Option<Contact> {
        self.edges().find_map(|e| {
            let q = e.closest(p);
            let arm = p - q;
            ((arm.len() - r).abs() <= EPS && arm.dot(e.normal) >= -EPS)
                .then(|| e.contact(q, arm * (1. / r)))
        })
    }

    // A tangent step around a round cap ends just outside the circle. While
    // the drive still presses inward, constrain the centre to the arc. On
    // transfer to an adjacent face use its nearer support. Never pull a
    // separating body back, or snap across an unrelated part of the stroke.
    fn follow_cap(&self, p: P, drive: P, r: f64, edge: usize) -> P {
        let Some((e, q, dist)) = self.edges().filter(|e| e.index.abs_diff(edge) <= 1)
            .map(|e| {
                let q = e.closest(p);
                (e, q, (p - q).len())
            }).min_by(|a, b| a.2.total_cmp(&b.2)) else { return p };
        let arm = p - q;
        if dist <= r + EPS || dist > r.hypot(drive.len().min(r * 0.25)) + EPS
            || arm.dot(e.normal) < 0. || drive.dot(arm) >= 0. {
            return p;
        }
        let next = q + arm * (r / dist);
        if self.edges().any(|e| (next - e.closest(next)).len() < r - EPS) { p } else { next }
    }

    pub fn slide(&self, from: P, delta: P, radius: f64) -> Motion {
        let (mut p, mut d) = (from, delta);
        let mut first = self.support(p, radius);
        let mut constrained = None;
        // Re-sweep the unused tangent after impact. In a tight corner stop
        // conservatively if the budget runs out. Never take an unchecked step.
        for _ in 0..8 {
            if d.len() <= EPS { break; }
            let mut touch = None;
            let mut stop = None;
            for e in self.edges() {
                e.sweep(p, d, radius, |t, c| {
                    if touch.is_none_or(|(time, _)| t < time) { touch = Some((t, c)); }
                    if d.dot(c.normal) < -EPS && stop.is_none_or(|(time, _)| t < time) {
                        stop = Some((t, c));
                    }
                });
            }
            first = first.or(touch.map(|(_, c)| c));
            let Some((t, hit)) = stop else {
                p = p + d;
                if let Some(edge) = constrained {
                    p = self.follow_cap(p, delta, radius, edge);
                }
                break;
            };
            constrained = Some(hit.edge);
            p = p + d * t;
            d = (d - hit.normal * d.dot(hit.normal)) * (1. - t);
        }
        let resting = self.support(p, radius);
        Motion { to: p, first: first.or(resting), resting }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Event {
    pub tick: usize,
    pub start: bool,
    pub hit: Contact,
}

// A bend can change the supporting edge while the object pair stays in contact.
#[derive(Default)]
pub struct Pair(Option<Contact>);

impl Pair {
    pub fn observe(&mut self, tick: usize, motion: Motion, out: &mut Vec<Event>) {
        if self.0.is_none() {
            if let Some(hit) = motion.first {
                out.push(Event { tick, start: true, hit });
            }
        }
        if motion.resting.is_none() {
            if let Some(hit) = self.0.or(motion.first) {
                out.push(Event { tick, start: false, hit });
            }
        }
        self.0 = motion.resting;
    }
}

pub const MAX_INK: usize = 2048;
pub const MAX_VERTICES: usize = 128;

// Douglas-Peucker in world units. The raw sample order remains available.
pub fn simplify(p: &[P]) -> Option<Vec<P>> {
    if !(2..=MAX_INK).contains(&p.len()) { return None; }
    let last = p.len() - 1;
    let mut stack = vec![(0, last)];
    let mut out = vec![p[0]];
    while let Some((i, j)) = stack.pop() {
        let d = p[j] - p[i];
        let mut farthest = 0.055;
        let mut split = None;
        for k in i+1..j {
            let t = (p[k] - p[i]).dot(d) / d.dot(d).max(1e-12);
            let error = (p[k] - (p[i] + d * t.clamp(0., 1.))).len();
            if error > farthest { farthest = error; split = Some(k); }
        }
        if let Some(k) = split {
            stack.push((k, j));
            stack.push((i, k));
        } else {
            if out.len() >= MAX_VERTICES { return None; }
            out.push(p[j]);
        }
    }
    Some(out)
}
