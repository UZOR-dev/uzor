//! The document as data: a project of assets and pages, the spreads that join
//! pages, and the objects on them.
//!
//! Everything here is owned plain data with `Serialize` and `Deserialize`, so
//! an agent reads a project, changes one object by its id and renders again.
//! A field this version does not know is an error when the project is read,
//! never something dropped in silence.

use serde::{Deserialize, Serialize};

use super::colour;
use super::error::Error;
use super::path;

/// The layout of the project file. Bumped when a field changes its meaning.
pub const FORMAT_VERSION: u32 = 1;

/// Millimetres in points. Every length of a project is in points (`1 pt = 1/72 in`).
pub const MM: f64 = 25.4 / 72.0;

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
}

/// One image file of the project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
    /// The paper, as a CSS hex colour. `None` leaves it transparent.
    #[serde(default)]
    pub background: Option<String>,
    /// Bottom first: the last object paints on top.
    #[serde(default)]
    pub objects: Vec<Object>,
}

impl Page {
    /// A transparent page with nothing on it.
    pub fn new(id: impl Into<String>, width: f64, height: f64) -> Self {
        Self { id: id.into(), width, height, bleed: 0.0, background: None, objects: Vec::new() }
    }
}

/// Two facing pages read as one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spread {
    pub id: String,
    /// One or two page ids, left to right.
    pub pages: Vec<String>,
    /// Between the trim boxes of the pages, in points.
    #[serde(default)]
    pub gap: f64,
    /// Placed in spread coordinates: the origin is the top-left corner of the
    /// first page's trim box. They may cross a page boundary.
    #[serde(default)]
    pub objects: Vec<Object>,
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

/// A sharp copy of the object behind it, moved by `x` and `y` points. Sharp on
/// purpose: a blur would not survive every backend the same way.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shadow {
    pub color: String,
    pub x: f64,
    pub y: f64,
}

/// One object of a page: what it shows, where, and how it is drawn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Object {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// From the top-left corner of the page (or spread, or group) to this
    /// object's own.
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
    /// An image whose alpha clips this object. Images only in this version.
    #[serde(default)]
    pub mask: Option<String>,
    #[serde(default)]
    pub stroke: Option<Stroke>,
    /// Not on a group in this version.
    #[serde(default)]
    pub shadow: Option<Shadow>,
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
            content,
        }
    }

    /// Where the object sits.
    pub fn frame(&self) -> Frame {
        Frame::new(self.x, self.y, self.width, self.height)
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextContent {
    /// Each line is its own paragraph; an empty line adds [`TextStyle::paragraph_gap`].
    pub text: String,
    #[serde(default)]
    pub style: TextStyle,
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
        }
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroupContent {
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

fn check_objects(project: &Project, objects: &[Object], seen: &mut Vec<String>) -> Result<(), Error> {
    for object in objects {
        unique(seen, &object.id, "object")?;
        length(object.x, &format!("object {}: x", object.id))?;
        length(object.y, &format!("object {}: y", object.id))?;
        length(object.width, &format!("object {}: the width", object.id))?;
        length(object.height, &format!("object {}: the height", object.id))?;
        let t = object.transform;
        if !(t.rotation.is_finite() && t.scale_x.is_finite() && t.scale_y.is_finite() && t.scale_x != 0.0 && t.scale_y != 0.0)
        {
            return Err(Error::Project(format!("object {}: a scale is 0 or not a number", object.id)));
        }
        if !(0.0..=1.0).contains(&object.opacity) {
            return Err(Error::Project(format!("object {}: opacity is {}, not between 0 and 1", object.id, object.opacity)));
        }
        if let Some(stroke) = &object.stroke {
            colour(&stroke.color, &format!("object {}: the stroke colour", object.id))?;
            length(stroke.width, &format!("object {}: the stroke width", object.id))?;
        }
        if let Some(shadow) = &object.shadow {
            if !shadow.x.is_finite() || !shadow.y.is_finite() {
                return Err(Error::Project(format!("object {}: the shadow offset is not a number", object.id)));
            }
            colour(&shadow.color, &format!("object {}: the shadow colour", object.id))?;
        }
        match &object.content {
            Content::Image(picture) | Content::Reference(picture) => {
                if project.asset(&picture.asset).is_none() {
                    return Err(Error::Project(format!("object {}: there is no asset {}", object.id, picture.asset)));
                }
            }
            Content::Text(text) => {
                let style = &text.style;
                colour(&style.color, &format!("object {}: the text colour", object.id))?;
                if !(style.size.is_finite() && style.size > 0.0) {
                    return Err(Error::Project(format!("object {}: the text size is {}, not above 0", object.id, style.size)));
                }
                if !(style.letter_spacing.is_finite() && style.letter_spacing >= 0.0) {
                    return Err(Error::Project(format!("object {}: the letter spacing is {}, not 0 or more", object.id, style.letter_spacing)));
                }
                if let Some(h) = style.line_height {
                    length(h, &format!("object {}: the line height", object.id))?;
                }
                length(style.paragraph_gap, &format!("object {}: the paragraph gap", object.id))?;
                length(style.inset, &format!("object {}: the text inset", object.id))?;
            }
            Content::Shape(shape) => {
                path::parse(&shape.path).map_err(|e| Error::Project(format!("object {}: {e}", object.id)))?;
                if let Some(fill) = &shape.fill {
                    colour(fill, &format!("object {}: the fill colour", object.id))?;
                }
                if let Some((w, h)) = shape.viewbox {
                    if !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0) {
                        return Err(Error::Project(format!("object {}: the viewbox is not a size", object.id)));
                    }
                }
            }
            Content::Group(group) => check_objects(project, &group.children, seen)?,
        }
        if let Some(mask) = &object.mask {
            if !matches!(object.content, Content::Image(_)) {
                return Err(Error::Project(format!("object {}: a mask goes on an image in this version", object.id)));
            }
            if project.asset(mask).is_none() {
                return Err(Error::Project(format!("object {}: there is no asset {mask}", object.id)));
            }
        }
        if object.shadow.is_some() && matches!(object.content, Content::Group(_)) {
            return Err(Error::Project(format!("object {}: a shadow does not go on a group in this version", object.id)));
        }
    }
    Ok(())
}

impl Project {
    /// An empty project of no pages.
    pub fn new(name: impl Into<String>) -> Self {
        Self { version: FORMAT_VERSION, name: name.into(), assets: Vec::new(), pages: Vec::new(), spreads: Vec::new() }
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
            if let Some(background) = &page.background {
                colour(background, &format!("page {}: the background", page.id))?;
            }
            check_objects(self, &page.objects, &mut Vec::new())?;
        }
        let mut members = Vec::new();
        for spread in &self.spreads {
            unique(&mut sheets, &spread.id, "spread")?;
            length(spread.gap, &format!("spread {}: the gap", spread.id))?;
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
            check_objects(self, &spread.objects, &mut Vec::new())?;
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
    fn a_mask_stays_on_an_image() {
        let on_text = SAMPLE.replace(r#""id": "title", "kind": "text""#, r#""id": "title", "kind": "text", "mask": "mask""#);
        assert!(Project::from_json(&on_text).unwrap_err().to_string().contains("a mask goes on an image"));
        let on_image = SAMPLE.replace(r#""asset": "portrait-cut", "x""#, r#""asset": "portrait-cut", "mask": "mask", "x""#);
        assert!(Project::from_json(&on_image).is_ok());
    }

    #[test]
    fn a_spread_stands_where_its_first_page_does() {
        let mut project = Project::from_json(SAMPLE).unwrap();
        project.pages.push(Page::new("p2", 200.0, 260.0));
        project.pages.push(Page::new("p3", 100.0, 100.0));
        project.spreads.push(Spread { id: "s1".into(), pages: vec!["p1".into(), "p2".into()], gap: 6.0, objects: Vec::new() });
        assert!(project.validate().is_ok());

        let sheets = sheets(&project).unwrap();
        assert_eq!(sheets.iter().map(|sheet| sheet.id.as_str()).collect::<Vec<_>>(), ["s1", "p3"]);
        // Two pages, the gap between them, and the bleed of the first on every side.
        assert_eq!((sheets[0].width, sheets[0].height, sheets[0].bleed), (200.0 + 6.0 + 200.0 + 6.0, 260.0 + 6.0, 3.0));
        assert_eq!(sheets[0].pages[0], SheetPage { x: 3.0, y: 3.0, page: "p1".into() });
        assert_eq!(sheets[0].pages[1], SheetPage { x: 3.0 + 200.0 + 6.0, y: 3.0, page: "p2".into() });
        assert_eq!((sheets[1].width, sheets[1].bleed), (100.0, 0.0));

        project.spreads.push(Spread { id: "s2".into(), pages: vec!["p2".into()], gap: 0.0, objects: Vec::new() });
        assert!(project.validate().unwrap_err().to_string().contains("on two spreads"));
    }

    #[test]
    fn an_object_is_found_and_changed_by_id() {
        let mut project = Project::from_json(SAMPLE).unwrap();
        let inner = Object::new("inner", Content::Text(TextContent { text: "deep".into(), style: TextStyle::default() }));
        let group = Object::new("group", Content::Group(GroupContent { children: vec![inner] }));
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
}
