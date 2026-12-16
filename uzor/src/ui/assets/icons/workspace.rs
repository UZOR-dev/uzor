//! Four turns of a woven loop unfold into the two rows of UZOR.
use crate::{render::RenderContext, Rect};

// Each strand follows M Q L Q Q L Q on a 28-unit grid. Straight sections
// keep their midpoint as a control so they can bend into the O and back.
type Strand = [(f64, f64); 11];

const LOOP: Strand = [
    (11.25, 16.25),
    (9.5, 14.5), (7.75, 12.75), (4., 9.),
    (1.5, 6.5), (4., 4.),
    (6.5, 1.5), (9., 4.),
    (10., 5.), (10.625, 5.625), (11.25, 6.25),
];

// Clockwise from the upper left. Both ends of the O meet as it opens.
const LETTERS: [Strand; 4] = [
    [ // U
        (11.5, 3.),
        (11.5, 4.25), (11.5, 5.5), (11.5, 8.),
        (11.5, 12.), (7.5, 12.),
        (3.5, 12.), (3.5, 8.),
        (3.5, 5.5), (3.5, 4.25), (3.5, 3.),
    ],
    [ // Z
        (16.5, 3.),
        (18.5, 3.), (20.5, 3.), (24.5, 3.),
        (22.5, 5.25), (20.5, 7.5),
        (18.5, 9.75), (16.5, 12.),
        (20.5, 12.), (22.5, 12.), (24.5, 12.),
    ],
    [ // R
        (16.5, 25.),
        (16.5, 20.5), (16.5, 16.), (21., 16.),
        (24.5, 16.), (24.5, 18.3),
        (24.5, 20.6), (21., 20.6),
        (20.5, 20.6), (22.5, 22.8), (24.5, 25.),
    ],
    [ // O
        (7.5, 16.),
        (11.5, 16.), (11.5, 20.5), (11.5, 20.5),
        (11.5, 25.), (7.5, 25.),
        (3.5, 25.), (3.5, 20.5),
        (3.5, 20.5), (3.5, 16.), (7.5, 16.),
    ],
];

/// Draw the Uzor workspace mark. Pass 0 for the knot and 1 for the
/// two-line wordmark. Both endpoints are valid static icons. Intermediate
/// positions are deterministic and can be traversed in either direction.
pub fn draw_mark(
    ctx: &mut dyn RenderContext,
    bounds: Rect,
    ink: &str,
    accent: &str,
    progress: f64,
) {
    draw_mark_with_ink(ctx, bounds, ink, accent, progress, false);
}

/// A single stroke colour preserves exactly the same folds in high contrast.
pub fn draw_mark_with_ink(
    ctx: &mut dyn RenderContext,
    bounds: Rect,
    ink: &str,
    accent: &str,
    progress: f64,
    monochrome: bool,
) {
    let size = bounds.width.min(bounds.height);
    if size <= 0. {
        return;
    }
    let scale = size / 28.;
    let left = bounds.x + (bounds.width - size) / 2.;
    let top = bounds.y + (bounds.height - size) / 2.;
    let t = progress.clamp(0., 1.);
    ctx.save();
    ctx.set_line_cap("round");
    ctx.set_line_join("round");
    ctx.set_stroke_width(2.45 * scale);
    for (turn, color) in ["#ffbe67", accent, "#50d6b1", ink].into_iter().enumerate() {
        // The U turns furthest. Sweep it around the corner to keep the
        // counter open instead of flattening the stroke halfway through.
        let swing = if turn == 0 { t * (1. - t) } else { 0. };
        let mut path = LOOP;
        for (point, (u, v)) in path.iter_mut().zip(LETTERS[turn]) {
            let (mut x, mut y) = *point;
            for _ in 0..turn {
                (x, y) = (28. - y, x);
            }
            let (dx, dy) = (u - x, v - y);
            *point = (
                left + scale * (x + t * dx - 0.30 * swing * dy),
                top + scale * (y + t * dy + 0.88 * swing * dx),
            );
        }
        let [a, b, c, d, e, f, g, h, i, j, k] = path;
        ctx.set_stroke_color(if monochrome { ink } else { color });
        ctx.begin_path();
        ctx.move_to(a.0, a.1);
        ctx.quadratic_curve_to(b.0, b.1, c.0, c.1);
        ctx.line_to(d.0, d.1);
        ctx.quadratic_curve_to(e.0, e.1, f.0, f.1);
        ctx.quadratic_curve_to(g.0, g.1, h.0, h.1);
        ctx.line_to(i.0, i.1);
        ctx.quadratic_curve_to(j.0, j.1, k.0, k.1);
        if turn == 2 && t > 0. {
            // Close the bowl of the R as its stem straightens.
            ctx.move_to(i.0, i.1);
            ctx.line_to(i.0 - 4. * t * scale, i.1);
        }
        ctx.stroke();
    }
    ctx.restore();
}
