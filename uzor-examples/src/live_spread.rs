//! A portable editorial proof: the numbers are invented, and the drawing is procedural.
use uzor::render::{RenderContext, TextAlign, TextBaseline};
#[cfg(test)]
use uzor_export::{render_to_rgba, ExportSpec, RgbaImage};
mod host;
pub use host::{Garden, Hit, Target};
use uzor_office::{chart_view::{ChartView, Rect as Plot}, formula::Cell, linked::{Binding, Kind, Snapshot}, presenter::paint_marks, range_view::{RangeView, Rect as Grid}, workbook::{Range, Sheet}};
use uzor_typography::hybrid::{self, frame_map, paint::{paint_sheet_with, FrameId, FrameResolver}, Bitmaps, PaintOptions, Project};

const PROJECT: &str = r##"{
 "version":1,"name":"Гербарий воображаемого сада",
 "pages":[{"id":"journal","width":1180,"height":760,"background":"#f4f0e5","objects":[
  {"id":"top-rule","kind":"shape","path":"M0 0 H10 V1 H0 Z","viewbox":[10,1],"fill":"#324e42","x":68,"y":48,"width":1044,"height":2},
  {"id":"issue","kind":"text","text":"АТЛАС ТИХОГО САДА    /    ПОЛЕВОЙ ЛИСТ 01","style":{"family":"inter","size":12,"color":"#536b5c"},"x":70,"y":61,"width":600,"height":25},
  {"id":"title","kind":"text","text":"Один сад, две грядки","style":{"family":"source_serif_4","size":54,"color":"#213c31"},"x":66,"y":100,"width":640,"height":78},
  {"id":"intro","kind":"text","text":"С марта по август мы считали новые побеги на одной грядке. Сколько их будет на двух?","style":{"family":"source_serif_4","size":19,"color":"#40554a"},"x":70,"y":189,"width":440,"height":76},
  {"id":"sun","kind":"shape","path":"M50 0 C77 0 100 23 100 50 C100 77 77 100 50 100 C23 100 0 77 0 50 C0 23 23 0 50 0 Z","viewbox":[100,100],"fill":"#ddb873","x":834,"y":68,"width":158,"height":158},
  {"id":"far-hill","kind":"shape","path":"M0 120 C100 20 170 20 250 90 C330 155 400 45 510 40 L510 220 L0 220 Z","viewbox":[510,220],"fill":"#b6c4a8","x":600,"y":128,"width":512,"height":202},
  {"id":"near-hill","kind":"shape","path":"M0 100 C100 150 178 25 275 55 C350 80 400 125 510 60 L510 180 L0 180 Z","viewbox":[510,180],"fill":"#708c74","x":600,"y":202,"width":512,"height":128},
  {"id":"stem","kind":"shape","path":"M47 100 C43 65 47 30 55 0 L58 0 C51 35 50 64 52 100 Z M48 65 C18 60 8 45 3 28 C27 29 44 43 48 65 Z M52 45 C57 22 73 13 95 10 C91 29 76 41 52 45 Z","viewbox":[100,100],"fill":"#304d3c","x":816,"y":180,"width":105,"height":150},
  {"id":"divider","kind":"shape","path":"M0 0 H10 V1 H0 Z","viewbox":[10,1],"fill":"#9dae9d","x":70,"y":350,"width":1040,"height":1},
  {"id":"table-heading","kind":"text","text":"01   Полевые записи","style":{"family":"source_serif_4","size":23,"color":"#213c31"},"x":70,"y":374,"width":430,"height":38},
  {"id":"table","kind":"group","x":70,"y":430,"width":340,"height":204,"children":[]},
  {"id":"table-caption","kind":"text","text":"В центре — наблюдения на одной грядке.\nСправа — расчёт для двух таких грядок.","style":{"family":"source_serif_4","size":15,"color":"#52675a"},"x":70,"y":656,"width":410,"height":50},
  {"id":"chart-heading","kind":"text","text":"02   Ритм роста","style":{"family":"source_serif_4","size":23,"color":"#213c31"},"x":590,"y":374,"width":430,"height":38},
  {"id":"chart","kind":"group","x":590,"y":425,"width":470,"height":190,"children":[]},
  {"id":"chart-caption","kind":"text","text":"Число новых побегов на двух грядках","style":{"family":"source_serif_4","size":16,"color":"#52675a"},"x":610,"y":656,"width":450,"height":35},
  {"id":"foreground","kind":"shape","path":"M48 100 C42 72 44 36 51 0 L54 0 C48 36 47 70 52 100 Z M48 76 C20 74 5 61 2 44 C24 45 43 55 48 76 Z M50 56 C58 33 75 28 97 30 C89 49 73 57 50 56 Z","viewbox":[100,100],"fill":"#b4664e","x":1039,"y":506,"width":69,"height":145},
  {"id":"folio","kind":"text","text":"БОТАНИЧЕСКИЙ ЭТЮД     ·     УЧЕБНЫЕ ДАННЫЕ","style":{"family":"inter","size":11,"color":"#778a78"},"x":70,"y":714,"width":1040,"height":22}
 ]}]}"##;

const MONTHS: [&str; 6] = ["Март", "Апрель", "Май", "Июнь", "Июль", "Август"];
const INPUT: [i64; 6] = [2, 5, 9, 12, 16, 13];
fn blank_read(_: usize, _: usize) -> Option<Cell> { Some(Cell::Empty) }
fn worksheet() -> Sheet {
    let mut sheet = Sheet::blank(6, 2);
    for (i, n) in INPUT.iter().enumerate() {
        let row = i + 1;
        sheet.write([((row, 1), Some(n.to_string())), ((row, 2), Some(format!("=A{row}*2")))], &blank_read).unwrap();
    }
    sheet
}
fn snapshot(sheet: &Sheet) -> Snapshot {
    Binding::new("garden", Range::new((1,2), (6,2)), Kind::Curve).unwrap()
        .snapshot(|_, r, c| sheet.value((r,c), &blank_read)).unwrap()
}
fn chart(s: &Snapshot) -> ChartView {
    ChartView::new(s, Kind::Curve, Plot { x: 45.0, y: 23.0, width: 374.0, height: 137.0 }, 0, None).unwrap()
}
fn table() -> RangeView {
    RangeView::new(Range::new((1,1),(6,2)), (0,0), Grid { x:0.0, y:0.0, width:340.0, height:204.0 }).unwrap()
}
struct Live<'a> { hot: Option<usize>, selected: Option<usize>, sheet: &'a Sheet, view: &'a ChartView }
fn mounted(id: FrameId<'_>) -> bool {
    id.sheet == "journal" && id.owner == hybrid::FrameOwner::Page("journal")
        && matches!(id.path, ["table"] | ["chart"])
}

impl FrameResolver for Live<'_> {
    fn paint_frame(&self, ctx: &mut dyn RenderContext, id: FrameId<'_>, _: (f64,f64), ink: Option<&str>) -> Result<bool, hybrid::Error> {
        if !mounted(id) { return Ok(false); }
        let name = id.path[0];
        if name == "table" {
            ctx.set_font("16px Inter");
            ctx.set_text_align(TextAlign::Left);
            ctx.set_text_baseline(TextBaseline::Middle);
            uzor_office::presenter::paint_grid(ctx, &table(), |ctx, at, rect| {
                ctx.set_text_align(TextAlign::Left);
                ctx.set_fill_color(ink.unwrap_or(if self.selected == Some(at.0-1) { "#d6e4cc" } else if self.hot == Some(at.0-1) { "#dfe9d6" } else if at.0 % 2 == 0 { "#e9eee2" } else { "#f4f0e5" }));
                ctx.fill_rect(rect.x, rect.y, rect.width, rect.height);
                ctx.set_fill_color(ink.unwrap_or("#314c3c"));
                let value = match self.sheet.value(at, &blank_read).unwrap() { Cell::Numeric(n) => n.value.normalize().to_string(), _ => "—".into() };
                let y = rect.y + rect.height / 2.0;
                if at.1 == 1 { ctx.fill_text(MONTHS[at.0-1], rect.x+12.0, y); }
                ctx.set_text_align(TextAlign::Right);
                ctx.fill_text(&value, rect.x + rect.width - 14.0, y);
            });
            Ok(true)
        } else if name == "chart" {
            ctx.set_fill_color(ink.unwrap_or("#c9d4c2"));
            for y in [23.0,91.5,160.0] { ctx.fill_rect(41.0,y,384.0,1.0); }
            ctx.set_font("14px Inter");
            ctx.set_text_align(TextAlign::Right);
            ctx.set_text_baseline(TextBaseline::Middle);
            ctx.set_fill_color(ink.unwrap_or("#52675a"));
            let scale = self.view.scale;
            for (value, y) in [(scale.min, 160.0), (scale.max, 23.0)] {
                if scale.min != scale.max || y == 160.0 {
                    ctx.fill_text(&value.normalize().to_string(), 34.0, if scale.min == scale.max { 90.0 } else { y });
                }
            }
            ctx.set_text_align(TextAlign::Center);
            for m in &self.view.marks {
                if let uzor_office::chart_view::Shape::Point {x,y} = m.shape {
                    let active = self.selected == Some(m.index);
                    ctx.set_fill_color(ink.unwrap_or(if active { "#a34834" } else { "#52675a" }));
                    ctx.fill_text(&MONTHS[m.index].chars().take(3).collect::<String>(), x, 182.0);
                    if active {
                        let value = self.sheet.value((m.row,2), &blank_read);
                        if let Ok(Cell::Numeric(n)) = value {
                            ctx.fill_text(&n.value.normalize().to_string(), x, y - 15.0);
                        }
                    }
                }
            }
            paint_marks(ctx, self.view, ink.unwrap_or("#3d6c51"), ink.unwrap_or("#b4664e"), self.selected, self.hot);
            Ok(true)
        } else { Ok(false) }
    }
}
#[cfg(test)]
fn render(project: &Project, sheet: &Sheet) -> RgbaImage {
    let sheet_layout = hybrid::sheets(project).unwrap().remove(0);
    let data = snapshot(sheet);
    let view = chart(&data);
    let spec = ExportSpec { width_px:sheet_layout.width as u32, height_px:sheet_layout.height as u32, dpr:1.0, background:None };
    render_to_rgba(&spec, |ctx| {
        let report = paint_sheet_with(ctx, project, &Bitmaps::default(), &sheet_layout, &PaintOptions::default(), &Live { sheet, view: &view, selected: None, hot: None }).unwrap();
        assert!(report.missing_assets.is_empty());
        assert!(report.text_overflow.is_empty(), "{report}");
    }).unwrap()
}
#[cfg(test)]
fn run() {
    let project = Project::from_json(PROJECT).unwrap();
    let mut book = worksheet();
    let before_data = snapshot(&book);
    let before = render(&project, &book);
    let layout = hybrid::sheets(&project).unwrap().remove(0);
    let slots = frame_map::frames_with(&project, &layout, mounted);
    let table_slot = slots.iter().find(|f| f.ancestry == ["table"]).unwrap();
    let point = table_slot.to_sheet((20.0, 85.0)).unwrap();
    let local = table_slot.from_sheet(point).unwrap();
    let at = table().hit(local.0, local.1).unwrap();
    assert_eq!(at, (3,1));
    let view = chart(&before_data);
    let chart_slot = slots.iter().find(|f| f.ancestry == ["chart"]).unwrap();
    let mark = &view.marks[2];
    let q = chart_slot.to_sheet((mark.band.x + mark.band.width / 2.0, mark.band.y + 1.0)).unwrap();
    let local = chart_slot.from_sheet(q).unwrap();
    assert_eq!(view.hit(local.0, local.1).unwrap().row, 3);
    book.write([(at, Some("11".into()))], &blank_read).unwrap();
    let serialized = serde_json::to_string(book.document()).unwrap();
    let doc: uzor_office::workbook::Document = serde_json::from_str(&serialized).unwrap();
    let reloaded = Sheet::open(doc, (1..=6).collect(), 2, &blank_read);
    let after_data = snapshot(&reloaded);
    assert_eq!(after_data.values[2].to_string(), "22");
    assert_ne!(before_data.values[2], after_data.values[2]);
    let after = render(&project, &reloaded);
    let mut changed = [0usize; 2];
    for (i, (a,b)) in before.rgba.chunks_exact(4).zip(after.rgba.chunks_exact(4)).enumerate() {
        if a != b {
            let (x,y) = (i % 1180, i / 1180);
            assert!((70..410).contains(&x) && (430..634).contains(&y) || (590..1060).contains(&x) && (425..615).contains(&y), "unexpected change at {x},{y}");
            changed[usize::from(x >= 590)] += 1;
        }
    }
    assert!(changed.into_iter().all(|count| count > 0), "both live frames must update");
    if let Some(dir) = std::env::var_os("UZOR_OFFICE_PROOF_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, image) in [("before.png",before), ("after.png",after)] {
            let bitmap = hybrid::Bitmap { width:image.width, height:image.height, rgba:image.rgba };
            std::fs::write(dir.join(name), bitmap.encode_png().unwrap()).unwrap();
        }
    }
}

#[test]
fn edited_precedent_reloads_and_repaints_in_place() { run(); }
