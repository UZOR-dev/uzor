use super::{Camera, Device, Hit, Layout, Rect, Simulator, State};
use crate::render::RenderContext;
use crate::ui::widgets::universal::tokens::DEVICE_DIM;

/// Device colours and text are supplied by the presentation, including
/// the status string. No wall clock is consulted on playback.
pub struct Skin<'a> {
    pub frame: &'a str,
    pub chrome: &'a str,
    pub ink: &'a str,
    pub accent: &'a str,
    pub glass: &'a str,
    pub title: &'a str,
}

fn fill(ctx: &mut dyn RenderContext, r: Rect, radius: f64, color: &str) {
    ctx.set_fill_color(color);
    ctx.fill_rounded_rect(r.x, r.y, r.width, r.height, radius);
}

impl Simulator {
    /// Paint a native surface into the supplied rectangle. The callback
    /// gets the same stage-space geometry as hit testing. It is skipped
    /// when the surface is hidden. Clipping is scoped to the callback.
    pub fn paint(&self, ctx: &mut dyn RenderContext, area: Rect, skin: &Skin<'_>,
                 draw: impl FnOnce(&mut dyn RenderContext, Layout)) {
        let Some(l) = self.layout(area) else { return };
        let s = l.scale;
        ctx.save();
        fill(ctx, l.body, l.radius, skin.frame);
        fill(ctx, l.body.inset(2.0 * s), l.radius - 2.0 * s, skin.chrome);
        ctx.set_fill_color(skin.ink);
        ctx.set_font(&format!("{}px sans-serif", 13.0 * s));
        if self.state == State::Minimized {
            ctx.begin_path();
            ctx.rect(l.body.x, l.body.y, l.body.width, l.body.height);
            ctx.clip();
            ctx.fill_text_centered(skin.title, l.body.center_x(), l.body.center_y());
            ctx.restore();
            return;
        }
        let top = l.top;
        let label = match self.device {
            Device::Phone { camera } => {
                let w = match camera { Camera::None => 0.0, Camera::Island => 66.0, Camera::Hole => 12.0 } * s;
                if w > 0.0 {
                    fill(ctx, Rect::new(top.center_x() - w / 2.0, top.center_y() - 6.0*s, w, 12.0*s), 6.0*s, skin.glass);
                }
                let home = l.bottom;
                fill(ctx, Rect::new(home.center_x() - home.width * 0.16, home.center_y() - 2.0*s,
                    home.width * 0.32, 4.0*s), 2.0*s, skin.ink);
                let battery = Rect::new(top.right() - 36.0*s, top.center_y() - 4.0*s, 20.0*s, 8.0*s);
                fill(ctx, battery, 2.0*s, skin.ink);
                fill(ctx, battery.inset(1.0*s), s, skin.chrome);
                fill(ctx, battery.inset(2.0*s), s, skin.accent);
                Rect::new(top.x + 8.0*s, top.y, (top.width - w) / 2.0 - 14.0*s, top.height)
            }
            Device::Desktop { controls_left } => {
                for (id, rect) in l.controls {
                    let (x, y) = (rect.center_x(), rect.center_y());
                    let color = if id == Hit::Close { skin.accent } else { skin.ink };
                    if controls_left {
                        fill(ctx, Rect::new(x-5.0*s, y-5.0*s, 10.0*s, 10.0*s), 5.0*s, color);
                    } else {
                        ctx.set_stroke_color(color);
                        ctx.set_stroke_width(1.4*s);
                        let a = 4.5*s;
                        match id {
                            Hit::Maximize => ctx.stroke_rect(x-a, y-a, a*2.0, a*2.0),
                            Hit::Minimize => fill(ctx, Rect::new(x-a, y, a*2.0, s), 0.5*s, color),
                            _ => {
                                ctx.begin_path();
                                ctx.move_to(x-a, y-a);
                                ctx.line_to(x+a, y+a);
                                ctx.move_to(x-a, y+a);
                                ctx.line_to(x+a, y-a);
                                ctx.stroke();
                            }
                        }
                    }
                }
                Rect::new(top.x + if controls_left { 90.0*s } else { 6.0*s },
                    top.y, top.width - 96.0*s, top.height)
            }
        };
        ctx.save();
        ctx.clip_rect(label.x, label.y, label.width, label.height);
        ctx.set_fill_color(skin.ink);
        ctx.fill_text_centered(skin.title, label.center_x(), label.center_y());
        ctx.restore();
        let r = l.screen;
        ctx.save();
        ctx.clip_rect(r.x, r.y, r.width, r.height);
        ctx.set_fill_color(skin.glass);
        ctx.fill_rect(r.x, r.y, r.width, r.height);
        ctx.save();
        draw(ctx, l);
        ctx.restore();
        if self.brightness < 1.0 || self.shade > 0.0 {
            ctx.set_fill_color_alpha(DEVICE_DIM, (1.0 - self.brightness)*0.72 + self.shade*0.2);
            ctx.fill_rect(r.x, r.y, r.width, r.height);
        }
        if self.shade > 0.0 {
            let y = r.y - (1.0 - self.shade)*48.0*s;
            fill(ctx, Rect::new(r.x, y - 10.0*s, r.width, 56.0*s), 10.0*s, skin.chrome);
            let slider = Rect::new(l.slider.x, y + 18.0*s, l.slider.width, 5.0*s);
            fill(ctx, slider, 2.5*s, skin.glass);
            let x = slider.x + slider.width * self.brightness;
            fill(ctx, Rect::new(slider.x, slider.y, x - slider.x, slider.height), 2.5*s, skin.accent);
            fill(ctx, Rect::new(x - 7.0*s, slider.center_y() - 7.0*s, 14.0*s, 14.0*s), 7.0*s, skin.ink);
        }
        ctx.restore();
        ctx.restore();
    }
}

impl Layout {
    /// Paint a recording or remote frame at its native aspect, without
    /// fitting the OS chrome into the content again.
    pub fn draw_rgba(self, ctx: &mut dyn RenderContext, frame: &[u8], w: u32, h: u32) -> bool {
        let Some(r) = self.contain(w, h) else { return false };
        if (w as usize).checked_mul(h as usize).and_then(|n| n.checked_mul(4)) != Some(frame.len()) {
            return false;
        }
        let Some(images) = ctx.image_painter() else { return false };
        images.draw_image_rgba(frame, w, h, r.x, r.y, r.width, r.height);
        true
    }
}
