//! An embeddable phone or desktop window. The host supplies the viewport content
//! and all labels. A simulator never launches a process or injects OS input.
//! Coordinates in Layout are in stage points. Surface coordinates are local
//! logical points, independent of the output scale and the renderer's DPR.

use crate::types::Rect;

mod paint;
pub use paint::Skin;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Camera { None, Hole, Island }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Phone { camera: Camera },
    Desktop { controls_left: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State { Normal, Maximized, Minimized, Closed }

/// One hit map for drawing, live interaction and scripted input.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Surface(f64, f64),
    Move,
    Resize(i8, i8),
    Close,
    Maximize,
    Minimize,
    Restore,
    Shade,
    Brightness,
    Dismiss,
    Outside,
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub body: Rect,
    pub screen: Rect,
    pub scale: f64,
    pub radius: f64,
    top: Rect,
    bottom: Rect,
    slider: Rect,
    controls: [(Hit, Rect); 3],
}

fn inside(r: Rect, x: f64, y: f64) -> bool {
    x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
}

fn rounded(r: Rect, radius: f64, x: f64, y: f64) -> bool {
    if !inside(r, x, y) { return false; }
    let dx = ((x - r.center_x()).abs() + radius - r.width * 0.5).max(0.0);
    let dy = ((y - r.center_y()).abs() + radius - r.height * 0.5).max(0.0);
    dx * dx + dy * dy <= radius * radius
}

impl Layout {
    /// Registered controls use the same stage coordinates as the frame painter.
    pub fn status_or_caption(self) -> Rect { self.top }

    /// The home gesture strip on a phone. Desktop windows have no bottom strip.
    pub fn home_strip(self) -> Rect { self.bottom }

    /// Desktop caption buttons. Only expose these targets for a visible desktop window.
    pub fn caption_controls(self) -> [(Hit, Rect); 3] { self.controls }

    /// Brightness track, interactive while the shade is open.
    pub fn brightness_track(self) -> Rect { self.slider }

    /// Target size for a responsive surface. The phone's top and home areas
    /// and the desktop title bar never cover the supplied content.
    pub fn viewport(self) -> (f64, f64) {
        (self.screen.width / self.scale, self.screen.height / self.scale)
    }

    /// The same aspect fit is used to paint a fixed recording and map hits.
    pub fn contain(self, width: u32, height: u32) -> Option<Rect> {
        if width == 0 || height == 0 || self.screen.height <= 0.0 { return None; }
        let r = self.screen;
        let s = (r.width / width as f64).min(r.height / height as f64);
        let (w, h) = (width as f64 * s, height as f64 * s);
        Some(Rect::new(r.center_x() - w / 2.0, r.center_y() - h / 2.0, w, h))
    }

    /// Use with a Surface hit. Reject letterbox bars instead of clamping them
    /// to the first or last pixel.
    pub fn pixel(self, hit: Hit, width: u32, height: u32) -> Option<(f64, f64)> {
        let Hit::Surface(x, y) = hit else { return None };
        let r = self.contain(width, height)?;
        let p = (self.screen.x + x * self.scale, self.screen.y + y * self.scale);
        inside(r, p.0, p.1).then(|| {
            let pixel = |v: f64, len: f64, count: u32| {
                (v / len * count as f64).round().clamp(0.0, (count - 1) as f64)
            };
            (pixel(p.0 - r.x, r.width, width), pixel(p.1 - r.y, r.height, height))
        })
    }
}

#[derive(Clone, Copy)]
struct Gesture {
    hit: Hit,
    start: (f64, f64),
    layout: Layout,
    shade: f64,
}

/// One independent device. Supply the available stage rect on each event and
/// paint. A bounds change during a gesture should be paired with cancel().
#[derive(Clone)]
pub struct Simulator {
    device: Device,
    state: State,
    restore: State,
    size: (f64, f64),
    desktop_min: Option<(f64, f64)>,
    offset: (f64, f64),
    shade: f64,
    brightness: f64,
    gesture: Option<Gesture>,
}

impl Simulator {
    /// Nominal dimensions are the full device, including chrome.
    pub fn new(device: Device, width: u32, height: u32) -> Self {
        Self {
            device, state: State::Normal, restore: State::Normal, offset: (0.0, 0.0),
            size: (width.max(160) as f64, height.max(120) as f64),
            desktop_min: None,
            shade: 0.0, brightness: 1.0, gesture: None,
        }
    }

    /// Fit a logical desktop into a smaller preview. Its windows share the same
    /// scale, including during maximize and resize. Phones retain their own fit.
    pub fn with_desktop_minimum(mut self, width: u32, height: u32) -> Self {
        self.desktop_min = Some((width.max(160) as f64, height.max(120) as f64));
        self
    }

    fn desktop_scale(&self, area: Rect) -> f64 {
        match (self.device, self.desktop_min) {
            (Device::Desktop { .. }, Some((w, h))) => (area.width / w).min(area.height / h).min(1.0),
            _ => 1.0,
        }
    }

    pub fn state(&self) -> State { self.state }
    pub fn brightness(&self) -> f64 { self.brightness }
    pub fn shade(&self) -> f64 { self.shade }

    /// Change the device preset without moving any host window.
    pub fn select(&mut self, device: Device, width: u32, height: u32) {
        *self = Self::new(device, width, height);
    }

    pub fn rotate(&mut self) {
        if matches!(self.device, Device::Phone { .. }) {
            self.cancel();
            self.size = (self.size.1, self.size.0);
            self.shade = 0.0;
        }
    }

    pub fn set_state(&mut self, next: State) {
        if next == State::Maximized && !matches!(self.device, Device::Desktop { .. }) {
            return;
        }
        if next == State::Minimized && self.state != State::Minimized {
            self.restore = if self.state == State::Maximized { State::Maximized } else { State::Normal };
        }
        self.gesture = None;
        self.shade = 0.0;
        self.state = next;
    }

    pub fn layout(&self, area: Rect) -> Option<Layout> {
        if self.state == State::Closed
            || ![area.x, area.y, area.width, area.height].iter().all(|n| n.is_finite())
            || area.width <= 0.0 || area.height <= 0.0 {
            return None;
        }
        let phone = matches!(self.device, Device::Phone { .. });
        let fit = self.desktop_scale(area);
        let (w, h) = match self.state {
            State::Maximized => ((area.width / fit).max(160.0), (area.height / fit).max(120.0)),
            State::Minimized => (160.0, 38.0),
            _ => self.size,
        };
        let s = (area.width / w).min(area.height / h).min(fit);
        if s <= 0.0 { return None; }
        let (w, h) = (w * s, h * s);
        let (dx, dy) = if self.state == State::Normal { (self.offset.0 * fit, self.offset.1 * fit) } else { (0.0, 0.0) };
        let x = area.x + ((area.width - w) * 0.5 + dx).clamp(0.0, (area.width - w).max(0.0));
        let y = if self.state == State::Minimized { area.bottom() - h } else {
            area.y + ((area.height - h) * 0.5 + dy).clamp(0.0, (area.height - h).max(0.0))
        };
        let body = Rect::new(x, y, w, h);
        let b = if phone { 9.0 } else { 5.0 } * s;
        let top = Rect::new(x + b, y + b, w - 2.0 * b, if phone { 34.0 } else { 32.0 } * s);
        let bottom = Rect::new(top.x, body.bottom() - b - if phone { 24.0 * s } else { 0.0 },
            top.width, if phone { 24.0 * s } else { 0.0 });
        let screen = Rect::new(top.x, top.bottom(), top.width, (bottom.y - top.bottom()).max(0.0));
        let left = matches!(self.device, Device::Desktop { controls_left: true });
        let button = |i: f64| {
            let at = if left { top.x + 3.0 * s + i * 28.0 * s } else { top.right() - (i + 1.0) * 28.0 * s };
            Rect::new(at, top.y, 28.0 * s, top.height)
        };
        let slider = Rect::new(screen.x + screen.width * 0.12, screen.y + 8.0 * s,
            screen.width * 0.76, 24.0 * s);
        Some(Layout {
            body, screen, scale: s, top, bottom, slider,
            radius: if phone { 32.0 } else { 12.0 } * s,
            controls: [(Hit::Close, button(0.0)), (Hit::Maximize, button(if left { 2.0 } else { 1.0 })),
                (Hit::Minimize, button(if left { 1.0 } else { 2.0 }))],
        })
    }

    pub fn hit(&self, area: Rect, x: f64, y: f64) -> Hit {
        let Some(l) = self.layout(area) else { return Hit::Outside };
        if !rounded(l.body, l.radius.min(l.body.height * 0.5), x, y) { return Hit::Outside; }
        if self.state == State::Minimized { return Hit::Restore; }
        match self.device {
            Device::Phone { .. } => {
                if inside(l.top, x, y) { return Hit::Shade; }
                if self.shade > 0.0 {
                    return if inside(l.slider, x, y) { Hit::Brightness } else { Hit::Dismiss };
                }
                if inside(l.bottom, x, y) { return Hit::Minimize; }
            }
            Device::Desktop { .. } => {
                if self.state == State::Normal {
                    let edge = |v, min, max| if v < min { -1 } else if v >= max { 1 } else { 0 };
                    let r = l.body.inset(5.0 * l.scale);
                    let a = edge(x, r.x, r.right());
                    let b = edge(y, r.y, r.bottom());
                    if (a, b) != (0, 0) { return Hit::Resize(a, b); }
                }
                for (action, rect) in l.controls {
                    if inside(rect, x, y) { return action; }
                }
                if inside(l.top, x, y) { return Hit::Move; }
            }
        }
        let r = l.screen;
        if inside(r, x, y) {
            Hit::Surface((x - r.x) / l.scale, (y - r.y) / l.scale)
        } else {
            Hit::Outside
        }
    }

    /// A surface press belongs to the host. Chrome captures its own gesture.
    pub fn press(&mut self, area: Rect, x: f64, y: f64) -> Hit {
        self.cancel();
        let hit = self.hit(area, x, y);
        if !matches!(hit, Hit::Outside | Hit::Surface(..)) {
            self.gesture = self.layout(area).map(|layout| Gesture {
                hit, start: (x, y), layout, shade: self.shade,
            });
            self.drag(area, x, y);
        }
        hit
    }

    pub fn drag(&mut self, area: Rect, x: f64, y: f64) {
        let Some(g) = self.gesture else { return };
        if !x.is_finite() || !y.is_finite() || self.layout(area).is_none() { return; }
        let (dx, dy) = (x - g.start.0, y - g.start.1);
        let l = g.layout;
        let r = l.body;
        let fit = self.desktop_scale(area);
        match g.hit {
            Hit::Move if self.state == State::Normal => {
                self.offset = ((r.center_x() + dx - area.center_x()) / fit, (r.center_y() + dy - area.center_y()) / fit);
            }
            Hit::Resize(ex, ey) => {
                let stretch = |a: f64, b: f64, edge, delta: f64, min: f64, lo: f64, hi: f64| match edge {
                    -1 => ((a + delta).clamp(lo, (b - min).max(lo)), b),
                    1 => (a, (b + delta).clamp((a + min).min(hi), hi)),
                    _ => (a, b),
                };
                let (x0, x1) = stretch(r.x, r.right(), ex, dx, 160.0 * fit, area.x, area.right());
                let (y0, y1) = stretch(r.y, r.bottom(), ey, dy, 120.0 * fit, area.y, area.bottom());
                self.size = (((x1 - x0) / fit).max(160.0), ((y1 - y0) / fit).max(120.0));
                self.offset = (((x0 + x1) * 0.5 - area.center_x()) / fit, ((y0 + y1) * 0.5 - area.center_y()) / fit);
            }
            Hit::Shade => self.shade = (g.shade + dy / (52.0 * l.scale)).clamp(0.0, 1.0),
            Hit::Brightness => self.brightness = ((x - l.slider.x) / l.slider.width).clamp(0.0, 1.0),
            _ => {}
        }
    }

    pub fn release(&mut self, area: Rect, x: f64, y: f64) {
        self.drag(area, x, y);
        let Some(g) = self.gesture.take() else { return };
        if g.hit == Hit::Shade {
            self.shade = if (y - g.start.1).abs() < 3.0 * g.layout.scale {
                1.0 - g.shade
            } else if self.shade >= 0.5 { 1.0 } else { 0.0 };
        } else if self.hit(area, x, y) == g.hit {
            match g.hit {
                Hit::Maximize if self.state == State::Maximized => self.set_state(State::Normal),
                Hit::Maximize => self.set_state(State::Maximized),
                Hit::Minimize => self.set_state(State::Minimized),
                Hit::Close => self.set_state(State::Closed),
                Hit::Restore => self.set_state(self.restore),
                Hit::Dismiss => self.shade = 0.0,
                _ => {}
            }
        }
    }

    pub fn cancel(&mut self) {
        if let Some(g) = self.gesture.take() { self.shade = g.shade; }
    }
}

#[cfg(test)]
mod tests;
