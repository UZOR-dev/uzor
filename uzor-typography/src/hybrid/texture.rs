//! Textures: what is laid over an object or over a page — an image of the
//! project, the grain of paper, a halftone screen.

use super::adjust::blend;
use super::asset::{Bitmap, Bitmaps};
use super::error::Error;
use super::model::{Blend, Texture, TextureSource};

/// `bitmap` with `texture` over it, where the bitmap is and nowhere else:
/// a transparent pixel stays transparent.
///
/// `per_point` is how many of the bitmap's pixels a point takes: a halftone
/// screen and a repeated tile are measured in points. `origin` is where the
/// bitmap's corner sits in the object, in points, so that a repeated tile
/// runs on from the object's own corner.
pub fn lay(texture: &Texture, bitmap: &Bitmap, bitmaps: &Bitmaps, per_point: f64, origin: (f64, f64)) -> Result<Bitmap, Error> {
    laid(texture, bitmap, bitmaps, per_point, origin, true)
}

/// [`lay`] with the texture left to stand on its own where the bitmap is
/// transparent, as the grain of a page does.
fn laid(texture: &Texture, bitmap: &Bitmap, bitmaps: &Bitmaps, per_point: f64, origin: (f64, f64), within: bool) -> Result<Bitmap, Error> {
    let image = match &texture.source {
        TextureSource::Asset(asset) => {
            Some(bitmaps.get(asset).filter(|bitmap| bitmap.width > 0 && bitmap.height > 0).ok_or_else(|| Error::Project(format!("there is no asset {asset} for the texture")))?)
        }
        _ => None,
    };
    let strength = texture.opacity.clamp(0.0, 1.0) as f32;
    let mut out = bitmap.clone();
    for (at, px) in out.rgba.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((at % bitmap.width as usize) as f64, (at / bitmap.width as usize) as f64);
        let over = match (&texture.source, image) {
            (TextureSource::Asset(_), Some(image)) => {
                // One tile of so many points, or one over the whole object.
                let (u, v) = match texture.tile {
                    Some((wide, tall)) => (((x / per_point + origin.0) / wide).fract(), ((y / per_point + origin.1) / tall).fract()),
                    None => ((x + 0.5) / bitmap.width as f64, (y + 0.5) / bitmap.height as f64),
                };
                let at = (v.clamp(0.0, 0.999_999) * image.height as f64) as usize * image.width as usize
                    + (u.clamp(0.0, 0.999_999) * image.width as f64) as usize;
                [f32::from(image.rgba[at * 4]) / 255.0, f32::from(image.rgba[at * 4 + 1]) / 255.0, f32::from(image.rgba[at * 4 + 2]) / 255.0, f32::from(image.rgba[at * 4 + 3]) / 255.0]
            }
            (TextureSource::Grain { amount, seed }, _) => {
                // Speckle from -1 to 1, as strong as `amount`.
                let speckle = (speckle(x as u64, y as u64, *seed) - 0.5) * 2.0 * *amount as f32;
                let dark = 1.0 + speckle.min(0.0);
                let light = speckle.max(0.0);
                match texture.mode {
                    Blend::Multiply => [dark, dark, dark, strength],
                    Blend::Screen => [light, light, light, strength],
                    Blend::SoftLight => [0.5 + speckle / 2.0, 0.5 + speckle / 2.0, 0.5 + speckle / 2.0, strength],
                    // Dark speckle is laid over as black, light as white.
                    Blend::Overlay => {
                        let tone = if speckle >= 0.0 { 1.0 } else { 0.0 };
                        [tone, tone, tone, speckle.abs() * strength]
                    }
                }
            }
            (TextureSource::Halftone { spacing, angle }, _) => {
                // Dots on a square screen, turned by `angle`.
                let side = (spacing * per_point).max(0.5);
                let turn = angle.to_radians();
                let (u, v) = (x * turn.cos() + y * turn.sin(), y * turn.cos() - x * turn.sin());
                let (du, dv) = ((u.rem_euclid(side) - side / 2.0) as f32, (v.rem_euclid(side) - side / 2.0) as f32);
                let ink = (side as f32 * 0.38 - (du * du + dv * dv).sqrt() + 0.5).clamp(0.0, 1.0) * strength;
                if matches!(texture.mode, Blend::Screen) { [0.0, 0.0, 0.0, 0.0] } else { [0.0, 0.0, 0.0, ink] }
            }
            (TextureSource::Asset(_), None) => [0.0; 4],
        };
        let under = [f32::from(px[0]) / 255.0, f32::from(px[1]) / 255.0, f32::from(px[2]) / 255.0, f32::from(px[3]) / 255.0];
        let mut over = over;
        if matches!(texture.source, TextureSource::Asset(_)) {
            over[3] *= strength;
        }
        let mut mixed = blend(under, over, texture.mode);
        // The texture is the object's: how much of it is there is the object's own.
        if within {
            mixed[3] = under[3];
        }
        for (channel, value) in px.iter_mut().zip(mixed) {
            *channel = (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
    }
    Ok(out)
}

/// The same number from 0 to 1 for the same pixel and seed, every time,
/// with no pattern the eye follows from one pixel to the next.
fn speckle(x: u64, y: u64, seed: u64) -> f32 {
    let mut h = x.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ y.wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ seed.wrapping_mul(0x1656_67B1_9E37_79F9);
    h = (h ^ (h >> 33)).wrapping_mul(0xff51_afd7_ed55_8ccd);
    h = (h ^ (h >> 33)).wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    h ^= h >> 33;
    (h >> 40) as f32 / 16_777_215.0
}

/// The paper's grain as an image to lay over a box of `width` × `height`
/// points: light and dark speckle, nothing else. `None` for a texture that
/// is not grain or a halftone screen.
pub fn paper(texture: &Texture, width: f64, height: f64, per_point: f64) -> Option<Bitmap> {
    if !matches!(texture.source, TextureSource::Grain { .. } | TextureSource::Halftone { .. }) {
        return None;
    }
    let empty = Bitmap::new((width * per_point).max(1.0) as u32, (height * per_point).max(1.0) as u32);
    laid(texture, &empty, &Bitmaps::default(), per_point, (0.0, 0.0), false).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bitmaps(bitmap: Bitmap) -> Bitmaps {
        let mut bitmaps = Bitmaps::default();
        bitmaps.insert("tex", bitmap);
        bitmaps
    }

    fn pixel(bitmap: &Bitmap) -> [u8; 4] {
        bitmap.rgba[..4].try_into().unwrap()
    }

    #[test]
    fn a_texture_of_an_image_is_multiplied_over_an_object() {
        let object = Bitmap { width: 1, height: 1, rgba: vec![200, 100, 50, 255] };
        let white = bitmaps(Bitmap { width: 1, height: 1, rgba: vec![255, 255, 255, 255] });
        let texture = Texture { source: TextureSource::Asset("tex".into()), mode: Blend::Multiply, ..Default::default() };
        assert_eq!(pixel(&lay(&texture, &object, &white, 4.0, (0.0, 0.0)).unwrap()), [200, 100, 50, 255]);

        // Half strength over a half-dark texture: a quarter darker.
        let grey = bitmaps(Bitmap { width: 1, height: 1, rgba: vec![128, 128, 128, 255] });
        let texture = Texture { opacity: 0.5, ..texture };
        let out = pixel(&lay(&texture, &object, &grey, 4.0, (0.0, 0.0)).unwrap());
        assert_eq!(out, [150, 75, 38, 255]);
        assert!(lay(&texture, &object, &Bitmaps::default(), 4.0, (0.0, 0.0)).unwrap_err().to_string().contains("there is no asset tex"));
    }

    #[test]
    fn no_grain_and_no_dots_change_nothing() {
        let object = Bitmap { width: 8, height: 8, rgba: [100, 150, 200, 255].repeat(8 * 8) };

        let flat = Texture { source: TextureSource::Grain { amount: 0.0, seed: 7 }, ..Default::default() };
        assert_eq!(lay(&flat, &object, &Bitmaps::default(), 4.0, (0.0, 0.0)).unwrap(), object);

        // Where the object is not, its texture is not either.
        let mut holed = object.clone();
        holed.rgba[3] = 0;
        let speckled = Texture { source: TextureSource::Grain { amount: 0.4, seed: 1 }, ..Default::default() };
        let out = lay(&speckled, &holed, &Bitmaps::default(), 4.0, (0.0, 0.0)).unwrap();
        assert_eq!(out.rgba[3], 0, "the grain shows where the object is not");
        assert_eq!(out.rgba[7], 255, "the grain made a pixel of the object see-through");

        // A screen of dots one point apart, 300 ppi: dots with paper between them.
        let dots = Texture { source: TextureSource::Halftone { spacing: 1.0, angle: 0.0 }, mode: Blend::Multiply, ..Default::default() };
        let out = lay(&dots, &object, &Bitmaps::default(), 300.0 / 72.0, (0.0, 0.0)).unwrap();
        assert!(out.rgba.chunks_exact(4).any(|px| px[0] < 20), "the middle of a dot is ink");
        assert!(out.rgba.chunks_exact(4).any(|px| px[0] == 100), "between dots the paper shows");

        // Paper grain is an image of its own, and nothing for an image texture.
        let grain = Texture { source: TextureSource::Grain { amount: 0.4, seed: 1 }, ..Default::default() };
        let sheet = paper(&grain, 20.0, 10.0, 300.0 / 72.0).unwrap();
        assert_eq!((sheet.width, sheet.height), (83, 41));
        assert!(sheet.rgba.chunks_exact(4).all(|px| px[0] == 0 || px[0] == 255));
        assert!(paper(&texture_of_an_image(), 20.0, 10.0, 4.0).is_none());
    }

    fn texture_of_an_image() -> Texture {
        Texture { source: TextureSource::Asset("tex".into()), ..Default::default() }
    }
}
