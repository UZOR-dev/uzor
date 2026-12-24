#[path = "../common/ground.rs"]
mod ground;
pub use ground::{View, WIDTH, HEIGHT};
use crate::contact::{simplify, P, Wall};
pub use crate::contact::MAX_INK;
use crate::replay::{RADIUS, START};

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
