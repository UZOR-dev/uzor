use super::{FrameSlot, Matrix, Owner};

fn slot(matrix: Matrix, width: f64, height: f64, clip: (f64, f64, f64, f64)) -> FrameSlot {
    FrameSlot {
        owner: Owner::Spread { id: "test".into() },
        ancestry: Vec::new(),
        locked: false,
        width,
        height,
        matrix,
        inverse: matrix.inverse().unwrap(),
        clip,
    }
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-8, "{actual} != {expected}");
}

fn bounds_equal(actual: (f64, f64, f64, f64), expected: (f64, f64, f64, f64)) {
    close(actual.0, expected.0);
    close(actual.1, expected.1);
    close(actual.2, expected.2);
    close(actual.3, expected.3);
}

fn hit_equal(actual: Option<(f64, f64)>, expected: (f64, f64)) {
    let actual = actual.unwrap();
    close(actual.0, expected.0);
    close(actual.1, expected.1);
}

#[test]
fn rotated_clip_has_tight_bounds_and_exact_hits() {
    let s = 0.5_f64.sqrt();
    let frame = slot(
        Matrix { a: s, b: s, c: -s, d: s, x: 0.0, y: 0.0 },
        2.0, 2.0, (0.5, 0.0, 1.3, 1.0),
    );
    let zone = frame.zone(0.0, 0.0, 2.0, 2.0).unwrap();
    // The clipped triangle has vertices (0.5, 0.5), (0.5, 1), (1, 1).
    bounds_equal(zone.bounds(), (0.5, 0.5, 0.5, 0.5));
    hit_equal(zone.hit((0.6, 0.8)), (1.4 * s, 0.2 * s));
    assert!(zone.hit((0.9, 0.55)).is_none());
    assert!(zone.hit((0.6, 1.1)).is_none());
}

#[test]
fn rotated_bbox_overlap_without_polygon_overlap_is_empty() {
    let s = 0.5_f64.sqrt();
    let frame = slot(
        Matrix { a: s, b: s, c: -s, d: s, x: 0.0, y: 0.0 },
        2.0, 2.0, (1.0, 0.0, 1.3, 0.5),
    );
    assert!(frame.zone(0.0, 0.0, 2.0, 2.0).is_none());
}

#[test]
fn adjacent_cells_are_half_open_in_local_coordinates() {
    let frame = slot(Matrix::translate(10.0, 20.0), 4.0, 2.0, (0.0, 0.0, 50.0, 50.0));
    let left = frame.zone(0.0, 0.0, 2.0, 2.0).unwrap();
    let right = frame.zone(2.0, 0.0, 2.0, 2.0).unwrap();
    assert!(left.hit((12.0, 21.0)).is_none());
    hit_equal(right.hit((12.0, 21.0)), (2.0, 1.0));
    hit_equal(left.hit((11.0, 21.0)), (1.0, 1.0));
    assert!(right.hit((14.0, 21.0)).is_none());
    assert!(left.hit((11.0, 22.0)).is_none());
}

#[test]
fn negative_scale_preserves_local_hit_and_boundary_ownership() {
    let frame = slot(
        Matrix { a: -2.0, b: 0.0, c: 0.0, d: 3.0, x: 10.0, y: 0.0 },
        4.0, 4.0, (0.0, 0.0, 20.0, 20.0),
    );
    let left = frame.zone(0.0, 0.0, 2.0, 4.0).unwrap();
    let right = frame.zone(2.0, 0.0, 2.0, 4.0).unwrap();
    bounds_equal(left.bounds(), (6.0, 0.0, 4.0, 12.0));
    bounds_equal(right.bounds(), (2.0, 0.0, 4.0, 12.0));
    assert!(left.hit((6.0, 3.0)).is_none());
    hit_equal(right.hit((6.0, 3.0)), (2.0, 1.0));
    hit_equal(right.hit((4.0, 6.0)), (3.0, 2.0));
}

#[test]
fn request_is_clipped_to_frame_and_sheet() {
    let frame = slot(Matrix::translate(10.0, 20.0), 4.0, 4.0, (11.0, 20.5, 15.0, 25.0));
    let zone = frame.zone(-2.0, -3.0, 4.0, 5.0).unwrap();
    bounds_equal(zone.bounds(), (11.0, 20.5, 1.0, 1.5));
    hit_equal(zone.hit((11.5, 21.0)), (1.5, 1.0));
    assert!(zone.hit((10.5, 21.0)).is_none());
    assert!(zone.hit((11.5, 22.5)).is_none());
    assert!(frame.zone(5.0, 0.0, 1.0, 1.0).is_none());
    assert!(frame.zone(-3.0, 0.0, 1.0, 1.0).is_none());
}

#[test]
fn rejects_empty_nonfinite_and_out_of_range_inputs() {
    let frame = slot(Matrix::translate(0.0, 0.0), 4.0, 4.0, (0.0, 0.0, 4.0, 4.0));
    for (x, y, w, h) in [
        (0.0, 0.0, 0.0, 1.0), (0.0, 0.0, 1.0, -1.0),
        (f64::NAN, 0.0, 1.0, 1.0), (0.0, f64::INFINITY, 1.0, 1.0),
        (0.0, 0.0, f64::INFINITY, 1.0), (0.0, 0.0, 1.0, f64::NAN),
        (1.0e12 + 1.0, 0.0, 1.0, 1.0), (0.0, 0.0, 1.0e12 + 1.0, 1.0),
        (1.0e12, 0.0, 1.0, 1.0),
    ] {
        assert!(frame.zone(x, y, w, h).is_none());
    }
    let zone = frame.zone(0.0, 0.0, 4.0, 4.0).unwrap();
    assert!(zone.hit((f64::NAN, 1.0)).is_none());
    assert!(zone.hit((1.0, f64::INFINITY)).is_none());
    assert!(zone.hit((1.0e12 + 1.0, 1.0)).is_none());
}
