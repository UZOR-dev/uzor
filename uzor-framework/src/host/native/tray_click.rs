//! Adapt icon releases to the same application channel as menu selections.
//! Existing flyout and DOM handlers see the original events before this mapping.

use super::{TrayEvent, FLYOUT_MENU_ID, TRAY_MENU_ID};
use crate::TrayItemId;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct TrayClick {
    waiting: Option<(TrayItemId, Instant)>,
    trailing_release: Option<Instant>,
}

impl TrayClick {
    pub fn route(&mut self, event: &TrayEvent, binding: Option<TrayItemId>, now: Instant)
        -> Option<TrayItemId>
    {
        let delay = if binding.is_some() && matches!(event, TrayEvent::LeftClick | TrayEvent::DoubleClick) {
            double_click_interval()
        } else {
            Duration::ZERO
        };
        self.route_at(event, binding, now, delay)
    }

    fn route_at(&mut self, event: &TrayEvent, binding: Option<TrayItemId>, now: Instant, delay: Duration)
        -> Option<TrayItemId>
    {
        match *event {
            TrayEvent::MenuClick(FLYOUT_MENU_ID | TRAY_MENU_ID) => None,
            TrayEvent::MenuClick(id) => Some(id),
            TrayEvent::DoubleClick => {
                // Windows emits Up, DoubleClick, Up. Cancel the first release
                // and consume the second without stealing the host's double click.
                self.waiting = None;
                self.trailing_release = binding.map(|_| now + delay);
                None
            }
            TrayEvent::LeftClick => {
                let id = binding?;
                if self.trailing_release.take().is_some_and(|until| now <= until) {
                    return None;
                }
                if delay.is_zero() {
                    return Some(id);
                }
                // Two releases without a system double-click event are distinct.
                self.waiting.replace((id, now + delay))
                    .filter(|(old, _)| *old == id).map(|(old, _)| old)
            }
            _ => None,
        }
    }

    /// The timer feeds the winit wake calculation even with every window hidden.
    pub fn due(&mut self, binding: Option<TrayItemId>, now: Instant)
        -> (Option<TrayItemId>, Option<Instant>)
    {
        if binding.is_none() { self.trailing_release = None; }
        match self.waiting {
            Some((id, at)) if Some(id) == binding && now < at => (None, Some(at)),
            _ => (self.waiting.take().map(|(id, _)| id).filter(|id| Some(*id) == binding), None),
        }
    }
}

#[cfg(target_os = "windows")]
fn double_click_interval() -> Duration {
    // SAFETY: this reads the system's timing preference and takes no pointers.
    let ms = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime() };
    Duration::from_millis(u64::from(ms))
}

#[cfg(not(target_os = "windows"))]
fn double_click_interval() -> Duration {
    // tray-icon on macOS reports individual releases, without a double-click event.
    Duration::ZERO
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{TrayClickError, TrayError, TrayStatus, TrayWidgetHandle, tray_widget::TrayWidgets};
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    use super::super::{TrayDom, TrayDomView, TrayWidgetConfig};

    const OPEN: TrayItemId = TrayItemId(31);
    const MENU: TrayItemId = TrayItemId(32);
    const INTERVAL: Duration = Duration::from_millis(450);

    #[test]
    fn one_action_after_the_windows_interval_or_none_for_a_double_click() {
        let t = Instant::now();
        let mut clicks = TrayClick::default();
        let bind = Some(OPEN);
        assert_eq!(clicks.route_at(&TrayEvent::LeftClick, bind, t, INTERVAL), None);
        assert_eq!(clicks.due(bind, t), (None, Some(t + INTERVAL)));
        assert_eq!(clicks.due(bind, t + INTERVAL), (bind, None));
        assert_eq!(clicks.due(bind, t + INTERVAL), (None, None));
        let t = t + INTERVAL * 2;
        for event in [TrayEvent::LeftClick, TrayEvent::DoubleClick, TrayEvent::LeftClick] {
            assert_eq!(clicks.route_at(&event, bind, t, INTERVAL), None);
        }
        assert_eq!(clicks.due(bind, t + INTERVAL), (None, None));
        assert_eq!(clicks.route_at(&TrayEvent::LeftClick, bind, t, INTERVAL), None);
        assert_eq!(clicks.due(None, t + INTERVAL), (None, None));
        assert_eq!(clicks.due(bind, t + INTERVAL), (None, None));
    }

    #[test]
    fn menus_keep_their_ids_and_private_triggers_stay_internal() {
        let mut clicks = TrayClick::default();
        let t = Instant::now();
        for event in [
            TrayEvent::LeftClick, TrayEvent::RightClick, TrayEvent::Enter, TrayEvent::Leave,
            TrayEvent::MenuClick(FLYOUT_MENU_ID), TrayEvent::MenuClick(TRAY_MENU_ID),
        ] {
            assert_eq!(clicks.route(&event, None, t), None);
        }
        assert_eq!(clicks.route(&TrayEvent::MenuClick(MENU), Some(OPEN), t), Some(MENU));
        assert_eq!(clicks.route_at(&TrayEvent::LeftClick, Some(OPEN), t, Duration::ZERO), Some(OPEN));
    }

    #[test]
    fn unavailable_icon_and_reserved_actions_are_reported() {
        let h = TrayWidgetHandle::default();
        assert_eq!(h.status(), TrayStatus::Detached);
        for id in [FLYOUT_MENU_ID, TRAY_MENU_ID] {
            assert_eq!(h.set_left_click(Some(id)), Err(TrayClickError::Reserved));
        }
        let widgets = TrayWidgets::new(h.clone());
        widgets.installed(Err(&TrayError::Build("refused".into())));
        assert!(matches!(h.status(), TrayStatus::Failed(s) if s.contains("refused")));
        assert_eq!(widgets.left_click(), None);
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        assert_eq!(h.set_left_click(Some(OPEN)), Err(TrayClickError::Unsupported));
    }

    #[cfg(any(target_os = "windows", target_os = "macos"))]
    #[test]
    fn opt_in_survives_handle_cloning_and_respects_the_dom_owner() {
        let h = TrayWidgetHandle::new(TrayWidgetConfig { widget: None, ..Default::default() });
        h.set_left_click(Some(OPEN)).unwrap();
        let widgets = TrayWidgets::new(h.clone());
        assert_eq!(widgets.left_click(), None);
        widgets.installed(Ok(()));
        assert_eq!(h.status(), TrayStatus::Ready { left_click: true });
        assert_eq!(widgets.left_click(), Some(OPEN));
        h.set_left_click(None).unwrap();
        assert_eq!(widgets.left_click(), None);
        drop(widgets);
        assert_eq!(h.status(), TrayStatus::Detached);

        struct View;
        impl TrayDomView for View {
            fn body(&self) -> uzor::ui::dom::El { uzor::ui::dom::El::new("div") }
        }
        h.set_left_click(Some(OPEN)).unwrap();
        let dom = TrayDom::new(200, 300, uzor::ui::style::Sheet::parse("").unwrap(), View);
        let widgets = TrayWidgets::new(h.clone()).with_dom(Some(dom));
        widgets.installed(Ok(()));
        assert_eq!(h.status(), TrayStatus::Ready { left_click: false });
        assert_eq!(widgets.left_click(), None);
        assert_eq!(h.set_left_click(Some(OPEN)), Err(TrayClickError::DomOwned));
    }
}
