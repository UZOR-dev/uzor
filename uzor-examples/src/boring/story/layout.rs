//! Opt-in presentation study. A style never owns a copy of the trace data.
use super::*;
use blocks::{Block,Content,Flow};

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub(crate) enum Style{
    #[default] Bare, Embedded, Chip, Fused, Stacked, Bottom, Rail, Shared, Context, Tabs, Island, Child,
    Digest, Wrap,
}
use Style::*;
pub(crate) const ALL:[Style;14]=[Bare,Embedded,Chip,Fused,Stacked,Bottom,Rail,Shared,Context,Tabs,Island,Child,Digest,Wrap];

impl Style{
    pub fn index(self)->usize{ALL.iter().position(|v|*v==self).unwrap()}
    pub fn name(self)->&'static str{match self{
        Bare=>"В тексте",Embedded=>"Команды внутри",Chip=>"Только чип",Fused=>"Чип и команды",
        Stacked=>"Второй ряд",Bottom=>"Команды снизу",Rail=>"Боковая лента",Shared=>"В шапке чата",
        Context=>"У выбранной строки",Tabs=>"Две вкладки",Island=>"Отдельный лист",Child=>"Окно в окне",
        Digest=>"Короткая строка",Wrap=>"Обтекание текстом",
    }}
    fn properties(self)->(&'static str,&'static str,&'static str){
        match self{
            Bare=>("none","none","flow"),Embedded=>("none","between","flow"),
            Chip=>("pill","none","flow"),Fused=>("pill","same_row","flow"),
            Stacked=>("tab","second_row","hairline"),Bottom=>("none","bottom","flow"),
            Rail=>("none","left","hairline"),Shared=>("none","parent","flow"),
            Context=>("none","selection","flow"),Tabs=>("tabs","none","hairline"),
            Island=>("none","top","inset"),Child=>("tab","second_row","floating"),
            Digest=>("none","none","summary"),Wrap=>("none","none","float_right"),
        }
    }
    fn spec(self)->Value{
        let (chip,commands,surface)=self.properties();
        json!({"style":self,"chip":chip,"commands":commands,"surface":surface})
    }
}
pub(crate) fn catalogue()->Value{
    json!({"template":"thread-layout","field":"trace.study","limit":1,
        "styles":ALL.map(Style::spec),"actions":["menu","prev","next","pick/{style}"]})
}
pub(super) fn style(b:&Block)->Option<Style>{
    if let Content::Trace{study,..}=b.content{study}else{None}
}
pub(super) fn sample(mut blocks:Vec<Block>)->Vec<Block>{
    blocks.truncate(2);
    if let Content::Trace{study,..}=&mut blocks[1].content{*study=Some(Bare);}
    blocks.push(Block{id:3,flow:Flow::Full,content:Content::Text{body:
        "**Что задержало сбор**\nЗадача B остановилась через 4,15 с. Дольше всех ждал A. Даже если бы C ответила мгновенно, сбор всё равно занял бы 11,1 с.".into()}});
    blocks.push(Block{id:4,flow:Flow::Full,content:Content::Text{body:
        "**Почему C запустили дважды**\nОтвет D пришёл через 205 мс. Первая версия C работала со старыми данными. Её результат пришлось отбросить и заново выполнить расчёт. Повторный запуск занял 151 мс.".into()}});
    blocks
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Action{ Prev, Next, Menu, Dismiss, Pick(Style), ChipGrip, Collapse, List, Timeline, Move, Maximize, Close, Inline, Surface, Focus }
impl Action{
    pub fn path(self)->String{
        match self{Self::Pick(s)=>format!("pick/{s:?}"),_=>format!("{self:?}")}.to_lowercase()
    }
    pub fn label(self)->&'static str{
        match self{
            Self::Prev=>"Предыдущий вид",Self::Next=>"Следующий вид",Self::Menu=>"Все виды панели",
            Self::ChipGrip=>"Свернуть или перетащить чип",
            Self::Dismiss=>"Закрыть список",Self::Pick(s)=>s.name(),Self::Collapse=>"Свернуть или раскрыть панель",
            Self::List=>"Список событий",Self::Timeline=>"Шкала времени",Self::Move=>"Передвинуть внутри чата",
            Self::Maximize=>"Развернуть или восстановить",Self::Close|Self::Inline=>"Вернуть в текст",
            Self::Surface=>"Вложенное окно",Self::Focus=>"Интервал события",
        }
    }
}

#[derive(Default)]
pub(super) struct State{
    pub style:Style,
    pub collapsed:bool,
    pub list:bool,
    pub maximized:bool,
    pub rect:Cell<Option<Rect>>,
    pub position:Option<(f64,f64)>,
    origin:Option<(f64,f64)>,
}
impl State{
    pub fn slide(&mut self,p:(f64,f64),start:bool,end:bool){
        if self.maximized{return}
        if start{self.origin=self.rect.get().map(|r|(p.0-r.x,p.1-r.y));}
        if let Some((x,y))=self.origin{self.position=Some((p.0-x,p.1-y));}
        if end{self.origin=None;}
    }
    pub fn snapshot(&self,menu:bool)->Value{
        let mut v=self.style.spec();
        v["menu"]=json!(menu);
        v["collapsed"]=json!(self.collapsed);
        v["list"]=json!(self.list);
        v["maximized"]=json!(self.maximized);
        v["window"]=json!(self.rect.get().map(rect_json));
        v
    }
}
impl Boring{
    pub(super) fn layout_action(&mut self,id:u16,cmd:Action){
        use self::Action::*;
        let rt=&mut self.story.blocks;
        let Some(c)=rt.controls.get_mut(&id)else{return};
        let s=&mut c.layout;
        rt.layout_menu=None;
        rt.search=None;
        match cmd{
            Menu=>rt.layout_menu=Some(id),
            Collapse|ChipGrip=>s.collapsed=!s.collapsed,
            List|Timeline=>s.list=cmd==List,
            Maximize=>{s.maximized=!s.maximized;s.collapsed=false;}
            Pick(_)|Next|Prev|Close|Inline=>{
                let n=ALL.len();
                let style=match cmd{
                    Pick(v)=>v,Close|Inline=>Bare,Next=>ALL[(s.style.index()+1)%n],
                    _=>ALL[(s.style.index()+n-1)%n],
                };
                *s=State{style,..State::default()};
                self.story.scroll=0.;
            }
            Focus=>{
                if let Some(Content::Trace{spans,..})=self.work.thread().and_then(|t|t.blocks.iter().find(|b|b.id==id)).map(|b|&b.content){
                    if let Some(span)=c.selected.and_then(|i|spans.get(i)){
                        let end=spans.iter().map(data::Span::end).max().unwrap_or(1) as f64;
                        let a=span.start_ms as f64/end;
                        let b=span.end() as f64/end;
                        c.data.window=[a.min(0.99),b.max(a+0.01).min(1.)];
                    }
                }
            }
            Dismiss|Move|Surface=>{}
        }
    }
}
