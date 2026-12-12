//! Pixel work behind the effects that have to come out the same on every
//! backend: how far each pixel is from a silhouette (an outline), a blur (a
//! soft shadow, a feathered mask), and a mask read at another size.

/// Every value is one pixel of a grid, row by row from the top.

use super::asset::Bitmap;

/// Far enough to be "no such pixel" without being infinite: infinity would
/// not survive the arithmetic of the distance transform.
const FAR: f64 = 1.0e15;

/// The alpha of every pixel of `bitmap`, 0 to 1.
pub fn alpha(bitmap: &Bitmap) -> Vec<f32> {
    bitmap.rgba.chunks_exact(4).map(|px| f32::from(px[3]) / 255.0).collect()
}

/// `bitmap` with its alpha replaced by `alpha`, each value cut to 0..1.
pub fn with_alpha(bitmap: &Bitmap, alpha: &[f32]) -> Bitmap {
    let mut out = bitmap.clone();
    for (px, a) in out.rgba.chunks_exact_mut(4).zip(alpha) {
        px[3] = (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    }
    out
}

/// One flat colour, as present in each pixel as `alpha` says there.
pub fn flat(width: usize, height: usize, color: [u8; 4], alpha: &[f32]) -> Bitmap {
    let mut bitmap = Bitmap::new(width as u32, height as u32);
    for (px, a) in bitmap.rgba.chunks_exact_mut(4).zip(alpha) {
        let strength = a.clamp(0.0, 1.0) * f32::from(color[3]);
        px[..3].copy_from_slice(&color[..3]);
        px[3] = (strength + 0.5) as u8;
    }
    bitmap
}

/// What a mask lets through at each of its pixels, 0 to 1: its alpha where
/// it has one, else how light it is. The rule of [`Bitmap::cut_out`].
///
/// [`Bitmap::cut_out`]: super::asset::Bitmap::cut_out
pub fn coverage(mask: &Bitmap) -> Vec<f32> {
    let by_alpha = mask.rgba.chunks_exact(4).any(|px| px[3] < 255);
    mask.rgba
        .chunks_exact(4)
        .map(|px| {
            if by_alpha {
                f32::from(px[3]) / 255.0
            } else {
                (f32::from(px[0]) * 299.0 + f32::from(px[1]) * 587.0 + f32::from(px[2]) * 114.0) / 255_000.0
            }
        })
        .collect()
}

/// `values` at (`u`, `v`), each 0 to 1 across the grid: the four pixels
/// around the point, weighed by how close each is.
pub fn sample(values: &[f32], width: usize, height: usize, u: f64, v: f64) -> f32 {
    if width == 0 || height == 0 || values.len() < width * height {
        return 0.0;
    }
    let at = |value: f64, size: usize| (value * size as f64 - 0.5).clamp(0.0, size as f64 - 1.0);
    let (x, y) = (at(u, width), at(v, height));
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = (x0 + 1, y0 + 1);
    let (fx, fy) = ((x - x0 as f64) as f32, (y - y0 as f64) as f32);
    let pixel = |px: usize, py: usize| values[py.min(height - 1) * width + px.min(width - 1)];
    let top = pixel(x0, y0) * (1.0 - fx) + pixel(x1, y0) * fx;
    let bottom = pixel(x0, y1) * (1.0 - fx) + pixel(x1, y1) * fx;
    top * (1.0 - fy) + bottom * fy
}

/// The same grid of values at another size.
pub fn resample(values: &[f32], width: usize, height: usize, to_width: usize, to_height: usize) -> Vec<f32> {
    (0..to_height)
        .flat_map(|y| (0..to_width).map(move |x| (x, y)))
        .map(|(x, y)| sample(values, width, height, (x as f64 + 0.5) / to_width as f64, (y as f64 + 0.5) / to_height as f64))
        .collect()
}

/// A grid of `values` with `pad` rows and columns of `fill` around it.
pub fn padded(values: &[f32], width: usize, height: usize, pad: usize, fill: f32) -> (Vec<f32>, usize, usize) {
    let (wide, tall) = (width + 2 * pad, height + 2 * pad);
    let mut out = vec![fill; wide * tall];
    for (y, row) in values.chunks_exact(width).enumerate() {
        out[(y + pad) * wide + pad..][..width].copy_from_slice(row);
    }
    (out, wide, tall)
}

/// For every pixel of a `width` × `height` grid, two distances in pixels,
/// measured between pixel centres: to the nearest pixel that is set, and to
/// the nearest that is not.
pub fn distances(set: &[bool], width: usize, height: usize) -> (Vec<f32>, Vec<f32>) {
    let unset: Vec<bool> = set.iter().map(|inside| !inside).collect();
    (to_nearest(set, width, height), to_nearest(&unset, width, height))
}

fn to_nearest(set: &[bool], width: usize, height: usize) -> Vec<f32> {
    let mut f = vec![FAR; width * height];
    for (at, inside) in set.iter().enumerate() {
        if *inside {
            f[at] = 0.0;
        }
    }
    let mut column = vec![0.0; height];
    for x in 0..width {
        for (y, value) in column.iter_mut().enumerate() {
            *value = f[y * width + x];
        }
        squared_distance_transform(&mut column);
        for (y, value) in column.iter().enumerate() {
            f[y * width + x] = *value;
        }
    }
    for row in f.chunks_exact_mut(width) {
        squared_distance_transform(row);
    }
    f.iter().map(|d| if *d >= FAR / 2.0 { f32::INFINITY } else { d.sqrt() as f32 }).collect()
}

/// Each value of `f` replaced by the least `f[i] + (i - x)²` over `i`: the
/// squared distance transform, in place (Felzenszwalb and Huttenlocher,
/// *Distance Transforms of Sampled Functions*, 2012).
fn squared_distance_transform(f: &mut [f64]) {
    let n = f.len();
    if n <= 1 {
        return;
    }
    let mut lower_envelope = vec![0usize; n];
    let mut boundary = vec![0.0; n + 1];
    let mut k = 0;
    boundary[0] = f64::NEG_INFINITY;
    boundary[1] = f64::INFINITY;
    for q in 1..n {
        let mut s;
        loop {
            let p = lower_envelope[k];
            s = ((f[q] + (q * q) as f64) - (f[p] + (p * p) as f64)) / (2 * (q - p)) as f64;
            if s <= boundary[k] {
                k -= 1;
            } else {
                break;
            }
        }
        k += 1;
        lower_envelope[k] = q;
        boundary[k] = s;
        boundary[k + 1] = f64::INFINITY;
    }
    k = 0;
    let mut out = vec![0.0; n];
    for q in 0..n {
        while boundary[k + 1] < q as f64 {
            k += 1;
        }
        let p = lower_envelope[k];
        // Signed: the parabola that rules a point may be centred past it.
        let from = q as f64 - p as f64;
        out[q] = from * from + f[p];
    }
    f.copy_from_slice(&out);
}

/// What an outline of `radius` pixels takes from each pixel of a padded
/// `alpha`: along the edge, outside the silhouette or inside it. The edge is
/// half a pixel out from the centres of its pixels, so a radius of 1 is the
/// whole of the next pixel. The part of a pixel the silhouette leaves free
/// is what an outer outline takes, so the two together cover the pixel; an
/// inner one takes what it holds. `rough` is how many pixels further the
/// band reaches where the noise takes it, between none and all of it, as an
/// edge cut by hand does; 0 is a clean offset.
pub fn outline(alpha: &[f32], width: usize, height: usize, radius: f32, rough: f32, inside: bool) -> Vec<f32> {
    let silhouette: Vec<bool> = alpha.iter().map(|a| *a >= 0.5).collect();
    let (to_inside, to_outside) = distances(&silhouette, width, height);
    let distance = if inside { &to_outside } else { &to_inside };
    distance
        .iter()
        .zip(silhouette.iter().zip(alpha))
        .enumerate()
        .map(|(at, (d, (whole, a)))| {
            let (radius, rough) = (radius.max(0.0), rough.max(0.0));
            let reach = radius + rough * (0.5 + wander(at % width, at / width, (radius + rough).max(1.0)) / 0.8);
            let band = (reach + 1.0 - d).clamp(0.0, 1.0);
            // What the pixel holds of the silhouette, or what it leaves free, as the outline is inside it or outside: never the other.
            let held = f32::from(u8::from(*whole)) * a;
            let free = f32::from(u8::from(!*whole)) * (1.0 - a);
            if inside {
                held * band
            } else {
                free * band
            }
        })
        .collect()
}

/// Smooth noise from -0.4 to 0.4 over a lattice whose cells are `cell`
/// pixels wide: the same at the same pixel every time.
fn wander(x: usize, y: usize, cell: f32) -> f32 {
    let hash = |ix: i64, iy: i64| {
        let mut h = (ix as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (iy as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
        h = (h ^ (h >> 33)).wrapping_mul(0xff51_afd7_ed55_8ccd);
        h = (h ^ (h >> 33)).wrapping_mul(0xc4ce_b9fe_1a85_ec53);
        h ^= h >> 33;
        (h >> 40) as f32 / 16_777_215.0
    };
    let (gx, gy) = (x as f32 / cell, y as f32 / cell);
    let (x0, y0) = (gx.floor() as i64, gy.floor() as i64);
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let (fx, fy) = (smooth(gx - x0 as f32), smooth(gy - y0 as f32));
    let top = hash(x0, y0) * (1.0 - fx) + hash(x0 + 1, y0) * fx;
    let bottom = hash(x0, y0 + 1) * (1.0 - fx) + hash(x0 + 1, y0 + 1) * fx;
    (top * (1.0 - fy) + bottom * fy - 0.5) * 0.8
}

/// The Gaussian of `sigma` pixels from its middle out, adding up to one: it
/// reaches where it has fallen to a thousandth of its height.
fn gaussian(sigma: f32) -> Vec<f32> {
    let radius = (sigma * 3.7).ceil().max(1.0) as usize;
    let kernel: Vec<f32> = (0..=radius).map(|out| (-(out as f32) * (out as f32) / (2.0 * sigma * sigma)).exp()).collect();
    let total = kernel[0] + 2.0 * kernel[1..].iter().sum::<f32>();
    kernel.iter().map(|weight| weight / total).collect()
}

/// One line of a grid under `kernel`: each sample the weighted mean of its
/// neighbourhood. Beyond an edge the edge's own value stands in.
fn gaussian_line(src: &[f32], out: &mut [f32], kernel: &[f32]) {
    for (x, out) in out.iter_mut().enumerate() {
        let mut sum = kernel[0] * src[x];
        for (out_by, weight) in kernel.iter().enumerate().skip(1) {
            sum += weight * src[x.saturating_sub(out_by)] + weight * src[(x + out_by).min(src.len() - 1)];
        }
        *out = sum;
    }
}

/// `values`, a `width` × `height` grid, blurred in place by a Gaussian whose
/// standard deviation is `sigma` pixels. Beyond an edge the edge's own value
/// stands in.
///
/// A Gaussian is smooth at the scale of its own sigma, so a wide one is taken
/// on a grid thinned to two samples a sigma — each the mean of its block —
/// and read back between the samples. What the thinning and the reading
/// smooth of their own is taken off the sigma, so the blur is the one asked
/// for whether the grid is thinned or not.
pub fn blur(values: &mut [f32], width: usize, height: usize, sigma: f32) {
    if sigma < 0.05 || width == 0 || height == 0 || values.len() < width * height {
        return;
    }
    let thin = (sigma / 2.0).floor().max(1.0) as usize;
    let (across, down) = (width.div_ceil(thin), height.div_ceil(thin));
    let mut small = vec![0.0_f32; across * down];
    if thin == 1 {
        small.copy_from_slice(values);
    } else {
        let mut seen = vec![0.0_f32; across * down];
        for y in 0..height {
            for x in 0..width {
                let at = (y / thin) * across + x / thin;
                small[at] += values[y * width + x];
                seen[at] += 1.0;
            }
        }
        for (value, seen) in small.iter_mut().zip(&seen) {
            *value /= seen.max(1.0);
        }
    }
    // What the thinning and the reading back smooth of their own is taken off the sigma.
    let exact = if thin == 1 { sigma } else { ((sigma * sigma - (thin * thin) as f32 / 4.0).max(1.0)).sqrt() / thin as f32 };
    let kernel = gaussian(exact);
    let (mut line, mut other) = (vec![0.0_f32; across.max(down)], vec![0.0_f32; across.max(down)]);
    for y in 0..down {
        gaussian_line(&small[y * across..][..across], &mut line[..across], &kernel);
        small[y * across..][..across].copy_from_slice(&line[..across]);
    }
    for x in 0..across {
        for (y, value) in line[..down].iter_mut().enumerate() {
            *value = small[y * across + x];
        }
        gaussian_line(&line[..down], &mut other[..down], &kernel);
        for (y, value) in other[..down].iter().enumerate() {
            small[y * across + x] = *value;
        }
    }
    if thin == 1 {
        values.copy_from_slice(&small);
        return;
    }
    // The thinned samples sit at the centres of their blocks; between them
    // the value is read by their share in the pixel, and beyond the last of
    // them its own value stands in.
    let half = 0.5 * (thin - 1) as f32;
    let (edge_x, edge_y) = ((across - 1) as f32, (down - 1) as f32);
    let sample = |x: usize, y: usize| small[y.min(down - 1) * across + x.min(across - 1)];
    for y in 0..height {
        let v = (y as f32 - half) / thin as f32;
        let (y0, part_y) = (v.floor().clamp(0.0, edge_y), (v - v.floor().clamp(0.0, edge_y)).clamp(0.0, 1.0));
        let y0 = y0 as usize;
        for x in 0..width {
            let u = (x as f32 - half) / thin as f32;
            let x0 = u.floor().clamp(0.0, edge_x);
            let part_x = (u - x0).clamp(0.0, 1.0);
            let x0 = x0 as usize;
            let top = sample(x0, y0) * (1.0 - part_x) + sample(x0 + 1, y0) * part_x;
            let bottom = sample(x0, y0 + 1) * (1.0 - part_x) + sample(x0 + 1, y0 + 1) * part_x;
            values[y * width + x] = top * (1.0 - part_y) + bottom * part_y;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(got: f32, want: f32) -> bool {
        (got - want).abs() < 0.02
    }

    #[test]
    fn the_distance_is_to_the_nearest_pixel_of_the_other_kind() {
        // One set pixel in the middle of a 5 × 5 grid.
        let mut set = vec![false; 25];
        set[12] = true;
        let (to_set, to_unset) = distances(&set, 5, 5);
        assert_eq!(to_set[12], 0.0);
        assert_eq!(to_set[11], 1.0);
        assert!(close(to_set[2], 2.0), "{:?}", &to_set[0..5]);
        assert!(close(to_set[0], 8.0_f32.sqrt()), "{}", to_set[0]);
        assert_eq!(to_unset[12], 1.0);
        assert_eq!(to_unset[0], 0.0);

        // Nothing set: every distance is out of reach.
        let (to_set, _) = distances(&vec![false; 9], 3, 3);
        assert!(to_set.iter().all(|d| d.is_infinite()));
    }

    #[test]
    fn an_outer_outline_takes_what_the_edge_leaves_free() {
        // A silhouette filling the left half of a 6 × 4 grid.
        let alpha: Vec<f32> = (0..24).map(|at| if at % 6 < 3 { 1.0 } else { 0.0 }).collect();
        let outer = outline(&alpha, 6, 4, 1.0, 0.0, false);
        // Inside the silhouette nothing is left for the outline; one pixel out it is whole; two out, nothing.
        assert_eq!((outer[0], outer[1], outer[2]), (0.0, 0.0, 0.0));
        assert_eq!((outer[3], outer[4], outer[5]), (1.0, 0.0, 0.0));
        // A half-covered pixel gives its other half to the outline.
        let mut soft = alpha.clone();
        soft[2] = 0.25;
        soft[3] = 0.75;
        let outer = outline(&soft, 6, 4, 1.0, 0.0, false);
        assert!(close(outer[2], 0.75) && close(outer[3], 0.0), "{outer:?}");
        let inner = outline(&soft, 6, 4, 1.0, 0.0, true);

        assert!(close(inner[3], 0.75) && close(inner[2], 0.0) && close(inner[0], 0.0), "{inner:?}");
        assert!(close(inner[4], 0.0), "an inner outline stays inside the silhouette");
    }

    #[test]
    fn a_blur_spreads_a_value_and_keeps_its_sum() {
        // One lit pixel in a 9 × 9 grid.
        let mut values = vec![0.0; 81];
        values[40] = 1.0;
        blur(&mut values, 9, 9, 1.0);
        assert!(values[40] > values[41] && values[41] > values[42] && values[42] > 0.0);
        let sum: f32 = values.iter().sum();
        assert!((sum - 1.0).abs() < 1e-3, "{sum}");
        assert!(values.iter().any(|v| *v > 0.0));

        // Nothing happens without a blur, and a flat grid stays flat.
        let mut flat = vec![0.4; 16];
        blur(&mut flat, 4, 4, 0.0);
        assert!(flat.iter().all(|v| *v == 0.4));
        blur(&mut flat, 4, 4, 3.0);
        assert!(flat.iter().all(|v| (v - 0.4).abs() < 1e-5));

        let mut corners = vec![0.0; 4];
        blur(&mut corners, 2, 2, 2.0);
        assert!(corners.iter().all(|v| (v - 0.0).abs() < 1e-6));
    }

    #[test]
    fn a_mask_is_read_by_its_alpha_or_by_its_lightness() {
        let mut mask = Bitmap::new(2, 1);
        // Grey pixels, opaque: read by lightness.
        mask.rgba = vec![255, 255, 255, 255, 0, 0, 0, 255].into();
        assert_eq!(coverage(&mask), [1.0, 0.0]);
        // White pixels with an alpha of their own: read by alpha.
        mask.rgba = vec![255, 255, 255, 128, 255, 255, 255, 0].into();
        assert_eq!(coverage(&mask), [128.0 / 255.0, 0.0]);

        let values = [0.0, 1.0];
        assert!(sample(&values, 2, 1, 0.25, 0.5) < 0.05);
        assert!(sample(&values, 2, 1, 0.75, 0.5) > 0.95);
        assert!(close(sample(&values, 2, 1, 0.5, 0.5), 0.5));
        assert_eq!(resample(&values, 2, 1, 4, 1).len(), 4);
    }

    #[test]
    fn a_flat_colour_follows_the_alpha_it_is_given() {
        let layer = flat(2, 1, [10, 20, 30, 255], &[0.0, 1.0]);
        assert_eq!(layer.rgba, [10, 20, 30, 0, 10, 20, 30, 255]);
        assert_eq!(flat(1, 1, [10, 20, 30, 128], &[1.0]).rgba[3], 128);
        let mut image = Bitmap::new(1, 1);
        image.rgba = vec![9, 9, 9, 255];
        assert_eq!(with_alpha(&image, &[0.5]).rgba, [9, 9, 9, 128]);
    }

    #[test]
    fn a_padded_grid_has_the_fill_around_it() {
        let (out, width, height) = padded(&[1.0, 2.0, 3.0, 4.0], 2, 2, 1, 9.0);
        assert_eq!((width, height), (4, 4));
        assert_eq!(out, [9.0, 9.0, 9.0, 9.0, 9.0, 1.0, 2.0, 9.0, 9.0, 3.0, 4.0, 9.0, 9.0, 9.0, 9.0, 9.0]);
    }
}
