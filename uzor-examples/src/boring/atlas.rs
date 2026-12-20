//! Editable studies indexed by the reviewed interaction-atlas keys.
//! The four positions are center / left / right / lower. They are normal dock panels.
use super::*;
use workshop::{Document,Id};

pub(crate) struct Case{
    pub key:&'static str,pub group:usize,pub product:&'static str,pub title:&'static str,
    pub panes:&'static [u8;4],pub style:[usize;5],
}
pub(super) const GROUPS:[&str;12]=["Истоки","Учёт","Сверка","Деньги","Склад","CRM","Аналитика","События","Документы","Холст","Формулы","Графы"];
pub(crate) const CASES:[Case;67]=[
    Case{key:"episode",group:0,product:"MLC Journal",title:"Вход, добор и закрытие",panes:b"tmi-",style:[1,0,1,1,1]},
    Case{key:"row",group:0,product:"MLC Journal",title:"Выбор сделки",panes:b"gmit",style:[2,1,0,1,2]},
    Case{key:"objects",group:0,product:"MLC Journal",title:"Рабочие объекты",panes:b"gm-n",style:[3,0,1,0,2]},
    Case{key:"units",group:0,product:"MLC Journal",title:"Единицы измерения",panes:b"m-if",style:[0,1,0,1,1]},
    Case{key:"line",group:0,product:"Северный ход",title:"Спрос и выручка",panes:b"f-it",style:[2,0,1,0,2]},
    Case{key:"garden",group:0,product:"Полевой журнал",title:"Полевые записи",panes:b"g-n-",style:[3,0,1,0,2]},
    Case{key:"ledger",group:1,product:"Flint Office",title:"Обороты счёта",panes:b"m-di",style:[0,1,0,1,1]},
    Case{key:"cash",group:1,product:"Flint Office",title:"План движения денег",panes:b"t-if",style:[1,0,1,1,2]},
    Case{key:"trace",group:1,product:"Office Trace",title:"Путь до операции",panes:b"g-id",style:[2,1,0,0,2]},
    Case{key:"formula",group:1,product:"Office Analysis",title:"Формула из проводок",panes:b"f-mi",style:[0,1,0,1,1]},
    Case{key:"public",group:1,product:"Office Analysis",title:"Годовая форма",panes:b"d-m-",style:[1,0,0,1,2]},
    Case{key:"touch",group:1,product:"Office Analysis",title:"Мобильный разбор",panes:b"m-i-",style:[2,0,1,1,2]},
    Case{key:"audit",group:2,product:"Review",title:"Сверка итогов",panes:b"m-dt",style:[0,1,0,1,1]},
    Case{key:"source",group:2,product:"ОФР 2025",title:"Основание суммы",panes:b"d-mi",style:[1,1,0,1,1]},
    Case{key:"conflict",group:2,product:"Учебная ОСВ",title:"Сравнение версий",panes:b"m-dn",style:[0,0,0,0,1]},
    Case{key:"ocr",group:2,product:"Page Lab",title:"Проверка полей",panes:b"dmi-",style:[2,0,1,1,2]},
    Case{key:"one",group:3,product:"1С:Бухгалтерия",title:"Карточка счёта",panes:b"m-id",style:[0,1,0,1,1]},
    Case{key:"odoo",group:3,product:"Odoo",title:"Сверка банка",panes:b"mi-d",style:[1,1,0,1,2]},
    Case{key:"bank",group:3,product:"Mercury",title:"Денежный поток",panes:b"t-im",style:[3,0,1,0,2]},
    Case{key:"mer-tx",group:3,product:"Mercury",title:"Платежи по дням",panes:b"m--t",style:[2,0,1,1,2]},
    Case{key:"sber",group:3,product:"СберБизнес",title:"Реквизиты платежа",panes:b"m-i-",style:[1,0,0,1,1]},
    Case{key:"mini",group:3,product:"ПланФакт",title:"Динамика расходов",panes:b"m-ft",style:[0,0,1,1,1]},
    Case{key:"report",group:3,product:"ПланФакт",title:"Срезы отчёта",panes:b"tm-i",style:[1,1,0,1,1]},
    Case{key:"construct",group:3,product:"Adesk",title:"Сборка отчёта",panes:b"fm-t",style:[2,1,0,0,2]},
    Case{key:"stock-detail",group:4,product:"МойСклад",title:"Партии на складе",panes:b"m-ig",style:[1,0,1,1,2]},
    Case{key:"stock-sale",group:4,product:"МойСклад",title:"Касса магазина",panes:b"f-mi",style:[1,1,0,1,1]},
    Case{key:"stock-move",group:4,product:"Odoo",title:"История движений",panes:b"tmi-",style:[0,1,0,1,1]},
    Case{key:"stock-log",group:4,product:"ERPNext",title:"Регистр остатков",panes:b"m-it",style:[0,0,0,1,1]},
    Case{key:"queue",group:5,product:"Битрикс24",title:"Доска сделок",panes:b"b-i-",style:[2,0,1,0,2]},
    Case{key:"pipeline",group:5,product:"Битрикс24",title:"Связанные воронки",panes:b"bg-i",style:[1,1,0,0,2]},
    Case{key:"move",group:5,product:"Pipedrive",title:"Смена стадии",panes:b"b--t",style:[3,0,1,0,2]},
    Case{key:"detail",group:5,product:"Pipedrive",title:"История сделки",panes:b"m-it",style:[1,0,1,1,1]},
    Case{key:"crmview",group:5,product:"Pipedrive",title:"Срез воронки",panes:b"tb-i",style:[2,1,0,1,2]},
    Case{key:"link",group:6,product:"Grist",title:"Таблица и связи",panes:b"m-ig",style:[0,0,0,1,1]},
    Case{key:"linked-mark",group:6,product:"Grist",title:"Выбор сегмента",panes:b"tm-i",style:[1,1,0,1,1]},
    Case{key:"cross",group:6,product:"Power BI",title:"Сравнение долей",panes:b"m-ti",style:[1,0,1,1,2]},
    Case{key:"range",group:6,product:"Metabase",title:"Карта и отчёт",panes:b"g-mt",style:[2,0,1,0,2]},
    Case{key:"met",group:6,product:"Metabase",title:"Детализация",panes:b"m-in",style:[0,0,0,1,2]},
    Case{key:"bi-config",group:6,product:"Tableau",title:"Источник фильтра",panes:b"t-im",style:[1,1,0,1,2]},
    Case{key:"expand",group:7,product:"Linkurious",title:"Раскрытие сети",panes:b"g-i-",style:[1,0,1,0,2]},
    Case{key:"path",group:7,product:"Neo4j Bloom",title:"Поиск маршрута",panes:b"gmi-",style:[2,1,1,1,2]},
    Case{key:"timeline",group:7,product:"Linkurious",title:"Сеть по датам",panes:b"g-it",style:[2,0,1,0,2]},
    Case{key:"dual",group:7,product:"Cambridge Intelligence",title:"Сеть и события",panes:b"g-mt",style:[3,1,0,1,2]},
    Case{key:"events",group:7,product:"Grafana",title:"Аннотации",panes:b"t-im",style:[1,0,1,1,2]},
    Case{key:"replay",group:7,product:"TradingView",title:"Повтор движения",panes:b"tc-i",style:[2,1,0,1,1]},
    Case{key:"overlays",group:7,product:"Datadog",title:"Сигнал и релизы",panes:b"t--m",style:[3,0,1,0,2]},
    Case{key:"snip",group:8,product:"DataSnipper",title:"Проверка документа",panes:b"mdi-",style:[0,1,0,1,1]},
    Case{key:"match",group:8,product:"DataSnipper",title:"Пакетная сверка",panes:b"m-di",style:[1,1,0,1,1]},
    Case{key:"box",group:8,product:"Rossum",title:"Поля счёта",panes:b"dmi-",style:[1,0,1,1,2]},
    Case{key:"ink",group:9,product:"MLC Journal",title:"Запись на холсте",panes:b"g--n",style:[2,1,1,0,2]},
    Case{key:"obsidian",group:9,product:"Obsidian",title:"Связанные заметки",panes:b"g-n-",style:[0,0,1,1,2]},
    Case{key:"hepta",group:9,product:"Heptabase",title:"Общая карточка",panes:b"gm-n",style:[3,0,1,0,2]},
    Case{key:"mind",group:9,product:"Miro",title:"Ветви идеи",panes:b"g-i-",style:[2,0,0,0,2]},
    Case{key:"reroute",group:9,product:"Miro",title:"Маршрут связи",panes:b"g-if",style:[1,1,0,1,2]},
    Case{key:"elbows",group:9,product:"Excalidraw",title:"Угловые линии",panes:b"g--i",style:[0,0,1,0,2]},
    Case{key:"margin",group:9,product:"MarginNote",title:"Конспект на полях",panes:b"d-ng",style:[2,0,1,1,2]},
    Case{key:"inkbase",group:10,product:"Ink & Switch",title:"Свойства объекта",panes:b"g-if",style:[2,0,1,0,2]},
    Case{key:"sketch",group:10,product:"Ink & Switch",title:"График и схема",panes:b"gf-t",style:[2,1,0,0,2]},
    Case{key:"draw",group:10,product:"Microsoft Research",title:"Визуальные признаки",panes:b"g-nm",style:[0,0,0,1,2]},
    Case{key:"potluck",group:10,product:"Ink & Switch",title:"Значение в тексте",panes:b"f-n-",style:[2,0,1,1,2]},
    Case{key:"calca",group:10,product:"Calca",title:"Запись расчёта",panes:b"fn-i",style:[1,0,0,1,1]},
    Case{key:"desmos",group:10,product:"Desmos",title:"Параметр кривой",panes:b"f-it",style:[0,1,1,1,2]},
    Case{key:"pigment",group:11,product:"Pigment",title:"Модель бюджета",panes:b"gf-i",style:[2,1,0,1,1]},
    Case{key:"orange",group:11,product:"Orange Data Mining",title:"Выборка в графе",panes:b"gm-t",style:[0,0,1,1,2]},
    Case{key:"max",group:11,product:"Max · Cycling ’74",title:"Коммутация",panes:b"g-ft",style:[1,0,1,0,2]},
    Case{key:"wiremap",group:11,product:"tldraw",title:"Цепочка операций",panes:b"g--f",style:[2,0,1,1,2]},
    Case{key:"blueprint",group:11,product:"Unreal Engine",title:"Исполнение",panes:b"g-im",style:[1,1,0,1,2]},
];
pub(super) fn kind(c:u8)->Option<usize>{
    Some(match c{b'b'=>13,b'm'=>14,b'i'=>15,b'g'=>16,b't'=>17,b'd'=>18,b'f'=>19,b'n'=>5,b'c'=>9,_=>return None})
}
pub(crate) fn index()->Value{
    json!(CASES.iter().map(|c|json!({"key":c.key,"source":c.product,"group":GROUPS[c.group],
        "name":c.title,"command":format!("bs/work/atlas/{}",c.key),
        "panels":c.panes.map(|k|kind(k).map(|i|workshop::KINDS[i]))})).collect::<Vec<_>>())
}

impl Workshop{
    pub fn import_case(&mut self,i:usize){
        let case=&CASES[i];
        self.welcome=false;self.edit=false;self.palette=false;
        self.doc=Document{case:Some(i),style:case.style,name:case.title.into(),sizes:[25,30,31],
            dock:false,..Document::default()};
        let mut main=0;
        for (z,k) in case.panes.iter().enumerate(){
            let Some(k)=kind(*k)else{continue;};
            let id=self.add(k,z);
            if z==0{main=id;}
            if self.doc.linkable(main,id){self.doc.panel(id).unwrap().source=Some(main);}
            let p=self.doc.panel(id).unwrap();
            if k==5{p.text=format!("{} · {}\n{}",case.product,case.title,rows(case.group)[0]);}
            if k==14{
                p.name=match case.group{0=>"Позиции",1=>"Проводки",2|8=>"Поля",4=>"Остатки",5=>"Сделки",9=>"Карточки",_=>"Операции"}.into();
            }
        }
        self.select(main);
    }
    pub fn entry_owner(&self,id:Id)->Id{
        let mut at=id;
        for _ in 0..workshop::LIMIT{
            let Some(from)=self.doc.get(at).and_then(|p|p.source)else{break;};
            at=from;
        }
        at
    }
    pub fn pick_entry(&mut self,id:Id,index:usize){
        let source=self.entry_owner(id);
        self.select(id);
        if let Some(l)=self.live.get_mut(&source){l.route=index.min(5);}
    }
    pub fn object_at(&mut self,id:Id,j:usize,p:(f64,f64),commit:bool){
        let Some(l)=self.live.get_mut(&id)else{return;};
        let Some(b)=l.board.get()else{return;};
        if !pointer::inside(b,p){if commit{self.floating=None;}return;}
        let (x,y)=((p.0-b.x)/b.width,(p.1-b.y)/b.height);
        if !commit{self.floating=Some(W::Object(id,j));return;}
        self.floating=None;
        if self.doc.get(id).is_some_and(|p|p.kind==13){
            l.stage[j]=Some(((x*3.) as usize).min(2));
        }else{
            l.nodes[j]=Some([x,y]);
        }
        self.pick_entry(id,j);
    }
}

pub(super) fn rows(group:usize)->[&'static str;6]{
    match group{
        0=>["Вход","Добор","Фиксация","Комиссия","Выход","Результат"],
        1=>["Выручка","Материалы","Логистика","Комиссия","Налог","Резерв"],
        2|8=>["Номер","Дата","Поставщик","Сумма","Доставка","К оплате"],
        3=>["Эквайринг","Подписки","Поставка","Аренда","Возвраты","Доставка"],
        4=>["Рулон","Бумага","Картон","Лента","Плёнка","Тубус"],
        5=>["Тираж","Витрина","Буклеты","Выставка","Каталог","Плакаты"],
        6=>["Север","Восток","Центр","Юг","Запад","Онлайн"],
        7=>["Сборка","Релиз","Трафик","Задержка","Проверка","Откат"],
        9=>["Замысел","Источники","Эскиз","Съёмка","Монтаж","Показ"],
        10=>["Цена","Объём","Расходы","Ставка","Спрос","Прогноз"],
        _=>["Источник","Фильтр","Модель","Срез","Проверка","Выход"],
    }
}
pub(super) fn value(group:usize,j:usize)->String{
    match group{
        2|8=>["0248","12.05.26","Север","18 400","600","19 000"][j].into(),
        4=>format!("{} шт.",[412,280,132,84,66,34][j]),
        7=>format!("1{}:{:02}",j/3,j%3*20),
        9|11=>format!("№ {:02}",j+1),
        _=>format!("{} ₽",[18600,7400,13680,8630,4230,2400][j]),
    }
}
