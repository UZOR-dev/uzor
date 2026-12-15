pub(super) fn project(values: &[u32], height: f64, first: f64, stride: f64) -> Option<Vec<[f64; 4]>> {
    fn valid(x: f64) -> bool {
        x.is_finite() && (-1_000_000.0..=1_000_000.0).contains(&x)
    }

    if values.is_empty() || values.len() > 100_000 || !valid(height) || height <= 0.0
        || !valid(first) || !valid(stride) || stride <= 0.0
    {
        return None;
    }
    let total: u64 = values.iter().map(|&v| u64::from(v)).sum();
    if total == 0 {
        return None;
    }

    let mut result = Vec::with_capacity(values.len());
    let mut cumulative = 0_u64;
    let mut top = 0.0;
    for (i, &value) in values.iter().enumerate() {
        cumulative += u64::from(value);
        let bottom = if cumulative == total {
            height
        } else {
            height * (cumulative as f64 / total as f64)
        };
        let thickness = (height * (f64::from(value) / total as f64)).min(0.85 * stride);
        let center = first + i as f64 * stride;
        let mut end_top = center - thickness / 2.0;
        let mut end_bottom = center + thickness / 2.0;
        // Independent rounding at a nonzero origin can enlarge the output
        // width. Move each edge one representable step toward the center
        // if needed. Subpixel bands may collapse but never cross a gutter.
        if end_bottom - end_top > 0.85 * stride {
            end_top = end_top.next_up().min(center);
            end_bottom = end_bottom.next_down().max(center);
        }
        if !valid(top) || !valid(bottom) || !valid(end_top) || !valid(end_bottom) {
            return None;
        }
        result.push([top, bottom, end_top, end_bottom]);
        top = bottom;
    }
    Some(result)
}
