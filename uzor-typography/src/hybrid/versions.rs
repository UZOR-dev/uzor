//! Versions of a document: every state it was kept in, under `versions/`,
//! to be read beside another and to be come back to. A version is the
//! document alone; it names the assets it needs, and those are never
//! rewritten.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::error::Error;
use super::model::{Project, is_id};

/// The directory of the versions, under the project's.
pub const VERSIONS_DIR: &str = "versions";
/// The versions there are, in the order they were made.
const INDEX: &str = "index.json";

/// One state of the document as it was kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Version {
    /// `v<seconds since the epoch>-<how many came before>`: what orders the
    /// versions, and names the file.
    pub id: String,
    /// What was done, in a line.
    pub note: String,
    /// Seconds since the epoch.
    pub when: u64,
}

/// [`VERSIONS_DIR`]'s index.
#[derive(Default, Serialize, Deserialize)]
struct Index {
    versions: Vec<Version>,
}

fn folder(dir: &Path) -> PathBuf {
    dir.join(VERSIONS_DIR)
}

fn index(dir: &Path) -> Result<Index, Error> {
    let file = folder(dir).join(INDEX);
    match std::fs::read(&file) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|why| Error::Project(format!("{}: {why}", file.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Index::default()),
        Err(e) => Err(e.into()),
    }
}

impl Project {
    /// Keeps the document as it is now as the next version. No asset file is
    /// written: a version names the assets it needs. The caller saves the
    /// document itself.
    pub fn save_version(&self, dir: &Path, note: &str) -> Result<Version, Error> {
        let mut index = index(dir)?;
        let when = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |gone| gone.as_secs());
        let version = Version { id: format!("v{when}-{}", index.versions.len()), note: note.to_owned(), when };
        std::fs::create_dir_all(folder(dir))?;
        std::fs::write(folder(dir).join(format!("{}.json", version.id)), self.to_json()?)?;
        index.versions.push(version.clone());
        std::fs::write(folder(dir).join(INDEX), serde_json::to_vec_pretty(&index).map_err(|why| Error::Project(why.to_string()))?)?;
        Ok(version)
    }

    /// The versions kept under `dir`, in the order they were made. `None`
    /// when the project has none yet.
    pub fn versions(dir: &Path) -> Result<Vec<Version>, Error> {
        Ok(index(dir)?.versions)
    }

    /// The document as version `id` kept it.
    pub fn open_version(dir: &Path, id: &str) -> Result<Project, Error> {
        if !is_id(id) {
            return Err(Error::Project(format!("{id:?} is not the name of a version")));
        }
        let file = folder(dir).join(format!("{id}.json"));
        let json = std::fs::read_to_string(&file).map_err(|e| Error::Project(format!("{}: {e}", file.display())))?;
        Project::from_json(&json)
    }

    /// Makes version `id` the document again, and saves it. What was the
    /// document is kept as a version first, so that nothing is lost. The
    /// project is then read back whole: a version whose assets are gone is
    /// not come back to, and the document stays as it was. The outcome is the
    /// version that was kept of it.
    pub fn restore_version(&mut self, dir: &Path, id: &str) -> Result<Version, Error> {
        let was = self.clone();
        let kept = self.save_version(dir, &format!("before coming back to {id}"))?;
        let back = Self::open_version(dir, id)?;
        if let Err(why) = back.save(dir).and_then(|()| Project::open(dir).map(|(project, _)| project)) {
            was.save(dir)?;
            *self = was;
            return Err(Error::Project(format!("version {id} could not be come back to: {why}")));
        }
        *self = back;
        Ok(kept)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hybrid::asset::{Bitmap, Bitmaps};
    use crate::hybrid::model::{Content, Fit, Object, Page, Picture};
    use crate::hybrid::project::{PROJECT_FILE, import_original, scratch};

    /// A saved project of one page and one image on it.
    fn saved(name: &str) -> (PathBuf, Project, Bitmaps) {
        let dir = scratch(name);
        let mut red = Bitmap::new(4, 4);
        for px in red.rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&[255, 0, 0, 255]);
        }
        let file = dir.join("red.png");
        std::fs::write(&file, red.encode_png().unwrap()).unwrap();
        let mut project = Project::new("Sheet");
        let mut bitmaps = Bitmaps::default();
        import_original(&dir, &mut project, &mut bitmaps, "red", &file).unwrap();
        let mut page = Page::new("p1", 40.0, 30.0);
        page.objects.push(Object::new("it", Content::Image(Picture { asset: "red".into(), fit: Fit::Stretch })).at(0.0, 0.0, 20.0, 15.0));
        project.pages.push(page);
        project.save(&dir).unwrap();
        (dir, project, bitmaps)
    }

    #[test]
    fn a_version_is_kept_in_order_and_reads_back() {
        let (dir, first, _) = saved("versions");
        assert!(Project::versions(&dir).unwrap().is_empty());
        let one = first.save_version(&dir, "the first").unwrap();
        let mut second = first.clone();
        second.name = "Sheet, changed".into();
        second.pages[0].objects[0].x = 5.0;
        let two = second.save_version(&dir, "moved it").unwrap();
        // Ordered by when they were made, and by what came before.
        assert!(two.id > one.id, "{} {}", one.id, two.id);
        let kept = Project::versions(&dir).unwrap();
        assert_eq!(kept.iter().map(|version| version.note.as_str()).collect::<Vec<_>>(), ["the first", "moved it"]);
        assert!(dir.join(VERSIONS_DIR).join(format!("{}.json", one.id)).is_file());
        assert_eq!(Project::open_version(&dir, &two.id).unwrap(), second);
        assert_eq!(Project::open_version(&dir, &one.id).unwrap(), first);
        // The document on disk is not touched by keeping a version.
        assert_eq!(Project::open(&dir).unwrap().0, first);
        assert!(Project::open_version(&dir, "nope").is_err());
        assert!(Project::open_version(&dir, "../project").unwrap_err().to_string().contains("is not the name of a version"));
    }

    #[test]
    fn coming_back_to_a_version_keeps_what_was_there() {
        let (dir, first, _) = saved("restore");
        let one = first.save_version(&dir, "the first").unwrap();
        let mut now = first.clone();
        now.pages[0].objects.clear();
        now.save(&dir).unwrap();
        let kept = now.restore_version(&dir, &one.id).unwrap();
        assert!(kept.note.contains("before coming back"));
        // The document is the version, in memory and on disk.
        assert_eq!(now, first);
        assert_eq!(Project::open(&dir).unwrap().0, first);
        // And what was the document is a version now.
        let versions = Project::versions(&dir).unwrap();
        assert_eq!(versions.len(), 2);
        assert_eq!(Project::open_version(&dir, &versions[1].id).unwrap().pages[0].objects.len(), 0);
    }

    #[test]
    fn a_version_whose_assets_are_gone_is_not_come_back_to() {
        let (dir, first, _) = saved("gone");
        let one = first.save_version(&dir, "has it").unwrap();
        let mut now = first.clone();
        now.pages[0].objects.clear();
        now.save(&dir).unwrap();
        std::fs::remove_file(dir.join(crate::hybrid::project::ASSET_DIR).join("red.png")).unwrap();
        let why = now.restore_version(&dir, &one.id).unwrap_err();
        assert!(why.to_string().contains("could not be come back to"), "{why}");
        // Left as it was, in memory and in the document's file.
        assert_eq!(now.pages[0].objects.len(), 0);
        assert_eq!(Project::from_json(&std::fs::read_to_string(dir.join(PROJECT_FILE)).unwrap()).unwrap(), now);
    }
}
