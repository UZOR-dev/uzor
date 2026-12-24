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
}

impl App for Controls {
    type Spec = Panel;
    fn overlay_model(&self, _: WindowId, _: ()) -> OverlayModel { OverlayModel::default() }
    fn overlay_body(&mut self, _: &mut OverlayCx<'_, Panel>) {}
    fn intent(&mut self, i: Intent<Panel>, cx: &mut IntentCx<'_, Panel>) {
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
        self.clicks.extend(response.clicked);
        self.contexts.extend(cx.view.context_click());
        self.gestures.extend(cx.view.gestures().iter().copied());
    }
}

type Host = HeadlessHost<Panel, Controls>;

fn host() -> Host {
    let (mut h, _) = Host::new(Controls::default(), RuntimeConfig::default());
    h.runtime_mut().use_hold_timer();
    let win = h.open_window(SizePx::new(390, 844), 1.);
    assert_eq!(win, WindowId::FIRST);
    assert!(h.runtime_mut().presentation_cursor(win, Some(true)).0);
    h.advance(0.0);
    h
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
    h.advance((origin + up - last) / 1000.);
    h.advance(0.017);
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
    use super::raf::schedule;
    use crate::Wake;
    let mut h = host();
    let p = (40., 70.);
    edge(&mut h, "touchstart", 1, p, 100., 101.);
    h.advance(0.101);
    let at = h.runtime().kernel().hold_deadline();
    assert_eq!(at, Some(Seconds(0.6)));
    let late = Seconds(0.81);
    assert_eq!(schedule(Wake::Idle, at, late), (false, at));
    assert_eq!(schedule(Wake::Immediate, at, late), (true, at));
    assert_eq!(schedule(Wake::At(Seconds(0.5)), at, late), (true, at));
    assert_eq!(schedule(Wake::At(Seconds(1.)), at, late), (false, at));
    let early = Seconds(0.3);
    assert_eq!(schedule(Wake::At(early), at, Seconds(0.2)), (false, Some(early)));
    wake(&mut h, 0.3);
    h.advance(0.709);
    assert!(h.runtime().app().contexts.is_empty());
    wake(&mut h, 0.811);
    h.advance(0.017);
    assert_eq!(h.runtime().app().contexts, [p]);
    assert_eq!(h.runtime().kernel().hold_deadline(), None);
    wake(&mut h, 0.85);
    edge(&mut h, "touchend", 1, p, 980., 990.);
    h.advance(0.163);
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
