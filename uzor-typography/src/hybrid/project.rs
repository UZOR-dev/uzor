//! A project on disk: `project.json`, and one PNG per asset under `assets/`.
//!
//! An original's file is never rewritten. What is made from it — a cut-out, a
//! crop, a generated variant — is another file that names the original, and
//! the original's policy says whether that may be made at all.

use std::path::{Path, PathBuf};

use super::asset::{Bitmap, Bitmaps};
use super::error::Error;
use super::model::{Asset, Derived, Method, Policy, Project, is_id};
use super::sha256;

/// The project file, at the root of the project directory.
pub const PROJECT_FILE: &str = "project.json";
/// The directory of the asset files, each named `<asset id>.png`.
pub const ASSET_DIR: &str = "assets";

fn asset_file(dir: &Path, id: &str) -> PathBuf {
    dir.join(ASSET_DIR).join(format!("{id}.png"))
}

/// That `id` can be a file name and is not taken yet.
fn fresh_id(project: &Project, id: &str) -> Result<(), Error> {
    if !is_id(id) {
        return Err(Error::Project(format!("asset id {id:?} is not letters, digits, `-` or `_`")));
    }
    if project.asset(id).is_some() {
        return Err(Error::Project(format!("asset {id} already exists")));
    }
    Ok(())
}

/// That the original behind `id` allows `what`.
fn allowed(project: &Project, id: &str, flag: fn(&Policy) -> bool, what: &str) -> Result<(), Error> {
    let root = project.root_of(id)?;
    if flag(&root.policy) {
        Ok(())
    } else {
        Err(Error::Policy { id: root.id.to_owned(), refused: what.to_owned() })
    }
}

fn loaded<'a>(bitmaps: &'a Bitmaps, id: &str) -> Result<&'a Bitmap, Error> {
    bitmaps.get(id).ok_or_else(|| Error::Project(format!("the pixels of asset {id} are not loaded")))
}

/// Writes a derived asset's file and records it in the project.
fn store(
    dir: &Path,
    project: &mut Project,
    bitmaps: &mut Bitmaps,
    id: &str,
    bitmap: Bitmap,
    derived: Option<Derived>,
    policy: Policy,
) -> Result<(), Error> {
    let bytes = bitmap.encode_png().map_err(|problem| Error::Asset { id: id.to_owned(), problem })?;
    std::fs::create_dir_all(dir.join(ASSET_DIR))?;
    std::fs::write(asset_file(dir, id), &bytes)?;
    project.assets.push(Asset {
        id: id.to_owned(),
        sha256: sha256::hex(&bytes),
        width: bitmap.width,
        height: bitmap.height,
        derived,
        policy,
    });
    bitmaps.insert(id, bitmap);
    Ok(())
}

impl Project {
    /// Reads the project file and every asset, checking each asset against its
    /// checksum and its recorded size.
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
        }
        Ok((project, bitmaps))
    }

    /// Writes the project file. No asset file is touched.
    pub fn save(&self, dir: &Path) -> Result<(), Error> {
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join(PROJECT_FILE), self.to_json()?)?;
        Ok(())
    }
}

/// Puts an image into the project as an original: its bytes are copied as
/// they are, and the checksum of those bytes is what the project records.
/// The caller saves the project.
pub fn import_original(
    dir: &Path,
    project: &mut Project,
    bitmaps: &mut Bitmaps,
    id: &str,
    file: &Path,
) -> Result<(), Error> {
    fresh_id(project, id)?;
    let bytes = std::fs::read(file)?;
    let bitmap = Bitmap::decode_png(&bytes).map_err(|problem| Error::Asset { id: id.to_owned(), problem })?;
    std::fs::create_dir_all(dir.join(ASSET_DIR))?;
    std::fs::write(asset_file(dir, id), &bytes)?;
    project.assets.push(Asset {
        id: id.to_owned(),
        sha256: sha256::hex(&bytes),
        width: bitmap.width,
        height: bitmap.height,
        derived: None,
        policy: Policy::default(),
    });
    bitmaps.insert(id, bitmap);
    Ok(())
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
    let policy = project.root_of(image)?.policy.clone();
    store(dir, project, bitmaps, id, cut, Some(Derived { from: image.to_owned(), method: Method::Cutout }), policy)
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
    let policy = project.root_of(image)?.policy.clone();
    store(dir, project, bitmaps, id, part, Some(Derived { from: image.to_owned(), method: Method::Crop }), policy)
}

/// An image a model or a tool made. With `from`, it is a variant of that
/// original, which has to allow generative edits; without, it is an original
/// of its own.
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
    let bitmap = Bitmap::decode_png(&std::fs::read(file)?).map_err(|problem| Error::Asset { id: id.to_owned(), problem })?;
    let derived = from.map(|from| Derived { from: from.to_owned(), method: Method::Generated });
    let policy = match from {
        Some(from) => project.root_of(from)?.policy.clone(),
        None => Policy::default(),
    };
    store(dir, project, bitmaps, id, bitmap, derived, policy)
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
    use super::super::model::Page;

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
}
