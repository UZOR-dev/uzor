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
