//! Public samples, isolated live previews and the portable project inspection contract.
use super::*;
use workshop::{Document,Id,KINDS,ZONES,PLANES,LAYOUTS,TITLES};

pub(super) struct Sample{
    pub key:&'static str,
    pub name:&'static str,
    pub hint:&'static str,
    pattern:Option<usize>,
}
pub(super) const SAMPLES:[Sample;26]=[
    Sample{key:"field-pair",name:"Сверка полей",pattern:None,hint:"Выбери строку слева или сумму на листе справа. Обе стороны следуют за выбором."},
    Sample{key:"queue",name:"Доска сделок",pattern:None,hint:"Перетащи карточку в другой столбец. Сравни суммы и число сделок по стадиям."},
    Sample{key:"daily-payments",name:"Выписка",pattern:None,hint:"Протяни указатель по графику. Скрой график и верни его, сохранив выбранную запись."},
    Sample{key:"slope",name:"Наклон прямой",pattern:None,hint:"Меняй коэффициент слева или тащи точку на прямой по вертикали."},
    Sample{key:"stream",name:"Поток",pattern:Some(7),hint:"Переключи скорость и диски, поставь передачу на паузу. Открой участников чата."},
    Sample{key:"inbox",name:"Переписка",pattern:Some(0),hint:"Смени канал, напиши сообщение. Сравни переписку и общую заметку."},
    Sample{key:"terminal",name:"Терминал",pattern:Some(1),hint:"Выбери график и смени интервал. Проверь, куда направлена общая команда."},
    Sample{key:"network",name:"Карта сети",pattern:Some(2),hint:"Смени узел на карте и переключи соединение. Все действия локальные."},
    Sample{key:"thread",name:"График в чате",pattern:None,hint:"Потяни график за шесть точек. Внизу появятся места для вставки. Нажми + для добавления видео или ссылки."},
    Sample{key:"thin",name:"Линия 1 px",pattern:None,hint:"Тяни стык до края, чтобы свернуть боковую панель. Верни её движением от края."},
    Sample{key:"flush",name:"Без зазора",pattern:None,hint:"Подведи курсор к границе панелей. Перетащи её к краю или обратно."},
    Sample{key:"thread-phone",name:"Чат · сбоку",pattern:None,hint:"Открой материалы справа. Нажми слева от панели для возврата."},
    Sample{key:"thread-sheet",name:"Чат · снизу",pattern:None,hint:"Открой материалы снизу. Перетащи график из сообщения в шторку и обратно."},
    Sample{key:"thread-report",name:"Отчёт в сообщении",pattern:None,hint:"Открой миниатюру. Нажми на диаграмму для увеличения и на фон для возврата к сообщению."},
    Sample{key:"thread-board",name:"Раскадровка",pattern:None,hint:"Открой лист из чата или перейди по ссылке сразу к одному из шести кадров."},
    Sample{key:"thread-feed",name:"Лента событий",pattern:None,hint:"Нажми «Сначала», останови запись и потяни ползунок. На одиннадцатом шаге ответ занимает три строки."},
    Sample{key:"thread-ade",name:"Лента ADE",pattern:None,hint:"Потяни точку на профиле. Увеличь рисунок или открой страницу справа."},
    Sample{key:"thread-trace",name:"Время и нагрузка",pattern:None,hint:"Выбери событие. Двойной щелчок откроет инструменты. Потяни заголовок вправо, чтобы закрепить."},
    Sample{key:"thread-layout",name:"Атлас панелей",pattern:None,hint:"Выбери событие и меняй оформление стрелками над сообщением. Щелчок по названию откроет весь список."},
    Sample{key:"mini",name:"Тренд в строке",pattern:None,hint:"Выбери месяц на линии. Перетащи её к краю для сравнения или открой двойным щелчком."},
    Sample{key:"events",name:"Событие на оси",pattern:None,hint:"Веди по графику, чтобы выбрать момент. Потяни подпись к краю. Двойной щелчок откроет журнал."},
    Sample{key:"inline-value",name:"Расчёт в тексте",pattern:None,hint:"Измени число порций. Потяни синюю величину к краю или открой двойным щелчком."},
    Sample{key:"touch",name:"Расчёт на телефоне",pattern:None,hint:"Потяни ползунок. Коснись слагаемого для расшифровки. Меню открывается снизу."},
    Sample{key:"mind",name:"Ветви идеи",pattern:None,hint:"Tab добавит ветку, Enter — соседнюю. Поверни схему второй кнопкой над узлом. Тяни ветку на нового родителя."},
    Sample{key:"execution",name:"Граф команд",pattern:None,hint:"Выбери узел в дереве или на сетке. Сделай шаг. Меню справа меняет заголовки, стыки и фон."},
    Sample{key:"reroute",name:"Маршрут связи",pattern:None,hint:"Нажми на стрелку, затем на квадрат между штрихами. Вставь фигуру. Тяни концы стрелки между блоками."},
];
pub(super) fn sample(key:&str)->Option<usize>{SAMPLES.iter().position(|s|s.key==key)}

pub(super) struct Browse{
    pub index:usize,
    original:Box<Workshop>,
}
pub(super) fn catalogue()->Value{
    json!({"format":"uzor.bs.catalogue/1","limit":workshop::LIMIT,"zones":ZONES,"layouts":LAYOUTS,"planes":PLANES,
        "compose":{"id":"bs/work/compose","requires":["revision","app"],"editor_only":true},
        "canvas":canvas::spec(),
        "surfaces":panels::catalogue(),
        "scenes":{"query":"bs-scene","templates":["touch","mind","reroute","execution"],
            "prefix":"bs/work/panel/scene/","skins":scenes::SKINS,"bounds":["hairline","islands"],
            "entry":"menu","double_tap":"expand","drop":["sidebar","window"]},
        "inline":{"query":"bs-inline","templates":["mini","events","inline-value"],
            "origins":["trend/{row}","annotation","weight/{ingredient}"],"prefix":"bs/work/panel/inline/",
            "click":"select","double_tap":"expand","drag":"drop","dismiss":["escape","backdrop","close"]},
        "blocks":{"id":"bs/work/blocks","template":"thread-ade","requires":["revision","blocks"],
            "panel_study":story::layout::catalogue(),
            "presentations":{"template":"thread-trace","kinds":["plot","trace","series","panel:candles"],
                "click":"select","double_tap":"full","drag":"companion","state":"blocks.full",
                "close":["escape","backdrop","block/0/close"],"auto_side":true},
            "kinds":["text","plot","panel","image","video","web","trace","series"],"state":"bs-thread","limit":48},
        "templates":SAMPLES.iter().enumerate().map(|(i,s)|json!({
            "key":s.key,"name":s.name,"try":s.hint,"command":format!("bs/{}",W::Pick(i).path())
        })).collect::<Vec<_>>(),
        "widgets":KINDS.iter().enumerate().map(|(i,k)|json!({
            "kind":k,"name":TITLES[i],"command":format!("bs/{}",W::Add(i).path())
        })).collect::<Vec<_>>()})
}

impl Boring{
    pub fn blank(&mut self){self.apply_work(W::New);}

    // Test observable state, not the last click. Reversing the change also resets the check.
    pub(super) fn check_sample(&self)->Option<(&'static str,bool)>{
        let s=&self.work;
        let index=self.browsing.as_ref().map(|b|b.index)
            .or_else(||s.doc.case.and_then(|i|sample(atlas::CASES[i].key)))
            .or_else(||{
                let kinds=s.doc.panels.iter().map(|p|p.kind).collect::<Vec<_>>();
                sample(match kinds.as_slice(){
                    [12,8]=>"stream",[8,11,5]=>"inbox",[9,9,8]=>"terminal",[10]=>"network",
                    [19,20]|[20,19]=>"slope",_=>return None,
                })
            })?;
        let panel=|kind|s.doc.panels.iter().find(|p|p.kind==kind).map(|p|p.id);
        Some(match SAMPLES[index].key{
            "touch"=>("Измени условия сделки",s.scene()?.changed()),
            "mind"=>("Добавь ветку",s.scene()?.changed()),
            "reroute"=>("Вставь блок в связь",s.scene()?.changed()),
            "execution"=>("Сделай шаг по графу",s.scene()?.changed()),
            "mini"=>("Закрепи график из строки",s.in_place()?.pinned),
            "events"=>("Закрепи подпись события",s.in_place()?.pinned),
            "inline-value"=>("Приготовь кофе на три порции",s.in_place()?.cups==3),
            "thread-feed"=>("Останови запись на 11-м шаге",self.feed_stopped_at(11)),
            "thread-ade"=>("Открой страницу в боковой панели",self.story.blocks.side.is_some()),
            "thread-trace"|"thread-layout"=>("Выбери задачу B",self.thread_state()["blocks"]["items"][1]["selected"]==2),
            "thread-report"|"thread-board"=>("Открой лист из сообщения",self.story.preview),
            "thread"|"thread-phone"|"thread-sheet"=>("Перенеси график в материалы",s.thread()?.place==story::Place::Side),
            "thin"|"flush"=>("Сверни левую панель за край",matches!(s.doc.canvas.as_ref()?.root,Some(canvas::Tile::Split{mode:canvas::Mode::Collapsed,..}))),
            "field-pair"=>{
                let (a,b)=(panel(14)?,panel(18)?);
                ("Найди расхождение в датах",s.route(a)==1&&s.route(b)==1)
            }
            "queue"=>{
                let id=panel(13)?;
                let moved=s.live[&id].stage.iter().enumerate().any(|(i,k)|k.is_some_and(|v|v!=i/2));
                ("Перенеси сделку на другую стадию",moved&&s.entry_owner(panel(15)?)==id&&s.route(panel(15)?)==s.route(id))
            }
            "daily-payments"=>{
                let (a,b)=(panel(14)?,panel(17)?);
                ("Выбери другую дату",s.route(a)!=0&&s.route(a)==s.route(b))
            }
            "slope"=>{
                let (a,b)=(s.parameter(panel(19)?),s.parameter(panel(20)?));
                ("Сделай наклон положительным",a==b&&a.1>50)
            }
            "stream"=>("Поставь передачу на паузу",s.live[&panel(12)?].enabled),
            "inbox"=>{
                let (a,b)=(panel(8)?,panel(11)?);
                ("Смени канал переписки",s.route(a)!=0&&s.route(a)==s.route(b))
            }
            "terminal"=>{
                let mut charts=s.doc.panels.iter().filter(|p|p.kind==9).map(|p|s.route(p.id));
                ("Выбери разные интервалы",charts.next()?!=charts.next()?)
            }
            "network"=>("Включи локальное соединение",s.live[&panel(10)?].enabled),
            _=>return None,
        })
    }

    /// Open an archive comparison from a neutral, stable key on a fresh page.
    pub fn open_study(&mut self,key:&str)->Result<(),String>{
        let i=atlas::CASES.iter().position(|c|c.key==key).ok_or("unknown study")?;
        self.activate(A::Work(W::Case(i)));
        self.work.welcome=false;
        self.work.edit=false;
        Ok(())
    }

    pub fn browse(&mut self,key:&str)->Result<(),String>{
        let index=if key.is_empty(){0}else{sample(key).ok_or("unknown template")?};
        let item=&SAMPLES[index];
        let mut preview=Workshop{active:true,standalone:true,welcome:false,..Workshop::default()};
        if let Some(k)=item.pattern{preview.apply(W::Pattern(k),&self.jobs);}
        else if let Some(i)=atlas::CASES.iter().position(|c|c.key==item.key){preview.apply(W::Case(i),&self.jobs);}
        else{story::sample(&mut preview,item.key);}
        self.reset_thread();
        preview.past.clear();
        let mut original=std::mem::replace(&mut self.work,preview);
        if let Some(b)=&mut self.browsing{b.index=index;}
        else{
            original.welcome=false;
            original.overlay=Overlay::None;
            original.overlay_page=0;
            self.browsing=Some(Browse{index,original:Box::new(original)});
        }
        Ok(())
    }

    fn adopt(&mut self){
        if let Some(b)=self.browsing.take(){
            let previous=*b.original;
            self.work.palette=true;
            self.work.past=previous.past;
            self.work.saved=previous.saved;
            if !previous.doc.panels.is_empty(){self.work.remember(previous.doc);}
        }
    }

    pub(super) fn collection_action(&mut self,op:W)->bool{
        if self.mount.is_none(){
            match op{
                W::Gallery|W::Pick(_)=>{
                    let key=if let W::Pick(i)=op{SAMPLES[i].key}else{""};
                    if let Err(e)=self.browse(key){self.work.notice=e;}
                    return true
                }
                W::Close if self.browsing.is_some()&&self.work.overlay==Overlay::None=>{
                    self.work=*self.browsing.take().unwrap().original;
                    return true
                }
                W::New|W::Case(_) if self.browsing.is_some()=>{
                    self.work=*self.browsing.take().unwrap().original;
                }
                W::Run=>self.adopt(),
                W::Focus(_) if self.work.overlay==Overlay::Breakdown=>{
                    self.adopt();
                    self.work.edit=true;
                    self.work.palette=true;
                }
                _=>{}
            }
        }
        if op==W::Rebuild{
            match self.replace_app(&self.work.doc.json()){
                Ok(())=>self.work.notice="Собрано заново. Идентификаторы и связи сохранены.".into(),
                Err(e)=>self.work.notice=e,
            }
            return true
        }
        false
    }

    // Work on a validated value. Reuse state only for the same widget identity.
    // Failed edits have no side effects on the current document or the undo stack.
    pub(super) fn replace_app(&mut self,app:&Value)->Result<(),String>{
        if self.work.typing.is_some(){return Err("finish the active edit".into())}
        let doc=Document::parse(app)?;
        let mut project=self.project();
        project["app"]=doc.json();
        if project.to_string().len()>131072{return Err("project exceeds 128 KiB".into())}
        let s=&mut self.work;
        let old=s.swap_document(doc);
        s.overlay=Overlay::None;
        s.welcome=false;
        s.remember(old);
        Ok(())
    }

    pub(super) fn review(&self)->Value{
        let s=&self.work;
        let nodes=s.doc.panels.iter().map(|p|{
            let targets=s.doc.panels.iter().filter(|q|s.doc.linkable(p.id,q.id)).map(|q|q.id).collect::<Vec<Id>>();
            let outgoing=s.doc.panels.iter().filter(|q|q.source==Some(p.id)).map(|q|q.id).collect::<Vec<Id>>();
            json!({"id":p.id,"kind":KINDS[p.kind],"name":p.name,"zone":ZONES[p.zone],"input":p.source,
                "dock":s.doc.canvas.as_ref().and_then(|c|c.location(p.id)).map(|(path,tab)|json!({"path":path,"tab":tab})),
                "bars":(0..2).filter(|i|s.bar_owner(*i)==Some(p.id)).collect::<Vec<_>>(),
                "outputs":outgoing,"can_connect":targets,"plane":PLANES[s.policy(p.id)],"hidden":s.hidden.contains(&p.id),
                "issue":if p.kind==2&&p.source.is_none(){Some("missing_input")}else{None}})
        }).collect::<Vec<_>>();
        let mut issues=nodes.iter().filter(|n|!n["issue"].is_null()).count();
        let round_trip=Document::parse(&s.doc.json()).is_ok_and(|d|d==s.doc);
        if !round_trip||nodes.is_empty(){issues+=1;}
        json!({"format":"uzor.bs.review/1","revision":self.revision,"focus":s.focus,"nodes":nodes,
            "issues":issues,"round_trip":round_trip,"check":self.check_sample().map(|(goal,met)|json!({"goal":goal,"met":met})),
            "layout":if s.doc.canvas.is_some(){"canvas"}else{LAYOUTS[s.doc.layout]},"style":s.doc.style_json(),
            "canvas":s.doc.canvas,
            "study":s.doc.case.map(|i|atlas::CASES[i].key),"gap":s.doc.case.map(|i|atlas::CASES[i].gap),
            "links":s.doc.panels.iter().filter(|p|p.source.is_some()).count()})
    }
}
