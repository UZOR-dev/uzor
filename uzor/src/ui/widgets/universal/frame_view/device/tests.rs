use super::*;

const PHONE: Device = Device::Phone { camera: Camera::Island };
const DESK: Device = Device::Desktop { controls_left: false };

fn tap(sim: &mut Simulator, area: Rect, r: Rect) {
    sim.press(area, r.center_x(), r.center_y());
    sim.release(area, r.center_x(), r.center_y());
}

#[test]
fn scaled_screen_maps_only_content() {
    let area = Rect::new(20.0, 5.0, 300.0, 400.0);
    let mut sim = Simulator::new(PHONE, 400, 800);
    let l = sim.layout(area).unwrap();
    assert_eq!(l.scale, 0.5);
    assert_eq!(l.viewport(), (382.0, 724.0));
    let hit = sim.hit(area, l.screen.center_x(), l.screen.center_y());
    assert_eq!(hit, Hit::Surface(191.0, 362.0));
    assert_eq!(l.pixel(hit, 1280, 720), Some((640.0, 360.0)));
    assert_eq!(l.pixel(Hit::Surface(12.0, 10.0), 1280, 720), None);
    assert_eq!(sim.hit(area, l.body.x, l.body.y), Hit::Outside);
    assert_eq!(l.pixel(Hit::Shade, 400, 800), None);
    let tiny = sim.layout(Rect::new(0.0, 0.0, 1.0, 1.0)).unwrap();
    assert_eq!(tiny.pixel(hit, 1280, 720), Some((640.0, 360.0)));
    sim.rotate();
    let landscape = sim.layout(area).unwrap();
    assert!(landscape.screen.width > landscape.screen.height);
    assert!(sim.layout(Rect::default()).is_none());
}

#[test]
fn shade_intercepts_input_and_home_restores() {
    let area = Rect::new(0.0, 0.0, 600.0, 900.0);
    let mut sim = Simulator::new(PHONE, 400, 800);
    let l = sim.layout(area).unwrap();
    sim.press(area, l.top.center_x(), l.top.center_y());
    sim.drag(area, 300.0, l.screen.y + 22.0);
    assert!(sim.shade() > 0.0 && sim.shade() < 1.0);
    sim.cancel();
    assert_eq!(sim.shade(), 0.0);
    tap(&mut sim, area, l.top);
    assert_eq!(sim.hit(area, 300.0, 450.0), Hit::Dismiss);
    tap(&mut sim, area, l.slider);
    assert!((sim.brightness() - 0.5).abs() < 1e-8);
    tap(&mut sim, area, l.screen);
    assert_eq!(sim.shade(), 0.0);
    tap(&mut sim, area, l.bottom);
    assert_eq!(sim.state(), State::Minimized);
    let dock = sim.layout(area).unwrap().body;
    tap(&mut sim, area, dock);
    assert_eq!(sim.layout(area).unwrap().screen, l.screen);
}

#[test]
fn desktop_geometry_controls_and_capture() {
    let area = Rect::new(10.0, 10.0, 1000.0, 760.0);
    let mut sim = Simulator::new(DESK, 640, 480);
    let l = sim.layout(area).unwrap();
    let x = l.top.center_x();
    let y = l.top.center_y();
    assert_eq!(sim.press(area, x, y), Hit::Move);
    sim.release(area, x + 70.0, y - 20.0);
    let moved = sim.layout(area).unwrap().body;
    assert_eq!(moved.x, l.body.x + 70.0);
    assert_eq!(sim.press(area, moved.x + 2.0, moved.center_y()), Hit::Resize(-1, 0));
    sim.release(area, 0.0, moved.center_y());
    let l = sim.layout(area).unwrap();
    assert_eq!(l.body.x, area.x);
    assert_eq!(l.body.right(), moved.right());
    tap(&mut sim, area, l.controls[1].1);
    let max = sim.layout(area).unwrap();
    assert_eq!(max.body, area);
    tap(&mut sim, area, max.controls[2].1);
    let dock = sim.layout(area).unwrap().body;
    tap(&mut sim, area, dock);
    assert_eq!(sim.state(), State::Maximized);
    tap(&mut sim, area, max.controls[1].1);
    assert_eq!(sim.layout(area).unwrap().body, l.body);
    let close = l.controls[0].1;
    sim.press(area, close.center_x(), close.center_y());
    sim.release(area, x, y);
    assert_eq!(sim.state(), State::Normal);
    tap(&mut sim, area, close);
    assert!(sim.layout(area).is_none());
    assert_eq!(sim.hit(area, x, y), Hit::Outside);
}
