//! File-to-file pixel comparison for the pixel-perfect port rule.
//!
//! Two equal-size PNGs (a reference render and the port's render) are
//! compared per pixel: a pixel differs when its max per-channel absolute
//! difference exceeds a tolerance (default 8, the port's convention). The
//! result is a side-by-side composite `reference | port | diff`, where the
//! diff panel paints every differing pixel red over a dimmed reference —
//! the same visualization the port's `tools/compare_shots.py` produces, so
//! an agent (or a human) sees exactly where the port diverges. Overall and
//! per-region differing-pixel shares are reported for the loop's gate.
//!
//! [`compare_screenshots`] can skip the composite, save a screen-sized
//! thermal map, and report exact counts and bounds. It works offline.

use std::io::BufWriter;
use std::path::Path;

/// A named rectangle to report a differing-pixel share for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    /// Label printed with the share.
    pub name: String,
    /// Left edge, pixels.
    pub x: u32,
    /// Top edge, pixels.
    pub y: u32,
    /// Width, pixels.
    pub w: u32,
    /// Height, pixels.
    pub h: u32,
}

impl Region {
    /// Parse `name:x,y,w,h`.
    pub fn parse(spec: &str) -> Result<Self, CompareError> {
        let (name, box_) = spec.split_once(':').ok_or_else(|| CompareError::BadRegion(spec.to_string()))?;
        let nums: Vec<&str> = box_.split(',').collect();
        if name.is_empty() || nums.len() != 4 {
            return Err(CompareError::BadRegion(spec.to_string()));
        }
        let mut it = nums.iter().map(|n| n.trim().parse::<u32>().map_err(|_| CompareError::BadRegion(spec.to_string())));
        let (x, y, w, h) = (it.next().unwrap()?, it.next().unwrap()?, it.next().unwrap()?, it.next().unwrap()?);
        Ok(Region { name: name.to_string(), x, y, w, h })
    }
}

/// How the diff panel visualises differing pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MapMode {
    /// Differing pixels flat red over a dimmed reference (the port convention).
    #[default]
    Red,
    /// Heat colour-map by difference magnitude (jet: blue→cyan→green→yellow→red),
    /// so an agent sees not just WHERE but HOW BIG each divergence is.
    Thermal,
    /// Pure grayscale magnitude map (0=black, 255=white), reference dropped.
    Abs,
}

/// Options for [`compare_pngs`].
#[derive(Debug, Clone)]
pub struct CompareOptions {
    /// A pixel differs when its max per-channel absolute difference (0-255)
    /// exceeds this. The port's convention is 8.
    pub tol: u8,
    /// Regions to report separately (whole-image share is always reported).
    pub regions: Vec<Region>,
    /// Diff-panel visualisation mode.
    pub map: MapMode,
}

impl Default for CompareOptions {
    fn default() -> Self {
        Self { tol: 8, regions: Vec::new(), map: MapMode::Red }
    }
}

/// Jet-like heat colour for a normalised magnitude `t` in 0..=1.
fn heat(t: f64) -> (u8, u8, u8) {
    let c = |v: f64| (v.clamp(0.0, 1.0) * 255.0) as u8;
    (c(1.5 - (4.0 * t - 3.0).abs()), c(1.5 - (4.0 * t - 2.0).abs()), c(1.5 - (4.0 * t - 1.0).abs()))
}

/// The differing-pixel shares of one comparison.
#[derive(Debug, Clone, PartialEq)]
pub struct CompareReport {
    /// Image width, pixels (both inputs must match).
    pub width: u32,
    /// Image height, pixels.
    pub height: u32,
    /// The tolerance used.
    pub tol: u8,
    /// Whole-image differing-pixel share, 0.0..=1.0.
    pub all: f64,
    /// Per-region shares, in the order the regions were given.
    pub regions: Vec<(String, f64)>,
    /// Per-region `(name, max magnitude, mean magnitude)` over ALL pixels of the
    /// region (not only differing ones): machine-readable "how big is the bug here".
    pub region_stats: Vec<(String, u8, f64)>,
}

/// Measurements in one image or region. Magnitudes use the largest absolute
/// RGB channel difference. Alpha is ignored.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PixelStats {
    /// Number of sampled pixels.
    pub pixels: u64,
    /// Pixels strictly above the configured tolerance.
    pub changed: u64,
    /// Maximum magnitude across all sampled pixels, including tolerated ones.
    pub max: u8,
    /// Mean magnitude across all sampled pixels.
    pub mean: f64,
    /// Smallest rectangle containing all changes, as (x, y, width, height)
    /// in image coordinates. None when no pixels exceed tolerance.
    pub bbox: Option<(u32, u32, u32, u32)>,
}

impl PixelStats {
    /// Share of sampled pixels above tolerance.
    pub fn fraction(&self) -> f64 {
        self.changed as f64 / self.pixels.max(1) as f64
    }
}

/// Detailed screenshot comparison returned by [`compare_screenshots`].
#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    /// Input image width in pixels.
    pub width: u32,
    /// Input image height in pixels.
    pub height: u32,
    /// Whole-image statistics.
    pub overall: PixelStats,
    /// Per-region measurements in request order.
    pub regions: Vec<(String, PixelStats)>,
}

/// Failure modes of [`compare_pngs`].
#[derive(Debug)]
pub enum CompareError {
    /// Reading or writing a file failed.
    Io(std::io::Error),
    /// A PNG could not be decoded or encoded.
    Png(String),
    /// The two images have different sizes.
    SizeMismatch {
        /// Reference size `(w, h)`.
        reference: (u32, u32),
        /// Port size `(w, h)`.
        port: (u32, u32),
    },
    /// A region spec is not `name:x,y,w,h` or lies outside the image.
    BadRegion(String),
}

impl std::fmt::Display for CompareError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CompareError::Io(e) => write!(f, "I/O error: {e}"),
            CompareError::Png(e) => write!(f, "PNG error: {e}"),
            CompareError::SizeMismatch { reference, port } => {
                write!(f, "size differs: reference {}x{}, port {}x{}", reference.0, reference.1, port.0, port.1)
            }
            CompareError::BadRegion(s) => write!(f, "bad region '{s}' (want name:x,y,w,h inside the image)"),
        }
    }
}

impl std::error::Error for CompareError {}

impl From<std::io::Error> for CompareError {
    fn from(e: std::io::Error) -> Self {
        CompareError::Io(e)
    }
}

/// Decode a PNG to 8-bit RGB (alpha dropped), expanding palette/grayscale
/// inputs so any screenshot format compares the same way.
fn load_rgb(path: &Path) -> Result<(u32, u32, Vec<u8>), CompareError> {
    decode_rgb(std::io::BufReader::new(std::fs::File::open(path)?))
}

fn decode_rgb(input: impl std::io::Read) -> Result<(u32, u32, Vec<u8>), CompareError> {
    let mut decoder = png::Decoder::new(input);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| CompareError::Png(e.to_string()))?;
    if reader.info().animation_control.is_some() {
        return Err(CompareError::Png("expected a single screenshot, got an animated PNG".into()));
    }
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut buf).map_err(|e| CompareError::Png(e.to_string()))?;
    buf.truncate(frame.buffer_size());
    // The header can still say Indexed, even after palette expansion.
    let rgb = match frame.color_type {
        png::ColorType::Rgb => buf,
        png::ColorType::Rgba => buf.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect(),
        png::ColorType::Grayscale | png::ColorType::GrayscaleAlpha => {
            buf.chunks_exact(frame.color_type.samples()).flat_map(|p| [p[0]; 3]).collect()
        }
        other => return Err(CompareError::Png(format!("unsupported color type after EXPAND: {other:?}"))),
    };
    Ok((frame.width, frame.height, rgb))
}

/// Encode 8-bit RGB as a PNG.
fn write_rgb(path: &Path, w: u32, h: u32, rgb: &[u8]) -> Result<(), CompareError> {
    let file = std::fs::File::create(path)?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), w, h);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| CompareError::Png(e.to_string()))?;
    writer.write_image_data(rgb).map_err(|e| CompareError::Png(e.to_string()))?;
    writer.finish().map_err(|e| CompareError::Png(e.to_string()))
}

/// Max per-channel absolute difference of two RGB pixels.
fn pixel_diff(a: &[u8], b: &[u8]) -> u8 {
    a.iter().zip(b.iter()).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0)
}

fn rgb_deltas<'a>(a: &'a [u8], b: &'a [u8]) -> impl Iterator<Item = u8> + 'a {
    a.as_chunks::<3>().0.iter().zip(b.as_chunks::<3>().0).map(|(x, y)| pixel_diff(x, y))
}

/// Differing-pixel share of two equal-length RGB buffers at `tol`.
pub fn diff_fraction(a: &[u8], b: &[u8], tol: u8) -> f64 {
    debug_assert_eq!(a.len(), b.len());
    let total = a.len() / 3;
    if total == 0 {
        return 0.0;
    }
    let differing = rgb_deltas(a, b).filter(|d| *d > tol).count();
    differing as f64 / total as f64
}

/// Write the three-panel composite and return the original share-based report.
/// For optional output files, counts and bounding boxes use [`compare_screenshots`].
pub fn compare_pngs(ref_path: &Path, port_path: &Path, out_path: &Path, opts: &CompareOptions) -> Result<CompareReport, CompareError> {
    let report = compare_screenshots(ref_path, port_path, Some(out_path), None, opts)?;
    Ok(CompareReport {
        width: report.width,
        height: report.height,
        tol: opts.tol,
        all: report.overall.fraction(),
        regions: report.regions.iter().map(|(name, stats)| (name.clone(), stats.fraction())).collect(),
        region_stats: report.regions.into_iter().map(|(name, stats)| (name, stats.max, stats.mean)).collect(),
    })
}

fn measure(magnitudes: &[u8], stride: usize, region: &Region, tol: u8) -> PixelStats {
    let pixels = u64::from(region.w) * u64::from(region.h);
    let mut changed = 0u64;
    let mut max = 0u8;
    let mut sum = 0u64;
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    for y in region.y..region.y + region.h {
        let start = y as usize * stride + region.x as usize;
        for (i, &delta) in magnitudes[start..start + region.w as usize].iter().enumerate() {
            sum += u64::from(delta);
            max = max.max(delta);
            if delta > tol {
                changed += 1;
                let x = region.x + i as u32;
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    let bbox = (changed > 0).then(|| (x0, y0, x1 - x0 + 1, y1 - y0 + 1));
    PixelStats { pixels, changed, max, mean: sum as f64 / pixels as f64, bbox }
}

fn thermal(delta: u8) -> [u8; 3] {
    let (r, g, b) = heat(f64::from(delta) / 255.0);
    [r, g, b]
}

// Never truncate a screenshot when the same path was given as an output.
fn validate_paths(reference: &Path, port: &Path, composite: Option<&Path>, heatmap: Option<&Path>) -> Result<(), CompareError> {
    let mut paths = Vec::new();
    for (i, path) in [Some(reference), Some(port), composite, heatmap].into_iter().enumerate() {
        let Some(path) = path else { continue };
        let path = path.canonicalize().or_else(|_| std::path::absolute(path))?;
        if i >= 2 && paths.contains(&path) {
            let msg = format!("output path also used for another file: {}", path.display());
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, msg).into());
        }
        paths.push(path);
    }
    Ok(())
}

fn write_composite(
    path: &Path, w: u32, h: u32, reference: &[u8], port: &[u8], magnitudes: &[u8], opts: &CompareOptions,
) -> Result<(), CompareError> {
    // Eight-pixel gutters separate reference, port and diff.
    let too_large = || CompareError::Png("composite dimensions overflow".into());
    let width = w.checked_mul(3).and_then(|n| n.checked_add(16)).ok_or_else(too_large)?;
    let stride = (width as usize).checked_mul(3).ok_or_else(too_large)?;
    let row_len = w as usize * 3;
    let mut composite = vec![40u8; stride.checked_mul(h as usize).ok_or_else(too_large)?];
    for (y, row) in composite.chunks_exact_mut(stride).enumerate() {
        let input = y * row_len..(y + 1) * row_len;
        let left = &reference[input.clone()];
        row[..row_len].copy_from_slice(left);
        row[row_len + 24..row_len * 2 + 24].copy_from_slice(&port[input]);
        let diff = &mut row[stride - row_len..];
        for (x, pixel) in diff.chunks_exact_mut(3).enumerate() {
            let delta = magnitudes[y * w as usize + x];
            let color = match opts.map {
                MapMode::Abs => [delta; 3],
                _ if delta <= opts.tol => std::array::from_fn(|i| (f64::from(left[x * 3 + i]) * 0.4) as u8),
                MapMode::Red => [255, 40, 40],
                MapMode::Thermal => thermal(delta),
            };
            pixel.copy_from_slice(&color);
        }
    }
    write_rgb(path, width, h, &composite)
}

fn validate_region(r: &Region, w: u32, h: u32) -> Result<(), CompareError> {
    if r.w == 0 || r.h == 0 || r.w > w || r.h > h || r.x > w - r.w || r.y > h - r.h {
        return Err(CompareError::BadRegion(format!("{}:{},{},{},{}", r.name, r.x, r.y, r.w, r.h)));
    }
    Ok(())
}

/// Compare the held and released screenshots to the unhovered frame, in that
/// order. Bounding boxes are in image pixels. An optional output PNG contains
/// only the three adjacent crops, in chronological order.
pub fn compare_hover(
    frames: [&[u8]; 3], region: &Region, tol: u8, out: Option<&Path>,
) -> Result<[PixelStats; 2], CompareError> {
    let (w, h, reference) = decode_rgb(frames[0])?;
    validate_region(region, w, h)?;
    let mut strip = Vec::new();
    let stride = region.w as usize * 3;
    let rows = |y: u32| {
        let start = ((region.y + y) as usize * w as usize + region.x as usize) * 3;
        start..start + stride
    };
    let strip_width = region.w.checked_mul(3).ok_or_else(|| CompareError::Png("hover strip too wide".into()))?;
    if out.is_some() {
        let len = (region.h as usize * stride).checked_mul(3).ok_or_else(|| CompareError::Png("hover strip too large".into()))?;
        strip.resize(len, 0);
    }
    let mut compare = |png, column: usize| {
        let (pw, ph, rgb) = decode_rgb(png)?;
        if (pw, ph) != (w, h) {
            return Err(CompareError::SizeMismatch { reference: (w, h), port: (pw, ph) });
        }
        let mut deltas = Vec::with_capacity(region.w as usize * region.h as usize);
        for y in 0..region.h {
            let a = &reference[rows(y)];
            let b = &rgb[rows(y)];
            deltas.extend(rgb_deltas(a, b));
            if out.is_some() {
                let start = y as usize * 3 * stride;
                let dest = start + column * stride;
                if column == 1 {
                    strip[start..start + stride].copy_from_slice(a);
                }
                strip[dest..dest + stride].copy_from_slice(b);
            }
        }
        let local = Region { x: 0, y: 0, ..region.clone() };
        let mut stats = measure(&deltas, region.w as usize, &local, tol);
        stats.bbox = stats.bbox.map(|(x, y, w, h)| (region.x + x, region.y + y, w, h));
        Ok(stats)
    };
    let stats = [compare(frames[1], 1)?, compare(frames[2], 2)?];
    if let Some(path) = out {
        write_rgb(path, strip_width, region.h, &strip)?;
    }
    Ok(stats)
}

/// Compare two same-size PNG screenshots without connecting to an application.
/// Leave both output paths empty for statistics only. `composite` selects the
/// three-panel PNG with the requested [`MapMode`]. `heatmap` selects a separate
/// input-sized thermal PNG with unchanged pixels in black. All region bounds
/// are checked before either output is opened.
pub fn compare_screenshots(
    ref_path: &Path, port_path: &Path, composite: Option<&Path>, heatmap: Option<&Path>, opts: &CompareOptions,
) -> Result<Comparison, CompareError> {
    let (w, h, reference) = load_rgb(ref_path)?;
    let (pw, ph, port) = load_rgb(port_path)?;
    if (w, h) != (pw, ph) {
        return Err(CompareError::SizeMismatch { reference: (w, h), port: (pw, ph) });
    }
    if composite.is_some() || heatmap.is_some() {
        validate_paths(ref_path, port_path, composite, heatmap)?;
    }
    for r in &opts.regions {
        validate_region(r, w, h)?;
    }
    let magnitudes: Vec<u8> = rgb_deltas(&reference, &port).collect();
    let stats = |region: &Region| measure(&magnitudes, w as usize, region, opts.tol);
    let overall = stats(&Region { name: String::new(), x: 0, y: 0, w, h });
    let regions = opts.regions.iter().map(|r| (r.name.clone(), stats(r))).collect();
    if let Some(path) = composite {
        write_composite(path, w, h, &reference, &port, &magnitudes, opts)?;
    }
    if let Some(path) = heatmap {
        let rgb: Vec<u8> = magnitudes.iter().flat_map(|&d| if d > opts.tol { thermal(d) } else { [0; 3] }).collect();
        write_rgb(path, w, h, &rgb)?;
    }
    Ok(Comparison { width: w, height: h, overall, regions })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_solid(path: &Path, w: u32, h: u32, rgb: [u8; 3]) {
        let buf: Vec<u8> = (0..w * h).flat_map(|_| rgb).collect();
        write_rgb(path, w, h, &buf).unwrap();
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("uzor-compare-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn identical_images_have_no_diff() {
        let d = scratch("identical");
        let (a, b, out) = (d.join("a.png"), d.join("b.png"), d.join("out.png"));
        write_solid(&a, 16, 16, [10, 20, 30]);
        write_solid(&b, 16, 16, [10, 20, 30]);
        let r = compare_pngs(&a, &b, &out, &CompareOptions::default()).unwrap();
        assert_eq!(r.all, 0.0);
        assert!(out.exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_changed_block_reports_its_share_and_region() {
        let d = scratch("block");
        let (a, b, out) = (d.join("a.png"), d.join("b.png"), d.join("out.png"));
        write_solid(&a, 10, 10, [0, 0, 0]);
        // Top-left 5x5 white => 25 of 100 pixels differ.
        let mut buf = vec![0u8; 10 * 10 * 3];
        for y in 0..5 {
            for x in 0..5 {
                let i = (y * 10 + x) * 3;
                buf[i..i + 3].copy_from_slice(&[255, 255, 255]);
            }
        }
        write_rgb(&b, 10, 10, &buf).unwrap();
        let opts = CompareOptions { tol: 8, regions: vec![Region::parse("corner:0,0,5,5").unwrap(), Region::parse("rest:5,0,5,10").unwrap()], map: MapMode::Red };
        let r = compare_pngs(&a, &b, &out, &opts).unwrap();
        assert!((r.all - 0.25).abs() < 1e-9, "all={}", r.all);
        assert!((r.regions[0].1 - 1.0).abs() < 1e-9);
        assert_eq!(r.regions[1].1, 0.0);
        // Composite is 3 panels + 2 gutters wide.
        let (cw, ch, _) = load_rgb(&out).unwrap();
        assert_eq!((cw, ch), (10 * 3 + 16, 10));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn tolerance_ignores_small_changes() {
        let d = scratch("tol");
        let (a, b, out) = (d.join("a.png"), d.join("b.png"), d.join("out.png"));
        write_solid(&a, 4, 4, [100, 100, 100]);
        write_solid(&b, 4, 4, [105, 100, 100]);
        let r = compare_pngs(&a, &b, &out, &CompareOptions { tol: 8, regions: vec![], map: MapMode::Red }).unwrap();
        assert_eq!(r.all, 0.0);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn size_mismatch_is_an_error() {
        let d = scratch("size");
        let (a, b, out) = (d.join("a.png"), d.join("b.png"), d.join("out.png"));
        write_solid(&a, 4, 4, [0, 0, 0]);
        write_solid(&b, 8, 4, [0, 0, 0]);
        assert!(matches!(compare_pngs(&a, &b, &out, &CompareOptions::default()), Err(CompareError::SizeMismatch { .. })));
        assert!(!out.exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn heatmap_and_stats_use_screen_coordinates_and_strict_tolerance() {
        let d = scratch("thermal");
        let (a, b, map) = (d.join("a.png"), d.join("b.png"), d.join("map.png"));
        write_solid(&a, 4, 3, [0; 3]);
        let mut pixels = [0; 4 * 3 * 3];
        pixels[0] = 8;
        pixels[5 * 3 + 1] = 9;
        pixels[11 * 3 + 2] = 255;
        write_rgb(&b, 4, 3, &pixels).unwrap();
        let opts = CompareOptions {
            regions: vec![Region::parse("right:2,1,2,2").unwrap(), Region::parse("top:0,0,4,1").unwrap()],
            ..Default::default()
        };
        let r = compare_screenshots(&a, &b, None, Some(&map), &opts).unwrap();
        assert_eq!(r.overall, PixelStats { pixels: 12, changed: 2, max: 255, mean: 272.0 / 12.0, bbox: Some((1, 1, 3, 2)) });
        assert_eq!(r.regions[0].1.bbox, Some((3, 2, 1, 1)));
        assert_eq!(r.regions[0].1.fraction(), 0.25);
        assert_eq!(r.regions[1].1, PixelStats { pixels: 4, changed: 0, max: 8, mean: 2.0, bbox: None });
        let (w, h, heat) = load_rgb(&map).unwrap();
        assert_eq!((w, h), (4, 3));
        assert_eq!(&heat[..3], &[0; 3]);
        assert_eq!(&heat[15..18], &thermal(9));
        assert_eq!(&heat[33..], &thermal(255));
        assert_eq!(r, compare_screenshots(&a, &b, None, None, &opts).unwrap());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn rejects_bad_regions_and_overwriting_inputs_before_rendering() {
        let d = scratch("invalid");
        let (a, out) = (d.join("a.png"), d.join("out.png"));
        write_solid(&a, 2, 2, [1; 3]);
        let opts = CompareOptions::default();
        assert!(compare_screenshots(&a, &a, Some(&out), Some(&a), &opts).is_err());
        assert!(compare_screenshots(&a, &a, Some(&out), Some(&out), &opts).is_err());
        for region in ["empty:0,0,0,1", "outside:1,1,2,2", "overflow:4294967295,0,1,1"] {
            let opts = CompareOptions { regions: vec![Region::parse(region).unwrap()], ..Default::default() };
            assert!(matches!(compare_screenshots(&a, &a, None, Some(&out), &opts), Err(CompareError::BadRegion(_))));
        }
        assert!(!out.exists());
        assert_eq!(load_rgb(&a).unwrap().2, vec![1; 12]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn expands_palette_and_normalizes_grayscale_and_rgba() {
        let d = scratch("colors");
        let path = d.join("color.png");
        for (color, depth, bytes) in [
            (png::ColorType::Indexed, png::BitDepth::Eight, vec![0]),
            (png::ColorType::GrayscaleAlpha, png::BitDepth::Eight, vec![33, 99]),
            (png::ColorType::Grayscale, png::BitDepth::Sixteen, vec![33, 8]),
            (png::ColorType::Rgba, png::BitDepth::Eight, vec![33, 33, 33, 0]),
        ] {
            let mut encoder = png::Encoder::new(std::fs::File::create(&path).unwrap(), 1, 1);
            encoder.set_color(color);
            encoder.set_depth(depth);
            if color == png::ColorType::Indexed {
                encoder.set_palette(vec![33; 3]);
            }
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&bytes).unwrap();
            writer.finish().unwrap();
            assert_eq!(load_rgb(&path).unwrap().2, vec![33; 3]);
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn region_parse_rejects_junk() {
        assert!(Region::parse("nope").is_err());
        assert!(Region::parse("x:1,2,3").is_err());
        assert!(Region::parse(":1,2,3,4").is_err());
        assert_eq!(Region::parse("ok:1,2,3,4").unwrap(), Region { name: "ok".into(), x: 1, y: 2, w: 3, h: 4 });
    }
}
