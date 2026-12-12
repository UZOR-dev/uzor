//! The pixels of an asset, and what is made from them.

use std::collections::BTreeMap;

/// Straight-alpha RGBA pixels: 4 bytes per pixel, rows from the top.
#[derive(Clone, Debug, PartialEq)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Bitmap {
    /// A transparent bitmap of `width` × `height` pixels.
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height, rgba: vec![0; width as usize * height as usize * 4] }
    }

    /// Reads an 8-bit PNG. A palette and greyscale are expanded, 16-bit is
    /// reduced to 8.
    pub fn decode_png(bytes: &[u8]) -> Result<Self, String> {
        let mut decoder = png::Decoder::new(bytes);
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA);
        let mut reader = decoder.read_info().map_err(|e| format!("not a PNG: {e}"))?;
        let mut buf = vec![0u8; reader.output_buffer_size()];
        let frame = reader.next_frame(&mut buf).map_err(|e| format!("not a PNG: {e}"))?;
        buf.truncate(frame.buffer_size());
        let rgba = match frame.color_type {
            png::ColorType::Rgba => buf,
            png::ColorType::Rgb => buf.chunks_exact(3).flat_map(|px| [px[0], px[1], px[2], 255]).collect(),
            png::ColorType::GrayscaleAlpha => buf.chunks_exact(2).flat_map(|px| [px[0], px[0], px[0], px[1]]).collect(),
            png::ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
            other => return Err(format!("a PNG with {other:?} pixels is not supported")),
        };
        Ok(Self { width: frame.width, height: frame.height, rgba })
    }

    /// The bitmap as an 8-bit RGBA PNG.
    pub fn encode_png(&self) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, self.width, self.height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header().map_err(|e| e.to_string())?.write_image_data(&self.rgba).map_err(|e| e.to_string())?;
        }
        Ok(out)
    }

    /// `self` with its alpha multiplied by the coverage of `mask`. Where the
    /// mask has an alpha channel of its own that is the coverage; else how
    /// light each pixel is: white keeps, black cuts. A mask of another size is
    /// read at the nearest pixel.
    pub fn cut_out(&self, mask: &Bitmap) -> Self {
        let mut out = self.clone();
        if self.width == 0 || self.height == 0 || mask.width == 0 || mask.height == 0 {
            return out;
        }
        let own_alpha = mask.rgba.chunks_exact(4).any(|px| px[3] < 255);
        for y in 0..self.height {
            for x in 0..self.width {
                // Widened before the multiply: a 4 K image overflows `u32` otherwise.
                let mx = (x as u64 * mask.width as u64 / self.width as u64) as u32;
                let my = (y as u64 * mask.height as u64 / self.height as u64) as u32;
                let m = &mask.rgba[(my as usize * mask.width as usize + mx as usize) * 4..][..4];
                let coverage = if own_alpha { u32::from(m[3]) } else { (u32::from(m[0]) * 299 + u32::from(m[1]) * 587 + u32::from(m[2]) * 114) / 1000 };
                let at = (y * self.width + x) as usize * 4;
                out.rgba[at + 3] = (u32::from(self.rgba[at + 3]) * coverage / 255) as u8;
            }
        }
        out
    }

    /// The rectangle of `self` at (`x`, `y`), in pixels.
    pub fn crop(&self, x: u32, y: u32, width: u32, height: u32) -> Result<Self, String> {
        let short = || format!("outside the {} × {} image", self.width, self.height);
        let right = x.checked_add(width).ok_or_else(short)?;
        let bottom = y.checked_add(height).ok_or_else(short)?;
        if right > self.width || bottom > self.height {
            return Err(short());
        }
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for row in y..bottom {
            let from = (row * self.width + x) as usize * 4;
            rgba.extend_from_slice(&self.rgba[from..from + width as usize * 4]);
        }
        Ok(Self { width, height, rgba })
    }
}

/// Every asset's pixels, by asset id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bitmaps(BTreeMap<String, Bitmap>);

impl Bitmaps {
    pub fn get(&self, id: &str) -> Option<&Bitmap> {
        self.0.get(id)
    }

    pub fn insert(&mut self, id: &str, bitmap: Bitmap) {
        self.0.insert(id.to_owned(), bitmap);
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(bitmap: &Bitmap, x: u32, y: u32) -> [u8; 4] {
        let at = (y * bitmap.width + x) as usize * 4;
        bitmap.rgba[at..at + 4].try_into().unwrap()
    }

    fn grey(level: u8, alpha: u8) -> Bitmap {
        let mut bitmap = Bitmap::new(1, 1);
        bitmap.rgba = vec![level, level, level, alpha];
        bitmap
    }

    #[test]
    fn a_png_goes_through_and_back() {
        let mut bitmap = Bitmap::new(3, 2);
        for (i, byte) in bitmap.rgba.iter_mut().enumerate() {
            *byte = (i * 7 % 256) as u8;
        }
        let bytes = bitmap.encode_png().unwrap();
        assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G']));
        assert_eq!(Bitmap::decode_png(&bytes).unwrap(), bitmap);
        assert!(Bitmap::decode_png(b"not a png").unwrap_err().contains("not a PNG"));
    }

    #[test]
    fn an_alpha_mask_multiplies_the_alpha_and_nothing_else() {
        let image = Bitmap { width: 1, height: 1, rgba: vec![10, 20, 30, 200] };
        let cut = image.cut_out(&grey(0, 128));
        assert_eq!(pixel(&cut, 0, 0), [10, 20, 30, 100]);
        // The image itself is not touched: that is the original.
        assert_eq!(image.rgba[3], 200);
    }

    #[test]
    fn an_opaque_mask_is_read_by_how_light_it_is() {
        let image = Bitmap { width: 2, height: 1, rgba: vec![0, 0, 0, 255, 0, 0, 0, 255] };
        let mask = Bitmap { width: 2, height: 1, rgba: vec![255, 255, 255, 255, 0, 0, 0, 255] };
        let cut = image.cut_out(&mask);
        assert_eq!(pixel(&cut, 0, 0)[3], 255);
        assert_eq!(pixel(&cut, 1, 0)[3], 0);
    }

    #[test]
    fn a_mask_of_another_size_is_read_at_the_nearest_pixel() {
        // 4 pixels over a 2-pixel mask: the left half kept, the right half cut.
        let mut image = Bitmap::new(4, 1);
        for px in image.rgba.chunks_exact_mut(4) {
            px[3] = 255;
        }
        let mask = Bitmap { width: 2, height: 1, rgba: vec![255, 255, 255, 255, 0, 0, 0, 255] };
        let cut = image.cut_out(&mask);
        assert_eq!((0..4).map(|x| pixel(&cut, x, 0)[3]).collect::<Vec<_>>(), [255, 255, 0, 0]);
    }

    #[test]
    fn a_crop_is_a_rectangle_of_the_pixels() {
        let mut image = Bitmap::new(3, 3);
        for y in 0..3 {
            for x in 0..3 {
                let at = ((y * 3 + x) * 4) as usize;
                image.rgba[at] = (x + 10 * y) as u8;
            }
        }
        let part = image.crop(1, 1, 2, 2).unwrap();
        assert_eq!((part.width, part.height), (2, 2));
        assert_eq!(pixel(&part, 0, 0)[0], 11);
        assert_eq!(pixel(&part, 1, 1)[0], 22);
        assert!(image.crop(2, 2, 2, 2).is_err());
        assert!(image.crop(0, 0, u32::MAX, 1).is_err());
    }
}
