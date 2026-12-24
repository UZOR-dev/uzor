//! Registration-time input clipping. Layout stays in its original space.
use super::{InputCoordinator, RegisteredWidget, WidgetId};
use crate::types::Rect;

// Rect::contains includes both endpoints. In particular a zero-size Rect
// contains its origin, so a disjoint intersection must be explicitly empty.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::input) enum Clip {
    #[default]
    Unbounded,
    Bounds(Rect),
    Empty,
}

impl Clip {
    fn bounds(rect: Rect) -> Self {
        if rect.width > 0.0 && rect.height > 0.0
            && rect.x.is_finite() && rect.y.is_finite()
            && rect.right().is_finite() && rect.bottom().is_finite()
        {
            Self::Bounds(rect)
        } else {
            Self::Empty
        }
    }

    pub(super) fn intersect(self, other: Self) -> Self {
        match (self, other) {
            (Self::Empty, _) | (_, Self::Empty) => Self::Empty,
            (Self::Unbounded, clip) | (clip, Self::Unbounded) => clip,
            (Self::Bounds(a), Self::Bounds(b)) => Self::bounds(a.intersect(b)),
        }
    }

    pub(super) fn within(self, rect: Rect) -> Self {
        self.intersect(Self::bounds(rect))
    }

    // Only an existing ScopedRegion has its own coordinate system.
    pub(super) fn in_region(self, region: Rect) -> Self {
        match self {
            Self::Unbounded => self,
            _ => match self.within(region) {
                Self::Bounds(mut r) => {
                    r.x -= region.x;
                    r.y -= region.y;
                    Self::Bounds(r)
                }
                _ => Self::Empty,
            },
        }
    }

    pub(in crate::input) fn contains(self, x: f64, y: f64) -> bool {
        match self {
            Self::Unbounded => true,
            Self::Bounds(r) => r.contains(x, y),
            Self::Empty => false,
        }
    }

    pub(super) fn visible(self, rect: Rect) -> Option<Rect> {
        match self {
            Self::Unbounded => Some(rect),
            Self::Empty => None,
            Self::Bounds(_) => match self.within(rect) {
                Self::Bounds(r) => Some(r),
                _ => None,
            },
        }
    }
}

impl RegisteredWidget {
    pub(super) fn visible_rect(&self) -> Option<Rect> {
        self.clip.visible(self.rect)
    }

    pub(super) fn contains(&self, x: f64, y: f64) -> bool {
        // Long lists normally reject by layout bounds alone. Only compute
        // the intersection for a possible hit, including a touching edge.
        self.rect.contains(x, y) && (matches!(self.clip, Clip::Unbounded)
            || self.visible_rect().is_some_and(|r| r.contains(x, y)))
    }

    // Capture routes drag updates and Up even outside the viewport. It
    // cannot turn the hidden part of the control into a click target.
    pub(super) fn accepts_grab_click(&self, pos: Option<(f64, f64)>) -> bool {
        matches!(self.clip, Clip::Unbounded)
            || (self.visible_rect().is_some() && pos.is_some_and(|(x, y)| self.clip.contains(x, y)))
    }
}

impl InputCoordinator {
    /// Limit input to the intersection of this viewport and all enclosing
    /// clips for registrations made by `register`. All coordinates stay in
    /// the current coordinator. No layer, translation or paint clip is added.
    /// Full layout rectangles remain available from [Self::widget_rect].
    pub fn with_clip<R>(&mut self, viewport: Rect, register: impl FnOnce(&mut Self) -> R) -> R {
        // Restore the enclosing clip even if a panel unwinds and the host
        // continues building the rest of the window.
        struct Restore<'a>(&'a mut InputCoordinator, Clip);
        impl Drop for Restore<'_> {
            fn drop(&mut self) { self.0.clip = self.1; }
        }
        let previous = self.clip;
        self.clip = previous.within(viewport);
        let scope = Restore(self, previous);
        register(scope.0)
    }

    /// Effective viewport before intersection with the widget. Use this
    /// to clip decoration outside its layout bounds (e.g. a focus ring).
    /// Unbounded, empty and missing registrations return None. Check
    /// [Self::widget_visible_rect] first to skip fully hidden widgets.
    pub fn widget_clip_rect(&self, id: &WidgetId) -> Option<Rect> {
        match self.widgets.iter().find(|w| &w.id == id)?.clip {
            Clip::Bounds(viewport) => Some(viewport),
            Clip::Unbounded | Clip::Empty => None,
        }
    }

    /// The visible part of a registration in coordinator coordinates, or
    /// `None` if missing or fully clipped. This is geometric visibility.
    /// Use [Self::hit_test_now] to also account for other layers and covers.
    pub fn widget_visible_rect(&self, id: &WidgetId) -> Option<Rect> {
        self.widgets.iter().find(|w| &w.id == id)?.visible_rect()
    }
}

#[cfg(test)]
mod tests;
