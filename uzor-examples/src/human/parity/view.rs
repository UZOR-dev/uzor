//! HUS owns the frame and transport. All four images come from the same
//! guest response, including the two independent comparison maps.
use super::{Action as A,Lane,Tab,Viewer};
use crate::surface::Surface;
use serde_json::Value;
use uzor::{Rect,render::RenderContext};

type Draw<'a> = Surface<'a,A,[Rect;2]>;
const BG: &str = "#111418";
const BASE: &str = "#1a1e24";
const LINE: &str = "#31363e";
const INK: &str = "#eff3f7";
const DIM: &str = "#a3adba";
const AQUA: &str = "#72e0c3";
const DIFF: &str = "#ffae85";
const HIGHLIGHT: &str = "#213b39";
const FIELDS: &[&str] = &[
    "state.value","state.draft","state.selected","effects.counts","route.target",
    "interaction.focus","interaction.capture","interaction.press","interaction.hover",
    "interaction.overlays","interaction.scroll","interaction.cursor_icon","interaction.cursor_pressed",
    "interaction.cursor","route.blocker",
    "route.layer","route.widget","route.consumed","state.background","state.background_scroll",
    "state.theme","state.accent","effects.items","state","interaction",
];

fn short(s: &str, max: usize) -> String {
    if s.chars().count()<=max { return s.to_owned(); }
    let mut t = s.chars().take(max.saturating_sub(1)).collect::<String>();
    t.push('…');
    t
}

fn show(v: &Value, n: usize) -> String {
    if v.is_null() { return "—".into(); }
    short(&v.as_str().map(str::to_string).unwrap_or_else(||v.to_string()),n)
}

fn field<'a>(v:&'a Value,path:&str) -> &'a Value {
    path.split('.').fold(v,|v,s|&v[s])
}

fn name(id:&str) -> &str {
    match id {
        "dialog_equal"=>"Одинаковый результат",
        "dialog_value_diverges"=>"Разные значения",
        "dialog_double_effect"=>"Двойное сохранение",
        "dialog_overlay_shield"=>"Блокировка фона",
        "dialog_shifted_hit"=>"Смещение цели",
        "dialog_capture_reset"=>"Сброс захвата",
        "dialog_reload"=>"Обновление данных",
        _=>id,
    }
}

fn step_title(id:&str) -> &str {
    match id {
        "blocked_click"=>"Клик", "blocked_wheel"=>"Колесо", "list_scroll"=>"Список",
        "grab_again"=>"Повтор", "outside_again"=>"Выход 2", "grab"=>"Захват",
        "outside"=>"Выход", "release"=>"Отпустить", "blur"=>"Потеря", "reopen"=>"Возврат",
        "initial"=>"Старт", "reload"=>"Обновить", "focus"=>"Фокус", "edit"=>"Ввод",
        "commit"=>"Принять", "choose"=>"Выбор", "open"=>"Открыть", "save"=>"Запись",
        "escape"=>"Esc", "saved"=>"Итог", "edge"=>"Край", _=>id,
    }
}

fn button(d:&mut Draw<'_>,action:A,x:f64,y:f64,w:f64,title:&str,active:bool) {
    let hot = d.hit(action,x,y,w,30.);
    d.rect(if active {HIGHLIGHT} else if hot {"#3b434f"} else {"#262c34"},x,y,w,30.,6.);
    d.mid(title,x+w/2.,y+15.,13,if active {AQUA} else {INK});
}

fn arrow(d:&mut Draw<'_>,action:A,x:f64,y:f64,sign:f64) {
    if d.hit(action,x-14.,y-14.,28.,28.) { d.rect(LINE,x-14.,y-14.,28.,28.,6.); }
    d.path(DIM,&[(x-2.*sign,y-5.),(x+3.*sign,y),(x-2.*sign,y+5.)],1.6);
}

fn fit(area:Rect, [w,h]:[f64;2], factor:f64) -> Rect {
    let k = (area.width/w).min(area.height/h)*factor;
    let (width,height) = ((w*k).round().max(1.),(h*k).round().max(1.));
    Rect::new((area.x+(area.width-width)/2.).round(),(area.y+(area.height-height)/2.).round(),width,height)
}

impl Viewer {
    pub(super) fn draw(&mut self, area:Rect, c:&mut dyn RenderContext) {
        let scale = (area.width/1240.).min(area.height/790.).clamp(0.01,1.);
        let (w,h) = (area.width/scale,area.height/scale);
        c.save();
        c.translate(area.x,area.y);
        c.scale(scale,scale);
        let mut d: Draw<'_> = Surface {c,scale,x:area.x,y:area.y,hits:vec![],hot:self.pointer.hot,geometry:Some([Rect::default();2])};
        d.rect(BG,0.,0.,w,h,0.);
        self.toolbar(&mut d,w);
        self.sidebar(&mut d,h);
        let split = h-324.;
        let half = (w-224.)/2.;
        d.rect(LINE,224.+half,58.,1.,split-58.,0.);
        let pair = [Lane::A,Lane::B].map(|lane| {
            let i = lane as usize;
            let x = 224.+half*i as f64;
            let r = self.preview(&mut d,lane,x,half,split);
            Rect::new(area.x+r.x*scale,area.y+r.y*scale,r.width*scale,r.height*scale)
        });
        d.geometry = Some(pair);
        self.timeline(&mut d,w,split);
        self.inspector(&mut d,w,split+86.);
        d.c.restore();
        self.panels = d.geometry.unwrap();
        self.controls = d.hits;
    }

    fn toolbar(&self,d:&mut Draw<'_>,w:f64) {
        d.rect(BASE,0.,0.,w,58.,0.);
        d.rect(LINE,0.,57.,w,1.,0.);
        for (x,y,color) in [(19.,16.,AQUA),(28.,22.,"#a29cff")] {
            d.rect(color,x,y,15.,20.,4.);
            d.rect(BASE,x+3.,y+3.,9.,14.,2.);
        }
        d.label("HUS",54.,29.,19,INK);
        d.label("Сравнение",106.,30.,14,DIM);
        let playing = self.playing;
        let action = if playing {A::Pause} else {A::Play};
        let hot = d.hit(action,242.,12.,115.,34.);
        d.rect(if hot {"#a4f5dc"} else {AQUA},242.,12.,115.,34.,6.);
        if playing {
            for x in [257.,263.] { d.rect(BG,x,23.,3.,12.,0.); }
        } else {
            d.path(BG,&[(257.,23.),(267.,29.),(257.,35.)],0.);
        }
        d.label(if playing {"Пауза"} else {"Запуск"},277.,29.,14,BG);
        for (a,x,b,t) in [(A::Step,365.,66.,"Шаг"),(A::Reset,438.,75.,"Сброс"),
            (A::Replay,520.,98.,"Повторить"),(A::Reload,625.,95.,"Обновить")] {
            button(d,a,x,14.,b,t,false);
        }
        button(d,A::Link,w-192.,14.,170.,if self.linked {"Связанный ввод"} else {"Раздельный ввод"},self.linked);
        button(d,A::Align,728.,14.,108.,"Уравнять",self.zoom[0]==self.zoom[1]);
        let r = &self.session.report;
        let (text,color) = match r["status"].as_str() {
            _ if self.problem.is_some() => ("Ошибка",DIFF),
            Some("fail") => ("Расхождение",DIFF),
            Some("pass") => ("Совпадает",AQUA),
            _ if self.playing => ("Выполняется",AQUA),
            _ if self.session.position()==self.session.total() => ("Неполные данные",DIFF),
            _ => ("На паузе",DIM),
        };
        d.dot(color,w-373.,29.,4.);
        d.label(text,w-360.,29.,14,color);
    }

    fn sidebar(&self,d:&mut Draw<'_>,h:f64) {
        d.rect("#161a1f",0.,58.,223.,h-58.,0.);
        d.rect(LINE,223.,58.,1.,h-58.,0.);
        d.label("СЦЕНАРИИ",20.,88.,11,DIM);
        d.end(&self.sources.len().to_string(),204.,88.,12,DIM);
        let row = ((h-332.)/self.sources.len() as f64).min(60.);
        for (i,s) in self.sources.iter().enumerate() {
            let y = 110.+row*i as f64;
            let hot = d.hit(A::Select(i),8.,y,207.,row-2.);
            let active = i==self.index;
            if active || hot {
                d.rect(if active {HIGHLIGHT} else {LINE},8.,y,207.,row-2.,6.);
                if active { d.rect(AQUA,8.,y+9.,3.,row-20.,1.); }
            }
            d.label(&short(name(s.label()),23),20.,y+row/2.-10.,13,if active {AQUA} else {INK});
            d.label(&short(s.label(),28),20.,y+row/2.+10.,11,DIM);
        }
        let case = &self.session.case;
        let v = &case["viewport"];
        let y = h-206.;
        d.rect(LINE,20.,y,184.,1.,0.);
        d.label("УСЛОВИЯ ЗАПУСКА",20.,y+25.,11,DIM);
        d.label(&format!("{} × {}   ·   DPR {}",v["width"],v["height"],v["dpr"]),20.,y+52.,14,INK);
        d.label(&format!("{}   /   {}",show(&case["renderer"],16),show(&case["locale"],5)),20.,y+77.,13,DIM);
        if let Some(device)=case.get("device") {
            d.label(&format!("{} · {}",show(&device["kind"],10),show(&device["orientation"],10)),20.,y+101.,13,DIM);
        } else { d.label(&show(&case["fixture"]["revision"],24),20.,y+101.,13,DIM); }
        d.label(&format!("v1   ·   seed {}",show(&case["seed"],14)),20.,y+125.,13,DIM);
        d.label(&format!("Сеанс {:02}",self.generation),20.,y+167.,13,INK);
        d.end(&format!("{} вручную",self.session.manual),204.,y+167.,12,DIM);
    }

    fn image(&self,d:&mut Draw<'_>,id:&str,r:Rect) {
        let (w,h) = self.session.size;
        if let (Some(bytes),Some(p)) = (self.frame(id),d.c.image_painter()) {
            p.draw_image_rgba(bytes,w,h,r.x,r.y,r.width,r.height);
        } else if let Some(rows)=self.session.report[format!("cells_{id}")].as_array() {
            d.rect(BASE,r.x,r.y,r.width,r.height,0.);
            let line=(r.height/rows.len().max(1) as f64).min(23.);
            for (i,row) in rows.iter().take(128).enumerate() {
                d.label(&show(row,72),r.x+6.,r.y+(i as f64+0.5)*line,(line*0.68).max(5.) as i32,INK);
            }
        } else {
            d.rect(BASE,r.x,r.y,r.width,r.height,0.);
            d.mid("Нет кадра",r.x+r.width/2.,r.y+r.height/2.,13,DIFF);
        }
    }

    fn preview(&self,d:&mut Draw<'_>,lane:Lane,x:f64,w:f64,bottom:f64) -> Rect {
        let id = lane.id();
        let selected = self.selected == lane;
        let color = if lane == Lane::A {AQUA} else {"#b4abff"};
        let hot = d.hit(A::Inspect(lane),x+12.,67.,w-104.,36.);
        let version = &self.session.case[id];
        d.rect(if selected || hot {color} else {LINE},x+20.,73.,25.,24.,5.);
        d.mid(&id.to_uppercase(),x+32.,85.,14,if selected || hot {BG} else {INK});
        d.label(&show(&version["implementation"],18),x+56.,85.,15,INK);
        d.label(&show(&version["revision"],15),x+210.,85.,12,DIM);
        let clocks = &self.session.report["clocks"];
        if let Some(ms) = clocks[lane as usize].as_u64() {
            d.end(&format!("{ms} мс"),x+w-99.,85.,12,if clocks[0]!=clocks[1] {color} else {DIM});
        }
        let factor = [1.,0.8,0.6][self.zoom[lane as usize]];
        let r = fit(Rect::new(x+18.,112.,w-36.,bottom-130.),self.session.viewport,factor);
        let zoom = format!("{:.0} %",100.*r.width/self.session.viewport[0]);
        button(d,A::Zoom(lane),x+w-82.,70.,62.,&zoom,false);
        d.rect(if selected {color} else {LINE},r.x-1.,r.y-1.,r.width+2.,r.height+2.,1.);
        self.image(d,id,r);
        if self.tab==Tab::Hits {
            let report = &self.session.report;
            let other = if lane==Lane::A {"b"} else {"a"};
            let bounds = |side:&str| report[side]["interaction"]["bounds"].as_array().map(Vec::as_slice).unwrap_or_default();
            let [vw,vh] = self.session.viewport;
            for target in bounds(id) {
                let matched = bounds(other).iter().find(|peer|peer["name"]==target["name"]);
                if matched.is_some_and(|peer|peer["clipped"]==target["clipped"]) { continue; }
                let Ok([x,y,w,h]) = serde_json::from_value::<[f64;4]>(target["clipped"].clone()) else { continue };
                let left = r.x+x*r.width/vw;
                let top = r.y+y*r.height/vh;
                let right = left+w*r.width/vw;
                let bottom = top+h*r.height/vh;
                d.path("#ff6944",&[(left,top),(right,top),(right,bottom),(left,bottom),(left,top)],2.);
            }
        }
        // A replay marker is a viewer annotation. Raster and hit-test
        // comparisons still refer to the unmodified guest buffers.
        let cursor = &self.session.report[id]["interaction"]["cursor"];
        if let (Some(x),Some(y)) = (cursor["x"].as_f64(),cursor["y"].as_f64()) {
            let [vw,vh] = self.session.viewport;
            if (0.0..vw).contains(&x) && (0.0..vh).contains(&y) {
                let (x,y) = (r.x+x*r.width/vw,r.y+y*r.height/vh);
                d.dot(BG,x,y,5.);
                d.dot(if cursor["pressed"]==true { DIFF } else {color},x,y,3.);
            }
        }
        r
    }

    fn timeline(&self,d:&mut Draw<'_>,w:f64,y:f64) {
        let s = &self.session;
        let first = if s.earliest.is_object() { &s.earliest } else { &s.report["first"] };
        d.rect(BASE,224.,y,w-224.,86.,0.);
        d.rect(LINE,224.,y,w-224.,1.,0.);
        d.label(&format!("Шаг {} / {}",s.position(),s.total()),244.,y+23.,14,INK);
        let visible = s.total().clamp(1,12);
        let start = s.position().saturating_sub(visible/2).min(s.total().saturating_sub(visible));
        let dx = (w-534.)/visible as f64;
        for (i,step) in s.case["steps"].as_array().unwrap().iter().enumerate().skip(start).take(visible) {
            let x = 354.+(i-start) as f64*dx;
            let hot = d.hit(A::Seek(i+1),x,y+5.,dx-2.,36.);
            let bad = first["step_id"]==step["id"];
            let color = if bad {DIFF} else if hot {INK} else if i<s.position() {AQUA} else {LINE};
            d.rect(color,x,y+11.,dx-3.,if i+1==s.position() {6.} else {3.},1.);
            d.mid(&short(step_title(step["id"].as_str().unwrap_or("?")),((dx-3.)/7.) as usize),
                x+(dx-3.)/2.,y+30.,11,if bad {DIFF} else if i+1==s.position() {INK} else {DIM});
        }
        if let Some(message) = &self.problem {
            d.label(&short(message,106),244.,y+62.,14,DIFF);
        } else if first.is_object() {
            d.label(&format!("#{}    {}   /   {}",first["seq"],show(&first["step_id"],16),show(&first["field"],25)),244.,y+62.,14,DIFF);
            let expectation = if first["has_expectation"]==true {
                format!("Ожидалось    {}",show(&first["expected"],14))
            } else if first["at"].is_string() {
                if first["point"].is_object(){
                    format!("({},{})",first["point"]["x"],first["point"]["y"])
                }else{String::new()}
            } else if let Some(expected)=s.step_expectation() {
                format!("Ожидание шага    {}",show(expected,14))
            } else { String::new() };
            d.label(&format!("A   {}       B   {}       {}",show(&first["a"],12),
                show(&first["b"],12),expectation),690.,y+62.,13,INK);
            let checkpoint=if first["seq"]==0 {Some(0)}
                else if first["at"]=="checkpoint" && first["seq"]!=s.report["first"]["seq"] {
                    s.case["steps"].as_array().unwrap().iter().position(|v|v["id"]==first["step_id"]).map(|i|i+1)
                }else{None};
            if let Some(at)=checkpoint {
                button(d,A::Seek(at),w-179.,y+12.,158.,if at==0{"К началу"}else{"К расхождению"},true);
                if s.report["first"].is_object() {
                    button(d,A::First,w-179.,y+47.,158.,"К событию",false);
                }
            } else { button(d,A::First,w-179.,y+12.,158.,"К расхождению",true); }
        } else {
            let text = if let Some(why)=super::guest::missing_reason(&s.report) {
                    format!("Нет данных   {}",short(&why,78))
                }
                else if s.report["interactive"]==true { "Ручной ввод   /   Для чистой проверки нажмите «Повторить»".into() }
                else if s.report["status"]=="pass" { "Все проверки пройдены".into() }
                else if s.position()==s.total() { format!("Нет данных   {}",show(&s.report["missing"],78)) }
                else { format!("Дальше    {}   /   {}",show(&s.case["steps"][s.position()]["id"],28),
                    show(&s.case["steps"][s.position()]["method"],16)) };
            d.label(&text,244.,y+62.,13,DIM);
        }
    }

    pub(super) fn rows(&self) -> usize {
        match self.tab {
            Tab::Events => self.session.report["events"].as_array().map_or(0,Vec::len),
            Tab::State => FIELDS.len(),
            _ => self.session.report[self.tab.id()].as_object().map_or(0,|obj|obj.len()),
        }
    }

    fn inspector(&self,d:&mut Draw<'_>,w:f64,y:f64) {
        d.rect(LINE,224.,y,w-224.,1.,0.);
        for (tab,x,len,title) in [(Tab::State,244.,104.,"Состояние"),(Tab::Events,365.,88.,"События"),
            (Tab::Hits,470.,128.,"Карта целей"),(Tab::Pixels,615.,116.,"Пиксели")] {
            let hot = d.hit(A::Tab(tab),x,y+3.,len,38.);
            d.mid(title,x+len/2.,y+22.,14,if tab==self.tab {AQUA} else if hot {INK} else {DIM});
            if tab==self.tab { d.rect(AQUA,x,y+40.,len,2.,0.); }
        }
        let count = self.rows();
        d.end(&format!("{} / {}",(self.offset+1).min(count),count),w-98.,y+22.,12,DIM);
        arrow(d,A::Back,w-68.,y+22.,-1.);
        arrow(d,A::Next,w-32.,y+22.,1.);
        let r = &self.session.report;
        let data = &r[self.tab.id()];
        let diff = matches!(self.tab,Tab::Hits|Tab::Pixels);
        if diff {
            let area = fit(Rect::new(244.,y+54.,244.,170.),self.session.viewport,1.);
            d.rect(BASE,244.,y+54.,244.,170.,5.);
            self.image(d,self.tab.id(),area);
        }
        let x = if diff {512.} else {244.};
        let selected = self.selected.id();
        for row in 0..7 {
            let idx = row+self.offset;
            if idx>=count { break; }
            let top = y+51.+row as f64*25.;
            if row%2==0 { d.rect("#181d23",x,top,w-x-20.,25.,0.); }
            let ty = top+12.;
            match self.tab {
                Tab::State => {
                    let path = FIELDS[idx];
                    let a = field(&r["a"],path);
                    let b = field(&r["b"],path);
                    let ink = if a!=b {DIFF} else {INK};
                    d.label(path,x+10.,ty,13,DIM);
                    for (id,v,k) in [("a",a,0.),("b",b,1.)] {
                        let tx = x+265.+k*(w-x-285.)/2.;
                        d.label(&id.to_uppercase(),tx,ty,12,if id==selected {AQUA} else {DIM});
                        d.label(&show(v,37),tx+24.,ty,13,ink);
                    }
                }
                Tab::Events => {
                    let e = &data[count-1-idx];
                    let route = &e[selected]["route"];
                    let input = &e["input"][selected];
                    let origin = &e["input"]["method"];
                    let action = match input["phase"].as_str() {
                        Some(phase) => format!("{} · {}",show(origin,8),short(phase,8)),
                        None => show(origin,14),
                    };
                    if r["first"]["seq"]==e["seq"] {
                        d.rect("#392920",x,top,w-x-20.,25.,0.);
                        d.rect(DIFF,x,top,2.,25.,0.);
                    }
                    let ms = e["clocks"][self.selected as usize].as_u64().unwrap_or_else(||e["t_ms"].as_u64().unwrap_or(0));
                    d.label(&format!("#{}   {ms} ms",e["seq"]),x+10.,ty,12,DIM);
                    d.label(&show(&e["step_id"],22),x+152.,ty,13,INK);
                    d.label(&show(&e["mode"],12),x+342.,ty,12,DIM);
                    if input.is_null() && matches!(e["input"]["side"].as_str(),Some("a"|"b")) {
                        d.label("Без ввода",x+455.,ty,13,DIM);
                        continue;
                    }
                    d.label(&action,x+455.,ty,13,INK);
                    d.label(&format!("{}   /   {}",selected.to_uppercase(),show(&route["target"],19)),x+600.,ty,13,AQUA);
                    d.label(&show(&route["layer"],16),x+815.,ty,13,DIM);
                }
                _ => if let Some((key,value)) = data.as_object().and_then(|o|o.iter().nth(idx)) {
                    d.label(&short(key,20),x+10.,ty,13,DIM);
                    let text = if key=="examples" {
                        let point = &value[0];
                        if point.is_object() {
                            format!("{}  ({}, {})     A  {}     B  {}",show(&point["kind"],8),point["x"],point["y"],
                                show(&point["a"]["target"],12),show(&point["b"]["target"],12))
                        } else { "—".into() }
                    } else { show(value,60) };
                    d.label(&text,x+185.,ty,13,if key=="changed" && value!=0 {DIFF} else {INK});
                }
            }
        }
    }
}
