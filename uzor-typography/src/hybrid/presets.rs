//! Starting documents: the built-in ones, and a project's own kept under its
//! `presets/`. A preset is a document with its pages, its grids, its styles,
//! its masters and its light, and nothing on its pages that needs an asset
//! the project taking it does not have.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::error::Error;
use super::model::{Align, Content, Family, Grid, Hyphen, Master, Object, Page, Project, Shadow, Spread, Style, TextContent, TextStyle, is_id, mm};

/// The directory of a project's own presets, under the project's.
pub const PRESETS_DIR: &str = "presets";

/// The built-in presets, with what each is.
pub const BUILT_IN: &[(&str, &str)] = &[
    ("collage", "One A4 page, a 12 × 12 grid, a soft light from above, styles for a title and a caption."),
    ("book-spread", "Two facing A5 pages with a spine and a master that numbers them, styles for a body and a heading."),
    ("poster", "One 50 × 70 cm page, a 6 × 6 grid, styles for a title in large type and a line of body."),
    ("photo-card", "One 152 × 102 mm card, a 3 × 3 grid, a light from above."),
];

/// A preset a project kept: its name, what it is for, and the document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    pub name: String,
    /// One line of what it is for.
    pub note: String,
    pub document: Project,
}

/// The names of the built-in presets.
pub fn names() -> impl Iterator<Item = &'static str> {
    BUILT_IN.iter().map(|(name, _)| *name)
}

fn collage() -> Project {
    let mut project = Project::new("Collage");
    let mut page = Page::new("p1", mm(210.0), mm(297.0));
    page.bleed = mm(3.0);
    page.safe = mm(5.0);
    page.grid = Some(Grid { margin: mm(15.0), ..Grid::default() });
    project.pages.push(page);
    project.styles.insert("title".into(), Style { size: Some(28.0), ..Style::default() });
    project.styles.insert("caption".into(), Style { family: Some(Family::PtRootUi), size: Some(9.0), color: Some("#6b6b6b".into()), ..Style::default() });
    project.light = vec![Shadow::soft("#00000030", 0.0, 3.0, 4.0)];
    project
}

fn book_spread() -> Project {
    let mut project = Project::new("Book");
    // The page's own number, at the foot of it: what the pages start from.
    let folio = Object::new(
        "folio",
        Content::Text(TextContent {
            text: "{{page}} of {{pages}}".into(),
            style: TextStyle { family: Family::PtRootUi, size: 8.0, color: "#8a8a8a".into(), align: Align::Center, ..TextStyle::default() },
            ..Default::default()
        }),
    )
    .at((mm(148.0) - 60.0) / 2.0, mm(210.0) - mm(12.0), 60.0, 10.0);
    for id in ["left", "right"] {
        let mut page = Page::new(id, mm(148.0), mm(210.0));
        page.bleed = mm(3.0);
        page.safe = mm(8.0);
        page.master = Some("base".into());
        project.pages.push(page);
    }
    project.masters.push(Master { id: "base".into(), objects: vec![folio] });
    // Two pages that read as one. Their numbers are each page's own, so the spread takes nothing from the master.
    project.spreads.push(Spread { id: "spread-1".into(), pages: vec!["left".into(), "right".into()], spine: mm(6.0), ..Spread::default() });
    project.styles.insert(
        "body".into(),
        Style { size: Some(10.5), hyphen: Some(Hyphen::Russian), line_height: Some(14.0), align: Some(Align::Justify), ..Style::default() },
    );
    project.styles.insert("heading".into(), Style { size: Some(16.0), bold: Some(true), ..Style::default() });
    project
}

fn poster() -> Project {
    let mut project = Project::new("Poster");
    let mut page = Page::new("p1", mm(500.0), mm(700.0));
    page.bleed = mm(3.0);
    page.safe = mm(12.0);
    page.grid = Some(Grid { columns: 6, rows: 6, margin: mm(20.0), ..Grid::default() });
    project.pages.push(page);
    project.styles.insert("title".into(), Style { family: Some(Family::Inter), size: Some(72.0), bold: Some(true), ..Style::default() });
    project.styles.insert("body".into(), Style { family: Some(Family::PtRootUi), size: Some(14.0), ..Style::default() });
    project
}

fn photo_card() -> Project {
    let mut project = Project::new("Card");
    let mut page = Page::new("p1", mm(152.0), mm(102.0));
    page.bleed = mm(2.0);
    page.safe = mm(4.0);
    page.grid = Some(Grid { columns: 3, rows: 3, margin: mm(6.0), ..Grid::default() });
    project.pages.push(page);
    project.light = vec![Shadow::soft("#00000030", 0.0, 4.0, 6.0)];
    project
}

/// The built-in preset `name`: a document with nothing on its pages yet.
pub fn project(name: &str) -> Result<Project, Error> {
    let mut document = match name {
        "collage" => collage(),
        "book-spread" => book_spread(),
        "poster" => poster(),
        "photo-card" => photo_card(),
        other => return Err(Error::Project(format!("there is no preset {other:?}: {}", names().collect::<Vec<_>>().join(", ")))),
    };
    document.name = name.to_owned();
    document.validate()?;
    Ok(document)
}

/// What each built-in preset is, a line each.
pub fn listing() -> String {
    BUILT_IN.iter().map(|(name, what)| format!("{name}: {what}")).collect::<Vec<_>>().join("\n")
}

/// Keeps `document` under the project's own presets as `name`, to start
/// another document from. No asset is kept with it: a page of the preset
/// that shows an asset shows it in a project that has it.
pub fn save(dir: &Path, name: &str, note: &str, document: &Project) -> Result<PathBuf, Error> {
    if !is_id(name) {
        return Err(Error::Project(format!("a preset is named with letters, digits, `-` or `_`, not {name:?}")));
    }
    let folder = dir.join(PRESETS_DIR);
    std::fs::create_dir_all(&folder)?;
    let file = folder.join(format!("{name}.json"));
    let kept = Kept { name: name.to_owned(), note: note.to_owned(), document: document.clone() };
    std::fs::write(&file, serde_json::to_vec_pretty(&kept).map_err(|why| Error::Project(why.to_string()))?)?;
    Ok(file)
}

/// The project's own presets, by name.
pub fn kept(dir: &Path) -> Result<Vec<Kept>, Error> {
    let folder = dir.join(PRESETS_DIR);
    let Ok(read) = std::fs::read_dir(&folder) else { return Ok(Vec::new()) };
    let mut out: Vec<Kept> = Vec::new();
    for entry in read.filter_map(Result::ok).filter(|entry| entry.path().extension().is_some_and(|extension| extension == "json")) {
        let bytes = std::fs::read(entry.path())?;
        out.push(serde_json::from_slice(&bytes).map_err(|why| Error::Project(format!("{}: {why}", entry.path().display())))?);
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// A preset the project kept, as a document.
pub fn open(dir: &Path, name: &str) -> Result<Project, Error> {
    if !is_id(name) {
        return Err(Error::Project(format!("a preset is named with letters, digits, `-` or `_`, not {name:?}")));
    }
    let file = dir.join(PRESETS_DIR).join(format!("{name}.json"));
    let json = std::fs::read_to_string(&file).map_err(|e| Error::Project(format!("{}: {e}", file.display())))?;
    Ok(serde_json::from_str::<Kept>(&json).map_err(|why| Error::Project(format!("{}: {why}", file.display())))?.document)
}

/// Puts what `preset` is over `document`: its pages, spreads, masters,
/// styles and light replace the document's own. The document's assets stay.
pub fn apply(document: &mut Project, preset: &Project) -> Result<(), Error> {
    document.pages = preset.pages.clone();
    document.spreads = preset.spreads.clone();
    document.masters = preset.masters.clone();
    document.styles = preset.styles.clone();
    document.light = preset.light.clone();
    document.validate()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hybrid::asset::Bitmaps;
    use crate::hybrid::project::scratch;
    use crate::hybrid::{render, sheets};

    #[test]
    fn every_built_in_preset_is_a_document_that_holds_together() {
        assert_eq!(names().collect::<Vec<_>>(), ["collage", "book-spread", "poster", "photo-card"]);
        for (name, _) in BUILT_IN {
            let document = project(name).unwrap_or_else(|why| panic!("{name}: {why}"));
            assert_eq!(document.name, *name);
            let all = sheets(&document).unwrap();
            assert_eq!(all.len(), 1);
            // Every sheet renders, and comes out as a PDF.
            let bitmaps = Bitmaps::default();
            for sheet in &all {
                render::sheet_png(&document, &bitmaps, sheet, 1.0, &Default::default(), None).unwrap();
            }
            let (pdf, _) = render::pdf(&document, &bitmaps, &all, &Default::default()).unwrap();
            assert!(pdf.starts_with(b"%PDF"));
        }
        let why = project("nope").unwrap_err();
        assert!(why.to_string().contains(r#"there is no preset "nope": collage, book-spread, poster, photo-card"#), "{why}");
        assert!(listing().starts_with("collage: One A4 page"));
    }

    #[test]
    fn a_book_spread_numbers_its_pages_from_what_they_start_from() {
        let document = project("book-spread").unwrap();
        assert_eq!(document.pages.iter().map(|page| page.master.as_deref()).collect::<Vec<_>>(), [Some("base"), Some("base")]);
        assert_eq!((document.spreads.len(), document.spreads[0].spine), (1, mm(6.0)));
        // What each page shows begins with what it starts from: its own number, from the master.
        assert_eq!(document.shown("left").first().unwrap().id, "folio");
        assert_eq!(document.shown("right").first().unwrap().id, "folio");
        assert_eq!(document.spread("spread-1").unwrap().master, None);
        // Two pages on one sheet: as wide as both, and the bleed on either side.
        let sheet = &sheets(&document).unwrap()[0];
        assert!((sheet.width - (2.0 * mm(148.0) + 2.0 * mm(3.0))).abs() < 1e-9, "{}", sheet.width);
    }

    #[test]
    fn a_project_keeps_its_own_presets_and_starts_from_them() {
        let dir = scratch("presets");
        assert!(kept(&dir).unwrap().is_empty());
        let mut document = project("collage").unwrap();
        document.pages[0].objects.push(Object::new("title", Content::Text(TextContent::default())).at(mm(20.0), mm(20.0), mm(100.0), 20.0));
        assert!(save(&dir, "summer-card", "the card of last summer", &document).unwrap().is_file());
        assert!(save(&dir, "../escape", "", &document).unwrap_err().to_string().contains("not \"../escape\""));
        // Listed by name with what it is for, and read back as it was kept.
        let mine: Vec<(String, String)> = kept(&dir).unwrap().into_iter().map(|kept| (kept.name, kept.note)).collect();
        assert_eq!(mine, [("summer-card".to_owned(), "the card of last summer".to_owned())]);
        assert_eq!(open(&dir, "summer-card").unwrap(), document);
        assert!(open(&dir, "nope").is_err());
        // A document takes its pages, its styles and its light.
        let mut other = project("poster").unwrap();
        apply(&mut other, &document).unwrap();
        assert_eq!((other.pages.len(), other.pages[0].width, other.styles.len(), other.light.len()), (1, mm(210.0), 2, 1));
        assert!(other.validate().is_ok());
    }
}
