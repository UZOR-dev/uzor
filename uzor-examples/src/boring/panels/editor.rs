//! Development controls stay outside the panel. Toggle with F6.
use super::*;
use super::paint::{button,hit,label};
use Op::*;

const HEAD:[&str;8]=["Панель","Размер","Место","Заголовок","Команды","Граница","Обтекание","Когда видны"];
const NAMES:[&[&str];7]=[
    &["Обычный","Мини","Расширенный","Полный"],
    &["По месту","Холст","Слева","Справа","Нижний док","Окно","У курсора","Модальный"],
    &["Нет","Текст","Чип","Вкладка","Ручка"],
    &["Нет","Сверху","В заголовке","Снизу","Лента слева","Общие","Поверх снизу","Поверх сверху"],
    &["Нет","Линия","Рамка","Остров","Тень"],
    &["Из рецепта","Слева","Справа","Отключить"],
    &["Всегда","В фокусе","При наведении","Фокус или курсор"],
];
impl Boring{
    pub(super) fn surface_editor(&self,d:&mut Draw<'_>,bar:Rect,world:Rect){
        let Some(t)=self.focused_target()else{return};
        let doc=&self.work.doc;
        let spec=json!(doc.face(t).unwrap_or_default());
        let keys=targets(doc);
        let mut current=[0;8];
        current[0]=keys.iter().position(|v|*v==t).unwrap_or(0);
        for (i,values) in axes().iter().enumerate(){
            current[i+1]=values.as_array().unwrap().iter().position(|v|v==&spec[AXES[i]]).unwrap_or(0);
        }
        let name=|i:usize,j:usize|if i==0{keys[j].title(doc)}else{NAMES[i-1][j]};
        let cols=if bar.width>=865.{8}else if bar.width>=485.{5}else{3};
        let w=if cols==8{(bar.width-107.)/8.}else{(bar.width-8.)/cols as f64};
        let field=|i:usize|Rect::new(bar.x+4.+(i%cols) as f64*w,bar.y+2.+(i/cols) as f64*41.,w,41.);
        d.rect("#212124",bar.x,bar.y,bar.width,bar.height,0.);
        d.rect("#3a3b3e",bar.x,bar.bottom()-1.,bar.width,1.,0.);
        for i in 0..8{
            let r=field(i);
            let hot=hit(d,t,Menu(i),r);
            let on=self.panels.menu==Some(i);
            if hot||on{d.rect(if on{"#263f3b"}else{"#323135"},r.x,r.y,r.width,40.,6.);}
            let head=label(d,HEAD[i],r.width-12.,10);
            d.label(&head,r.x+8.,r.y+10.,10,"#acaeb5");
            let v=label(d,name(i,current[i]),r.width-29.,13);
            d.label(&v,r.x+8.,r.y+27.,13,if on||i==0{"#80e2c9"}else{"#f0eff0"});
            let (x,y)=(r.right()-11.,r.y+26.);
            d.path("#999c9f",&[(x-3.,y-2.),(x,y+1.),(x+3.,y-2.)],1.2);
        }
        let end=if cols==8{Rect::new(bar.right()-102.,bar.y+5.,99.,34.)}else{field(8)};
        let reset=if end.width>85.{"Сброс"}else{"↺"};
        button(d,t,Defaults,Rect::new(end.x,end.y,end.width-31.,end.height),reset,false);
        button(d,t,ToggleEditor,Rect::new(end.right()-31.,end.y,30.,end.height),"×",false);
        let Some(i)=self.panels.menu.filter(|&i|i<8)else{return};
        let count=if i==0{keys.len()}else{NAMES[i-1].len()};
        let base=field(i);
        let available=world.bottom()-base.bottom()-14.;
        if available<25.{return}
        let rows=count.min((available/30.).max(1.) as usize);
        let cols=count.div_ceil(rows);
        let width=(if i==0{227.}else{166.}*cols as f64).min(bar.width-8.);
        let cw=width/cols as f64;
        let ch=(available/rows as f64).min(35.);
        let x=base.x.min(bar.right()-width-4.);
        let y=base.bottom()+2.;
        d.hits.clear();
        hit(d,t,Cancel,Rect::new(bar.x,bar.y,bar.width,world.bottom()-bar.y));
        d.rect("#0000004b",x-3.,y+4.,width+6.,ch*rows as f64+10.,10.);
        d.rect("#505157",x,y,width,ch*rows as f64+8.,8.);
        d.rect("#252629",x+1.,y+1.,width-2.,ch*rows as f64+6.,7.);
        for j in 0..count{
            let r=Rect::new(x+(j/rows) as f64*cw+4.,y+(j%rows) as f64*ch+4.,cw-8.,ch);
            button(d,t,Choose(i,j),r,name(i,j),j==current[i]);
        }
    }
}
