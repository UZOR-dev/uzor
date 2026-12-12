//! Colour as numbers a layer changes it by: an adjustment over the pixels of
//! an image, and the ways a texture is laid over what is under it.

use super::asset::Bitmap;
use super::model::{Adjustment, Blend};

impl Adjustment {
    /// Whether it changes nothing.
    pub fn is_neutral(&self) -> bool {
        self.temperature == 0.0 && self.tint == 0.0 && self.saturation == 1.0 && self.contrast == 1.0 && self.levels.is_none() && self.curve.is_empty()
    }

    /// Its curve as the numbers a pixel is read against.
    fn curve(&self) -> Vec<(f32, f32)> {
        self.curve.iter().map(|&(input, output)| (input as f32, output as f32)).collect()
    }
}

/// `bitmap` with every adjustment applied to it, in order: levels, the
/// curve, the white balance, saturation, contrast.
pub fn adjust(bitmap: &Bitmap, adjustments: &[&Adjustment]) -> Bitmap {
    if adjustments.iter().all(|adjustment| adjustment.is_neutral()) {
        return bitmap.clone();
    }
    let curves: Vec<Vec<(f32, f32)>> = adjustments.iter().map(|adjustment| adjustment.curve()).collect();
    let mut out = bitmap.clone();
    for px in out.rgba.chunks_exact_mut(4) {
        if px[3] == 0 {
            continue;
        }
        let mut color = [f32::from(px[0]) / 255.0, f32::from(px[1]) / 255.0, f32::from(px[2]) / 255.0];
        for (adjustment, curve) in adjustments.iter().zip(&curves) {
            color = one(color, adjustment, curve);
        }
        for (channel, value) in px.iter_mut().take(3).zip(color) {
            *channel = (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
    }
    out
}

fn one(color: [f32; 3], adjustment: &Adjustment, curve: &[(f32, f32)]) -> [f32; 3] {
    let mut color = color;
    if let Some(levels) = adjustment.levels {
        let (black, white) = (levels.black as f32, levels.white as f32);
        for value in &mut color {
            *value = ((*value - black) / (white - black)).clamp(0.0, 1.0).powf(1.0 / levels.gamma as f32);
        }
    }
    for value in &mut color {
        *value = along_curve(*value, curve);
    }
    let (temperature, tint) = (adjustment.temperature as f32, adjustment.tint as f32);
    if temperature != 0.0 {
        color[0] *= 1.0 + 0.2 * temperature;
        color[2] *= 1.0 - 0.2 * temperature;
    }
    if tint != 0.0 {
        color[1] *= 1.0 - 0.2 * tint;
    }
    if adjustment.saturation != 1.0 {
        let light = 0.299 * color[0] + 0.587 * color[1] + 0.114 * color[2];
        for value in &mut color {
            *value = light + (*value - light) * adjustment.saturation as f32;
        }
    }
    if adjustment.contrast != 1.0 {
        for value in &mut color {
            *value = (*value - 0.5) * adjustment.contrast as f32 + 0.5;
        }
    }
    color
}

/// Where `input` lands on a curve of points whose inputs rise: a straight
/// line between two neighbouring points, and the ends held beyond them.
fn along_curve(input: f32, curve: &[(f32, f32)]) -> f32 {
    if curve.is_empty() {
        return input;
    }
    match curve.iter().position(|&(x, _)| x >= input) {
        None => curve[curve.len() - 1].1,
        Some(0) => curve[0].1,
        Some(next) => {
            let (previous, right) = (curve[next - 1], curve[next]);
            let share = (input - previous.0) / (right.0 - previous.0);
            previous.1 + (right.1 - previous.1) * share
        }
    }
}

/// `over` laid over `under`, each a straight colour and alpha in 0 to 1, in
/// `mode` (the formulas of PDF 1.7, section 11.3.5, and of CSS Compositing).
pub fn blend(under: [f32; 4], over: [f32; 4], mode: Blend) -> [f32; 4] {
    let alpha = over[3] + under[3] * (1.0 - over[3]);
    if alpha <= 0.0 {
        return [0.0; 4];
    }
    let mut out = [0.0; 4];
    for channel in 0..3 {
        let (backdrop, source) = (under[channel], over[channel]);
        let mixed = match mode {
            // Laid over: the source colour, as it is.
            Blend::Overlay => source,
            Blend::Multiply => backdrop * source,
            Blend::Screen => backdrop + source - backdrop * source,
            Blend::SoftLight if source <= 0.5 => backdrop - (1.0 - 2.0 * source) * backdrop * (1.0 - backdrop),
            Blend::SoftLight => {
                let lit = if backdrop <= 0.25 { ((16.0 * backdrop - 12.0) * backdrop + 4.0) * backdrop } else { backdrop.sqrt() };
                backdrop + (2.0 * source - 1.0) * (lit - backdrop)
            }
        };
        out[channel] = (over[3] * (1.0 - under[3]) * source + under[3] * (1.0 - over[3]) * backdrop + over[3] * under[3] * mixed) / alpha;
    }
    out[3] = alpha;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(rgb: [u8; 3]) -> Bitmap {
        Bitmap { width: 1, height: 1, rgba: [rgb[0], rgb[1], rgb[2], 255].into() }
    }

    #[test]
    fn an_adjustment_that_says_nothing_changes_nothing() {
        let bitmap = image([120, 40, 200]);
        let plain = Adjustment::default();
        assert!(plain.is_neutral());
        assert_eq!(adjust(&bitmap, &[&plain]), bitmap);
        // A transparent pixel is left alone.
        let mut clear = bitmap.clone();
        clear.rgba[3] = 0;
        let mut contrast = Adjustment::default();
        contrast.contrast = 3.0;
        assert_eq!(adjust(&clear, &[&contrast]), clear);
    }

    #[test]
    fn saturation_zero_is_grey_and_contrast_zero_is_flat() {
        let mut grey = Adjustment::default();
        grey.saturation = 0.0;
        assert_eq!(&adjust(&image([200, 100, 0]), &[&grey]).rgba[..3], &[119, 119, 119]);
        let mut flat = Adjustment::default();
        flat.contrast = 0.0;
        assert_eq!(&adjust(&image([200, 100, 0]), &[&flat]).rgba[..3], &[128, 128, 128]);

        // Warmer is redder and bluer is the other way.
        let mut warm = Adjustment::default();
        warm.temperature = 1.0;
        let out = adjust(&image([100, 100, 100]), &[&warm]).rgba;
        assert_eq!((out[0], out[1], out[2]), (120, 100, 80));
        let mut magenta = Adjustment::default();
        magenta.tint = 1.0;
        assert_eq!(adjust(&image([100, 100, 100]), &[&magenta]).rgba[1], 80);
    }

    #[test]
    fn levels_and_a_curve_move_the_tones() {
        let mut levels = Adjustment::default();
        // What was half is white after this.
        levels.levels = Some(super::super::model::Levels { black: 0.0, white: 0.5, gamma: 1.0 });
        assert_eq!(&adjust(&image([64, 127, 191]), &[&levels]).rgba[..3], &[128, 254, 255]);

        let mut curved = Adjustment::default();
        curved.curve = vec![(0.0, 0.0), (0.5, 0.75), (1.0, 1.0)];
        // A straight line between the points: a quarter lands at three eighths.
        assert_eq!(&adjust(&image([64, 127, 255]), &[&curved]).rgba[..3], &[96, 191, 255]);

        // Two adjustments in a row: the second reads what the first wrote.
        let mut darken = Adjustment::default();
        darken.contrast = 0.0;
        assert_eq!(adjust(&image([200, 10, 0]), &[&levels, &darken]).rgba, [128, 128, 128, 255]);
    }

    #[test]
    fn a_texture_multiplies_screens_and_lays_over() {
        let red = [1.0, 0.0, 0.0, 1.0];
        let opaque = |r: f32, g: f32, b: f32| [r, g, b, 1.0];
        // White multiplies to nothing, black to black.
        assert_eq!(blend(red, opaque(1.0, 1.0, 1.0), Blend::Multiply), red);
        assert_eq!(blend(red, opaque(0.0, 0.0, 0.0), Blend::Multiply), [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(blend(red, opaque(0.5, 0.5, 0.5), Blend::Multiply), [0.5, 0.0, 0.0, 1.0]);
        // Screen with black changes nothing; with white, all is white.
        assert_eq!(blend(red, opaque(0.0, 0.0, 0.0), Blend::Screen), red);
        assert_eq!(blend(red, opaque(1.0, 1.0, 1.0), Blend::Screen), [1.0; 4]);
        // Half-transparent white over red, laid over: pink of a half.
        assert_eq!(blend(red, [1.0, 1.0, 1.0, 0.5], Blend::Overlay), [1.0, 0.5, 0.5, 1.0]);
        // Soft light with mid grey is neutral; dark darkens a little, light lightens.
        let grey = opaque(0.5, 0.5, 0.5);
        assert!((blend(grey, grey, Blend::SoftLight)[0] - 0.5).abs() < 1e-6);
        assert!(blend(grey, opaque(0.0, 0.0, 0.0), Blend::SoftLight)[0] < 0.5);
        assert!(blend(grey, opaque(1.0, 1.0, 1.0), Blend::SoftLight)[0] > 0.5);
        // Nothing over nothing is nothing.
        assert_eq!(blend([0.0; 4], [0.2, 0.2, 0.2, 0.0], Blend::Multiply), [0.0; 4]);
    }
}
