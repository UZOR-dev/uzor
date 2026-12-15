//! A sheet as PNG bytes, and the document as one PDF. Both call the same
//! painter, so they show the same thing.

use uzor_export::{ExportSpec, OutputIntent, PdfBuilder, PdfFontCache, PdfPageSpec, PdfRenderContext, PdfX, render_to_jpeg, render_to_png};

use super::asset::Bitmaps;
use super::error::Error;
use super::model::{Project, Sheet};
use super::paint::{PaintOptions, PaintReport, paint_sheet};

/// White: the paper a proof is usually shown on.
pub const WHITE: [u8; 4] = [255, 255, 255, 255];

/// The sheet as a PNG. `scale` is the number of pixels per point (2.0 is
/// 144 dpi); `background` is what shows where nothing is drawn.
pub fn sheet_png(
    project: &Project,
    bitmaps: &Bitmaps,
    sheet: &Sheet,
    scale: f64,
    options: &PaintOptions,
    background: Option<[u8; 4]>,
) -> Result<(Vec<u8>, PaintReport), Error> {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let pixels = |points: f64| (points * scale).ceil().clamp(1.0, u32::MAX as f64) as u32;
    let spec = ExportSpec { width_px: pixels(sheet.width), height_px: pixels(sheet.height), dpr: scale, background };
    let mut painted = Ok(PaintReport::default());
    let bytes = render_to_png(&spec, |ctx| {
        ctx.scale(scale, scale);
        painted = paint_sheet(ctx, project, bitmaps, sheet, options);
    })
    .map_err(|e| Error::Export(e.to_string()))?;
    Ok((bytes, painted?))
}

/// The sheet as a JPEG: a proof for a screen, the drawing flattened onto
/// `paper`. `scale` is the number of pixels per point. A JPEG is never what
/// goes to print.
pub fn sheet_jpeg(
    project: &Project,
    bitmaps: &Bitmaps,
    sheet: &Sheet,
    scale: f64,
    options: &PaintOptions,
    paper: [u8; 3],
) -> Result<(Vec<u8>, PaintReport), Error> {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    // A JPEG stops at 65535 pixels a side.
    let pixels = |points: f64| (points * scale).ceil().clamp(1.0, 65535.0) as u32;
    let spec = ExportSpec { width_px: pixels(sheet.width), height_px: pixels(sheet.height), dpr: scale, background: None };
    let mut painted = Ok(PaintReport::default());
    let bytes = render_to_jpeg(&spec, paper, |ctx| {
        ctx.scale(scale, scale);
        painted = paint_sheet(ctx, project, bitmaps, sheet, options);
    })
    .map_err(|e| Error::Export(e.to_string()))?;
    Ok((bytes, painted?))
}

/// Every sheet, in order, as one PDF. The text stays text, and each page
/// carries its trim box and its bleed box.
pub fn pdf(
    project: &Project,
    bitmaps: &Bitmaps,
    sheets: &[Sheet],
    options: &PaintOptions,
) -> Result<(Vec<u8>, Vec<PaintReport>), Error> {
    build_pdf(project, bitmaps, sheets, options, None)
}

/// What a PDF made for print says of its colour, as a PDF/X-4 output
/// intent: the one thing print shops read.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfXOptions {
    /// What the profile is called in the print trade, as `"FOGRA39L"` is
    /// for a coated CMYK sheet. `None` takes the name the profile gives
    /// itself, and `Custom` when it gives none.
    pub identifier: Option<String>,
    /// The ICC profile the output is in, as the bytes of its file. `None`
    /// is sRGB, which is what the document is taken to be in.
    pub icc: Option<Vec<u8>>,
}

impl Default for PdfXOptions {
    /// sRGB, by its own name.
    fn default() -> Self {
        Self { identifier: None, icc: None }
    }
}

/// [`pdf`] as PDF/X-4: with an output intent, the document's id and the
/// PDF/X version in its metadata, and `/Trapped` set. What makes a file
/// PDF/X-4 and cannot be checked here is that every glyph is drawn with an
/// embedded font: the painter draws with the bundled ones, which are.
/// Nothing is flattened for it.
pub fn pdf_x(
    project: &Project,
    bitmaps: &Bitmaps,
    sheets: &[Sheet],
    options: &PaintOptions,
    x: &PdfXOptions,
) -> Result<(Vec<u8>, Vec<PaintReport>), Error> {
    let icc = x.icc.clone().unwrap_or_else(|| super::profile::srgb().to_vec());
    let named = super::profile::name(&icc).unwrap_or_default();
    let identifier = x.identifier.clone().filter(|name| !name.is_empty()).or_else(|| (!named.is_empty()).then_some(named)).unwrap_or_else(|| "Custom".to_owned());
    let intent = OutputIntent { identifier: identifier.clone(), info: format!("{identifier}: the colour profile the output is in"), icc };
    build_pdf(project, bitmaps, sheets, options, Some(PdfX { document_id: None, intent }))
}

fn build_pdf(
    project: &Project,
    bitmaps: &Bitmaps,
    sheets: &[Sheet],
    options: &PaintOptions,
    pdfx: Option<PdfX>,
) -> Result<(Vec<u8>, Vec<PaintReport>), Error> {
    let mut builder = PdfBuilder::new();
    if let Some(pdfx) = pdfx {
        builder.set_pdfx(pdfx);
    }
    let mut fonts = PdfFontCache::new();
    let mut reports = Vec::new();
    for sheet in sheets {
        let report;
        let content = {
            let mut ctx = PdfRenderContext::new(1.0, &mut builder, &mut fonts);
            report = paint_sheet(&mut ctx, project, bitmaps, sheet, options)?;
            ctx.finish()
        };
        builder
            .add_page(PdfPageSpec {
                width_pt: sheet.width,
                height_pt: sheet.height,
                raster: None,
                raster_px: (0, 0),
                text_runs: Vec::new(),
                links: Vec::new(),
                content,
                trim: Some((sheet.bleed, sheet.bleed, sheet.width - 2.0 * sheet.bleed, sheet.height - 2.0 * sheet.bleed)),
                bleed: Some((0.0, 0.0, sheet.width, sheet.height)),
            })
            .map_err(|e| Error::Export(e.to_string()))?;
        reports.push(report);
    }
    Ok((builder.finish(), reports))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hybrid::asset::Bitmap;
    use crate::hybrid::model::{Asset, Content, Fit, GroupContent, Mask, Object, Page, Picture, ShapeContent, Spread, TextContent, sheets};
    use crate::hybrid::paint::placed;
    use crate::hybrid::sha256;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const NONE: PaintOptions = PaintOptions { show_reference: false, raster_ppi: 300.0, guides: false };

    /// A project of one white 40 × 30 page and one asset: `blue.png`, an
    /// opaque image of `width` × `height` pixels.
    fn project(width: u32, height: u32) -> (Project, Bitmaps) {
        let mut bitmap = Bitmap::new(width, height);
        for px in bitmap.rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&BLUE);
        }
        let bytes = bitmap.encode_png().unwrap();
        let mut project = Project::new("Sheet");
        project.assets.push(Asset { id: "blue".into(), sha256: sha256::hex(&bytes), width, height, ..Default::default() });
        let mut page = Page::new("p1", 40.0, 30.0);
        page.background = Some("#ffffff".into());
        project.pages.push(page);
        let mut bitmaps = Bitmaps::default();
        bitmaps.insert("blue", bitmap);
        (project, bitmaps)
    }

    /// The first sheet as a PNG at one pixel per point, decoded.
    fn render(project: &Project, bitmaps: &Bitmaps, options: &PaintOptions) -> (Bitmap, PaintReport) {
        let sheet = sheets(project).unwrap().remove(0);
        let (bytes, report) = sheet_png(project, bitmaps, &sheet, 1.0, options, None).unwrap();
        (Bitmap::decode_png(&bytes).unwrap(), report)
    }

    fn pixel(bitmap: &Bitmap, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * bitmap.width + x) * 4) as usize;
        bitmap.rgba[at..at + 4].try_into().unwrap()
    }

    /// An object showing `asset`, named after it.
    fn image(asset: &str) -> Object {
        Object::new(asset, Content::Image(Picture { asset: asset.into(), fit: Fit::Stretch }))
    }

    #[test]
    fn the_bleed_is_part_of_the_sheet_and_the_paper_covers_it() {
        let (mut project, bitmaps) = project(4, 4);
        project.pages[0].bleed = 2.0;
        project.pages[0].background = Some("#ff0000".into());
        let (png, report) = render(&project, &bitmaps, &NONE);
        assert_eq!((png.width, png.height), (44, 34));
        assert_eq!(report, PaintReport::default());
        // The paper reaches out into the bleed, and stops at the sheet's edge.
        assert_eq!(pixel(&png, 0, 0), RED);
        assert_eq!(pixel(&png, 43, 33), RED);

        // Without paper the bleed margin stays transparent.
        project.pages[0].background = None;
        let (png, _) = render(&project, &bitmaps, &NONE);
        assert_eq!(pixel(&png, 0, 0), [0, 0, 0, 0]);
    }

    #[test]
    fn an_image_is_drawn_in_its_frame_and_nowhere_else() {
        let (mut project, bitmaps) = project(4, 4);
        project.pages[0].objects.push(image("blue").at(10.0, 10.0, 20.0, 10.0));
        let (png, report) = render(&project, &bitmaps, &NONE);
        assert_eq!(report, PaintReport::default());
        assert_eq!(pixel(&png, 20, 15), BLUE);
        assert_eq!(pixel(&png, 5, 5), WHITE);
        assert_eq!(pixel(&png, 35, 15), WHITE);
    }

    #[test]
    fn an_image_the_project_does_not_have_is_reported_and_not_drawn() {
        let (mut project, bitmaps) = project(4, 4);
        project.pages[0].objects.push(image("blue").at(10.0, 10.0, 20.0, 10.0));
        project.pages[0].objects.push(image("gone").at(0.0, 0.0, 40.0, 30.0));
        let (png, report) = render(&project, &bitmaps, &NONE);
        assert_eq!(report.missing_assets, ["gone"]);
        assert_eq!(pixel(&png, 20, 15), BLUE);
    }

    #[test]
    fn a_mask_on_an_image_cuts_what_the_mask_cuts() {
        let (mut project, mut bitmaps) = project(4, 4);
        let black = Bitmap::new(4, 4);
        bitmaps.insert("black", black.clone());
        project.assets.push(Asset { id: "black".into(), sha256: sha256::hex(&black.encode_png().unwrap()), width: 4, height: 4, ..Default::default() });
        let mut it = image("blue").at(10.0, 10.0, 20.0, 10.0);
        it.mask = Some(Mask::Asset("black".into()));
        project.pages[0].objects.push(it);
        let (png, report) = render(&project, &bitmaps, &NONE);
        assert_eq!(report, PaintReport::default());
        assert_eq!(pixel(&png, 20, 15), WHITE);
    }

    #[test]
    fn a_rotation_turns_the_image_inside_its_frame() {
        let (mut project, bitmaps) = project(4, 4);
        let mut it = image("blue").at(0.0, 0.0, 40.0, 20.0);
        it.transform.rotation = 90.0;
        project.pages[0].objects.push(it);
        let (png, _) = render(&project, &bitmaps, &NONE);
        // 40 × 20 about its centre is 20 × 40 afterwards, so it now spans the height and the middle of the width.
        assert_eq!(pixel(&png, 20, 25), BLUE);
        assert_eq!(pixel(&png, 5, 10), WHITE);
    }

    #[test]
    fn disabled_adjustments_leave_source_pixels_unchanged() {
        let (mut project, bitmaps) = project(4, 4);
        project.pages[0].objects.push(image("blue").at(0.0, 0.0, 10.0, 10.0));
        project.pages[0].objects.push(Object::new("grey", Content::Adjustment(crate::hybrid::model::Adjustment {
            saturation: 0.0, ..Default::default()
        })).at(0.0, 0.0, 1.0, 1.0));
        let sample = |p: &Project| pixel(&render(p, &bitmaps, &NONE).0, 5, 5);
        assert_ne!(sample(&project), BLUE);
        project.pages[0].objects[1].visible = false;
        assert_eq!(sample(&project), BLUE);
        project.pages[0].objects[1].visible = true;
        project.pages[0].objects[1].opacity = 0.0;
        assert_eq!(sample(&project), BLUE);
    }

    #[test]
    fn opacity_is_applied_once_per_ancestor_and_object() {
        let (mut project, bitmaps) = project(4, 4);
        let mut single = image("blue").at(0.0, 0.0, 10.0, 10.0);
        single.opacity = 0.5;
        let mut child = Object::new("child", Content::Shape(ShapeContent {
            path: "M0 0 H10 V10 H0 Z".into(), viewbox: None, fill: Some("#0000ff".into()),
        })).at(0.0, 0.0, 10.0, 10.0);
        child.opacity = 0.5;
        let mut group = Object::new("parent", Content::Group(GroupContent {
            children: vec![child], ..Default::default()
        })).at(20.0, 0.0, 10.0, 10.0);
        group.opacity = 0.5;
        project.pages[0].objects.extend([single, group]);
        let (png, _) = render(&project, &bitmaps, &NONE);
        for (x, expected) in [(5, 128u8), (25, 191u8)] {
            let rgba = pixel(&png, x, 5);
            // Blue on opaque white at 1/2 or 1/4 alpha, allowing quantization.
            assert!(rgba[0].abs_diff(expected) <= 1 && rgba[1].abs_diff(expected) <= 1, "{x}: {rgba:?}");
            assert_eq!(rgba[2..], [255, 255]);
        }
    }

    #[test]
    fn an_invisible_or_transparent_object_paints_nothing() {
        let (mut project, bitmaps) = project(4, 4);
        let mut hidden = image("blue").at(0.0, 0.0, 40.0, 30.0);
        hidden.visible = false;
        project.pages[0].objects.push(hidden);
        let mut faint = image("blue").at(0.0, 0.0, 40.0, 30.0);
        faint.opacity = 0.0;
        project.pages[0].objects.push(faint);
        let (png, _) = render(&project, &bitmaps, &NONE);
        assert_eq!(pixel(&png, 20, 15), WHITE);
    }

    #[test]
    fn a_group_moves_its_children_and_a_shape_fills_its_path() {
        let (mut project, bitmaps) = project(4, 4);
        project.pages[0].objects.push(
            Object::new("field", Content::Shape(ShapeContent { path: "M0 0 H10 V10 H0 Z".into(), viewbox: Some((10.0, 10.0)), fill: Some("#00ff00".into()) }))
                .at(0.0, 10.0, 20.0, 20.0),
        );
        let child = Object::new("patch", Content::Shape(ShapeContent { path: "M0 0 H10 V10 H0 Z".into(), viewbox: None, fill: Some("#ff0000".into()) }))
            .at(0.0, 0.0, 5.0, 5.0);
        project.pages[0].objects.push(Object::new("pile", Content::Group(GroupContent { children: vec![child], ..Default::default() })).at(10.0, 0.0, 20.0, 5.0));
        let (png, _) = render(&project, &bitmaps, &NONE);
        assert_eq!(pixel(&png, 5, 15), GREEN);
        assert_eq!(pixel(&png, 5, 5), WHITE);
        // The patch sits at the group's origin, which is (10, 0).
        assert_eq!(pixel(&png, 12, 2), RED);
    }

    #[test]
    fn a_reference_is_drawn_only_when_asked_for() {
        let (mut project, bitmaps) = project(4, 4);
        project.pages[0].objects.push(Object::new("ref", Content::Reference(Picture { asset: "blue".into(), fit: Fit::Stretch })).at(0.0, 0.0, 40.0, 30.0));
        let (png, _) = render(&project, &bitmaps, &NONE);
        assert_eq!(pixel(&png, 20, 15), WHITE);
        let (png, _) = render(&project, &bitmaps, &PaintOptions { show_reference: true, ..Default::default() });
        assert_eq!(pixel(&png, 20, 15), BLUE);
    }

    #[test]
    fn text_that_does_not_fit_is_reported_and_stays_in_its_frame() {
        let (mut project, bitmaps) = project(4, 4);
        let text = |text: &str| Content::Text(TextContent { text: text.into(), ..Default::default() });
        project.pages[0].objects.push(Object::new("fits", text("One")).at(0.0, 0.0, 40.0, 20.0));
        project.pages[0].objects.push(Object::new("long", text("A line of text that is much too long for a frame five points tall")).at(0.0, 20.0, 30.0, 5.0));
        let (png, report) = render(&project, &bitmaps, &NONE);
        assert_eq!(report.text_overflow, ["long"]);
        // Something was set: the ink of the first line is darker than the paper.
        assert!(png.rgba.chunks_exact(4).any(|px| px[0] < 128 && px[3] > 0));
    }

    #[test]
    fn a_spread_is_one_sheet_wide_enough_for_its_pages() {
        let (mut project, bitmaps) = project(4, 4);
        project.pages[0].objects.push(image("blue").at(30.0, 0.0, 20.0, 30.0));
        project.pages.push(Page::new("p2", 40.0, 30.0));
        project.pages[1].background = Some("#ffffff".into());
        // Runs over the spine: it belongs to the spread, not to a page.
        project.spreads.push(Spread {
            id: "s1".into(),
            pages: vec!["p1".into(), "p2".into()],
            gap: 0.0,
            objects: vec![Object::new("band", Content::Shape(ShapeContent { path: "M0 0 H10 V10 H0 Z".into(), viewbox: None, fill: Some("#ff0000".into()) })).at(35.0, 10.0, 10.0, 10.0)],
            ..Default::default()
        });

        let all = sheets(&project).unwrap();
        assert_eq!(all.len(), 1);
        let (bytes, _) = sheet_png(&project, &bitmaps, &all[0], 1.0, &NONE, None).unwrap();
        let png = Bitmap::decode_png(&bytes).unwrap();
        assert_eq!((png.width, png.height), (80, 30));
        // The image is the first page's: it is cut at that page's edge.
        assert_eq!(pixel(&png, 34, 15), BLUE);
        assert_eq!(pixel(&png, 45, 15), WHITE);
        // The spread's own band crosses that edge.
        assert_eq!(pixel(&png, 36, 15), RED);
        assert_eq!(pixel(&png, 43, 15), RED);
    }

    #[test]
    fn the_pdf_is_a_pdf_with_the_sheets_in_it() {
        let (mut project, bitmaps) = project(4, 4);
        project.pages[0].objects.push(image("blue").at(0.0, 0.0, 20.0, 10.0));
        project.pages[0].objects.push(
            Object::new("title", Content::Text(TextContent { text: "Привет".into(), ..Default::default() })).at(0.0, 15.0, 40.0, 10.0),
        );
        let all = sheets(&project).unwrap();
        let (bytes, reports) = pdf(&project, &bitmaps, &all, &NONE).unwrap();
        assert_eq!(reports.len(), 1);
        assert!(bytes.starts_with(b"%PDF"));
        let tail = String::from_utf8_lossy(&bytes[bytes.len() - 16..]);
        assert!(tail.trim_end().ends_with("%%EOF"));
        // Every page says where it is trimmed and where it bleeds.
        let text = String::from_utf8_lossy(&bytes).into_owned();
        assert!(text.contains("/TrimBox") && text.contains("/BleedBox"));
    }

    #[test]
    fn an_image_meets_a_frame_by_its_fit() {
        let wide = Bitmap::new(20, 10);
        // 20 × 10 into 40 × 10.
        let (width, height) = (40.0, 10.0);
        // Fill keeps the proportions and crops above and below.
        assert_eq!(placed(Fit::Fill, &wide, width, height), (0.0, -5.0, 40.0, 20.0));
        // Fit keeps the proportions and leaves space on the sides.
        assert_eq!(placed(Fit::Fit, &wide, width, height), (10.0, 0.0, 20.0, 10.0));
        assert_eq!(placed(Fit::Stretch, &wide, width, height), (0.0, 0.0, 40.0, 10.0));
    }

    #[test]
    fn a_sheet_is_a_jpeg_of_the_size_asked() {
        let (mut project, bitmaps) = project(4, 4);
        project.pages[0].objects.push(image("blue").at(0.0, 0.0, 20.0, 10.0));
        let all = sheets(&project).unwrap();
        let sheet = &all[0];
        let (jpg, report) = sheet_jpeg(&project, &bitmaps, sheet, 1.0, &NONE, [255, 255, 255]).unwrap();
        assert_eq!(report, PaintReport::default());
        // A JPEG from its first marker to its last.
        assert!(jpg.starts_with(&[0xff, 0xd8, 0xff]) && jpg.ends_with(&[0xff, 0xd9]));
        // Baseline, three channels, 30 rows of 40: what the frame's header says.
        let at = jpg.windows(2).position(|pair| pair == [0xff, 0xc0]).unwrap();
        assert_eq!(u16::from_be_bytes([jpg[at + 5], jpg[at + 6]]), 30);
        assert_eq!(u16::from_be_bytes([jpg[at + 7], jpg[at + 8]]), 40);
        assert_eq!(jpg[at + 9], 3);
        // Twice the scale is twice the pixels.
        let (jpg, _) = sheet_jpeg(&project, &bitmaps, sheet, 2.0, &NONE, [255, 255, 255]).unwrap();

        let at = jpg.windows(2).position(|pair| pair == [0xff, 0xc0]).unwrap();
        assert_eq!(u16::from_be_bytes([jpg[at + 5], jpg[at + 6]]), 60);
    }

    #[test]
    fn a_pdf_x_file_names_its_profile_and_the_plain_pdf_does_not() {
        let (mut project, bitmaps) = project(4, 4);
        project.pages[0].objects.push(image("blue").at(0.0, 0.0, 20.0, 10.0));
        project.pages[0].objects.push(Object::new("title", Content::Text(TextContent { text: "Привет".into(), ..Default::default() })).at(0.0, 15.0, 40.0, 20.0));
        let all = sheets(&project).unwrap();
        let (bytes, reports) = pdf_x(&project, &bitmaps, &all, &NONE, &PdfXOptions::default()).unwrap();
        assert_eq!(reports.len(), 1);
        let text = String::from_utf8_lossy(&bytes);
        // The output intent, the version in the metadata, and the version of the file itself.
        for needle in ["/GTS_PDFX4", "/OutputIntents", "/DestOutputProfile", "pdfxid:GTS_PDFXVersion", "/Trapped", "%PDF-1.6"] {
            assert!(text.contains(needle), "no {needle} in the PDF");
        }
        // Not trapped, said as the name the information dictionary asks for: never the boolean.
        assert!(text.contains("/Trapped /False"), "the file does not say it is not trapped, as a name");
        // With no profile given, the intent is sRGB by its own name.
        assert!(text.contains("(sRGB IEC61966-2.1)"), "no sRGB named");
        // The plain PDF carries none of it.
        let (plain, _) = pdf(&project, &bitmaps, &all, &NONE).unwrap();
        let plain = String::from_utf8_lossy(&plain);
        assert!(!plain.contains("/GTS_PDFX4") && !plain.contains("/OutputIntents"));
        // A print shop's condition is named as asked.
        let (bytes, _) = pdf_x(&project, &bitmaps, &all, &NONE, &PdfXOptions { identifier: Some("FOGRA39L".into()), icc: Some(crate::hybrid::profile::srgb().to_vec()) }).unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains("(FOGRA39L)"));
    }
}
