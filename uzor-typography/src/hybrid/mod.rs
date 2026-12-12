//! Hybrid layout: an editable document of freely placed objects — images,
//! text frames, vector shapes and groups — that one painter draws onto any
//! [`uzor::render::RenderContext`], so a PNG proof and the PDF page cannot
//! part ways.
//!
//! The document is plain data ([`Project`]) in JSON. An agent reads it,
//! changes one object by its id and renders again. Source images are never
//! rewritten: a cut-out or a crop is another asset that names the original
//! it came from, and the original's [`Policy`] says whether that may be made.
//!
//! Every length is in points (`1 pt = 1/72 in`; [`mm`] converts). A project
//! directory is a `project.json` and one PNG per asset under `assets/`:
//!
//! ```json
//! {
//!   "version": 1,
//!   "name": "Collage",
//!   "assets": [
//!     { "id": "portrait", "sha256": "…", "width": 1200, "height": 1600,
//!       "policy": { "allow_masking": true } },
//!     { "id": "portrait-cut", "sha256": "…", "width": 1200, "height": 1600,
//!       "derived": { "from": "portrait", "method": "cutout" } }
//!   ],
//!   "pages": [
//!     { "id": "p1", "width": 595.28, "height": 841.89, "bleed": 8.5, "background": "#fff8f2",
//!       "objects": [
//!         { "id": "photo", "kind": "image", "asset": "portrait-cut",
//!           "x": 60, "y": 90, "width": 180, "height": 240,
//!           "transform": { "rotation": -4 },
//!           "shadow": { "color": "#0000002e", "x": 0.8, "y": 1.2 } },
//!         { "id": "title", "kind": "text", "text": "Заголовок\n\nПодзаголовок",
//!           "style": { "family": "source_serif_4", "size": 18, "hyphen": "russian" },
//!           "x": 40, "y": 40, "width": 500, "height": 60 },
//!         { "id": "rule", "kind": "shape", "path": "M0 0 H10 V10 H0 Z", "viewbox": [10, 10],
//!           "fill": "#1a1a1a", "x": 40, "y": 84, "width": 60, "height": 1.2 }
//!       ] }
//!   ],
//!   "spreads": []
//! }
//! ```
//!
//! ```no_run
//! use std::path::Path;
//!
//! use uzor_typography::hybrid::{self, PaintOptions, preflight, render};
//!
//! # fn main() -> Result<(), hybrid::Error> {
//! let (project, bitmaps) = hybrid::Project::open(Path::new("collage"))?;
//! let report = preflight::check(&project, &bitmaps, preflight::TARGET_PPI)?;
//! let sheets = hybrid::sheets(&project)?;
//! for sheet in &sheets {
//!     let (png, _) = render::sheet_png(&project, &bitmaps, sheet, 2.0, &PaintOptions::default(), Some(render::WHITE))?;
//!     std::fs::write(format!("out/{}.png", sheet.id), png)?;
//! }
//! let (pdf, _) = render::pdf(&project, &bitmaps, &sheets, &PaintOptions::default())?;
//! # let _ = (report, pdf);
//! # Ok(())
//! # }
//! ```

mod colour;
pub(crate) mod cli;
pub mod asset;
pub mod error;
pub mod model;
pub mod paint;
pub mod path;
pub mod preflight;
pub mod project;
pub mod render;
mod sha256;

pub use asset::{Bitmap, Bitmaps};
pub use error::Error;
pub use model::{
    Align, Asset, Content, Derived, Family, Fit, FORMAT_VERSION, Frame, GroupContent, Hyphen, Method, MM, Object, Page, Picture,
    Policy, Project, ShapeContent, Sheet, SheetPage, Spread, Stroke, Shadow, TextContent, TextStyle, Transform, find, find_mut, mm,
    sheets,
};
pub use paint::{PaintOptions, PaintReport, paint_page, paint_sheet};
pub use preflight::{Issue, IssueKind, Preflight, TARGET_PPI};
pub use project::{crop, cut_out, import_original, register_generated, ASSET_DIR, PROJECT_FILE};
pub use render::{pdf, sheet_png, WHITE};
