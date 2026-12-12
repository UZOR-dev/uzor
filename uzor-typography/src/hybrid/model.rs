//! The document as data: a project of assets and pages, the spreads that join
//! pages, the masters behind them, and the objects on them.
//!
//! Everything here is owned plain data with `Serialize` and `Deserialize`, so
//! an agent reads a project, changes one object by its id and renders again.
//! A field this version does not know is an error when the project is read,
//! never something dropped in silence.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::colour;
use super::error::Error;

/// The layout of the project file. Bumped when a field changes its meaning.
pub const FORMAT_VERSION: u32 = 1;

/// How many points a millimetre is. Every length of a project is in points
/// (`1 pt = 1/72 in`, and an inch is 25.4 mm: `25.4 mm = 72 pt`).
pub const MM: f64 = 72.0 / 25.4;

/// `millimetres` in points.
pub fn mm(millimetres: f64) -> f64 {
    millimetres * MM
}

/// A document: its assets, its pages and the spreads that join them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    /// [`FORMAT_VERSION`]; anything else is refused.
    pub version: u32,
    #[serde(default)]
    pub name: String,
    /// The originals and what was made from them. A derived asset names the
    /// asset it was made from.
    #[serde(default)]
    pub assets: Vec<Asset>,
    /// In reading order. A spread stands where its first page does.
    #[serde(default)]
    pub pages: Vec<Page>,
    #[serde(default)]
    pub spreads: Vec<Spread>,
    /// What the pages that name one start from ([`Page::master`]).
    #[serde(default)]
    pub masters: Vec<Master>,
    /// The named styles. `{name}` at the start of a line, and `<name>`
    /// around a stretch of text, lay one over the frame's own style.
    #[serde(default)]
    pub styles: BTreeMap<String, Style>,
    /// The light of the whole document: what an object with `lit` set casts.
    /// One light is what keeps every shadow falling the same way.
    #[serde(default)]
    pub light: Vec<Shadow>,
}

/// One image file of the project.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub id: String,
    /// Lower-case hex SHA-256 of the file.
    pub sha256: String,
    pub width: u32,
    pub height: u32,
    /// `None` for an original.
    #[serde(default)]
    pub derived: Option<Derived>,
    /// What may be done to an original. A derived asset keeps the policy of
    /// the original it comes from.
    #[serde(default)]
    pub policy: Policy,
    /// What it is for. A derived asset keeps the kind of its original.
    #[serde(default)]
    pub kind: AssetKind,
    /// The ICC profile the pixels are in, by the name it gives itself.
    /// `None` is sRGB.
    #[serde(default)]
    pub profile: Option<String>,
    /// Where it came from: a file name, a tool, a model.
    #[serde(default)]
    pub source: Option<String>,
    /// The file as it came in, when the project's copy is not that file: a
    /// JPEG is kept whole, and decoded to a PNG to work on.
    #[serde(default)]
    pub original: Option<Original>,
}

/// What a file was before it came into the project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Original {
    /// Under the project's `originals/` directory.
    pub file: String,
    /// Lower-case hex SHA-256 of those bytes.
    pub sha256: String,
}

/// What an asset is for. A name for an agent to find things by: the
/// decorations of a collage are the assets and the objects marked so.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    #[default]
    Photo,
    Illustration,
    Texture,
    Decoration,
    Mask,
    /// The art direction a composition is made against.
    Reference,
}

/// How an asset was made from another one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Derived {
    pub from: String,
    pub method: Method,
}

/// The ways this version derives an asset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    /// The alpha of another image was applied as a mask.
    Cutout,
    /// A rectangle of the pixels.
    Crop,
    /// Made by a model or a tool, not by cutting the original.
    Generated,
    /// A mask made from the image's own pixels: where its subject is.
    Mask,

}

/// What may be done to an original. The original's own file is never rewritten
/// whatever the flags say: each of these allows a *derived* asset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    /// The original stays in the project as it came in.
    pub preserve_original: bool,
    pub allow_geometric_transform: bool,
    pub allow_masking: bool,
    pub allow_color_adjustments: bool,
    pub allow_generative_edit: bool,
}

impl Default for Policy {
    /// Crops and masks yes; colour changes and generative edits only when
    /// they are asked for.
    fn default() -> Self {
        Self {
            preserve_original: true,
            allow_geometric_transform: true,
            allow_masking: true,
            allow_color_adjustments: false,
            allow_generative_edit: false,
        }
    }
}

/// One page of the document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub id: String,
    /// The trim size, in points.
    pub width: f64,
    pub height: f64,
    /// On every side, in points.
    #[serde(default)]
    pub bleed: f64,
    /// On every side of the trim box, in points: the band a guillotine may
    /// shave a little. Text inside it is what preflight names.
    #[serde(default)]
    pub safe: f64,
    /// The paper, as a CSS hex colour. `None` leaves it transparent.
    #[serde(default)]
    pub background: Option<String>,
    /// A [`Project::masters`] id: what the page starts from.
    #[serde(default)]
    pub master: Option<String>,
    /// The grid its objects' `cell`s are read on.
    #[serde(default)]
    pub grid: Option<Grid>,
    /// The grain of the paper, over everything on the page.
    #[serde(default)]
    pub texture: Option<Texture>,
    /// Bottom first: the last object paints on top. An object with the id of
    /// one of the master's objects replaces it on this page.
    #[serde(default)]
    pub objects: Vec<Object>,
}

impl Page {
    /// A transparent page with nothing on it.
    pub fn new(id: impl Into<String>, width: f64, height: f64) -> Self {
        Self {
            id: id.into(),
            width,
            height,
            bleed: 0.0,
            safe: 0.0,
            background: None,
            master: None,
            grid: None,
            texture: None,
            objects: Vec::new(),
        }
    }
}

/// What the pages that name it start from. Its objects are under theirs; a
/// page object with the id of one of them is that one, changed on that page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Master {
    pub id: String,
    #[serde(default)]
    pub objects: Vec<Object>,
}

/// Two facing pages read as one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Spread {
    pub id: String,
    /// One or two page ids, left to right.
    pub pages: Vec<String>,
    /// Between the trim boxes of the pages, in points.
    #[serde(default)]
    pub gap: f64,
    /// Around the fold, in points: half of it on each page. Text inside it
    /// is what preflight names.
    #[serde(default)]
    pub spine: f64,
    #[serde(default)]
    pub master: Option<String>,
    /// The grid its objects' `cell`s are read on, over the trim boxes of its
    /// pages and the gap.
    #[serde(default)]
    pub grid: Option<Grid>,
    /// Placed in spread coordinates: the origin is the top-left corner of the
    /// first page's trim box. They may cross a page boundary.
    #[serde(default)]
    pub objects: Vec<Object>,
}

/// A grid of equal cells over a page, a spread or a group. An object's `cell`
/// says where it sits on it, instead of `x`, `y`, `width` and `height`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Grid {
    pub columns: u32,
    pub rows: u32,
    pub column_gap: f64,
    pub row_gap: f64,
    /// On every side.
    pub margin: f64,
}

impl Default for Grid {
    fn default() -> Self {
        Self { columns: 12, rows: 12, column_gap: 0.0, row_gap: 0.0, margin: 0.0 }
    }
}

impl Grid {
    /// The frame of the cell `(column, row, columns, rows)`, counted from
    /// zero, in a box of `width` × `height` points. `None` when the cell is
    /// not on the grid.
    pub fn frame(&self, width: f64, height: f64, cell: [u32; 4]) -> Option<Frame> {
        let [column, row, span_x, span_y] = cell;
        if column + span_x > self.columns || row + span_y > self.rows || span_x == 0 || span_y == 0 {
            return None;
        }
        let inner = (width - 2.0 * self.margin, height - 2.0 * self.margin);
        if inner.0 <= 0.0 || inner.1 <= 0.0 || self.columns == 0 || self.rows == 0 {
            return None;
        }
        let step = ((inner.0 + self.column_gap) / self.columns as f64, (inner.1 + self.row_gap) / self.rows as f64);
        let at = (self.margin + column as f64 * step.0, self.margin + row as f64 * step.1);
        Some(Frame::new(at.0, at.1, (span_x as f64 * step.0 - self.column_gap).max(0.0), (span_y as f64 * step.1 - self.row_gap).max(0.0)))
    }
}

/// A rectangle in points: where an object sits.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Default for Frame {
    fn default() -> Self {
        Self { x: 0.0, y: 0.0, width: 0.0, height: 0.0 }
    }
}

impl Frame {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }
}

/// How an object is turned and scaled inside its frame.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Transform {
    /// Clockwise, in degrees.
    pub rotation: f64,
    /// Negative flips.
    pub scale_x: f64,
    pub scale_y: f64,
    /// The fixed point of the rotation and the scale, as a fraction of the
    /// frame; `(0.5, 0.5)` is its centre.
    pub origin_x: f64,
    pub origin_y: f64,
}

impl Default for Transform {
    fn default() -> Self {
        Self { rotation: 0.0, scale_x: 1.0, scale_y: 1.0, origin_x: 0.5, origin_y: 0.5 }
    }
}

/// A line of `width` points around the object.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stroke {
    pub color: String,
    pub width: f64,
}

/// A copy of the object behind it, moved by `x` and `y` points. `blur` is
/// how far its edge spreads; 0 is sharp. An inner shadow is drawn inside the
/// object's edge instead. Either way `x` and `y` say where the light is:
/// `(0, 4)` is a light from above.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shadow {
    pub color: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub blur: f64,
    #[serde(default)]
    pub inner: bool,
}

impl Shadow {
    /// A sharp shadow.
    pub fn new(color: impl Into<String>, x: f64, y: f64) -> Self {
        Self { color: color.into(), x, y, blur: 0.0, inner: false }
    }

    /// A shadow whose edge spreads `blur` points.
    pub fn soft(color: impl Into<String>, x: f64, y: f64, blur: f64) -> Self {
        Self { blur, ..Self::new(color, x, y) }
    }
}

/// A band of `width` points along the object's edge. On a cut-out it follows
/// the alpha; on a shape, the path; on text, the letters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outline {
    pub width: f64,
    pub color: String,
    /// Inside the edge, over the object, instead of outside it.
    #[serde(default)]
    pub inside: bool,
    /// How far the band's far edge may wander, in points, as an edge cut
    /// from paper by hand does. 0 is a clean offset.
    #[serde(default)]
    pub roughness: f64,
}

/// SVG path data, in the coordinates of `viewbox`, stretched onto a frame
/// the way a shape is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipPath {
    pub path: String,
    #[serde(default)]
    pub viewbox: Option<(f64, f64)>,
}

/// A mask that lets more of the object through along a line: `stops` are
/// (where along the line, 0 to 1) and (how much shows, 0 to 1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GradientMask {
    /// In the frame's own points.
    pub from: (f64, f64),
    pub to: (f64, f64),
    pub stops: Vec<(f64, f64)>,
}

/// What clips an object. On an image the alpha of an asset is multiplied
/// into its pixels. On anything else the object is rasterized and the mask
/// multiplied into that, so every backend shows the same thing.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Mask {
    /// An asset's alpha, or its lightness where it has none.
    Asset(String),
    /// A vector path: clipped as a path, vector on every backend.
    Path(ClipPath),
    Gradient(GradientMask),
}

fn read_mask<'de, D>(deserializer: D) -> Result<Option<Mask>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize as _;
    use serde_json::Value;

    let Some(value) = Option::<Value>::deserialize(deserializer)? else { return Ok(None) };
    let mask = match &value {
        Value::String(id) => Mask::Asset(id.clone()),
        Value::Object(fields) if fields.contains_key("path") => Mask::Path(read_mask_part("a mask path", value)?),
        Value::Object(fields) if fields.contains_key("stops") => Mask::Gradient(read_mask_part("a gradient mask", value)?),
        Value::Object(_) => return Err(serde::de::Error::custom("a mask is an asset id, or an object with `path`, or one with gradient `stops`")),
        _ => return Err(serde::de::Error::custom("a mask is an asset id or an object")),
    };
    Ok(Some(mask))
}

fn read_mask_part<T: serde::de::DeserializeOwned, E: serde::de::Error>(what: &str, value: serde_json::Value) -> Result<T, E> {
    serde_json::from_value(value).map_err(|e| E::custom(format!("{what}: {e}")))
}

/// How a texture meets what it is laid over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Blend {
    Multiply,
    Screen,
    SoftLight,
    /// Laid over it with its own strength: what a page's paper grain is.
    #[default]
    Overlay,
}

/// What is laid over an object, or over a whole page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Texture {
    pub source: TextureSource,
    /// 0 to 1.
    #[serde(default = "one")]
    pub opacity: f64,
    #[serde(default)]
    pub mode: Blend,
    /// One repetition of it, in points. `None` stretches one over the
    /// whole object.
    #[serde(default)]
    pub tile: Option<(f64, f64)>,
}

impl Default for Texture {
    /// No grain at all, laid over.
    fn default() -> Self {
        Self { source: TextureSource::Grain { amount: 0.0, seed: 0 }, opacity: 1.0, mode: Blend::Overlay, tile: None }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextureSource {
    /// An image of the project.
    Asset(String),
    /// Speckle of light and dark, as paper has. `amount`, 0 to 1, is how
    /// strong it is; `seed` picks which speckle.
    Grain { amount: f64, #[serde(default)] seed: u64 },
    /// A screen of round dots, as print has. `spacing` is between the
    /// centres of the dots, in points; `angle` turns the screen.
    Halftone { spacing: f64, #[serde(default)] angle: f64 },
}

/// A change to the colour of the images it covers. It draws nothing of its
/// own. The original behind every image it changes has to allow colour
/// adjustments ([`Policy::allow_color_adjustments`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Adjustment {
    /// -1 is bluer, 1 is redder; 0 leaves the white balance.
    pub temperature: f64,
    /// -1 is greener, 1 is magenta.
    pub tint: f64,
    /// 1 is as photographed, 0 is grey.
    pub saturation: f64,
    /// 1 is as photographed, 0 is flat.
    pub contrast: f64,
    pub levels: Option<Levels>,
    /// A curve from black to white: (input, output), both 0 to 1, the
    /// inputs rising.
    pub curve: Vec<(f64, f64)>,
    /// The objects it changes, by id. `None`: every image under it in the
    /// same page, spread or group.
    pub targets: Option<Vec<String>>,
}

/// Black point, white point and midtone gamma, the points in 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Levels {
    pub black: f64,
    pub white: f64,
    pub gamma: f64,
}

impl Default for Adjustment {
    fn default() -> Self {
        Self { temperature: 0.0, tint: 0.0, saturation: 1.0, contrast: 1.0, levels: None, curve: Vec::new(), targets: None }
    }
}

/// The contour text keeps clear of on an object it is told to wrap around.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WrapShape {
    /// The frame, whatever the image shows.
    Rect,
    /// The alpha of its image: the cut-out's own edge.
    Alpha,
    /// Its own vector path, or its clip path.
    Path,
}

/// One object of a page: what it shows, where, and how it is drawn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Object {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// From the top-left corner of the page (or spread, or group) to this
    /// object's own. Left alone when the object sits on a `cell`.
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
    #[serde(default)]
    pub transform: Transform,
    /// 0 to 1.
    #[serde(default = "one")]
    pub opacity: f64,
    #[serde(default = "yes")]
    pub visible: bool,
    /// A locked object is still drawn; an editor leaves it where it is.
    #[serde(default)]
    pub locked: bool,
    /// An image whose alpha clips this object.
    #[serde(default, deserialize_with = "read_mask")]
    pub mask: Option<Mask>,
    #[serde(default)]
    pub stroke: Option<Stroke>,
    /// A shadow behind the object, or inside its edge when it says `inner`.
    #[serde(default)]
    pub shadow: Option<Shadow>,
    /// More shadows: a contact shadow under a soft one.
    #[serde(default)]
    pub shadows: Vec<Shadow>,
    /// Casts the document's light ([`Project::light`]).
    #[serde(default)]
    pub lit: bool,
    /// Bands along the edge, outside it or inside; the widest is drawn first.
    #[serde(default)]
    pub outlines: Vec<Outline>,
    /// A vector path that clips the object, on every backend the same way.
    #[serde(default)]
    pub clip: Option<ClipPath>,
    /// What is laid over the object.
    #[serde(default)]
    pub texture: Option<Texture>,
    /// For an agent to find it by: `subject`, `decoration`, `title`.
    #[serde(default)]
    pub tags: Vec<String>,
    /// `(column, row, columns, rows)` on the container's grid, instead of
    /// `x`, `y`, `width` and `height`.
    #[serde(default)]
    pub cell: Option<[u32; 4]>,
    /// What text keeps clear of on this object, when a text object names it
    /// in its `wrap`. `None` takes the first that applies: the alpha of a
    /// cut-out, the path of a shape, the frame of anything else.
    #[serde(default)]
    pub contour: Option<WrapShape>,
    #[serde(flatten)]
    pub content: Content,
}

impl Object {
    /// The object `content` shows, at the origin, untransformed.
    pub fn new(id: impl Into<String>, content: Content) -> Self {
        Self {
            id: id.into(),
            name: String::new(),
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            transform: Transform::default(),
            opacity: 1.0,
            visible: true,
            locked: false,
            mask: None,
            stroke: None,
            shadow: None,
            shadows: Vec::new(),
            lit: false,
            outlines: Vec::new(),
            clip: None,
            texture: None,
            tags: Vec::new(),
            cell: None,
            contour: None,
            content,
        }
    }

    /// Where the object sits.
    pub fn frame(&self) -> Frame {
        Frame::new(self.x, self.y, self.width, self.height)
    }

    /// Where the object sits on a box of `size` points: its cell of `grid`
    /// when it has one, else its own frame.
    pub fn frame_on(&self, grid: Option<&Grid>, size: (f64, f64)) -> Frame {
        match (grid, self.cell) {
            (Some(grid), Some(cell)) => grid.frame(size.0, size.1, cell).unwrap_or_else(|| self.frame()),
            _ => self.frame(),
        }
    }

    /// Moves the object to `frame`.
    pub fn place(&mut self, frame: Frame) {
        (self.x, self.y, self.width, self.height) = (frame.x, frame.y, frame.width, frame.height);
    }

    /// In a frame of `width` × `height` points at (`x`, `y`).
    pub fn at(mut self, x: f64, y: f64, width: f64, height: f64) -> Self {
        self.place(Frame::new(x, y, width, height));
        self
    }

    /// The asset this object shows, when it shows one.
    pub fn asset(&self) -> Option<&str> {
        match &self.content {
            Content::Image(picture) | Content::Reference(picture) => Some(&picture.asset),
            _ => None,
        }
    }

    /// Every shadow the object casts, behind it or inside it: its own, then
    /// the document's `light` when it is `lit`.
    pub fn shadows<'a>(&'a self, light: &'a [Shadow]) -> impl 'a + Iterator<Item = &'a Shadow> {
        self.shadow.iter().chain(&self.shadows).chain(self.lit.then_some(light).into_iter().flatten())
    }

    /// Whether anything asks for the object's own silhouette as pixels: an
    /// outline, a shadow that is blurred or inside the edge, a texture, or a
    /// mask that is not a vector path. A sharp shadow does not: it is the
    /// object drawn again in another colour.
    pub fn needs_raster(&self, light: &[Shadow]) -> bool {
        !self.outlines.is_empty()
            || self.shadows(light).any(|shadow| shadow.blur > 0.0 || shadow.inner)
            || self.texture.is_some()
            || matches!(self.mask, Some(Mask::Asset(_) | Mask::Gradient(_)))
    }
}

/// What an object shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Content {
    Image(Picture),
    /// The art direction: drawn with [`PaintOptions::show_reference`], and
    /// left out of the PDF unless that is on.
    ///
    /// [`PaintOptions::show_reference`]: crate::hybrid::PaintOptions::show_reference
    Reference(Picture),
    Text(TextContent),
    Shape(ShapeContent),
    Group(GroupContent),
    /// Changes the colour of the images under it. Draws nothing.
    Adjustment(Adjustment),
}

/// An image placed in the frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Picture {
    pub asset: String,
    #[serde(default)]
    pub fit: Fit,
}

/// How an image meets a frame of another shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// Fill the frame and crop what does not fit.
    #[default]
    Fill,
    /// Show the whole image, with space left on two sides.
    Fit,
    /// Fill the frame whatever that does to the proportions.
    Stretch,
}

/// Text set in a frame by [`uzor_text`]: real type, selectable in the PDF.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TextContent {
    /// Each line is its own paragraph; an empty line adds
    /// [`TextStyle::paragraph_gap`]. `{style}` at the start of a line and
    /// `<style>` around a stretch of text lay a named style over the frame's.
    /// `{{page}}` is the page's place among the project's pages, and
    /// `{{pages}}` how many there are: what numbers the pages.
    pub text: String,
    pub style: TextStyle,
    /// The objects, in the same page, spread or group, whose contours the
    /// text flows around.
    pub wrap: Vec<String>,
    /// Rectangles in this frame's own coordinates the text stays out of.
    pub exclude: Vec<Frame>,
    /// The text object, in the same container, that receives what does not
    /// fit here. Its own `text` stays empty.
    pub next: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Family {
    #[serde(rename = "source_serif_4")]
    SourceSerif4,
    #[serde(rename = "roboto")]
    Roboto,
    #[serde(rename = "pt_root_ui")]
    PtRootUi,
    #[serde(rename = "inter")]
    Inter,
    #[serde(rename = "jetbrains_mono")]
    JetBrainsMono,
}

impl Family {
    pub(crate) fn uzor(self) -> uzor::fonts::FontFamily {
        match self {
            Self::SourceSerif4 => uzor::fonts::FontFamily::SourceSerif4,
            Self::Roboto => uzor::fonts::FontFamily::Roboto,
            Self::PtRootUi => uzor::fonts::FontFamily::PtRootUi,
            Self::Inter => uzor::fonts::FontFamily::Inter,
            Self::JetBrainsMono => uzor::fonts::FontFamily::JetBrainsMono,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

/// Hyphenation, with the line breaker that uses it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hyphen {
    #[default]
    None,
    English,
    Russian,
}

/// How much text keeps from what it flows around, when nothing says.
pub const CLEARANCE: f64 = 6.0;

/// How the text of a frame is set. Every length is in points.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TextStyle {
    pub family: Family,
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
    pub color: String,
    /// Extra space between letters.
    pub letter_spacing: f64,
    /// A fixed distance between baselines; `None` takes the font's own.
    pub line_height: Option<f64>,
    pub align: Align,
    pub hyphen: Hyphen,
    /// Between paragraphs.
    pub paragraph_gap: f64,
    /// Between the frame's edge and the text, on every side.
    pub inset: f64,
    /// How far the text keeps from a contour it flows around.
    pub clearance: f64,
    /// A line under the text.
    pub underline: bool,
    /// A paragraph does not leave fewer lines than this at the foot of a
    /// frame when it goes on in the next one.
    pub min_orphan_lines: u32,
    /// … nor at the top of the frame it goes on into.
    pub min_widow_lines: u32,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            family: Family::SourceSerif4,
            size: 11.0,
            bold: false,
            italic: false,
            color: "#1a1a1a".into(),
            letter_spacing: 0.0,
            line_height: None,
            align: Align::Left,
            hyphen: Hyphen::None,
            paragraph_gap: 0.0,
            inset: 0.0,
            clearance: CLEARANCE,
            underline: false,
            min_orphan_lines: 2,
            min_widow_lines: 2,
        }
    }
}

/// A named style: what it changes of a frame's text. What it leaves out is
/// left as it was.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Style {
    pub family: Option<Family>,
    pub size: Option<f64>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub color: Option<String>,
    pub letter_spacing: Option<f64>,
    pub line_height: Option<f64>,
    pub align: Option<Align>,
    pub hyphen: Option<Hyphen>,
    pub underline: Option<bool>,
}

impl Style {
    /// `base` with what this style says.
    pub fn over(&self, base: &TextStyle) -> TextStyle {
        let mut style = base.clone();
        if let Some(family) = self.family {
            style.family = family;
        }
        if let Some(size) = self.size {
            style.size = size;
        }
        if let Some(bold) = self.bold {
            style.bold = bold;
        }
        if let Some(italic) = self.italic {
            style.italic = italic;
        }
        if let Some(color) = &self.color {
            style.color = color.clone();
        }
        if let Some(letter_spacing) = self.letter_spacing {
            style.letter_spacing = letter_spacing;
        }
        if let Some(line_height) = self.line_height {
            style.line_height = Some(line_height);
        }
        if let Some(align) = self.align {
            style.align = align;
        }
        if let Some(hyphen) = self.hyphen {
            style.hyphen = hyphen;
        }
        if let Some(underline) = self.underline {
            style.underline = underline;
        }
        style
    }
}

/// A vector shape drawn in the frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShapeContent {
    /// SVG path data, in the coordinates of `viewbox`.
    pub path: String,
    /// The size the path is drawn for; it is stretched onto the frame. `None`
    /// means the frame's own points.
    #[serde(default)]
    pub viewbox: Option<(f64, f64)>,
    /// `None` draws no fill.
    #[serde(default)]
    pub fill: Option<String>,
}

/// Objects placed in the group's own coordinates: the top-left corner of the
/// group's frame is their origin.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroupContent {
    /// The grid its children's `cell`s are read on.
    #[serde(default)]
    pub grid: Option<Grid>,
    #[serde(default)]
    pub children: Vec<Object>,
}

/// One sheet of output: a page on its own, or a spread with its pages side by
/// side. Its box includes the bleed.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    /// A page id, or a spread id.
    pub id: String,
    pub width: f64,
    pub height: f64,
    pub bleed: f64,
    /// Where each page's trim box starts on the sheet.
    pub pages: Vec<SheetPage>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SheetPage {
    pub x: f64,
    pub y: f64,
    pub page: String,
}

/// Where a sheet's trim box ends and the spine runs, for the guides of a
/// proof and for preflight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SheetSpine {
    /// `x`, in sheet coordinates.
    pub at: f64,
    /// Half of the zone to keep text out of, in points.
    pub half: f64,
}

fn one() -> f64 {
    1.0
}

fn yes() -> bool {
    true
}

/// An id is also a file name, so it keeps to letters, digits, `-` and `_`.
pub(crate) fn is_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn unique(seen: &mut Vec<String>, id: &str, what: &str) -> Result<(), Error> {
    if !is_id(id) {
        return Err(Error::Project(format!("{what} id {id:?} is not letters, digits, `-` or `_`")));
    }
    if seen.iter().any(|known| known == id) {
        return Err(Error::Project(format!("{what} {id:?} is named twice")));
    }
    seen.push(id.to_owned());
    Ok(())
}

fn length(value: f64, what: &str) -> Result<(), Error> {
    if value.is_finite() && value >= 0.0 {
        Ok(())
    } else {
        Err(Error::Project(format!("{what} is {value}, not a length of 0 or more")))
    }
}

fn colour(value: &str, what: &str) -> Result<(), Error> {
    colour::rgba(value).map(|_| ()).map_err(|why| Error::Project(format!("{what}: {why}")))
}

fn within(value: f64, low: f64, high: f64, what: &str) -> Result<(), Error> {
    if value.is_finite() && (low..=high).contains(&value) {
        Ok(())
    } else {
        Err(Error::Project(format!("{what} is {value}, not between {low} and {high}")))
    }
}

fn check_shadow(shadow: &Shadow, what: &str) -> Result<(), Error> {
    if !shadow.x.is_finite() || !shadow.y.is_finite() {
        return Err(Error::Project(format!("{what}: the shadow offset is not a number")));
    }
    colour(&shadow.color, &format!("{what}: the shadow colour"))?;
    length(shadow.blur, &format!("{what}: the shadow blur"))
}

fn check_path(path: &str, viewbox: Option<(f64, f64)>, what: &str) -> Result<(), Error> {
    super::path::parse(path).map_err(|e| Error::Project(format!("{what}: {e}")))?;
    if let Some((w, h)) = viewbox {
        if !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0) {
            return Err(Error::Project(format!("{what}: the viewbox is not a size")));
        }
    }
    Ok(())
}

fn check_texture(project: &Project, texture: &Texture, what: &str) -> Result<(), Error> {
    within(texture.opacity, 0.0, 1.0, &format!("{what}: the texture strength"))?;
    match &texture.source {
        TextureSource::Asset(asset) => {
            if project.asset(asset).is_none() {
                return Err(Error::Project(format!("{what}: there is no asset {asset} for the texture")));
            }
        }
        TextureSource::Grain { amount, .. } => within(*amount, 0.0, 1.0, &format!("{what}: the grain amount"))?,
        TextureSource::Halftone { spacing, .. } => {
            if !(spacing.is_finite() && *spacing > 0.0) {
                return Err(Error::Project(format!("{what}: the halftone spacing is {spacing}, not above 0")));
            }
        }
    }
    if let Some((w, h)) = texture.tile {
        if !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0) {
            return Err(Error::Project(format!("{what}: the texture tile is not a size")));
        }
    }
    Ok(())
}

fn check_grid(grid: &Grid, what: &str) -> Result<(), Error> {
    if grid.columns == 0 || grid.rows == 0 {
        return Err(Error::Project(format!("{what}: a grid has at least one column and one row")));
    }
    length(grid.column_gap, &format!("{what}: the grid's column gap"))?;
    length(grid.row_gap, &format!("{what}: the grid's row gap"))?;
    length(grid.margin, &format!("{what}: the grid's margin"))
}

fn check_style(style: &Style, what: &str) -> Result<(), Error> {
    if let Some(size) = style.size {
        if !(size.is_finite() && size > 0.0) {
            return Err(Error::Project(format!("{what}: the size is {size}, not above 0")));
        }
    }
    if let Some(color) = &style.color {
        colour(color, &format!("{what}: the colour"))?;
    }
    if let Some(spacing) = style.letter_spacing {
        length(spacing, &format!("{what}: the letter spacing"))?;
    }
    if let Some(height) = style.line_height {
        length(height, &format!("{what}: the line height"))?;
    }
    Ok(())
}

/// Calls `each` on every object, groups' children after their group.
pub fn walk<'a>(objects: &'a [Object], each: &mut dyn FnMut(&'a Object)) {
    for object in objects {
        each(object);
        if let Content::Group(group) = &object.content {
            walk(&group.children, each);
        }
    }
}

/// The objects a chain of text runs through, from `first` down the `next`
/// links: the positions of `first` and of each frame after it. `Error` when
/// a link is broken or the chain comes back to a frame it left.
pub(crate) fn text_chain(objects: &[Object], first: &str) -> Result<Vec<usize>, Error> {
    let at = |id: &str| objects.iter().position(|object| object.id == id);
    let mut chain = vec![at(first).ok_or_else(|| Error::Project(format!("there is no object {first}")))?];
    while let Some(next) = match &objects[*chain.last().unwrap()].content {
        Content::Text(text) => text.next.as_deref(),
        _ => None,
    } {
        if chain.len() > objects.len() || chain.iter().any(|&at| objects[at].id == next) {
            let names: Vec<&str> = chain.iter().map(|&at| objects[at].id.as_str()).collect();
            return Err(Error::Project(format!("the text chain {} → {next} goes round", names.join(" → "))));
        }
        chain.push(at(next).ok_or_else(|| Error::Project(format!("the text goes on to {next}, which is not beside it")))?);
    }
    Ok(chain)
}

fn check_adjustment(project: &Project, objects: &[Object], under: usize, adjustment: &Adjustment, object: &Object) -> Result<(), Error> {
    let what = format!("object {}", object.id);
    within(adjustment.temperature, -1.0, 1.0, &format!("{what}: the temperature"))?;
    within(adjustment.tint, -1.0, 1.0, &format!("{what}: the tint"))?;
    length(adjustment.saturation, &format!("{what}: the saturation"))?;
    length(adjustment.contrast, &format!("{what}: the contrast"))?;
    if let Some(levels) = adjustment.levels {
        within(levels.black, 0.0, 1.0, &format!("{what}: the black point"))?;
        within(levels.white, 0.0, 1.0, &format!("{what}: the white point"))?;
        if levels.black >= levels.white {
            return Err(Error::Project(format!("{what}: the black point {} is not under the white point {}", levels.black, levels.white)));
        }
        if !(levels.gamma.is_finite() && levels.gamma > 0.0) {
            return Err(Error::Project(format!("{what}: the gamma is {}, not above 0", levels.gamma)));
        }
    }
    let mut last: Option<f64> = None;
    for &(input, output) in &adjustment.curve {
        let problem = match last {
            Some(previous) if input <= previous => Some(format!("the curve goes back at {input}")),
            _ if !(0.0..=1.0).contains(&input) || !(0.0..=1.0).contains(&output) => {
                Some(format!("the curve point ({input}, {output}) is not between 0 and 1"))
            }
            _ => None,
        };
        if let Some(problem) = problem {
            return Err(Error::Project(format!("{what}: {problem}")));
        }
        last = Some(input);
    }
    for target in adjustment.targets.iter().flatten() {
        if find(objects, target).is_none() {
            return Err(Error::Project(format!("{what}: there is no object {target} for it to change")));
        }
    }
    // What it changes, it changes through the policy of the original behind.
    // What it covers: the images under it, or the ones it names, wherever they are.
    let covered = match &adjustment.targets {
        Some(_) => objects,
        None => &objects[..under],
    };
    if let Some(error) = refused(project, covered, adjustment) {
        return Err(error);
    }
    Ok(())
}

/// The refusal of the first image under an adjustment whose original does
/// not allow colour changes.
fn refused(project: &Project, objects: &[Object], adjustment: &Adjustment) -> Option<Error> {
    for object in objects {
        let covered = adjustment.targets.as_ref().is_none_or(|targets| targets.contains(&object.id));
        if covered && matches!(object.content, Content::Image(_) | Content::Reference(_)) {
            if let Some(asset) = object.asset().and_then(|asset| project.root_of(asset).ok()) {
                if !asset.policy.allow_color_adjustments {
                    return Some(Error::Policy { id: asset.id.to_owned(), refused: "colour adjustments".to_owned() });
                }
            }
        }
        if let Content::Group(group) = &object.content {
            if let Some(error) = refused(project, &group.children, adjustment) {
                return Some(error);
            }
        }
    }
    None
}

fn check_objects(project: &Project, objects: &[Object], seen: &mut Vec<String>, grid: Option<&Grid>) -> Result<(), Error> {
    for (under, object) in objects.iter().enumerate() {
        let what = format!("object {}", object.id);
        unique(seen, &object.id, "object")?;
        length(object.x, &format!("{what}: x"))?;
        length(object.y, &format!("{what}: y"))?;
        length(object.width, &format!("{what}: the width"))?;
        length(object.height, &format!("{what}: the height"))?;
        let t = object.transform;
        if !(t.rotation.is_finite() && t.scale_x.is_finite() && t.scale_y.is_finite() && t.scale_x != 0.0 && t.scale_y != 0.0) {
            return Err(Error::Project(format!("{what}: a scale is 0 or not a number")));
        }
        within(object.opacity, 0.0, 1.0, &format!("{what}: opacity"))?;
        if let Some(stroke) = &object.stroke {
            colour(&stroke.color, &format!("{what}: the stroke colour"))?;
            length(stroke.width, &format!("{what}: the stroke width"))?;
        }
        for shadow in object.shadows(&[]) {
            check_shadow(shadow, &what)?;
        }
        for outline in &object.outlines {

            length(outline.width, &format!("{what}: an outline's width"))?;
            colour(&outline.color, &format!("{what}: an outline's colour"))?;
            length(outline.roughness, &format!("{what}: an outline's roughness"))?;
        }
        if let Some(clip) = &object.clip {
            check_path(&clip.path, clip.viewbox, &format!("{what}: the clip path"))?;
        }
        match &object.mask {
            Some(Mask::Asset(asset)) => {
                if project.asset(asset).is_none() {
                    return Err(Error::Project(format!("{what}: there is no asset {asset} for the mask")));
                }
            }
            Some(Mask::Path(clip)) => check_path(&clip.path, clip.viewbox, &format!("{what}: the mask path"))?,
            Some(Mask::Gradient(gradient)) => {
                for (from, to) in [gradient.from, gradient.to] {
                    if !from.is_finite() || !to.is_finite() {
                        return Err(Error::Project(format!("{what}: the mask's gradient is not placed at points")));
                    }
                }
                if gradient.stops.is_empty() {
                    return Err(Error::Project(format!("{what}: the mask's gradient has no stops")));
                }
                for (at, show) in &gradient.stops {
                    within(*at, 0.0, 1.0, &format!("{what}: where a gradient stop is"))?;
                    within(*show, 0.0, 1.0, &format!("{what}: what a gradient stop lets through"))?;
                }
                if gradient.stops.windows(2).any(|pair| pair[0].0 > pair[1].0) {
                    return Err(Error::Project(format!("{what}: the mask's gradient stops are out of order")));
                }
            }
            None => {}
        }
        if let Some(texture) = &object.texture {
            check_texture(project, texture, &what)?;
        }
        if object.cell.is_some_and(|cell| cell[2] == 0 || cell[3] == 0) {
            return Err(Error::Project(format!("{what}: a cell spans at least one column and one row")));
        }
        match &object.content {
            Content::Image(picture) | Content::Reference(picture) => {
                if project.asset(&picture.asset).is_none() {
                    return Err(Error::Project(format!("{what}: there is no asset {}", picture.asset)));
                }
            }
            Content::Text(text) => {
                let style = &text.style;
                colour(&style.color, &format!("{what}: the text colour"))?;
                if !(style.size.is_finite() && style.size > 0.0) {
                    return Err(Error::Project(format!("{what}: the text size is {}, not above 0", style.size)));
                }
                length(style.letter_spacing, &format!("{what}: the letter spacing"))?;
                if let Some(h) = style.line_height {
                    length(h, &format!("{what}: the line height"))?;
                }
                length(style.paragraph_gap, &format!("{what}: the paragraph gap"))?;
                length(style.inset, &format!("{what}: the text inset"))?;
                length(style.clearance, &format!("{what}: the text clearance"))?;
                for rect in &text.exclude {
                    length(rect.x, &format!("{what}: an exclusion's x"))?;
                    length(rect.y, &format!("{what}: an exclusion's y"))?;
                    length(rect.width, &format!("{what}: an exclusion's width"))?;
                    length(rect.height, &format!("{what}: an exclusion's height"))?;
                }
                for target in &text.wrap {
                    if target == &object.id {
                        return Err(Error::Project(format!("{what}: text does not flow around itself")));
                    }
                    if !objects.iter().any(|sibling| &sibling.id == target) {
                        return Err(Error::Project(format!("{what}: there is no object {target} beside it to flow around")));
                    }
                }
                if let Some(next) = &text.next {
                    let following = objects.iter().find(|sibling| &sibling.id == next);
                    match following.map(|following| &following.content) {
                        Some(Content::Text(following)) if following.text.is_empty() => {}
                        Some(Content::Text(_)) => {
                            return Err(Error::Project(format!("{what}: the text goes on to {next}, whose own text is not empty")));
                        }
                        _ => return Err(Error::Project(format!("{what}: the text goes on to {next}, which is not text beside it"))),
                    }
                }
            }
            Content::Shape(shape) => {
                check_path(&shape.path, shape.viewbox, &what)?;
                if let Some(fill) = &shape.fill {
                    colour(fill, &format!("{what}: the fill colour"))?;
                }
            }
            Content::Group(group) => {
                if let Some(grid) = &group.grid {
                    check_grid(grid, &what)?;
                }
                check_objects(project, &group.children, seen, group.grid.as_ref())?;
            }
            Content::Adjustment(adjustment) => check_adjustment(project, objects, under, adjustment, object)?,
        }
        if object.cell.is_some() && grid.is_none() {
            return Err(Error::Project(format!("{what}: sits on a cell, but what holds it has no grid")));
        }
    }
    for object in objects.iter().filter(|object| matches!(object.content, Content::Text(_))) {
        text_chain(objects, &object.id)?;
    }
    Ok(())
}

/// The objects of a page or of a spread with its master's under them.
pub(crate) fn with_master<'a>(objects: &'a [Object], master: Option<&'a Master>) -> Vec<Object> {
    master
        .into_iter()
        .flat_map(|master| &master.objects)
        .filter(|under| find(objects, &under.id).is_none())
        .cloned()
        .chain(objects.iter().cloned())
        .collect()
}

impl Project {
    /// An empty project of no pages.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            version: FORMAT_VERSION,
            name: name.into(),
            assets: Vec::new(),
            pages: Vec::new(),
            spreads: Vec::new(),
            masters: Vec::new(),
            styles: BTreeMap::new(),
            light: Vec::new(),
        }
    }

    pub fn from_json(json: &str) -> Result<Self, Error> {
        let project: Project = serde_json::from_str(json).map_err(|e| Error::Project(e.to_string()))?;
        project.validate()?;
        Ok(project)
    }

    pub fn to_json(&self) -> Result<String, Error> {
        serde_json::to_string_pretty(self).map_err(|e| Error::Project(e.to_string()))
    }

    /// That every name is unique and every reference resolves.
    pub fn validate(&self) -> Result<(), Error> {
        if self.version != FORMAT_VERSION {
            return Err(Error::Project(format!(
                "version {} is not supported; this version reads {FORMAT_VERSION}",
                self.version
            )));
        }
        let mut assets = Vec::new();
        for asset in &self.assets {
            unique(&mut assets, &asset.id, "asset")?;
            if asset.derived.as_ref().is_some_and(|d| d.from == asset.id) {
                return Err(Error::Project(format!("asset {} is derived from itself", asset.id)));
            }
            let mut root = asset;
            for _ in 0..self.assets.len() {
                match &root.derived {
                    Some(derived) => root = self.asset(&derived.from).ok_or_else(|| {
                        Error::Project(format!("asset {} is derived from {}, which is not in the project", asset.id, derived.from))
                    })?,
                    None => break,
                }
            }
            if root.derived.is_some() {
                return Err(Error::Project(format!("asset {} is derived, in a circle, from itself", asset.id)));
            }
        }
        let mut sheets = Vec::new();
        for page in &self.pages {
            unique(&mut sheets, &page.id, "page")?;
            length(page.width, &format!("page {}: the width", page.id))?;
            length(page.height, &format!("page {}: the height", page.id))?;
            length(page.bleed, &format!("page {}: the bleed", page.id))?;
            length(page.safe, &format!("page {}: the safe area", page.id))?;
            if let Some(background) = &page.background {
                colour(background, &format!("page {}: the background", page.id))?;
            }
            if let Some(master) = &page.master {
                if self.masters.iter().all(|known| &known.id != master) {
                    return Err(Error::Project(format!("page {} names the master {master}, which is not in the project", page.id)));
                }
            }
            if let Some(grid) = &page.grid {
                check_grid(grid, &format!("page {}", page.id))?;
            }
            if let Some(texture) = &page.texture {
                check_texture(self, texture, &format!("page {}", page.id))?;
                if texture.mode != Blend::Overlay || !matches!(texture.source, TextureSource::Grain { .. } | TextureSource::Halftone { .. }) {
                    return Err(Error::Project(format!("page {}: a page's texture is grain or a halftone screen, laid over it", page.id)));
                }
            }
            check_objects(self, &page.objects, &mut Vec::new(), page.grid.as_ref())?;
        }
        let mut members = Vec::new();
        for spread in &self.spreads {
            unique(&mut sheets, &spread.id, "spread")?;
            length(spread.gap, &format!("spread {}: the gap", spread.id))?;
            length(spread.spine, &format!("spread {}: the spine", spread.id))?;
            if spread.pages.is_empty() || spread.pages.len() > 2 {
                return Err(Error::Project(format!("spread {} joins one or two pages, not {}", spread.id, spread.pages.len())));
            }
            for id in &spread.pages {
            if self.page(id).is_none() {
                return Err(Error::Project(format!("spread {} names the page {id}, which is not in the project", spread.id)));
            }
            if members.contains(id) {
                return Err(Error::Project(format!("page {id} is on two spreads")));
            }
            members.push(id.clone());
        }
            if let Some(master) = &spread.master {
                if self.masters.iter().all(|known| &known.id != master) {
                    return Err(Error::Project(format!("spread {} names the master {master}, which is not in the project", spread.id)));
                }
            }
            if let Some(grid) = &spread.grid {
                check_grid(grid, &format!("spread {}", spread.id))?;
            }
            check_objects(self, &spread.objects, &mut Vec::new(), spread.grid.as_ref())?;
        }
        let mut masters = Vec::new();
        for master in &self.masters {
            unique(&mut masters, &master.id, "master")?;
            check_objects(self, &master.objects, &mut Vec::new(), None)?;
        }
        for (name, style) in &self.styles {
            check_style(style, &format!("style {name}"))?;
        }
        for shadow in &self.light {
            check_shadow(shadow, "the document light")?;
        }
        Ok(())
    }

    pub fn page(&self, id: &str) -> Option<&Page> {
        self.pages.iter().find(|page| page.id == id)
    }

    pub fn page_mut(&mut self, id: &str) -> Option<&mut Page> {
        self.pages.iter_mut().find(|page| page.id == id)
    }

    pub fn spread(&self, id: &str) -> Option<&Spread> {
        self.spreads.iter().find(|spread| spread.id == id)
    }

    pub fn master(&self, id: &str) -> Option<&Master> {
        self.masters.iter().find(|master| master.id == id)
    }

    pub fn asset(&self, id: &str) -> Option<&Asset> {
        self.assets.iter().find(|asset| asset.id == id)
    }

    /// [`Self::asset`], to change its policy.
    pub fn asset_mut(&mut self, id: &str) -> Option<&mut Asset> {
        self.assets.iter_mut().find(|asset| asset.id == id)
    }

    /// The original `id` comes from: `id` itself when it is one.
    pub fn root_of(&self, id: &str) -> Result<&Asset, Error> {
        let mut current = self.asset(id).ok_or_else(|| Error::Project(format!("there is no asset {id}")))?;
        for _ in 0..=self.assets.len() {
            match &current.derived {
                Some(derived) => {
                    current = self
                        .asset(&derived.from)
                        .ok_or_else(|| Error::Project(format!("asset {id} is derived from {}, which is not in the project", derived.from)))?
                }
                None => return Ok(current),
            }
        }
        Err(Error::Project(format!("asset {id} is derived, in a circle, from itself")))
    }

    /// The objects of a page or of a spread, by the id of that page or spread.
    pub fn objects(&self, owner: &str) -> Option<&[Object]> {
        if let Some(page) = self.page(owner) {
            Some(&page.objects)
        } else {
            self.spread(owner).map(|spread| spread.objects.as_slice())
        }
    }

    /// The objects a page or a spread shows, bottom first: what its master
    /// puts under them, each of those replaced by the object of the same id.
    pub fn shown(&self, owner: &str) -> Vec<Object> {
        let master = match (self.page(owner), self.spread(owner)) {
            (Some(page), _) => page.master.as_deref().and_then(|id| self.master(id)),
            (None, Some(spread)) => spread.master.as_deref().and_then(|id| self.master(id)),
            (None, None) => None,
        };
        with_master(self.objects(owner).unwrap_or_default(), master)
    }

    /// The grid of a page's or a spread's own objects, and the size of the
    /// box it is over.
    pub(crate) fn grid_of(&self, owner: &str) -> (Option<&Grid>, (f64, f64)) {
        match (self.page(owner), self.spread(owner)) {
            (Some(page), _) => (page.grid.as_ref(), (page.width, page.height)),
            (None, Some(spread)) => {
                let size = sheets(self)
                    .ok()
                    .and_then(|sheets| sheets.into_iter().find(|sheet| sheet.id == spread.id))
                    .map_or((0.0, 0.0), |sheet| (sheet.width - 2.0 * sheet.bleed, sheet.height - 2.0 * sheet.bleed));
                (spread.grid.as_ref(), size)
            }
            (None, None) => (None, (0.0, 0.0)),
        }
    }

    /// The object `id` on `owner` (a page or a spread), at any depth of its groups.
    pub fn object(&self, owner: &str, id: &str) -> Option<&Object> {
        find(self.objects(owner)?, id)
    }

    /// [`Self::object`], to change it.
    pub fn object_mut(&mut self, owner: &str, id: &str) -> Option<&mut Object> {
        let objects = if let Some(page) = self.pages.iter_mut().find(|page| page.id == owner) {
            &mut page.objects
        } else {
            &mut self.spreads.iter_mut().find(|spread| spread.id == owner)?.objects
        };
        find_mut(objects, id)
    }
}

/// The object `id` in `objects`, at any depth of the groups.
pub fn find<'a>(objects: &'a [Object], id: &str) -> Option<&'a Object> {
    objects.iter().find(|object| object.id == id).or_else(|| {
        objects.iter().find_map(|object| match &object.content {
            Content::Group(group) => find(&group.children, id),
            _ => None,
        })
    })
}

/// [`find`], to change it.
pub fn find_mut<'a>(objects: &'a mut [Object], id: &str) -> Option<&'a mut Object> {
    objects.iter_mut().find_map(|object| {
        if object.id == id {
            return Some(object);
        }
        match &mut object.content {
            Content::Group(group) => find_mut(&mut group.children, id),
            _ => None,
        }
    })
}

/// The sheets of a project in reading order: each page on its own, and a
/// spread where its first page stands.
pub fn sheets(project: &Project) -> Result<Vec<Sheet>, Error> {
    let joined: Vec<&str> = project.spreads.iter().flat_map(|spread| spread.pages.iter().skip(1).map(String::as_str)).collect();
    let mut out = Vec::new();
    for page in &project.pages {
        if joined.contains(&page.id.as_str()) {
            continue;
        }
        let spread = project.spreads.iter().find(|spread| spread.pages.first().is_some_and(|first| first == &page.id));
        let sheet = match spread {
            Some(spread) => {
                let bleed = spread.pages.iter().filter_map(|id| project.page(id)).map(|page| page.bleed).fold(0.0, f64::max);
                let gap = spread.gap.max(0.0);
                let mut x = bleed;
                let (mut width, mut height) = (0.0_f64, 0.0_f64);
                let mut pages = Vec::new();
                for (index, id) in spread.pages.iter().enumerate() {
                    let page = project.page(id).ok_or_else(|| Error::Project(format!("spread {} names the page {id}, which is not in the project", spread.id)))?;
                    if index > 0 {
                        x += gap;
                        width += gap;
                    }
                    pages.push(SheetPage { x, y: bleed, page: id.clone() });
                    x += page.width;
                    width += page.width;
                    height = height.max(page.height);
                }
                Sheet { id: spread.id.clone(), width: width + 2.0 * bleed, height: height + 2.0 * bleed, bleed, pages }
            }
            None => {
                let bleed = page.bleed.max(0.0);
                Sheet {
                    id: page.id.clone(),
                    width: page.width + 2.0 * bleed,
                    height: page.height + 2.0 * bleed,
                    bleed,
                    pages: vec![SheetPage { x: bleed, y: bleed, page: page.id.clone() }],
                }
            }
        };
        out.push(sheet);
    }
    Ok(out)
}

/// The fold of a sheet's spread, where it has one: `None` for a lone page.
pub fn spine_of(sheet: &Sheet, project: &Project) -> Option<SheetSpine> {
    let spread = project.spread(&sheet.id)?;
    let first = sheet.pages.first()?;
    sheet.pages.get(1)?;
    Some(SheetSpine { at: first.x + project.page(&first.page)?.width + spread.gap.max(0.0) / 2.0, half: spread.spine.max(0.0) })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"{
      "version": 1,
      "name": "Collage",
      "pages": [
        { "id": "p1", "width": 200, "height": 260, "bleed": 3, "background": "#fff8f2",
          "objects": [
            { "id": "photo", "kind": "image", "asset": "portrait-cut", "x": 20, "y": 40, "width": 80, "height": 110,
              "transform": { "rotation": -4 }, "shadow": { "color": "#0000002e", "x": 0.8, "y": 1.2 } },
            { "id": "title", "kind": "text", "text": "Заголовок",
              "style": { "family": "source_serif_4", "size": 18, "hyphen": "russian" }, "x": 10, "y": 10, "width": 180, "height": 24 }
          ] }
      ],
      "assets": [
        { "id": "portrait", "sha256": "00", "width": 400, "height": 500 },
        { "id": "mask", "sha256": "00", "width": 400, "height": 500 },
        { "id": "portrait-cut", "sha256": "00", "width": 400, "height": 500,
          "derived": { "from": "portrait", "method": "cutout" } }
      ]
    }"##;

    #[test]
    fn a_project_goes_through_json_and_back() {
        let project = Project::from_json(SAMPLE).unwrap();
        assert_eq!(project.version, 1);
        assert_eq!(project.pages[0].id, "p1");
        assert_eq!(project.object("p1", "photo").unwrap().transform.rotation, -4.0);
        assert_eq!(project.object("p1", "title").unwrap().width, 180.0);
        assert!(matches!(project.object("p1", "photo").unwrap().content, Content::Image(_)));
        let again = Project::from_json(&project.to_json().unwrap()).unwrap();
        assert_eq!(project, again);
    }

    #[test]
    fn a_field_this_version_does_not_know_is_refused() {
        let json = SAMPLE.replace(r#""x": 20"#, r#""blend": "multiply", "x": 20"#);
        let why = Project::from_json(&json).unwrap_err().to_string();
        assert!(why.contains("unknown field"), "{why}");
        assert!(why.contains("blend"), "{why}");
    }

    #[test]
    fn a_millimetre_is_its_share_of_an_inch() {
        assert!((mm(25.4) - 72.0).abs() < 1e-9, "{}", mm(25.4));
        assert!((mm(210.0) - 595.275_590_551_181_1).abs() < 1e-9, "{}", mm(210.0));
        assert!((mm(297.0) - 841.889_763_779_527_7).abs() < 1e-9, "{}", mm(297.0));
        // An A4 page made from them is 595 × 842 points, with a bleed of 3 mm at 8.5.
        let collage = crate::hybrid::presets::project("collage").unwrap();
        assert!((collage.pages[0].width - 595.28).abs() < 0.01 && (collage.pages[0].height - 841.89).abs() < 0.01, "{} {}", collage.pages[0].width, collage.pages[0].height);
        assert!((collage.pages[0].bleed - 8.5).abs() < 0.01, "{}", collage.pages[0].bleed);
    }

    #[test]
    fn a_broken_reference_is_named() {
        let missing = SAMPLE.replace(r#""asset": "portrait-cut", "x""#, r#""asset": "nope", "x""#);
        assert!(Project::from_json(&missing).unwrap_err().to_string().contains("there is no asset nope"));

        let twice = SAMPLE.replace(r#""id": "title""#, r#""id": "photo""#);
        assert!(Project::from_json(&twice).unwrap_err().to_string().contains("is named twice"));

        let version = SAMPLE.replace(r#""version": 1"#, r#""version": 2"#);
        assert!(Project::from_json(&version).unwrap_err().to_string().contains("version 2"));

        let itself = SAMPLE.replace(r#""from": "portrait", "method""#, r#""from": "portrait-cut", "method""#);
        assert!(Project::from_json(&itself).unwrap_err().to_string().contains("derived from itself"));

        // Two assets, each made from the other.
        let circle = SAMPLE.replace(
            r#""id": "portrait", "sha256""#,
            r#""id": "portrait", "derived": { "from": "portrait-cut", "method": "cutout" }, "sha256""#,
        );
        assert!(Project::from_json(&circle).unwrap_err().to_string().contains("in a circle"));
    }

    #[test]
    fn a_mask_is_an_asset_a_path_or_a_gradient_and_goes_on_anything() {
        let on_text = SAMPLE.replace(r#""id": "title", "kind": "text""#, r#""id": "title", "kind": "text", "mask": "mask""#);
        assert!(matches!(Project::from_json(&on_text).unwrap().object("p1", "title").unwrap().mask, Some(Mask::Asset(_))));

        let path = SAMPLE.replace(r#""id": "title", "kind": "text""#, r##""id": "title", "kind": "text", "mask": { "path": "M0 0 H10 V10 H0 Z" }"##);
        assert!(matches!(Project::from_json(&path).unwrap().object("p1", "title").unwrap().mask, Some(Mask::Path(_))));

        let gradient = SAMPLE.replace(r#""id": "title", "kind": "text""#, r#""id": "title", "kind": "text", "mask": { "from": [0, 0], "to": [0, 24], "stops": [[0, 1], [1, 0]] }"#);
        assert!(matches!(Project::from_json(&gradient).unwrap().object("p1", "title").unwrap().mask, Some(Mask::Gradient(_))));
        // A mask written back is the same JSON shape again.
        assert!(Project::from_json(&gradient).unwrap().to_json().unwrap().contains(r#""stops""#));

        let gone = SAMPLE.replace(r#""id": "title", "kind": "text""#, r#""id": "title", "kind": "text", "mask": "nope""#);
        assert!(Project::from_json(&gone).unwrap_err().to_string().contains("there is no asset nope for the mask"));
        let odd = SAMPLE.replace(r#""id": "title", "kind": "text""#, r#""id": "title", "kind": "text", "mask": { "feather": 2 }"#);
        assert!(Project::from_json(&odd).unwrap_err().to_string().contains("a mask is an asset id"));
        let unordered = SAMPLE.replace(r#""id": "title", "kind": "text""#, r#""id": "title", "kind": "text", "mask": { "from": [0, 0], "to": [0, 24], "stops": [[1, 1], [0, 0]] }"#);
        assert!(Project::from_json(&unordered).unwrap_err().to_string().contains("out of order"));
    }

    #[test]
    fn a_spread_stands_where_its_first_page_does() {
        let mut project = Project::from_json(SAMPLE).unwrap();
        project.pages.push(Page::new("p2", 200.0, 260.0));
        project.pages.push(Page::new("p3", 100.0, 100.0));
        project.spreads.push(Spread { id: "s1".into(), pages: vec!["p1".into(), "p2".into()], gap: 6.0, objects: Vec::new(), ..Default::default() });
        assert!(project.validate().is_ok());

        let sheets = sheets(&project).unwrap();
        assert_eq!(sheets.iter().map(|sheet| sheet.id.as_str()).collect::<Vec<_>>(), ["s1", "p3"]);
        // Two pages, the gap between them, and the bleed of the first on every side.
        assert_eq!((sheets[0].width, sheets[0].height, sheets[0].bleed), (200.0 + 6.0 + 200.0 + 6.0, 260.0 + 6.0, 3.0));
        assert_eq!(sheets[0].pages[0], SheetPage { x: 3.0, y: 3.0, page: "p1".into() });
        assert_eq!(sheets[0].pages[1], SheetPage { x: 3.0 + 200.0 + 6.0, y: 3.0, page: "p2".into() });
        assert_eq!((sheets[1].width, sheets[1].bleed), (100.0, 0.0));

        project.spreads.push(Spread { id: "s2".into(), pages: vec!["p2".into()], objects: Vec::new(), ..Default::default() });
        assert!(project.validate().unwrap_err().to_string().contains("on two spreads"));
    }

    #[test]
    fn an_object_is_found_and_changed_by_id() {
        let mut project = Project::from_json(SAMPLE).unwrap();
        let inner = Object::new("inner", Content::Text(TextContent { text: "deep".into(), ..Default::default() }));
        let group = Object::new("group", Content::Group(GroupContent { children: vec![inner], ..Default::default() }));
        project.pages[0].objects.push(group);
        assert!(project.object("p1", "inner").is_some());
        project.object_mut("p1", "inner").unwrap().place(Frame::new(1.0, 2.0, 30.0, 40.0));
        assert_eq!(project.object("p1", "inner").unwrap().frame(), Frame::new(1.0, 2.0, 30.0, 40.0));
        assert!(project.object("p1", "nope").is_none());
    }

    #[test]
    fn a_derived_asset_finds_its_original() {
        let project = Project::from_json(SAMPLE).unwrap();
        assert_eq!(project.root_of("portrait-cut").unwrap().id, "portrait");
        assert_eq!(project.root_of("portrait").unwrap().id, "portrait");
        assert!(project.root_of("nope").is_err());
    }

    #[test]
    fn a_cell_sits_on_the_grid_of_what_holds_it() {
        let grid = Grid { columns: 4, rows: 2, column_gap: 4.0, row_gap: 6.0, margin: 10.0, ..Default::default() };
        // 200 inside: 4 columns of 47 with a step of 51; 80 high: 2 rows of 40 with a step of 46.
        assert_eq!(grid.frame(220.0, 106.0, [1, 0, 2, 1]), Some(Frame::new(61.0, 10.0, 98.0, 40.0)));
        assert_eq!(grid.frame(220.0, 106.0, [3, 1, 1, 1]), Some(Frame::new(163.0, 56.0, 47.0, 40.0)));
        // Off the grid.
        assert_eq!(grid.frame(220.0, 106.0, [3, 0, 2, 1]), None);
        assert_eq!(grid.frame(220.0, 106.0, [0, 0, 0, 1]), None);

        let object = Object::new("note", Content::Text(TextContent::default())).at(1.0, 2.0, 3.0, 4.0);
        assert_eq!(object.frame_on(None, (220.0, 106.0)), Frame::new(1.0, 2.0, 3.0, 4.0));

        let json = SAMPLE.replace(r#""id": "title", "kind": "text""#, r#""id": "title", "kind": "text", "cell": [2, 1, 2, 1]"#);
        assert!(Project::from_json(&json).unwrap_err().to_string().contains("sits on a cell, but what holds it has no grid"));
        let json = SAMPLE.replace(r#""bleed": 3,"#, r#""bleed": 3, "grid": { "columns": 4, "rows": 2, "column_gap": 4, "row_gap": 6, "margin": 10 },"#);
        let project = Project::from_json(&json).unwrap();
        let (grid, size) = project.grid_of("p1");
        assert!(grid.is_some(), "the page's grid was not read");
        // A grid, and no cell of its own: where it was put.
        assert_eq!(project.object("p1", "title").unwrap().frame_on(grid, size), Frame::new(10.0, 10.0, 180.0, 24.0));
        // On a cell of the page, 200 × 260: columns of 42 with a step of 46, rows of 117 with a step of 123.
        let on_cell = SAMPLE
            .replace(r#""id": "title", "kind": "text""#, r#""id": "title", "kind": "text", "cell": [2, 1, 2, 1]"#)
            .replace(r#""bleed": 3,"#, r#""bleed": 3, "grid": { "columns": 4, "rows": 2, "column_gap": 4, "row_gap": 6, "margin": 10 },"#);
        let project = Project::from_json(&on_cell).unwrap();
        let (grid, size) = project.grid_of("p1");
        assert_eq!(project.object("p1", "title").unwrap().frame_on(grid, size), Frame::new(102.0, 133.0, 88.0, 117.0));
    }

    #[test]
    fn a_master_is_under_a_page_until_the_page_says_otherwise() {
        let mut project = Project::from_json(SAMPLE).unwrap();
        project.masters.push(Master {
            id: "base".into(),
            objects: vec![
                Object::new("number", Content::Text(TextContent { text: "{{page}}".into(), ..Default::default() })),
                Object::new("rule", Content::Shape(ShapeContent { path: "M0 0 H10 V10 H0 Z".into(), viewbox: None, fill: Some("#000000".into()) })),
            ],
        });
        project.pages[0].master = Some("base".into());
        assert!(project.validate().is_ok());
        // What the page starts from comes first, then its own objects.
        let ids: Vec<String> = project.shown("p1").into_iter().map(|object| object.id).collect();
        assert_eq!(ids, ["number", "rule", "photo", "title"]);

        // The page's object of the same id is the master's, changed, and stands where the page puts it.
        project.pages[0].objects.push(Object::new("rule", Content::Shape(ShapeContent { path: "M0 0".into(), viewbox: None, fill: None })).at(0.0, 0.0, 200.0, 0.5));
        assert!(project.validate().is_ok());
        let ids: Vec<String> = project.shown("p1").into_iter().map(|object| object.id).collect();
        assert_eq!(ids, ["number", "photo", "title", "rule"]);
        assert_eq!(project.shown("p1")[3].height, 0.5);

        project.pages[0].master = Some("nope".into());
        assert!(project.validate().unwrap_err().to_string().contains("names the master nope"));
    }

    #[test]
    fn text_flows_on_to_an_empty_frame_and_around_its_neighbours() {
        let mut project = Project::from_json(SAMPLE).unwrap();
        let next = Object::new("more", Content::Text(TextContent::default()));
        project.pages[0].objects.push(next);
        project.object_mut("p1", "title").unwrap().content = Content::Text(TextContent { text: "Long".into(), next: Some("more".into()), ..Default::default() });
        project.object_mut("p1", "title").unwrap().content = match &project.object("p1", "title").unwrap().content {
            Content::Text(text) => Content::Text(TextContent { wrap: vec!["photo".into()], ..text.clone() }),
            other => other.clone(),
        };
        assert!(project.validate().is_ok());
        assert_eq!(text_chain(&project.pages[0].objects, "title").unwrap(), [1, 2]);

        let around_itself = r#""id": "title", "kind": "text", "wrap": ["title"]"#;
        let json = SAMPLE.replace(r#""id": "title", "kind": "text""#, around_itself);
        assert!(Project::from_json(&json).unwrap_err().to_string().contains("does not flow around itself"));
        let json = SAMPLE.replace(r#""id": "title", "kind": "text""#, r#""id": "title", "kind": "text", "wrap": ["nope"]"#);
        assert!(Project::from_json(&json).unwrap_err().to_string().contains("there is no object nope beside it to flow around"));
        let json = SAMPLE.replace(r#""id": "title", "kind": "text""#, r#""id": "title", "kind": "text", "next": "photo""#);
        assert!(Project::from_json(&json).unwrap_err().to_string().contains("which is not text"));
    }

    #[test]
    fn a_text_chain_does_not_go_round() {
        let first = Object::new("a", Content::Text(TextContent { next: Some("b".into()), ..Default::default() }));
        let second = Object::new("b", Content::Text(TextContent { next: Some("c".into()), ..Default::default() }));
        let third = Object::new("c", Content::Text(TextContent { next: Some("b".into()), ..Default::default() }));
        assert_eq!(text_chain(&[first.clone(), second, third], "a").unwrap_err().to_string(), "project: the text chain a → b → c → b goes round");
        // Text that goes on to what is not there has nowhere to go; text that goes on to nothing ends where it is.
        assert!(text_chain(&[first.clone()], "a").unwrap_err().to_string().contains("which is not beside it"));
        let last = Object::new("d", Content::Text(TextContent::default()));
        assert_eq!(text_chain(&[first, last], "d").unwrap(), [1]);
    }

    #[test]
    fn an_adjustment_changes_only_what_the_original_allows() {
        let mut project = Project::from_json(SAMPLE).unwrap();
        let adjust = |targets: Option<Vec<String>>| {
            Object::new("grade", Content::Adjustment(Adjustment { contrast: 1.2, targets, ..Default::default() }))
        };
        // The portrait's policy is the default one: no colour changes.
        project.pages[0].objects.push(adjust(None));
        let why = project.validate().unwrap_err().to_string();
        assert!(why.contains("its policy does not allow colour adjustments"), "{why}");

        // Named targets that are not images change nothing, so are allowed.
        project.pages[0].objects.pop();
        project.pages[0].objects.push(adjust(Some(vec!["title".into()])));
        assert!(project.validate().is_ok());

        // With the original's leave, the whole page may be graded.
        project.asset_mut("portrait").unwrap().policy.allow_color_adjustments = true;
        project.pages[0].objects.pop();
        project.pages[0].objects.push(adjust(None));
        assert!(project.validate().is_ok());

        // A curve that turns back is not a curve.
        project.pages[0].objects.push(Object::new("bent", Content::Adjustment(Adjustment { curve: vec![(0.0, 0.0), (0.8, 0.3), (0.5, 1.0)], ..Default::default() })));
        assert!(project.validate().unwrap_err().to_string().contains("goes back at 0.5"));
    }

    #[test]
    fn a_named_style_lays_only_what_it_says_over_the_frame() {
        let accent = Style { size: Some(48.0), italic: Some(true), color: Some("#ff0000".into()), ..Default::default() };
        let over = accent.over(&TextStyle::default());
        assert_eq!((over.size, over.italic, over.color.as_str()), (48.0, true, "#ff0000"));
        assert_eq!((over.family, over.align), (Family::SourceSerif4, Align::Left));

        let mut project = Project::from_json(SAMPLE).unwrap();
        project.styles.insert("accent".into(), Style { size: Some(0.0), ..Default::default() });
        assert!(project.validate().unwrap_err().to_string().contains("style accent: the size is 0"));
    }

    #[test]
    fn the_spine_of_a_sheet_is_where_its_pages_meet() {
        let mut project = Project::from_json(SAMPLE).unwrap();
        project.pages.push(Page::new("p2", 200.0, 260.0));
        project.pages.push(Page::new("p3", 200.0, 260.0));
        project.spreads.push(Spread { id: "s1".into(), pages: vec!["p1".into(), "p2".into()], gap: 6.0, spine: 4.0, ..Default::default() });
        let sheets = sheets(&project).unwrap();
        // The spread, then the page on its own.
        assert_eq!(sheets.len(), 2);
        // The first page's far edge, the bleed in, and half the gap.
        assert_eq!(spine_of(&sheets[0], &project), Some(SheetSpine { at: 3.0 + 200.0 + 3.0, half: 4.0 }));
        assert_eq!(spine_of(&sheets[1], &project), None);
    }
}
