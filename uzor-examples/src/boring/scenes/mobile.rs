use super::*;
use paint::*;

const TEXT:&str="#102f39";
const LINE:&str="#dbe7e4";
const TINT:&str="#dff5ee";
const ROWS:[&str;3]=["Цена продажи","Цена закупки","Сбор долга"];

impl Calculation{
    // One small workbook with a fixed quantity. The denominator is revenue.
    fn amounts(&self)->[i32;2]{
        let [a,b,c]=self.inputs;
        let revenue=20000+200*a;
        [revenue-30000-300*b+100*c,revenue]
    }
    fn rate(&self)->f64{
        let [cash,sales]=self.amounts();
        cash as f64*100./sales as f64
    }
    pub(super) fn ratio(&self)->String{format!("{} %",num(self.rate()))}
    pub(super) fn snapshot(&self)->Value{
        json!({"inputs":self.inputs,"values":self.amounts(),"percent":self.rate(),"pages":self.pages,
            "formula":self.formula,"thousands":self.thousands,"scroll":self.scroll})
    }
    pub(super) fn show(&mut self,n:usize){
        if n<3{self.pages.clear();}
        if n>0&&self.pages.last()!=Some(&n){self.pages.push(n);}
        self.scroll=0.;
    }
    pub(super) fn change(&mut self,op:Op){
        match op{
            Bump(i,up)=>self.inputs[i]=(self.inputs[i]+if up{5}else{-5}).clamp(if i==2{0}else{-50},if i==2{100}else{50}),
            Page(i)=>self.show(i),Detail(i)=>self.show([3,4,1,0,2][i]),
            Unit=>self.thousands=!self.thousands,Formula=>self.formula=!self.formula,
            More|Less=>self.change(Bump(0,op==More)),
            _=>{}
        }
    }
    fn money(&self,v:i32)->String{
        if self.thousands{return num(v as f64/1000.)}
        let a=v.abs();
        let sign=if v<0{"−"}else{""};
        if a<1000{format!("{sign}{a}")}else{format!("{sign}{} {:03}",a/1000,a%1000)}
    }
}
fn num(v:f64)->String{
    let t=format!("{v:.1}");
    t.trim_end_matches(".0").replace('.',",").replace('-',"−")
}
fn options(d:&mut Draw<'_>,c:&Calculation,b:Rect){
    let (x,y,w)=(b.x,b.y,b.width);
    d.label("Условия сделки",x,y+17.,17,TEXT);
    link(d,Expand,Rect::new(b.right()-97.,y,97.,34.),"Подробнее",MINT);
    for (i,t) in ROWS.iter().enumerate(){
        let cy=y+57.+44.*i as f64;
        let val=c.inputs[i];
        let pad=(w*0.32).min(149.);
        d.label(t,x,cy,if w<343.{12}else{13},TEXT);
        let track=Rect::new(x+pad+35.,cy-18.,(w-pad-124.).max(32.),36.);
        let frac=if i==2{val}else{val+50} as f64/100.;
        for up in [false,true]{
            let u=if up{track.right()+4.}else{track.x-35.};
            let bg=if hit(d,Bump(i,up),Rect::new(u,cy-19.,31.,38.)){TINT}else{"#f1f7f5"};
            d.rect(bg,u+2.,cy-14.,27.,28.,5.);
            d.mid(if up{"+"}else{"−"},u+15.,cy,19,TEXT);
        }
        let hot=hit(d,Track(i),track);
        d.rect("#bad3cc",track.x,cy-1.,track.width,3.,1.);
        for tick in 0..=8{d.rect("#91b7af",track.x+track.width*tick as f64/8.,cy-3.,1.5,6.,0.);}
        let u=track.x+frac*track.width;
        if hot{d.dot("#00887e22",u,cy,14.);}
        d.dot(MINT,u,cy,7.);d.dot(WHITE,u,cy,3.2);
        d.end(&format!("{val} %"),b.right(),cy,13,MINT);
    }
    if w>342.{d.label("Объём продаж фиксирован. Оплата погашает остаток долга.",x,y+183.,12,GREY);}
}
fn summary(d:&mut Draw<'_>,s:&State,b:Rect){
    let c=&s.calc;
    let (x,y,w)=(b.x,b.y,b.width);
    let z=b.right();
    d.label("Денежная маржа",x,y+23.,if w<328.{16}else{19},TEXT);
    for (op,t,u,ww,on) in [(Unit,if c.thousands{"тыс."}else{"₽"},z-86.,47.,c.thousands),(Formula,"ƒx",z-35.,35.,c.formula)]{
        let r=Rect::new(u,y+8.,ww,30.);
        flat(d,r,if on{TEXT}else{"#eff5f3"},4.);
        link(d,op,r,t,if on{WHITE}else{TEXT});
    }
    let delta=c.rate()+50.;
    let figures=[("Факт","−50 %".into()),("Сценарий",c.ratio()),("Изменение",format!("{} п.п.",num(delta)))];
    for (i,(t,v)) in figures.iter().enumerate(){
        let u=x+i as f64*w/3.;
        d.label(t,u,y+57.,12,GREY);
        d.label(v,u,y+85.,if w<323.{16}else{19},[TEXT,MINT,GREY][i]);
    }
    let band=Rect::new(x,y+114.,w,119.);
    flat(d,band,"#edf6f3",4.);
    let hot=hit(d,Node(0),band);
    let v=c.amounts();
    if s.skin==0{
        d.rect(if hot{"#bdebdc"}else{"#d5eee6"},x+6.,y+118.,w-12.,52.,5.);
    }else{
        face(d,s,Rect::new(x+6.,y+118.,w-12.,27.),"Денежная маржа",MINT);
    }
    d.mid(&format!("Текущий денежный поток    {}",c.money(v[0])),b.center_x(),
        y+if s.skin==0{144.}else{159.},if w<332.||s.skin!=0{14}else{17},MINT);
    d.rect(TEXT,x+6.,y+174.,w-12.,1.5,0.);
    d.mid(&format!("Выручка    {}",c.money(v[1])),b.center_x(),y+203.,17,TEXT);
    d.label(if c.formula{"Поток / Выручка × 100 %"}else{"Отношение сальдо денежных потоков"},x+2.,y+249.,13,GREY);
    d.label(if c.formula{"Поток = Продажи − Закупки + Оплата долга"}else{"к выручке периода."},x+2.,y+267.,12,GREY);
    d.label(if c.thousands{"Состав   /   тыс."}else{"Состав   /   ₽"},x,y+311.,12,GREY);
    let split=z-(w*0.31).max(86.);
    d.end("Факт",split,y+311.,12,GREY);
    d.end("Сценарий",z-14.,y+311.,12,GREY);
    for (i,name) in ["Текущий денежный поток","Выручка"].iter().enumerate(){
        let row=Rect::new(x-4.,y+326.+49.*i as f64,w+8.,49.);
        let hot=hit(d,Detail(i),row);
        if i==0||hot{flat(d,row,TINT,0.);d.rect(MINT,x-4.,row.y,3.,49.,0.);}
        fitted(d,name,x+3.,row.center_y(),split-x-69.,12,TEXT);
        d.end(&c.money([-10000,20000][i]),split,row.center_y(),14,TEXT);
        d.end(&c.money(v[i]),z-14.,row.center_y(),14,GREY);
        d.end("›",z+1.,row.center_y(),17,MINT);
    }
    d.rect(LINE,x,y+424.,w,1.,0.);
}
fn drill(d:&mut Draw<'_>,c:&Calculation,b:Rect,page:usize){
    let (x,y,w)=(b.x,b.y,b.width);
    link(d,Back,Rect::new(x,y+6.,74.,38.),"‹  Назад",MINT);
    let names=["Расчёт","Показатели","Источники","Текущий денежный поток","Выручка"];
    d.label(names[page],x,y+80.,19,TEXT);
    let [cash,sales]=c.amounts();
    let rows=match page{
        1=>vec![("Маржа",c.ratio(),0),("Денежный поток",c.money(cash),3),("Выручка",c.money(sales),4)],
        2|3=>vec![("Продажи",c.money(sales),4),("Закупки",c.money(-30000-300*c.inputs[1]),9),
            ("Погашение",c.money(c.inputs[2]*100),9),("Сальдо",c.money(cash),9)],
        _=>vec![("Продано","100 шт.".into(),9),("Цена единицы",format!("{} ₽",sales/100),9),("Выручка",c.money(sales),9)],
    };
    for (i,(t,v,next)) in rows.into_iter().enumerate(){
        let cy=y+128.+56.*i as f64;
        if next!=9{
            if hit(d,Choose(next),Rect::new(x,cy-26.,w,52.)){d.rect(TINT,x,cy-26.,w,52.,4.);}
            d.end("›",b.right()-2.,cy,17,MINT);
        }
        d.label(t,x+5.,cy,15,TEXT);
        d.end(&v,b.right()-23.,cy,16,MINT);
        d.rect(LINE,x,cy+27.,w,1.,0.);
    }
}
pub(super) fn book(d:&mut Draw<'_>,s:&State,r:Rect,l:&mut Layout,editor:bool){
    let c=&s.calc;
    let page=c.pages.last().copied().unwrap_or(0);
    let (x,y,w)=(r.x,r.y,r.width);
    let wide=w>=706.;
    flat(d,r,WHITE,0.);
    wash(d,Rect::new(x,y,w,38.),0.,if s.glass{"#6e9aab"}else{TEXT},TEXT);
    d.label("Локальная книга · Учебный пример",x+11.,y+19.,11,WHITE);
    link(d,if page>0{Page(0)}else{Page(2)},Rect::new(r.right()-98.,y+1.,94.,36.),
        if page>0{"К расчёту"}else{"К данным"},WHITE);
    let cols=["Показатели","Расчёт","Источники"];
    d.rect(LINE,x,y+80.,w,1.,0.);
    d.rect(TINT,x,y+38.,84.,42.,0.);
    d.rect(MINT,x,y+78.,84.,3.,0.);
    d.mid("Книга",x+42.,y+59.,13,MINT);
    d.mid("Сценарий",r.center_x(),y+59.,15,GREY);
    link(d,Reset,Rect::new(r.right()-89.,y+41.,86.,36.),"Сбросить",MINT);
    for (i,t) in cols.iter().enumerate(){
        let b=Rect::new(x+w*i as f64/3.,y+81.,w/3.,38.);
        let n=[1,0,2][i];
        let hot=hit(d,Detail(2+i),b);
        if n==page||hot{flat(d,b,TINT,0.);d.rect(MINT,b.x,b.bottom()-3.,b.width,3.,0.);}
        d.mid(t,b.center_x(),b.center_y(),if w<332.{11}else{14},if page==n{MINT}else{GREY});
    }
    let view=Rect::new(x,y+119.,w,r.height-119.-if editor{0.}else{60.});
    l.canvas=abs(d,view);
    let long=if page==0{439.}else{347.};
    l.scroll=(long+if wide||editor{14.}else{205.}-view.height).max(0.);
    clipped(d,view,|d|{
        let start=d.hits.len();
        let b=Rect::new(x+12.,view.y-c.scroll.min(l.scroll),if wide&&!editor{w*0.55-24.}else{w-24.},long);
        if page==0{summary(d,s,b);}else{drill(d,c,b,page);}
        if !editor{
            let dest=if wide{
                d.rect(LINE,x+w*0.55,view.y,1.,view.height,0.);
                Rect::new(x+w*0.55+18.,b.y+12.,w*0.45-36.,205.)
            }else{Rect::new(b.x,b.bottom()+4.,b.width,205.)};
            options(d,c,dest);
        }
        if l.scroll>0.{backdrop(d,view,start);}
    });
    if l.scroll>0.&&view.height>24.{
        let grip=view.height*view.height/(view.height+l.scroll);
        let y=view.y+(view.height-grip)*c.scroll.min(l.scroll)/l.scroll;
        d.rect("#51797470",r.right()-4.,y,3.,grip,1.5);
    }
    let bw=(w-36.).min(344.);
    let bar=Rect::new(r.center_x()-bw/2.,r.bottom()-59.,bw,47.);
    shadow(d,bar,23.);
    wash(d,bar,23.,"#f1faf8ea","#d6ece6ec");
    if !editor{
        link(d,if page>0{Home}else{Choose(1)},Rect::new(bar.x+8.,bar.y+4.,bw*0.31,39.),
            if page>0{"В начало"}else{"Показатели"},TEXT);
        let area=Rect::new(bar.x+bw*0.36,bar.y+5.,bw*0.37,37.);
        flat(d,area,MINT,19.);link(d,Pin,area,"Условия",WHITE);
    }
    menu(d,l,Rect::new(bar.right()-58.,bar.y+3.,46.,41.),TEXT);
}
pub(super) fn inspector(d:&mut Draw<'_>,s:&State,r:Rect){
    let c=&s.calc;
    d.label("Денежная маржа",r.x,r.y+12.,15,GREY);
    d.label(&c.ratio(),r.x,r.y+48.,30,MINT);
    for (i,t) in ROWS.iter().enumerate(){
        let y=r.y+92.+33.*i as f64;
        d.label(t,r.x,y,13,TEXT);
        d.end(&format!("{} %",c.inputs[i]),r.right(),y,14,MINT);
        d.rect(LINE,r.x,y+17.,r.width,1.,0.);
    }
    d.label("Цена продажи",r.x,r.y+206.,13,GREY);
    for (op,t,u) in [(Less,"−",r.right()-81.),(More,"+",r.right()-39.)]{
        let b=Rect::new(u,r.y+189.,38.,35.);
        flat(d,b,TINT,6.);link(d,op,b,t,MINT);
    }
    if r.height>450.{
        let [income,revenue]=c.amounts();
        d.label("Из чего складывается результат",r.x,r.y+266.,14,TEXT);
        for (i,(t,v)) in [("Выручка",revenue),("Закупки",-30000-300*c.inputs[1]),("Оплата долга",100*c.inputs[2]),("Сальдо",income)].into_iter().enumerate(){
            let y=r.y+311.+i as f64*49.;
            d.label(t,r.x,y,13,GREY);d.end(&c.money(v),r.right(),y,13,TEXT);
            d.rect(LINE,r.x,y+15.,r.width,4.,2.);
            d.rect(if v>=0{MINT}else{"#db8162"},r.x,y+15.,r.width*(v.abs() as f64/45000.).min(1.),4.,2.);
        }
    }
}
