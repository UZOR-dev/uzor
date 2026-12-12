//! What a reference picture holds for a layout: its colours, where it is
//! busy and where it is quiet, where the eye is drawn, and where the light
//! comes from. It is read from the pixels by measures that are plain: a
//! palette is a handful of means, a focal point is a patch of contrast that
//! stands out of its surroundings, the light is the slope of the picture's
//! brightness.

use std::collections::BTreeMap;
use std::fmt;

use super::asset::Bitmap;
use super::raster;

/// How many cells a picture is read as on its longest side.
const READ: usize = 96;
/// The zones a picture is cut into, each way.
const ZONES: usize = 3;
/// How many colours a palette holds at most.
const PALETTE: usize = 6;
/// How many cells of the picture's border are not looked at for what draws
/// the eye: as far as the wide blur reaches, near four of its sigmas.
/// Beyond an edge the blur stands the edge's own value in, so a picture
/// that slopes to its edge would stand out there for that alone.
const EDGE: usize = 15;
/// What a patch of contrast has to stand out from its surroundings by, in
/// lightness, to draw the eye at all: below it is the rounding of the
/// blurs, which is all a picture of one colour has.
const LEAST_STANDING_OUT: f64 = 0.002;

/// One ninth of a picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    /// The mean colour of the zone.
    pub color: [u8; 3],
    /// 0 to 1: how much changes from pixel to pixel. Quiet is near 0.
    pub busy: f64,
}

/// What a picture holds for a layout.
#[derive(Clone, Debug, PartialEq)]
pub struct Analysis {
    /// Up to six colours, the one that covers most first: the colour and
    /// the share of the picture it takes.
    pub palette: Vec<([u8; 3], f64)>,
    /// A 3 × 3 grid of the picture, row by row from the top left.
    pub zones: Vec<Zone>,
    /// Where the eye is drawn, as (`x`, `y`) from 0 to 1 from the top left
    /// corner: the strongest first. Empty for a picture with nothing to see.
    pub focal: Vec<(f64, f64)>,
    /// The direction in which the picture grows brighter, as a unit vector
    /// in the picture's own coordinates, `y` down. `(0, 0)` when it is lit
    /// flat.
    pub light: (f64, f64),
    /// The mean lightness of the picture from 0 to 1, and how far from it
    /// its pixels lie on average.
    pub tone: (f64, f64),
    /// The share of the picture that is transparent.
    pub transparent: f64,
}

impl Analysis {
    /// The zone where the least changes: where a title or a column of text
    /// can stand.
    pub fn quietest(&self) -> Option<usize> {
        let mut quiet: Option<usize> = None;
        for (index, zone) in self.zones.iter().enumerate() {
            if quiet.map_or(true, |best| zone.busy < self.zones[best].busy) {
                quiet = Some(index);
            }
        }
        quiet
    }

    /// Where a zone lies in the picture, as (`x`, `y`, `width`, `height`)
    /// from 0 to 1.
    pub fn place_of(&self, zone: usize) -> (f64, f64, f64, f64) {
        let side = 1.0 / ZONES as f64;
        ((zone % ZONES) as f64 * side, (zone / ZONES) as f64 * side, side, side)
    }
}

fn luma(cell: [f64; 4]) -> f64 {
    0.2126 * cell[0] + 0.7152 * cell[1] + 0.0722 * cell[2]
}

/// How far two colours are apart, from 0 to 1.
fn apart(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt() / 3.0_f64.sqrt()
}

/// The picture as a grid of cells, at most [`READ`] on its longest side:
/// each one the mean of its pixels, its colour weighed by alpha. What is
/// missing is transparent.
fn read(bitmap: &Bitmap) -> (Vec<[f64; 4]>, usize, usize) {
    let (width, height) = (bitmap.width.max(1) as usize, bitmap.height.max(1) as usize);
    // Read smaller, never larger: a picture of few pixels is read as it is, and no cell is left empty.
    let fit = |side: usize| ((side as f64 * READ as f64 / width.max(height) as f64).round() as usize).clamp(1, side);
    let (across, down) = (fit(width), fit(height));
    let mut cells = vec![[0.0_f64; 4]; across * down];
    let mut seen = vec![0.0_f64; across * down];
    for (at, px) in bitmap.rgba.chunks_exact(4).enumerate() {
        let (x, y) = (at % width, at / width);
        let cell = &mut cells[(y * down / height) * across + (x * across / width).min(across - 1)];
        let seen = &mut seen[(y * down / height) * across + (x * across / width).min(across - 1)];
        let alpha = f64::from(px[3]) / 255.0;
        for channel in 0..3 {
            cell[channel] += f64::from(px[channel]) / 255.0 * alpha;
        }
        cell[3] += alpha;
        *seen += 1.0;
    }
    for (cell, seen) in cells.iter_mut().zip(&seen) {
        if *seen > 0.0 && cell[3] > 0.0 {
            for channel in 0..3 {
                cell[channel] /= cell[3];
            }
            cell[3] /= seen;
        } else {
            *cell = [0.0; 4];
        }
    }
    (cells, across, down)
}

/// A colour that is less than this share of the picture is no colour of the
/// picture's: a line, an edge, a speck.
const LEAST_SHARE: f64 = 0.02;
/// How far apart two colours have to be to be two colours: what 32 levels
/// of grey are, of 255.
const APART: f64 = 0.125;

/// The seed nearest `color`.
fn nearest(seeds: &[[f64; 3]], color: &[f64; 3]) -> usize {
    seeds.iter().enumerate().min_by(|(_, a), (_, b)| apart(**a, *color).total_cmp(&apart(**b, *color))).map_or(0, |(index, _)| index)
}

/// The colours of the picture and the share of each: the fullest bins of a
/// coarse histogram, apart from each other, each taken up by the cells
/// nearest it until they stop moving. A colour too small a part of the
/// picture to be one is left out with its cells.
fn palette(cells: &[[f64; 4]]) -> Vec<([u8; 3], f64)> {
    let mut shown: Vec<[f64; 3]> = cells.iter().filter(|cell| cell[3] >= 0.5).map(|cell| [cell[0], cell[1], cell[2]]).collect();
    if shown.is_empty() {
        return Vec::new();
    }
    let mut bins: BTreeMap<u16, (usize, [f64; 3])> = BTreeMap::new();
    for color in &shown {
        let key = ((color[0] * 15.0) as u16) << 8 | ((color[1] * 15.0) as u16) << 4 | ((color[2] * 15.0) as u16);
        let bin = bins.entry(key).or_insert((0, [0.0; 3]));
        bin.0 += 1;
        for channel in 0..3 {
            bin.1[channel] += color[channel];
        }
    }
    // The fullest bins first.
    let mut fullest: Vec<(usize, [f64; 3])> = bins
        .into_values()
        .map(|(count, sum)| (count, [sum[0] / count as f64, sum[1] / count as f64, sum[2] / count as f64]))
        .collect();
    fullest.sort_by(|a, b| b.0.cmp(&a.0));
    // Seeds apart from each other, the fullest first.
    let mut seeds: Vec<[f64; 3]> = Vec::new();
    for (_, color) in &fullest {
        if seeds.len() == PALETTE {
            break;
        }
        if seeds.iter().all(|seed| apart(*seed, *color) >= APART) {
            seeds.push(*color);
        }
    }
    loop {
        // Each cell to the seed nearest it, and each seed to the mean of its cells, until they stop moving.
        for _ in 0..8 {
            let mut sums = vec![[0.0_f64; 4]; seeds.len()];
            for color in &shown {
                let nearest = nearest(&seeds, color);
                for channel in 0..3 {
                    sums[nearest][channel] += color[channel];
                }
                sums[nearest][3] += 1.0;
            }
            let next: Vec<[f64; 3]> = sums.iter().map(|sum| [sum[0] / sum[3].max(1.0), sum[1] / sum[3].max(1.0), sum[2] / sum[3].max(1.0)]).collect();
            let still = next.iter().zip(&seeds).all(|(now, was)| apart(*now, *was) < 1e-9);
            seeds = next;
            if still {
                break;
            }
        }
        let mut counts = vec![0_usize; seeds.len()];
        for color in &shown {
            counts[nearest(&seeds, color)] += 1;
        }
        // A colour too small a part of the picture to be one goes, and its cells with it.
        let small = counts.iter().position(|count| seeds.len() > 1 && (*count as f64) < LEAST_SHARE * shown.len() as f64);
        let Some(small) = small else {
            // Each colour's share is of the cells that belong to a colour of the picture.
            let mut out: Vec<([u8; 3], f64)> = seeds.iter().map(|seed| (bytes(*seed), 0.0)).collect();
            for ((_, share), count) in out.iter_mut().zip(&counts) {
                *share = *count as f64 / shown.len().max(1) as f64;
            }
            out.sort_by(|a, b| b.1.total_cmp(&a.1));
            return out;
        };
        shown.retain(|color| nearest(&seeds, color) != small);
        seeds.remove(small);
    }
}

fn bytes(color: [f64; 3]) -> [u8; 3] {
    [(color[0] * 255.0).round() as u8, (color[1] * 255.0).round() as u8, (color[2] * 255.0).round() as u8]
}

/// The zones of the picture: the mean colour of each, and how much changes in it.
fn zones(cells: &[[f64; 4]], across: usize, down: usize) -> Vec<Zone> {
    let mut out = Vec::with_capacity(ZONES * ZONES);
    for row in 0..ZONES {
        for column in 0..ZONES {
            let (from_y, to_y) = (row * down / ZONES, (row + 1) * down / ZONES);
            let (from_x, to_x) = (column * across / ZONES, (column + 1) * across / ZONES);
            let (mut color, mut weight, mut change, mut pairs) = ([0.0_f64; 3], 0.0, 0.0, 0_usize);
            for y in from_y..to_y {
                for x in from_x..to_x {
                    let cell = cells[y * across + x];
                    if cell[3] < 0.5 {
                        continue;
                    }
                    for channel in 0..3 {
                        color[channel] += cell[channel] * cell[3];
                    }
                    weight += cell[3];
                    // What changes from this pixel to the next one, across and down, inside the zone.
                    for (nx, ny) in [(x + 1, y), (x, y + 1)] {
                        if nx < to_x && ny < to_y {
                            let next = cells[ny * across + nx];
                            if next[3] >= 0.5 {
                                change += (luma(cell) - luma(next)).abs();
                                pairs += 1;
                            }
                        }
                    }
                }
            }
            out.push(Zone {
                color: if weight > 0.0 { bytes([color[0] / weight, color[1] / weight, color[2] / weight]) } else { [255; 3] },
                busy: if pairs == 0 { 0.0 } else { (change / pairs as f64 * 4.0).clamp(0.0, 1.0) },
            });
        }
    }
    out
}

/// Where contrast stands out of its surroundings, and nearer the middle
/// rather than at the edge: what draws the eye.
fn focal(cells: &[[f64; 4]], across: usize, down: usize) -> Vec<(f64, f64)> {
    let flat: Vec<f32> = cells.iter().map(|cell| if cell[3] >= 0.5 { luma(*cell) as f32 } else { 1.0 }).collect();
    // What a small blur keeps and a wide one loses is a patch of contrast.
    let mut narrow = flat.clone();
    raster::blur(&mut narrow, across, down, 1.0);
    let mut wide = flat.clone();
    raster::blur(&mut wide, across, down, 4.0);
    let mut salience = vec![0.0_f64; cells.len()];
    let mut top = 0.0_f64;
    for y in 0..down {
        for x in 0..across {
            let at = y * across + x;
            let (u, v) = ((x as f64 + 0.5) / across as f64 - 0.5, (y as f64 + 0.5) / down as f64 - 0.5);
            let middle = -((u * u + v * v) / (2.0 * 0.45_f64.powi(2)));
            // The wide blur reads past the edge of the picture, where the
            // edge's own value stands in: the border is not looked at.
            let border = x < EDGE || y < EDGE || x + EDGE >= across || y + EDGE >= down;
            let stands_out = f64::from(narrow[at] - wide[at]).abs() * middle.exp();
            salience[at] = if cells[at][3] >= 0.5 && !border { stands_out } else { 0.0 };
            top = top.max(salience[at]);
        }
    }
    let mut order: Vec<usize> = (0..cells.len()).collect();
    order.sort_by(|&a, &b| salience[b].total_cmp(&salience[a]));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for at in order {
        // A fifth of the picture from the last one, and a quarter as strong as the strongest.
        if top <= LEAST_STANDING_OUT || salience[at] < (top * 0.25).max(LEAST_STANDING_OUT) {
            break;
        }
        let point = ((at % across) as f64 + 0.5) / across as f64;
        let down_point = ((at / across) as f64 + 0.5) / down as f64;
        if out.iter().any(|(x, y)| (x - point).hypot(y - down_point) < 0.2) {
            continue;
        }
        out.push((point, down_point));
        if out.len() == 3 {
            break;
        }
    }
    out
}

/// The slope of the picture's brightness: the way it is lit.
fn light(cells: &[[f64; 4]], across: usize, down: usize) -> (f64, f64) {
    let shown: Vec<(f64, f64, f64)> = (0..down)
        .flat_map(|y| (0..across).map(move |x| (x, y)))
        .filter_map(|(x, y)| {
            let cell = cells[y * across + x];
            (cell[3] >= 0.5).then_some(((x as f64 + 0.5) / across as f64 - 0.5, (y as f64 + 0.5) / down as f64 - 0.5, luma(cell)))
        })
        .collect();
    if shown.len() < 2 {
        return (0.0, 0.0);
    }
    let mean = |part: fn(&(f64, f64, f64)) -> f64| shown.iter().map(part).sum::<f64>() / shown.len() as f64;
    let (mean_x, mean_y, mean_l) = (mean(|cell| cell.0), mean(|cell| cell.1), mean(|cell| cell.2));
    let slope = |part: fn(&(f64, f64, f64)) -> f64, mean: f64| {
        let (over, under) = shown.iter().fold((0.0, 0.0), |(over, under), cell| (over + (part(cell) - mean) * (cell.2 - mean_l), under + (part(cell) - mean).powi(2)));
        if under > 0.0 { over / under } else { 0.0 }
    };
    let (across, down) = (slope(|cell| cell.0, mean_x), slope(|cell| cell.1, mean_y));
    // Flat enough is flat.
    if across.abs() < 0.02 && down.abs() < 0.02 {
        return (0.0, 0.0);
    }
    let length = across.hypot(down);
    (across / length, down / length)
}

/// Where the light is, in words: `light` says which way the picture grows
/// brighter, so the light is on that side.
pub fn light_words(light: (f64, f64)) -> &'static str {
    let across = if light.0 < -0.3 { "left" } else if light.0 > 0.3 { "right" } else { "" };
    let down = if light.1 < -0.3 { "top" } else if light.1 > 0.3 { "bottom" } else { "" };
    match (across, down) {
        ("", "") => "flat",
        (side, "") => match side {
            "left" => "from the left",
            _ => "from the right",
        },
        ("", side) => match side {
            "top" => "from above",
            _ => "from below",
        },
        (across, down) => match (across, down) {
            ("left", "top") => "from the upper left",
            ("right", "top") => "from the upper right",
            ("left", "bottom") => "from the lower left",
            _ => "from the lower right",
        },
    }
}

impl fmt::Display for Analysis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "colours:")?;
        for (color, share) in &self.palette {
            write!(f, " #{:02x}{:02x}{:02x} {:.0}%", color[0], color[1], color[2], share * 100.0)?;
        }
        writeln!(f)?;
        writeln!(f, "lightness {:.2}, spread {:.2}; light {}", self.tone.0, self.tone.1, light_words(self.light))?;
        for row in 0..ZONES {
            let busy: Vec<String> = self.zones[row * ZONES..row * ZONES + ZONES].iter().map(|zone| format!("{:.1}", zone.busy)).collect();
            writeln!(f, "busy {}", busy.join(" "))?;
        }
        write!(f, "eye:")?;
        for (x, y) in &self.focal {
            write!(f, " ({x:.2}, {y:.2})")?;
        }
        if self.transparent > 0.0 {
            write!(f, "\ntransparent {:.0}%", self.transparent * 100.0)?;
        }
        Ok(())
    }
}

/// Reads what `bitmap` holds for a layout.
pub fn analyse(bitmap: &Bitmap) -> Analysis {
    let (cells, across, down) = read(bitmap);
    let shown: Vec<f64> = cells.iter().filter(|cell| cell[3] >= 0.5).map(|cell| luma(*cell)).collect();
    let mean = shown.iter().sum::<f64>() / shown.len().max(1) as f64;
    Analysis {
        palette: palette(&cells),
        zones: zones(&cells, across, down),
        focal: focal(&cells, across, down),
        light: light(&cells, across, down),
        tone: (mean, if shown.is_empty() { 0.0 } else { shown.iter().map(|luma| (luma - mean).abs()).sum::<f64>() / shown.len() as f64 }),
        transparent: cells.iter().filter(|cell| cell[3] < 0.5).count() as f64 / cells.len().max(1) as f64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture from what each of its pixels is: (`x`, `y`) in points, and what is drawn there.
    fn picture(width: u32, height: u32, mut pixel: impl FnMut(u32, u32) -> [u8; 4]) -> Bitmap {
        let mut bitmap = Bitmap::new(width, height);
        for (at, px) in bitmap.rgba.chunks_exact_mut(4).enumerate() {
            px.copy_from_slice(&pixel(at as u32 % width, at as u32 / width));
        }
        bitmap
    }

    const RED: [u8; 4] = [220, 40, 30, 255];
    /// Near the checkerboard in lightness, so that their meeting draws no eye.
    const BLUE: [u8; 4] = [100, 120, 170, 255];

    /// Red on the left with a dark dot on it, a grey checkerboard in the
    /// middle, blue on the right.
    fn collage() -> Bitmap {
        picture(90, 60, |x, y| {
            if x < 30 {
                if (14..20).contains(&x) && (26..32).contains(&y) { [40, 5, 5, 255] } else { RED }
            } else if x < 60 {
                if (x + y) % 2 == 0 { [110, 110, 110, 255] } else { [140, 140, 140, 255] }
            } else {
                BLUE
            }
        })
    }

    fn share_of(analysis: &Analysis, color: [u8; 3]) -> Option<f64> {
        analysis.palette.iter().find(|(found, _)| (i32::from(found[0]) - i32::from(color[0])).abs() <= 3 && (i32::from(found[1]) - i32::from(color[1])).abs() <= 3 && (i32::from(found[2]) - i32::from(color[2])).abs() <= 3).map(|(_, share)| *share)
    }

    #[test]
    fn the_colours_of_a_picture_and_the_share_of_each() {
        let analysis = analyse(&collage());
        assert_eq!(analysis.palette.len(), 3, "{analysis}");
        for color in [[220, 40, 30], [100, 120, 170], [125, 125, 125]] {
            let found = share_of(&analysis, color).unwrap_or_else(|| panic!("no {color:?} in {analysis}"));
            assert!((found - 1.0 / 3.0).abs() < 0.03, "{color:?}: {found}");
        }
        // The most of the picture first.
        assert!(analysis.palette.windows(2).all(|pair| pair[0].1 >= pair[1].1));
        // Its mean lightness is the mean of the three fields'.
        let means = [RED, [125, 125, 125, 255], BLUE].map(|color| (0.2126 * f64::from(color[0]) + 0.7152 * f64::from(color[1]) + 0.0722 * f64::from(color[2])) / 255.0);
        assert!((analysis.tone.0 - means.iter().sum::<f64>() / 3.0).abs() < 0.01, "{:?}", analysis.tone);
        assert!(analysis.to_string().contains("colours: #dc281e 33%") || analysis.to_string().contains("#dc281e 33%"), "{analysis}");
    }

    #[test]
    fn where_it_is_busy_and_where_the_eye_is_drawn() {
        let analysis = analyse(&collage());
        assert_eq!(analysis.zones.len(), 9);
        // The middle column changes from pixel to pixel; the sides do not.
        let busy = |zone: usize| analysis.zones[zone].busy;
        assert!(busy(1) > 0.3 && busy(4) > 0.3 && busy(7) > 0.3, "{analysis}");
        assert!(busy(0) < 0.1 && busy(2) < 0.05 && busy(6) < 0.05, "{analysis}");
        // The dot stands out of the red field.
        let (x, y) = analysis.focal[0];
        assert!((x - 0.19).abs() < 0.1 && (y - 0.48).abs() < 0.15, "{analysis}");
        // The quietest zone is the first where nothing changes.
        assert_eq!(analysis.quietest(), Some(0));
        assert_eq!(analysis.place_of(2), (0.0 + 2.0 / 3.0, 0.0, 1.0 / 3.0, 1.0 / 3.0));
        // Darker on the left than in the middle and on the right: lit from the right, and it says so.
        assert!(analysis.light.0 > 0.95 && analysis.light.1.abs() < 0.1, "{:?}", analysis.light);
        assert!(analysis.to_string().contains("light from the right"), "{analysis}");
        // Nothing in it is transparent, and none of it is read as that.
        assert_eq!(analysis.transparent, 0.0);
    }

    #[test]
    fn the_light_is_the_way_a_picture_grows_brighter() {
        let analysis = analyse(&picture(60, 40, |x, y| {
            let luma = (24 + 2 * (39 - y) + x / 2).min(255) as u8;
            [luma, luma, luma, 255]
        }));
        assert!(analysis.light.1 < -0.7 && analysis.light.0 > 0.0, "{:?}", analysis.light);
        // Brighter towards the top, and a little towards the right.
        assert_eq!(light_words(analysis.light), "from the upper right");
        assert_eq!(light_words((0.0, 0.0)), "flat");
        assert_eq!(light_words((-0.8, -0.6)), "from the upper left");
        assert_eq!(light_words((0.9, 0.4)), "from the lower right");
        assert_eq!(light_words((1.0, 0.0)), "from the right");
        assert_eq!(light_words((0.0, 1.0)), "from below");
        assert!((analysis.tone.0 - 0.3).abs() < 0.01 && (analysis.tone.1 - 0.08).abs() < 0.01, "{:?}", analysis.tone);
        // A picture of one colour has nothing to draw the eye and no way the light comes.
        let flat = analyse(&picture(20, 20, |_, _| [90, 90, 200, 255]));
        assert!(flat.focal.is_empty() && flat.light == (0.0, 0.0));
        assert_eq!(flat.palette.len(), 1);
        assert!(flat.tone.1 < 1e-9, "{:?}", flat.tone);
        assert!(flat.zones.iter().all(|zone| zone.busy == 0.0));
    }

    #[test]
    fn what_is_transparent_is_not_read() {
        let half = analyse(&picture(20, 10, |x, _| if x < 10 { RED } else { [0, 0, 0, 0] }));
        assert!((half.transparent - 0.5).abs() < 0.05, "{}", half.transparent);
        assert_eq!(half.palette.len(), 1);
        assert_eq!(half.zones[0].color, [220, 40, 30]);
        assert_eq!(half.zones[8].color, [255, 255, 255]);
        assert!(half.to_string().contains("transparent 50%"));
        // Nothing at all is a picture that is all transparent and says nothing else.
        let none = analyse(&Bitmap::new(4, 4));
        assert_eq!((none.transparent, none.palette.len(), none.focal.len()), (1.0, 0, 0));
        assert_eq!(none.tone, (0.0, 0.0));
    }
}
