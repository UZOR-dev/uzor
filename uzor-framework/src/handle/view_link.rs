//! A typed, single-view selection mailbox. One endpoint represents exactly
//! one document generation. Give an attached view its own endpoint and map
//! validated selections at the host boundary. Never route durable writes
//! (edits, transactions, commands) through this coalescing mailbox.

use super::Handle;
use crate::{Spec, WindowId};
use std::sync::{Arc, Mutex};

struct State<T> {
    pending: Option<T>,
    painted: Option<T>,
    window: Option<WindowId>,
    wake: Option<Arc<dyn Fn(WindowId) + Send + Sync>>,
}

/// One replaceable request in, one confirmed selection out. No background
/// polling. Rebinding and callbacks are safe across host redraws.
pub struct ViewLink<T>(Arc<Mutex<State<T>>>);

impl<T> Clone for ViewLink<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> Default for ViewLink<T> {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(State {
            pending: None,
            painted: None,
            window: None,
            wake: None,
        })))
    }
}

impl<T: PartialEq + Clone> ViewLink<T> {
    fn with<R>(&self, f: impl FnOnce(&mut State<T>) -> R) -> R {
        f(&mut self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Bind in App::init. The first frame supplies the destination window.
    pub fn bind<S: Spec>(&self, handle: Handle<S>) {
        self.with(|s| {
            s.window = None;
            s.wake = Some(Arc::new(move |win| {
                let _ = handle.request_repaint(win);
            }));
        });
    }

    /// Queue the last requested value. A host should validate it first.
    /// No lock is held across a call to the framework or the peer.
    pub fn request(&self, value: T) {
        let wake = self.with(|s| {
            if s.pending.as_ref() == Some(&value) {
                return None;
            }
            s.pending = Some(value);
            s.wake.clone().zip(s.window)
        });
        if let Some((wake, window)) = wake {
            wake(window);
        }
    }

    /// Consume once at the start of the target panel's frame. Recheck
    /// membership against its current data before applying the selection.
    pub fn take(&self, window: WindowId) -> Option<T> {
        self.with(|s| {
            s.window = Some(window);
            s.pending.take()
        })
    }

    /// Return true only if this is a new confirmed value. Bridges must
    /// forward confirmed selections only, never raw input or pointer events.
    pub fn publish(&self, value: T) -> bool {
        self.with(|s| {
            if s.painted.as_ref() == Some(&value) {
                return false;
            }
            s.painted = Some(value);
            true
        })
    }

    /// Last confirmed selection. Pending input cannot change this snapshot.
    pub fn current(&self) -> Option<T> {
        self.with(|s| s.painted.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_is_not_a_published_selection() {
        let ui = ViewLink::default();
        let host = ui.clone();
        assert_eq!(host.current(), None);
        host.request(3);
        host.request(7);
        assert!(ui.publish(2));
        assert_eq!(host.current(), Some(2));
        assert_eq!(ui.take(WindowId(9)), Some(7));
        assert_eq!(ui.take(WindowId(9)), None);
        assert!(ui.publish(7));
        assert!(!ui.publish(7));
        assert_eq!(host.current(), Some(7));
    }

    #[test]
    fn changing_windows_retargets_wakeup_without_holding_the_lock() {
        let ui = ViewLink::default();
        let host = ui.clone();
        let log = Arc::new(Mutex::new(Vec::new()));
        let calls = log.clone();
        let weak = Arc::downgrade(&ui.0);
        ui.with(|s| s.wake = Some(Arc::new(move |win| {
            assert!(weak.upgrade().unwrap().try_lock().is_ok());
            calls.lock().unwrap().push(win);
        })));
        ui.take(WindowId(1));
        host.request("a");
        host.request("a");
        ui.take(WindowId(4));
        host.request("b");
        assert_eq!(*log.lock().unwrap(), [WindowId(1), WindowId(4)]);
        assert_eq!(ViewLink::<&str>::default().current(), None);
    }
}
