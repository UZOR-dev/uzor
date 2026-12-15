//! Paint chart marks and visible worksheet cells in the view's coordinate space.

use crate::{
    chart_view::{ChartView, Shape},
    range_view::{RangeView, Rect},
    workbook::At,
};
use uzor::render::RenderContext;

/// Paint the visible marks. Focus and hover refer to source sample offsets.
pub fn paint_marks(
    ctx: &mut dyn RenderContext,
    view: &ChartView,
    accent: &str,
    highlight: &str,
    focused: Option<usize>,
    hovered: Option<usize>,
) {
    ctx.save();
    let mut started = false;
    let mut has_segment = false;
    ctx.begin_path();
    for mark in &view.marks {
        if let Shape::Point { x, y } = mark.shape {
            if started {
                ctx.line_to(x, y);
                has_segment = true;
            } else {
                ctx.move_to(x, y);
            }
            started = true;
        }
    }
    if has_segment {
        ctx.set_stroke_color(accent);
        ctx.set_stroke_width(1.8);
        ctx.set_line_dash(&[]);
        ctx.set_line_cap("round");
        ctx.set_line_join("round");
        ctx.stroke();
    }

    for mark in &view.marks {
        match mark.shape {
            Shape::Bar(rect) => {
                let selected = focused == Some(mark.index) || hovered == Some(mark.index);
                ctx.set_fill_color(if selected { highlight } else { accent });
                ctx.fill_rect(rect.x, rect.y, rect.width, rect.height);
            }
            Shape::Point { x, y } => {
                let selected = focused == Some(mark.index) || hovered == Some(mark.index);
                if selected || view.marks.len() <= 28 {
                    ctx.set_fill_color(if selected { highlight } else { accent });
                    ctx.begin_path();
                    ctx.arc(x, y, if selected { 3.8 } else { 2.6 }, 0.0, std::f64::consts::TAU);
                    ctx.fill();
                }
            }
        }
    }
    ctx.restore();
}

/// Paint each visible cell with an independent clip in absolute coordinates.
pub fn paint_grid(
    ctx: &mut dyn RenderContext,
    view: &RangeView,
    mut content: impl FnMut(&mut dyn RenderContext, At, Rect),
) {
    for (at, rect) in view.cells() {
        ctx.save();
        ctx.clip_rect(rect.x, rect.y, rect.width, rect.height);
        content(ctx, at, rect);
        ctx.restore();
    }
}
