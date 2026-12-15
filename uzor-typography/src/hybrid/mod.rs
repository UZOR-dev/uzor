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
//! What an object may carry beyond where it sits:
//!
//! * [`Mask`]: an asset's alpha, a vector path, or a gradient, on an image
//!   and on anything else alike.
//! * [`Outline`]s along the edge — outside it or inside, clean or rough —
//!   and [`Shadow`]s: sharp or soft, behind or inside, each its own or the
//!   document's one light ([`Project::light`], [`Object::lit`]).
//! * A [`Texture`] laid over it, and a [`ClipPath`].
//! * A `cell` on the [`Grid`] of its page, spread or group, instead of a
//!   frame of its own.
//! * [`Content::Adjustment`]: an object that draws nothing and changes the
//!   colour of the images under it.
//!
//! Text ([`TextContent`]) flows around the contours of the objects it names
//! in `wrap`, stays out of the rectangles of its `exclude`, and goes on into
//! the frames of a chain through `next`. [`text`] holds those three parts
//! on their own: [`text::markup`], [`text::silhouette`] and [`text::flow`].
//!
//! A page starts from a [`Master`]; a page object with the id of one of the
//! master's objects is that one, changed on that page.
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

mod adjust;
pub mod analyse;
pub mod asset;
pub(crate) mod cli;
mod colour;
pub mod error;
pub mod model;
pub mod paint;
pub mod frame_map;
pub mod patch;
pub mod path;
pub mod plan;
pub mod preflight;
pub mod presets;
pub mod profile;
pub mod project;
mod raster;
pub mod render;
pub mod review;
pub mod segment;
mod sha256;
pub mod text;
mod texture;
pub mod versions;

/// The acceptance tests of the hybrid layout: the collage, the book spread,
/// and the document changed by what a review of its proof says.
#[cfg(test)]
mod acceptance;

pub use asset::{Bitmap, Bitmaps};
pub use error::Error;
pub use model::{
    Align, Adjustment, Asset, AssetKind, Blend, ClipPath, Content, Derived, Family, Fit, FORMAT_VERSION, Frame, GradientMask, Grid,
    GroupContent, Hyphen, Levels, Mask, MM, Master, Method, Object, Original, Outline, Page, Picture, Policy, Project, ShapeContent,
    Sheet, SheetPage, SheetSpine, Spread, Shadow, Stroke, Style, TextContent, TextStyle, Texture, TextureSource, Transform, WrapShape,
    find, find_mut, mm, sheets, spine_of,
};
pub use paint::{FrameId, FrameOwner, FrameResolver, PaintOptions, PaintReport, paint_page, paint_sheet, paint_sheet_with};
pub use preflight::{Issue, IssueKind, Preflight, TARGET_PPI};
pub use project::{crop, cut_out, import_original, register_generated, ASSET_DIR, ORIGINAL_DIR, PROJECT_FILE};
pub use segment::{External, Key, Refine, Segmenter, Supplied, Wand, defringe, refine, segment};
pub use render::{PdfXOptions, pdf, pdf_x, sheet_jpeg, sheet_png, WHITE};
pub use patch::{Change, Diff, Edit, History};
pub use versions::{VERSIONS_DIR, Version};
pub use analyse::{Analysis, Zone, analyse, light_words};
pub use plan::{Holds, Plan, Slot, collage, shadow_of};
pub use presets::{BUILT_IN, PRESETS_DIR, Kept};
pub use review::{Review, advise, compare, review};
pub use project::decode;

pub use text::{flow, markup, silhouette};
