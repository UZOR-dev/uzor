pub(super) fn blend(x: f64) -> Option<f64> {
    if !(0.0..=1.0).contains(&x) {
        return None;
    }
    if x == 0.0 || x == 0.5 || x == 1.0 {
        return Some(x);
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..60 {
        let t = (lo + hi) * 0.5;
        let u = 1.0 - t;
        let bx = 3.0 * u * u * t * super::INSET + 3.0 * u * t * t * (1.0 - super::INSET) + t * t * t;
        if bx < x {
            lo = t;
        } else {
            hi = t;
        }
    }
    let t = (lo + hi) * 0.5;
    Some(t * t * (3.0 - 2.0 * t))
}
