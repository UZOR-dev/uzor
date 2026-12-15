use uzor_office::{linked::Point, spark::reduce};
use std::collections::{BTreeMap, BTreeSet};

/// Independent, deliberately non-streaming reference for the column contract.
fn reference(curve: &[Point], width: usize) -> Vec<usize> {
    if width == 0 || curve.is_empty() { return vec![]; }
    let mut groups = BTreeMap::<usize,Vec<&Point>>::new();
    for p in curve {
        let i = ((p.x * width as f64).floor() as usize).min(width - 1);
        groups.entry(i).or_default().push(p);
    }
    let mut indices = BTreeSet::from([curve[0].index, curve.last().unwrap().index]);
    for bucket in groups.values() {
        for descending in [false, true] {
            let item = bucket.iter().min_by(|a,b| {
                let order = a.y.partial_cmp(&b.y).unwrap();
                if descending { order.reverse() } else { order }
            }).unwrap();
            indices.insert(item.index);
        }
    }
    indices.into_iter().collect()
}

#[test]
fn buckets_match_source_with_ties_sparse_indices_and_extreme_widths() {
    let mut seed = 1153u64;
    let mut next = || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1); seed >> 32 };
    for n in 0..=200 {
        let points: Vec<_> = (0..n).map(|i| Point {
            index: i * 7 + 11,
            x: ((i / 3) as f64 / ((n - 1) / 3).max(1) as f64).min(1.0),
            y: (next() % 9) as f64 / 8.0,
        }).collect();
        for width in [0,1,2,3,7,9,16,24,64,100,1024,usize::MAX] {
            let result = reduce(&points, width);
            assert_eq!(result.iter().map(|p| p.index).collect::<Vec<_>>(), reference(&points,width));
            for p in result {
                let q = points[(p.index-11)/7];
                assert_eq!((p.x,p.y),(q.x,q.y));
            }
        }
    }
}

#[test]
fn invalid_tail_cannot_leak_partial_series() {
    let a = Point { index: 3, x: 0.1, y: 0.5 };
    let b = Point { index: 7, x: 0.6, y: 0.7 };
    for bad in [Point{ index: 1, ..b }, b, Point { index: 8, x: 0.45, ..b },
                Point { index: 8, x: f64::NAN, ..b }, Point { index: 8, y: -0.5, ..b },
                Point { index: 8, y: f64::INFINITY, ..b }] {
        assert!(reduce(&[a,b,bad], usize::MAX).is_empty());
    }
}
