//! Replay captured and delivered times independently, without a browser or OS input.
use super::listeners::Queue;
use super::translate::touch_from_local;
use crate::types::gesture::Gesture;
use crate::widgets::kit;
use crate::{
    App, HeadlessHost, Intent, IntentCx, OverlayCx, OverlayModel, PanelCx,
    PanelHome, RuntimeConfig, Seconds, SizePx, Spec, WindowId, WindowIntent,
};
use uzor::layout::docking::DockPanel;
use uzor::ui::mobile as m;

#[derive(Clone, Debug)]
struct Panel;
impl DockPanel for Panel {
    fn title(&self) -> &str { "Controls" }
    fn type_id(&self) -> &'static str { "controls" }
    fn shows_header(&self) -> bool { false }
    fn closable(&self) -> bool { false }
}
impl Spec for Panel {
    type Panel = Panel;
    type Overlay = ();
    type Action = ();
    fn decode_panel(_: PanelHome, _: &str) -> Option<Panel> { Some(Panel) }
}

#[derive(Default)]
struct Controls {
    clicks: Vec<String>,
    contexts: Vec<(f64, f64)>,
    gestures: Vec<Gesture>,
    slot: Vec<Gesture>,
    slot_clicks: usize,
    animate: bool,
    timers: Vec<u64>,
}

impl App for Controls {
    type Spec = Panel;
    fn overlay_model(&self, _: WindowId, _: ()) -> OverlayModel { OverlayModel::default() }
    fn overlay_body(&mut self, _: &mut OverlayCx<'_, Panel>) {}
    fn intent(&mut self, i: Intent<Panel>, cx: &mut IntentCx<'_, Panel>) {
        if let Intent::Timer(token) = &i {
            self.timers.push(*token);
        }
        if let Intent::Window(WindowIntent::Opened { win, .. }) = i {
            crate::host::mount_canvas(cx, win, Panel);
        }
    }
    fn panel(&mut self, cx: &mut PanelCx<'_, Panel>) {
        let sheet = m::sheet_with("").unwrap();
        let tree = m::screen(false, [
            m::top_bar("nav", "Back", "Controls", None, &[("reset", m::icons::GEAR, "Reset")]),
            m::segmented("mode", &[("A", None), ("B", None), ("C", None)], 1),
        ]).css("height: 844px");
        let response = kit::dom(cx.rect, &sheet, tree).build(cx);
        for (id, x, y) in [("mode:0", 40., 70.), ("nav:reset", 357., 23.)] {
            let rect = response.dom.rect(id).unwrap();
            assert!(rect.contains(x, y), "{id} {rect:?} must contain ({x}, {y})");
        }
        let slot = kit::paint_slot("surface", uzor::Rect::new(0., 200., 390., 360.))
            .paint(cx, |_, _| {});
        self.slot.extend(slot.gestures);
        self.slot_clicks += usize::from(slot.clicked);
        if self.animate {
            cx.out.request_frame();
        }
        self.clicks.extend(response.clicked);
        self.contexts.extend(cx.view.context_click());
        self.gestures.extend(cx.view.gestures().iter().copied());
    }
}

type Host = HeadlessHost<Panel, Controls>;

fn host() -> Host {
    host_and_handle().0
}

fn host_and_handle() -> (Host, crate::Handle<Panel>) {
    let (mut h, handle) = Host::new(Controls::default(), RuntimeConfig::default());
    h.runtime_mut().use_hold_timer();
    let win = h.open_window(SizePx::new(390, 844), 1.);
    assert_eq!(win, WindowId::FIRST);
    assert!(h.runtime_mut().presentation_cursor(win, Some(true)).0);
    h.advance(0.0);
    (h, handle)
}

fn edge(h: &mut Host, kind: &str, id: u64, p: (f64, f64), stamp_ms: f64, received_ms: f64) {
    let win = WindowId::FIRST;
    let event = touch_from_local(kind, id, p.0, p.1).unwrap();
    let queue = Queue::new();
    queue.bind_window(win);
    queue.push_touch(event, stamp_ms, Seconds::from_millis(received_ms));
    let env = queue.pop().unwrap();
    assert_eq!(env.t, Seconds::from_millis(stamp_ms));
    let rt = h.runtime_mut();
    rt.note_automation_input(win, &env.event);
    rt.push_input(env);
}

fn taps(timings: [(f64, f64, f64, f64); 3]) {
    let mut h = host();
    let mut frame_ms = 0.;
    let points = [(40., 70.), (357., 23.), (40., 70.)];
    for (p, (down, down_received, up, up_received)) in points.into_iter().zip(timings) {
        edge(&mut h, "touchstart", 1, p, down, down_received);
        h.advance((down_received - frame_ms) / 1000.);
        edge(&mut h, "touchend", 1, p, up, up_received);
        h.advance((up_received - down_received) / 1000.);
        h.advance(0.017);
        frame_ms = up_received + 17.;
    }
    let app = h.runtime().app();
    assert_eq!(app.clicks, ["mode:0", "nav:reset", "mode:0"],
        "context {:?}, gestures {:?}", app.contexts, app.gestures);
    assert!(app.contexts.is_empty());
    assert_eq!(app.gestures.iter().filter(|g| matches!(g, Gesture::Tap { .. })).count(), 3);
}

#[test]
fn short_taps_survive_slow_frames() {
    taps([
        (14419.4, 14425., 14426.4, 15624.),
        (24125.8, 24127., 24127., 24820.),
        (25190.6, 25192., 25192.1, 25878.),
    ]);
}

#[test]
fn short_taps_on_fast_frames_still_click_once() {
    taps([
        (2803.2, 2806., 2807.3, 2881.),
        (4047.2, 4048., 4048.9, 4104.),
        (4235.6, 4239., 4240.2, 4302.),
    ]);
}

#[test]
fn a_real_hold_batched_with_its_release_still_opens_context_once() {
    let mut h = host();
    edge(&mut h, "touchstart", 1, (40., 70.), 100., 850.);
    edge(&mut h, "touchend", 1, (40., 70.), 720., 851.);
    h.advance(0.9);
    h.advance(0.017);
    let app = h.runtime().app();
    assert_eq!(app.contexts, [(40., 70.)], "{:?} {:?}", app.clicks, app.gestures);
    assert!(app.clicks.is_empty());
    assert_eq!(app.gestures.iter().filter(|g| matches!(g, Gesture::LongPress { .. })).count(), 1);
    assert!(!app.gestures.iter().any(|g| matches!(g, Gesture::Tap { .. })));
}

#[test]
fn late_start_does_not_expire_in_a_settle_pass() {
    let mut h = host();
    edge(&mut h, "touchstart", 1, (357., 23.), 100., 850.);
    h.advance(0.85);
    h.advance(0.0);
    edge(&mut h, "touchend", 1, (357., 23.), 101.4, 1617.);
    h.advance(0.767);
    h.advance(0.017);
    let app = h.runtime().app();
    assert_eq!(app.clicks, ["nav:reset"]);
    assert!(app.contexts.is_empty());
}

#[test]
fn overdue_move_second_finger_and_cancel_cannot_become_context_clicks() {
    for kind in ["touchmove", "touchstart", "touchcancel"] {
        let mut h = host();
        edge(&mut h, "touchstart", 1, (40., 70.), 100., 101.);
        h.advance(0.101);
        wake(&mut h, 0.85);
        let id = if kind == "touchstart" { 2 } else { 1 };
        edge(&mut h, kind, id, (100., 70.), 115., 900.);
        h.advance(0.799);
        if id == 2 {
            edge(&mut h, "touchmove", 2, (150., 70.), 129., 901.);
            edge(&mut h, "touchend", 2, (150., 70.), 141., 902.);
        }
        edge(&mut h, "touchend", 1, (40., 70.), 155., 903.);
        h.advance(0.017);
        h.advance(0.017);
        let app = h.runtime().app();
        assert!(app.contexts.is_empty() && app.clicks.is_empty(), "{kind} {:?}", app.gestures);
        assert!(!app.gestures.iter().any(|g| matches!(g, Gesture::Tap { .. } | Gesture::LongPress { .. })));
        if kind == "touchmove" {
            assert!(app.gestures.iter().any(|g| matches!(g, Gesture::PanStart { .. })));
        }
        if kind == "touchstart" {
            assert!(app.gestures.iter().any(|g| matches!(g, Gesture::Pinch { .. })));
        }
    }
}

#[test]
fn queue_preserves_pre_bind_times_and_falls_back_for_bad_dom_stamps() {
    let q = Queue::new();
    let received = Seconds(2.);
    let start = touch_from_local("touchstart", 1, 40., 70.).unwrap();
    q.push_touch(start.clone(), 1200., received);
    q.bind_window(WindowId::FIRST);
    assert_eq!(q.pop().unwrap().t, Seconds(1.2));
    for stamp in [0., -1., f64::NAN, f64::INFINITY, 1_800_000_000_000.] {
        q.push_touch(start.clone(), stamp, received);
        assert_eq!(q.pop().unwrap().t, received);
    }
}

// EndFrame resolves clicks for the following compose. A release arriving
// inside the frame interval may not itself have produced a paint.
fn finish_release(h: &mut Host, dt: f64) {
    let release = h.advance(dt);
    if release.frames.is_empty() {
        assert_ne!(release.wake, crate::Wake::Idle);
        assert!(!h.advance(0.017).frames.is_empty());
    }
    assert!(!h.advance(0.017).frames.is_empty());
}

// DOM timestamps use a nonzero page origin. Replay the RAF stamps separately
// from dispatch. The browser may paint several times before delivering Up.
fn delayed_release(p: (f64, f64), contact: f64, down: f64, up: f64, frames: &[f64]) -> Host {
    let mut h = host();
    let origin = 1000.;
    let mut last = 0.;
    edge(&mut h, "touchstart", 1, p, origin, origin + down);
    for &stamp in frames {
        h.advance((origin + stamp - last) / 1000.);
        last = origin + stamp;
    }
    edge(&mut h, "touchend", 1, p, origin + contact, origin + up);
    finish_release(&mut h, (origin + up - last) / 1000.);
    h
}

#[test]
fn short_tap_survives_empty_animation_frames_past_the_deadline() {
    // Measured frame work occupied 6.2..420.9, 421.8..810.8 and
    // 811.6..1221.9 ms. The release was dispatched at 1222.3 ms.
    let h = delayed_release((45.833332, 71.), 13.1, 1.2, 1222.3, &[6.2, 417.7, 809.9]);
    let app = h.runtime().app();
    assert_eq!(app.clicks, ["mode:0"], "contexts {:?}, gestures {:?}", app.contexts, app.gestures);
    assert!(app.contexts.is_empty());
    assert_eq!(app.gestures.iter().filter(|g| matches!(g, Gesture::Tap { .. })).count(), 1);
}

#[test]
fn late_segment_and_reset_releases_survive_an_unrelated_frame() {
    for (p, contact, down, up, expected) in [
        ((45.833332, 71.), 27.8, 24.8, 1230., "mode:0"),
        ((360., 23.5), 5., 4.3, 1129.4, "nav:reset"),
    ] {
        let h = delayed_release(p, contact, down, up, &[30., 800.]);
        let app = h.runtime().app();
        assert_eq!(app.clicks, [expected], "contexts {:?}, gestures {:?}", app.contexts, app.gestures);
        assert!(app.contexts.is_empty());
    }
}

#[test]
fn physical_hold_across_empty_frames_still_opens_context_once() {
    let p = (45.833332, 71.);
    let stalled = delayed_release(p, 626.8, 5.6, 3320.6, &[5.5, 1402.6]);
    assert!(stalled.runtime().app().clicks.is_empty());
    assert_eq!(stalled.runtime().app().contexts, [p]);
    let h = delayed_release(p, 622.2, 0.9, 1101.7, &[1.8, 368.7, 731.5]);
    let app = h.runtime().app();
    assert_eq!(app.contexts, [p], "clicks {:?}, gestures {:?}", app.clicks, app.gestures);
    assert!(app.clicks.is_empty());
    assert_eq!(app.gestures.iter().filter(|g| matches!(g, Gesture::LongPress { .. })).count(), 1);
}

#[test]
fn short_taps_survive_a_slow_second_paint() {
    // Measured stress sequence, including the single one-frame control.
    let first = (45.833332, 71.);
    let second = (224.833328, 71.);
    for (p, contact, down, up, frames) in [
        (second, 4.8, 4.3, 1804.9, &[5.6, 756.3][..]),
        (second, 4.8, 4.2, 2182.7, &[6.9, 1049.7]),
        (first, 6.6, 1.4, 2408.5, &[0.5, 1097.3]),
        (second, 25.1, 8.6, 2688., &[10.9, 1041.1, 2680.2]),
        (second, 4.3, 3.8, 1790.4, &[6.4, 919.8]),
        (second, 4.9, 4.3, 1510.5, &[7.4, 703.9]),
        (second, 5.1, 4.5, 1120.1, &[7.4]),
        (first, 4.1, 3.4, 1615.3, &[6.4, 815.6]),
        (first, 4.3, 3.6, 1529.6, &[6.0, 798.3]),
    ] {
        let h = delayed_release(p, contact, down, up, frames);
        let app = h.runtime().app();
        let id = if p == first { "mode:0" } else { "mode:1" };
        assert_eq!(app.clicks, [id], "frames {frames:?}, gestures {:?}", app.gestures);
        assert!(app.contexts.is_empty());
    }
}

fn wake(h: &mut Host, t: f64) {
    let now = Seconds(t);
    h.runtime_mut().push_input(crate::InputEnvelope {
        window: WindowId::FIRST,
        t: now,
        event: crate::InputEvent::Timer(crate::TimerWake { now }),
    });
}

#[test]
fn timer_opens_context_while_still_down_even_with_continuous_frames() {
    use super::raf::{TimeoutAction, Timers};
    use crate::Wake;
    let mut h = host();
    let mut timers = Timers::default();
    let p = (45.833332, 71.);
    edge(&mut h, "touchstart", 1, p, 1000., 1005.9);
    h.advance(1.0079);
    let at = h.runtime().kernel().hold_deadline();
    assert_eq!(at, Some(Seconds(1.5)));
    assert!(timers.schedule(Wake::Immediate, at, Seconds(1.0496)));
    assert_eq!(timers.next(), at);
    h.advance(0.0376);
    assert!(timers.schedule(Wake::Immediate, at, Seconds(1.082)));
    assert_eq!(timers.next(), at);
    h.advance(0.0333);
    assert!(!timers.schedule(Wake::Idle, at, Seconds(1.0822)));
    assert!(h.runtime().app().contexts.is_empty());
    assert_eq!(timers.fire(Seconds(1.5023), || false), TimeoutAction::Deliver);
    wake(&mut h, 1.5023);
    h.advance(0.4214);
    assert_eq!(h.runtime().app().contexts, [p]);
    assert_eq!(h.runtime().kernel().hold_deadline(), None);
    edge(&mut h, "touchend", 1, p, 1626.5, 1627.2);
    h.advance(0.127);
    assert_eq!(h.runtime().app().contexts, [p]);
    assert!(h.runtime().app().clicks.is_empty());
}

#[test]
fn overdue_arm_cannot_turn_a_delayed_release_into_a_hold_even_when_pending_is_false() {
    use super::raf::{TimeoutAction, Timers};
    use crate::Wake;
    let first = (45.833332, 71.);
    let second = (224.833328, 71.);
    // The recorded zero-delay callback sometimes ran between paints.
    // The browser's pending-input hint was false even for a queued Up.
    let reset = (360., 23.5);
    for (p, down, contact, up, frame, arm, between) in [
        (second, 18., 18.9, 1369.2, 20.1, 1355.2, None),
        (first, 15.3, 16., 2228.1, 14.1, 1020.2, Some((1027.6, 1023.4, 2215.1))),
        (first, 31.9, 33., 1241.7, 34.3, 1232.9, None),
        (second, 21.1, 22., 2126.4, 18.2, 1177.1, Some((1187.8, 1177.6, 2118.3))),
        (second, 19.2, 19.8, 980.7, 20.9, 968.8, None),
        (first, 26.1, 27.1, 2783.2, 23.6, 938.6, Some((949.3, 945.2, 2770.8))),
        (first, 115.6, 117.4, 3922.5, 119.0, 2373.6, Some((2387.5, 2375.5, 3903.6))),
        (reset, 35.4, 36.6, 2860.2, 36.4, 1458.8, Some((1471.6, 1463.0, 2834.6))),
        (first, 24.6, 25.1, 1997.9, 21.8, 1025.4, Some((1036.0, 1026.9, 1988.2))),
    ] {
        let mut h = host();
        let mut timers = Timers::default();
        let at = |ms| Seconds::from_millis(1000. + ms);
        edge(&mut h, "touchstart", 1, p, 1000., 1000. + down);
        h.advance(at(frame).get());
        let deadline = h.runtime().kernel().hold_deadline();
        assert_eq!(deadline, Some(at(500.)));
        assert!(!timers.schedule(Wake::Idle, deadline, at(arm)));
        assert!(timers.next().unwrap() > at(arm + 50.));
        let mut last = frame;
        if let Some((fire, stamp, end)) = between {
            // Neither the old callback nor a check blocked behind another
            // long application frame is evidence of a stationary finger.
            assert_eq!(timers.fire(at(fire), || false), TimeoutAction::Wait);
            h.advance((stamp - frame) / 1000.);
            last = stamp;
            assert_eq!(timers.fire(at(end), || false), TimeoutAction::Wait);
            assert!(timers.next().unwrap() > at(up));
        }
        edge(&mut h, "touchend", 1, p, 1000. + contact, 1000. + up);
        finish_release(&mut h, (up - last) / 1000.);
        timers.schedule(Wake::Idle, h.runtime().kernel().hold_deadline(), at(up + 17.));
        assert_eq!(timers.next(), None);
        let app = h.runtime().app();
        let expected = if p == reset { "nav:reset" } else if p == first { "mode:0" } else { "mode:1" };
        assert_eq!(app.clicks, [expected], "contact {contact}, frames {frame} {between:?}");
        assert!(app.contexts.is_empty());
    }
}

#[test]
fn stale_and_pending_callbacks_yield_without_starving_app_deadlines() {
    use super::raf::{TimeoutAction, Timers};
    use crate::Wake;
    let mut timers = Timers::default();
    let deadline = Some(Seconds(0.5));
    assert!(!timers.schedule(Wake::At(Seconds(0.3)), deadline, Seconds(0.1)));
    assert_eq!(timers.next(), Some(Seconds(0.3)));
    assert_eq!(timers.fire(Seconds(0.301), || false), TimeoutAction::Deliver);
    assert!(!timers.schedule(Wake::At(Seconds(0.94)), deadline, Seconds(0.32)));
    assert_eq!(timers.next(), deadline);
    // Initially on time, the callback itself was delayed behind a paint.
    assert_eq!(timers.fire(Seconds(0.90), || false), TimeoutAction::Wait);
    assert_eq!(timers.next(), Some(Seconds(0.94)));
    assert_eq!(timers.fire(Seconds(0.94), || false), TimeoutAction::Tick);
    assert!(timers.schedule(Wake::Immediate, deadline, Seconds(0.95)));
    assert_eq!(timers.next(), Some(Seconds(1.0)));
    assert_eq!(timers.fire(Seconds(1.001), || true), TimeoutAction::Wait);
    let check = timers.next().unwrap();
    // Frequent frames must not keep pushing a fresh confirmation out.
    assert!(timers.schedule(Wake::Immediate, deadline, Seconds(1.080)));
    assert_eq!(timers.next(), Some(check));
    assert_eq!(timers.fire(check, || false), TimeoutAction::Deliver);
    assert_eq!(timers.next(), None);
}

#[test]
fn a_still_down_finger_recovers_after_a_blocked_first_frame() {
    use super::raf::{TimeoutAction, Timers};
    let mut h = host();
    let mut timers = Timers::default();
    let p = (40., 70.);
    edge(&mut h, "touchstart", 1, p, 100., 101.);
    h.advance(0.11);
    assert!(!timers.schedule(crate::Wake::Idle, h.runtime().kernel().hold_deadline(), Seconds(1.1)));
    let check = timers.next().unwrap();
    assert!(check > Seconds(1.1));
    assert_eq!(timers.fire(check, || false), TimeoutAction::Deliver);
    wake(&mut h, check.get());
    h.advance(check.get() - 0.11);
    assert_eq!(h.runtime().app().contexts, [p]);
    edge(&mut h, "touchend", 1, p, 1400., 1410.);
    h.advance(0.25);
    assert_eq!(h.runtime().app().contexts, [p]);
    assert!(h.runtime().app().clicks.is_empty());
}

#[test]
fn a_queued_release_beats_the_hold_timer_in_either_order() {
    for timer_first in [true, false] {
        let mut h = host();
        let p = (40., 70.);
        edge(&mut h, "touchstart", 1, p, 100., 101.);
        h.advance(0.101);
        if timer_first { wake(&mut h, 0.92); }
        edge(&mut h, "touchend", 1, p, 105., 930.);
        if !timer_first { wake(&mut h, 0.94); }
        h.advance(0.859);
        assert!(h.runtime().app().contexts.is_empty());
        h.advance(0.017);
        let app = h.runtime().app();
        assert_eq!(app.clicks, ["mode:0"], "timer first {timer_first}, gestures {:?}", app.gestures);
        assert!(app.contexts.is_empty());
        assert_eq!(h.runtime().kernel().hold_deadline(), None);
    }
}

#[test]
fn continuous_slow_paints_yield_for_a_stationary_captured_hold_before_move() {
    use super::raf::{TimeoutAction, Timers};
    // With uninterrupted painting the second pass ends beyond the
    // confirmation window and the driver would keep moving the deadline.
    for (down, stamp, start, end, next, next_end, callback) in [
        (4., 6.2, 6.2, 406.9, 408., 835.1, 502.),
        (3.9, 6.5, 6.7, 1034., 1035.2, 2095.1, 1193.2),
        (32.2, 30.1, 35.6, 1207.4, 1222.6, 2978.2, 1377.6),
    ] {
        let at = |ms| Seconds::from_millis(1000. + ms);
        let mut h = host();
        h.runtime_mut().app_mut().animate = true;
        let mut timers = Timers::default();
        let p = (126., 356.);
        edge(&mut h, "touchstart", 1, p, 1000., 1000. + down);
        h.advance(at(stamp).get());
        let deadline = h.runtime().kernel().hold_deadline();
        assert_eq!(deadline, Some(at(500.)));
        assert!(h.runtime_mut().take_paint_wants_tick());
        assert!(timers.schedule(crate::Wake::Immediate, deadline, at(end)));
        timers.after_paint(at(start), at(end));
        let check = timers.next().unwrap();
        assert!(at(next_end).since(check) > Seconds(0.050));
        // The real second paint would cover the callback. Keep only a
        // lightweight frame until a timer or an input edge can run.
        assert!(timers.defer_frame(at(next), false, None));
        assert!(timers.defer_frame(at(next + 17.), false, None));
        assert_eq!(timers.next(), Some(check));
        assert!(h.runtime().app().slot.is_empty());
        assert_eq!(timers.fire(at(callback), || false), TimeoutAction::Deliver);
        assert!(!timers.defer_frame(at(callback + 1.), true, None));
        wake(&mut h, at(callback).get());
        h.advance((callback + 1. - stamp) / 1000.);
        let app = h.runtime().app();
        assert!(matches!(app.slot.as_slice(), [Gesture::LongPress { .. }]), "{:?}", app.slot);
        assert!(app.contexts.is_empty());
        let moved = (191., 408.);
        edge(&mut h, "touchmove", 1, moved, 1040. + callback, 1041. + callback);
        h.advance(0.05);
        edge(&mut h, "touchend", 1, moved, 1080. + callback, 1081. + callback);
        h.advance(0.05);
        let app = h.runtime().app();
        assert!(app.slot.iter().any(|g| matches!(g, Gesture::LongPressDrag { .. })));
        assert!(app.slot.iter().any(|g| matches!(g, Gesture::LongPressEnd { .. })));
        assert_eq!(app.slot.iter().filter(|g| matches!(g, Gesture::LongPress { .. })).count(), 1);
        assert_eq!(app.slot_clicks, 0);
    }
}

#[test]
fn queued_touch_breaks_the_pause_and_keeps_its_physical_time() {
    use super::raf::Timers;
    for kind in ["touchend", "touchmove", "touchcancel", "touchstart"] {
        let mut h = host();
        let mut timers = Timers::default();
        let win = WindowId::FIRST;
        edge(&mut h, "touchstart", 1, (40., 70.), 1000., 1015.3);
        h.advance(1.0141);
        let deadline = h.runtime().kernel().hold_deadline();
        timers.schedule(crate::Wake::Immediate, deadline, Seconds(2.021));
        timers.after_paint(Seconds(1.0169), Seconds(2.021));
        let q = Queue::new();
        q.bind_window(win);
        assert!(timers.defer_frame(Seconds(2.033), q.has_input(), None));
        let id = if kind == "touchstart" { 2 } else { 1 };
        let x = if kind == "touchend" { 40. } else { 110. };
        q.push_touch(touch_from_local(kind, id, x, 70.).unwrap(), 1016., Seconds(2.060));
        assert!(!timers.defer_frame(Seconds(2.061), q.has_input(), None));
        let env = q.pop().unwrap();
        h.runtime_mut().note_automation_input(win, &env.event);
        h.runtime_mut().push_input(env);
        h.advance(2.061 - 1.0141);
        h.advance(0.017);
        assert_eq!(h.runtime().kernel().hold_deadline(), None);
        let app = h.runtime().app();
        assert!(app.contexts.is_empty(), "{kind}");
        assert_eq!(app.clicks.len(), usize::from(kind == "touchend"), "{kind}");
        assert!(!app.gestures.iter().any(|g| matches!(g, Gesture::LongPress { .. })));
    }
}

#[test]
fn animation_cannot_hide_a_due_app_timer_during_a_hold_pause() {
    use super::raf::Timers;
    let (mut h, handle) = host_and_handle();
    let at = Seconds(2.08);
    handle.dispatch(crate::AppCommand::Cadence(crate::CadenceCmd::WakeAt { token: 7, at })).unwrap();
    edge(&mut h, "touchstart", 1, (40., 70.), 1000., 1004.);
    h.advance(1.007);
    let mut timers = Timers::default();
    let kernel = h.runtime().kernel();
    assert_eq!(kernel.next_timer(), Some(at));
    timers.schedule(crate::Wake::Immediate, kernel.hold_deadline(), Seconds(2.034));
    timers.after_paint(Seconds(1.007), Seconds(2.034));
    assert!(timers.defer_frame(Seconds(2.05), false, kernel.next_timer()));
    assert!(!timers.defer_frame(at, false, kernel.next_timer()));
    h.advance(1.078);
    assert_eq!(h.runtime().app().timers, [7]);
    assert!(h.runtime().app().contexts.is_empty());
}

#[test]
fn throttled_timeouts_cannot_freeze_paint_or_create_phantom_holds() {
    use super::raf::{TimeoutAction, Timers};
    let mut timers = Timers::default();
    let deadline = Some(Seconds(0.5));
    timers.schedule(crate::Wake::Immediate, deadline, Seconds(1.));
    timers.after_paint(Seconds(0.010), Seconds(1.));
    assert!(timers.defer_frame(Seconds(1.020), false, None));
    // A pending edge prevents confirmation even after a quiet turn.
    assert_eq!(timers.fire(Seconds(1.170), || true), TimeoutAction::Wait);
    assert!(timers.defer_frame(Seconds(1.180), false, None));
    // A retry never extends this paint's pause. A background gap alone
    // cannot confirm a hold on return to the foreground.
    assert!(!timers.defer_frame(Seconds(1.301), false, None));
    assert_eq!(timers.fire(Seconds(4.), || false), TimeoutAction::Wait);
    assert!(!timers.defer_frame(Seconds(4.01), false, None));
    // Two separate tasks with no painting in between allow recovery
    // even when both callbacks miss their targets by more than 50 ms.
    assert_eq!(timers.fire(Seconds(4.220), || false), TimeoutAction::Deliver);
}

#[test]
fn intervening_paint_invalidates_a_quiet_turn_and_fast_frames_do_not_pause() {
    use super::raf::{TimeoutAction, Timers};
    let mut timers = Timers::default();
    let deadline = Some(Seconds(0.5));
    timers.schedule(crate::Wake::Immediate, deadline, Seconds(0.46));
    timers.after_paint(Seconds(0.45), Seconds(0.46));
    assert!(!timers.defer_frame(Seconds(0.47), false, None));
    assert_eq!(timers.fire(Seconds(0.69), || false), TimeoutAction::Wait);
    timers.schedule(crate::Wake::Immediate, deadline, Seconds(0.78));
    timers.after_paint(Seconds(0.71), Seconds(0.78));
    assert_eq!(timers.fire(Seconds(0.86), || false), TimeoutAction::Wait);
}

#[test]
fn eighty_ms_frames_cannot_keep_replacing_the_hundred_ms_recheck() {
    use super::raf::{TimeoutAction, Timers};
    let mut timers = Timers::default();
    let deadline = Some(Seconds(0.5));
    // At 80 ms per frame the first overrun is 560 - 500 = 60 ms.
    // Every two more frames would miss a 100 ms retry by 60 ms again.
    let mut paints = 0;
    for frame in 0..12 {
        let start = Seconds::from_millis(frame as f64 * 80.);
        if timers.defer_frame(start, false, None) {
            break;
        }
        let end = start.after(Seconds(0.080));
        timers.schedule(crate::Wake::Immediate, deadline, end);
        timers.after_paint(start, end);
        paints += 1;
    }
    assert!(paints <= 6, "painted through the original deadline");
    assert_eq!(timers.next(), deadline);
    assert_eq!(timers.fire(Seconds(0.502), || false), TimeoutAction::Deliver);
}
