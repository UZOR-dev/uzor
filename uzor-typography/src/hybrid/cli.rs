//! `uzor-typography hybrid …`: a hybrid layout project on the command line —
//! rendered, started from a preset, filled with images, cut out, changed by
//! patches, kept in versions, planned from a reference, and set beside it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::asset::{Bitmap, Bitmaps};
use super::model::{AssetKind, Project, sheets};
use super::paint::{PaintOptions, PaintReport};
use super::render::PdfXOptions;
use super::{analyse, patch, plan, preflight, presets, project, render, review, segment};

const USAGE: &str = "usage: uzor-typography hybrid <command>

  <project-dir> --out <dir>             render it: PNG proofs and a PDF. What preflight and the painting find are WARN lines
        [--emit png|pdf|jpeg|both|all] [--scale 2] [--ppi 300] [--raster-ppi 300]
        [--references] [--guides] [--pdfx [<icc-file>]] [--save \"<note>\"]
  preset [<name>] --out <project-dir>   start a document from a built-in preset (--list names them)
  import <project-dir> <id> <file>      put an image in as an original, a PNG or a JPEG
        [--kind photo|illustration|texture|decoration|mask|reference]
  cut <project-dir> <id> <image> <mask>
  crop <project-dir> <id> <image> <x> <y> <width> <height>
  segment <project-dir> <image> <id>    cut the subject out, by one of: --key <color>, --wand <x>,<y>,
        --mask <asset>, --tool <program> [--arg <a>]…   [--tolerance 0..1] [--subject] [--hint <text>]
        [--shrink <px>] [--feather <px>] [--threshold 0..1] [--defringe]
  version <project-dir>                 --list | --save --note \"<text>\" | --restore <id>
  patch <project-dir> <changes.json>    make changes written as JSON; what takes them back is written beside them
  diff <project-dir> [<version> [<version>]]
  analyse <image>                       what a picture holds for a layout
  plan <reference image> --out <project-dir> --with <id>=<file>…
  review <project-dir> --against <image> [--advise <changes.json>]";

/// The flags that take one value.
const A_VALUE: &[&str] = &[
    "--out", "--scale", "--ppi", "--raster-ppi", "--emit", "--save", "--note", "--restore", "--kind", "--key", "--wand", "--tolerance", "--mask", "--tool",
    "--hint", "--shrink", "--feather", "--threshold", "--against", "--advise",
];
/// The flags that take a value each time they are given.
const EVERY_TIME: &[&str] = &["--with", "--arg"];
/// The flags that stand alone.
const ALONE: &[&str] = &["--references", "--guides", "--subject", "--defringe", "--list"];

/// What a command line comes to.
#[derive(Default)]
struct Parsed {
    set: BTreeSet<String>,
    one: BTreeMap<String, String>,
    every: BTreeMap<String, Vec<String>>,
    positional: Vec<String>,
}

fn parse(argv: &[String]) -> Result<Parsed, String> {
    let mut parsed = Parsed::default();
    let mut rest = argv.iter().map(String::as_str);
    while let Some(arg) = rest.next() {
        let unknown = || format!("unrecognized argument {arg:?}\n{USAGE}");
        if !arg.starts_with("--") {
            parsed.positional.push(arg.to_owned());
        } else if EVERY_TIME.contains(&arg) {
            let value = rest.next().ok_or_else(|| format!("{arg} needs a value"))?;
            parsed.every.entry(arg.to_owned()).or_default().push(value.to_owned());
        } else if arg == "--save" {
            // What is kept of it when one follows, as in a render; in `version` it stands alone and `--note` says it.
            match rest.clone().next() {
                Some(value) if !value.starts_with("--") => {
                    rest.next();
                    parsed.one.insert(arg.to_owned(), value.to_owned());
                }
                _ => {
                    parsed.set.insert(arg.to_owned());
                }
            }
        } else if A_VALUE.contains(&arg) {
            let value = rest.next().filter(|value| !value.starts_with("--")).ok_or_else(|| format!("{arg} needs a value"))?;
            parsed.one.insert(arg.to_owned(), value.to_owned());
        } else if arg == "--pdfx" {
            // An ICC file when one follows, else sRGB.
            match rest.next() {
                Some(value) if !value.starts_with("--") => {
                    parsed.one.insert(arg.to_owned(), value.to_owned());
                }
                _ => {
                    parsed.set.insert(arg.to_owned());
                }
            }
        } else if ALONE.contains(&arg) {
            parsed.set.insert(arg.to_owned());
        } else {
            return Err(unknown());
        }
    }
    Ok(parsed)
}

impl Parsed {
    /// The arguments that are not flags: `least` to `most` of them.
    fn positional(&self, least: usize, most: usize) -> Result<&[String], String> {
        if (least..=most).contains(&self.positional.len()) {
            Ok(&self.positional)
        } else if least == most {
            Err(format!("{} argument(s) were given where {least} belong\n{USAGE}", self.positional.len()))
        } else {
            Err(format!("{} argument(s) were given where {least} to {most} belong\n{USAGE}", self.positional.len()))
        }
    }

    fn number(&self, flag: &str, fallback: f64) -> Result<f64, String> {
        match self.one.get(flag) {
            Some(value) => value.parse().map_err(|_| format!("{flag} needs a number, not {value:?}")),
            None => Ok(fallback),
        }
    }
}

/// The project in `dir`, or a new one there when there is none yet: what
/// `import` and `plan` start from.
fn open_or_new(dir: &Path) -> Result<(Project, Bitmaps), super::error::Error> {
    if dir.join(project::PROJECT_FILE).is_file() {
        Project::open(dir)
    } else {
        let name = dir.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        Ok((Project::new(name), Bitmaps::default()))
    }
}

/// Renders the project in `argv`'s directory into `--out`.
fn draw(argv: &[String]) -> Result<(), String> {
    let parsed = parse(argv)?;
    if parsed.set.contains("--save") {
        return Err("--save needs a value".into());
    }
    let project_dir = PathBuf::from(parsed.positional.first().ok_or(USAGE.to_owned())?);
    let out = PathBuf::from(parsed.one.get("--out").ok_or("missing --out <dir>")?);
    let (png, pdf, jpeg) = match parsed.one.get("--emit").map(String::as_str).unwrap_or("both") {
        "png" => (true, false, false),
        "pdf" => (false, true, false),
        "jpeg" => (false, false, true),
        "both" => (true, true, false),
        "all" => (true, true, true),
        other => return Err(format!("bad --emit value {other:?} (expected png|pdf|jpeg|both|all)")),
    };
    let mut options = PaintOptions { show_reference: parsed.set.contains("--references"), guides: parsed.set.contains("--guides"), ..PaintOptions::default() };
    options.raster_ppi = parsed.number("--raster-ppi", options.raster_ppi)?;
    let scale = parsed.number("--scale", 2.0)?;
    let ppi = parsed.number("--ppi", preflight::TARGET_PPI)?;

    let (project, bitmaps) = Project::open(&project_dir).map_err(|e| e.to_string())?;
    let sheets = sheets(&project).map_err(|e| e.to_string())?;
    let report = preflight::check(&project, &bitmaps, ppi).map_err(|e| e.to_string())?;
    for line in report.to_string().lines() {
        println!("WARN {line}");
    }

    std::fs::create_dir_all(&out).map_err(|e| format!("creating {}: {e}", out.display()))?;
    // What the painting itself finds, each finding once.
    let mut found = BTreeSet::new();
    let mut warn = |report: &PaintReport| {
        for line in report.to_string().lines() {
            if found.insert(line.to_owned()) {
                println!("WARN {line}");
            }
        }
    };
    let mut written = Vec::new();
    let name = file_name(&project, &project_dir);
    if png {
        for sheet in &sheets {
            let (bytes, report) = render::sheet_png(&project, &bitmaps, sheet, scale, &options, Some(render::WHITE)).map_err(|e| format!("sheet {}: {e}", sheet.id))?;
            warn(&report);
            write(&out.join(format!("{name}-{}.png", sheet.id)), &bytes, &mut written)?;
        }
    }
    if jpeg {
        for sheet in &sheets {
            let (bytes, report) = render::sheet_jpeg(&project, &bitmaps, sheet, scale, &options, [255; 3]).map_err(|e| format!("sheet {}: {e}", sheet.id))?;
            warn(&report);
            write(&out.join(format!("{name}-{}.jpg", sheet.id)), &bytes, &mut written)?;
        }
    }
    if pdf {
        // For print when asked: PDF/X-4, with the profile given or sRGB.
        let icc = match parsed.one.get("--pdfx") {
            Some(file) => Some(std::fs::read(file).map_err(|e| format!("{file}: {e}"))?),
            None => None,
        };
        let (bytes, reports) = if icc.is_some() || parsed.set.contains("--pdfx") {
            render::pdf_x(&project, &bitmaps, &sheets, &options, &PdfXOptions { identifier: None, icc }).map_err(|e| e.to_string())?
        } else {
            render::pdf(&project, &bitmaps, &sheets, &options).map_err(|e| e.to_string())?
        };
        for report in &reports {
            warn(report);
        }
        write(&out.join(format!("{name}.pdf")), &bytes, &mut written)?;
    }
    for path in &written {
        println!("wrote {}", path.display());
    }
    if let Some(note) = parsed.one.get("--save") {
        let kept = project.save_version(&project_dir, note).map_err(|e| e.to_string())?;
        println!("kept version {} ({note})", kept.id);
    }
    Ok(())
}

fn write(path: &Path, bytes: &[u8], written: &mut Vec<PathBuf>) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|e| format!("writing {}: {e}", path.display()))?;
    written.push(path.to_path_buf());
    Ok(())
}

/// What the output files are called: the project's name, else the
/// directory's, as a file name.
fn file_name(project: &Project, project_dir: &Path) -> String {
    let taken = if project.name.is_empty() {
        project_dir.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
    } else {
        project.name.clone()
    };
    let name: String = taken.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ') { c } else { '_' }).collect();
    let name = name.trim();
    if name.chars().any(|c| c.is_alphanumeric()) { name.to_owned() } else { "document".into() }
}

fn preset(argv: &[String]) -> Result<(), String> {
    let parsed = parse(argv)?;
    if parsed.set.contains("--list") {
        println!("{}", presets::listing());
        return Ok(());
    }
    let name = parsed.positional.first().map_or("collage", String::as_str);
    let out = PathBuf::from(parsed.one.get("--out").ok_or("missing --out <project-dir>")?);
    let document = presets::project(name).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&out).map_err(|e| format!("creating {}: {e}", out.display()))?;
    document.save(&out).map_err(|e| e.to_string())?;
    println!("started {} in {}", name, out.display());
    Ok(())
}

fn kind(parsed: &Parsed) -> Result<AssetKind, String> {
    let known = "photo|illustration|texture|decoration|mask|reference";
    Ok(match parsed.one.get("--kind").map(String::as_str).unwrap_or("photo") {
        "photo" => AssetKind::Photo,
        "illustration" => AssetKind::Illustration,
        "texture" => AssetKind::Texture,
        "decoration" => AssetKind::Decoration,
        "mask" => AssetKind::Mask,
        "reference" => AssetKind::Reference,
        other => return Err(format!("bad --kind value {other:?} (expected {known})")),
    })
}

fn import(argv: &[String]) -> Result<(), String> {
    let parsed = parse(argv)?;
    let [dir, id, file] = parsed.positional(3, 3)? else { unreachable!("three") };
    let kind = kind(&parsed)?;
    let dir = PathBuf::from(dir);
    let (mut project, mut bitmaps) = open_or_new(&dir).map_err(|e| e.to_string())?;
    project::import_original(&dir, &mut project, &mut bitmaps, id, Path::new(file)).map_err(|e| e.to_string())?;
    if kind != AssetKind::Photo {
        project.set_kind(id, kind).map_err(|e| e.to_string())?;
    }
    let bitmap = bitmaps.get(id).expect("it was just put in");
    println!("imported {id}: {} × {} px from {file}", bitmap.width, bitmap.height);
    project.save(&dir).map_err(|e| e.to_string())
}

fn cut(argv: &[String]) -> Result<(), String> {
    let parsed = parse(argv)?;
    let [dir, id, image, mask] = parsed.positional(4, 4)? else { unreachable!("four") };
    let dir = PathBuf::from(dir);
    let (mut project, mut bitmaps) = Project::open(&dir).map_err(|e| e.to_string())?;
    project::cut_out(&dir, &mut project, &mut bitmaps, id, image, mask).map_err(|e| e.to_string())?;
    println!("cut {id} out of {image} by {mask}");
    project.save(&dir).map_err(|e| e.to_string())
}

fn crop(argv: &[String]) -> Result<(), String> {
    let parsed = parse(argv)?;
    let [dir, id, image, x, y, width, height] = parsed.positional(7, 7)? else { unreachable!("seven") };
    let dir = PathBuf::from(dir);
    let (mut project, mut bitmaps) = Project::open(&dir).map_err(|e| e.to_string())?;
    let number = |value: &str| value.parse::<u32>().map_err(|_| format!("{value:?} is not a number of pixels"));
    project::crop(&dir, &mut project, &mut bitmaps, id, image, number(x)?, number(y)?, number(width)?, number(height)?).map_err(|e| e.to_string())?;
    println!("cropped {id} out of {image}");
    project.save(&dir).map_err(|e| e.to_string())
}

fn segment_it(argv: &[String]) -> Result<(), String> {
    let parsed = parse(argv)?;
    let [dir, image, id] = parsed.positional(3, 3)? else { unreachable!("three") };
    let dir = PathBuf::from(dir);
    let (mut project, mut bitmaps) = Project::open(&dir).map_err(|e| e.to_string())?;
    let subject = parsed.set.contains("--subject");
    let tolerance = parsed.number("--tolerance", 0.1)?;
    let mut by: Option<Box<dyn segment::Segmenter>> = None;
    if let Some(color) = parsed.one.get("--key") {
        let color = super::colour::rgba(color).map_err(|why| format!("--key: {why}"))?;
        by = Some(Box::new(segment::Key { color: [color[0], color[1], color[2]], tolerance, subject }));
    }
    if let Some(at) = parsed.one.get("--wand") {
        let (x, y) = at.split_once(',').ok_or("--wand needs <x>,<y>")?;
        let number = |value: &str| value.parse::<u32>().map_err(|_| format!("--wand needs pixels, not {value:?}"));
        by = Some(Box::new(segment::Wand { x: number(x)?, y: number(y)?, tolerance, subject }));
    }
    if let Some(mask) = parsed.one.get("--mask") {
        let mask = bitmaps.get(mask).ok_or_else(|| format!("there is no asset {mask} to use as a mask"))?.clone();
        by = Some(Box::new(segment::Supplied(mask)));
    }
    if let Some(program) = parsed.one.get("--tool") {
        by = Some(Box::new(segment::External { program: program.clone(), args: parsed.every.get("--arg").cloned().unwrap_or_default() }));
    }
    let mut by = by.ok_or_else(|| format!("segment needs one of --key <color>, --wand <x>,<y>, --mask <asset>, --tool <program>\n{USAGE}"))?;
    let how = segment::Refine {
        shrink: parsed.number("--shrink", 0.0)?,
        feather: parsed.number("--feather", 0.0)?,
        threshold: match parsed.one.get("--threshold") {
            Some(value) => Some(value.parse().map_err(|_| format!("--threshold needs a number, not {value:?}"))?),
            None => None,
        },
        defringe: parsed.set.contains("--defringe"),
    };
    segment::segment(&dir, &mut project, &mut bitmaps, image, &format!("{id}-mask"), id, by.as_mut(), parsed.one.get("--hint").map(String::as_str).unwrap_or(""), &how).map_err(|e| e.to_string())?;
    println!("cut {id} out of {image}; its mask is {id}-mask");
    project.save(&dir).map_err(|e| e.to_string())
}

fn version(argv: &[String]) -> Result<(), String> {
    let parsed = parse(argv)?;
    let [dir] = parsed.positional(1, 1)? else { unreachable!("one") };
    let dir = PathBuf::from(dir);
    if parsed.set.contains("--list") {
        for version in Project::versions(&dir).map_err(|e| e.to_string())? {
            println!("{}  {}", version.id, version.note);
        }
        return Ok(());
    }
    if let Some(id) = parsed.one.get("--restore") {
        let (mut project, _) = Project::open(&dir).map_err(|e| e.to_string())?;
        let kept = project.restore_version(&dir, id).map_err(|e| e.to_string())?;
        println!("came back to {id}; what was there is kept as {}", kept.id);
        return Ok(());
    }
    // Kept with its note: `--save --note "<text>"`, or `--save "<text>"` as in a render.
    let note = parsed.one.get("--note").or_else(|| parsed.one.get("--save")).ok_or("version needs --list, --save --note \"<text>\", or --restore <id>")?;
    let (project, _) = Project::open(&dir).map_err(|e| e.to_string())?;
    let kept = project.save_version(&dir, note).map_err(|e| e.to_string())?;
    println!("kept version {} ({note})", kept.id);
    Ok(())
}

fn patch_it(argv: &[String]) -> Result<(), String> {
    let parsed = parse(argv)?;
    let [dir, file] = parsed.positional(2, 2)? else { unreachable!("two") };
    let dir = PathBuf::from(dir);
    let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let given: Vec<serde_json::Value> = match serde_json::from_str(&text).map_err(|why| format!("{file}: {why}"))? {
        serde_json::Value::Array(items) => items,
        one => vec![one],
    };
    let (mut project, _) = Project::open(&dir).map_err(|e| e.to_string())?;
    let mut back = Vec::new();
    for one in given {
        // A change on its own, or one half of an edit: there `do` is a word, the kind of change, and here the change itself.
        let forward = one.get("do").filter(|done| done.is_object()).cloned().unwrap_or_else(|| one.clone());
        let change: patch::Change = serde_json::from_value(forward).map_err(|why| format!("not a change: {why}"))?;
        let edit = patch::plan(&project, change).map_err(|e| e.to_string())?;
        patch::apply(&mut project, &edit.forward).map_err(|e| e.to_string())?;
        println!("{}", edit.forward);
        back.push(serde_json::json!({ "do": edit.undo, "undo": edit.forward }));
    }
    project.save(&dir).map_err(|e| e.to_string())?;
    // What takes it all back, the last change first, for `patch` to be given again.
    back.reverse();
    let undo = Path::new(file).with_extension("undo.json");
    std::fs::write(&undo, serde_json::to_vec_pretty(&back).map_err(|why| why.to_string())?).map_err(|e| format!("writing {}: {e}", undo.display()))?;
    println!("what takes it back: {}", undo.display());
    Ok(())
}

fn diff(argv: &[String]) -> Result<(), String> {
    let parsed = parse(argv)?;
    let [dir, versions @ ..] = parsed.positional(1, 3)? else { unreachable!("one to three") };
    let dir = PathBuf::from(dir);
    let version = |id: &str| Project::open_version(&dir, id).map_err(|e| e.to_string());
    let now = || Project::open(&dir).map(|(project, _)| project).map_err(|e| e.to_string());
    let (was, now) = match versions {
        [a, b] => (version(a)?, version(b)?),
        [a] => (version(a)?, now()?),
        _ => {
            let last = Project::versions(&dir).map_err(|e| e.to_string())?.pop().ok_or("the project has no versions yet: keep one with `version --save`")?;
            (version(&last.id)?, now()?)
        }
    };
    let diff = patch::diff(&was, &now).map_err(|e| e.to_string())?;
    if diff.edits.is_empty() && diff.elsewhere.is_empty() {
        println!("no difference");
    } else {
        print!("{diff}");
    }
    Ok(())
}

fn analyse_it(argv: &[String]) -> Result<(), String> {
    let parsed = parse(argv)?;
    let [image] = parsed.positional(1, 1)? else { unreachable!("one") };
    let bitmap = project::decode(&std::fs::read(image).map_err(|e| format!("{image}: {e}"))?).map_err(|problem| format!("{image}: {problem}"))?;
    println!("{}", analyse::analyse(&bitmap));
    Ok(())
}

fn make_plan(argv: &[String]) -> Result<(), String> {
    let parsed = parse(argv)?;
    let [image] = parsed.positional(1, 1)? else { unreachable!("one") };
    let out = PathBuf::from(parsed.one.get("--out").ok_or("missing --out <project-dir>")?);
    let reference = project::decode(&std::fs::read(image).map_err(|e| format!("{image}: {e}"))?).map_err(|problem| format!("{image}: {problem}"))?;
    let (mut project, mut bitmaps) = open_or_new(&out).map_err(|e| e.to_string())?;
    // Each picture goes in as an original, and is known to the plan by its id.
    let mut photos = Vec::new();
    let mut ids = Vec::new();
    for with in parsed.every.get("--with").into_iter().flatten() {
        let (id, file) = with.split_once('=').ok_or_else(|| format!("--with needs <id>=<file>, not {with:?}"))?;
        let bitmap = project::decode(&std::fs::read(file).map_err(|e| format!("{file}: {e}"))?).map_err(|problem| format!("{file}: {problem}"))?;
        if project.asset(id).is_none() {
            project::import_original(&out, &mut project, &mut bitmaps, id, Path::new(file)).map_err(|e| e.to_string())?;
        }
        photos.push((id.to_owned(), bitmap.width, bitmap.height));
        ids.push(id.to_owned());
    }
    let plan = plan::collage(&analyse::analyse(&reference), &photos);
    std::fs::create_dir_all(&out).map_err(|e| format!("creating {}: {e}", out.display()))?;
    std::fs::write(out.join("plan.json"), plan.to_json().map_err(|e| e.to_string())?).map_err(|e| format!("writing {}: {e}", out.join("plan.json").display()))?;
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    plan.build(&mut project, &ids).map_err(|e| e.to_string())?;
    project.save(&out).map_err(|e| e.to_string())?;
    println!("planned {} slots from {image} into {}", plan.slots.len(), out.display());
    Ok(())
}

fn review_it(argv: &[String]) -> Result<(), String> {
    let parsed = parse(argv)?;
    let [dir] = parsed.positional(1, 1)? else { unreachable!("one") };
    let dir = PathBuf::from(dir);
    let against = parsed.one.get("--against").ok_or("review needs --against <image>")?;
    let reference = project::decode(&std::fs::read(against).map_err(|e| format!("{against}: {e}"))?).map_err(|problem| format!("{against}: {problem}"))?;
    let (project, bitmaps) = Project::open(&dir).map_err(|e| e.to_string())?;
    let sheet = sheets(&project).map_err(|e| e.to_string())?.remove(0);
    // The first sheet, read at about the size the reference is read at.
    let scale = 96.0 / sheet.width.max(sheet.height);
    let (png, _) = render::sheet_png(&project, &bitmaps, &sheet, scale, &PaintOptions::default(), Some(render::WHITE)).map_err(|e| e.to_string())?;
    let made = Bitmap::decode_png(&png).map_err(|problem| format!("the sheet as read: {problem}"))?;
    let (made, reference) = (analyse::analyse(&made), analyse::analyse(&reference));
    println!("{}", review::review(&made, &reference));
    if let Some(file) = parsed.one.get("--advise") {
        let changes = review::advise(&project, &made, &reference);
        let text = changes.iter().map(|change| serde_json::to_string(change).unwrap_or_default()).collect::<Vec<_>>().join(",\n");
        std::fs::write(file, format!("[\n{text}\n]")).map_err(|e| format!("writing {file}: {e}"))?;
        println!("{} change(s) that move the document toward the reference: {file}", changes.len());
    }
    Ok(())
}

/// Runs the command in `argv`. What goes wrong is said in one line.
pub(crate) fn run(argv: &[String]) -> Result<(), String> {
    match argv.first().map(String::as_str) {
        None => Err(USAGE.to_owned()),
        Some("preset") => preset(&argv[1..]),
        Some("import") => import(&argv[1..]),
        Some("cut") => cut(&argv[1..]),
        Some("crop") => crop(&argv[1..]),
        Some("segment") => segment_it(&argv[1..]),
        Some("version") => version(&argv[1..]),
        Some("patch") => patch_it(&argv[1..]),
        Some("diff") => diff(&argv[1..]),
        Some("analyse") => analyse_it(&argv[1..]),
        Some("plan") => make_plan(&argv[1..]),
        Some("review") => review_it(&argv[1..]),
        _ => draw(argv),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hybrid::asset::Bitmap;
    use crate::hybrid::model::{Content, Fit, Object, Page, Picture};
    use crate::hybrid::project::{ASSET_DIR, import_original, scratch};

    /// A saved project of one page, a red 4 × 4 image on it.
    fn saved(name: &str) -> PathBuf {
        let dir = scratch(name);
        let mut red = Bitmap::new(4, 4);
        for px in red.rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&[255, 0, 0, 255]);
        }
        let source = dir.join("source.png");
        std::fs::write(&source, red.encode_png().unwrap()).unwrap();
        let mut project = Project::new("Sheet");
        let mut bitmaps = Bitmaps::default();
        import_original(&dir, &mut project, &mut bitmaps, "red", &source).unwrap();
        let mut page = Page::new("p1", 40.0, 30.0);
        page.objects.push(Object::new("it", Content::Image(Picture { asset: "red".into(), fit: Fit::Stretch })).at(0.0, 0.0, 20.0, 15.0));
        project.pages.push(page);
        project.save(&dir).unwrap();
        dir
    }

    fn argv(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    /// The path of `dir`, or of `name` in it, as the command line takes it.
    fn at(dir: &Path, name: &str) -> String {
        (if name.is_empty() { dir.to_path_buf() } else { dir.join(name) }).to_str().unwrap().to_owned()
    }

    #[test]
    fn a_project_is_rendered_to_png_and_pdf() {
        let dir = saved("cli-both");
        let out = dir.join("out");
        run(&argv(&[&at(&dir, ""), "--out", &at(&out, ""), "--scale", "1"])).unwrap();
        let png = std::fs::read(out.join("Sheet-p1.png")).unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        assert!(std::fs::read(out.join("Sheet.pdf")).unwrap().starts_with(b"%PDF"));
        assert_eq!(Bitmap::decode_png(&png).unwrap().width, 40);
    }

    #[test]
    fn emit_picks_what_is_written() {
        let dir = saved("cli-pdf");
        let out = dir.join("out");
        run(&argv(&[&at(&dir, ""), "--out", &at(&out, ""), "--emit", "pdf"])).unwrap();
        assert!(out.join("Sheet.pdf").is_file());
        assert!(!out.join("Sheet-p1.png").exists());

        let out = dir.join("png");
        run(&argv(&[&at(&dir, ""), "--out", &at(&out, ""), "--emit", "png", "--scale", "2"])).unwrap();
        assert_eq!(out.read_dir().unwrap().count(), 1);
        assert!(out.join("Sheet-p1.png").is_file());
    }

    #[test]
    fn a_jpeg_a_guided_proof_and_a_pdf_for_print_are_written_when_asked() {
        let dir = saved("cli-kinds");
        // With a bleed the trim box is a line inside the proof, not on its edge. Drawn at twice the size, its half point falls half on one pixel and half on the next.
        let (mut project, _) = Project::open(&dir).unwrap();
        project.pages[0].bleed = 2.0;
        project.save(&dir).unwrap();
        let out = dir.join("all");
        run(&argv(&[&at(&dir, ""), "--out", &at(&out, ""), "--emit", "all", "--scale", "2", "--guides", "--pdfx"])).unwrap();
        let jpg = std::fs::read(out.join("Sheet-p1.jpg")).unwrap();
        assert!(jpg.starts_with(&[0xff, 0xd8, 0xff]) && jpg.ends_with(&[0xff, 0xd9]));
        let pdf = String::from_utf8_lossy(&std::fs::read(out.join("Sheet.pdf")).unwrap()).into_owned();
        assert!(pdf.contains("/GTS_PDFX4") && pdf.contains("%PDF-1.6"), "not PDF/X-4");
        // With the guides the trim box is drawn on the proof: a line of its colour, cyan, half over the paper, is in the PNG.
        let png = Bitmap::decode_png(&std::fs::read(out.join("Sheet-p1.png")).unwrap()).unwrap();
        // The line of the trim box, cyan, half covered: blue far above red.
        assert!(png.rgba.chunks_exact(4).any(|px| px[2] > 240 && px[1] > 180 && px[2] - px[0] > 90), "no guide drawn");

        assert_eq!(out.read_dir().unwrap().count(), 3);
    }

    #[test]
    fn a_bad_call_says_how_to_call() {
        assert!(run(&argv(&[])).unwrap_err().contains("usage"));
        assert!(run(&argv(&["nowhere"])).unwrap_err().contains("missing --out"));
        assert!(run(&argv(&["nowhere", "--out", "o", "--emit", "gif"])).unwrap_err().contains("expected png|pdf|jpeg|both|all"));
        assert!(run(&argv(&["nowhere", "--out", "o", "--scale", "big"])).unwrap_err().contains("--scale needs a number"));
        assert!(run(&argv(&["nowhere", "--out", "o", "--wat"])).unwrap_err().contains("unrecognized argument"));
        assert!(run(&argv(&["nowhere", "--out", "o", "--scale"])).unwrap_err().contains("--scale needs a value"));
        assert!(run(&argv(&["version"])).unwrap_err().contains("argument(s) were given"));
        assert!(run(&argv(&["preset", "--list"])).is_ok());
    }

    #[test]
    fn the_output_is_named_after_the_project() {
        let dir = saved("cli-name");
        let mut project = Project::new("Книга/одна");
        assert_eq!(file_name(&project, &dir), "Книга_одна");
        project.name = String::new();
        assert_eq!(file_name(&project, &dir), dir.file_name().unwrap().to_str().unwrap());
        project.name = "///".into();
        assert_eq!(file_name(&project, &dir), "document");
    }

    /// A picture of a red square in the upper left of a blue field, 40 × 40, written to `dir` as a PNG.
    fn on_blue(dir: &Path, name: &str) -> PathBuf {
        let mut bitmap = Bitmap::new(40, 40);
        for (index, px) in bitmap.rgba.chunks_exact_mut(4).enumerate() {
            let (x, y) = (index as u32 % 40, index as u32 / 40);
            px.copy_from_slice(&if (6..24).contains(&x) && (6..24).contains(&y) { [230, 30, 30, 255] } else { [20, 30, 200, 255] });
        }
        let file = dir.join(name);
        std::fs::write(&file, bitmap.encode_png().unwrap()).unwrap();
        file
    }

    #[test]
    fn a_document_is_started_filled_cut_out_changed_kept_and_set_beside_its_reference() {
        let root = scratch("cli-road");
        let dir = root.join("collage");
        // Started from a preset, and filled with a picture.
        run(&argv(&["preset", "collage", "--out", &at(&dir, "")])).unwrap();
        let shot = on_blue(&root, "shot.png");
        run(&argv(&["import", &at(&dir, ""), "shot", &at(&shot, "")])).unwrap();
        let (project, bitmaps) = Project::open(&dir).unwrap();
        assert_eq!((project.asset("shot").unwrap().kind, bitmaps.get("shot").unwrap().width), (AssetKind::Photo, 40));
        // Cut out by a key: the blue field goes, and the mask is kept as an asset of its own.
        run(&argv(&["segment", &at(&dir, ""), "shot", "subject", "--key", "#141ec8", "--tolerance", "0.05", "--shrink", "1", "--defringe"])).unwrap();
        let (project, bitmaps) = Project::open(&dir).unwrap();
        let cut = bitmaps.get("subject").unwrap();
        let alpha = |bitmap: &Bitmap, x: u32, y: u32| bitmap.rgba[((y * bitmap.width + x) * 4 + 3) as usize];
        assert_eq!((alpha(cut, 14, 14), alpha(cut, 2, 2)), (255, 0));
        assert_eq!(project.asset("subject-mask").unwrap().kind, AssetKind::Mask);
        assert!(dir.join(ASSET_DIR).join("subject-mask.png").is_file());

        // Changed by a patch, and taken back by what was written for that.
        let changes = root.join("changes.json");
        std::fs::write(&changes, r#"{"do":"add","to":"p1","object":{"id":"subject","kind":"image","asset":"subject","x":60,"y":120,"width":180,"height":180}}"#).unwrap();
        run(&argv(&["patch", &at(&dir, ""), &at(&changes, "")])).unwrap();
        assert_eq!(Project::open(&dir).unwrap().0.pages[0].objects[0].x, 60.0);
        let undo = root.join("changes.undo.json");
        assert!(undo.is_file());
        run(&argv(&["patch", &at(&dir, ""), &at(&undo, "")])).unwrap();
        assert!(Project::open(&dir).unwrap().0.pages[0].objects.is_empty());

        // Kept in versions, changed, and the difference read against the version.
        run(&argv(&["version", &at(&dir, ""), "--save", "--note", "the first"])).unwrap();
        assert!(Project::versions(&dir).unwrap().len() == 1);
        std::fs::write(&changes, r#"{"do":"add","to":"p1","object":{"id":"subject","kind":"image","asset":"subject","x":60,"y":120,"width":180,"height":180}}"#).unwrap();
        run(&argv(&["patch", &at(&dir, ""), &at(&changes, "")])).unwrap();
        let (now, _) = Project::open(&dir).unwrap();
        assert_eq!(patch::diff(&Project::open_version(&dir, &Project::versions(&dir).unwrap()[0].id).unwrap(), &now).unwrap().to_string(), "add subject to p1\n");
    }

    #[test]
    fn a_plan_is_made_from_a_reference_and_reviewed_against_it() {
        let root = scratch("cli-plan");
        let reference = on_blue(&root, "reference.png");
        let dir = root.join("planned");
        let shot = on_blue(&root, "shot.png");
        run(&argv(&["plan", &at(&reference, ""), "--out", &at(&dir, ""), "--with", &format!("portrait={}", shot.display())])).unwrap();
        let (project, _) = Project::open(&dir).unwrap();
        let ids: Vec<&str> = project.pages[0].objects.iter().map(|object| object.id.as_str()).collect();
        assert_eq!(ids, ["subject", "title", "caption"], "{project:?}");
        assert!(dir.join("plan.json").is_file());
        // What the picture holds is written out, and the document is set beside its reference.
        run(&argv(&["analyse", &at(&reference, "")])).unwrap();
        let advise = root.join("advise.json");
        run(&argv(&["review", &at(&dir, ""), "--against", &at(&reference, ""), "--advise", &at(&advise, "")])).unwrap();
        assert!(advise.is_file());
        // A call that is not whole says what is missing.
        assert!(run(&argv(&["review", &at(&dir, "")])).unwrap_err().contains("--against"));
        assert!(run(&argv(&["segment", &at(&dir, ""), "portrait", "x"])).unwrap_err().contains("segment needs one of"));
        assert!(run(&argv(&["import", &at(&dir, ""), "odd", &at(&shot, ""), "--kind", "nope"])).unwrap_err().contains("expected photo|"));
    }
}
