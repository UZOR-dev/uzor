//! A worksheet and a curve share the same source, including across page sizes.
use super::*;
use crate::page_app::{Page, PageSpec};
use uzor::{Rect, WidgetId};
use uzor::input::{Sense, WidgetKind};
use uzor_framework::PanelCx;

/// Rows are zero-based, worksheet columns are one-based.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target { Table(usize, usize), Chart(usize), Minus, Plus, Undo, Redo, Reset }

/// Named geometry from the most recent paint. Identity survives a layout change.
#[derive(Clone, Debug)]
pub struct Hit { pub target: Target, pub rect: Rect }

impl Target {
    /// Public control IDs use source addresses, independent of placement.
    pub fn widget(self) -> WidgetId {
        let key = match self {
            Self::Table(row, column) => format!("cell/{row}/{column}"),
            Self::Chart(row) => format!("point/{row}"),
            Self::Minus => "decrement".into(),
            Self::Plus => "increment".into(),
            Self::Undo => "undo".into(),
            Self::Redo => "redo".into(),
            Self::Reset => "reset".into(),
        };
        WidgetId::from(format!("spread/{key}"))
    }
}

struct Composition {
    project: Project,
    layout: hybrid::Sheet,
    zones: Vec<(Target, frame_map::Zone)>,
}
impl Composition {
    // All values are editable. The six evenly spaced sample bands and cell
    // boundaries only depend on the layout, not on the values.
    fn new(narrow: bool, view: &ChartView) -> Self {
        let mut project = Project::from_json(PROJECT).unwrap();
        if narrow { portrait(&mut project.pages[0]); }
        let layout = hybrid::sheets(&project).unwrap().remove(0);
        let slots = frame_map::frames_with(&project, &layout, mounted);
        let grid = slots.iter().find(|f| f.ancestry == ["table"]).unwrap();
        let plot = slots.iter().find(|f| f.ancestry == ["chart"]).unwrap();
        let mut zones = Vec::new();
        for (at, r) in table().cells() {
            if let Some(zone) = grid.zone(r.x, r.y, r.width, r.height) {
                zones.push((Target::Table(at.0 - 1, at.1), zone));
            }
        }
        for mark in &view.marks {
            let b = mark.band;
            if let Some(zone) = plot.zone(b.x, b.y, b.width, b.height) {
                zones.push((Target::Chart(mark.index), zone));
            }
        }
        Self { project, layout, zones }
    }
}

// Reflow the existing objects. Sheet data, formulas and target IDs stay intact.
fn portrait(page: &mut hybrid::model::Page) {
    page.width = 520.0;
    page.height = 866.0;
    for o in &mut page.objects {
        let (x, y) = match o.id.as_str() {
            "top-rule" => { o.width = 456.0; (32.0, 25.0) },
            "issue" => { o.width = 422.0; (32.0, 38.0) },
            "title" => {
                if let hybrid::model::Content::Text(t) = &mut o.content { t.style.size = 40.0; }
                o.width = 475.0;
                o.height = 55.0;
                (30.0, 65.0)
            }
            "intro" => (32.0, 132.0),
            "sun" => { o.width = 76.0; o.height = 76.0; (404.0, 310.0) },
            "near-hill" | "far-hill" | "foreground" => { o.visible = false; continue; }
            "stem" => { o.width = 80.0; o.height = 105.0; (402.0, 347.0) },
            "divider" => { o.width = 456.0; (32.0, 205.0) },
            "table-heading" => (32.0, 223.0),
            "table" => (32.0, 260.0),
            "table-caption" => (32.0, 479.0),
            "chart-heading" => (32.0, 538.0),
            "chart" => (40.0, 577.0),
            "chart-caption" => (32.0, 788.0),
            "folio" => { o.width = 440.0; (32.0, 829.0) },
            _ => continue,
        };
        o.x = x;
        o.y = y;
    }
}

pub struct Garden {
    compositions: [Composition; 2],
    sheet: Sheet,
    view: ChartView,
    selected: Option<usize>,
    /// Window-coordinate rectangles for input and inspection.
    pub hits: Vec<Hit>,
}
impl Default for Garden {
    fn default() -> Self {
        let initial = worksheet();
        let sheet = Sheet::open(initial.document().clone(), (1..=6).collect(), 2, &blank_read);
        let view = chart(&snapshot(&sheet));
        let compositions = [Composition::new(false, &view), Composition::new(true, &view)];
        Self { compositions, sheet, view, selected: Some(2), hits: Vec::new() }
    }
}
impl Garden {
    pub fn selected(&self) -> Option<usize> { self.selected }
    pub fn input(&self, row: usize) -> Option<&str> {
        row.checked_add(1).and_then(|r| self.sheet.input((r, 1)))
    }
    pub fn enabled(&self, action: Target) -> bool {
        let current = self.selected.and_then(|i| self.input(i)?.parse::<i64>().ok());
        match action {
            Target::Table(i, c) => i < 6 && (1..=2).contains(&c),
            Target::Chart(i) => i < 6,
            Target::Minus => current.is_some_and(|v| v > 0),
            Target::Plus => current.is_some_and(|v| v < 999),
            Target::Undo => self.sheet.can_undo(),
            Target::Redo => self.sheet.can_redo(),
            Target::Reset => INPUT.iter().enumerate().any(|(i, v)| self.input(i).and_then(|s| s.parse().ok()) != Some(*v)),
        }
    }
    /// Pointer input and typed clients use exactly the same edit path.
    pub fn activate(&mut self, action: Target) -> bool {
        if !self.enabled(action) { return false; }
        let changed = match action {
            Target::Table(row, _) | Target::Chart(row) => {
                self.selected = Some(row);
                return true;
            }
            Target::Minus | Target::Plus => {
                let Some(i) = self.selected else { return false };
                let Some(old) = self.input(i).and_then(|s| s.parse::<i64>().ok()) else { return false };
                let v = if action == Target::Plus { old + 1 } else { old - 1 };
                self.sheet.write([((i + 1, 1), Some(v.to_string()))], &blank_read).is_ok()
            }
            Target::Undo => self.sheet.undo(&blank_read),
            Target::Redo => self.sheet.redo(&blank_read),
            Target::Reset => self.sheet.write(INPUT.iter().enumerate()
                .map(|(i, n)| ((i + 1, 1), Some(n.to_string()))), &blank_read).is_ok(),
        };
        if changed { self.view = chart(&snapshot(&self.sheet)); }
        changed
    }
    fn description(&self) -> String {
        let Some(i) = self.selected else { return "Выберите строку или точку графика".into() };
        let value = self.input(i).unwrap_or("—");
        let result = match self.sheet.value((i + 1, 2), &blank_read) {
            Ok(Cell::Numeric(n)) => n.value.normalize().to_string(),
            _ => "—".into(),
        };
        format!("{}     /     {} × 2 = {}", MONTHS[i], value, result)
    }
}

const BUTTONS: [(Target, &str, f64); 5] = [
    (Target::Minus, "−", 44.0), (Target::Plus, "+", 44.0),
    (Target::Undo, "Отменить", 99.0), (Target::Redo, "Повторить", 104.0),
    (Target::Reset, "Сбросить", 98.0),
];

impl Page for Garden {
    fn title(&self) -> &str { "Один сад, две грядки" }
    fn show_chrome(&self) -> bool { !cfg!(target_arch = "wasm32") }
    fn size(&self) -> (u32, u32) { (1280, 900) }
    fn paint(&mut self, cx: &mut PanelCx<'_, PageSpec>, _: u64) {
        let area = cx.rect;
        cx.render.set_fill_color("#e3e7df");
        cx.render.fill_rect(area.x, area.y, area.width, area.height);
        self.hits.clear();
        let lower_row = area.width < 720.0;
        let tools = if lower_row { 98.0 } else { 77.0 };
        let narrow = usize::from(area.width < (area.height - tools) * 0.99);
        let frame = &self.compositions[narrow];
        let available = (area.width - if lower_row { 16.0 } else { 40.0 }).max(0.0);
        let scale = (available / frame.layout.width).min((area.height - tools - 16.0) / frame.layout.height);
        if scale <= 0.0 { return; }
        let w = frame.layout.width * scale;
        let h = frame.layout.height * scale;
        let ox = area.x + (area.width - w) / 2.0;
        let oy = area.y + (area.height - tools - h) / 2.0;
        let top = oy + h;
        let bar_width = w.max(700.0).min(available);
        let start = area.x + (area.width - bar_width) / 2.0;
        let ratio = (bar_width / 421.0).min(1.0);
        let mut x = if lower_row { area.x + (area.width - 421.0 * ratio) / 2.0 }
            else { start + bar_width - 421.0 * ratio };
        for (target, zone) in &frame.zones {
            let (x, y, w, h) = zone.bounds();
            self.hits.push(Hit {
                target: *target, rect: Rect::new(ox + x * scale, oy + y * scale, w * scale, h * scale)
            });
        }
        for (target, _, width) in BUTTONS {
            let y = top + if lower_row { 40.0 } else { 14.0 };
            self.hits.push(Hit { target, rect: Rect::new(x, y, width * ratio, 40.0) });
            x += (width + 8.0) * ratio;
        }
        let mut action = None;
        let mut hover = None;
        for (i, hit) in self.hits.iter().enumerate() {
            if !self.enabled(hit.target) { continue; }
            let id = hit.target.widget();
            cx.widgets.coord.register_atomic(id.clone(), WidgetKind::Button, hit.rect,
                Sense::CLICK | Sense::HOVER, &cx.widgets.layer);
            let accepted = match (frame.zones.get(i), cx.view.raw_pointer()) {
                (Some((_, zone)), Some((x,y))) => zone.hit(((x-ox)/scale,(y-oy)/scale)).is_some(),
                _ => true,
            };
            if accepted && cx.view.pointer_over(&id).is_some() { hover = Some(hit.target); }
            // These zones are axis-aligned. The coordinator already resolved
            // the click at release. The current pointer may have moved on.
            if cx.view.clicked(&id) { action = Some(hit.target); }
        }
        if let Some(action) = action {
            if self.activate(action) { cx.out.request_frame(); }
        }
        let frame = &self.compositions[narrow];
        let hot = match hover { Some(Target::Table(i,_) | Target::Chart(i)) => Some(i), _ => None };
        cx.render.save();
        cx.render.set_fill_color("#d3d9ce");
        cx.render.fill_rect(ox, oy + 2.0, w, h);
        cx.render.translate(ox, oy);
        cx.render.scale(scale, scale);
        let result = paint_sheet_with(cx.render, &frame.project, &Bitmaps::default(),
            &frame.layout, &PaintOptions::default(),
            &Live { sheet: &self.sheet, view: &self.view, selected: self.selected, hot });
        cx.render.restore();
        if result.is_err() { self.hits.clear(); return; }

        cx.render.set_font("15px Inter");
        cx.render.set_text_baseline(TextBaseline::Middle);
        cx.render.set_fill_color("#284636");
        if lower_row {
            cx.render.set_text_align(TextAlign::Center);
            cx.render.fill_text(&self.description(), area.x + area.width / 2.0, top + 20.0);
        } else {
            cx.render.set_text_align(TextAlign::Left);
            cx.render.fill_text(&self.description(), start + 1.0, top + 34.0);
        }
        cx.render.set_text_align(TextAlign::Center);
        for ((target, label, _), hit) in BUTTONS.into_iter().zip(&self.hits[frame.zones.len()..]) {
            let r = hit.rect;
            let active = self.enabled(target);
            let primary = matches!(target, Target::Minus | Target::Plus);
            let over = hover == Some(target);
            let (fill, text) = match (active, primary, over) {
                (false, _, _) => ("#dce1d7", "#778377"),
                (true, true, true) => ("#477457", "#ffffff"),
                (true, true, _) => ("#284b39", "#ffffff"),
                (true, _, true) => ("#bdd0ba", "#213c31"),
                _ => ("#cfd9cb", "#284636"),
            };
            cx.render.set_fill_color(fill);
            cx.render.fill_rounded_rect(r.x, r.y, r.width, r.height, 8.0);
            cx.render.set_fill_color(text);
            cx.render.set_font(if primary { "21px Inter" } else if ratio < 0.81 { "11px Inter" } else { "13px Inter" });
            cx.render.fill_text(label, r.x + r.width / 2.0, r.y + r.height / 2.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page_app::testing::{click_at, open, Host};

    fn click(h: &mut Host<Garden>, target: Target) {
        let r = h.runtime().app().page.hits.iter().find(|h| h.target == target).unwrap().rect;
        click_at(h, r.x + r.width / 2.0, r.y + r.height / 2.0);
    }
    #[test]
    fn selects_edits_and_undoes_through_input() {
        let mut h = open(Garden::default());
        click(&mut h, Target::Chart(1));
        assert_eq!(h.runtime().app().page.selected(), Some(1));
        click(&mut h, Target::Table(3, 2));
        assert_eq!(h.runtime().app().page.selected(), Some(3));
        click(&mut h, Target::Plus);
        assert_eq!(h.runtime().app().page.input(3), Some("13"));
        click(&mut h, Target::Undo);
        assert_eq!(h.runtime().app().page.input(3), Some("12"));
        click(&mut h, Target::Redo);
        assert_eq!(h.runtime().app().page.input(3), Some("13"));
        click(&mut h, Target::Reset);
        assert_eq!(h.runtime().app().page.input(3), Some("12"));
    }
    #[test]
    fn both_layouts_keep_same_links_and_valid_typography() {
        let mut app = Garden::default();
        for c in &app.compositions {
            assert_eq!(c.zones.len(), 18);
            let _ = render(&c.project, &app.sheet);
        }
        assert!(!app.activate(Target::Undo));
        assert!(!app.activate(Target::Chart(6)));
        assert!(app.activate(Target::Table(0, 2)));
        for _ in 0..2 { assert!(app.activate(Target::Minus)); }
        assert!(!app.activate(Target::Minus));
        assert_eq!(app.description(), "Март     /     0 × 2 = 0");
        assert!(app.activate(Target::Reset));
        assert_eq!(app.input(0), Some("2"));
        assert!(app.activate(Target::Undo));
        assert_eq!(app.input(0), Some("0"));
    }
}
