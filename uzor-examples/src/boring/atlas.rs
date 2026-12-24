//! Editable studies indexed by the reviewed interaction-atlas keys.
//! The four positions are center / left / right / lower. They are normal dock panels.
use super::*;
use workshop::{Document,Id};

pub(crate) struct Case{
    pub key:&'static str,pub group:usize,pub title:&'static str,
    pub panes:&'static [u8;4],pub style:[usize;5],pub gap:&'static str,
}
pub(super) const GROUPS:[&str;12]=["Журнал","Учёт","Сверка","Деньги","Склад","CRM","Аналитика","События","Документы","Холст","Формулы","Графы"];
pub(crate) const CASES:[Case;67]=[
    Case{key:"episode",group:0,title:"Вход, добор и закрытие",panes:b"tmi-",style:[1,0,1,1,1],gap:"Масштаб по событию"},
    Case{key:"row",group:0,title:"Выбор сделки",panes:b"gmit",style:[2,1,0,1,2],gap:"Независимый баланс"},
    Case{key:"objects",group:0,title:"Рабочие объекты",panes:b"gm-n",style:[3,0,1,0,2],gap:"Объекты на листе"},
    Case{key:"units",group:0,title:"Единицы измерения",panes:b"m-if",style:[0,1,0,1,1],gap:"Диапазон и единицы"},
    Case{key:"line",group:0,title:"Спрос и выручка",panes:b"f-it",style:[2,0,1,0,2],gap:"Переход между листами"},
    Case{key:"garden",group:0,title:"Полевые записи",panes:b"g-n-",style:[3,0,1,0,2],gap:"Правка месяца с отменой"},
    Case{key:"ledger",group:1,title:"Обороты счёта",panes:b"m-di",style:[0,1,0,1,1],gap:"Сортировка журнала"},
    Case{key:"cash",group:1,title:"План движения денег",panes:b"t-if",style:[1,0,1,1,2],gap:"Возврат к платежу"},
    Case{key:"trace",group:1,title:"Путь до операции",panes:b"g-id",style:[2,1,0,0,2],gap:"Трасса к поставке"},
    Case{key:"formula",group:1,title:"Формула из проводок",panes:b"f-mi",style:[0,1,0,1,1],gap:"Состав знаменателя"},
    Case{key:"public",group:1,title:"Годовая форма",panes:b"d-m-",style:[1,0,0,1,2],gap:"Смена организации"},
    Case{key:"touch",group:1,title:"Мобильный разбор",panes:b"m-i-",style:[2,0,1,1,2],gap:"Импорт внешней книги"},
    Case{key:"audit",group:2,title:"Сверка итогов",panes:b"m-dt",style:[0,1,0,1,1],gap:"Обратный расчёт"},
    Case{key:"source",group:2,title:"Основание суммы",panes:b"d-mi",style:[1,1,0,1,1],gap:"Связь с номером страницы"},
    Case{key:"conflict",group:2,title:"Сравнение версий",panes:b"m-dn",style:[0,0,0,0,1],gap:"Сравнение версий"},
    Case{key:"ocr",group:2,title:"Проверка полей",panes:b"dmi-",style:[2,0,1,1,2],gap:"Отбор сомнительных"},
    Case{key:"account-card",group:3,title:"Карточка счёта",panes:b"m-id",style:[0,1,0,1,1],gap:"Группировка по счёту"},
    Case{key:"bank-match",group:3,title:"Сверка банка",panes:b"mi-d",style:[1,1,0,1,2],gap:"Подбор соответствия"},
    Case{key:"bank",group:3,title:"Денежный поток",panes:b"t-im",style:[3,0,1,0,2],gap:"Исключение категории"},
    Case{key:"daily-payments",group:3,title:"Платежи по дням",panes:b"t--m",style:[2,0,1,1,2],gap:"Настройка групп"},
    Case{key:"payment-details",group:3,title:"Реквизиты платежа",panes:b"m-i-",style:[1,0,0,1,1],gap:"Боковая подсказка"},
    Case{key:"mini",group:3,title:"Динамика расходов",panes:b"m-ft",style:[0,0,1,1,1],gap:"Импорт выписки"},
    Case{key:"report",group:3,title:"Срезы отчёта",panes:b"tm-i",style:[1,1,0,1,1],gap:"Правило распределения"},
    Case{key:"construct",group:3,title:"Сборка отчёта",panes:b"fm-t",style:[2,1,0,0,2],gap:"Добавление блока"},
    Case{key:"stock-detail",group:4,title:"Партии на складе",panes:b"m-ig",style:[1,0,1,1,2],gap:"Партии и группировка"},
    Case{key:"stock-sale",group:4,title:"Касса магазина",panes:b"f-mi",style:[1,1,0,1,1],gap:"Выбор склада"},
    Case{key:"stock-move",group:4,title:"История движений",panes:b"tmi-",style:[0,1,0,1,1],gap:"Две локации"},
    Case{key:"stock-log",group:4,title:"Регистр остатков",panes:b"m-it",style:[0,0,0,1,1],gap:"Накопительный остаток"},
    Case{key:"queue",group:5,title:"Доска сделок",panes:b"b-i-",style:[2,0,1,1,2],gap:"Групповое выделение"},
    Case{key:"pipeline",group:5,title:"Связанные воронки",panes:b"bg-i",style:[1,1,0,0,2],gap:"Переход между воронками"},
    Case{key:"move",group:5,title:"Смена стадии",panes:b"b--t",style:[3,0,1,0,2],gap:"Смена воронки"},
    Case{key:"detail",group:5,title:"История сделки",panes:b"m-it",style:[1,0,1,1,1],gap:"Перенос полей"},
    Case{key:"crmview",group:5,title:"Срез воронки",panes:b"tb-i",style:[2,1,0,1,2],gap:"Настройка осей"},
    Case{key:"link",group:6,title:"Таблица и связи",panes:b"m-ig",style:[0,0,0,1,1],gap:"Связь двух таблиц"},
    Case{key:"linked-mark",group:6,title:"Выбор сегмента",panes:b"tm-i",style:[1,1,0,1,1],gap:"Перестановка отделов"},
    Case{key:"cross",group:6,title:"Сравнение долей",panes:b"m-ti",style:[1,0,1,1,2],gap:"Общая подсветка карты"},
    Case{key:"range",group:6,title:"Карта и отчёт",panes:b"g-mt",style:[2,0,1,0,2],gap:"Регион и категория"},
    Case{key:"drill-down",group:6,title:"Детализация",panes:b"m-in",style:[0,0,0,1,2],gap:"Меню детализации"},
    Case{key:"bi-config",group:6,title:"Источник фильтра",panes:b"t-im",style:[1,1,0,1,2],gap:"Настройка фильтра"},
    Case{key:"expand",group:7,title:"Раскрытие сети",panes:b"g-i-",style:[1,0,1,0,2],gap:"Раскрытие соседей"},
    Case{key:"path",group:7,title:"Поиск маршрута",panes:b"gmi-",style:[2,1,1,1,2],gap:"Кратчайший путь"},
    Case{key:"timeline",group:7,title:"Сеть по датам",panes:b"g-it",style:[2,0,1,0,2],gap:"Выбор интервала"},
    Case{key:"dual",group:7,title:"Сеть и события",panes:b"g-mt",style:[3,1,0,1,2],gap:"Три проекции"},
    Case{key:"events",group:7,title:"Аннотации",panes:b"t-im",style:[1,0,1,1,2],gap:"Произвольный текст события"},
    Case{key:"replay",group:7,title:"Повтор движения",panes:b"tc-i",style:[2,1,0,1,1],gap:"Скорость повтора"},
    Case{key:"overlays",group:7,title:"Сигнал и релизы",panes:b"t--m",style:[3,0,1,0,2],gap:"Слой изменений"},
    Case{key:"field-pair",group:8,title:"Проверка документа",panes:b"m-d-",style:[2,0,1,1,2],gap:"Пакетный импорт"},
    Case{key:"match",group:8,title:"Пакетная сверка",panes:b"m-di",style:[1,1,0,1,1],gap:"Правила сопоставления"},
    Case{key:"box",group:8,title:"Поля счёта",panes:b"dmi-",style:[1,0,1,1,2],gap:"Варианты чтения"},
    Case{key:"ink",group:9,title:"Запись на холсте",panes:b"g--n",style:[2,1,1,0,2],gap:"Перо и привязка"},
    Case{key:"note-map",group:9,title:"Связанные заметки",panes:b"g-n-",style:[0,0,1,1,2],gap:"Локальная карта"},
    Case{key:"shared-note",group:9,title:"Общая карточка",panes:b"gm-n",style:[3,0,1,0,2],gap:"Общий экземпляр"},
    Case{key:"mind",group:9,title:"Ветви идеи",panes:b"g-i-",style:[2,0,0,0,2],gap:"Совместная правка"},
    Case{key:"reroute",group:9,title:"Маршрут связи",panes:b"g-if",style:[1,1,0,1,2],gap:"Обход препятствий и произвольные порты"},
    Case{key:"elbows",group:9,title:"Угловые линии",panes:b"g--i",style:[0,0,1,0,2],gap:"Обход препятствий"},
    Case{key:"margin",group:9,title:"Конспект на полях",panes:b"d-ng",style:[2,0,1,1,2],gap:"Рукописные пометки"},
    Case{key:"object-properties",group:10,title:"Свойства объекта",panes:b"g-if",style:[2,0,1,0,2],gap:"Свойства фигуры"},
    Case{key:"sketch",group:10,title:"График и схема",panes:b"gf-t",style:[2,1,0,0,2],gap:"Рисование кривой"},
    Case{key:"draw",group:10,title:"Визуальные признаки",panes:b"g-nm",style:[0,0,0,1,2],gap:"Ввод пером"},
    Case{key:"inline-value",group:10,title:"Значение в тексте",panes:b"f-i-",style:[2,0,1,1,2],gap:"Поиск по единицам измерения"},
    Case{key:"notebook",group:10,title:"Запись расчёта",panes:b"fn-i",style:[1,0,0,1,1],gap:"Обратное решение"},
    Case{key:"slope",group:10,title:"Параметр кривой",panes:b"pf--",style:[2,0,1,1,2],gap:"Несколько выражений"},
    Case{key:"budget-model",group:11,title:"Модель бюджета",panes:b"gf-i",style:[2,1,0,1,1],gap:"Связь с показателем"},
    Case{key:"subset",group:11,title:"Выборка в графе",panes:b"gm-t",style:[0,0,1,1,2],gap:"Два выхода выборки"},
    Case{key:"patching",group:11,title:"Коммутация",panes:b"g-ft",style:[1,0,1,0,2],gap:"Групповой перенос"},
    Case{key:"ports",group:11,title:"Цепочка операций",panes:b"g--f",style:[2,0,1,1,2],gap:"Подключение портов"},
    Case{key:"execution",group:11,title:"Исполнение",panes:b"g-im",style:[1,1,0,1,2],gap:"Произвольные программы"},
];

// Support old saves without carrying private source labels in the public catalogue.
// These checksums only identify historical recipe literals. They are not security checks.
fn fingerprint(text:&str)->u64{
    text.bytes().fold(0xcbf29ce484222325,|h,b|(h^u64::from(b)).wrapping_mul(0x100000001b3))
}
pub(super) fn migrate(doc:&mut Value){
    let Some(key)=doc["study"].as_str() else{return};
    let current=match fingerprint(key){
        0x1a08aa1921ca5caf => "account-card",
        0x5d7782b49bb7bcd4 => "bank-match",
        0xe3d864f41baa37aa => "daily-payments",
        0xefa0da18b0f8b977 => "payment-details",
        0x81d4d1917795689 => "drill-down",
        0x5879b818ec9d03c5 => "field-pair",
        0xcde4186e787bc390 => "note-map",
        0xf6f2ba461e89fac9 => "shared-note",
        0x638d9b589498fe52 => "object-properties",
        0x9a5d43eb20aaafad => "inline-value",
        0xf0f5243a9d72262f => "notebook",
        0xddbb3577c1c21544 => "slope",
        0x4335e960fe66e973 => "budget-model",
        0xa6dd3abcdd8405eb => "subset",
        0x80f5119176d1ff9 => "patching",
        0x830d55872a468f4e => "ports",
        0xe7f2a8fdb358e5e0 => "execution",
        _=>key,
    };
    let Some(c)=CASES.iter().find(|c|c.key==current) else{return};
    if key!=c.key{doc["study"]=json!(c.key);}
    if let Some(panels)=doc.get_mut("panels").and_then(Value::as_array_mut){
        for panel in panels.iter_mut().filter(|p|p["kind"]=="note"){
            let Some((head,body))=panel["text"].as_str().and_then(|s|s.split_once('\n')) else{continue};
            let generated=match fingerprint(head){
                0xe9b9a55cd79df297 => "objects",
                0x14787e5dfd298035 => "garden",
                0x429a212f84aefc14 => "conflict",
                0x72d0a09873fad1a7 => "drill-down",
                0xcd6aec78d84799ce => "ink",
                0x1263f0e0be181ced => "note-map",
                0x2a732fab0b0954fa => "shared-note",
                0x2ff3e175f72bcfa1 => "margin",
                0x4ff2b344df99ec9e => "draw",
                0x20443788de33a6ed => "inline-value",
                0xd5dda627bbeca7dd => "notebook",
                _=>continue,
            };
            if c.key==generated{panel["text"]=json!(format!("{}\n{body}",c.title));}
        }
    }
}
impl Case{
    pub fn exercise(&self)->&'static str{
        match self.key{
            "touch"=>"Сценарий и расшифровка","mind"=>"Управление ветвями","reroute"=>"Вставка в связь","execution"=>"Узел и инспектор",
            "mini"=>"Тренд в строке","events"=>"Аннотация на оси","inline-value"=>"Вычисления в тексте",
            "daily-payments"=>"График над выпиской","field-pair"=>"Проверка полей","slope"=>"Наклон прямой",
            _=>match self.panes[0]{
                b'b'=>"Перенос карточек", b'g'=>"Связи узлов", b't'=>"Прокрутка времени",
                b'd'=>"Поля документа", b'f'=>"Параметр формулы", _=>"Выбор записи",
            }
        }
    }
}
pub(super) fn kind(c:u8)->Option<usize>{
    Some(match c{b'b'=>13,b'm'=>14,b'i'=>15,b'g'=>16,b't'=>17,b'd'=>18,b'f'=>19,b'p'=>20,b'n'=>5,b'c'=>9,_=>return None})
}
pub(crate) fn index()->Value{
    json!(CASES.iter().map(|c|json!({"key":c.key,"exercise":c.exercise(),"gap":c.gap,
        "status":if super::collection::sample(c.key).is_some(){"partial"}else{"sketch"},"group":GROUPS[c.group],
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
            if k==19&&self.doc.get(main).is_some_and(|p|p.kind==20){self.doc.panel(main).unwrap().source=Some(id);}
            else if self.doc.linkable(main,id){self.doc.panel(id).unwrap().source=Some(main);}
            let p=self.doc.panel(id).unwrap();
            if k==5{p.text=format!("{}\n{}",case.title,rows(case.group)[0]);}
            if k==14{
                p.name=match case.group{0=>"Позиции",1=>"Проводки",2|8=>"Поля",4=>"Остатки",5=>"Сделки",9=>"Карточки",_=>"Операции"}.into();
            }
        }
        let parts:&[&str]=match case.key{
            "touch"=>&["Сценарий","Условия"],"mind"=>&["Карта","Ветка"],
            "reroute"=>&["Полотно","Выбор","Связи"],
            "execution"=>&["Схема","Свойства","Дерево"],
            "mini"=>&["Статьи","Тренд","По месяцам"],
            "events"=>&["Запросы к серверу","Аннотация","Журнал событий"],
            "inline-value"=>&["Запись","Расчёт"],
            _=>&[],
        };
        for (p,name) in self.doc.panels.iter_mut().zip(parts){p.name=(*name).into();}
        match case.key{
            "field-pair"=>self.doc.sizes[1]=38,
            "daily-payments"=>self.doc.sizes[2]=38,
            "slope"=>self.doc.sizes[0]=33,
            "queue"=>self.doc.sizes[1]=23,
            _=>{}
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
pub(super) const AMOUNTS:[i32;6]=[18600,7400,13680,8630,4230,2400];
pub(super) fn value(group:usize,j:usize)->String{
    match group{
        2|8=>["0248","12.05.26","Север","18 400","600","19 000"][j].into(),
        4=>format!("{} шт.",[412,280,132,84,66,34][j]),
        7=>format!("1{}:{:02}",j/3,j%3*20),
        9|11=>format!("№ {:02}",j+1),
        _=>format!("{} ₽",AMOUNTS[j]),
    }
}
