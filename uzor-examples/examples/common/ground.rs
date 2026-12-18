//! Both fixed viewports use logical pixels. The host removes letterboxing before
//! recording the samples. Ground edits never depend on the current window size.
use uzor_framework::production::{dynamics::Camera, geometry::V3};

use uzor_simulation::contact::{P, Wall};

pub const WIDTH: f64 = 600.;
pub const HEIGHT: f64 = 400.;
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
