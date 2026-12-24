use uzor::{Rect, WidgetId, input::{Sense, WidgetKind}, render::RenderContext};
use uzor_examples::page_app::PageSpec;
use uzor_framework::{PanelCx, widgets::mobile::{Drag, DragTracker, Grip}};

use crate::contact::P;
use crate::lab::{Edit, Lab};
use crate::replay::{END, HZ};
use crate::sketch::{View, HEIGHT, MAX_INK, WIDTH};
use crate::surface::Surface;
use crate::stage;

pub const INK: &str = "#0a131d";
pub const WHITE: &str = "#eff6fc";
pub const MUTE: &str = "#9bb4c9";
pub const LIME: &str = "#c5f96c";
pub const ORANGE: &str = "#ff8459";
const PANEL: &str = "#142332";
pub const W: f64 = 1280.;
pub const H: f64 = 800.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Target {
    View(View), Timeline, Play, Replay, Step(i8), Impact, Steer(i8),
    Sample, Flip, Apply, Discard, Undo,
}
pub type Draw<'a> = Surface<'a, Target>;

#[derive(Default)]
pub struct Desk {
    pub lab: Lab,
    hot: Option<Target>,
    drags: [DragTracker; 3],
    ink: Vec<P>,
    vertex: Option<usize>,
    message: Option<&'static str>,
}

fn button(d: &mut Draw, a: Target, label: &str, x: f64, y: f64, w: f64, enabled: bool, on: bool) {
    let hot = enabled && d.hit(a, x, y, w, 40.);
    let (bg, fg) = if !enabled { ("#14202c", "#60748a") }
        else if on { (if hot { "#ddffa5" } else { LIME }, INK) }
        else { (if hot { "#33536b" } else { "#213649" }, WHITE) };
    d.rect(bg, x, y, w, 40., 7.);
    d.mid(label, x + w / 2., y + 20., 15, fg);
}

fn toolbar(d: &mut Draw, lab: &Lab, message: Option<&str>) {
    d.path(LIME, &[(32., 52.), (44., 22.), (56., 22.), (44., 52.)], 0.);
    d.path(LIME, &[(48., 52.), (60., 22.), (72., 22.), (60., 52.)], 0.);
    d.label("РАЗЛОМ", 88., 37., 26, WHITE);
    d.label("UZOR    /    SIMULATION ENGINE", 237., 38., 13, MUTE);
    for (x, color, label) in [(723., MUTE, "Исходный путь"), (899., LIME, "Заезд"), (1012., ORANGE, "Стена")] {
        if color == MUTE { d.c.set_line_dash(&[4., 4.]); }
        d.path(color, &[(x, 38.), (x + 26., 38.)], 3.);
        d.c.set_line_dash(&[]);
        d.label(label, x + 36., 38., 14, WHITE);
    }
    d.end("120 Гц", 1248., 38., 15, MUTE);
    d.rect("#263849", 32., 72., 1216., 1., 0.);
    let paused = !lab.clock.playing;
    let draft = lab.draft.is_some();
    let valid = lab.draft.as_ref().is_some_and(|s| s.valid().is_ok());
    let hint = if !paused { "Пробел — пауза. Стрелки вверх и вниз меняют курс." }
        else if draft && !valid { "Штрих не принят. Рисуйте на сетке, оставьте старт свободным." }
        else if draft { "Перетащите точку. Стрелки указывают закрытую сторону." }
        else if lab.wall().is_some() { "Потяните вершину стены или нарисуйте новую линию." }
        else { "Проведите линию на любой площадке или выберите «Пример»." };
    d.label(message.unwrap_or(hint), 32., 109., 16, if message.is_some() { ORANGE } else { WHITE });
    button(d, Target::Sample, "Пример", 652., 89., 100., paused, false);
    let side = match lab.wall() {
        Some(w) if !w.block_left => "Блок справа",
        _ => "Блок слева",
    };
    button(d, Target::Flip, side, 760., 89., 131., paused && lab.wall().is_some(), false);
    button(d, Target::Apply, "Применить", 899., 89., 126., paused && valid, true);
    button(d, Target::Discard, "Сбросить", 1033., 89., 104., paused && draft, false);
    button(d, Target::Undo, "Отменить", 1145., 89., 103., paused && !draft && !lab.history.is_empty(), false);
}

fn transport(d: &mut Draw, lab: &Lab) {
    let t = lab.clock.tick;
    let playing = lab.clock.playing;
    let ready = lab.draft.is_none();
    let changed = lab.trace.divergence(&lab.baseline);
    let impact = lab.trace.events.first();
    d.rect(PANEL, 32., 565., 1216., 209., 12.);
    d.label(&format!("{:.3} с", t as f64 / HZ as f64), 56., 598., 23, WHITE);
    d.label(&format!("Тик  {t:03} / {END}"), 183., 598., 16, MUTE);
    if let Some(e) = impact {
        let c = e.hit;
        let change = changed.map(|t| t.to_string()).unwrap_or_else(|| "нет".into());
        d.end(&format!("Контакт  {}    /    ребро {}    /    нормаль  {:+.2}  {:+.2}    /    расхождение  {}",
            e.tick, c.edge, c.normal.0, c.normal.1, change), 1223., 598., 15, ORANGE);
    } else {
        d.end(if lab.scene.stroke.is_none() { "Исходный заезд    /    5 секунд" }
            else { "Путь не изменился    /    контактов нет" }, 1223., 598., 15, MUTE);
    }
    let at = |k: usize| 58. + 1164. * k as f64 / END as f64;
    d.hit(Target::Timeline, 58., 622., 1164., 66.);
    d.rect("#34495b", 58., 651., 1164., 5., 2.);
    d.rect(LIME, 58., 651., at(t) - 58., 5., 2.);
    for i in 0..=50 {
        let x = at(i * HZ / 10);
        let big = i % 10 == 0;
        d.rect("#617a8f", x, 660., 1., if big { 9. } else { 4. }, 0.);
        if big { d.mid(&format!("{} с", i / 10), x, 682., 12, MUTE); }
    }
    for &(k, dir) in &lab.scene.inputs {
        d.mid(match dir { -1 => "↑", 1 => "↓", _ => "→" }, at(k), 633., 15, MUTE);
    }
    for e in &lab.trace.events {
        let x = at(e.tick);
        if e.start { d.path(ORANGE, &[(x - 6., 626.), (x + 6., 626.), (x, 636.)], 0.); }
        d.rect(ORANGE, x - 1., 636., 2., 32., 0.);
    }
    if let Some(k) = changed {
        d.dot(ORANGE, at(k), 653., 5.);
    }
    d.dot(INK, at(t), 653., 9.);
    d.dot(LIME, at(t), 653., 6.);
    button(d, Target::Play, if playing { "Пауза" } else { "Пуск" }, 56., 708., 104., ready, true);
    button(d, Target::Replay, "Сначала", 168., 708., 110., ready, false);
    button(d, Target::Step(-1), "−1", 286., 708., 54., t > 0, false);
    button(d, Target::Step(1), "+1", 348., 708., 54., t < END, false);
    button(d, Target::Impact, "К контакту", 410., 708., 128., impact.is_some(), false);
    d.end("Курс", 904., 728., 15, MUTE);
    let value = lab.scene.inputs.iter().rev().find(|e| e.0 <= t).unwrap().1;
    for (i, label) in ["Вверх", "Прямо", "Вниз"].iter().enumerate() {
        let dir = i as i8 - 1;
        button(d, Target::Steer(dir), label, 920. + i as f64 * 104., 708., 96.,
            ready && t < END, value == dir);
    }
}

impl Desk {
    pub fn draw(&self, c: &mut dyn RenderContext, area: Rect) -> Vec<(Target, Rect)> {
        let scale = (area.width / W).min(area.height / H);
        let x = area.x + (area.width - W * scale) / 2.;
        let y = area.y + (area.height - H * scale) / 2.;
        c.save();
        c.set_fill_color(INK);
        c.fill_rect(area.x, area.y, area.width, area.height);
        c.translate(x, y);
        c.scale(scale, scale);
        let mut d: Draw = Surface { c, x, y, scale, hits: vec![], hot: self.hot, geometry: None };
        toolbar(&mut d, &self.lab, self.message);
        for (x, view) in [(32., View::Top), (648., View::Perspective)] {
            d.hit(Target::View(view), x, 147., WIDTH, HEIGHT);
            d.c.save();
            d.c.translate(x, 147.);
            stage::render(&mut d, &self.lab, view);
            d.c.restore();
        }
        transport(&mut d, &self.lab);
        d.c.restore();
        d.hits
    }

    pub fn dispatch(&mut self, edit: Edit) {
        self.message = self.lab.apply(self.lab.revision.get(), edit).err().and_then(|e| match e {
            "no vertex here" | "steering unchanged" => None,
            "pause to edit" => Some("Сначала поставьте заезд на паузу."),
            "vertex outside ground" => Some("Верните вершину на площадку."),
            "apply or discard the preview" => Some("Примените или сбросьте черновик."),
            _ => Some("Действие недоступно. Проверьте стену и позицию на шкале."),
        });
    }

    pub fn activate(&mut self, target: Target) {
        use Target::*;
        let clock = &self.lab.clock;
        let action = match target {
            Play => if clock.playing { Edit::Pause } else { Edit::Play },
            Replay => Edit::Replay,
            Step(n) => Edit::Seek(clock.tick.saturating_add_signed(n as isize).min(END)),
            Impact => match self.lab.trace.events.first() {
                Some(e) => Edit::Seek(e.tick), None => return,
            },
            Steer(n) => Edit::Steer(n),
            Sample => Edit::Sample,
            Flip => Edit::Flip,
            Apply => Edit::Apply,
            Discard => Edit::Discard,
            Undo => Edit::Undo,
            View(_) | Timeline => return,
        };
        self.dispatch(action);
    }

    pub fn dragging(&self) -> bool { self.drags.iter().any(DragTracker::active) }

    fn pointer(&mut self, target: Target, r: Rect, pos: (f64, f64), drag: Option<Drag>) {
        let point = |p: (f64, f64)| P((p.0 - r.x) * WIDTH / r.width, (p.1 - r.y) * HEIGHT / r.height);
        if target == Target::Timeline {
            let frac = ((pos.0 - r.x) / r.width).clamp(0., 1.);
            self.dispatch(Edit::Seek((frac * END as f64).round() as usize));
        } else if let Target::View(view) = target {
            let pixel = point(pos);
            match drag {
                None => self.dispatch(Edit::Select(view, pixel)),
                Some(Drag::Start { origin, .. }) => {
                    let p = point(origin);
                    self.vertex = self.lab.wall().and_then(|w| view.vertex(w, p));
                    self.ink = vec![p];
                }
                Some(Drag::Move { .. }) | Some(Drag::End { .. }) => {
                    if let Some(i) = self.vertex {
                        self.dispatch(Edit::Move(view, i, pixel));
                    } else if self.ink.len() < MAX_INK && self.ink.last() != Some(&pixel) {
                        self.ink.push(pixel);
                        let side = self.lab.wall().is_none_or(|w| w.block_left);
                        self.dispatch(Edit::Draw(view, self.ink.clone(), side));
                    }
                }
            }
        } else {
            self.activate(target);
        }
    }

    pub fn panel(&mut self, cx: &mut PanelCx<'_, PageSpec>) {
        if cx.rect.width <= 0. || cx.rect.height <= 0. { return; }
        let clock = &mut self.lab.clock;
        clock.advance((cx.time.now.0 * 1_000_000.).round() as u64, &self.lab.trace, |_| {});
        if clock.playing { cx.out.request_frame(); }
        let hits = self.draw(cx.render, cx.rect);
        let mut hot = None;
        for (target, r) in hits {
            let id = WidgetId::from(format!("sim/{target:?}"));
            let tracker = match target {
                Target::View(View::Top) => Some(0),
                Target::View(View::Perspective) => Some(1),
                Target::Timeline => Some(2),
                _ => None,
            };
            let (kind, sense) = if tracker.is_some() { (WidgetKind::DragHandle, Sense::CLICK_AND_DRAG) }
                else { (WidgetKind::Button, Sense::CLICK | Sense::HOVER) };
            let coord = &mut cx.widgets.coord;
            coord.register_atomic(id.clone(), kind, r, sense, &cx.widgets.layer);
            coord.set_a11y(&id, format!("{target:?}"), None);
            coord.set_widget_cursor(&id, if matches!(target, Target::View(_)) {
                uzor::CursorIcon::Crosshair
            } else { uzor::CursorIcon::PointingHand });
            if cx.view.pointer_over(&id).is_some() { hot = Some(target); }
            if let Some(i) = tracker {
                let moves = self.drags[i].update(cx.view, &id, Grip::Target(r), None, cx.time.now.0);
                for drag in moves {
                    let pos = match drag {
                        Drag::Start { pos, .. } | Drag::Move { pos, .. } | Drag::End { pos, .. } => pos,
                    };
                    self.pointer(target, r, pos, Some(drag));
                    cx.out.request_frame();
                }
                if self.drags[i].take_swallow() { continue; }
            }
            if cx.view.clicked(&id) {
                let pos = cx.view.click_position(&id).unwrap_or((r.center_x(), r.center_y()));
                self.pointer(target, r, pos, None);
                cx.out.request_frame();
            }
        }
        if self.hot != hot { self.hot = hot; cx.out.request_frame(); }
    }
}
