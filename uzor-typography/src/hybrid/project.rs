//! A project on disk: `project.json`, and one PNG per asset under `assets/`.
//!
//! An original's file is never rewritten. What is made from it — a cut-out, a
//! crop, a generated variant — is another file that names the original, and
//! the original's policy says whether that may be made at all. A JPEG is
//! kept whole as it came in under `originals/`, and decoded to a PNG to work
//! on. The colour profile a file carries is read, to be named; it is never
//! applied.

use std::path::{Path, PathBuf};

use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use super::asset::{Bitmap, Bitmaps};
use super::error::Error;
use super::model::{Asset, AssetKind, Derived, Method, Original, Policy, Project, is_id};
use super::profile;
use super::sha256;

/// The project file, at the root of the project directory.
pub const PROJECT_FILE: &str = "project.json";
/// The directory of the asset files, each named `<asset id>.png`.
pub const ASSET_DIR: &str = "assets";
/// The files as they came in, when the project's copy of an asset is not that
/// file: a JPEG is kept here whole while a PNG of it is worked on.
pub const ORIGINAL_DIR: &str = "originals";

fn asset_file(dir: &Path, id: &str) -> PathBuf {
    dir.join(ASSET_DIR).join(format!("{id}.png"))
}

/// That `id` can be a file name and is not taken yet.
pub(crate) fn fresh_id(project: &Project, id: &str) -> Result<(), Error> {
    if !is_id(id) {
        return Err(Error::Project(format!("asset id {id:?} is not letters, digits, `-` or `_`")));
    }
    if project.asset(id).is_some() {
        return Err(Error::Project(format!("asset {id} already exists")));
    }
    Ok(())
}

/// That the original behind `id` allows `what`.
pub(crate) fn allowed(project: &Project, id: &str, flag: fn(&Policy) -> bool, what: &str) -> Result<(), Error> {
    let root = project.root_of(id)?;
    if flag(&root.policy) {
        Ok(())
    } else {
        Err(Error::Policy { id: root.id.to_owned(), refused: what.to_owned() })
    }
}

pub(crate) fn loaded<'a>(bitmaps: &'a Bitmaps, id: &str) -> Result<&'a Bitmap, Error> {
    bitmaps.get(id).ok_or_else(|| Error::Project(format!("the pixels of asset {id} are not loaded")))
}

/// What an image file holds for the project.
pub(crate) struct Incoming {
    pub(crate) bitmap: Bitmap,
    /// The ICC profile the file says its pixels are in.
    pub(crate) profile: Option<Vec<u8>>,
    /// The file itself, when the project's copy of it is not that file.
    pub(crate) kept: Option<Vec<u8>>,
}

/// The profile a PNG carries in its `iCCP` chunk.
fn png_profile(file: &[u8]) -> Option<Vec<u8>> {
    png::Decoder::new(file).read_info().ok()?.info().icc_profile.as_deref().map(|icc| icc.to_vec())
}

/// What the image file `file` holds. A PNG is read as it is; anything else
/// is tried as a JPEG, which is what a camera and a phone give. A JPEG in
/// CMYK is refused: its numbers are not this project's to read.
fn read(file: &[u8]) -> Result<Incoming, String> {
    if file.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        return Ok(Incoming { bitmap: Bitmap::decode_png(file)?, profile: png_profile(file), kept: None });
    }
    // Not strict, and of any size: a camera's file is not refused for being large. The output is set before anything is read: the decoder chooses how it will turn the pixels on the first reading of the headers.
    let options = DecoderOptions::default().set_strict_mode(false).set_max_width(usize::MAX).set_max_height(usize::MAX).jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = JpegDecoder::new_with_options(std::io::Cursor::new(file), options);
    decoder.decode_headers().map_err(|why| format!("not a PNG and not a JPEG: {why}"))?;
    if matches!(decoder.input_colorspace(), Some(ColorSpace::CMYK) | Some(ColorSpace::YCCK)) {
        return Err("a JPEG in CMYK is not taken: save it as RGB, or as a PNG".into());
    }
    let (width, height) = decoder.dimensions().ok_or("a JPEG that says nothing of its size")?;
    let rgba = decoder.decode().map_err(|why| format!("not a JPEG: {why}"))?;
    Ok(Incoming { bitmap: Bitmap { width: width as u32, height: height as u32, rgba }, profile: decoder.icc_profile(), kept: Some(file.to_vec()) })
}

/// The pixels of an image file, a PNG or a JPEG, as the project reads them.
pub fn decode(file: &[u8]) -> Result<Bitmap, String> {
    read(file).map(|incoming| incoming.bitmap)
}

/// Writes an asset's file and records the asset in the project: a PNG to
/// work on, and the file as it came in under `originals/` when that is not a
/// PNG.
#[allow(clippy::too_many_arguments)]
pub(crate) fn store(
    dir: &Path,
    project: &mut Project,
    bitmaps: &mut Bitmaps,
    id: &str,
    incoming: Incoming,
    derived: Option<Derived>,
    policy: Policy,
    kind: AssetKind,
    source: Option<String>,
) -> Result<(), Error> {
    let (bitmap, kept) = (incoming.bitmap, incoming.kept);
    let bytes = bitmap.encode_png().map_err(|problem| Error::Asset { id: id.to_owned(), problem })?;
    std::fs::create_dir_all(dir.join(ASSET_DIR))?;
    std::fs::write(asset_file(dir, id), &bytes)?;
    let original = match kept {
        Some(kept) => {
            std::fs::create_dir_all(dir.join(ORIGINAL_DIR))?;
            std::fs::write(dir.join(ORIGINAL_DIR).join(format!("{id}.jpg")), &kept)?;
            Some(Original { file: format!("{id}.jpg"), sha256: sha256::hex(&kept) })
        }
        None => None,
    };
    // The name the profile gives itself, when it is not sRGB's: `None` is sRGB.
    let named = incoming.profile.as_deref().and_then(profile::name).filter(|name| !name.is_empty() && !profile::is_srgb(name));
    let (width, height) = (bitmap.width, bitmap.height);
    bitmaps.insert(id, bitmap);
    project.assets.push(Asset {
        id: id.to_owned(),
        sha256: sha256::hex(&bytes),
        width,
        height,
        derived,
        policy,
        kind,
        profile: named,
        source,
        original,
    });
    Ok(())
}

impl Project {
    /// Reads the project file and every asset, checking each against its
    /// checksum and its recorded size, and each file kept as it came in
    /// against its own checksum.
    pub fn open(dir: &Path) -> Result<(Project, Bitmaps), Error> {
        let project = Project::from_json(&std::fs::read_to_string(dir.join(PROJECT_FILE))?)?;
        let mut bitmaps = Bitmaps::default();
        for asset in &project.assets {
            let file = asset_file(dir, &asset.id);
            let bytes = std::fs::read(&file).map_err(|e| Error::Asset {
                id: asset.id.clone(),
                problem: format!("{}: {e}", file.display()),
            })?;
            let found = sha256::hex(&bytes);
            if found != asset.sha256.to_ascii_lowercase() {
                return Err(Error::Checksum { id: asset.id.clone(), expected: asset.sha256.clone(), found });
            }
            let bitmap = Bitmap::decode_png(&bytes).map_err(|problem| Error::Asset { id: asset.id.clone(), problem })?;
            if (bitmap.width, bitmap.height) != (asset.width, asset.height) {
                return Err(Error::Asset {
                    id: asset.id.clone(),
                    problem: format!("is {} × {} px, the project records {} × {}", bitmap.width, bitmap.height, asset.width, asset.height),
                });
            }
            bitmaps.insert(&asset.id, bitmap);
            // What came in stays whole, under the checksum it was given then.
            if let Some(original) = &asset.original {
                if original.file != format!("{}.jpg", asset.id) {
                    return Err(Error::Project(format!("asset {} keeps an original under another name than its own", asset.id)));
                }
                let kept = dir.join(ORIGINAL_DIR).join(&original.file);
                let bytes = std::fs::read(&kept).map_err(|e| Error::Asset { id: asset.id.clone(), problem: format!("{}: {e}", kept.display()) })?;
                let found = sha256::hex(&bytes);
                if found != original.sha256.to_ascii_lowercase() {
                    return Err(Error::Checksum { id: asset.id.clone(), expected: original.sha256.clone(), found });
                }
            }
        }
        Ok((project, bitmaps))
    }

    /// Writes the project file. No asset file is touched.
    pub fn save(&self, dir: &Path) -> Result<(), Error> {
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join(PROJECT_FILE), self.to_json()?)?;
        Ok(())
    }

    /// Calls asset `id`, and everything that was made from it, `kind`: what
    /// it is for. The caller saves the project.
    pub fn set_kind(&mut self, id: &str, kind: AssetKind) -> Result<(), Error> {
        if self.asset(id).is_none() {
            return Err(Error::Project(format!("there is no asset {id}")));
        }
        let mut marked = vec![id.to_owned()];
        loop {
            let more: Vec<String> = self
                .assets
                .iter()
                .filter(|asset| !marked.contains(&asset.id) && asset.derived.as_ref().is_some_and(|derived| marked.contains(&derived.from)))
                .map(|asset| asset.id.clone())
                .collect();
            if more.is_empty() {
                break;
            }
            marked.extend(more);
        }
        for asset in &mut self.assets {
            if marked.contains(&asset.id) {
                asset.kind = kind;
            }
        }
        Ok(())
    }
}

/// Puts an image into the project as an original. A PNG's bytes are copied
/// as they are. A JPEG is kept whole under `originals/`, and what is worked
/// on is a PNG of it: the pixels as the file has them, not turned by the
/// orientation a camera may have noted in it. The checksum of the file that
/// came in is what the project records. The caller saves the project.
pub fn import_original(
    dir: &Path,
    project: &mut Project,
    bitmaps: &mut Bitmaps,
    id: &str,
    file: &Path,
) -> Result<(), Error> {
    fresh_id(project, id)?;
    let source = source_of(file);
    let incoming = read(&std::fs::read(file)?).map_err(|problem| Error::Asset { id: id.to_owned(), problem })?;
    store(dir, project, bitmaps, id, incoming, None, Policy::default(), AssetKind::Photo, source)
}

/// Where a file came from, as far as its name says.
fn source_of(file: &Path) -> Option<String> {
    file.file_name().map(|name| name.to_string_lossy().into_owned())
}

/// `image` with `mask` applied, as a new asset made from it.
pub fn cut_out(
    dir: &Path,
    project: &mut Project,
    bitmaps: &mut Bitmaps,
    id: &str,
    image: &str,
    mask: &str,
) -> Result<(), Error> {
    fresh_id(project, id)?;
    allowed(project, image, |policy| policy.allow_masking, "masking")?;
    let cut = loaded(bitmaps, image)?.cut_out(loaded(bitmaps, mask)?);
    let (policy, kind) = of(project, image)?;
    store(dir, project, bitmaps, id, Incoming { bitmap: cut, profile: None, kept: None }, Some(Derived { from: image.to_owned(), method: Method::Cutout }), policy, kind, None)
}

/// A rectangle of `image`, in pixels, as a new asset made from it.
#[allow(clippy::too_many_arguments)]
pub fn crop(
    dir: &Path,
    project: &mut Project,
    bitmaps: &mut Bitmaps,
    id: &str,
    image: &str,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> Result<(), Error> {
    fresh_id(project, id)?;
    allowed(project, image, |policy| policy.allow_geometric_transform, "geometric transforms")?;
    let part = loaded(bitmaps, image)?.crop(x, y, width, height).map_err(|why| Error::Project(format!("the crop of {image}: {why}")))?;
    let (policy, kind) = of(project, image)?;
    store(dir, project, bitmaps, id, Incoming { bitmap: part, profile: None, kept: None }, Some(Derived { from: image.to_owned(), method: Method::Crop }), policy, kind, None)
}

/// An image a model or a tool made. With `from`, it is a variant of that
/// original, which has to allow generative edits; without, it is an original
/// of its own. A PNG or a JPEG.
pub fn register_generated(
    dir: &Path,
    project: &mut Project,
    bitmaps: &mut Bitmaps,
    id: &str,
    file: &Path,
    from: Option<&str>,
) -> Result<(), Error> {
    fresh_id(project, id)?;
    if let Some(from) = from {
        allowed(project, from, |policy| policy.allow_generative_edit, "generative edits")?;
    }
    let source = source_of(file);
    let incoming = read(&std::fs::read(file)?).map_err(|problem| Error::Asset { id: id.to_owned(), problem })?;
    let (derived, policy, kind) = match from {
        Some(from) => {
            let (policy, kind) = of(project, from)?;
            (Some(Derived { from: from.to_owned(), method: Method::Generated }), policy, kind)
        }
        None => (None, Policy::default(), AssetKind::Photo),
    };
    store(dir, project, bitmaps, id, incoming, derived, policy, kind, source)
}

/// What an asset made from `image` keeps of it: its policy and what it is for.
fn of(project: &Project, image: &str) -> Result<(Policy, AssetKind), Error> {
    let root = project.root_of(image)?;
    Ok((root.policy.clone(), root.kind))
}

/// A fresh directory for a test, under the system's temporary one.
#[cfg(test)]
pub(crate) fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("uzor-hybrid-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hybrid::model::Page;

    /// A 16 × 12 JPEG: red on the left half, blue on the right.
    const TWO_FIELDS: &[u8] = &[
        0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00, 0x01,
        0x00, 0x01, 0x00, 0x00, 0xff, 0xdb, 0x00, 0x43, 0x00, 0x02, 0x01, 0x01, 0x01, 0x01, 0x01, 0x02,
        0x01, 0x01, 0x01, 0x02, 0x02, 0x02, 0x02, 0x02, 0x04, 0x03, 0x02, 0x02, 0x02, 0x02, 0x05, 0x04,
        0x04, 0x03, 0x04, 0x06, 0x05, 0x06, 0x06, 0x06, 0x05, 0x06, 0x06, 0x06, 0x07, 0x09, 0x08, 0x06,
        0x07, 0x09, 0x07, 0x06, 0x06, 0x08, 0x0b, 0x08, 0x09, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x06, 0x08,
        0x0b, 0x0c, 0x0b, 0x0a, 0x0c, 0x09, 0x0a, 0x0a, 0x0a, 0xff, 0xdb, 0x00, 0x43, 0x01, 0x02, 0x02,
        0x02, 0x02, 0x02, 0x02, 0x05, 0x03, 0x03, 0x05, 0x0a, 0x07, 0x06, 0x07, 0x0a, 0x0a, 0x0a, 0x0a,
        0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a,
        0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a,
        0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0x0a, 0xff, 0xc0,
        0x00, 0x11, 0x08, 0x00, 0x0c, 0x00, 0x10, 0x03, 0x01, 0x11, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11,
        0x01, 0xff, 0xc4, 0x00, 0x1f, 0x00, 0x00, 0x01, 0x05, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09,
        0x0a, 0x0b, 0xff, 0xc4, 0x00, 0xb5, 0x10, 0x00, 0x02, 0x01, 0x03, 0x03, 0x02, 0x04, 0x03, 0x05,
        0x05, 0x04, 0x04, 0x00, 0x00, 0x01, 0x7d, 0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21,
        0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23,
        0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17,
        0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a,
        0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a,
        0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a,
        0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99,
        0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7,
        0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5,
        0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1,
        0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa, 0xff, 0xc4, 0x00, 0x1f, 0x01, 0x00, 0x03,
        0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01,
        0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0xff, 0xc4, 0x00, 0xb5, 0x11, 0x00,
        0x02, 0x01, 0x02, 0x04, 0x04, 0x03, 0x04, 0x07, 0x05, 0x04, 0x04, 0x00, 0x01, 0x02, 0x77, 0x00,
        0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13,
        0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0, 0x15,
        0x62, 0x72, 0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26, 0x27,
        0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49,
        0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69,
        0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88,
        0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6,
        0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4,
        0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe2,
        0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9,
        0xfa, 0xff, 0xda, 0x00, 0x0c, 0x03, 0x01, 0x00, 0x02, 0x11, 0x03, 0x11, 0x00, 0x3f, 0x00, 0xf9,
        0x9e, 0xbf, 0x9d, 0xcf, 0xf6, 0x40, 0xf9, 0xfe, 0xbf, 0xdf, 0x83, 0xfc, 0x1f, 0x3e, 0x80, 0xaf,
        0xf0, 0x1c, 0xff, 0x00, 0x78, 0x0f, 0x9f, 0xeb, 0xfd, 0xf8, 0x3f, 0xc1, 0xf3, 0xff, 0xd9,
    ];

    /// A 4 × 2 opaque image whose pixels count up, written to `dir` as a file.
    fn source(dir: &Path, name: &str) -> PathBuf {
        let mut bitmap = Bitmap::new(4, 2);
        for y in 0..2 {
            for x in 0..4 {
                let at = ((y * 4 + x) * 4) as usize;
                bitmap.rgba[at..at + 4].copy_from_slice(&[x as u8 * 60, y as u8 * 120, 200, 255]);
            }
        }
        let file = dir.join(name);
        std::fs::write(&file, bitmap.encode_png().unwrap()).unwrap();
        file
    }

    #[test]
    fn a_project_reopens_as_it_was_saved() {
        let dir = scratch("reopen");
        let photo = source(&dir, "photo.png");
        let paper = source(&dir, "paper.png");
        let mut project = Project::new("Collage");
        let mut bitmaps = Bitmaps::default();
        import_original(&dir, &mut project, &mut bitmaps, "photo", &photo).unwrap();
        import_original(&dir, &mut project, &mut bitmaps, "paper", &paper).unwrap();
        cut_out(&dir, &mut project, &mut bitmaps, "photo-cut", "photo", "paper").unwrap();
        project.pages.push(Page::new("p1", 200.0, 260.0));
        project.save(&dir).unwrap();

        let (again, again_bitmaps) = Project::open(&dir).unwrap();
        assert_eq!(again, project);
        assert_eq!(again_bitmaps, bitmaps);
        assert_eq!(again.root_of("photo-cut").unwrap().id, "photo");
        assert_eq!(again.asset("photo-cut").unwrap().derived.as_ref().map(|d| d.method), Some(Method::Cutout));
        assert_eq!(again.pages[0].id, "p1");
        // A PNG is its own file: nothing is kept apart from it, and its source is its name.
        assert_eq!(again.asset("photo").unwrap().source.as_deref(), Some("photo.png"));
        assert!(again.asset("photo").unwrap().original.is_none() && again.asset("photo").unwrap().profile.is_none());
    }

    #[test]
    fn an_original_is_the_same_file_after_something_was_made_of_it() {
        let dir = scratch("original");
        let photo = source(&dir, "photo.png");
        let before = std::fs::read(&photo).unwrap();
        let mut project = Project::new("Collage");
        let mut bitmaps = Bitmaps::default();
        import_original(&dir, &mut project, &mut bitmaps, "photo", &photo).unwrap();
        import_original(&dir, &mut project, &mut bitmaps, "paper", &source(&dir, "paper.png")).unwrap();
        let recorded = project.asset("photo").unwrap().sha256.clone();
        cut_out(&dir, &mut project, &mut bitmaps, "cut", "photo", "paper").unwrap();
        crop(&dir, &mut project, &mut bitmaps, "part", "photo", 1, 0, 2, 2).unwrap();
        project.save(&dir).unwrap();
        // Byte for byte the file that came in, under the checksum that was recorded first.
        assert_eq!(std::fs::read(asset_file(&dir, "photo")).unwrap(), before);
        assert_eq!(project.asset("photo").unwrap().sha256, recorded);
        assert!(project.asset("photo").unwrap().derived.is_none());
        assert_eq!(bitmaps.get("part").unwrap().width, 2);
    }

    #[test]
    fn a_jpeg_is_kept_whole_and_worked_on_as_a_png() {
        let dir = scratch("jpeg");
        let file = dir.join("two-fields.jpg");
        std::fs::write(&file, TWO_FIELDS).unwrap();
        let mut project = Project::new("Collage");
        let mut bitmaps = Bitmaps::default();
        import_original(&dir, &mut project, &mut bitmaps, "shot", &file).unwrap();

        // The file as it came in, byte for byte, under its own checksum.
        assert_eq!(std::fs::read(dir.join(ORIGINAL_DIR).join("shot.jpg")).unwrap(), TWO_FIELDS);
        let asset = project.asset("shot").unwrap();
        assert_eq!(asset.original, Some(Original { file: "shot.jpg".into(), sha256: sha256::hex(TWO_FIELDS) }));
        assert_eq!((asset.source.as_deref(), asset.kind), (Some("two-fields.jpg"), AssetKind::Photo));
        // What is worked on is a PNG of the same pixels, and its checksum is the PNG's.
        let png = std::fs::read(asset_file(&dir, "shot")).unwrap();
        assert_eq!(png[..4], [0x89, b'P', b'N', b'G']);
        assert_eq!(asset.sha256, sha256::hex(&png));
        let bitmap = bitmaps.get("shot").unwrap();
        assert_eq!((bitmap.width, bitmap.height), (16, 12));
        let pixel = |x: u32, y: u32| -> [u8; 3] { bitmap.rgba[((y * 16 + x) * 4) as usize..][..3].try_into().unwrap() };
        let (left, right) = (pixel(3, 5), pixel(12, 5));
        assert!(left[0] > 200 && left[2] < 60 && right[2] > 190 && right[0] < 60, "{left:?} {right:?}");
        assert_eq!(bitmap.rgba[3], 255);

        // It reopens with both files checked.
        project.save(&dir).unwrap();
        assert_eq!(Project::open(&dir).unwrap(), (project.clone(), bitmaps.clone()));
        std::fs::write(dir.join(ORIGINAL_DIR).join("shot.jpg"), b"not the file").unwrap();
        let why = Project::open(&dir).unwrap_err();
        assert!(matches!(&why, Error::Checksum { id, .. } if id == "shot") && why.to_string().contains("the file hashes to"), "{why}");
        assert!(Project::open(&dir).is_err());
    }

    #[test]
    fn the_profile_a_file_carries_is_read_and_named() {
        // The fixture with a profile in an `ICC_PROFILE` segment after its first marker.
        let with = |profile: &[u8]| -> Vec<u8> {
            let mut out = TWO_FIELDS[..2].to_vec();
            let length = (profile.len() + 2 + 14) as u16;
            out.extend_from_slice(&[0xff, 0xe2]);
            out.extend_from_slice(&length.to_be_bytes());
            out.extend_from_slice(b"ICC_PROFILE\0");
            out.extend_from_slice(&[1, 1]);
            out.extend_from_slice(profile);
            out.extend_from_slice(&TWO_FIELDS[2..]);
            out
        };
        let dir = scratch("profile");
        // One name is sRGB's, which is not worth recording; the other is another profile's.
        let its_name: &[u8] = b"sRGB IEC61966-2.1";
        let custom = |name: &str| {
            let mut icc = profile::srgb().to_vec();
            let at = icc.windows(its_name.len()).position(|window| window == its_name).unwrap();
            // The same length, so that nothing after it in the profile moves.
            let mut name = name.as_bytes().to_vec();
            name.resize(its_name.len(), b' ');
            icc[at..at + its_name.len()].copy_from_slice(&name);
            icc
        };
        let file = dir.join("custom.jpg");
        std::fs::write(&file, with(&custom("Adobe RGB (1998)"))).unwrap();
        let mut project = Project::new("Profiles");
        let mut bitmaps = Bitmaps::default();
        import_original(&dir, &mut project, &mut bitmaps, "wide", &file).unwrap();
        assert_eq!(project.asset("wide").unwrap().profile.as_deref(), Some("Adobe RGB (1998)"));
        assert_eq!(bitmaps.get("wide").unwrap().width, 16);

        let file = dir.join("plain.jpg");
        std::fs::write(&file, with(profile::srgb())).unwrap();
        import_original(&dir, &mut project, &mut bitmaps, "plain", &file).unwrap();
        assert_eq!(project.asset("plain").unwrap().profile, None);
    }

    #[test]
    fn what_is_not_an_image_is_refused_and_nothing_is_left_behind() {
        let dir = scratch("refused");
        let file = dir.join("photo.png");
        std::fs::write(&file, b"GIF89a and so on, nothing that is an image here").unwrap();
        let mut project = Project::new("Collage");
        let mut bitmaps = Bitmaps::default();
        let why = import_original(&dir, &mut project, &mut bitmaps, "odd", &file).unwrap_err();
        assert!(matches!(&why, Error::Asset { id, .. } if id == "odd"), "{why}");
        assert!(why.to_string().contains("not a PNG and not a JPEG"), "{why}");
        assert!(project.assets.is_empty() && bitmaps.is_empty());
        assert!(!dir.join(ASSET_DIR).join("odd.png").exists());
    }

    #[test]
    fn a_changed_asset_file_is_caught_by_its_checksum() {
        let dir = scratch("checksum");
        let photo = source(&dir, "photo.png");
        let mut project = Project::new("Collage");
        let mut bitmaps = Bitmaps::default();
        import_original(&dir, &mut project, &mut bitmaps, "photo", &photo).unwrap();
        project.save(&dir).unwrap();
        assert!(Project::open(&dir).is_ok());

        let mut other = Bitmap::new(4, 2);
        for px in other.rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&[9, 9, 9, 255]);
        }
        std::fs::write(asset_file(&dir, "photo"), other.encode_png().unwrap()).unwrap();
        let why = Project::open(&dir).unwrap_err().to_string();
        assert!(why.contains("the file hashes to"), "{why}");

        std::fs::remove_file(asset_file(&dir, "photo")).unwrap();
        assert!(matches!(Project::open(&dir).unwrap_err(), Error::Asset { id, .. } if id == "photo"));
    }

    #[test]
    fn the_policy_of_an_original_gates_what_is_made_of_it() {
        let dir = scratch("policy");
        let mut project = Project::new("Collage");
        let mut bitmaps = Bitmaps::default();
        import_original(&dir, &mut project, &mut bitmaps, "photo", &source(&dir, "photo.png")).unwrap();
        let generated = source(&dir, "generated.png");

        // The default asks before a model touches an original.
        let why = register_generated(&dir, &mut project, &mut bitmaps, "variant", &generated, Some("photo")).unwrap_err();
        assert!(matches!(why, Error::Policy { ref id, .. } if id == "photo"), "{why}");
        assert!(project.asset("variant").is_none());

        // Once it is allowed, the variant names the original.
        project.asset_mut("photo").unwrap().policy.allow_generative_edit = true;
        register_generated(&dir, &mut project, &mut bitmaps, "variant", &generated, Some("photo")).unwrap();
        assert_eq!(project.asset("variant").unwrap().derived.as_ref().map(|d| d.method), Some(Method::Generated));

        // And a mask that is not allowed is refused too, through a derived asset.
        project.asset_mut("photo").unwrap().policy.allow_masking = false;
        let why = cut_out(&dir, &mut project, &mut bitmaps, "cut", "variant", "photo").unwrap_err();
        assert!(matches!(why, Error::Policy { ref id, .. } if id == "photo"), "{why}");
        assert!(project.asset("cut").is_none());

        // A generated variant of a JPEG is one too: it keeps its file, and its checksum is its own.
        let file = dir.join("shot.jpg");
        std::fs::write(&file, TWO_FIELDS).unwrap();
        register_generated(&dir, &mut project, &mut bitmaps, "variant-jpeg", &file, Some("photo")).unwrap();
        let asset = project.asset("variant-jpeg").unwrap();
        assert_eq!(asset.original.as_ref().unwrap().sha256, sha256::hex(TWO_FIELDS));
        assert!(dir.join(ORIGINAL_DIR).join("variant-jpeg.jpg").is_file());
    }

    #[test]
    fn an_id_is_taken_once_and_is_a_file_name() {
        let dir = scratch("ids");
        let mut project = Project::new("Collage");
        let mut bitmaps = Bitmaps::default();
        let photo = source(&dir, "photo.png");
        import_original(&dir, &mut project, &mut bitmaps, "photo", &photo).unwrap();
        assert!(import_original(&dir, &mut project, &mut bitmaps, "photo", &photo).unwrap_err().to_string().contains("already exists"));
        assert!(import_original(&dir, &mut project, &mut bitmaps, "../escape", &photo).unwrap_err().to_string().contains("is not letters"));
        assert!(std::fs::read(&photo).is_ok());
    }

    #[test]
    fn what_an_asset_is_for_reaches_what_was_made_of_it() {
        let dir = scratch("kinds");
        let mut project = Project::new("Collage");
        let mut bitmaps = Bitmaps::default();
        import_original(&dir, &mut project, &mut bitmaps, "photo", &source(&dir, "photo.png")).unwrap();
        import_original(&dir, &mut project, &mut bitmaps, "paper", &source(&dir, "paper.png")).unwrap();
        cut_out(&dir, &mut project, &mut bitmaps, "cut", "photo", "paper").unwrap();
        // A decoration cut out of an original: the original and the cut-out both.
        project.set_kind("photo", AssetKind::Decoration).unwrap();
        assert_eq!((project.asset("photo").unwrap().kind, project.asset("cut").unwrap().kind), (AssetKind::Decoration, AssetKind::Decoration));
        assert_eq!(project.asset("paper").unwrap().kind, AssetKind::Photo);
        // What masks with is a mask, and only it.
        project.set_kind("paper", AssetKind::Mask).unwrap();
        assert_eq!(project.asset("cut").unwrap().kind, AssetKind::Decoration);
        assert!(project.set_kind("nope", AssetKind::Mask).unwrap_err().to_string().contains("there is no asset nope"));
    }
}
