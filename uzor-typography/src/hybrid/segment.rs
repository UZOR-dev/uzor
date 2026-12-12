//! Cutting the subject out of an image: what finds where the subject is,
//! and what is done to that finding before it is a mask.
//!
//! The tool that finds the subject is behind [`Segmenter`], so a model that
//! runs outside this crate is one adapter ([`External`]) beside the built-in
//! ones, and an image never reaches it except as a PNG on its standard input.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use super::asset::{Bitmap, Bitmaps};
use super::error::Error;
use super::model::{AssetKind, Derived, Method, Project};
use super::project::{Incoming, allowed, fresh_id, loaded, store};
use super::raster;

/// What finds the subject of an image.
pub trait Segmenter {
    /// A mask of the image's own size: its alpha says how much of each pixel
    /// is the subject. `hint` is what the caller said the subject is, for a
    /// tool that can read it.
    fn segment(&mut self, image: &Bitmap, hint: &str) -> Result<Bitmap, String>;
}

/// The furthest two colours are apart, as the crow flies in red, green and blue.
const FURTHEST: f64 = 441.673;

fn distance(a: [u8; 3], b: [u8; 3]) -> f64 {
    let gap = |at: usize| f64::from(a[at]) - f64::from(b[at]);
    (gap(0).powi(2) + gap(1).powi(2) + gap(2).powi(2)).sqrt()
}

/// A mask from how much of each pixel is the subject.
fn mask_of(coverage: &[f32], width: u32, height: u32) -> Bitmap {
    let mut rgba = Vec::with_capacity(coverage.len() * 4);
    for kept in coverage {
        rgba.extend_from_slice(&[255, 255, 255, (kept.clamp(0.0, 1.0) * 255.0).round() as u8]);
    }
    Bitmap { width, height, rgba }
}

/// The pixels that share an edge with the pixel `at` of a `width` × `height`
/// image: never one past an edge.
fn neighbours(at: usize, width: u32, height: u32) -> impl Iterator<Item = usize> {
    let (x, y) = (at as u32 % width, at as u32 / width);
    let place = |x: u32, y: u32| Some((y * width + x) as usize);
    // Only a pixel that is there gets its place counted: one past the edge would wrap, and the counting overflow.
    y.checked_sub(1)
        .and_then(|above| place(x, above))
        .into_iter()
        .chain((y + 1 < height).then(|| place(x, y + 1)).flatten())
        .chain(x.checked_sub(1).and_then(|left| place(left, y)))
        .chain((x + 1 < width).then(|| place(x + 1, y)).flatten())
}

/// A mask given as it is: made elsewhere, or drawn by hand. It has to be the
/// image's own size.
pub struct Supplied(pub Bitmap);

impl Segmenter for Supplied {
    fn segment(&mut self, image: &Bitmap, _hint: &str) -> Result<Bitmap, String> {
        if (self.0.width, self.0.height) != (image.width, image.height) {
            return Err(format!("the mask is {} × {}, the image is {} × {}", self.0.width, self.0.height, image.width, image.height));
        }
        Ok(self.0.clone())
    }
}

/// What lies within `tolerance` (0 to 1) of a `color`. That is what is
/// around the subject — a flat colour a thing was shot on — unless `subject`
/// says the colour is the subject itself.
pub struct Key {
    pub color: [u8; 3],
    pub tolerance: f64,
    pub subject: bool,
}

impl Segmenter for Key {
    fn segment(&mut self, image: &Bitmap, _hint: &str) -> Result<Bitmap, String> {
        let reach = finite(self.tolerance) * FURTHEST;
        let coverage: Vec<f32> = image
            .rgba
            .chunks_exact(4)
            .map(|px| {
                let color = [px[0], px[1], px[2]];
                // Within the tolerance it is the colour altogether; a little beyond it, less and less.
                let near = (1.0 - ((distance(color, self.color) - reach) / (0.08 * FURTHEST)).clamp(0.0, 1.0)) as f32;
                if self.subject { near } else { 1.0 - near }
            })
            .collect();
        Ok(mask_of(&coverage, image.width, image.height))
    }
}

/// What joins the pixel at (`x`, `y`) and is like it: a wand touched to a
/// flat colour takes that colour's whole region, and no other like it that
/// lies apart. The region is what is around the subject unless `subject`
/// says it is the subject.
pub struct Wand {
    pub x: u32,
    pub y: u32,
    pub tolerance: f64,
    pub subject: bool,
}

impl Segmenter for Wand {
    fn segment(&mut self, image: &Bitmap, _hint: &str) -> Result<Bitmap, String> {
        let (width, height) = (image.width, image.height);
        if self.x >= width || self.y >= height {
            return Err(format!("there is no pixel at ({}, {}) in a {} × {} image", self.x, self.y, width, height));
        }
        let colour = |at: usize| [image.rgba[at * 4], image.rgba[at * 4 + 1], image.rgba[at * 4 + 2]];
        let seed = (self.y * width + self.x) as usize;
        let reach = finite(self.tolerance) * FURTHEST;
        // What the wand reaches: from the seed, through pixels that are like it.
        let mut region = vec![false; (width * height) as usize];
        let mut queue = vec![seed];
        region[seed] = true;
        while let Some(at) = queue.pop() {
            for next in neighbours(at, width, height) {
                if !region[next] && distance(colour(next), colour(seed)) <= reach {
                    region[next] = true;
                    queue.push(next);
                }
            }
        }
        let coverage: Vec<f32> = region.iter().map(|inside| f32::from(u8::from(*inside == self.subject))).collect();
        Ok(mask_of(&coverage, width, height))
    }
}

/// A tolerance as it is read: 0 to 1, and 0 when it is not a number.
fn finite(tolerance: f64) -> f64 {
    if tolerance.is_finite() { tolerance.clamp(0.0, 1.0) } else { 0.0 }
}

/// A tool outside this crate. It is started for each image with `args`; the
/// image is written to its standard input as a PNG; `hint` is its last
/// argument when it is not empty; and it writes a mask of the image's size
/// as a PNG on its standard output. What it says on its error output is part
/// of the error when it fails. It gets no window.
#[derive(Clone, Debug, PartialEq)]
pub struct External {
    pub program: String,
    pub args: Vec<String>,
}

impl Segmenter for External {
    fn segment(&mut self, image: &Bitmap, hint: &str) -> Result<Bitmap, String> {
        let name = self.program.clone();
        let mut command = Command::new(&name);
        command.args(&self.args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        if !hint.is_empty() {
            command.arg(hint);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().map_err(|e| format!("{name} could not be started: {e}"))?;
        let mut input = child.stdin.take().ok_or_else(|| format!("{name} has no standard input to write to"))?;
        let png = image.encode_png()?;
        // The image goes in while the mask comes out, so neither side waits on the other.
        let feeding = std::thread::spawn(move || input.write_all(&png).map_err(|e| e.to_string()));
        let output = child.wait_with_output().map_err(|e| format!("{name}: {e}"))?;
        let said = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let complaint = |why: &str| if why.is_empty() { String::new() } else { format!("; it said: {why}") };
        if !output.status.success() {
            return Err(format!("{name} ended with {}{}", output.status, complaint(&said)));
        }
        // A tool that is done before the whole image is written has still written its mask.
        let fed = feeding.join().unwrap_or(Err("its writer did not finish".into()));
        let wrote = Bitmap::decode_png(&output.stdout).map_err(|problem| match fed {
            Ok(()) => format!("what {name} wrote is not a mask: {problem}{}", complaint(&said)),
            Err(why) => format!("what {name} wrote is not a mask: {problem}{}; the image could not be given to it: {why}", complaint(&said)),
        })?;
        if (wrote.width, wrote.height) != (image.width, image.height) {
            return Err(format!("what {name} wrote is {} × {}, and the image is {} × {}", wrote.width, wrote.height, image.width, image.height));
        }
        // Read as any mask is: by its alpha where it has one of its own, else by how light each pixel is.
        Ok(mask_of(&raster::coverage(&wrote), wrote.width, wrote.height))
    }
}

/// What is done to a finding before it is a mask. Every length is in pixels
/// of the image.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Refine {
    /// The mask is brought in by this much: a fringe of what was around the
    /// subject goes with it. Negative grows it.
    pub shrink: f64,
    /// How far the edge is softened.
    pub feather: f64,
    /// 0 to 1: the edge is made hard again where the mask shows this much.
    /// `None` leaves it as soft as it is.
    pub threshold: Option<f64>,
    /// The colour of the inside is carried out to the edge of the cut-out,
    /// over the old background's.
    pub defringe: bool,
}

impl Default for Refine {
    /// The finding as it came.
    fn default() -> Self {
        Self { shrink: 0.0, feather: 0.0, threshold: None, defringe: false }
    }
}

/// `mask` with `how` done to it: brought in or grown, softened, and made
/// hard again.
pub fn refine(mask: &Bitmap, how: &Refine) -> Bitmap {
    let (width, height) = (mask.width as usize, mask.height as usize);
    let mut kept = raster::coverage(mask);
    if how.shrink != 0.0 && width > 0 && height > 0 {
        // How far each pixel is from the edge the mask has now: inside it is
        // so many pixels in, outside so many out.
        let inside: Vec<bool> = kept.iter().map(|kept| *kept >= 0.5).collect();
        let (to_inside, to_outside) = raster::distances(&inside, width, height);
        let by = if how.shrink.is_finite() { how.shrink.clamp(-1024.0, 1024.0) } else { 0.0 };
        for (at, kept) in kept.iter_mut().enumerate() {
            let from_edge = if inside[at] { f64::from(to_outside[at]) - 0.5 } else { 0.5 - f64::from(to_inside[at]) };
            *kept = (from_edge - by + 0.5).clamp(0.0, 1.0) as f32;
        }
    }
    if how.feather > 0.0 && width > 0 && height > 0 {
        raster::blur(&mut kept, width, height, (how.feather.min(1024.0) / 2.0) as f32);
    }
    if let Some(threshold) = how.threshold {
        let at = if threshold.is_finite() { threshold.clamp(0.0, 1.0) } else { 0.5 };
        for kept in &mut kept {
            *kept = if f64::from(*kept) >= at { 1.0 } else { 0.0 };
        }
    }
    mask_of(&kept, mask.width, mask.height)
}

/// How many passes the colour of the inside has to reach an edge of a
/// cut-out in: an edge further than that from any whole pixel is left alone.
const REACHES: usize = 16;

/// `image` cut out by `mask`, with the colour of the inside carried out
/// over its edge: where a pixel is only partly there, its colour becomes
/// the colour of the nearest whole pixels. The old background's dark halo
/// is what goes.
pub fn defringe(image: &Bitmap, mask: &Bitmap) -> Bitmap {
    if (image.width, image.height) != (mask.width, mask.height) || image.width == 0 || image.height == 0 {
        return image.clone();
    }
    let kept = raster::coverage(mask);
    // The colour of the inside, carried out to the edge pass by pass.
    let mut inside: Vec<Option<[f64; 3]>> = kept
        .iter()
        .zip(image.rgba.chunks_exact(4))
        .map(|(kept, px)| Some([f64::from(px[0]), f64::from(px[1]), f64::from(px[2])]).filter(|_| *kept >= 0.999))
        .collect();
    for _ in 0..REACHES {
        let carried: Vec<Option<[f64; 3]>> = (0..inside.len())
            .map(|at| {
                if inside[at].is_some() {
                    return None;
                }
                let near: Vec<[f64; 3]> = neighbours(at, image.width, image.height).filter_map(|next| inside[next]).collect();
                if near.is_empty() {
                    return None;
                }
                let mean = |channel: usize| near.iter().map(|colour| colour[channel]).sum::<f64>() / near.len() as f64;
                Some([mean(0), mean(1), mean(2)])
            })
            .collect();
        if !carried.iter().any(|colour| colour.is_some()) {
            break;
        }
        for (at, colour) in carried.into_iter().enumerate() {
            if colour.is_some() {
                inside[at] = colour;
            }
        }
    }
    let mut out = image.cut_out(mask);
    for (px, (kept, colour)) in out.rgba.chunks_exact_mut(4).zip(kept.iter().zip(&inside)) {
        if *kept > 0.0 && *kept < 0.999 {
            if let Some([r, g, b]) = colour {
                px[..3].copy_from_slice(&[r.round() as u8, g.round() as u8, b.round() as u8]);
            }
        }
    }
    out
}

/// Cuts `image` out by what `by` finds in it. Two assets are made from it:
/// `mask`, the finding as a mask, and `id`, the image cut out by it. The
/// original behind `image` has to allow masking. The caller saves the project.
#[allow(clippy::too_many_arguments)]
pub fn segment(
    dir: &Path,
    project: &mut Project,
    bitmaps: &mut Bitmaps,
    image: &str,
    mask: &str,
    id: &str,
    by: &mut dyn Segmenter,
    hint: &str,
    how: &Refine,
) -> Result<(), Error> {
    fresh_id(project, mask)?;
    fresh_id(project, id)?;
    allowed(project, image, |policy| policy.allow_masking, "masking")?;
    let found = by.segment(loaded(bitmaps, image)?, hint).map_err(|problem| Error::Project(format!("segmenting {image}: {problem}")))?;
    let found = refine(&found, how);
    let root = project.root_of(image)?;
    let (policy, kind) = (root.policy.clone(), root.kind);
    store(
        dir,
        project,
        bitmaps,
        mask,
        Incoming { bitmap: found.clone(), profile: None, kept: None },
        Some(Derived { from: image.to_owned(), method: Method::Mask }),
        policy.clone(),
        AssetKind::Mask,
        None,
    )?;
    // The image cut out by the mask, with the old background's halo taken off its edge where that is asked.
    let cut = if how.defringe { defringe(loaded(bitmaps, image)?, &found) } else { loaded(bitmaps, image)?.cut_out(&found) };
    store(
        dir,
        project,
        bitmaps,
        id,
        Incoming { bitmap: cut, profile: None, kept: None },
        Some(Derived { from: image.to_owned(), method: Method::Cutout }),
        policy,
        kind,
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hybrid::asset::Bitmap;

    /// A `width` × `height` image of `background` with a `subject` square in the middle.
    fn shot(width: u32, height: u32, background: [u8; 3], subject: [u8; 3]) -> Bitmap {
        let mut bitmap = Bitmap::new(width, height);
        for (at, px) in bitmap.rgba.chunks_exact_mut(4).enumerate() {
            let (x, y) = (at as u32 % width, at as u32 / width);
            let middle = (width / 4..width * 3 / 4).contains(&x) && (height / 4..height * 3 / 4).contains(&y);
            px[..3].copy_from_slice(&if middle { subject } else { background });
            px[3] = 255;
        }
        bitmap
    }

    fn alpha(bitmap: &Bitmap, x: u32, y: u32) -> u8 {
        bitmap.rgba[((y * bitmap.width + x) * 4 + 3) as usize]
    }

    #[test]
    fn a_key_takes_what_is_not_the_colour_of_the_subject() {
        let image = shot(8, 8, [0, 0, 255], [250, 240, 10]);
        let mask = Key { color: [0, 0, 255], tolerance: 0.05, subject: false }.segment(&image, "").unwrap();
        assert_eq!((mask.width, mask.height), (8, 8));
        // The subject stays; what it was shot on goes.
        assert_eq!((alpha(&mask, 4, 4), alpha(&mask, 0, 0), alpha(&mask, 7, 7)), (255, 0, 0));
        // A colour is the subject when the key says so.
        let same = Key { color: [250, 240, 10], tolerance: 0.05, subject: true }.segment(&image, "").unwrap();
        assert_eq!((alpha(&same, 4, 4), alpha(&same, 0, 0)), (255, 0));
        // A tolerance that is not a number takes nothing odd with it.
        let odd = Key { color: [0, 0, 255], tolerance: f64::NAN, subject: false }.segment(&image, "").unwrap();
        assert_eq!((alpha(&odd, 0, 0), alpha(&odd, 4, 4)), (0, 255));

        // Out of the picture: a pixel there is an error with the size in it.
        let why = Wand { x: 9, y: 0, tolerance: 0.1, subject: false }.segment(&image, "").unwrap_err();
        assert!(why.contains("(9, 0)") && why.contains("8 × 8"), "{why}");
    }

    #[test]
    fn a_wand_takes_one_region_and_leaves_its_twin_apart() {
        // Two islands of one colour, apart from each other.
        let mut image = Bitmap::new(8, 4);
        for (at, px) in image.rgba.chunks_exact_mut(4).enumerate() {
            let red = matches!(at as u32 % 8, 0 | 1 | 6 | 7);
            px.copy_from_slice(&if red { [255, 0, 0, 255] } else { [255, 255, 255, 255] });
        }
        let left = Wand { x: 0, y: 0, tolerance: 0.02, subject: true }.segment(&image, "").unwrap();
        assert_eq!((alpha(&left, 1, 3), alpha(&left, 6, 0)), (255, 0));
        // The other island is its own.
        let right = Wand { x: 6, y: 0, tolerance: 0.02, subject: true }.segment(&image, "").unwrap();
        assert_eq!((alpha(&right, 6, 0), alpha(&right, 0, 0)), (255, 0));
        // What is around the first island is everything else.
        let around = Wand { x: 0, y: 0, tolerance: 0.02, subject: false }.segment(&image, "").unwrap();
        assert_eq!((alpha(&around, 0, 0), alpha(&around, 4, 2)), (0, 255));
    }

    #[test]
    fn a_mask_is_brought_in_softened_and_made_hard_again() {
        let image = shot(12, 12, [0, 0, 255], [250, 240, 10]);
        let mask = Key { color: [0, 0, 255], tolerance: 0.02, subject: false }.segment(&image, "").unwrap();
        assert_eq!((alpha(&mask, 3, 5), alpha(&mask, 2, 5)), (255, 0));

        // Brought in by a pixel: the outermost row of the subject goes.
        let kept = refine(&mask, &Refine { shrink: 1.0, ..Refine::default() });
        assert_eq!((alpha(&kept, 3, 5), alpha(&kept, 4, 5)), (0, 255));
        // Grown by a pixel: the row outside it is taken too.
        let kept = refine(&mask, &Refine { shrink: -1.0, ..Refine::default() });
        assert_eq!((alpha(&kept, 2, 5), alpha(&kept, 3, 5)), (255, 255));
        assert_eq!(alpha(&kept, 1, 5), 0);
        // Softened: the edge is no longer whole or nothing.
        let soft = refine(&mask, &Refine { feather: 2.0, ..Refine::default() });
        assert!((0..255).contains(&alpha(&soft, 3, 5)), "{}", alpha(&soft, 3, 5));
        assert!(alpha(&soft, 2, 5) > 0 && alpha(&soft, 2, 5) < 255, "{}", alpha(&soft, 2, 5));
        // The middle is all but whole: it stands two and a half pixels from the nearest edge of the subject.
        assert!(alpha(&soft, 6, 6) > 250, "{}", alpha(&soft, 6, 6));
        // And hard again, from where it shows a quarter.
        let hard = refine(&soft, &Refine { threshold: Some(0.25), ..Refine::default() });
        assert_eq!((alpha(&hard, 2, 5), alpha(&hard, 3, 5)), (255, 255));

        // Nothing asked, nothing changed.
        assert_eq!(refine(&mask, &Refine::default()), mask);
    }

    #[test]
    fn the_colour_of_the_inside_is_carried_out_over_the_edge() {
        // A yellow subject on blue, with a column at its edge that is half the old background.
        let mut image = shot(10, 10, [0, 0, 255], [250, 240, 10]);
        for (at, px) in image.rgba.chunks_exact_mut(4).enumerate() {
            if at as u32 % 10 == 2 {
                px[..3].copy_from_slice(&[125, 120, 132]);
            }
        }
        let mut mask = Bitmap::new(10, 10);
        for (at, px) in mask.rgba.chunks_exact_mut(4).enumerate() {
            let x = at as u32 % 10;
            px.copy_from_slice(&[255, 255, 255, if x == 2 { 128 } else if (3..8).contains(&x) { 255 } else { 0 }]);
        }
        let cut = defringe(&image, &mask);
        // The half-pixel on the edge is now the subject's own colour, and as present as it was.
        assert_eq!(&cut.rgba[(5 * 10 + 2) as usize * 4..][..4], &[250, 240, 10, 128]);
        // What was whole, and what was gone, are as they were.
        assert_eq!(&cut.rgba[(5 * 10 + 4) as usize * 4..][..4], &[250, 240, 10, 255]);
        assert_eq!(&cut.rgba[(5 * 10) as usize * 4..][..4], &[0, 0, 255, 0]);
        // A mask of another size changes nothing.
        assert_eq!(defringe(&image, &Bitmap::new(4, 4)), image);
    }

    #[test]
    fn segmenting_an_asset_makes_a_mask_and_a_cut_out_that_name_it() {
        use crate::hybrid::model::Asset;
        use crate::hybrid::{project::ASSET_DIR, sha256};
        use crate::hybrid::project::scratch;

        let dir = scratch("segment");
        let mut project = Project::new("Collage");
        let mut bitmaps = Bitmaps::default();
        let image = shot(8, 8, [0, 0, 255], [250, 240, 10]);
        let bytes = image.encode_png().unwrap();
        project.assets.push(Asset { id: "shot".into(), sha256: sha256::hex(&bytes), width: 8, height: 8, ..Default::default() });
        std::fs::create_dir_all(dir.join(ASSET_DIR)).unwrap();
        std::fs::write(dir.join(ASSET_DIR).join("shot.png"), &bytes).unwrap();
        bitmaps.insert("shot", image);

        let mut key = Key { color: [0, 0, 255], tolerance: 0.05, subject: false };
        segment(&dir, &mut project, &mut bitmaps, "shot", "shot-mask", "shot-cut", &mut key, "", &Refine { defringe: true, ..Refine::default() }).unwrap();
        let mask = project.asset("shot-mask").unwrap();
        assert_eq!((mask.kind, mask.derived.as_ref().map(|d| d.method)), (AssetKind::Mask, Some(Method::Mask)));
        let cut = project.asset("shot-cut").unwrap();
        assert_eq!((cut.derived.as_ref().unwrap().from.as_str(), cut.derived.as_ref().unwrap().method), ("shot", Method::Cutout));
        // A cut-out keeps what its original is for.
        assert_eq!(cut.kind, AssetKind::Photo);
        let cut = bitmaps.get("shot-cut").unwrap();
        assert_eq!((alpha(cut, 4, 4), alpha(cut, 0, 0)), (255, 0));
        assert!(project.validate().is_ok());
        // It reopens with what was made.
        project.save(&dir).unwrap();
        let (again, again_bitmaps) = Project::open(&dir).unwrap();
        assert_eq!(again, project);
        assert_eq!(alpha(again_bitmaps.get("shot-mask").unwrap(), 4, 4), 255);

        // An original that does not allow masking is left alone.
        project.asset_mut("shot").unwrap().policy.allow_masking = false;
        let why = segment(&dir, &mut project, &mut bitmaps, "shot", "other-mask", "other-cut", &mut key, "", &Refine::default()).unwrap_err();
        assert!(matches!(why, Error::Policy { ref id, .. } if id == "shot"), "{why}");
        assert!(project.asset("other-mask").is_none() && project.asset("other-cut").is_none());
        // And a name that is taken is not taken twice.
        let why = segment(&dir, &mut project, &mut bitmaps, "shot-cut", "shot-mask", "again", &mut key, "", &Refine::default()).unwrap_err();
        assert!(why.to_string().contains("shot-mask already exists"), "{why}");
    }

    #[test]
    fn a_tool_outside_gets_the_image_and_gives_back_a_mask() {
        // The simplest tool there is: what comes in goes out. The image is
        // then its own mask, read by its lightness.
        #[cfg(windows)]
        let mut tool = External {
            program: "powershell".into(),
            args: vec![
                "-NoProfile".into(),
                "-NonInteractive".into(),
                "-Command".into(),
                // A block that takes the hint as its own: as a command of its own the hint would be run.
                "& { param($hint) $i=[Console]::OpenStandardInput();$o=[Console]::OpenStandardOutput();$i.CopyTo($o);$o.Flush() }".into(),
            ],
        };
        #[cfg(unix)]
        let mut tool = External { program: "cat".into(), args: Vec::new() };

        let mut image = shot(6, 4, [255, 255, 255], [255, 255, 255]);
        for px in image.rgba.chunks_exact_mut(4).take(12) {
            px[..3].copy_from_slice(&[0, 0, 0]);
        }
        let mask = tool.segment(&image, "the dark half").unwrap();
        assert_eq!((mask.width, mask.height), (6, 4));
        assert_eq!((alpha(&mask, 2, 3), alpha(&mask, 2, 0)), (255, 0));

        // A tool that is not there says so, and names itself.
        let why = External { program: "no-such-segmenter-anywhere".into(), args: Vec::new() }.segment(&image, "").unwrap_err();
        assert!(why.contains("no-such-segmenter-anywhere could not be started"), "{why}");
    }

    #[test]
    fn a_mask_that_is_given_has_to_be_the_size_of_the_image() {
        let image = shot(4, 4, [0, 0, 0], [255, 255, 255]);
        assert!(Supplied(Bitmap::new(4, 4)).segment(&image, "").is_ok());
        let why = Supplied(Bitmap::new(3, 4)).segment(&image, "").unwrap_err();
        assert!(why.contains("3 × 4") && why.contains("4 × 4"), "{why}");
    }
}
