//! A single worksheet drives three interactive views on the ordinary page host.
//! All numbers and station names are illustrative.
mod art;
mod slide;
#[cfg(test)]
mod tests;

use crate::{page_app::{Page, PageSpec}, surface::Surface};
use uzor::{Rect, WidgetId, input::{KeyCode, Sense, WidgetKind}};
use uzor_framework::{KeyInput, PanelCx};
use uzor::ui::animation::Waypoints;
use uzor_office::{
    calculator::{Calculator, Key, keypad},
    chart_view::{ChartView, Shape}, formula::Cell, linked::{Binding, Kind},
    objects::{Bounds, Command, Place, Source}, presentation::{Link, Presentation, Style},
    range_view::RangeView, studio::Slide, surface::{Rect as Area, Views},
    workbook::{At, Range, Sheet},
};

const STATIONS: [&str; 6] = ["Порт", "Сосны", "Река", "Берег", "Скалы", "Мыс"];
const FIELDS: [&str; 5] = ["Вошли", "Вышли", "В пути", "Тариф", "Выручка"];
const INPUT: [[i32;3];6] = [[74,0,160],[48,12,120],[75,23,240],[31,59,180],[16,64,210],[8,37,150]];
const SHEET: &str = "journey";
const INK: &str = "#122e3d";
const PAPER: &str = "#f9f2df";
const LIGHT: &str = "#fff8e9";
const NAVY: &str = "#102536";
type Desk<'a> = Surface<'a, Action>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Page(usize), Travel, Station(usize), Follow(At), Cell(At), Mark(usize), Style(Kind),
    Change(i32), Enter, Calculate(Key), Commit, Cancel, Undo, Redo, Still,
}
use Action::{Station, Change, Enter, Calculate, Commit, Cancel, Undo, Redo, Still};

fn blank(_:usize, _:usize) -> Option<Cell> { Some(Cell::Empty) }

fn sheet() -> Sheet {
    let mut s = Sheet::blank(7, 5);
    let mut entries = Vec::new();
    for (i,[a,b,d]) in INPUT.into_iter().enumerate() {
        let r = i+1;
        let load = if i==0 { "=A1-B1".into() } else { format!("=C{i}+A{r}-B{r}") };
        for (c,expr) in [a.to_string(),b.to_string(),load,d.to_string(),format!("=C{r}*D{r}")].into_iter().enumerate() {
            entries.push(((r,c+1),Some(expr)));
        }
    }
    entries.push(((7,5),Some("=SUM(E1:E6)".into())));
    s.write(entries,&blank).unwrap();
    // Import with a clean edit history. Undo cannot remove the template.
    Sheet::open(s.document().clone(),(1..=7).collect(),5,&blank)
}

fn deck() -> Presentation {
    let mut p = Presentation::default();
    for (i,title) in ["Северный ход","Пассажиры","Выручка рейса"].into_iter().enumerate() {
        p.append(Slide { title:title.into(), source:SHEET.into(), ..Default::default() },
            Style {light:i==1,..Default::default()});
        if i==0 {continue;}
        let first = if i==1 {1} else {3};
        let last = first+2;
        let doc = p.objects_mut(i).unwrap();
        let table = doc.insert(Source::Cells {
            sheet:SHEET.into(),range:Range::new((1,first),(6,last))
        },Place::Canvas,Bounds::new(0.152,0.372,0.287,0.383)).unwrap();
        let binding = Binding::new(SHEET,Range::new((1,last),(6,last)),
            if i==1 {Kind::Curve} else {Kind::Bars}).unwrap();
        let chart = doc.insert(Source::Chart(binding),Place::Canvas,
            Bounds::new(0.535,0.418,0.403,0.274)).unwrap();
        p.connect(i,Link {table,chart}).unwrap();
    }
    p
}

pub struct Show {
    deck: Presentation,
    sheet: Sheet,
    page: usize,
    row: usize,
    still: bool,
    input: Option<Calculator>,
    warning: Option<&'static str>,
    views: Views,
    hover: Option<Action>,
    /// Typed targets in current window coordinates.
    pub hits: Vec<(Action,Rect)>,
    trip: Waypoints,
    last_clock: u64,
}

impl Default for Show {
    fn default() -> Self {
        let mut trip=Waypoints::new(STATIONS.len(),450,1_550).unwrap();
        trip.seek(2);
        Self {deck:deck(),sheet:sheet(),page:0,row:3,still:false,input:None,warning:None,
            views:Views::default(),hover:None,hits:vec![],trip,last_clock:0}
    }
}
impl Show {
    pub fn presentation(&self) -> &Presentation { &self.deck }
    pub fn page(&self) -> usize { self.page }
    pub fn row(&self) -> usize { self.row }
    pub fn value(&self, at:At) -> Option<i32> {
        let Cell::Numeric(n) = self.sheet.value(at,&blank).ok()? else {return None;};
        n.value.normalize().to_string().parse().ok()
    }
    fn n(&self,r:usize,c:usize) -> i32 { self.value((r,c)).expect("numeric demo column") }
    fn pair(&self) -> Option<Link> { self.deck.connections(self.page).next() }
    pub fn selected(&self) -> Option<At> {
        self.pair()?.cell(self.deck.objects(self.page)?,self.row).ok()
    }
    pub fn fixed(&self) -> bool {self.still}
    fn n_at_selected(&self) -> i32 {
        let (r,c)=self.selected().expect("editable cell");
        self.n(r,c)
    }
    fn editable(&self) -> bool { matches!(self.selected(),Some((_,1|4)) | Some((2..=6,2))) }
    fn refresh(&mut self) {
        let Some(doc) = self.deck.objects(self.page) else {return};
        self.views.resolve(doc,None,|_,r,c|self.sheet.value((r,c),&blank));
    }
    fn valid_edit(&self, at:At, value:i32) -> Result<(),&'static str> {
        if at.1==4 {
            return if (1..=999).contains(&value) {Ok(())} else {Err("Тариф от 1 до 999 ₽")};
        }
        if !(0..=360).contains(&value) {return Err("Допустимо от 0 до 360")}
        let mut onboard=0;
        for r in 1..=6 {
            let enter = if at==(r,1) {value} else {self.n(r,1)};
            let leave = if at==(r,2) {value} else {self.n(r,2)};
            if leave>onboard {return Err("Не хватает пассажиров для высадки")}
            onboard+=enter-leave;
            if onboard>360 {return Err("В поезде только 360 мест")}
        }
        Ok(())
    }
    fn write(&mut self,value:i32) -> bool {
        let Some(at)=self.selected() else {return false;};
        if !self.editable() {return false;}
        if let Err(message)=self.valid_edit(at,value) {
            self.warning=Some(message);
            return true;
        }
        if self.sheet.write([(at,Some(value.to_string()))],&blank).is_err() {return false;}
        self.input=None;
        self.refresh();
        true
    }
    pub fn playing(&self) -> bool { self.trip.playing() }
    fn tick(&mut self, now:u64) {
        self.last_clock=now;
        if self.trip.playing() {
            self.trip.tick(now);
            self.row=self.trip.index()+1;
        }
    }

    /// The first slide with a view onto this address is its detail view.
    fn target(&self, at:At) -> Option<usize> {
        self.deck.targets(SHEET,at).next().map(|(slide,_)|slide)
    }
    /// Common action surface for the viewer, keyboard and headless clients.
    pub fn activate(&mut self, action:Action) -> bool {
        if self.still && !matches!(action,Still|Action::Page(_)) {return false;}
        if self.input.is_some() && !matches!(action,Calculate(_)|Commit|Cancel) {return false;}
        self.warning=None;
        match action {
            Action::Page(i) if i<self.deck.slides.len() => {
                self.page=i;
                self.trip.seek(self.row-1);
                self.hover=None;
                self.refresh();
            }
            Still => { self.still=!self.still; self.trip.seek(self.row-1); }
            Action::Travel if self.page==0 => {
                if self.trip.playing() { self.trip.pause(self.last_clock); }
                else { self.trip.play(self.last_clock); }
                self.row=self.trip.index()+1;
            }
            Station(r) if (1..=6).contains(&r) => {
                self.trip.seek(r-1);
                self.row=r;
            }
            Action::Follow(at) => {
                let Some(origin)=self.selected() else {return false;};
                if !self.sheet.precedents(origin).chain(self.sheet.dependents(origin)).any(|a|a==at) {
                    return false;
                }
                let Some(i)=self.target(at) else {return false;};
                if self.page!=i {self.activate(Action::Page(i));}
                return self.activate(Action::Cell(at));
            }
            Action::Cell(at) => {
                let Some(link)=self.pair() else {return false;};
                let Ok(rebound)=link.choose(self.deck.objects_mut(self.page).unwrap(),at) else {return false;};
                self.row=at.0;
                if rebound {self.refresh();}
            }
            Action::Mark(r) => {
                let Some(link)=self.pair() else {return false;};
                let Ok(at)=link.cell(self.deck.objects(self.page).unwrap(),r) else {return false;};
                self.row=at.0;
            }
            Action::Style(kind @ (Kind::Curve|Kind::Bars)) => {
                let Some(link)=self.pair() else {return false;};
                if self.deck.objects_mut(self.page).unwrap().apply(Command::Kind {id:link.chart,kind}).is_err() {return false;}
            }
            Change(by) if self.editable() => {
                let current=self.value(self.selected().unwrap()).unwrap();
                return self.write(current.saturating_add(by));
            }
            Enter if self.editable() => self.input=Some(Calculator::seed(self.n_at_selected())),
            Calculate(key) if self.editable() => {
                let initial=self.n_at_selected();
                let calc=self.input.get_or_insert_with(||Calculator::seed(initial));
                if !calc.press(key) {self.warning=Some("Проверьте выражение");}
            }
            Commit if self.input.is_some() => {
                let Ok(value)=self.input.as_ref().unwrap().result() else {
                    self.warning=Some("Проверьте выражение");return true;
                };
                let Ok(n)=value.normalize().to_string().parse::<i32>() else {
                    self.warning=Some("Нужно целое число в пределах поля");return true;
                };
                return self.write(n);
            }
            Cancel if self.input.is_some() => self.input=None,
            Undo if self.sheet.can_undo() => {self.sheet.undo(&blank);self.refresh();}
            Redo if self.sheet.can_redo() => {self.sheet.redo(&blank);self.refresh();}
            _ => return false,
        }
        true
    }
}

impl Page for Show {
    fn title(&self) -> &str { "Северный ход" }
    fn size(&self) -> (u32,u32) { (1200,812) }
    fn show_chrome(&self) -> bool { !cfg!(target_arch="wasm32") }
    fn on_key(&mut self,key:&KeyInput) -> bool {
        if key.mods.ctrl || key.mods.alt || key.mods.meta {return false;}
        use KeyCode::*;
        if self.input.is_some() && !matches!(key.code,Escape|KeyCode::Enter) {
            return crate::pocket::key(key).is_some_and(|k|self.activate(Calculate(k)));
        }
        let a=match key.code {
            ArrowRight|PageDown if self.page<2 => Action::Page(self.page+1),
            ArrowLeft|PageUp if self.page>0 => Action::Page(self.page-1),
            ArrowDown if self.row<6 => Station(self.row+1),
            ArrowUp if self.row>1 => Station(self.row-1),
            Space if self.page==0 => Action::Travel,
            KeyCode::Enter => if self.input.is_some() {Commit} else {Action::Enter},
            Escape => Cancel,
            Plus => Change(1), Minus => Change(-1),
            _ => match key.text.as_deref().and_then(|s|s.parse::<u8>().ok()) {
                Some(v) if v<10 => Calculate(Key::Digit(v)),
                _ => return false,
            },
        };
        self.activate(a)
    }
    fn paint(&mut self,cx:&mut PanelCx<'_,PageSpec>,now:u64) {
        self.tick(now);
        let area=cx.rect;
        if area.width<=0. || area.height<=0. {return;}
        let phone=area.width<area.height*0.94;
        let (w,h) = if phone {(400.,824.)} else {(1200.,780.)};
        let scale=(area.width/w).min(area.height/h);
        let x=area.x+(area.width-w*scale)/2.;
        let y=area.y+(area.height-h*scale)/2.;
        let bg=if self.page==1 {PAPER} else {NAVY};
        cx.render.set_fill_color(bg);
        cx.render.fill_rect(area.x,area.y,area.width,area.height);
        cx.render.save();
        cx.render.translate(x,y);
        cx.render.scale(scale,scale);
        let margin=((area.width/scale-w)*0.5).max(0.);
        cx.render.clip_rect(-margin,0.,w+2.*margin,h);
        let mut d=Desk {c:cx.render,scale,x,y,hits:vec![],hot:self.hover,geometry:None};
        if self.page==0 {self.route(&mut d,phone,margin);} else {self.data_slide(&mut d,phone);}
        if self.still {d.hits.clear();}
        self.controls(&mut d,phone);
        if let Some(text)=&self.input {
            d.hits.clear();
            self.dial(&mut d,phone,text);
        }
        self.hits=d.hits;
        cx.render.restore();
        let mut action=None;
        let mut hover=None;
        for (i,&(a,rect)) in self.hits.iter().enumerate() {
            let occurrence=self.hits[..i].iter().filter(|(action,_)|*action==a).count();
            let id=WidgetId::from(format!("line/{}/{a:?}/{occurrence}",self.page));
            cx.widgets.coord.register_atomic(id.clone(),WidgetKind::Button,rect,
                Sense::CLICK|Sense::HOVER,&cx.widgets.layer);
            if cx.view.pointer_over(&id).is_some() {hover=Some(a);}
            if cx.view.clicked(&id) {action=Some(a);}
        }
        if self.hover!=hover {self.hover=hover;cx.out.request_frame();}
        if action.is_some_and(|a|self.activate(a)) || self.trip.playing() {cx.out.request_frame();}
    }
}
