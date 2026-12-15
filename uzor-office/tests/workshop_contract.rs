//! Public contract probes. Each test also rejects a distinct faulty implementation.
use uzor_office::{allocation::allocate, flow::{extent, hit, project}};

#[test]
fn allocate_ties_favor_earlier_indices() {
    assert_eq!(allocate(2, &[1, 1, 1]), Some(vec![1, 1, 0]));
}

#[test]
fn negative_ties_restore_sign_after_allocation() {
    assert_eq!(allocate(-1, &[1, 1]), Some(vec![-1, 0]));
    assert_eq!(allocate(-5, &[1, 1]), Some(vec![-3, -2]));
}

#[test]
fn minimum_total_with_zero_weight() {
    assert_eq!(allocate(i64::MIN, &[1, 0, 1]), Some(vec![i64::MIN / 2, 0, i64::MIN / 2]));
}

#[test]
fn allocate_validates_weights_for_zero_total() {
    assert_eq!(allocate(0, &[]), None);
    assert_eq!(allocate(7, &[0, 0]), None);
    assert_eq!(allocate(0, &[0, 5]), Some(vec![0, 0]));
}

#[test]
fn capped_width_respects_strict_pitch() {
    let result = project(&[1], 1.0, 786432.0, 1.0);
    assert!(result.is_some());
    if let Some(bands) = result {
        assert_eq!(bands.len(), 1);
        let width = bands[0][3] - bands[0][2];
        assert!(width > 0.0);
        assert!(width <= 0.85);
    }
}

#[test]
fn flat_boundaries_remain_exact() {
    assert_eq!(extent([2.0, 6.0, 2.0, 6.0], 0.25), Some([2.0, 6.0]));
}

#[test]
fn occlusion_preserves_paint_order_and_half_open_edges() {
    let bands = vec![
        [0.0, 2.0, 0.0, 2.0],
        [3.0, 1.0, 3.0, 1.0],
        [1.0, 3.0, 1.0, 3.0],
        [3.0, 4.0, 3.0, 4.0],
    ];
    assert_eq!(hit(&bands, 0.5, 0.0), Some(0));
    assert_eq!(hit(&bands, 0.5, 1.5), Some(2));
    assert_eq!(hit(&bands, 0.5, 2.0), Some(2));
    assert_eq!(hit(&bands, 0.5, 3.0), Some(3));
    assert_eq!(hit(&bands, 0.5, 4.0), None);
}

#[test]
fn rejects_end_edges_outside_domain() {
    assert!(project(&[1], 1.0, 1_000_000.0, 1.0).is_none());
    assert!(project(&[1], 1.0, 999_999.0, 1.0).is_some());
}
