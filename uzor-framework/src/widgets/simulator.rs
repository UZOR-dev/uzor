//! Mount a device inside a standalone kit paint slot or a DOM paint slot.
//! Keep one DeviceSlot per surface. Process chrome before drawing the
//! callback. The host chooses how to handle hits in the clipped surface.

use super::kit::SlotFrame;
use crate::types::gesture::Gesture;
use uzor::render::RenderContext;
use uzor::types::Rect;
pub use uzor::ui::widgets::universal::frame_view::device::{Camera, Device, Hit, Layout, Simulator, Skin, State};

/// Position and intent in the visible logical viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    /// Local coordinates, absent on the bezel, over other widgets or under the shade.
    pub pointer: Option<(f64, f64)>,
    /// One mouse click or touch tap in the content.
    pub click: Option<(f64, f64)>,
    /// Wheel delta in logical screen points.
    pub wheel: (f64, f64),
}

/// Interaction state shared between consecutive paint calls.
pub struct DeviceSlot {
    /// Change the device, orientation or window state independently of the app.
    pub simulator: Simulator,
    mouse: Option<(f64, f64)>,
    area: Option<Rect>,
}

impl DeviceSlot {
    /// Create an interactive preview.
    pub fn new(simulator: Simulator) -> Self {
        Self { simulator, mouse: None, area: None }
    }

    /// Drop any pending chrome gesture, for example on focus loss.
    pub fn cancel(&mut self) {
        self.mouse = None;
        self.simulator.cancel();
    }

    fn input(&mut self, f: &SlotFrame<'_>) -> Input {
        let r = f.rect;
        if self.area != Some(r) {
            self.cancel();
            self.area = Some(r);
        }
        let sim = &mut self.simulator;
        let mut tap = None;
        let mut end = false;
        for g in &f.gestures {
            match *g {
                Gesture::PanStart { origin, pos, .. } => {
                    sim.press(r, origin.x, origin.y);
                    sim.drag(r, pos.x, pos.y);
                }
                Gesture::Pan { pos, .. } => sim.drag(r, pos.x, pos.y),
                Gesture::PanEnd { pos, .. } => {
                    sim.release(r, pos.x, pos.y);
                    end = true;
                }
                Gesture::Tap { pos } => tap = Some((pos.x, pos.y)),
                _ => {}
            }
        }
        let mut click = None;
        let local = |hit| if let Hit::Surface(x, y) = hit { Some((x,y)) } else { None };
        if let Some((x, y)) = f.pressed {
            if self.mouse.is_none() { sim.press(r, x, y); }
            self.mouse = f.pressed;
            sim.drag(r, x, y);
        } else if let Some(last) = self.mouse.take() {
            let (x, y) = f.pointer.unwrap_or(last);
            if f.clicked { click = local(sim.hit(r, x, y)); }
            if f.pointer.is_none() { sim.cancel(); } else { sim.release(r, x, y); }
        } else if let Some((x,y)) = tap.or(f.pointer.filter(|_| f.clicked && !end)) {
            click = local(sim.press(r, x, y));
            sim.release(r, x, y);
        }
        let pointer = f.pointer.and_then(|(x,y)| local(sim.hit(r, x, y)));
        let wheel = match (pointer, sim.layout(r)) {
            (Some(_), Some(l)) => (f.wheel.0/l.scale, f.wheel.1/l.scale),
            _ => (0.0, 0.0),
        };
        Input { pointer, click, wheel }
    }

    /// Call inside `kit::paint_slot(id, rect).paint(cx, |ctx, frame| ...)`
    /// or `DomBuilder::paint_slots`. The draw callback runs only while visible.
    pub fn paint(&mut self, ctx: &mut dyn RenderContext, frame: &SlotFrame<'_>, skin: &Skin<'_>,
                 draw: impl FnOnce(&mut dyn RenderContext, Layout, Input)) {
        let input = self.input(frame);
        self.simulator.paint(ctx, frame.rect, skin, |ctx, layout| draw(ctx, layout, input));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::window::Point;

    #[test]
    fn tap_and_click_together_open_the_shade_once() {
        let mut slot = DeviceSlot::new(Simulator::new(Device::Phone { camera: Camera::Hole }, 400, 800));
        let mut f = SlotFrame { rect: Rect::new(0.0,0.0,200.0,400.0), clicked: true,
            gestures: vec![Gesture::Tap { pos: Point::new(100.0, 12.0) }],
            pointer: Some((100.0,12.0)), ..Default::default() };
        assert_eq!(slot.input(&f).click, None);
        assert_eq!(slot.simulator.shade(), 1.0);
        f.gestures.clear();
        f.pointer = Some((100.0,200.0));
        f.wheel = (0.0, 4.0);
        assert_eq!(slot.input(&f).click, None);
        assert_eq!(slot.simulator.shade(), 0.0);
        let input = slot.input(&f);
        assert_eq!(input.click, Some((191.0,357.0)));
        assert_eq!(input.wheel, (0.0,8.0));
    }
}
