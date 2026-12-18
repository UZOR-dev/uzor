use uzor::{Rect, WidgetId, input::{Sense, WidgetKind, KeyCode}, render::RenderContext};
use crate::PageSpec;
use uzor_framework::{KeyState, PanelCx, widgets::mobile::{Drag, DragTracker, Grip}};
use uzor_simulation::{contact::{P, MAX_INK}, game::{Outcome, HZ}};
use crate::{ground::View, stage, surface::Surface, world::{Edit, Param, Tool, World}};

pub const BG: &str = "#0a1c21";
pub const PAPER: &str = "#edf6ed";
pub const LIME: &str = "#bcf48a";
pub const RED: &str = "#f15849";
pub const GOLD: &str = "#ffcf57";
const DIM: &str = "#9bb9b9";
const PANEL: &str = "#142e34";
pub const W: f64 = 1600.;
pub const H: f64 = 900.;
const BRUSH: f64 = 274.;

#[derive(Clone,Copy,Debug,PartialEq)]
pub enum Target {
    Field(View), Sketch, Slider(Param), Tool(Tool), Toggle, Reset, Repeat,
    Undo, Rotate, Save, Restore, Flip, Sample, Shadow, Mode, Camera,
}

pub type D<'a> = Surface<'a,Target>;

pub struct Desk {
    pub w: World,
    pub game_view: Option<View>,
    pub message: String,
    tool: Tool,
    hot: Option<Target>,
    drags: [DragTracker;7],
    active: Option<Target>,
    ink: Vec<P>,
    fraction: f64,
    keys: [bool;5],
    angled: bool,
    strength: f64,
    pub saves: Option<std::path::PathBuf>,
    last_save: Option<std::path::PathBuf>,
}

fn button(d: &mut D, a: Target, label: &str, x: f64, y: f64, w: f64, enable: bool, on: bool) {
    let hot = enable && d.hit(a,x,y,w,42.);
    let (bg,fg) = if !enable { ("#15282e","#657f83") }
        else if on { (if hot {"#d7ffba"} else {LIME},BG) }
        else { (if hot {"#33545a"} else {"#203e46"},PAPER) };
    d.rect(bg,x,y,w,42.,8.);
    d.mid(label,x+w/2.,y+21.,17,fg);
}

impl Desk {
    pub fn new(w: World, saves: Option<std::path::PathBuf>) -> Self {
        let last_save = saves.as_ref().and_then(|root| {
            std::fs::read_dir(root).ok()?.flatten().filter_map(|entry| {
                let stamp = entry.file_name().to_str()?.strip_prefix("grove-")?.parse::<u64>().ok()?;
                let dir = entry.path();
                let level = dir.join("level.json");
                (entry.file_type().ok()?.is_dir() && dir.join("build.json").is_file() && level.is_file())
                    .then_some((stamp,level))
            }).max_by_key(|(stamp,_)| *stamp).map(|(_,path)|path)
        });
        Self {w, game_view:None, message:String::new(), tool:Tool::Crown, hot:None, drags:Default::default(),
            active:None, ink:vec![], fraction:0., keys:[false;5], angled:false, strength:0.74, saves, last_save}
    }

    fn header(&self, d: &mut D) {
        d.path(LIME,&[(24.,58.),(43.,20.),(61.,58.)],0.);
        d.path("#77b883",&[(44.,58.),(58.,31.),(74.,58.)],0.);
        d.label("ПОЛЯНА",92.,40.,28,PAPER);
        d.label("UZOR    /    SIMULATION ENGINE",236.,41.,14,DIM);
        button(d,Target::Mode,"В игру",490.,20.,116.,true,false);
        let s = self.w.game.state();
        let running = self.w.running;
        let play = if running {"Пауза"} else if s.tick > 0 && s.outcome == Outcome::Playing {
            "Продолжить"
        } else { "Играть" };
        button(d,Target::Toggle,play,618.,20.,150.,true,true);
        button(d,Target::Reset,"Сначала",780.,20.,120.,true,false);
        button(d,Target::Repeat,"Повтор",912.,20.,110.,!self.w.log.is_empty(),self.w.replay.is_some());
        button(d,Target::Undo,"Отменить",1034.,20.,130.,!running && !self.w.history.is_empty(),false);
        button(d,Target::Save,"Сохранить набор",1220.,20.,184.,!running && self.saves.is_some(),false);
        button(d,Target::Restore,"Открыть свой",1416.,20.,160.,!running && self.last_save.is_some(),false);
        d.rect("#28444a",24.,83.,1552.,1.,0.);
        d.label("Соберите кристаллы и доберитесь до выхода",24.,118.,22,PAPER);
        let count = s.collected.iter().filter(|v|**v).count();
        d.label(&format!("Кристаллы   {count} / {}",s.collected.len()),658.,118.,18,GOLD);
        let left = self.w.level.course.limit-s.tick;
        d.label(&format!("{:.1} с",left as f64/HZ as f64),886.,118.,19,PAPER);
        d.end(&format!("Тик  {}     /     {} Гц",s.tick,HZ),1244.,118.,16,DIM);
    }

    fn side(&self, d: &mut D) {
        let w = &self.w;
        let edit = !w.running;
        d.rect(PANEL,1266.,98.,310.,779.,14.);
        d.label("ЗА КАДРОМ",1284.,126.,15,LIME);
        button(d,Target::Rotate,if self.angled {"Анфас"} else {"Объём"},1456.,106.,100.,true,self.angled);
        d.rect("#0e222a",1284.,159.,BRUSH,BRUSH,10.);
        for i in 1..12 {
            let at = i as f64*BRUSH/12.;
            d.rect("#213940",1284.+at,160.,1.,BRUSH-2.,0.);
            d.rect("#213940",1285.,159.+at,BRUSH-2.,1.,0.);
        }
        let src = if self.angled { &w.assets.angled } else { &w.assets.sketch };
        stage::image(d,src,1284.,159.,BRUSH,BRUSH);
        if edit { d.hit(Target::Sketch,1284.,159.,BRUSH,BRUSH); }
        d.dot(GOLD,1421.,431.,4.);
        d.label(&format!("{} треуг.    /    UV 256 × 256",w.assets.mesh.indices.len()/3),1285.,456.,14,DIM);
        button(d,Target::Tool(Tool::Crown),"Крона",1284.,478.,132.,edit,self.tool==Tool::Crown);
        button(d,Target::Tool(Tool::Trunk),"Ствол",1426.,478.,132.,edit,self.tool==Tool::Trunk);
        d.label("Свет и положение",1284.,556.,19,PAPER);
        for (i,(a,name)) in [(Param::Height,"Высота"),(Param::Opacity,"Плотность"),
            (Param::Softness,"Мягкость"),(Param::Offset,"Сдвиг по Z")].into_iter().enumerate() {
            let y = 588. + i as f64*70.;
            let id = Target::Slider(a);
            let (lo,hi) = a.range();
            let f = if self.active==Some(id) { self.fraction } else { (a.get(&w.level)-lo)/(hi-lo) };
            let value = lo+f*(hi-lo);
            d.label(name,1284.,y,16,DIM);
            let text = if a == Param::Opacity { format!("{:.0} %",value*100.) } else { format!("{value:.2} м") };
            d.end(&text,1558.,y,16,PAPER);
            if edit { d.hit(id,1284.,y+11.,BRUSH,28.); }
            d.rect("#2e5054",1284.,y+23.,BRUSH,5.,2.);
            d.rect(LIME,1284.,y+23.,BRUSH*f,5.,2.);
            d.dot(PAPER,1284.+BRUSH*f,y+25.,7.);
        }
        d.end(&format!("Покрытие тенью   {:.1} %",w.assets.shadow.coverage()*100.),1558.,852.,15,DIM);
    }

    fn bottom(&self, d: &mut D) {
        let edit = !self.w.running;
        d.rect(PANEL,24.,570.,1220.,175.,14.);
        d.label("КОНСТРУКТОР УРОВНЯ",45.,598.,15,LIME);
        let tools = [(Tool::Aim,"Тень"),(Tool::Fence,"Стена"),(Tool::Pickup,"Кристалл"),
            (Tool::Hazard,"Шипы"),(Tool::Spawn,"Старт"),(Tool::Exit,"Выход")];
        for (i,(tool,name)) in tools.into_iter().enumerate() {
            button(d,Target::Tool(tool),name,44.+i as f64*125.,619.,116.,edit,self.tool==tool);
        }
        button(d,Target::Flip,"Сторона",795.,619.,120.,edit && self.w.level.course.wall.is_some(),false);
        let lit = self.w.level.light.opacity > 0.;
        button(d,Target::Shadow,if lit {"Убрать тень"} else {"Вернуть тень"},924.,619.,152.,edit,false);
        button(d,Target::Sample,"Исходный",1085.,619.,137.,edit,false);
        let hint = if !edit { "На ходу щёлкните по площадке, чтобы направить шар. Для правки нажмите «Пауза»." }
            else if self.angled { "Поверните дерево анфас для рисования. Объём и тень получены из одной сетки." }
            else { match self.tool {
                Tool::Crown => "Обведите крону мышью на сетке справа. Отпустите кнопку, чтобы перестроить дерево и тень.",
                Tool::Trunk => "Проведите линию от жёлтой точки вверх по стволу. Изгиб задаст форму новой модели.",
                Tool::Aim => "Кликните по площадке в любом ракурсе. Центр кроны отбросит тень в выбранную точку.",
                Tool::Fence => "Нарисуйте стену на площадке. Стрелки укажут закрытую сторону. «Сторона» меняет её.",
                Tool::Pickup | Tool::Hazard => "Щёлкните по площадке, чтобы добавить предмет. Повторный щелчок по нему удаляет его.",
                _ => "Укажите новое место на площадке. Изменение уровня перезапускает игру.",
            }};
        d.label(hint,45.,703.,18,PAPER);
        d.label("WASD  /  стрелки",24.,785.,18,PAPER);
        d.label("движение",198.,785.,17,DIM);
        d.label("Пробел",348.,785.,18,PAPER);
        d.label("прыжок",441.,785.,17,DIM);
        d.label("P",599.,785.,18,PAPER);
        d.label("пауза",630.,785.,17,DIM);
        d.label("R",788.,785.,18,PAPER);
        d.label("сначала",817.,785.,17,DIM);
        d.label("Ctrl + Z",979.,785.,18,PAPER);
        d.label("отмена",1060.,785.,17,DIM);
        d.rect("#28444a",24.,815.,1220.,1.,0.);
        let info = if self.message.is_empty() {
            "Дерево находится справа за обеими камерами. Уберите тень для сравнения или выберите «Тень» и укажите направление."
        } else { &self.message };
        d.label(info,24.,849.,16,if self.message.is_empty() { DIM } else { GOLD });
    }

    fn game_screen(&self, d: &mut D, v: View) {
        let s = self.w.game.state();
        let count = s.collected.iter().filter(|v|**v).count();
        let left = self.w.level.course.limit-s.tick;
        d.label("ПОЛЯНА",24.,42.,25,LIME);
        d.label(&format!("Кристаллы   {count} / {}",s.collected.len()),200.,42.,22,GOLD);
        d.label(&format!("{:.1} с",left as f64/HZ as f64),470.,42.,22,PAPER);
        let play = if self.w.running { "Пауза" } else if s.tick>0 && s.outcome==Outcome::Playing {
            "Продолжить"
        } else { "Играть" };
        button(d,Target::Toggle,play,705.,20.,150.,true,true);
        button(d,Target::Reset,"Сначала",867.,20.,120.,true,false);
        button(d,Target::Repeat,"Повтор",999.,20.,110.,!self.w.log.is_empty(),self.w.replay.is_some());
        button(d,Target::Camera,"Сменить вид   V",1121.,20.,199.,true,false);
        button(d,Target::Mode,"В редактор   Esc",1332.,20.,244.,true,false);
        d.hit(Target::Field(v),230.,80.,1140.,760.);
        d.c.save();
        d.c.translate(230.,80.);
        d.c.scale(1.9,1.9);
        stage::render(d,&self.w,v);
        d.c.restore();
        d.mid("Соберите все кристаллы и дойдите до выхода.      WASD / стрелки — движение       Пробел — прыжок       P — пауза",800.,870.,18,DIM);
    }

    pub fn draw(&self, c: &mut dyn RenderContext, area: Rect) -> Vec<(Target,Rect)> {
        let scale = (area.width/W).min(area.height/H);
        let (x,y) = (area.x+(area.width-W*scale)/2.,area.y+(area.height-H*scale)/2.);
        c.save();
        c.set_fill_color(BG);
        c.fill_rect(area.x,area.y,area.width,area.height);
        c.translate(x,y);
        c.scale(scale,scale);
        let mut d: D = Surface { c,x,y,scale,hits:vec![],hot:self.hot,geometry:None };
        if let Some(view) = self.game_view {
            self.game_screen(&mut d,view);
            d.c.restore();
            return d.hits;
        }
        self.header(&mut d);
        self.side(&mut d);
        self.bottom(&mut d);
        for (left,v) in [(24.,View::Top),(644.,View::Perspective)] {
            d.hit(Target::Field(v),left,150.,600.,400.);
            d.c.save();
            d.c.translate(left,150.);
            stage::render(&mut d,&self.w,v);
            d.c.restore();
        }
        if self.ink.len() > 1 {
            let pts: Vec<_> = self.ink.iter().map(|p| ((p.0-x)/scale,(p.1-y)/scale)).collect();
            d.path(BG,&pts,6.);
            d.path(GOLD,&pts,3.);
        }
        d.c.restore();
        d.hits
    }
}

impl Desk {
    pub fn dragging(&self) -> bool { self.active.is_some() }

    pub fn lose_focus(&mut self) {
        if self.w.running { self.w.rev.bump(); }
        self.w.pause();
        self.keys = [false;5];
        self.ink.clear();
        self.active = None;
        self.drags = Default::default();
    }

    fn apply(&mut self, edit: Edit) {
        self.message = match self.w.edit(edit) {
            Ok(()) => String::new(),
            Err("unchanged") => "Изменений нет.".into(),
            Err("tree inside camera") => "Вершины попали в камеру. Переместите дерево по Z.".into(),
            Err("hazard at spawn") => "Шипы слишком близко к старту.".into(),
            Err("invalid wall or occupied spawn") => "Проведите стену подальше от старта.".into(),
            Err(_) => "Правка отклонена. Проверьте размер штриха и границы площадки.".into(),
        };
    }

    fn save(&mut self) -> Result<(),String> {
        let root = self.saves.as_ref().ok_or("missing output folder")?;
        std::fs::create_dir_all(root).map_err(|e|e.to_string())?;
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .map_err(|e|e.to_string())?.as_millis();
        let dir = root.join(format!("grove-{stamp}"));
        crate::tools::bake(&self.w,&dir)?;
        self.message = format!("Сохранено в {}",dir.display());
        self.last_save = Some(dir.join("level.json"));
        Ok(())
    }

    pub fn action(&mut self, a: Target) {
        self.message.clear();
        match a {
            Target::Mode => {
                if self.game_view.take().is_some() {
                    self.w.pause();
                    self.keys = [false;5];
                } else {
                    self.game_view = Some(View::Perspective);
                    if !self.w.running {
                        self.keys = [false;5];
                        self.w.play();
                    }
                }
                self.w.rev.bump();
            }
            Target::Camera => {
                self.game_view = self.game_view.map(|v| match v {
                    View::Top => View::Perspective,
                    View::Perspective => View::Top,
                });
            }
            Target::Tool(t) => { self.tool = t; self.angled = false; }
            Target::Rotate => self.angled = !self.angled,
            Target::Toggle => {
                if self.w.running { self.w.pause(); } else { self.w.play(); }
                self.keys = [false;5];
                self.w.rev.bump();
            }
            Target::Reset => {
                self.keys = [false;5];
                self.w.reset();
                self.w.rev.bump();
            }
            Target::Repeat => {
                if self.w.repeat().is_ok() { self.w.rev.bump(); }
            }
            Target::Flip => self.apply(Edit::Flip),
            Target::Sample => self.apply(Edit::New(crate::assets::Level::example())),
            Target::Undo => self.apply(Edit::Undo),
            Target::Shadow => {
                let current = self.w.level.light.opacity;
                if current > 0. { self.strength = current; }
                let next = if current > 0. {0.} else {self.strength};
                self.apply(Edit::Adjust(Param::Opacity,next));
            }
            Target::Save => if let Err(e) = self.save() { self.message = e; },
            Target::Restore => {
                if let Some(file) = &self.last_save {
                    match crate::tools::read(file) {
                        Ok(level) => self.apply(Edit::New(level)),
                        Err(e) => self.message = e,
                    }
                }
            }
            _ => {}
        }
    }

    pub fn key(&mut self, code: KeyCode, state: KeyState, ctrl: bool) {
        if state==KeyState::Repeat || (self.dragging() && state==KeyState::Down) { return; }
        let down = state == KeyState::Down;
        let i = match code {
            KeyCode::V if down && self.game_view.is_some() => return self.action(Target::Camera),
            KeyCode::Escape if down && self.game_view.is_some() => return self.action(Target::Mode),
            KeyCode::P if down => return self.action(Target::Toggle),
            KeyCode::R if down => return self.action(Target::Reset),
            KeyCode::Z if down && ctrl && !self.w.running && self.game_view.is_none() => return self.action(Target::Undo),
            KeyCode::S if down && ctrl && !self.w.running => return self.action(Target::Save),
            KeyCode::ArrowLeft|KeyCode::A => 0,
            KeyCode::ArrowRight|KeyCode::D => 1,
            KeyCode::ArrowUp|KeyCode::W => 2,
            KeyCode::ArrowDown|KeyCode::S => 3,
            KeyCode::Space => 4,
            _ => return,
        };
        if !self.w.running || self.w.replay.is_some() { return; }
        if i==4 && down { self.w.jump_pending = true; }
        self.keys[i] = down;
        self.w.input.x = self.keys[1] as i8-self.keys[0] as i8;
        self.w.input.z = self.keys[3] as i8-self.keys[2] as i8;
        self.w.input.jump = self.keys[4];
        if down && i < 4 { self.w.destination = None; }
    }

    fn finish(&mut self, a: Target, r: Rect, pixel: P) {
        let local = |p: P| P((p.0-r.x)/r.width,(p.1-r.y)/r.height);
        let mut raw = std::mem::take(&mut self.ink);
        if !raw.is_empty() && raw.len()<MAX_INK && raw.last()!=Some(&pixel) { raw.push(pixel); }
        self.active = None;
        match a {
            Target::Slider(param) => {
                let (lo,hi) = param.range();
                self.apply(Edit::Adjust(param,lo+local(pixel).0.clamp(0.,1.)*(hi-lo)));
            }
            Target::Sketch => {
                if self.angled || !matches!(self.tool,Tool::Crown|Tool::Trunk) {
                    self.message = "Выберите «Крона» или «Ствол» под деревом.".into();
                    return;
                }
                let points = raw.into_iter().map(|p| {
                    let P(u,v) = local(p);
                    P(u.clamp(0.,1.)*6.-3.,(1.-v.clamp(0.,1.))*6.)
                }).collect();
                self.apply(Edit::Ink(self.tool,points));
            }
            Target::Field(v) => {
                let ground = |p| {
                    let P(u,t) = local(p);
                    v.ground(P(u*600.,t*400.))
                };
                if self.tool == Tool::Fence && !self.w.running && self.game_view.is_none() {
                    let pts: Option<Vec<_>> = raw.into_iter().map(ground).collect();
                    if let Some(pts) = pts { self.apply(Edit::Ink(self.tool,pts)); }
                    else { self.message = "Часть линии вне площадки. Стена не изменилась.".into(); }
                    return;
                }
                let Some(p) = ground(pixel) else { return };
                if self.game_view.is_some() && !self.w.running { return; }
                if self.w.running {
                    if self.w.replay.is_none() { self.w.destination = Some(p); }
                } else if matches!(self.tool,Tool::Crown|Tool::Trunk) {
                    self.message = "Дерево рисуется на сетке справа. Для направления света выберите «Тень».".into();
                } else { self.apply(Edit::Point(self.tool,p)); }
            }
            _ => self.action(a),
        }
    }

    pub fn panel(&mut self, cx: &mut PanelCx<'_, PageSpec>) {
        if cx.rect.width<=0. || cx.rect.height<=0. { return; }
        self.w.advance((cx.time.now.0*1_000_000.).round() as u64);
        if self.w.running { cx.out.request_frame(); }
        let mut hot = None;
        for (target,r) in self.draw(cx.render,cx.rect) {
            let id = WidgetId::from(format!("grove/{target:?}"));
            let tracker = match target {
                Target::Field(View::Top) => Some(0), Target::Field(View::Perspective) => Some(1),
                Target::Sketch => Some(2), Target::Slider(p) => Some(3+p as usize), _ => None,
            };
            let (kind,sense) = if tracker.is_some() { (WidgetKind::DragHandle,Sense::CLICK_AND_DRAG) }
                else { (WidgetKind::Button,Sense::CLICK|Sense::HOVER) };
            let coord = &mut cx.widgets.coord;
            coord.register_atomic(id.clone(),kind,r,sense,&cx.widgets.layer);
            coord.set_a11y(&id,format!("{target:?}"),None);
            coord.set_widget_cursor(&id,if tracker.is_some() { uzor::CursorIcon::Crosshair }
                else { uzor::CursorIcon::PointingHand });
            if cx.view.pointer_over(&id).is_some() { hot=Some(target); }
            if let Some(i) = tracker {
                for drag in self.drags[i].update(cx.view,&id,Grip::Target(r),None,cx.time.now.0) {
                    match drag {
                        Drag::Start { origin,.. } => {
                            self.active = Some(target);
                            self.fraction = ((origin.0-r.x)/r.width).clamp(0.,1.);
                            self.ink = vec![P(origin.0,origin.1)];
                        }
                        Drag::Move { pos,.. } if self.active==Some(target) => {
                            if matches!(target,Target::Slider(_)) {
                                self.fraction = ((pos.0-r.x)/r.width).clamp(0.,1.);
                            } else if self.ink.len() < MAX_INK { self.ink.push(P(pos.0,pos.1)); }
                        }
                        Drag::End { pos,.. } if self.active==Some(target) => {
                            self.finish(target,r,P(pos.0,pos.1));
                        }
                        _ => {}
                    }
                    cx.out.request_frame();
                }
                if self.drags[i].take_swallow() { continue; }
            }
            if cx.view.clicked(&id) && !self.dragging() {
                let p = cx.view.click_position(&id).unwrap_or((r.center_x(),r.center_y()));
                self.finish(target,r,P(p.0,p.1));
                cx.out.request_frame();
            }
        }
        if hot != self.hot { self.hot=hot; cx.out.request_frame(); }
    }
}
