//! Both fixed viewports use logical pixels. The host removes letterboxing before
//! recording the samples. Ground edits never depend on the current window size.
use uzor_framework::production::{dynamics::Camera, geometry::V3};

use crate::contact::{P, Wall};
use crate::replay::{RADIUS, START};

pub const WIDTH: f64 = 600.;
pub const HEIGHT: f64 = 400.;
pub const MAX_INK: usize = 2048;
pub const MAX_VERTICES: usize = 128;
const EYE: V3 = V3(0., 10., 10.);
const TARGET: V3 = V3(0., 0., 1.1);
const FOCAL: f32 = 1.18;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View { Top, Perspective }

impl View {
    pub fn name(self) -> &'static str {
        match self { Self::Top => "top", Self::Perspective => "perspective" }
    }

    pub fn project(self, p: P, height: f64) -> P {
        match self {
            Self::Top => P(WIDTH / 2., HEIGHT / 2.) + p * 40.,
            Self::Perspective => {
                let lens = Camera::look_at(EYE, TARGET, FOCAL, (WIDTH / HEIGHT) as f32).unwrap();
                // Only finite points inside the stage (in front of the camera) are drawn.
                let q = lens.project(V3(p.0 as f32, height as f32, p.1 as f32)).unwrap();
                P(q.0 as f64 * WIDTH, q.1 as f64 * HEIGHT)
            }
        }
    }

    pub fn ground(self, pixel: P) -> Option<P> {
        let local = pixel - P(WIDTH / 2., HEIGHT / 2.);
        let p = match self {
            Self::Top => local * (1. / 40.),
            Self::Perspective => {
                let ahead = (TARGET - EYE).unit();
                let right = ahead.cross(V3(0., 1., 0.)).unit();
                let up = right.cross(ahead);
                let f = HEIGHT as f32 * FOCAL;
                let ray = ahead + right * (local.0 as f32 / f) - up * (local.1 as f32 / f);
                if ray.1 >= -1e-5 { return None; }
                let q = EYE + ray * (-EYE.1 / ray.1);
                P(q.0 as f64, q.2 as f64)
            }
        };
        (p.0.abs() <= 7.00001 && p.1.abs() <= 4.00001).then_some(p)
    }

    pub fn vertex(self, wall: &Wall, pixel: P) -> Option<usize> {
        wall.points.iter().enumerate().map(|(i, &p)| {
            (i, (self.project(p, 0.) - pixel).len())
        }).filter(|&(_, d)| d <= 12.).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub view: View,
    pub tick: usize,
    pub raw: Vec<P>,
    /// None means an unresolved mark, never a partial collider.
    pub wall: Option<Wall>,
}

impl Stroke {
    pub fn draw(view: View, tick: usize, raw: Vec<P>, block_left: bool) -> Self {
        let ground: Option<Vec<_>> = raw.iter().map(|&p| view.ground(p)).collect();
        let wall = ground.and_then(|points| {
            let points = simplify(&points)?;
            Some(Wall { points, block_left })
        });
        Self { view, tick, raw, wall }
    }

    pub fn example(tick: usize) -> Self {
        let raw = [P(0.9, -2.9), P(-0.2, -0.65), P(1.25, 1.75)]
            .map(|p| View::Top.project(p, 0.)).to_vec();
        Self::draw(View::Top, tick, raw, true)
    }

    pub fn valid(&self) -> Result<&Wall, &'static str> {
        let w = self.wall.as_ref().ok_or("pending ground projection")?;
        if w.points.windows(2).any(|ab| (ab[0] - ab[1]).len() < 0.025)
            || (w.points[0] - w.points[w.points.len() - 1]).len() < 0.025 {
            return Err("draw an open line");
        }
        if w.edges().any(|e| (e.closest(START) - START).len() < RADIUS) {
            return Err("wall overlaps the start");
        }
        Ok(w)
    }
}

// Douglas-Peucker in world units. The raw sample order remains available.
fn simplify(p: &[P]) -> Option<Vec<P>> {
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
