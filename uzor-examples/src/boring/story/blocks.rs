//! Ordered ADE message content. IDs are local to the document, never array indices.
//! Recipes carry declarations. A chat archive also records a portable reading position.
use super::*;
use std::collections::{BTreeMap,BTreeSet};
use base64::{Engine,engine::general_purpose::STANDARD};
#[cfg(not(target_arch="wasm32"))]
mod native;
mod media;
mod application;
mod intake;
mod archive;
pub(in crate::boring) use media::available;
#[cfg(target_arch="wasm32")]
use wasm_bindgen::prelude::*;

#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Block {
    pub id:u16,
    #[serde(default,skip_serializing_if="Flow::full")]
    pub flow:Flow,
    pub content:Content,
}
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub(crate) enum Flow { #[default] Full, Left, Right }
impl Flow {fn full(&self)->bool{*self==Self::Full}}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Message { format:String,heading:String,blocks:Vec<Block>,auto_side:Option<bool>,#[serde(default)] panels:Vec<LibraryPanel>,
    #[serde(default)] surfaces:Vec<super::panels::Entry> }
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LibraryPanel { id:Id,name:String,kind:String,#[serde(default)] from:Option<Id> }
pub(in crate::boring) fn open(work:&mut Workshop,source:Value)->Result<(),String>{
    let Message{format,heading,blocks,auto_side,panels,surfaces}=serde_json::from_value(source).map_err(|e|e.to_string())?;
    if format!="uzor.bs.ade/1"||blocks.is_empty()||heading.chars().any(char::is_control){
        return Err("invalid ADE message".into())
    }
    super::sample(work,"thread-ade");
    work.welcome=false;
    work.doc.name=heading.chars().take(28).collect();
    let t=work.doc.canvas.as_mut().unwrap().thread.as_mut().unwrap();
    t.heading=heading;t.blocks=blocks;
    t.auto_side=auto_side.unwrap_or(true);
    let chat=t.chat;
    for LibraryPanel{id,name,kind,from} in panels{
        if work.doc.panels.len()>=canvas::LIMIT||work.doc.get(id).is_some(){return Err("duplicate or excess panel".into())}
        let kind=workshop::KINDS.iter().position(|k|*k==kind).ok_or("unknown panel kind")?;
        work.doc.panels.push(Panel{id,name,kind,source:from,zone:0,pinned:false,text:String::new(),level:30});
        let c=work.doc.canvas.as_mut().unwrap();
        c.dock(id,Some(chat),canvas::Edge::Tab)?;
        c.activate(chat);
    }
    work.doc.surfaces=surfaces;
    work.doc=Document::parse(&work.doc.json())?;
    work.reconcile();
    Ok(())
}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(tag="kind",rename_all="snake_case",deny_unknown_fields)]
pub(crate) enum Content {
    Text { body:String },
    Panel { title:String,panel:Id,height:u16 },
    Trace { title:String,subtitle:String,lanes:Vec<String>,spans:Vec<data::Span>,
        #[serde(default,skip_serializing_if="Option::is_none")] study:Option<layout::Style> },
    Series { title:String,unit:String,display:data::Display,rows:Vec<String>,columns:Vec<data::Series> },
    Plot { title:String, unit:String, values:Vec<i32>, x:Vec<String>, initial:usize },
    Image { title:String, src:String },
    Video { title:String, src:String },
    Audio { title:String, src:String, #[serde(default)] peaks:Vec<u8> },
    App { title:String, app:String },
    Web { title:String, height:u16, #[serde(default)] html:String, #[serde(default)] url:String,
        #[serde(default)] scripts:bool, fallback:String },
}
impl Content {
    pub(in crate::boring) fn builtin_guide(&self)->bool{
        matches!(self,Self::Web{html,scripts:true,url,..} if url.is_empty()&&
            html.replace("\r\n","\n")==include_str!("guide.html").replace("\r\n","\n"))
    }
    pub fn title(&self)->&str {
        match self {
            Self::Text{..}=>"Текст",
            Self::Trace{title,..}|Self::Series{title,..}=>title,
            Self::Panel{title,..}|Self::Plot{title,..}|Self::Image{title,..}|Self::Video{title,..}|
            Self::Audio{title,..}|Self::App{title,..}|Self::Web{title,..}=>title,
        }
    }
    pub fn kind(&self)->&'static str {
        match self {
            Self::Panel{..}=>"panel",Self::Text{..}=>"text",Self::Plot{..}=>"plot",Self::Image{..}=>"image",
            Self::Video{..}=>"video",Self::Web{..}=>"web",
            Self::Audio{..}=>"audio",Self::App{..}=>"app",
            Self::Trace{..}=>"trace",Self::Series{..}=>"series",
        }
    }
}

pub(super) fn sample()->Vec<Block>{
    use Content::*;
    vec![
        Block{id:1,flow:Flow::Full,content:Text{body:"От леса до озера **12 километров**. Почти весь набор высоты приходится на первую половину пути.".into()}},
        Block{id:2,flow:Flow::Full,content:Plot{title:"Профиль высоты".into(),unit:"м".into(),
            values:vec![620,684,700,795,838,956,1002,974,1090,1280,1450,1510,1660,1784,1725,1580,1490,1360,1325,1190,1095,1080,1015,980,990],
            x:(0..=24).map(|i|if i%2==0{format!("{} км",i/2)}else{format!("{},5 км",i/2)}).collect(),initial:13}},
        Block{id:3,flow:Flow::Full,content:Text{body:"**На перевале**".into()}},
        Block{id:4,flow:Flow::Left,content:Image{title:"Вид на озеро".into(),src:"uzor:ridge".into()}},
        Block{id:8,flow:Flow::Full,content:Text{body:"За последним поворотом тропа выходит на седловину. Слева остаётся вершина, а внизу впервые видно озеро.\n\nЗдесь удобно сделать привал. До воды ещё **пять с половиной километров**, но дальше тропа идёт под уклон.".into()}},
        Block{id:5,flow:Flow::Right,content:Web{title:"Путеводитель".into(),height:136,html:include_str!("guide.html").into(),
            url:String::new(),scripts:true,fallback:"Северная тропа · 12 км. До перевала 6,5 км. На спуске до озера остаётся 5,5 км.".into()}},
        Block{id:9,flow:Flow::Full,content:Text{body:"**Когда будем у воды?**\nЕсли выйти на рассвете, можно успеть к озеру до десяти. Время зависит от темпа и остановки на перевале.\n\nСмени скорость в путеводителе. Открой его рядом с текстом, чтобы посмотреть время на каждой точке пути.".into()}},
        Block{id:6,flow:Flow::Left,content:Video{title:"Смена света на перевале".into(),src:"uzor:ridge".into()}},
        Block{id:7,flow:Flow::Full,content:Text{body:"**Последний спуск**\nНа последнем отрезке перепад высот меньше 40 м. Здесь хорошо видно, как тропа огибает берег.".into()}},
    ]
}
pub(super) struct Bitmap { pub w:u32,pub h:u32,pub pixels:Vec<u8> }
fn decode(src:&str)->Option<Bitmap>{
    let bytes=STANDARD.decode(src.strip_prefix("data:image/png;base64,")?).ok()?;
    let mut decoder=png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_limits(png::Limits{bytes:16*1024*1024});
    decoder.set_transformations(png::Transformations::EXPAND|png::Transformations::STRIP_16);
    let mut reader=decoder.read_info().ok()?;
    let (w,h)=reader.info().size();
    if w==0||h==0||w>4096||h>4096||w.checked_mul(h)?>4_000_000{return None}
    let mut buf=vec![0;reader.output_buffer_size()];
    let info=reader.next_frame(&mut buf).ok()?;
    let pixels=match info.color_type{
        png::ColorType::Rgba=>buf,
        png::ColorType::Rgb=>buf.chunks_exact(3).flat_map(|p|[p[0],p[1],p[2],255]).collect(),
        png::ColorType::Grayscale=>buf.iter().flat_map(|v|[*v,*v,*v,255]).collect(),
        png::ColorType::GrayscaleAlpha=>buf.chunks_exact(2).flat_map(|p|[p[0],p[0],p[0],p[1]]).collect(),
        _=>return None,
    };
    (pixels.len()==(w*h*4) as usize).then_some(Bitmap{w,h,pixels})
}
pub(super) fn validate(items:&[Block])->Result<(),String>{
    if items.iter().filter(|b|layout::style(b).is_some()).count()>1{return Err("only one panel study per thread".into())}
    let mut ids=BTreeSet::new();
    if !(1..=48).contains(&items.len()){return Err("expected 1..48 blocks".into())}
    let plain=|s:&str,n:usize|!s.trim().is_empty()&&s.len()<=n&&!s.chars().any(|c|c.is_control()&&c!='\n');
    let mut bytes=0;
    for b in items{
        use Content::*;
        if b.id==0||!ids.insert(b.id)||!plain(b.content.title(),150){return Err("invalid or duplicate block ID or title".into())}
        let ok=match &b.content{
            Text{body}=>plain(body,4096),
            Trace{..}|Series{..}=>data::valid(&b.content),
            Panel{height,..}=>(100..=768).contains(height),
            Plot{unit,x,values,initial,..}=>plain(unit,32)&&(2..=256).contains(&x.len())&&x.len()==values.len()
                &&*initial<x.len()&&x.iter().all(|v|plain(v,48)),
            Image{src,..}=>matches!(src.as_str(),"uzor:ridge"|"local")||decode(src).is_some_and(|im|{bytes+=im.pixels.len();bytes<=32*1024*1024}),
            Audio{src,peaks,..}=>peaks.len()<=512&&(src=="local"||
                ["data:audio/ogg;base64,","data:audio/wav;base64,","data:audio/mpeg;base64,","data:audio/webm;base64,"]
                    .iter().any(|prefix|src.strip_prefix(prefix).is_some_and(|v|!v.is_empty()&&STANDARD.decode(v).is_ok()))),
            App{app,..}=>application::known(app),
            Video{src,..}=>matches!(src.as_str(),"uzor:ridge"|"local")||
                ["data:video/mp4;base64,","data:video/webm;base64,"].iter().any(|prefix|
                    src.strip_prefix(prefix).is_some_and(|v|!v.is_empty()&&STANDARD.decode(v).is_ok())),
            Web{height,html,url,scripts,fallback,..}=>{
                let remote=intake::address(url).is_some_and(|normalized|normalized==*url);
                (72..=720).contains(height)&&plain(fallback,1000)&&
                    (url.is_empty()&&!html.trim().is_empty()&&html.len()<=96000||
                     html.is_empty()&&remote&&!*scripts)
            }
        };
        if !ok{return Err(format!("invalid {} block {}",b.content.kind(),b.id))}
    }
    Ok(())
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Op { SaveChat, OpenChat, Recent, Scrub,Expand,Back,Zoom,Close,Shield,Start,Guest,Element(usize),Play,Jump,Pick,Panel,Attach,
    HistoryBack,HistoryNext,Reload,AppOpen,StepBack,StepNext,Mark,ClearMark,
    Body,Companion,Pin,ResetView,Numbers,RowScale,Previous,Peak,Next,FocusRange,Candle(usize),
    Lift,Shift,Detail,Trace,FloatBody,Pace,PaceDetail,Rest,Point(usize) }
impl Op{
    pub fn key(self)->&'static str{
        match self{Self::SaveChat=>"save-chat",Self::OpenChat=>"open-chat",Self::Recent=>"recent",Self::Pace=>"pace",Self::PaceDetail=>"detail-pace",Self::Rest=>"rest",Self::Point(_)=>"point",
            Self::HistoryBack=>"history-back",Self::HistoryNext=>"history-forward",Self::Reload=>"reload",
            Self::AppOpen=>"app-open",Self::StepBack=>"step-back",Self::StepNext=>"step-next",Self::Mark=>"mark",Self::ClearMark=>"clear-mark",
            Self::Body=>"body-inline",Self::Companion=>"body-detail",Self::Candle(_)=>"candle",
            Self::Pin=>"full/pin",Self::ResetView=>"full/reset",Self::Numbers=>"full/numbers",
            Self::RowScale=>"full/scale",Self::Previous=>"full/previous",Self::Peak=>"full/peak",
            Self::Next=>"full/next",Self::FocusRange=>"full/focus",
            Self::Lift=>"lift",Self::Shift=>"shift",Self::Detail=>"detail",Self::Trace=>"trace",Self::FloatBody=>"body",
            Self::Attach=>"attach",Self::Scrub=>"scrub",Self::Expand=>"expand",Self::Back=>"back",Self::Zoom=>"zoom",
            Self::Close=>"close",Self::Shield=>"shield",Self::Start=>"start",Self::Guest=>"guest",Self::Element(_)=>"element",
            Self::Play=>"play",Self::Jump=>"jump",Self::Pick=>"pick",Self::Panel=>"panel"}
    }
    pub fn label(self)->&'static str{
        match self{Self::SaveChat=>"Сохранить чат с вложениями",Self::OpenChat=>"Открыть чат",Self::Recent=>"Открыть сохранённый чат",Self::Element(_)=>"Элемент страницы",Self::Pace|Self::PaceDetail=>"Сменить скорость",Self::Rest=>"Остановка на перевале",Self::Point(_)=>"Выбрать точку",
            Self::HistoryBack=>"Назад",Self::HistoryNext=>"Вперёд",Self::Reload=>"Обновить",
            Self::AppOpen=>"Открыть приложение",Self::StepBack=>"Предыдущий кадр",Self::StepNext=>"Следующий кадр",
            Self::Mark=>"Выделить фрагмент",Self::ClearMark=>"Снять выделение",
            Self::Body|Self::Companion|Self::Lift=>"Перетащить или открыть двойным щелчком",
            Self::Pin=>"Закрепить или убрать боковой вид",Self::ResetView=>"Сбросить вид",
            Self::Numbers=>"Показать или скрыть числа",Self::RowScale=>"Изменить шкалу по строкам",
            Self::Previous=>"Предыдущая точка",Self::Next=>"Следующая точка",Self::Peak=>"Максимум",
            Self::FocusRange=>"Интервал выбранного события",Self::Candle(_)=>"Выбрать свечу",
            Self::Shift=>"Перенести вид",Self::Detail=>"Второй вид",
            Self::Trace=>"Выбор точки в панели",Self::FloatBody=>"Окно виджета",
            Self::Attach=>"Добавить файл",Self::Scrub=>"Перемотка или выбор точки",Self::Expand=>"Открыть справа",Self::Back=>"Оставить в ленте",
            Self::Zoom=>"Увеличить изображение",Self::Close=>"Закрыть",Self::Shield=>"Закрыть по фону",
            Self::Start=>"Запустить встроенную страницу",Self::Guest=>"Страница",Self::Play=>"Пуск или пауза",
            Self::Jump=>"К блоку",Self::Pick=>"Загрузить файл",Self::Panel=>"Материалы"}
    }
}

#[derive(Default)]
pub(super) struct Control{
    trail:archive::Trail,
    pub layout:layout::State,
    pub data:data::State,
    pub selected:Option<usize>,pub active:bool,pub started:Option<u64>,pub offset:u64,
    pub duration:u64,pub status:String,pub guest:Value,pub intrinsic:Option<u16>,pub paired:bool,
    pub targets:Vec<media::Target>,
    application:Option<application::Instance>,
    cue:Option<application::Cue>,
    #[cfg(target_arch="wasm32")]
    instance:u64,
    #[cfg(not(target_arch="wasm32"))]
    media:native::Media,
}
impl Control{
    pub fn arrival(&self,meters:u64)->String{
        let speed=self.guest["pace"].as_u64().unwrap_or(1)+3;
        let minutes=390+(meters*60+speed*500)/(speed*1000)+if self.guest["rest"]==true&&meters>6500{20}else{0};
        format!("{:02}:{:02}",minutes/60,minutes%60)
    }
    fn itinerary(&mut self,pace:u64,rest:bool){
        self.guest=json!({"pace":pace,"rest":rest});
        self.guest["arrival"]=json!(self.arrival(12000));
    }
    pub fn time(&self,now:u64)->u64{
        let d=self.duration.max(1);
        (self.offset+self.started.map_or(0,|t|now.saturating_sub(t)))%d
    }
}
#[derive(Default)]
pub(crate) struct Runtime{
    pub(super) layout_menu:Option<u16>,
    pub(in crate::boring) full:Option<u16>,
    pub(super) summary:bool,
    pub(super) full_rect:Cell<Option<Rect>>,
    pub(super) full_track:Cell<Option<Rect>>,
    pub(super) full_scroll:f64,
    pub(super) full_max:Cell<f64>,
    pub(super) search:Option<(u16,bool)>,
    pub(super) lines:RefCell<BTreeMap<u16,Vec<Value>>>,
    pub side:Option<u16>,pub(super) lightbox:Option<u16>,pub(super) drawer:bool,
    pub spot:Place,pub lifting:Option<u16>,
    pub(super) cancelled_lift:bool,
    pub(super) clock:u64,
    pub(super) reveal_origin:Option<u16>,
    pub(super) detail_track:Cell<Option<Rect>>,pub(super) detail_rect:Cell<Option<Rect>>,
    pub(super) phantom:Cell<Option<Rect>>,
    pub(super) controls:BTreeMap<u16,Control>,
    pub(super) boxes:RefCell<BTreeMap<u16,Rect>>,
    pub(super) images:RefCell<BTreeMap<u16,Bitmap>>,
    pub(super) placements:RefCell<Vec<Value>>,
    pub(in crate::boring) web_focus:Option<u16>,
    pub(super) web_hover:Option<(u16,(f64,f64),bool)>,
    pub(super) tracks:RefCell<BTreeMap<u16,Rect>>,
    pub(super) view:Cell<Option<Rect>>,
    pub(in crate::boring) library:archive::Library,
    model:Vec<Block>,
    importing:bool,
    pub(super) dragging_file:bool,
    #[cfg(not(target_arch="wasm32"))]
    pub(in crate::boring) settling:Cell<bool>,
    pub(super) intake_error:Option<(u64,String)>,
    reveal:bool,
}
#[cfg(target_arch="wasm32")]
#[wasm_bindgen]
extern "C"{
    #[wasm_bindgen(catch,js_name=uzorADE)]
    fn send(action:&str,data:&str)->Result<String,JsValue>;
}
fn port(_action:&str,_data:Value)->String{
    #[cfg(target_arch="wasm32")]
    {send(_action,&_data.to_string()).unwrap_or_default()}
    #[cfg(not(target_arch="wasm32"))]
    {String::new()}
}
impl Runtime{
    pub(super) fn has_blocks(&self)->bool{!self.model.is_empty()}
    pub fn at(&self,p:Place)->bool{self.side.is_some()&&self.spot==p}
    pub fn dismiss(&mut self){self.search=None;self.side=None;self.spot=Place::Text;self.drawer=false;self.reveal_origin=None;}
    pub fn shielded(&self)->bool{self.lightbox.is_some()||self.drawer||self.full.is_some()}
    pub(super) fn exit_full(&mut self){
        self.full=None;self.search=None;
        self.full_rect.set(None);self.full_track.set(None);
        self.full_scroll=0.;self.full_max.set(0.);
    }
    pub(super) fn track(&self,id:u16,detail:bool)->Option<Rect>{
        if !detail{return self.tracks.borrow().get(&id).copied()}
        if self.full==Some(id){self.full_track.get()}else{self.detail_track.get()}
    }
    pub fn clear(&mut self){
        if !self.model.is_empty(){port("clear",Value::Null);}
        *self=Self::default();
    }
    pub fn begin(&self){
        if !self.at(Place::Window){
            self.detail_rect.set(None);
            self.detail_track.set(None);
        }
        self.phantom.set(None);
        self.placements.borrow_mut().clear();
        self.boxes.borrow_mut().clear();
        self.lines.borrow_mut().clear();
        self.tracks.borrow_mut().clear();
        self.view.set(None);
    }
    // Reconcile before paint, including undo and full document replacement.
    pub fn reconcile(&mut self,items:&[Block]){
        if self.model==items{return}
        let same=|id:u16|items.iter().any(|b|b.id==id&&self.model.iter().any(|old|old.id==id&&old.content==b.content));
        self.controls.retain(|id,_|same(*id));
        self.web_hover=None;
        if self.web_focus.is_some_and(|id|!same(id)){self.web_focus=None;}
        if self.layout_menu.is_some_and(|id|!same(id)){self.layout_menu=None;}
        if self.search.is_some_and(|(id,_)|!same(id)){self.search=None;}
        self.images.get_mut().retain(|id,_|same(*id));
        let dismiss=self.side.is_some_and(|id|!same(id));
        let close=self.full.is_some_and(|id|!same(id));
        if self.lightbox.is_some_and(|id|!same(id)){self.lightbox=None;}
        if items.is_empty(){self.drawer=false;}
        for block in items{
            if same(block.id){continue}
            let control=self.controls.entry(block.id).or_default();
            if let Some(style)=layout::style(block){control.layout.style=style;}
            match &block.content{
                Content::Plot{initial,..}=>control.selected=Some(*initial),
                Content::Image{src,..}=>if let Some(im)=decode(src){self.images.get_mut().insert(block.id,im);},
                Content::Web{scripts,url,..}=>{
                    // Only the exact built-in document may start without a user gesture.
                    let guide=block.content.builtin_guide();
                    control.active=url.is_empty()&&(!*scripts||guide);
                    if guide&&!cfg!(target_arch="wasm32"){
                        control.paired=true;
                        control.status="uzor".into();
                        control.intrinsic=Some(122);
                        control.itinerary(1,false);
                    }
                }
                Content::Video{src,..} if src=="uzor:ridge"=>control.duration=12000,
                _=>{}
            }
        }
        if dismiss{self.dismiss();}
        if close{self.exit_full();}
        #[cfg(target_arch="wasm32")]
        port("model",json!({"blocks":items,"cursor":uzor_framework::automation::web_cursor_script(),
            "bridge":include_str!("blocks/guest.js")}));
        self.model=items.to_vec();
    }
    pub fn state(&self,work:&Workshop,now:u64)->Value{
        let items=work.thread().map(|t|t.blocks.as_slice()).unwrap_or_default();
        let rows:Vec<_>=items.iter().map(|b|{
            let state=self.controls.get(&b.id);
            let trace=match (&b.content,state){
                (Content::Trace{spans,..},Some(c))=>Some(c.data.snapshot(spans,self.search.filter(|s|s.0==b.id).map(|s|s.1))),
                _=>None,
            };
            json!({"id":b.id,"kind":b.content.kind(),"rect":self.boxes.borrow().get(&b.id).copied().map(rect_json),
                "trace":trace,"lines":self.lines.borrow().get(&b.id),
                "layout":layout::style(b).and(state).map(|c|c.layout.snapshot(self.layout_menu==Some(b.id))),
                "views":if matches!(b.content,Content::Video{..}|Content::Web{..}|Content::Audio{..}|Content::App{..}){Some(["inline","sidebar","modal"])}
                    else{b.supports_views(work).then_some(["inline","companion","full"])},
                "media":state.and_then(|c|c.media_state(b)),
                "candles":if let Content::Panel{panel,..}=b.content{
                    work.live.get(&panel).filter(|_|b.supports_views(work)).map(|l|
                        json!({"period":work.route(panel),"index":l.inspect.unwrap_or(31)}))
                }else{None},
                "series":state.filter(|_|matches!(b.content,Content::Series{..})).map(|c|
                    json!({"numbers":!c.data.hide_numbers,"by_row":c.data.by_row})),
                "track":self.tracks.borrow().get(&b.id).copied().map(rect_json),
                "selected":state.and_then(|c|c.selected),"active":state.is_some_and(|c|c.active),
                "time_ms":state.map(|c|c.time(now)),"playing":state.is_some_and(|c|c.started.is_some()),
                "duration_ms":state.map(|c|c.duration),"status":state.map(|c|c.status.as_str()),
                "guest":state.map(|c|&c.guest),"paired":state.is_some_and(|c|c.paired),
                "flow":b.flow,"intrinsic":state.and_then(|c|c.intrinsic)})
        }).collect();
        json!({"items":rows,"side":self.side.filter(|_|self.spot==Place::Side),"drawer":self.drawer,"lightbox":self.lightbox,
            "archive":self.library.state(),"file_hover":self.dragging_file,"transfer_error":self.intake_error.as_ref().map(|(_,e)|e),
            "full":self.full.map(|id|json!({"id":id,"rect":self.full_rect.get().map(rect_json),
                "track":self.full_track.get().map(rect_json),"scroll":self.full_scroll,"max_scroll":self.full_max.get()})),
            "detail":self.side.map(|id|json!({"id":id,"place":self.spot,"rect":self.detail_rect.get().map(rect_json),
                "track":self.detail_track.get().map(rect_json)})),
            "lifting":self.lifting,"phantom":self.phantom.get().map(rect_json),
            "viewport":self.view.get().map(rect_json),"surfaces":*self.placements.borrow(),
            "web_host":cfg!(target_arch="wasm32")})
    }
}

impl Boring{
    pub(in crate::boring) fn edit_blocks(&mut self,c:&Value)->Result<Value,String>{
        #[cfg(feature="boring-inspection")]
        if self.desk.is_some(){return Err("close inspection first".into())}
        if self.console||self.down||self.work.overlay!=Overlay::None||self.work.typing.is_some()
            ||self.story.blocks.shielded()||self.story.menu||self.story.reader.is_some(){
            return Err("finish the active interaction first".into())
        }
        let raw=c.get("blocks").ok_or("missing blocks")?;
        if raw.to_string().len()>131072{return Err("blocks exceed project budget".into())}
        let items:Vec<Block>=serde_json::from_value(raw.clone()).map_err(|e|e.to_string())?;
        let mut doc=self.work.doc.clone();
        let t=doc.canvas.as_mut().and_then(|c|c.thread.as_mut()).filter(|t|!t.blocks.is_empty()).ok_or("open thread-ade first")?;
        t.blocks=items;
        if t.blocks.is_empty(){return Err("empty block list".into())}
        doc.canvas.as_ref().unwrap().thread.as_ref().unwrap().validate(&doc)?;
        doc.prune_surfaces();
        let mut project=self.project();project["app"]=doc.json();
        if project.to_string().len()>131072{return Err("project exceeds 128 KiB".into())}
        let old=std::mem::replace(&mut self.work.doc,doc);
        self.work.remember(old);
        self.story.blocks.reconcile(&self.work.thread().unwrap().blocks);
        self.story.blocks.begin();
        self.hits.clear();
        self.log(A::Work(W::Canvas),"bs/work/blocks".into(),2,String::new());
        Ok(json!({"revision":self.revision,"count":self.work.thread().unwrap().blocks.len()}))
    }
    pub(super) fn close_block(&mut self)->bool{
        let rt=&mut self.story.blocks;
        if rt.full.is_some(){rt.exit_full();return true}
        if rt.lifting.take().is_some(){
            rt.cancelled_lift=true;
            self.story.drag=None;self.story.target=None;self.trackers.clear();self.block_click=true;
            return true
        }
        if rt.lightbox.take().is_some(){return true}
        if self.story.reader.is_some()||self.story.menu{return false}
        if rt.drawer||rt.side.is_some(){rt.dismiss();self.story.detached=false;return true}
        false
    }
    pub(super) fn locate_block(&mut self,id:u16,place:Place){
        let mobile=self.work.viewport.get().width<700.||self.work.thread().is_some_and(|t|t.mobile);
        let rt=&mut self.story.blocks;
        let Some(block)=rt.model.iter().find(|b|b.id==id)else{return};
        if !matches!(block.content,Content::Web{..})&&!block.supports_views(&self.work){return}
        let child=place==Place::Window&&cfg!(not(target_arch="wasm32"))&&self.mount.is_none();
        if place==Place::Text{
            rt.dismiss();
            if let (Some(b),Some(v))=(rt.boxes.borrow().get(&id),rt.view.get()){
                if b.y<v.y||b.bottom()>v.bottom(){
                    self.story.scroll=(self.story.scroll+b.y-v.y-14.).clamp(0.,self.story.max.get());
                }
            }
        }else{
            rt.side=Some(id);rt.spot=place;rt.drawer=mobile&&place==Place::Side;
            if place==Place::Dock{rt.reveal_origin=Some(id);}
            if place==Place::Side&&!mobile{
                if let Some(Tile::Split{mode,..})=self.work.doc.canvas.as_mut().and_then(|c|c.root.as_mut()){
                    if *mode==Mode::Collapsed{*mode=Mode::Pinned;}
                }
            }
        }
        self.story.detached=child;
    }
    pub(super) fn block_seek(&mut self,id:u16,x:f64,detail:bool){
        let rt=&mut self.story.blocks;
        let track=rt.track(id,detail);
        let Some(r)=track else{return};
        let u=((x-r.x)/r.width.max(1.)).clamp(0.,1.);
        let Some(c)=rt.controls.get_mut(&id)else{return};
        let Some(block)=rt.model.iter().find(|b|b.id==id)else{return};
        match &block.content{
            Content::Plot{values,..}=>c.selected=Some((u*(values.len()-1) as f64).round() as usize),
            Content::App{..}=>rt.app_input(id,Op::Scrub,u),
            Content::Video{src,..}|Content::Audio{src,..}=>{
                c.offset=((u*c.duration as f64).round() as u64).min(c.duration.saturating_sub(1));
                c.started=None;
                if src!="uzor:ridge"{c.media_event(id,json!(["seek",c.offset]));}
            }
            _=>{}
        }
    }
    pub(super) fn block_action(&mut self,id:u16,op:Op){
        if self.story.blocks.cancelled_lift{return}
        let narrow=self.work.viewport.get().width<700.||self.work.thread().is_some_and(|t|t.mobile);
        let rt=&mut self.story.blocks;
        let p=self.work.pointer;
        match op{
            Op::SaveChat=>self.save_chat(),
            Op::OpenChat=>self.browse_chats(),
            Op::Recent=>self.recent_chat(id as usize),
            Op::Attach=>{
                if rt.model.len()>=48{self.work.notice="В ленте уже 48 блоков".into();self.notice_at=self.clock;return}
                if let Some(key)=(1..=u16::MAX).find(|key|!rt.controls.contains_key(key)){
                    rt.importing=port("attach",json!(key))=="pending";
                }
            }
            Op::Scrub|Op::Trace=>if let Some((x,_))=p{self.block_seek(id,x,op==Op::Trace)},
            Op::Lift if rt.model.iter().any(|b|b.id==id&&b.supports_views(&self.work))=>{}
            Op::Expand|Op::Lift=>self.locate_block(id,Place::Side),
            Op::Body|Op::Companion=>{}
            Op::Candle(_)|Op::Pin|Op::ResetView|Op::Numbers|Op::RowScale|Op::Previous|Op::Peak|Op::Next|Op::FocusRange=>{
                self.view_control(id,op);
            }
            Op::Point(index)=>{
                if let Some(c)=rt.controls.get_mut(&id){c.selected=Some(index);}
            }
            Op::Pace|Op::PaceDetail|Op::Rest=>{
                if let Some(c)=rt.controls.get_mut(&id).filter(|c|c.status=="uzor"){
                    let pace=c.guest["pace"].as_u64().unwrap_or(1);
                    let rest=c.guest["rest"]==true;
                    if op==Op::Rest{c.itinerary(pace,!rest);}else{c.itinerary((pace+1)%3,rest);}
                }
            }
            Op::Shift|Op::FloatBody=>{}
            Op::AppOpen|Op::StepBack|Op::StepNext|Op::Mark|Op::ClearMark=>rt.app_input(id,op,0.),
            Op::HistoryBack|Op::HistoryNext|Op::Reload=>{
                if let Some(c)=rt.controls.get_mut(&id){
                    c.targets.clear();
                    let dir=match op{Op::HistoryBack=>-1,Op::HistoryNext=>1,_=>0};
                    let event=c.trail.navigation(dir);
                    c.media_event(id,event);
                }
            }
            Op::Panel=>{
                if narrow{let open=!rt.drawer;rt.dismiss();rt.drawer=open;}
                else if self.work.thread().is_some_and(|t|t.auto_side){
                    if rt.at(Place::Side){rt.dismiss();rt.summary=false;}
                    else{rt.summary=!rt.summary;}
                }
                else if let Some(Tile::Split{mode,..})=self.work.doc.canvas.as_mut().and_then(|c|c.root.as_mut()){
                    *mode=if *mode==Mode::Collapsed{Mode::Pinned}else{Mode::Collapsed};
                    if rt.spot==Place::Side{rt.dismiss();}
                }
            }
            Op::Zoom=>rt.lightbox=Some(id),
            Op::Back|Op::Close|Op::Shield=>{self.close_block();}
            Op::Jump=>{
                if let (Some(b),Some(v))=(rt.boxes.borrow().get(&id),rt.view.get()){
                    self.story.scroll=(self.story.scroll+(b.y-v.y-10.)).clamp(0.,self.story.max.get());
                }
                rt.drawer=false;
            }
            Op::Guest|Op::Detail|Op::Element(_)=>if let Some(pos)=p{
                rt.web_focus=Some(id);
                rt.guest_pointer(id,pos,"tap",Value::Null,op==Op::Detail);
            },
            Op::Start|Op::Play|Op::Pick=>{
                let Some(c)=rt.controls.get_mut(&id)else{return};
                if op==Op::Start{c.active=true;}
                else if op==Op::Pick{port("pick",json!(id));}
                else{
                    c.offset=c.time(self.clock);
                    c.started=if c.started.is_some(){None}else{Some(self.clock)};
                    c.media_event(id,json!(["play",c.started.is_some()]));
                }
            }
        }
    }
    pub(super) fn sync_blocks(&mut self)->bool{
        #[cfg(target_arch="wasm32")]
        if self.drain_transfers(){return true}
        if std::mem::take(&mut self.story.blocks.reveal){self.story.follow_post=true;}
        if self.story.blocks.importing{
            let next=port("inbox",Value::Null);
            if next=="pending"{return false}
            self.story.blocks.importing=false;
            if let Some(t)=self.work.thread().filter(|_|!next.is_empty()){
                let mut blocks=json!(t.blocks);
                blocks.as_array_mut().unwrap().push(serde_json::from_str(&next).unwrap_or_default());
                match self.edit_blocks(&json!({"blocks":blocks})){
                    Ok(_)=>self.story.blocks.reveal=true,
                    Err(_)=>{
                        port("reject",Value::Null);
                        self.work.notice="Файл не подходит или проект превышает 128 КБ".into();
                        self.notice_at=self.clock;
                    }
                }
                return true
            }
        }
        let rt=&mut self.story.blocks;
        if rt.model.is_empty(){return false}
        let hide=self.console||self.work.overlay!=Overlay::None||self.story.menu||self.story.reader.is_some()
            ||self.panels.menu.is_some()
            ||self.mount.is_some()||self.meter.enabled;
        if hide||rt.full.is_some(){rt.placements.borrow_mut().clear();}
        // A release can open a modal after the canvas layout has been painted.
        // Retire stale guest hit surfaces in that very tick, before the next paint.
        else if let Some(id)=rt.lightbox{
            rt.placements.borrow_mut().retain(|slot|slot["id"]==id&&slot["side"]==true);
        }else if rt.drawer{
            rt.placements.borrow_mut().retain(|slot|slot["side"]==true);
        }
        if let Some(e)=self.work.doc.surfaces.iter().find(|e|e.settings.container==panels::Host::Modal){
            rt.placements.borrow_mut().retain(|slot|matches!(e.target,panels::Target::Block(i) if slot["id"]==i));
        }
        #[cfg(not(target_arch="wasm32"))]
        if rt.sync_native(self.clock){return true}
        #[cfg(target_arch="wasm32")]
        {
            let cursor=self.take.pointer.get().map(|f|json!([f.point.x,f.point.y,f.icon.css_name(),f.size()]));
            let response=port("frame",json!({"slots":*rt.placements.borrow(),"down":self.down,"cursor":cursor,
                "phantom":rt.phantom.get().map(rect_json),
                "floating":rt.detail_rect.get().filter(|_|rt.at(Place::Window)&&!self.story.detached).map(rect_json)}));
            let mut changed=false;
            if let Ok(rows)=serde_json::from_str::<Vec<(u16,String,u64,u64,bool,Value,Option<u16>,bool,Vec<media::Target>,u64)>>(&response){
                for (id,status,at,len,running,guest,height,paired,targets,instance) in rows{
                    if let Some(c)=rt.controls.get_mut(&id){
                        changed|=c.targets!=targets;
                        c.targets=targets;c.instance=instance;
                        let height=height.map(|h|h.clamp(72,720));
                        changed|=c.status!=status||c.duration!=len||running!=c.started.is_some()||height!=c.intrinsic||paired!=c.paired||c.guest!=guest;
                        c.paired=paired;
                        c.intrinsic=height;
                        c.status=status;c.duration=len;c.guest=guest;
                        c.offset=at;
                        c.started=running.then_some(self.clock);
                    }
                }
            }
            if changed{return true}
        }
        rt.controls.values().any(|c|c.started.is_some())
    }
}
