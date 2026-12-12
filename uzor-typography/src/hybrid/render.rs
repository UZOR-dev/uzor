//! A sheet as PNG bytes, and the document as one PDF. Both call the same
//! painter, so they show the same thing.

use uzor_export::{ExportSpec, PdfBuilder, PdfFontCache, PdfPageSpec, PdfRenderContext, render_to_png};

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

/// Every sheet, in order, as one PDF. The text stays text, and each page
/// carries its trim box and its bleed box.
pub fn pdf(
    project: &Project,
    bitmaps: &Bitmaps,
    sheets: &[Sheet],
    options: &PaintOptions,
) -> Result<(Vec<u8>, Vec<PaintReport>), Error> {
    let mut builder = PdfBuilder::new();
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
    use crate::hybrid::model::{
        Asset, Content, Fit, GroupContent, Object, Page, Picture, Policy, ShapeContent, Spread, TextContent, TextStyle, sheets,
    };
    use crate::hybrid::paint::placed;
    use crate::hybrid::sha256;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const NONE: PaintOptions = PaintOptions { show_reference: false };

    /// A project of one white 40 × 30 page and one asset: `blue.png`, an
    /// opaque image of `width` × `height` pixels.
    fn project(width: u32, height: u32) -> (Project, Bitmaps) {
        let mut bitmap = Bitmap::new(width, height);
        for px in bitmap.rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&BLUE);
        }
        let bytes = bitmap.encode_png().unwrap();
        let mut project = Project::new("Sheet");
        project.assets.push(Asset {
            id: "blue".into(),
            sha256: sha256::hex(&bytes),
            width,
            height,
            derived: None,
            policy: Policy::default(),
        });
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
        project.assets.push(Asset { id: "black".into(), sha256: sha256::hex(&black.encode_png().unwrap()), width: 4, height: 4, derived: None, policy: Policy::default() });
        let mut it = image("blue").at(10.0, 10.0, 20.0, 10.0);
        it.mask = Some("black".into());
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
        project.pages[0].objects.push(Object::new("pile", Content::Group(GroupContent { children: vec![child] })).at(10.0, 0.0, 20.0, 5.0));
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
        let (png, _) = render(&project, &bitmaps, &PaintOptions { show_reference: true });
        assert_eq!(pixel(&png, 20, 15), BLUE);
    }

    #[test]
    fn text_that_does_not_fit_is_reported_and_stays_in_its_frame() {
        let (mut project, bitmaps) = project(4, 4);
        let text = |text: &str| Content::Text(TextContent { text: text.into(), style: TextStyle::default() });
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
            Object::new("title", Content::Text(TextContent { text: "Привет".into(), style: TextStyle::default() })).at(0.0, 15.0, 40.0, 10.0),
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
}
