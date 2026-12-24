//! Portable application document and live instances. No host or device coordinates are persisted.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use crate::pocket::Pocket;

pub(super) const KINDS:[&str;21]=["table","bars","record","range","summary","note","pocket","scatter","talk","candles","map","rooms","transfers","board","register","inspector","graph","timeline","document","formula","line-plot"];
pub(super) const TITLES:[&str;21]=["Таблица","Диаграмма","Карточка","Порог","Итоги","Заметки","Калькулятор","Точки XY","Чат","Свечи","Карта сети","Каналы","Передачи","Канбан","Регистр","Инспектор","Граф","События","Документ","Формула","Прямая"];
pub(super) const ZONES:[&str;4]=["main","left","right","bottom"];
pub(super) const EDGES:[&str;4]=["Центр","Слева","Справа","Снизу"];
pub(crate) const LAYOUTS:[&str;8]=["dock","sidebar","stack","tabs","nested","grid","adaptive","rail"];
pub(super) const LAYOUT_NAMES:[&str;8]=["Свободный док","Сайдбар слева","Вертикально","Вкладки","Вложенный док","Сетка","По фокусу","Складная панель"];
pub(crate) const PLANES:[&str;7]=["direct","fixed","shared","local","bottom","hybrid","edge"];
pub(super) const PLANE_NAMES:[&str;7]=["Без полосы","Главная панель","Общая сверху","Внутри панелей","Общая снизу","Смешанная","В боковой полосе"];
pub(super) const MOBILE:[&str;8]=["Нижняя шторка","Меню слева","Две области","Вкладки","Инспектор справа","Аккордеон","Плавающий лист","Боковая лента"];
pub(crate) const PATTERNS:[&str;8]=["inbox","terminal","network","classic","follow","canvas","per-panel","stream"];
pub(super) const LABELS:[&str;8]=["Переписка","Терминал","Сеть","A   Главный вид","B   За фокусом","C   Общий край","D   Свои команды","Поток"];
pub(super) const STYLE_KEYS:[&str;5]=["chrome","toolbar","panels","seams","scroll"];
pub(super) const STYLES:[&[&str];5]=[&["system","integrated","glass","unified"],&["single","double"],&["headers","bare"],&["islands","line"],&["buttons","track","overlay"]];
pub(super) const STYLE_TEXT:[&[&str];5]=[&["Системный","Встроенный","Прозрачный","Общий фон"],&["Один ряд","Второй ряд"],&["Заголовки","Без рамки"],&["Острова","Линия"],&["Кнопки","Дорожка","Поверх"]];
pub(super) const LIMIT:usize=8;
pub(super) const ROOMS:[&str;6]=["Студия","Исследования","Общий канал","Редакция","Обсуждение","Заметки"];
pub(super) const PERIODS:[&str;3]=["5 м","1 ч","1 д"];
pub(super) const SHEETS:[&str;4]=["Маршрут","Узлы","События","Профиль"];
pub(super) const NODES:[&str;4]=["Лиссабон","Рейкьявик","Хельсинки","Стамбул"];
pub(super) type Id=u32;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Command{
    Scene(super::scenes::Op),Inline(super::inplace::Op),Surface(panels::Target,panels::Op),
    Measure,Fitting(usize,usize),LayoutStyle,Outside(u8),Story(super::story::Act),
    Split(u32,bool),Cross(u32),Rail(u32),Band(usize),ToolAction(usize,usize),Ink,Pen,Erase,Canvas,
    #[cfg(feature="boring-inspection")]
    Audit(usize),
    Pick(usize),Breakdown,Rebuild,Adjust(Id),Mismatch(Id),
    Family(usize),Entry(Id,usize),Object(Id,usize),Scrub(Id),Shelf,
    Atlas,Case(usize),Chrome,Tool(usize),Slot(usize),Seam(usize),ResetChrome,
    #[cfg(target_arch="wasm32")]
    Publish,
    Sheet(Id),MaximizePane,SwitchChat(Id),Transfer(Id),Metric(Id,usize),Gallery,Style,Pattern(usize),StyleSet(usize,usize),Side(usize),RestoreZone(usize),Activate(Id),Hide(Id),Scroll(Id),Pull,ReturnMain,
    Primary(Id),Compose(Id),Post(Id),Room(Id,usize),Period(Id,usize),Inspect(Id,usize),MapTab(Id,usize),Power(Id),Node(Id,usize),
    Lab,Trial,Layouts,Planes,Layout(usize),Plane(usize),Override(usize),Fold,ResetTrial,
    Brush(Id),Sample(Id),Clear(Id),Sort(Id),Open(Id),Source,Back,Fit(Id),Find(Id),
    Terminal,Devices,Target(usize),Browser,Turn,Project,Library,Layers,Close,Run,Shell,New,Example,Undo,Redo,Store,Restore,Export,
    Add(usize),Move(Id),Focus(Id),Place(usize),Remove,Rename,Name,
    Wire,Connect(Id),Disconnect,ShowMenu,ShowDock,Pin,Menu,Jump(Id),Dock(Id),
    Ratio(usize),Choose(Id,usize),Page(Id,bool),Slide(Id),Number(Id,bool),Write(Id),
    Key(Id,crate::pocket::Action),Track,Snapshot,Study,Resume,
}
use Command as W;
impl Command{
    pub fn path(self)->String{
        let key=match self{
            W::Surface(t,op)=>format!("surface/{}/{}",t.path(),op.path()),
            W::Fitting(i,v)=>format!("canvas/style/{}/{v}",canvas::STYLE_ROWS[i].0),
            W::LayoutStyle=>"canvas/style".into(),
            W::Outside(i)=>format!("dismiss/{i}"),
            W::Scene(op)=>format!("panel/scene/{}",op.path()),
            W::Inline(op)=>format!("panel/inline/{}",op.path()),
            W::Story(a)=>format!("panel/thread/{}",a.path()),
            W::Split(path,_)=>format!("canvas/split/{path}"),
            W::Cross(path)=>format!("canvas/cross/{path}"),
            W::Rail(path)=>format!("canvas/rail/{path}"),
            W::Band(i)=>format!("canvas/{}/toggle",["top","bottom"][i]),
            W::ToolAction(i,k)=>format!("canvas/{}/item/{k}",["top","bottom"][i]),
            W::Ink=>"canvas/draw".into(),W::Pen=>"canvas/pen".into(),W::Erase=>"canvas/clear".into(),
            W::Canvas=>"canvas/enable".into(),
            #[cfg(feature="boring-inspection")]
            W::Audit(i)=>format!("inspection/{}",super::inspection::command(i)),
            W::Breakdown=>"review".into(),
            W::Mismatch(i)=>format!("panel/{i}/mismatch"),
            W::Pick(i)=>format!("template/{}",collection::SAMPLES[i].key),
            W::Adjust(i)=>format!("panel/{i}/slope"),
            W::Family(i)=>format!("family/{i}"),
            W::Entry(i,j)=>format!("panel/{i}/entry/{j}"),
            W::Object(i,j)=>format!("panel/{i}/object/{j}"),
            W::Scrub(i)=>format!("panel/{i}/scrub"),
            W::Case(i)=>format!("atlas/{}",atlas::CASES[i].key),
            W::Tool(i)=>format!("tool/{}",chrome::KEYS[i]),
            W::Slot(i)=>format!("slot/{}/{}",if i<10{"top"}else{"bottom"},i%10),
            W::Seam(z)=>format!("seam/{}",ZONES[z]),
            W::Sheet(i)=>format!("panel/{i}/sheet"),
            W::SwitchChat(i)=>format!("panel/{i}/switch-chat"),
            W::Transfer(i)=>format!("panel/{i}/pause"),
            W::Metric(i,k)=>format!("panel/{i}/metric/{k}"),
            W::Pattern(k)=>format!("pattern/{}",PATTERNS[k]),
            W::StyleSet(k,v)=>format!("style/{}/{}",STYLE_KEYS[k],STYLES[k][v]),
            W::RestoreZone(z)=>format!("restore/{}",ZONES[z]),
            W::Activate(i)=>format!("panel/{i}/activate"),
            W::Side(z)=>format!("side/{}",ZONES[z]),
            W::Hide(i)=>format!("panel/{i}/hide"),W::Scroll(i)=>format!("panel/{i}/scroll"),
            W::Primary(i)=>format!("panel/{i}/primary"),
            W::Compose(i)=>format!("panel/{i}/compose"),W::Post(i)=>format!("panel/{i}/post"),
            W::Room(i,v)=>format!("panel/{i}/room/{v}"),W::Period(i,v)=>format!("panel/{i}/period/{v}"),
            W::Inspect(i,v)=>format!("panel/{i}/candle/{v}"),W::MapTab(i,v)=>format!("panel/{i}/sheet/{v}"),
            W::Power(i)=>format!("panel/{i}/power"),W::Node(i,v)=>format!("panel/{i}/node/{v}"),
            W::Layout(k)=>format!("layout/{}",LAYOUTS[k]),
            W::Plane(k)=>format!("plane/{}",PLANES[k]),
            W::Override(k)=>format!("override/{}",PLANES.get(k).copied().unwrap_or("inherit")),
            W::Brush(i)=>format!("panel/{i}/brush"),
            W::Sample(i)=>format!("panel/{i}/sample"),
            W::Clear(i)=>format!("panel/{i}/clear"),
            W::Sort(i)=>format!("panel/{i}/sort"),
            W::Open(i)=>format!("panel/{i}/open"),
            W::Fit(i)=>format!("panel/{i}/fit"),
            W::Find(i)=>format!("panel/{i}/find"),
            W::Target(i)=>format!("target/{}",OS.get(i).copied().unwrap_or("tablet")),
            W::Add(k)=>format!("add/{}",KINDS[k]),
            W::Move(i)=>format!("panel/{i}/move"),
            W::Focus(i)=>format!("panel/{i}/focus"),
            W::Place(z)=>format!("place/{}",ZONES[z]),
            W::Ratio(z)=>format!("resize/{}",ZONES[z]),
            W::Connect(i)=>format!("connect/{i}"),
            W::Jump(i)=>format!("menu/{i}"),
            W::Dock(i)=>format!("dock/{i}"),
            W::Choose(i,j)=>format!("panel/{i}/row/{j}"),
            W::Page(i,b)=>format!("panel/{i}/{}",if b{"next"}else{"prev"}),
            W::Slide(i)=>format!("panel/{i}/slider"),
            W::Number(i,b)=>format!("panel/{i}/{}",if b{"inc"}else{"dec"}),
            W::Write(i)=>format!("panel/{i}/write"),
            W::Key(i,k)=>format!("panel/{i}/key/{k:?}").replace(['(',')',' '],"_").to_lowercase(),
            a=>format!("{a:?}").to_lowercase(),
        };
        format!("work/{key}")
    }
    pub fn drag(self)->bool{matches!(self,W::Scene(op) if op.drag())||matches!(self,W::Inline(op) if op.drag())||matches!(self,W::Story(a) if a.drag())||matches!(self,W::Surface(_,panels::Op::Grip|panels::Op::Move)|W::Split(..)|W::Cross(_)|W::Ink|W::Adjust(_)|W::Object(..)|W::Scrub(_)|W::Tool(_)|W::Slot(_)|W::Pull|W::Scroll(_)|W::Brush(_)|W::Add(_)|W::Move(_)|W::Ratio(_)|W::Slide(_))}
    pub fn label(self,w:&Workshop)->String{
        #[cfg(feature="boring-inspection")]
        if let W::Audit(i)=self{return super::inspection::label(i).to_owned()}
        match self{
            W::Fitting(i,v)=>canvas::STYLE_ROWS[i].2[v].into(),
            W::LayoutStyle=>"Стыки и панели".into(),
            W::Measure=>"Измерения".into(),
            W::Outside(_)=>"Закрыть по фону".into(),
            W::Scene(op)=>op.label().into(),
            W::Inline(op)=>op.label().into(),
            W::Story(a)=>a.label().into(),
            W::Surface(_,op)=>op.label().into(),
            W::Split(path,_)=>format!("Изменить пропорцию · {path}"),
            W::Cross(path)=>format!("Изменить обе оси · {path}"),
            W::Rail(_)=>"Свернуть или раскрыть сайдбар".into(),
            W::Band(_)=>"Скрыть или вернуть панель команд".into(),
            W::ToolAction(i,k)=>w.bar_item(i,k).map(|(_,name)|name).unwrap_or_default(),
            W::Pen=>"Рисовать поверх панелей".into(),W::Erase=>"Очистить рисунок".into(),
            W::Ink=>"Холст для рисования".into(),W::Canvas=>"Вложенные доки".into(),
            W::Family(i)=>atlas::GROUPS[i].into(),
            W::Shelf=>"Другая группа панелей".into(),
            W::Entry(_,j)|W::Object(_,j)=>format!("Элемент {}",j+1),
            W::Scrub(_)=>"Выбрать момент".into(),
            W::Case(i)=>atlas::CASES[i].title.into(),
            W::Mismatch(_)=>"Показать расхождение".into(),
            W::Pick(i)=>collection::SAMPLES[i].name.into(),
            W::Adjust(_)=>"Потяни точку вверх или вниз".into(),
            W::Breakdown=>"Разбор проекта".into(),W::Rebuild=>"Пересобрать проект".into(),
            W::Tool(i)=>chrome::NAMES[i].into(),
            W::Slot(i)=>format!("{} {} · {}",if i<10{"Верх"}else{"Низ"},i%10+1,chrome::NAMES[w.doc.strip()[i]]),
            W::Seam(z)=>format!("Разделитель · {}",EDGES[z]),
            W::Add(k)=>format!("Добавить · {}",TITLES[k]),
            W::Move(i)|W::Focus(i)|W::Jump(i)|W::Connect(i)|W::Dock(i)=>w.doc.get(i).map(|p|p.name.clone()).unwrap_or_default(),
            W::Place(z)=>EDGES[z].into(),W::Ratio(z)=>format!("Размер · {}",EDGES[z]),
            W::Choose(_,j)=>format!("Строка {}",j+1),
            W::Key(_,k)=>format!("{k:?}"),
            _=>match self{
                #[cfg(target_arch="wasm32")]
                W::Publish=>"Приложение HTML",
                W::Gallery=>"Коллекция",W::Style=>"Устройство окна",W::Pattern(k)=>LABELS[k],
                W::StyleSet(k,v)=>STYLE_TEXT[k][v],W::Hide(_)=>"Скрыть панель",W::Side(z)=>EDGES[z],W::RestoreZone(_)=>"Развернуть боковую панель",W::Activate(_)=>"Передать фокус панели",
                W::Sheet(_)=>"Показать поверх рабочей области",W::MaximizePane=>"Показать одну панель или все",W::SwitchChat(_)=>"Чат и участники",
                W::Transfer(_)=>"Приостановить или продолжить",W::Metric(_,0)=>"Скорость",W::Metric(_,_)=>"Хранилище",
                W::Primary(i)=>match w.doc.get(i).map(|p|p.kind){Some(8)=>"Отправить",Some(9)=>"Период",Some(12)=>"Пауза",_=>"Связь"},
                W::Compose(_)=>"Сообщение",W::Post(_)=>"Отправить в макет",W::Room(_,v)=>ROOMS[v],
                W::Period(_,v)=>PERIODS[v],W::Inspect(_,_)=>"Выбрать свечу",W::MapTab(_,v)=>SHEETS[v],
                W::Power(_)=>"Переключить соединение в макете",W::Node(_,v)=>NODES[v],
                W::Pull=>"Развернуть или убрать панель",W::ReturnMain=>"К основной панели",W::Scroll(_)=>"Прокрутить",
                W::Lab=>"Макеты и команды",W::Layouts=>"Компоновка",W::Planes=>"Панели команд",
                W::Trial=>"Открыть задачу S06",W::ResetTrial=>"Сначала",W::Fold=>"Свернуть или раскрыть",
                W::Layout(k)=>LAYOUT_NAMES[k],W::Plane(k)=>PLANE_NAMES[k],
                W::Override(k)=>PLANE_NAMES.get(k).copied().unwrap_or("Как в проекте"),
                W::Brush(_)=>"Выделить рамкой",W::Sample(_)=>"Задать рамку 40–70 МБ, 30–60 с",
                W::Clear(_)=>"Очистить отбор",W::Sort(_)=>"Порядок по времени",W::Open(_)=>"Открыть запись",
                W::Source=>"Показать источник",W::Back=>"Назад",W::Fit(_)=>"Развернуть или восстановить",
                W::Find(_)=>"Перейти к связанной таблице",
                W::Atlas=>"Архив разборов",W::Chrome=>"Кнопки и зоны перетаскивания",W::ResetChrome=>"Очистить обе полосы",
                W::Terminal=>"Терминал",W::Devices=>"Устройства",W::Target(i)=>OS_NAMES.get(i).copied().unwrap_or("Планшет"),
                W::Browser=>"Браузер",W::Turn=>"Повернуть",W::Project=>"Проект",W::Library=>"Виджеты",W::Layers=>"Панели",W::Close=>"Закрыть",
                W::Run=>if w.edit{"Запустить"}else{"Изменить"},W::Shell=>"Внутри устройства или отдельно",
                W::New=>"Чистый лист",W::Example=>"Пример",W::Undo=>"Отменить",W::Redo=>"Повторить",
                W::Store=>"Сохранить",W::Restore=>"Открыть сохранённый",W::Export=>"Скачать проект",
                W::Remove=>"Удалить панель",W::Rename=>"Имя панели",W::Name=>"Имя проекта",
                W::Wire=>"Связать",W::Disconnect=>"Отвязать",W::ShowMenu=>"Меню приложения",
                W::ShowDock=>"Док",W::Pin=>"Закрепить в доке",W::Menu=>"Меню",
                W::Slide(i)=>if w.doc.get(i).is_some_and(|p|p.kind==19){"Параметр формулы"}else{"Порог в секундах"},W::Write(_)=>"Текст",W::Number(_,true)=>"Больше",
                W::Number(_,false)=>"Меньше",W::Page(_,true)=>"Далее",W::Page(_,false)=>"Назад",
                W::Track=>"Запись",W::Snapshot=>"Снимок",W::Study=>"Исследование",W::Resume=>"Конструктор",
                _=>unreachable!()
            }.into()
        }
    }
}

#[derive(Clone,Debug,PartialEq)]
pub(crate) struct Panel{
    pub id:Id,pub name:String,pub kind:usize,pub zone:usize,pub source:Option<Id>,pub pinned:bool,
    pub text:String,pub level:u32,
}
#[derive(Clone,Debug,PartialEq)]
pub(crate) struct Document{
    pub surfaces:Vec<panels::Entry>,
    pub canvas:Option<canvas::Canvas>,
    pub chrome:Option<[usize;20]>,pub seams:[Option<bool>;3],pub case:Option<usize>,
    pub style:[usize;5],pub layout:usize,pub plane:usize,pub overrides:BTreeMap<Id,usize>,
    pub name:String,pub panels:Vec<Panel>,pub menu:bool,pub dock:bool,pub sizes:[u32;3],
}
impl Default for Document{
    fn default()->Self{
        Self{surfaces:vec![],canvas:None,case:None,chrome:None,seams:[None;3],style:[0;5],layout:0,plane:0,overrides:BTreeMap::new(),name:"Мой проект".into(),panels:Vec::new(),menu:true,dock:true,sizes:[24,26,32]}
    }
}
impl Document{
    pub fn get(&self,id:Id)->Option<&Panel>{self.panels.iter().find(|p|p.id==id)}
    pub fn panel(&mut self,id:Id)->Option<&mut Panel>{self.panels.iter_mut().find(|p|p.id==id)}
    pub fn linkable(&self,from:Id,to:Id)->bool{
        let (Some(a),Some(b))=(self.get(from),self.get(to)) else{return false;};
        if !matches!((a.kind,b.kind),(0|1,0|1|2|4)|(3|7,0|1|4)|(11,8)|(13..=19,13..=19)|(19,20)){return false;}
        let mut next=Some(from);
        for _ in 0..=self.panels.len(){
            let Some(id)=next else{return true;};
            if id==to{return false;}
            next=self.get(id).and_then(|p|p.source);
        }
        false
    }
    pub fn json(&self)->Value{
        let mut out=json!({"name":self.name,"menu":self.menu,"dock":self.dock,"sizes":self.sizes,
            "panels":self.panels.iter().map(|p|json!({"id":p.id,"name":p.name,"kind":KINDS[p.kind],
                "zone":ZONES[p.zone],"from":p.source,"pin":p.pinned,"text":p.text,"level":p.level})).collect::<Vec<_>>()});
        if let Some(i)=self.case{out["study"]=json!(atlas::CASES[i].key);}
        if !self.surfaces.is_empty(){out["surfaces"]=json!(self.surfaces);}
        if let Some(canvas)=&self.canvas{out["canvas"]=json!(canvas);}
        if let Some(strip)=self.chrome{out["bands"]=json!(strip.map(|i|chrome::KEYS[i]));}
        if self.seams!=[None;3]{out["lines"]=json!(self.seams);}
        if self.style!=[0;5]{
            out["style"]=self.style_json();
        }
        if self.layout!=0||self.plane!=0||!self.overrides.is_empty(){
            out["presentation"]=json!({"layout":LAYOUTS[self.layout],"plane":PLANES[self.plane],
                "overrides":self.overrides.iter().map(|(id,k)|json!([id,PLANES[*k]])).collect::<Vec<_>>()});
        }
        out
    }
    pub fn style_json(&self)->Value{
        Value::Object((0..5).map(|i|(STYLE_KEYS[i].into(),json!(STYLES[i][self.style[i]]))).collect())
    }
    pub fn parse(v:&Value)->Result<Self,String>{
        // Early documents allowed host controls in custom chrome. Keep their geometry
        // without granting a saved document the power to launch a host application.
        let mut migrated=v.clone();
        if let Some(keys)=migrated.get_mut("bands").and_then(Value::as_array_mut){
            for key in keys{
                if matches!(key.as_str(),Some("devices"|"host"|"suite")){*key=json!("empty");}
            }
        }
        atlas::migrate(&mut migrated);
        let v=&migrated;
        let name=|q:&Value|q.as_str().filter(|s|!s.trim().is_empty()&&s.chars().count()<=28&&!s.chars().any(char::is_control))
            .map(str::to_owned).ok_or("invalid name");
        let mut doc=Self{canvas:None,case:None,chrome:None,seams:[None;3],style:[0;5],layout:0,plane:0,overrides:BTreeMap::new(),name:name(&v["name"])?,menu:v["menu"].as_bool().ok_or("menu")?,
            dock:v["dock"].as_bool().ok_or("dock")?,panels:vec![],surfaces:vec![],
            sizes:serde_json::from_value(v["sizes"].clone()).map_err(|_|"invalid sizes")?};
        if doc.sizes.iter().any(|&s|!(17..=38).contains(&s)){return Err("invalid size".into());}
        let mut ids=BTreeSet::new();
        let panels=v["panels"].as_array().ok_or("missing panels")?;
        let limit=if v.get("canvas").is_some(){canvas::LIMIT}else{LIMIT};
        if panels.len()>limit{return Err("too many panels".into());}
        for p in panels {
            let id=p["id"].as_u64().filter(|n|(1..=999999).contains(n)).ok_or("invalid id")? as Id;
            if !ids.insert(id){return Err("duplicate panel".into());}
            doc.panels.push(Panel{id,name:name(&p["name"])?,
                kind:KINDS.iter().position(|&s|s==p["kind"]).ok_or("unknown widget")?,
                zone:ZONES.iter().position(|&s|s==p["zone"]).ok_or("unknown placement")?,
                source:serde_json::from_value(p["from"].clone()).map_err(|_|"bad link")?,
                pinned:p["pin"].as_bool().ok_or("pin")?,
                text:p["text"].as_str().filter(|s|s.chars().count()<=1024).ok_or("text")?.into(),
                level:p["level"].as_u64().filter(|n|*n<=100).ok_or("level")? as u32});
        }
        if doc.panels.iter().any(|p|p.source.is_some_and(|s|!doc.linkable(s,p.id))){return Err("invalid or cyclic link".into());}
        if let Some(id)=v.get("study"){doc.case=Some(atlas::CASES.iter().position(|c|id==c.key).ok_or("unknown study")?);}
        if let Some(bands)=v.get("bands"){
            let mut strip=[0;20];
            let mut used=BTreeSet::new();
            for (i,key) in bands.as_array().filter(|v|v.len()==20).ok_or("invalid bands")?.iter().enumerate(){
                strip[i]=chrome::KEYS.iter().position(|s|key==*s).ok_or("unknown command")?;
                if strip[i]>1&&!used.insert(strip[i]){return Err("duplicate command".into());}
            }
            doc.chrome=Some(strip);
        }
        if let Some(v)=v.get("lines"){doc.seams=serde_json::from_value(v.clone()).map_err(|_|"invalid seams")?;}
        if let Some(style)=v.get("style"){
            for (i,key) in STYLE_KEYS.iter().enumerate(){
                doc.style[i]=STYLES[i].iter().position(|v|style[*key]==*v).ok_or("invalid window style")?;
            }
        }
        if let Some(p)=v.get("presentation"){
            doc.layout=LAYOUTS.iter().position(|&s|s==p["layout"]).ok_or("invalid layout")?;
            doc.plane=PLANES.iter().position(|&s|s==p["plane"]).ok_or("invalid plane")?;
            for item in p["overrides"].as_array().ok_or("missing overrides")?{
                let id:Id=serde_json::from_value(item[0].clone()).map_err(|_|"invalid recipient")?;
                if !ids.contains(&id){return Err("unknown recipient".into());}
                let policy=PLANES.iter().position(|&s|s==item[1]).filter(|i|matches!(*i,0|2|3)).ok_or("invalid panel policy")?;
                doc.overrides.insert(id,policy);
            }
        }
        if let Some(model)=v.get("canvas"){
            let canvas:canvas::Canvas=serde_json::from_value(model.clone()).map_err(|e|e.to_string())?;
            canvas.validate(&doc)?;
            doc.canvas=Some(canvas);
        }
        if let Some(list)=v.get("surfaces"){
            doc.surfaces=serde_json::from_value(list.clone()).map_err(|e|e.to_string())?;
            doc.check_surfaces()?;
        }
        let mut canonical=doc.json();
        if doc.canvas.is_some(){canonical["canvas"]=v["canvas"].clone();}
        if canonical!=*v{return Err("unsupported document fields".into());}
        Ok(doc)
    }
}

#[derive(Default)]
pub(crate) struct Live{
    pub(super) scene:std::cell::OnceCell<Box<super::scenes::State>>,
    pub in_place:super::inplace::Model,
    pub board:std::cell::Cell<Option<Rect>>,pub stage:[Option<usize>;6],pub nodes:[Option<[f64;2]>;6],
    pub route:usize,pub sheet:usize,pub enabled:bool,pub inspect:Option<usize>,pub draft:String,
    pub messages:Vec<(usize,String)>,pub scroll_max:std::cell::Cell<usize>,
    pub desc:bool,pub bounds:Option<Bounds>,pub row:Option<usize>,pub scroll:usize,pub pocket:Pocket,
}
#[derive(Clone,Copy,PartialEq,Debug)]
pub(crate) enum Overlay{None,Breakdown,Chrome,Atlas,Sheet(Id),Gallery,Style,Lab,Layouts,Planes,Detail(Id),Source(Id),Devices,Project,Layers,Wire,Menu,Palette}
pub(crate) struct Workshop{
    pub canvas:canvas::Session,
    pub family:usize,pub shelf:bool,pub tool:usize,pub floating:Option<W>,
    pub welcome:bool,pub folded_zones:[bool;4],pub hidden:BTreeSet<Id>,pub transition:Option<u64>,pub pull:Option<f64>,pub expanded:bool,
    pub pointer:Option<(f64,f64)>,pub phone:std::cell::Cell<bool>,
    pub doc:Document, pub live:BTreeMap<Id,Live>,pub focus:Id,pub tabs:[Id;4],
    pub brush:Option<(Id,Bounds)>,pub folded:bool,pub zoom:Option<Id>,
    pub edit:bool,pub palette:bool,pub overlay:Overlay,pub standalone:bool,pub active:bool,
    pub saved:Option<Document>,pub past:Vec<Document>,pub future:Vec<Document>,
    pub slider:Option<(Id,u32)>,pub drag:Option<(W,usize)>,pub compact:std::cell::Cell<bool>,pub viewport:std::cell::Cell<Rect>,pub preview:Option<(usize,u32)>,
    pub typing:Option<(W,String)>,pub notice:String, pub next:Id,pub overlay_page:usize,
}
impl Default for Workshop{
    fn default()->Self{
        Self{canvas:Default::default(),family:5,shelf:false,tool:1,floating:None,welcome:true,folded_zones:[false;4],hidden:BTreeSet::new(),transition:None,pull:None,expanded:false,pointer:None,phone:std::cell::Cell::new(false),
            brush:None,folded:false,zoom:None,doc:Document::default(),live:BTreeMap::new(),focus:0,tabs:[0;4],edit:true,palette:true,
            overlay:Overlay::None,standalone:false,active:false,saved:None,past:vec![],future:vec![],
            slider:None,drag:None,compact:std::cell::Cell::new(false),viewport:std::cell::Cell::new(Rect::new(0.,0.,0.,0.)),preview:None,
            typing:None,notice:String::new(),next:1,overlay_page:0}
    }
}
impl Workshop{
    pub fn select(&mut self,id:Id){
        if let Some(p)=self.doc.get(id){
            self.hidden.remove(&id);
            self.folded_zones[p.zone]=false;
            self.focus=id;self.tabs[p.zone]=id;
            if let Some(c)=&mut self.doc.canvas{c.activate(id);}
            if self.zoom.is_some(){self.zoom=Some(id);}
            if self.folded&&self.doc.panels.first().is_some_and(|p|p.id!=id){self.folded=false;}
        }
    }
    pub fn swap_document(&mut self,doc:Document)->Document{
        self.canvas.reset_gesture();
        let old=std::mem::replace(&mut self.doc,doc);
        if let Some(selected)=self.doc.canvas.as_ref().and_then(|c|c.selected_tab(self.focus)){
            self.focus=selected;
        }
        self.live.retain(|id,_|old.get(*id).zip(self.doc.get(*id)).is_some_and(|(a,b)|a.kind==b.kind));
        self.reconcile();
        old
    }
    pub fn reconcile(&mut self){
        self.doc.prune_surfaces();
        self.hidden.retain(|i|self.doc.get(*i).is_some());
        if self.zoom.is_some_and(|i|self.doc.get(i).is_none()){self.zoom=None;}
        for p in &self.doc.panels{
            self.next=self.next.max(p.id+1);
            self.live.entry(p.id).or_default();
        }
        self.live.retain(|i,_|self.doc.get(*i).is_some());
        for (z,tab) in self.tabs.iter_mut().enumerate(){
            if self.doc.get(*tab).is_none_or(|p|p.zone!=z||self.hidden.contains(&p.id)){
                *tab=self.doc.panels.iter().find(|p|p.zone==z&&!self.hidden.contains(&p.id)).map_or(0,|p|p.id);
            }
        }
        if self.doc.get(self.focus).is_none()||self.hidden.contains(&self.focus){
            self.focus=self.main();
            if let Some(selected)=self.doc.canvas.as_ref().and_then(|c|c.selected_tab(self.focus)){
                if !self.hidden.contains(&selected){self.focus=selected;}
            }
        }
        self.select(self.focus);
    }
    pub fn remember(&mut self,old:Document){
        if self.doc==old{return;}
        if self.past.len()>=64{self.past.remove(0);}
        self.past.push(old);self.future.clear();self.reconcile();
    }
    pub fn add(&mut self,k:usize,zone:usize)->Id{
        if self.next>999999{
            self.next=(1..=999999).find(|&id|self.doc.get(id).is_none()).unwrap();
        }
        while self.doc.get(self.next).is_some(){self.next+=1;}
        let id=self.next;self.next+=1;
        let name=(1..).map(|n|if n==1{TITLES[k].into()}else{format!("{} {n}",TITLES[k])})
            .find(|name|self.doc.panels.iter().all(|p|p.name!=*name)).unwrap();
        self.doc.panels.push(Panel{id,name,kind:k,zone,source:None,pinned:true,text:String::new(),level:30});
        self.select(id);
        id
    }
    pub fn insert(&mut self,a:W,z:usize){
        if self.doc.canvas.is_some(){
            self.insert_canvas(a,z);
            self.overlay=Overlay::None;
            return
        }
        if matches!(a,W::Move(_)){self.doc.layout=0;self.zoom=None;}
        match a{
            W::Add(k) if self.doc.panels.len()<LIMIT=>{self.add(k,z);}
            W::Move(i)=>{if let Some(p)=self.doc.panel(i){p.zone=z;}self.select(i);}
            _=>{}
        }
        self.overlay=Overlay::None;
    }
    pub fn inferred(&self,k:usize)->usize{
        if self.doc.panels.is_empty(){return 0;}
        let preferred=[0,0,2,1,3,2,0,0,2,0,0,1,0,0,1,2,0,3,2,0,0][k];
        [preferred,2,1,3,0].into_iter().find(|z|self.tabs[*z]==0).unwrap_or(preferred)
    }
    pub fn zone(&self,point:(f64,f64))->Option<usize>{
        let b=self.viewport.get();
        let x=(point.0-b.x)/b.width;
        let y=(point.1-b.y)/b.height;
        if !(0.0..=1.0).contains(&x)||!(0.0..=1.0).contains(&y){None}
        else{Some(if y>0.72{3}else if x<0.24{1}else if x>0.76{2}else{0})}
    }
    pub fn filter(&self,id:Id)->u32{
        let mut p=self.doc.get(id);
        while let Some(node)=p{
            if node.kind==3{return self.slider.filter(|(i,_)|*i==node.id).map_or(node.level,|(_,n)|n);}
            p=node.source.and_then(|s|self.doc.get(s));
        }
        0
    }
    pub fn selected(&self,id:Id,jobs:&[Job])->Option<usize>{
        let mut p=self.doc.get(id);
        let mut row=None;
        while let Some(node)=p{
            if let Some(i)=self.live.get(&node.id).and_then(|s|s.row){row=Some(i);}
            p=node.source.and_then(|s|self.doc.get(s));
        }
        row.filter(|&i|jobs.get(i).is_some_and(|j|self.accepts(id,j)))
    }
    pub fn measure(&self,a:W,r:Rect,point:(f64,f64))->u32{
        if matches!(a,W::Slide(_)){return (100.*(point.0-r.x)/r.width).round().clamp(0.,100.) as u32;}
        let v=self.viewport.get();
        let frac=match a{
            W::Ratio(1)=>(point.0-v.x)/v.width,
            W::Ratio(2)=>(v.right()-point.0)/v.width,
            _=>(v.bottom()-point.1)/v.height,
        };
        (100.*frac).round().clamp(17.,38.) as u32
    }
    pub fn state(&self,jobs:&[Job])->Value{
        let nodes:Vec<_>=self.doc.panels.iter().map(|p|{
            let row=self.selected(p.id,jobs);
            let floor=self.filter(p.id);
            let rows=self.indices(p.id,jobs);
            let live=&self.live[&p.id];
            if p.kind>=8{return json!({"id":p.id,"kind":KINDS[p.kind],"zone":ZONES[p.zone],"from":p.source,
                "plane":PLANES[self.policy(p.id)],"route":self.route(p.id),"messages":live.messages.len(),
                "level":self.parameter(p.id).1,"sheet":live.sheet,"enabled":live.enabled,"inspected":live.inspect,"stages":live.stage,"nodes":live.nodes});}
            json!({"id":p.id,"kind":KINDS[p.kind],"zone":ZONES[p.zone],"from":p.source,
                "plane":PLANES[self.policy(p.id)],"bounds":self.selection(p.id),
                "order":rows.iter().map(|&i|&jobs[i].id).collect::<Vec<_>>(),
                "mb":rows.iter().map(|&i|jobs[i].mb).sum::<u32>(),"seconds":rows.iter().map(|&i|jobs[i].seconds).sum::<u32>(),
                "selected":row.map(|i|&jobs[i].id),"minSeconds":floor,
                "count":rows.len(),
                "value":if p.kind==6 {self.live.get(&p.id).map(|v|v.pocket.calculator.expression())}else{None}})
        }).collect();
        json!({"style":self.doc.style_json(),"hidden":self.hidden,"collapsed":self.folded_zones,
            "compact":self.phone.get(),"sheetExpanded":self.expanded,"sizes":self.doc.sizes,"name":self.doc.name,"editing":self.edit,"standalone":self.standalone,
            "layout":if self.doc.canvas.is_some(){"canvas"}else{LAYOUTS[self.doc.layout]},"plane":PLANES[self.doc.plane],"owner":self.owner(),
            "zoom":self.zoom,"folded":self.folded,"focus":self.focus,"panels":nodes,"overlay":format!("{:?}",self.overlay),"active":self.active})
    }
    pub fn finish_text(&mut self,commit:bool){
        let Some((a,text))=self.typing.take() else{return;};
        if !commit{return;}
        let old=self.doc.clone();
        match a{
            W::Name if !text.trim().is_empty()=>self.doc.name=text.trim().to_owned(),
            W::Rename if !text.trim().is_empty()=>if let Some(p)=self.doc.panel(self.focus){p.name=text.trim().to_owned();},
            W::Compose(i)=>if let Some(live)=self.live.get_mut(&i){live.draft=text;},
            W::Write(i)=>if let Some(p)=self.doc.panel(i){p.text=text;},
            _=>{}
        }
        self.remember(old);
    }
    pub fn apply(&mut self,a:W,jobs:&[Job]){
        let a=match a{
            W::ToolAction(i,k)=>if let Some((cmd,_))=self.bar_item(i,k){cmd}else{return},
            other=>other
        };
        self.finish_text(true);
        self.notice.clear();
        if matches!(a,W::Layout(_))&&self.doc.panels.len()>LIMIT{
            self.notice="Для этого макета оставь не больше восьми панелей".into();
            return
        }
        let old=self.doc.clone();
        if matches!(a,W::Case(_)|W::Trial|W::New|W::Example|W::Restore|W::Undo|W::Redo|W::Pattern(_)|W::ResetTrial|W::Layout(_)){
            self.canvas=Default::default();
            self.hidden.clear();self.folded_zones=[false;4];self.expanded=false;self.zoom=None;self.folded=false;self.pull=None;
        }
        let was=self.overlay;let page=self.overlay_page;
        self.overlay=Overlay::None;self.overlay_page=0;
        match a{
            W::Sheet(i)=>{self.select(i);self.overlay=Overlay::Sheet(i);}
            W::MaximizePane=>{self.zoom=if self.zoom.is_some(){None}else{Some(self.focus)};}
            W::SwitchChat(i)=>{self.select(i);let l=self.live.get_mut(&i).unwrap();l.sheet=1-l.sheet;}
            W::Transfer(i)=>{self.select(i);let l=self.live.get_mut(&i).unwrap();l.enabled=!l.enabled;}
            W::Metric(i,v)=>{self.select(i);self.live.get_mut(&i).unwrap().sheet=v;}
            W::Family(i)=>{self.family=i;self.overlay=Overlay::Atlas;}
            W::Shelf=>self.shelf=!self.shelf,
            W::Mismatch(id)=>self.pick_entry(id,1),
            W::Entry(id,j)|W::Object(id,j)=>self.pick_entry(id,j),
            W::Scrub(_)=>{},
            W::Breakdown=>self.overlay=Overlay::Breakdown,
            W::Atlas=>self.overlay=Overlay::Atlas,
            W::Case(i)=>self.import_case(i),
            W::Chrome=>self.overlay=Overlay::Chrome,
            W::Tool(i)=>{self.tool=i;self.overlay=Overlay::Chrome;}
            W::Slot(i)=>{self.set_slot(i,self.tool);self.overlay=Overlay::Chrome;}
            W::ResetChrome=>{self.doc.chrome=Some([0;20]);self.doc.style[0]=3;self.overlay=Overlay::Chrome;}
            W::Seam(z)=>{
                self.doc.seams[z-1]=Some(!self.doc.line(z));self.overlay=Overlay::Chrome;
            }
            W::Gallery=>self.overlay=Overlay::Gallery,
            W::Style=>self.overlay=Overlay::Style,
            W::LayoutStyle|W::Fitting(..)=>{
                if let (W::Fitting(k,v),Some(c))=(a,self.doc.canvas.as_mut()){c.style_set(k,v);}
                self.overlay=Overlay::Style;self.overlay_page=1;
            }
            W::StyleSet(k,v)=>{if k==3{self.doc.seams=[None;3];}self.doc.style[k]=v;self.overlay=Overlay::Style;}
            W::Pattern(k)=>self.pattern(k),
            W::Hide(id)=>if self.visible().count()>1{
                self.hidden.insert(id);self.zoom=None;self.reconcile();
            },
            W::RestoreZone(z)=>self.folded_zones[z]=false,
            W::Side(z)=>{
                self.folded_zones[z]=!self.folded_zones[z];
                if self.folded_zones[z]&&self.doc.get(self.focus).is_some_and(|p|p.zone==z){
                    if let Some(i)=self.doc.panels.iter().find(|p|p.zone!=z&&!self.hidden.contains(&p.id)).map(|p|p.id){self.select(i);}
                }
            }
            W::Pull|W::ReturnMain=>{
                let main=self.main();
                let next=if a==W::Pull&&main==self.focus{self.visible().nth(1).map_or(main,|p|p.id)}else{main};
                self.select(next);
            }
            W::Room(i,n)|W::Period(i,n)|W::Node(i,n)=>{
                self.select(i);
                let live=self.live.get_mut(&i).unwrap();live.route=n;live.inspect=None;
                if matches!(a,W::Room(..))&&self.phone.get(){
                    if let Some(id)=self.doc.panels.iter().find(|p|p.source==Some(i)&&p.kind==8).map(|p|p.id){self.select(id);}
                }
            }
            W::Inspect(i,n)=>{self.select(i);self.live.get_mut(&i).unwrap().inspect=Some(n);}
            W::Power(i)=>{self.select(i);let l=self.live.get_mut(&i).unwrap();l.enabled=!l.enabled;}
            W::MapTab(i,n)=>{self.select(i);self.live.get_mut(&i).unwrap().sheet=n;}
            W::Compose(i)=>{self.select(i);self.typing=Some((a,self.live[&i].draft.clone()));}
            W::Primary(i)=>{
                self.select(i);
                match self.doc.get(i).map(|p|p.kind){
                    Some(8)=>self.send(i),
                    Some(9)=>{let l=self.live.get_mut(&i).unwrap();l.route=(l.route+1)%3;l.inspect=None;}
                    Some(10|12)=>{let l=self.live.get_mut(&i).unwrap();l.enabled=!l.enabled;}
                    _=>{}
                }
            }
            W::Post(i)=>{self.select(i);self.send(i);}
            W::Lab=>self.overlay=Overlay::Lab,
            W::Layouts=>self.overlay=Overlay::Layouts,
            W::Planes=>self.overlay=Overlay::Planes,
            W::Layout(k)=>{self.doc.canvas=None;self.doc.layout=k;self.folded=false;self.zoom=None;}
            W::Canvas=>self.enable_canvas(),
            W::Rail(path)=>if let Some(c)=&mut self.doc.canvas{c.toggle(path);},
            W::Band(i)=>if let Some(c)=&mut self.doc.canvas{c.bars[i].collapsed=!c.bars[i].collapsed;},
            W::Pen=>self.canvas.pen=!self.canvas.pen,
            W::Erase=>if let Some(c)=&mut self.doc.canvas{c.ink.clear();},
            W::Plane(k)=>self.doc.plane=k,
            W::Override(k)=>if k==6{self.doc.overrides.remove(&self.focus);}else{self.doc.overrides.insert(self.focus,k);},
            W::Fold=>{self.folded=!self.folded;if self.folded{self.select(self.doc.panels[0].id);}}
            W::Fit(i)=>{self.zoom=if self.zoom==Some(i){None}else{Some(i)};self.select(i);}
            W::Trial=>self.load_trial(),
            W::ResetTrial=>{
                self.live.clear();self.zoom=None;self.folded=false;
                self.focus=self.doc.panels.first().map_or(0,|p|p.id);self.tabs=[0;4];self.reconcile();
            }
            W::Sample(i)|W::Clear(i)=>self.set_selection(i,(a==W::Sample(i)).then_some(SAMPLE)),
            W::Brush(i)=>self.select(i),
            W::Sort(i)=>{self.select(i);let state=self.live.get_mut(&i).unwrap();state.desc=!state.desc;state.scroll=0;}
            W::Open(i)=>{self.select(i);self.overlay=Overlay::Detail(i);}
            W::Source=>if let Overlay::Detail(i)=was{self.overlay=Overlay::Source(i);},
            W::Back=>if let Overlay::Source(i)=was{self.overlay=Overlay::Detail(i);},
            W::Find(i)=>if let Some(q)=self.doc.panels.iter().find(|p|p.source==Some(i)&&p.kind==0){self.select(q.id);},
            W::Project=>self.overlay=Overlay::Project,
            W::Devices=>self.overlay=Overlay::Devices,
            W::Layers=>self.overlay=Overlay::Layers,
            W::Menu=>self.overlay=Overlay::Menu,
            W::Library=>{if self.compact.get(){self.overlay=Overlay::Palette;}else{self.palette=!self.palette;}}
            W::Run=>{self.edit=!self.edit;}
            W::New|W::Example=>{
                self.welcome=false;
                self.doc=Document::default();self.zoom=None;self.folded=false;self.focus=0;self.edit=true;self.palette=true;
                if a==W::New{self.enable_canvas();}
                if a==W::Example{
                    self.doc.name="Очередь заданий".into();
                    let t=self.add(0,0);
                    let f=self.add(3,1);
                    let r=self.add(2,2);
                    let b=self.add(1,3);
                    self.doc.panel(t).unwrap().source=Some(f);
                    self.doc.panel(r).unwrap().source=Some(t);
                    self.doc.panel(b).unwrap().source=Some(t);
                    self.select(t);
                }
            }
            W::Undo|W::Redo=>{
                let (src,dst)=if a==W::Undo{(&mut self.past,&mut self.future)}else{(&mut self.future,&mut self.past)};
                if let Some(doc)=src.pop(){dst.push(old);self.swap_document(doc);}
                return;
            }
            W::Store=>{self.saved=Some(self.doc.clone());self.notice="Сохранено в сеансе".into();}
            W::Restore=>if let Some(doc)=self.saved.clone(){self.doc=doc;self.live.clear();self.reconcile();},
            W::Add(k)=>{self.insert(a,self.inferred(k));}
            W::Activate(i)|W::Focus(i)|W::Jump(i)|W::Move(i)|W::Dock(i)=>self.select(i),
            W::Place(z)=>self.insert(W::Move(self.focus),z),
            W::Remove=>{self.doc.overrides.remove(&self.focus);self.doc.panels.retain(|p|p.id!=self.focus);
                if let Some(c)=&mut self.doc.canvas{c.forget(self.focus);}
                for p in &mut self.doc.panels{if p.source==Some(self.focus){p.source=None;}}}
            W::Wire=>self.overlay=Overlay::Wire,
            W::Connect(i)=>if self.doc.linkable(self.focus,i){
                let source=self.focus;
                self.doc.panel(i).unwrap().source=Some(source);
                self.live.get_mut(&i).unwrap().row=None;
                self.notice=format!("{} → {}",self.doc.get(source).unwrap().name,self.doc.get(i).unwrap().name);
            }
            W::Disconnect=>if let Some(p)=self.doc.panel(self.focus){p.source=None;},
            W::ShowMenu=>{self.doc.menu=!self.doc.menu;self.overlay=Overlay::Project;}
            W::ShowDock=>{self.doc.dock=!self.doc.dock;self.overlay=Overlay::Project;}
            W::Pin=>if let Some(p)=self.doc.panel(self.focus){p.pinned=!p.pinned;},
            W::Number(i,up)=>if let Some(p)=self.doc.panel(i){p.level=if up{(p.level+5).min(100)}else{p.level.saturating_sub(5)};},
            W::Choose(i,j)=>{
                self.select(i);
                let mut target=i;
                while let Some(src)=self.doc.get(target).and_then(|p|p.source){
                    if matches!(self.doc.get(src).unwrap().kind,3|7){break;}
                    target=src;
                }
                self.live.get_mut(&target).unwrap().row=Some(j);
            }
            W::Page(0,more)=>{self.overlay=was;self.overlay_page=if more{page+1}else{page.saturating_sub(1)};}
            W::Page(i,more)=>{
                let n=self.indices(i,jobs).len();
                if let Some(s)=self.live.get_mut(&i){
                    let last=if s.scroll_max.get()>0{s.scroll_max.get()}else{n.saturating_sub(1)};
                    s.scroll=if more{(s.scroll+1).min(last)}else{s.scroll.min(last).saturating_sub(1)};
                }
            }
            W::Name|W::Rename=>self.typing=Some((a,String::new())),
            W::Write(i)=>{self.select(i);self.typing=Some((a,self.doc.get(i).unwrap().text.clone()));}
            W::Key(i,k)=>{self.select(i);if let Some(p)=self.live.get_mut(&i){p.pocket.activate(k);}}
            _=>{}
        }
        if let Overlay::Sheet(i)=was{
            if self.overlay==Overlay::None&&!matches!(a,W::Close|W::Fit(_)|W::Find(_)|W::Room(..)){
                self.overlay=Overlay::Sheet(i);
            }
        }
        self.remember(old);
    }
}


impl Workshop{
    // Common bars follow explicit activation. A hover never changes the recipient.
    pub fn policy(&self,id:Id)->usize{
        if let Some(&v)=self.doc.overrides.get(&id){return v;}
        match self.doc.plane{
            1=>if self.doc.panels.first().is_some_and(|p|p.id==id){1}else{0},
            5=>if self.doc.get(id).is_some_and(|q|matches!(q.kind,0|1)){3}else{2},
            other=>other,
        }
    }
    pub fn owner(&self)->Option<Id>{
        if self.doc.canvas.is_some(){return self.bar_owner(0).or_else(||self.bar_owner(1))}
        if self.focus==0{return None;}
        if matches!(self.policy(self.focus),2|4|6){return Some(self.focus);}
        let id=self.visible().next()?.id;
        (self.policy(id)==1).then_some(id)
    }
    pub fn visible(&self)->impl Iterator<Item=&Panel>{
        self.doc.panels.iter().filter(|p|!self.hidden.contains(&p.id))
    }
    pub fn main(&self)->Id{self.visible().next().map_or(0,|p|p.id)}
    // A plot can run by itself or share the coefficient of a formula panel.
    pub fn parameter(&self,id:Id)->(Id,u32){
        let Some(p)=self.doc.get(id)else{return (id,0)};
        let source=if p.kind==20{p.source.and_then(|i|self.doc.get(i)).unwrap_or(p)}else{p};
        (source.id,self.slider.filter(|(i,_)|*i==source.id).map_or(source.level,|(_,n)|n))
    }
    pub fn route(&self,i:Id)->usize{
        if self.doc.get(i).is_some_and(|p|p.kind>=13){
            return self.live.get(&self.entry_owner(i)).map_or(0,|l|l.route);
        }
        let source=self.doc.get(i).filter(|p|p.kind==8).and_then(|p|p.source).unwrap_or(i);
        self.live.get(&source).map_or(0,|v|v.route)
    }
    pub fn send(&mut self,i:Id){
        let route=self.route(i);
        if let Some(l)=self.live.get_mut(&i){
            let t=std::mem::take(&mut l.draft);
            if !t.trim().is_empty(){
                if l.messages.len()>=64{l.messages.remove(0);}
                l.messages.push((route,t.trim().into()));
            }
        }
    }
    fn load_trial(&mut self){
            self.doc=Document::default();self.doc.name="Задача S06".into();self.doc.plane=2;
            self.edit=false;self.palette=false;self.zoom=None;self.folded=false;
            let chart=self.add(7,0);let table=self.add(0,2);let record=self.add(2,2);let total=self.add(4,2);
            for (id,source) in [(table,chart),(record,table),(total,chart)]{self.doc.panel(id).unwrap().source=Some(source);}
            self.select(table);self.select(chart);
    }
    fn pattern(&mut self,k:usize){
        if k==7{
            self.doc=Document::default();self.doc.name="Поток".into();self.doc.dock=false;
            self.doc.style=[3,0,1,0,2];self.doc.sizes=[24,31,32];
            let main=self.add(12,0);self.add(8,2);self.select(main);
        }else if k>=3{
            if self.doc.panels.is_empty(){self.load_trial();}
            self.doc.overrides.clear();
            self.doc.layout=[0,0,5,5][k-3];
            self.doc.plane=[1,2,6,3][k-3];
            self.doc.style=[[0,0,0,1,1],[1,1,1,1,2],[2,0,1,1,2],[1,0,0,0,1]][k-3];
            self.doc.dock=false;
        }else{
            self.doc=Document::default();
            self.doc.dock=false;
            self.doc.name=LABELS[k].into();
            self.doc.style=[[2,0,1,1,2],[1,1,1,1,1],[2,0,1,1,2]][k];
            self.doc.sizes=[27,26,32];
            let main=match k{
                0=>{
                    let talk=self.add(8,0);
                    let rooms=self.add(11,1);
                    self.doc.panel(talk).unwrap().source=Some(rooms);
                    let note=self.add(5,2);
                    let p=self.doc.panel(note).unwrap();
                    p.name="План встречи".into();p.text="План встречи\n\n1. Черновики\n2. Отбор кадров\n3. Обсуждение".into();
                    talk
                }
                1=>{
                    self.doc.layout=6;self.doc.plane=6;
                    let a=self.add(9,0);let b=self.add(9,2);
                    self.doc.panel(a).unwrap().name="NORD".into();self.doc.panel(b).unwrap().name="WAVE".into();
                    self.add(8,2);self.select(b);a
                }
                _=>self.add(10,0),
            };
            self.select(main);
        }
        self.palette=false;self.edit=false;self.reconcile();
    }
    pub fn selection(&self,id:Id)->Option<Bounds>{
        let mut next=Some(id);
        while let Some(i)=next{
            let p=self.doc.get(i)?;
            if p.kind==7{return self.live.get(&i)?.bounds;}
            next=p.source;
        }
        None
    }
    pub fn accepts(&self,id:Id,j:&Job)->bool{
        j.seconds>=self.filter(id)&&self.selection(id).is_none_or(|b|Boring::inside(j,b))
    }
    pub fn indices(&self,id:Id,jobs:&[Job])->Vec<usize>{
        let mut order:Vec<_>=(0..jobs.len()).filter(|&i|self.accepts(id,&jobs[i])).collect();
        if self.live.get(&id).is_some_and(|v|v.desc){
            order.sort_by_key(|&i|(std::cmp::Reverse(jobs[i].seconds),&jobs[i].id));
        }
        order
    }
    pub fn set_selection(&mut self,id:Id,bounds:Option<Bounds>){
        self.select(id);
        self.live.get_mut(&id).unwrap().bounds=bounds;
        for node in &self.doc.panels{
            let mut next=node.source;
            while let Some(i)=next{
                if i==id{
                    let v=self.live.get_mut(&node.id).unwrap();v.row=None;v.scroll=0;
                    break;
                }
                next=self.doc.get(i).and_then(|p|p.source);
            }
        }
        self.brush=None;
    }
}
