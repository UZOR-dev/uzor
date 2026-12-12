//! Box paths for the kit's rounded corners, for any [`RenderContext`].

use crate::render::RenderContext;
use crate::types::Rect;

/// CSS-style rounded rect (circular corners as cubic Béziers).
pub(crate)fn round_rect(ctx: &mut dyn RenderContext, r: Rect, rad: f64) {
    let rad = rad.min(r.height / 2.0).min(r.width / 2.0).max(0.0);
    let k = rad * 0.552_284_749_8;
    let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.width, r.y + r.height);
    ctx.begin_path();
    ctx.move_to(x0 + rad, y0);
    ctx.line_to(x1 - rad, y0);
    ctx.bezier_curve_to(x1 - rad + k, y0, x1, y0 + rad - k, x1, y0 + rad);
    ctx.line_to(x1, y1 - rad);
    ctx.bezier_curve_to(x1, y1 - rad + k, x1 - rad + k, y1, x1 - rad, y1);
    ctx.line_to(x0 + rad, y1);
    ctx.bezier_curve_to(x0 + rad - k, y1, x0, y1 - rad + k, x0, y1 - rad);
    ctx.line_to(x0, y0 + rad);
    ctx.bezier_curve_to(x0, y0 + rad - k, x0 + rad - k, y0, x0 + rad, y0);
    ctx.close_path();
}

/// The path of [`round_rect`]: the current path is replaced, nothing is painted.
pub fn path_round_rect(ctx: &mut dyn RenderContext, r: Rect, rad: f64) {
    round_rect(ctx, r, rad);
}

