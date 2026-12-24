//! Cash-flow lines and totals share one six-month series across every view.
use super::*;
use paint::*;

const MONTHS:[&str;6]=["июл","авг","сен","окт","ноя","дек"];
const ROWS:[&str;16]=["Операционный поток","Поступления","Выплаты","Инвестиции","Поступления",
    "Выплаты","Финансирование","Поступления","Выплаты","Перемещения","Списания","Зачисления",
    "Общий поток","Остаток на конец","Расчётный счёт","Резерв"];
pub(super) const COUNT:usize=ROWS.len();
pub(super) fn parent(i:usize)->usize{match i{0..=2=>0,3..=5=>3,6..=8=>6,9..=11=>9,12=>12,_=>13}}
pub(super) fn value(i:usize,j:usize)->i32{
    match i{
        0|3|6|9=>value(i+1,j)+value(i+2,j),
        1=>[2029500,1064500,2335000,860000,1285300,1458800][j],
        2=>-[712430,1082306,948797,1159982,921800,1267500][j],
        4=>[0,0,0,0,46000,105000][j],
        5=>-[0,175000,0,0,92000,0][j],
        7=>[0,0,0,0,0,248000][j],
        8=>-[128460,128460,128460,128460,0,0][j],
        10=>-value(11,j),11=>[0,0,250000,75000,0,48000][j],
        12=>value(0,j)+value(3,j)+value(6,j),
        13=>1493790+(0..=j).map(|p|value(12,p)).sum::<i32>(),
        14=>value(13,j)-value(15,j),
        _=>[520000,520000,770000,845000,845000,893000][j],
    }
}
fn number(v:i32)->String{
    let n=v.abs();
    let mut t=if n>=1000000{format!("{} {:03} {:03}",n/1000000,n/1000%1000,n%1000)}
        else if n>=1000{format!("{} {:03}",n/1000,n%1000)}else{n.to_string()};
    if v<0{t.insert(0,'−');}
    t
}
fn chart(d:&mut Draw<'_>,r:Rect,row:usize,p:Option<usize>,large:bool){
    let series:[i32;6]=std::array::from_fn(|j|value(row,j));
    let lo=*series.iter().min().unwrap() as f64;
    let hi=*series.iter().max().unwrap() as f64;
    let line:Vec<_>=series.iter().enumerate().map(|(i,&v)|
        (r.x+i as f64*r.width/5.,if lo==hi{r.center_y()}else{r.bottom()-(v as f64-lo)*r.height/(hi-lo)})).collect();
    if large{
        for j in 0..4{d.rect(RULE,r.x,r.y+r.height*j as f64/3.,r.width,1.,0.);}
        for (i,(x,_)) in line.iter().enumerate(){d.mid(MONTHS[i],*x,r.bottom()+16.,11,DIM);}
        let mut area=line.clone();area.extend([(r.right(),r.bottom()),(r.x,r.bottom())]);
        d.path("#00a7bb19",&area,0.);
    }
    d.path(if large{AQUA}else{"#08a5bf"},&line,if large{2.1}else{1.35});
    if let Some(i)=p{
        let (x,y)=line[i];
        if large{d.rect(AQUA,x,r.y,1.,r.height,0.);}
        d.dot(PAPER,x,y,if large{5.}else{3.});
        d.dot(AQUA,x,y,if large{3.6}else{2.2});
    }else{d.dot(AQUA,r.right(),line[5].1,1.4);}
}
pub(super) fn preview(d:&mut Draw<'_>,b:Rect,s:&Model,row:usize){
    d.label(ROWS[row],b.x,b.y+7.,12,INK);
    chart(d,Rect::new(b.x,b.y+26.,b.width,19.),row,Some(s.period),false);
}

pub(super) fn display(d:&mut Draw<'_>,r:Rect,s:&Model){
    let (mut x,y,w,h)=(r.x,r.y,r.width,r.height);
    let narrow=w<605.;
    let rail=if w>=984.{44.}else{0.};
    let side=if s.filters&&w>=940.&&h>=270.{150.}else{0.};
    let top=if h<390.{32.}else{41.};
    let head=if h<390.{0.}else{44.};
    d.rect(PAPER,x,y,w,h,0.);
    d.rect("#304659",x,y,w,top,0.);
    if rail>0.{
        d.rect("#32495c",x,y,rail,h,0.);
        d.rect("#0d94a6",x,y,rail,top,0.);
        for (i,v) in [5.,10.,15.].iter().enumerate(){d.rect(PAPER,x+14.+i as f64*6.,y+top/2.+7.-v,3.,*v,0.);}
        for i in 0..6{
            let u=x+rail/2.;let v=y+top+26.+i as f64*49.;
            if v+19.>r.bottom(){break}
            let section=[0,3,6,9,12,13][i];
            let hot=hit(d,Section(section),Rect::new(x,v-23.,rail,46.));
            if hot||parent(s.row)==section{d.rect("#203547",x,v-23.,rail,46.,0.);}
            let c=if hot||parent(s.row)==section{"#62d3e2"}else{"#9db3c2"};
            match i{
                0=>d.path(c,&[(u-8.,v+2.),(u-4.,v-6.),(u,v-1.),(u+7.,v-10.)],1.6),
                2=>{d.dot(c,u,v-5.,7.);d.dot("#32495c",u,v-5.,5.);d.rect(c,u,v-12.,1.,7.,0.);}
                3=>for j in 0..3{d.rect(c,u-7.,v-10.+j as f64*5.,14.,1.5,0.);},
                4=>for (j,h) in [5.,13.,8.].iter().enumerate(){d.rect(c,u-6.+j as f64*5.,v+2.-h,3.,*h,0.);},
                5=>{d.path(c,&[(u-8.,v-6.),(u,v-12.),(u+8.,v-6.)],0.);
                    for j in -1..=1{d.rect(c,u-1.+j as f64*5.,v-5.,2.,6.,0.);}
                    d.rect(c,u-8.,v+2.,16.,1.,0.);}
                _=>{d.rect(c,u-7.,v-11.,14.,13.,2.);d.rect("#32495c",u-5.,v-7.,10.,7.,0.);}
            }
            d.mid(["Поток","Капитал","Займы","Обмен","Итоги","Счета"][i],u,v+12.,9,c);
        }
    }
    x+=rail;
    d.label(if narrow{"Движение денег"}else{"Финансы    /    Отчёты"},x+14.,y+top/2.,14,PAPER);
    if w>=495.{d.end(&format!("Баланс   {} ₽",number(value(13,5))),r.right()-42.,y+top/2.,13,"#dbedf0");}
    if w>=940.&&h>=270.{link(d,Filter,Rect::new(x+185.,y+2.,125.,top-4.),if s.filters{"Скрыть фильтры"}else{"Фильтры"},"#8edce9");}
    let mut v=y+top;
    if side>0.{
        d.rect("#f6f8fa",x,v,side,h-top,0.);d.rect(RULE,x+side-1.,v,1.,h-top,0.);
        d.label("Период",x+13.,v+23.,15,INK);
        d.label("Июль – декабрь",x+13.,v+48.,12,DIM);
        for (i,t) in MONTHS.iter().enumerate(){
            let b=Rect::new(x+10.+(i%3) as f64*43.,v+68.+(i/3) as f64*32.,41.,29.);
            if i==s.period{d.rect("#d4edf1",b.x,b.y,b.width,b.height,4.);}
            link(d,Period(i),b,t,if i==s.period{AQUA}else{DIM});
        }
        d.rect(RULE,x+12.,v+145.,side-24.,1.,0.);
        d.label("Показывать",x+13.,v+169.,13,DIM);
        link(d,Totals,Rect::new(x+3.,v+186.,side-6.,28.),if s.totals{"Все статьи"}else{"Только итоги"},AQUA);
        x+=side;
    }
    let width=r.right()-x;
    if head>0.{
        if !narrow{d.label("Отчёт о движении денежных средств",x+13.,v+head/2.,17,INK);}
        else{d.label("По статьям",x+10.,v+head/2.,14,INK);}
        if side==0.&&width>=435.{link(d,Totals,Rect::new(r.right()-137.,v+6.,126.,32.),if s.totals{"Все статьи"}else{"Только итоги"},AQUA);}
        if width<435.{link(d,Pin,Rect::new(r.right()-125.,v+6.,118.,32.),if s.pinned{"Увеличить"}else{"Открыть тренд"},AQUA);}
        v+=head;
    }
    let cols=if width>=804.{6}else if width>=642.{4}else if width>=486.{2}else{1};
    let label=if width>=780.{186.}else{(width*0.41).clamp(119.,165.)};
    let trend=if cols==1{(width-label-88.).clamp(51.,95.)}else{(width*0.1).clamp(76.,107.)};
    let tx=x+label;
    let left=tx+trend;
    let total=if cols>=4{1}else{0};
    let step=(r.right()-left-5.)/(cols+total) as f64;
    let first=if cols==6{0}else{s.period.saturating_sub(cols/2).min(6-cols)};
    let headers=if h<300.{22.}else{29.};
    d.rect("#f2f5f7",x,v,width,headers,0.);
    d.label("Статья",x+11.,v+headers/2.,12,DIM);
    d.mid("Тренд",tx+trend/2.,v+headers/2.,12,DIM);
    for j in 0..cols{
        let n=first+j;
        d.end(MONTHS[n],left+step*(j+1) as f64-9.,v+headers/2.,12,if n==s.period{AQUA}else{DIM});
    }
    if total==1{d.end("Итого",r.right()-13.,v+headers/2.,12,DIM);}
    v+=headers;
    let foot=if h<300.{0.}else{40.};
    let avail=r.bottom()-v-foot;
    let condensed=s.totals||avail<16.*17.;
    let rows:Vec<_>=(0..COUNT).filter(|&i|!condensed||parent(i)==i||i==s.row).collect();
    let dy=(avail/rows.len() as f64).min(if condensed{50.}else{36.});
    let size=if dy<20.||width<370.{11}else if dy<27.||step<98.{12}else{13};
    let chosen=s.row;
    for i in rows{
        let group=parent(i)==i;
        let b=Rect::new(tx+7.,v+1.,trend-14.,dy-2.);
        let hot=hit(d,Trend(i),b);
        let picked=i==chosen;
        let active=hit(d,Select(i),Rect::new(x+1.,v,label-1.,dy));
        if picked||hot||active||group{d.rect(if picked{"#def3f6"}else if hot||active{"#eef9fa"}else{"#f8fafb"},x,v,width,dy,0.);}
        if picked{d.rect(AQUA,x,v,2.,dy,0.);}
        d.rect("#e9edf0",x,v+dy-1.,width,1.,0.);
        let c=if picked{"#006a7f"}else if group{INK}else{"#4a5863"};
        let name=if label<147.{match i{0=>"Операции",6=>"Финансы",13=>"Остаток",14=>"На счёте",_=>ROWS[i]}}else{ROWS[i]};
        d.label(name,x+if group{10.}else{17.},v+dy/2.,size,c);
        chart(d,Rect::new(b.x+5.,v+dy*0.25,b.width-10.,dy*0.48),i,picked.then_some(s.period),false);
        for j in 0..cols+total{
            let n=first+j;
            let a=if j==cols{if i>=13{value(i,5)}else{(0..6).map(|k|value(i,k)).sum()}}else{value(i,n)};
            let color=if picked&&n==s.period{AQUA}else{c};
            d.end(&if a==0{"–".into()}else{number(a)},left+step*(j+1) as f64-9.,v+dy/2.,size,color);
        }
        v+=dy;
    }
    if foot>0.{
        d.rect(RULE,x,v,width,1.,0.);
        d.label(&format!("{}   ·   {} ₽",MONTHS[s.period],number(value(s.row,s.period))),x+12.,v+21.,13,INK);
        if width>=435.{
            link(d,Pin,Rect::new(r.right()-140.,v+4.,132.,32.),if s.pinned{"Увеличить"}else{"Открыть тренд"},AQUA);
        }else{
            link(d,Month(false),Rect::new(r.right()-86.,v+4.,34.,32.),"‹",AQUA);
            link(d,Month(true),Rect::new(r.right()-45.,v+4.,34.,32.),"›",AQUA);
        }
    }
}
pub(super) fn months(d:&mut Draw<'_>,r:Rect,s:&Model){
    d.rect("#f6f9fa",r.x,r.y,r.width,r.height,0.);
    let n=if r.width<520.{3}else{6};
    let w=r.width/n as f64;
    let h=r.height/(6/n) as f64;
    for (i,t) in MONTHS.iter().enumerate(){
        let b=Rect::new(r.x+(i%n) as f64*w,r.y+(i/n) as f64*h,w,h);
        let hot=hit(d,Jump(i),b);
        if hot||i==s.period{d.rect("#deeff3",b.x,b.y,w,h,0.);}
        d.rect(RULE,b.x,b.y,1.,h,0.);
        d.mid(t,b.center_x(),b.center_y()-11.,12,DIM);
        d.mid(&number(value(s.row,i)),b.center_x(),b.center_y()+11.,if w<103.{11}else{14},INK);
        if h>108.{
            let current=value(s.row,i) as f64;
            let peak=(0..6).map(|p|value(s.row,p).abs()).max().unwrap().max(1) as f64;
            d.rect(if current<0.{"#ce6d3e"}else{AQUA},b.x+10.,b.bottom()-25.,(w-20.)*current.abs()/peak,4.,1.);
        }
    }
}
pub(super) fn detail(d:&mut Draw<'_>,b:Rect,s:&Model,full:bool){
    let (x,y,w,h)=(b.x,b.y,b.width,b.height);
    d.label(ROWS[s.row],x,y+13.,15,INK);
    d.label(&format!("{}    {} ₽",MONTHS[s.period],number(value(s.row,s.period))),x,y+40.,18,AQUA);
    let reserve=if full{318.}else{278.};
    let tall=h>reserve+51.;
    let height=if tall{(h-reserve).min(170.)}else{(h-if full{178.}else{135.}).clamp(20.,155.)};
    if h>159.{
        let r=Rect::new(x+13.,y+65.,w-26.,height);
        chart(d,r,s.row,Some(s.period),true);
        hit(d,Plot,r);
    }
    let v=if h>159.{y+height+96.}else{y+62.};
    link(d,Previous,Rect::new(x,v,30.,32.),"‹",AQUA);
    link(d,Next,Rect::new(x+w-30.,v,30.,32.),"›",AQUA);
    d.mid("Сменить месяц",b.center_x(),v+16.,12,DIM);
    if tall{
        for (j,m) in MONTHS.iter().enumerate(){
            let u=v+41.+j as f64*23.;
            d.rect(RULE,x,u,w,1.,0.);
            let c=if j==s.period{AQUA}else{INK};
            d.label(m,x,u+12.,12,c);
            d.end(&number(value(s.row,j)),b.right(),u+12.,13,c);
            if full&&w>340.&&j>0{d.end(&format!("Δ  {}",number(value(s.row,j)-value(s.row,j-1))),b.right()-150.,u+12.,12,DIM);}
        }
    }
    if full&&h>206.{
        link(d,Less,Rect::new(x,b.bottom()-33.,82.,32.),"Статья ↑",AQUA);
        link(d,More,Rect::new(b.right()-82.,b.bottom()-33.,82.,32.),"Статья ↓",AQUA);
        if w>254.{link(d,Reset,Rect::new(b.center_x()-37.,b.bottom()-33.,74.,32.),"Сбросить",DIM);}
    }
}
