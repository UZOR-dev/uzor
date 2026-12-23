//! Layout-specific interactions with synthetic data. Each view is a normal dock panel.
use super::*;
use super::super::atlas;

const GREEN:&str="#087762";
const LILAC:&str="#5550c7";
const RULE:&str="#e2e6ee";
const BLUEGRAY:&str="#42516b";
const AMBER:&str="#ab4b1f";

impl Boring{
    pub(super) fn linked_sheet(&self,d:&mut Draw<'_>,p:&Panel,r:Rect,index:usize){
        let rows=atlas::rows(8);
        let value=|j|atlas::value(8,j);
        let (x,y,w,h)=(r.x,r.y,r.width,r.height);
        let id=p.id;
        let tight=h<345.;
        if p.kind==14{
            d.rect(PAPER,x,y,w,h,0.);
            let mx=if w>360.{21.}else{9.};
            let u=x+mx;
            let end=r.right()-mx;
            let ww=w-2.*mx;
            d.label(&short("Проверка счёта",ww-4.,18.),u,y+28.,18,INK);
            if ww>306.{
                btn(d,W::Mismatch(id),Rect::new(end-131.,y+11.,131.,32.),"1 расхождение  ›","#fff0df",AMBER);
            }
            if !tight{
                d.label(&short("Лист  01    /    Поступления",ww,13.),u,y+59.,13,DIM);
                if ww>400.{d.end("A16 – C21",end,y+59.,12,DIM);}
                d.rect(GREEN,u,y+81.,55.,2.5,0.);
            }
            let top=y+if tight{49.}else{84.};
            let height=if tight{23.}else{35.};
            let rh=((r.bottom()-top-height-if tight{9.}else{78.})/6.).clamp(16.,62.);
            let both=ww>=260.;
            let num=if both{30.}else{0.};
            let a=u+num+7.;
            let b=end-if both{(ww*0.29).min(139.)}else{0.};
            d.rect("#f1f3f8",u,top,ww,height,3.);
            d.label("Поле",a,top+height/2.,12,DIM);
            if both{d.end("В таблице",b-9.,top+height/2.,12,DIM);}
            d.end("В счёте",end-9.,top+height/2.,12,DIM);
            for j in 0..6{
                let yy=top+height+rh*j as f64;
                let cy=yy+rh*0.5;
                let hot=d.hit(A::Work(W::Entry(id,j)),u,yy,ww,rh);
                let active=j==index;
                if hot||active{d.rect(if active{"#dff4ef"}else{"#f0f3fa"},u,yy,ww,rh,0.);}
                if active{d.rect(GREEN,u,yy,3.,rh,0.);}
                if both{
                    d.mid(&(16+j).to_string(),u+16.,cy,12,DIM);
                    if j==1{d.rect("#fff0df",b-(ww*0.27).min(136.),yy+2.,(ww*0.27).min(136.),rh-4.,3.);}
                    d.end(&if j==1{"13.05.26".into()}else{value(j)},b-9.,cy,13,if j==1{AMBER}else{INK});
                }
                d.label(&short(rows[j],ww*if both{0.32}else{0.46},13.),a,cy,13,if active{GREEN}else{INK});
                d.end(&value(j),end-9.,cy,13,if j==1{AMBER}else{GREEN});
                d.rect(RULE,u,yy+rh-1.,ww,1.,0.);
            }
            if !tight{
                let yy=top+height+rh*6.+16.;
                d.label(&short(&format!("Строка {}   /   {}",16+index,rows[index]),ww,14.),u,yy+6.,14,INK);
                let verdict=if index==1{"Дата отличается на один день"}else{"Значения совпадают"};
                d.dot(if index==1{AMBER}else{GREEN},u+4.,yy+32.,3.);
                d.label(&short(verdict,ww-15.,13.),u+14.,yy+32.,13,if index==1{AMBER}else{GREEN});
                if ww>405.&&r.bottom()-yy>114.{
                    let bar=yy+76.;
                    d.label("Сравнено полей",u,bar,13,DIM);
                    for i in 0..6{
                        d.rect(if i==1{"#e6a368"}else{"#47ad99"},u+135.+(ww-187.)*i as f64/6.,bar-3.,(ww-187.)/6.-3.,6.,2.);
                    }
                    d.end("6 / 6",end,bar,13,INK);
                }
            }
            return;
        }
        let edge=if w>310.{21.}else{10.};
        d.rect("#dce1ea",x,y,w,h,0.);
        let sheet=(h-2.*edge).min(w*1.49);
        d.rect("#c7cdd7",x+edge+2.,y+edge+3.,w-2.*edge,sheet,2.);
        d.rect("#fffefa",x+edge,y+edge,w-2.*edge,sheet,2.);
        let u=x+edge*1.8;
        let end=r.right()-edge*1.8;
        let ww=end-u;
        let top=y+edge;
        if ww>=232.&&sheet>=348.{
            // The six hit regions belong to fields on the paper, independent of row height.
            let field=|d:&mut Draw<'_>,j:usize,rect:Rect|{
                let hot=d.hit(A::Work(W::Entry(id,j)),rect.x,rect.y,rect.width,rect.height);
                let warn=j==1;
                if hot||index==j{
                    d.rect(if warn{"#ffe9ca"}else{"#cceade"},rect.x,rect.y,rect.width,rect.height,2.);
                    d.rect(if warn{AMBER}else{GREEN},rect.x,rect.bottom()-2.,rect.width,2.,0.);
                }
                d.mid(&value(j),rect.center_x(),rect.center_y(),if j==5{16}else{13},if warn{AMBER}else{INK});
            };
            let full=sheet>422.;
            d.label("СЧЁТ",u,top+28.,22,INK);
            d.end("1 / 1",end,top+28.,12,DIM);
            d.rect(INK,u,top+50.,ww,1.8,0.);
            d.label("Номер",u,top+73.,12,DIM);
            d.end("Дата",end,top+73.,12,DIM);
            field(d,0,Rect::new(u,top+85.,66.,27.));
            field(d,1,Rect::new(end-81.,top+85.,81.,27.));
            d.label("Поставщик",u,top+140.,13,DIM);
            field(d,2,Rect::new(end-81.,top+126.,81.,27.));
            let header=top+167.;
            d.rect("#30394d",u,header,ww,27.,0.);
            d.label("Услуга",u+8.,header+14.,12,PAPER);
            d.end("Сумма, ₽",end-7.,header+14.,12,PAPER);
            let line=if full{43.}else{33.};
            for j in 0..2{
                let yy=header+29.+line*j as f64;
                d.rect(RULE,u,yy+line-1.,ww,1.,0.);
                d.label(["Печать тиража","Доставка"][j],u+7.,yy+line/2.,13,INK);
                field(d,3+j,Rect::new(end-79.,yy+2.,79.,line-4.));
            }
            let total=header+45.+2.*line;
            d.label("К оплате",u,total+17.,15,INK);
            field(d,5,Rect::new(end-83.,total,83.,34.));
            if full{
                let sig=top+sheet-57.;
                d.rect("#cbd0d9",u,sig,ww*0.52,1.,0.);
                d.label("Подпись",u,sig+16.,11,DIM);
                d.end("0248   /   01",end,sig+16.,11,DIM);
            }
            return;
        }
        d.label(&short("СЧЁТ",ww,17.),u,top+24.,17,INK);
        if ww>168.{d.end("1 / 1",end,top+24.,12,DIM);}
        d.rect(INK,u,top+44.,ww,1.5,0.);
        let step=((sheet-69.)/6.5).clamp(17.,62.);
        for j in 0..6{
            let yy=top+49.+step*(j as f64+if j>2{0.5}else{0.});
            let active=j==index;
            let hot=d.hit(A::Work(W::Entry(id,j)),u-3.,yy,ww+6.,step);
            if hot||active{
                d.rect(if j==1{"#ffe6c5"}else{"#d7f0e9"},u-4.,yy+2.,ww+8.,step-4.,3.);
            }
            if j==5{d.rect(INK,u,yy-1.,ww,1.,0.);}
            d.label(&short(rows[j],ww-76.,12.),u+3.,yy+step*0.5,12,if active{INK}else{DIM});
            let color=if j==1{AMBER}else if active{GREEN}else{INK};
            d.end(&value(j),end-3.,yy+step*0.5,13,color);
            if j==1{d.rect("#ea9b62",end-64.,yy+step*0.5+9.,62.,1.5,0.);}
        }
    }

    pub(super) fn payments(&self,d:&mut Draw<'_>,p:&Panel,r:Rect,index:usize){
        let (x,y,w,h)=(r.x,r.y,r.width,r.height);
        let names=atlas::rows(3);
        let deltas=[18600,-7400,13680,-8630,4230,-2400];
        let totals=|n:usize|deltas[..=n].iter().sum::<i32>();
        let fmt=|n:i32|if n==0{"0 ₽".into()}else{format!("{n:+} ₽")};
        let u=x+16.;
        let end=r.right()-16.;
        d.rect(PAPER,x,y,w,h,0.);
        if p.kind==14{
            let can_hide=self.work.visible().any(|q|q.kind==17)&&!matches!(self.work.policy(p.id),1..=4|6);
            if can_hide{
                let zoom=self.work.zoom.is_some();
                btn(d,W::Fit(p.id),Rect::new(end-132.,y+4.,132.,27.),if zoom{"Вернуть график"}else{"Скрыть график"},SOFT,LILAC);
            }
            if w>274.{d.label("Операции",u,y+18.,15,INK);}
            let step=((h-39.)/6.).clamp(12.,52.);
            for j in 0..6{
                let yy=y+36.+j as f64*step;
                let hot=d.hit(A::Work(W::Entry(p.id,j)),u-6.,yy,w-20.,step);
                let color=if deltas[j]>0{GREEN}else{"#b93364"};
                if hot||index==j{d.rect(if index==j{"#eeefff"}else{SOFT},u-6.,yy,w-20.,step,3.);}
                let cy=yy+step/2.;
                d.label(&format!("{} мая",11+j),u,cy,12,DIM);
                d.label(&short(names[j],w-180.,13.),u+61.,cy,13,INK);
                if w>435.{d.end(&format!("Баланс  {} ₽",totals(j)),end-125.,cy,12,DIM);}
                d.end(&fmt(deltas[j]),end,cy,13,color);
                d.rect(RULE,u,yy+step-1.,w-32.,1.,0.);
            }
            return;
        }
        d.label(&short("Движение средств",w-40.,18.),u,y+24.,18,INK);
        d.label(&format!("{:02} мая    /    {}",index+11,names[index]),u,y+56.,13,DIM);
        d.label(&fmt(totals(index)),u,y+87.,23,GREEN);
        let side=if w>=510.{186.}else{0.};
        let left=u+side;
        let top=y+if side==0.{116.}else{48.};
        let hh=r.bottom()-top-25.;
        if hh<48.{return;}
        let slot=(end-left)/6.;
        let at=|j:usize|left+slot*(j as f64+0.5);
        let series=|up:bool|(0..6).map(|j|{
            let value=deltas[..=j].iter().filter(|v|(**v>0)==up).sum::<i32>().abs();
            (at(j),top+hh*(1.-value as f64/40000.))
        }).collect::<Vec<_>>();
        for i in 0..5{d.rect(RULE,left,top+hh*i as f64/4.,end-left,1.,0.);}
        d.rect("#5550c70b",at(index)-slot/2.,top,slot,hh,1.);
        for (inflow,c) in [(true,GREEN),(false,"#d13777")]{
            let points=series(inflow);
            let mut fill=points.clone();
            fill.push((at(5),top+hh));fill.push((at(0),top+hh));
            d.path(if inflow{"#20b89714"}else{"#d1377712"},&fill,0.);
            d.path(c,&points,2.);
            d.dot(c,at(index),points[index].1,4.);
            if side>0.&&h>205.{
                let yy=y+if inflow{141.}else{174.};
                d.rect(c,u,yy-8.,3.,16.,1.);
                d.label(if inflow{"Приход"}else{"Расход"},u+10.,yy,13,DIM);
                let value=deltas[..=index].iter().filter(|v|(**v>0)==inflow).sum::<i32>();
                d.end(&fmt(value),u+158.,yy,13,c);
            }
        }
        for j in 0..6{d.mid(&(11+j).to_string(),at(j),top+hh+12.,12,DIM);}
        d.hit(A::Work(W::Scrub(p.id)),left,top,end-left,hh);
    }

    pub(super) fn slope(&self,d:&mut Draw<'_>,p:&Panel,r:Rect){
        let s=&self.work;
        let (x,y,w,h)=(r.x,r.y,r.width,r.height);
        let (source,level)=s.parameter(p.id);
        let m=(level as f64-50.)/25.;
        d.rect(PAPER,x,y,w,h,0.);
        if p.kind==19{
            d.label(&short("Уравнение",w-24.,15.),x+13.,y+23.,15,DIM);
            d.dot(LILAC,x+20.,y+63.,6.);
            d.label("y = k · x",x+37.,y+63.,20,INK);
            d.rect(RULE,x,y+92.,w,1.,0.);
            d.label(&format!("k = {m:.2}"),x+14.,y+125.,18,LILAC);
            let ww=w-38.;
            d.rect(LINE,x+19.,y+164.,ww,4.,2.);
            d.dot(LILAC,x+19.+ww*level as f64/100.,y+166.,8.);
            d.hit(A::Work(W::Slide(source)),x+19.,y+148.,ww,36.);
            d.label("−2",x+12.,y+193.,12,DIM);
            d.end("2",r.right()-12.,y+193.,12,DIM);
            d.rect(RULE,x,y+219.,w,1.,0.);
            d.label(&short("Точка на прямой",w-25.,13.),x+13.,y+248.,13,DIM);
            d.label(&format!("(2,  {:.2})",2.*m),x+13.,y+277.,17,INK);
            return
        }
        let (cx,cy)=(r.center_x(),r.center_y());
        let unit=(h/10.).min(w/6.);
        for axis in [false,true]{
            let n=((if axis{h}else{w})/unit).ceil() as i32;
            for j in -n..=n{
                let offset=j as f64*unit*0.5;
                let color=if j==0{BLUEGRAY}else if j%2==0{"#d1d8e6"}else{"#edf0f7"};
                if axis{d.rect(color,x,cy+offset,w,1.,0.);}
                else{d.rect(color,cx+offset,y,1.,h,0.);}
                if j!=0&&j%4==0&&unit>18.{
                    if axis{d.end(&(-j/2).to_string(),cx-6.,cy+offset,11,DIM);}
                    else{d.mid(&(j/2).to_string(),cx+offset,cy+13.,11,DIM);}
                }
            }
        }
        d.path(LILAC,&[(x,cy+m*w/2.),(r.right(),cy-m*w/2.)],2.7);
        let (px,py)=(cx+2.*unit,cy-m*2.*unit);
        let board=Rect::new(d.x+x*d.scale,d.y+(cy-4.*unit)*d.scale,w*d.scale,8.*unit*d.scale);
        s.live[&p.id].board.set(Some(board));
        let hot=d.hit(A::Work(W::Adjust(p.id)),px-16.,py-16.,32.,32.);
        d.dot(if hot{"#8471ff60"}else{"#8471ff35"},px,py,15.);
        d.dot(LILAC,px,py,8.);d.dot(PAPER,px,py,3.);
        if h>108.&&w>169.{
            d.rect("#f0efff",x+12.,y+12.,126.,32.,6.);
            d.label(&format!("y = {m:.2} · x"),x+22.,y+28.,14,LILAC);
        }
    }
}
