//! `uzor-typography hybrid <project-dir>`: render a hybrid layout project.

use std::path::{Path, PathBuf};

use super::model::{Project, sheets};
use super::paint::PaintOptions;
use super::{preflight, render};

const USAGE: &str = "usage: uzor-typography hybrid <project-dir> --out <dir> [--emit png|pdf|both] [--scale 2] \
                     [--ppi 300] [--references]";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Emit {
    Png,
    Pdf,
    Both,
}

fn number(argv: &mut std::slice::Iter<'_, String>, flag: &str) -> Result<f64, String> {
    let value = argv.next().ok_or_else(|| format!("{flag} needs a number"))?;
    value.parse().map_err(|_| format!("{flag} needs a number, not {value:?}"))
}

/// Renders the project in `argv`'s directory into `--out`. What preflight
/// finds is printed as `WARN` lines; the sheets are written all the same.
pub(crate) fn run(argv: &[String]) -> Result<(), String> {
    let mut project_dir = None;
    let mut out = None;
    let mut emit = Emit::Both;
    let mut scale = 2.0;
    let mut ppi = preflight::TARGET_PPI;
    let mut options = PaintOptions::default();
    let mut args = argv.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--out" => out = Some(PathBuf::from(args.next().ok_or("--out needs a directory")?)),
            "--scale" => scale = number(&mut args, "--scale")?,
            "--ppi" => ppi = number(&mut args, "--ppi")?,
            "--references" => options.show_reference = true,
            "--emit" => {
                emit = match args.next().map(String::as_str) {
                    Some("png") => Emit::Png,
                    Some("pdf") => Emit::Pdf,
                    Some("both") => Emit::Both,
                    Some(other) => return Err(format!("bad --emit value {other:?} (expected png|pdf|both)")),
                    None => return Err("--emit needs a value".into()),
                }
            }
            other if !other.starts_with("--") && project_dir.is_none() => project_dir = Some(PathBuf::from(other)),
            other => return Err(format!("unrecognized argument {other:?}\n{USAGE}")),
        }
    }
    let project_dir = project_dir.ok_or(USAGE.to_owned())?;
    let out = out.ok_or("missing --out <dir>")?;

    let (project, bitmaps) = Project::open(&project_dir).map_err(|e| e.to_string())?;
    let sheets = sheets(&project).map_err(|e| e.to_string())?;
    let report = preflight::check(&project, &bitmaps, ppi).map_err(|e| e.to_string())?;
    for line in report.to_string().lines() {
        println!("WARN {line}");
    }

    std::fs::create_dir_all(&out).map_err(|e| format!("creating {}: {e}", out.display()))?;
    let mut written = Vec::new();
    let name = file_name(&project, &project_dir);
    if emit != Emit::Pdf {
        for sheet in &sheets {
            let (bytes, _) = render::sheet_png(&project, &bitmaps, sheet, scale, &options, Some(render::WHITE))
                .map_err(|e| format!("sheet {}: {e}", sheet.id))?;
            write(&out.join(format!("{name}-{}.png", sheet.id)), &bytes, &mut written)?;
        }
    }
    if emit != Emit::Png {
        let (bytes, _) = render::pdf(&project, &bitmaps, &sheets, &options).map_err(|e| e.to_string())?;
        write(&out.join(format!("{name}.pdf")), &bytes, &mut written)?;
    }
    for path in &written {
        println!("wrote {}", path.display());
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hybrid::asset::{Bitmap, Bitmaps};
    use crate::hybrid::model::{Content, Fit, Object, Page, Picture};
    use crate::hybrid::project::{import_original, scratch};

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

    #[test]
    fn a_project_is_rendered_to_png_and_pdf() {
        let dir = saved("cli-both");
        let out = dir.join("out");
        run(&argv(&[dir.to_str().unwrap(), "--out", out.to_str().unwrap(), "--scale", "1"])).unwrap();
        let png = std::fs::read(out.join("Sheet-p1.png")).unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        assert!(std::fs::read(out.join("Sheet.pdf")).unwrap().starts_with(b"%PDF"));
        assert_eq!(Bitmap::decode_png(&png).unwrap().width, 40);
    }

    #[test]
    fn emit_picks_what_is_written() {
        let dir = saved("cli-pdf");
        let out = dir.join("out");
        run(&argv(&[dir.to_str().unwrap(), "--out", out.to_str().unwrap(), "--emit", "pdf"])).unwrap();
        assert!(out.join("Sheet.pdf").is_file());
        assert!(!out.join("Sheet-p1.png").exists());

        let out = dir.join("png");
        run(&argv(&[dir.to_str().unwrap(), "--out", out.to_str().unwrap(), "--emit", "png", "--scale", "2"])).unwrap();
        assert_eq!(out.read_dir().unwrap().count(), 1);
        assert!(out.join("Sheet-p1.png").is_file());
    }

    #[test]
    fn a_bad_call_says_how_to_call() {
        assert!(run(&argv(&[])).unwrap_err().contains("usage"));
        assert!(run(&argv(&["nowhere"])).unwrap_err().contains("missing --out"));
        assert!(run(&argv(&["nowhere", "--out", "o", "--emit", "gif"])).unwrap_err().contains("expected png|pdf|both"));
        assert!(run(&argv(&["nowhere", "--out", "o", "--scale", "big"])).unwrap_err().contains("--scale needs a number"));
        assert!(run(&argv(&["nowhere", "--out", "o", "--wat"])).unwrap_err().contains("unrecognized argument"));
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
}
