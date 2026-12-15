pub(super) fn span(b: [f64; 4], k: f64) -> Option<[f64; 2]> {
    if !k.is_finite()
        || !(0.0..=1.0).contains(&k)
        || b.iter().any(|v| !v.is_finite() || !(-1e6..=1e6).contains(v))
        || b[0] > b[1]
        || b[2] > b[3]
    {
        return None;
    }
    if k == 0.0 {
        return Some([b[0], b[1]]);
    }
    if k == 1.0 {
        return Some([b[2], b[3]]);
    }
    let interpolate = |a: f64, z: f64| {
        if a == z {
            a
        } else {
            (a * (1.0 - k) + z * k).clamp(a.min(z), a.max(z))
        }
    };
    Some([interpolate(b[0], b[2]), interpolate(b[1], b[3])])
}
