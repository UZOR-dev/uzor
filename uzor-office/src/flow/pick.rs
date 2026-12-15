pub(super) fn pick(bands: &[[f64; 4]], x: f64, y: f64) -> Option<usize> {
    if !x.is_finite() || !(0.0..=1.0).contains(&x)
        || !y.is_finite() || !(-1e6..=1e6).contains(&y)
    {
        return None;
    }
    let k = super::ease::blend(x)?;
    bands.iter().enumerate().rev().find_map(|(index, &band)| {
        let [top, bottom] = super::edges::span(band, k)?;
        (top <= y && y < bottom).then_some(index)
    })
}
