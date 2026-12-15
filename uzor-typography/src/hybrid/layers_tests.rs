use super::*;
use crate::hybrid::model::{GroupContent, Spread, sheets};
use uzor_export::RgbaImage;

const WHITE: [u8; 4] = [255; 4];
const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];

fn project(objects: Vec<Object>) -> Project {
    let mut project = Project::new("Layers");
    let mut page = Page::new("p", 48.0, 32.0);
    page.objects = objects;
    project.pages.push(page);
    project
}

fn group(id: &str, children: Vec<Object>) -> Object {
    Object::new(id, Content::Group(GroupContent { children, ..Default::default() }))
}

fn solid(id: &str, color: &str) -> Object {
    Object::new(id, Content::Shape(ShapeContent {
        path: "M0 0 H1 V1 H0 Z".into(), viewbox: Some((1.0, 1.0)), fill: Some(color.into()),
    }))
}

fn render(project: &Project, resolver: Option<&dyn FrameResolver>) -> (RgbaImage, PaintReport) {
    let sheet = sheets(project).unwrap().remove(0);
    let spec = ExportSpec { width_px: sheet.width as u32, height_px: sheet.height as u32, dpr: 1.0, background: Some(WHITE) };
    let options = PaintOptions { raster_ppi: 72.0, ..Default::default() };
    let bitmaps = Bitmaps::default();
    let mut report = None;
    let pixels = render_to_rgba(&spec, |ctx| {
        let painted = match resolver {
            Some(resolver) => paint_sheet_with(ctx, project, &bitmaps, &sheet, &options, resolver),
            None => paint_sheet(ctx, project, &bitmaps, &sheet, &options),
        };
        report = Some(painted.unwrap());
    }).unwrap();
    (pixels, report.unwrap())
}

fn pixel(image: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * image.width + x) * 4) as usize;
    image.rgba[at..at + 4].try_into().unwrap()
}

struct Blue<'a>(FrameId<'a>);

fn on_page<'a>(path: &'a [&'a str]) -> Blue<'a> {
    Blue(FrameId { sheet: "p", owner: FrameOwner::Page("p"), path })
}

impl FrameResolver for Blue<'_> {
    fn paint_frame(&self, ctx: &mut dyn RenderContext, id: FrameId<'_>, size: (f64, f64), ink: Option<&str>) -> Result<bool, Error> {
        if self.0 != id {
            // A decline must restore both the local clip and other state.
            ctx.translate(100.0, 0.0);
            ctx.set_global_alpha(0.0);
            return Ok(false);
        }
        ctx.set_fill_color(ink.unwrap_or("#0000ff"));
        // Deliberately overshoot all four edges.
        ctx.fill_rect(-3.0, -3.0, size.0 + 6.0, size.1 + 6.0);
        Ok(true)
    }
}

#[test]
fn live_content_stays_inside_the_transformed_group_and_behind_later_objects() {
    let mut slot = group("slot", vec![]).at(10.0, 8.0, 12.0, 8.0);
    slot.transform.origin_x = 0.0;
    slot.transform.scale_x = 2.0;
    let cover = solid("cover", "#00ff00").at(18.0, 8.0, 4.0, 8.0);
    let (image, report) = render(&project(vec![slot, cover]), Some(&on_page(&["slot"])));
    assert_eq!(report, PaintReport::default());
    assert_eq!(pixel(&image, 11, 10), BLUE);
    assert_eq!(pixel(&image, 19, 10), GREEN);
    assert_eq!(pixel(&image, 32, 10), BLUE);
    for (x, y) in [(8, 10), (35, 10), (12, 6), (12, 17)] {
        assert_eq!(pixel(&image, x, y), WHITE);
    }
}

#[test]
fn decline_matches_static_paint_including_overhang_and_diagnostics() {
    let red = solid("red", "#ff0000").at(0.0, 0.0, 16.0, 8.0);
    let missing = Object::new("missing", Content::Image(Picture { asset: "absent".into(), fit: Fit::Stretch }))
        .at(0.0, 0.0, 4.0, 4.0);
    let project = project(vec![group("slot", vec![red, missing]).at(4.0, 4.0, 8.0, 8.0)]);
    let original = render(&project, None);
    assert_eq!(pixel(&original.0, 16, 6), RED);
    assert_eq!(original.1.missing_assets, ["missing"]);
    assert_eq!(render(&project, Some(&on_page(&["other"]))), original);

    let (live, report) = render(&project, Some(&on_page(&["slot"])));
    assert_eq!(pixel(&live, 6, 6), BLUE);
    assert_eq!(pixel(&live, 16, 6), WHITE);
    assert_eq!(report, PaintReport::default());
}

#[test]
fn duplicate_group_ids_resolve_by_sheet_owner_and_full_path() {
    let branch = |name, x, y| {
        let red = solid("red", "#ff0000").at(0.0, 0.0, 6.0, 6.0);
        let slot = group("slot", vec![red]).at(2.0, 1.0, 6.0, 6.0);
        group(name, vec![slot]).at(x, y, 10.0, 10.0)
    };
    let mut project = project(vec![branch("left", 0.0, 0.0), branch("right", 12.0, 0.0)]);
    let mut second = Page::new("q", 48.0, 32.0);
    second.objects.push(branch("right", 0.0, 0.0));
    project.pages.push(second);
    project.spreads.push(Spread {
        id: "pair".into(), pages: vec!["p".into(), "q".into()],
        objects: vec![branch("right", 12.0, 12.0)], ..Default::default()
    });
    for (owner, target) in [(FrameOwner::Page("p"), (16, 3)), (FrameOwner::Page("q"), (52, 3)), (FrameOwner::Spread("pair"), (16, 15))] {
        let binding = Blue(FrameId { sheet: "pair", owner, path: &["right", "slot"] });
        let (image, _) = render(&project, Some(&binding));
        for point in [(4, 3), (16, 3), (52, 3), (16, 15)] {
            assert_eq!(pixel(&image, point.0, point.1), if point == target { BLUE } else { RED });
        }
    }
}

#[test]
fn nested_opacity_is_applied_once_with_and_without_a_raster_mask() {
    let mut slot = group("slot", vec![]).at(2.0, 2.0, 16.0, 10.0);
    slot.opacity = 0.5;
    let mut outer = group("outer", vec![slot]).at(4.0, 4.0, 20.0, 16.0);
    outer.opacity = 0.5;
    let mut project = project(vec![outer]);
    let binding = on_page(&["outer", "slot"]);
    let (plain, _) = render(&project, Some(&binding));
    project.pages[0].objects[0].mask = Some(Mask::Gradient(GradientMask {
        from: (6.0, 0.0), to: (14.0, 0.0), stops: vec![(0.0, 1.0), (1.0, 0.0)],
    }));
    let (masked, _) = render(&project, Some(&binding));
    for image in [&plain, &masked] {
        let [r, g, b, a] = pixel(image, 8, 8);
        assert!(r.abs_diff(191) <= 1 && g.abs_diff(191) <= 1);
        assert_eq!([b, a], [255, 255]);
        assert_eq!(pixel(image, 4, 8), WHITE); // hole inside the outer group
    }
    assert_ne!(pixel(&plain, 20, 8), WHITE);
    assert_eq!(pixel(&masked, 20, 8), WHITE);
}

#[test]
fn nested_live_content_uses_shadow_ink_and_intersects_both_paths() {
    let mut slot = group("slot", vec![]).at(1.0, 1.0, 10.0, 10.0);
    slot.clip = Some(ClipPath { path: "M0 0 H5 V10 H0 Z".into(), viewbox: None });
    slot.mask = Some(Mask::Path(ClipPath { path: "M0 0 H10 V5 H0 Z".into(), viewbox: None }));
    let mut outer = group("outer", vec![slot]).at(3.0, 3.0, 12.0, 12.0);
    outer.shadow = Some(Shadow::new("#ff0000", 16.0, 0.0));
    let (image, _) = render(&project(vec![outer]), Some(&on_page(&["outer", "slot"])));
    assert_eq!(pixel(&image, 6, 6), BLUE);
    assert_eq!(pixel(&image, 22, 6), RED);
    for (x, y) in [(12, 6), (6, 12), (28, 6), (22, 12)] {
        assert_eq!(pixel(&image, x, y), WHITE);
    }
}

struct Fail;

impl FrameResolver for Fail {
    fn paint_frame(&self, ctx: &mut dyn RenderContext, _: FrameId<'_>, _: (f64, f64), _: Option<&str>) -> Result<bool, Error> {
        ctx.translate(100.0, 0.0);
        ctx.set_global_alpha(0.0);
        Err(Error::Export("stopped".into()))
    }
}

#[test]
fn hidden_transparent_and_missing_mask_groups_do_not_reach_the_resolver() {
    let mut hidden = group("hidden", vec![]).at(0.0, 0.0, 10.0, 10.0);
    hidden.visible = false;
    let mut clear = group("clear", vec![]).at(0.0, 0.0, 10.0, 10.0);
    clear.opacity = 0.0;
    let mut missing = group("missing", vec![]).at(0.0, 0.0, 10.0, 10.0);
    missing.mask = Some(Mask::Asset("absent".into()));
    let (image, report) = render(&project(vec![hidden, clear, missing]), Some(&Fail));
    assert_eq!(report.missing_assets, ["missing"]);
    assert_eq!(pixel(&image, 5, 5), WHITE);
}

#[test]
fn a_resolver_error_restores_the_caller_even_inside_a_shadow() {
    let mut slot = group("slot", vec![]).at(12.0, 8.0, 8.0, 8.0);
    slot.shadow = Some(Shadow::new("#ff0000", 10.0, 0.0));
    let project = project(vec![slot]);
    let sheet = sheets(&project).unwrap().remove(0);
    let spec = ExportSpec { width_px: 48, height_px: 32, dpr: 1.0, background: Some(WHITE) };
    let image = render_to_rgba(&spec, |ctx| {
        ctx.translate(1.0, 1.0);
        ctx.set_fill_color("#00ff00");
        let result = paint_sheet_with(ctx, &project, &Bitmaps::default(), &sheet, &PaintOptions::default(), &Fail);
        assert!(matches!(result, Err(Error::Export(why)) if why == "stopped"));
        ctx.fill_rect(0.0, 0.0, 2.0, 2.0);
    }).unwrap();
    assert_eq!(pixel(&image, 1, 1), GREEN);
    assert_eq!(pixel(&image, 0, 0), WHITE);
}

#[test]
fn live_map_prunes_only_the_replaced_occurrence() {
    use crate::hybrid::frame_map::{self, Owner};
    let nested = || {
        let fallback = group("fallback", vec![]).at(1.0, 1.0, 2.0, 2.0);
        group("outer", vec![fallback]).at(2.0, 2.0, 10.0, 10.0)
    };
    let mut book = project(vec![nested()]);
    book.pages.push(Page::new("q", 48.0, 32.0));
    book.spreads.push(Spread {
        id:"pair".into(), pages: vec!["p".into(), "q".into()],
        objects: vec![nested()], ..Default::default()
    });
    let sheet = sheets(&book).unwrap().remove(0);
    let bind = Blue(FrameId { sheet:"pair", owner:FrameOwner::Spread("pair"), path:&["outer"] });
    assert_eq!(frame_map::frames(&book, &sheet).len(), 4);
    let live = frame_map::frames_with(&book, &sheet, |id| id == bind.0);
    assert_eq!(live.len(), 3);
    assert_eq!(live[1].ancestry, ["outer","fallback"]);
    assert!(matches!(live[1].owner, Owner::Page { .. }));
    assert_eq!(live[2].ancestry, ["outer"]);
    assert!(matches!(live[2].owner, Owner::Spread { .. }));
    assert_eq!(pixel(&render(&book, Some(&bind)).0, 3, 3), BLUE);
}

#[test]
fn extreme_inverse_declines_input_even_if_paint_visits_the_group() {
    use std::cell::Cell;
    struct Visits(Cell<usize>);
    impl FrameResolver for Visits {
        fn paint_frame(&self, _: &mut dyn RenderContext, _: FrameId<'_>, _: (f64,f64), _: Option<&str>) -> Result<bool, Error> {
            self.0.set(self.0.get()+1);
            Ok(false)
        }
    }
    let mut g = group("g", vec![group("child", vec![]).at(0.0,0.0,1.0,1.0)]).at(0.0,0.0,10.0,10.0);
    g.transform.scale_x = 1e-13;
    let book = project(vec![g]);
    let sheet = sheets(&book).unwrap().remove(0);
    let visits = Visits(Cell::new(0));
    render(&book, Some(&visits));
    assert_eq!(visits.0.get(), 2);
    assert!(crate::hybrid::frame_map::frames(&book, &sheet).is_empty());
}
