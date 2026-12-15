use super::*;

const INK:&str="#193a32";
const GRAY:&str="#5a7069";
const PAPER:&str="#f7f7f2";
const TINT:&str="#e6ebe4";
const LABELS:[&str;5]=["Бумага","Печать","Иллюстрации","Переплёт","Доставка"];
const COLORS:[&str;5]=["#19664e","#50a287","#e1904f","#c86a5a","#6d7599"];
const LIGHT:[&str;5]=["#85b9a2","#a4d4c2","#edbc8d","#e29e93","#a9b0ca"];

fn money(n: i64) -> String {
    if n < 1000 {format!("{n} ₽")} else {format!("{} {:03} ₽",n/1000,n%1000)}
}
fn percent(w:u32,sum:u32)->String {
    format!("{:.1} %",100.*w as f64/sum as f64).replace('.',",")
}

fn step(d:&mut Desk,a:Action,x:f64,y:f64,plus:bool,bold:bool) {
    let over=d.hit(a,x,y,40.,40.);
    let fg=if bold || over {PAPER} else {INK};
    d.rect(if over {"#407665"} else if bold {INK} else {TINT},x,y,40.,40.,20.);
    d.rect(fg,x+13.,y+19.,14.,2.,0.);
    if plus {d.rect(fg,x+19.,y+13.,2.,14.,0.);}
}
impl Atelier {
    pub(super) fn budget(&self,d:&mut Desk,phone:bool) {
        let w=if phone {400.} else {1200.};
        let m=if phone {18.} else {48.};
        // A folded T, built from print separations. The second fold follows
        // the chosen ink, so it remains a visual key when navigating rows.
        d.c.save();
        d.c.translate(m,17.);
        d.path(INK,&[(0.,5.),(22.,0.),(33.,5.),(11.,11.)],0.);
        d.path("#469378",&[(0.,8.),(10.,14.),(10.,29.),(0.,23.)],0.);
        d.path(COLORS[self.selected],&[(13.,13.),(23.,10.),(23.,30.),(13.,33.)],0.);
        d.path("#e1904f",&[(25.,9.),(34.,7.),(34.,16.),(25.,18.)],0.);
        d.c.restore();
        d.label("Тираж",m+47.,35.,21,INK);
        if !phone {d.label("Мастерская печати     /     Смета издания",230.,35.,15,GRAY);}
        d.history(self,w-m-166.,16.,false);
        d.rect("#cbd5ca",m,68.,w-2.*m,1.,0.);

        let n=self.data.budget;
        let costs=self.allocation();
        let sum=self.data.weights.iter().sum::<u32>();
        let i=self.selected;
        let price=money(i64::from(n));
        if phone {
            d.label("Бюджет на 500 экземпляров",m,97.,15,GRAY);
            d.label(&price,m,144.,-43,INK);
        } else {
            d.label("Смета тиража",m,137.,-56,INK);
            d.label("500 экземпляров     /     64 полосы     /     Мягкая обложка",m,199.,17,GRAY);
            d.label("Общий бюджет",756.,111.,15,GRAY);
            d.label(&price,752.,161.,-49,INK);
            d.label("Шаг 10 000 ₽",1059.,207.,13,GRAY);
        }
        let cy=if phone {119.} else {135.};
        step(d,Budget(-10_000),w-m-89.,cy,false,false);
        step(d,Budget(10_000),w-m-40.,cy,true,true);
        let head=if phone {198.} else {276.};
        d.label(if phone {"Статьи затрат"} else {"Как распределится бюджет"},m,head,if phone {16} else {20},INK);
        let tabs=w-m-150.;
        d.rect(TINT,tabs,head-18.,150.,36.,18.);
        for a in 0..2 {
            let left=tabs+3.+a as f64*72.;
            let hot=d.hit(Units(a),left,head-16.,72.,32.);
            if self.units==a || hot { d.rect(if self.units==a {INK} else {"#d5e0d6"},left,head-15.,72.,30.,15.); }
            d.mid(["Рубли","Доли"][a],left+36.,head,13,if self.units==a {PAPER} else {INK});
        }
        let (height,first,stride,l,r)=if phone {(124.,257.,61.,m+5.,158.)}
            else {(194.,346.,63.,m+14.,689.)};
        let src=first+2.*stride-height/2.;
        let shares=costs.iter().map(|&v|v as u32).collect::<Vec<_>>();
        let Some(bands)=flow::project(&shares,height,first-src,stride) else {return;};
        let top=first-stride/2.;
        d.geometry=Some(FlowMap {
            rect:Rect::new(d.x+l*d.scale,d.y+top*d.scale,(r-l)*d.scale,5.*stride*d.scale),
            scale:d.scale,baseline:d.y+src*d.scale,bands:bands.clone(),
        });
        for (j,&cost) in costs.iter().enumerate() {
            let center=first+j as f64*stride;
            let chosen=j==i;
            let hot=d.hit(Select(j),r,center-27.,w-m-r,54.);
            let [from,to,v,bottom]=bands[j];
            d.hit(Select(j),m,src+from,l-m,to-from);
            let fill=if chosen || hot {COLORS[j]} else {LIGHT[j]};
            d.c.save();
            d.c.translate(0.,src);
            flow::paint(d.c,bands[j],l,r,fill);
            d.c.restore();
            d.rect(COLORS[j],r-3.,src+v,6.,(bottom-v).max(1.),1.);
            let left=r+if phone {10.} else {24.};
            if chosen || hot {
                d.rect(if chosen {"#e6ebe2"} else {"#edf0e9"},left,center-26.,w-m-left,52.,8.);
            }
            let tx=left+if phone {9.} else {17.};
            let amount=if self.units==0 {money(cost)} else {percent(self.data.weights[j],sum)};
            if phone {
                d.label(LABELS[j],tx,center-10.,14,INK);
                d.label(&amount,tx,center+10.,15,GRAY);
                d.end(&format!("Вес {}",self.data.weights[j]),w-m-12.,center,13,GRAY);
            } else {
                d.dot(COLORS[j],tx+5.,center,5.);
                d.label(LABELS[j],tx+23.,center,17,INK);
                d.end(&amount,w-m-18.,center,19,INK);
                let sub=if self.units==0 {percent(self.data.weights[j],sum)} else {money(cost)};
                d.end(&sub,w-m-159.,center,15,GRAY);
            }
        }
        d.rect(INK,m,src,l-m,height,2.);
        let y=if phone {548.} else {659.};
        d.rect("#cbd5ca",m,y,w-2.*m,1.,0.);
        d.dot(COLORS[i],m+6.,y+39.,6.);
        d.label(LABELS[i],m+22.,y+39.,20,INK);
        let weight=self.data.weights[i];
        let value=percent(weight,sum);
        let per=money((n/500).into());
        if phone {
            d.end(&money(costs[i]),w-m,y+39.,19,INK);
            d.label("Вес статьи",m,y+98.,15,GRAY);
            d.label(&format!("Доля    {value}"),m,y+122.,14,GRAY);
            step(d,Weight(-1),w-m-156.,y+90.,false,false);
            d.mid(&weight.to_string(),w-m-78.,y+110.,23,INK);
            step(d,Weight(1),w-m-40.,y+90.,true,true);
            d.label("Нажмите статью, чтобы изменить её вес.",m,y+166.,14,GRAY);
            d.rect("#cbd5ca",m,y+195.,w-2.*m,1.,0.);
            d.label("За экземпляр",m,y+230.,17,INK);
            d.end(&per,w-m,y+230.,-32,INK);
        } else {
            d.label("Выберите статью и измените её вес.",m,y+77.,15,GRAY);
            d.label("Вес статьи",477.,y+38.,15,GRAY);
            d.label(&format!("Всего    {sum}"),477.,y+71.,15,GRAY);
            step(d,Weight(-1),620.,y+34.,false,false);
            d.mid(&weight.to_string(),702.,y+54.,24,INK);
            step(d,Weight(1),744.,y+34.,true,true);
            d.end("За экземпляр",w-m,y+34.,15,GRAY);
            d.end(&per,w-m,y+75.,-33,INK);
        }
    }
}
