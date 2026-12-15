//! Stacked allocation ribbons with exact pointer mapping.
//! Input and paint share the same horizontal cubic. All coordinates are
//! logical units. An index always addresses the caller's original row.

mod ease;
mod edges;
mod pick;
mod projection;
#[cfg(test)]
mod tests;

/// Horizontal control point inset as a fraction of the width.
pub const INSET: f64 = 0.43;

/// The start and end intervals, in order [top, bottom, top, bottom].
pub type Band = [f64; 4];

/// Stack [0, height] at the left. On the right each strip is centered on its
/// output row and capped at 85% of the row pitch. The left edge encodes
/// quantity, the right edge provides label separation. Retain all zero rows.
pub fn project(values: &[u32], height: f64, first: f64, pitch: f64) -> Option<Vec<Band>> {
    projection::project(values, height, first, pitch)
}

/// Pick at normalized screen X and local Y. The last matching band wins.
/// Invalid geometry is skipped, including NaNs and inverted intervals.
pub fn hit(rows: &[Band], x: f64, y: f64) -> Option<usize> {
    pick::pick(rows, x, y)
}

/// The half-open vertical extent of a strip at a given screen fraction.
pub fn extent(row: Band, x: f64) -> Option<[f64; 2]> {
    edges::span(row, ease::blend(x)?)
}

/// Fill one band in the host's current coordinate system. Apply translation
/// in the host for a non-zero baseline. Controls match the picking curve.
#[cfg(feature = "figures")]
pub fn paint(ctx: &mut dyn uzor::render::RenderContext, row: Band, left: f64, right: f64, color: &str) {
    if !left.is_finite() || !right.is_finite() || right <= left || edges::span(row, 0.).is_none() {
        return;
    }
    let [a, b, c, d] = row;
    let u = (1. - INSET) * left + INSET * right;
    let v = INSET * left + (1. - INSET) * right;
    ctx.begin_path();
    ctx.move_to(left, a);
    ctx.bezier_curve_to(u, a, v, c, right, c);
    ctx.line_to(right, d);
    ctx.bezier_curve_to(v, d, u, b, left, b);
    ctx.close_path();
    ctx.set_fill_color(color);
    ctx.fill();
}
