use super::*;
use paint::*;

pub(super) const NAMES:[&str;6]=["Импульс","Очередь","Приёмник","Касание","Порог","Переход"];
const MUTED:&str="#abaeb7";
const HOT:&str="#f0be6b";
const GREEN:&str="#62dac1";
const ROTATION:[usize;6]=[1,2,3,4,5,0];
const GROUPS:[[usize;2];3]=[[0,3],[1,4],[2,5]];

impl Program{
    pub(super) fn snapshot(&self)->Value{
        json!({"selected":self.selected,"current":self.current,"steps":self.steps,"signal":self.signal,
            "values":self.values,"muted":self.disabled,"folded":self.folded,"offsets":self.offset})
    }
    fn eval(&self,i:usize)->i32{
        if self.disabled[i]{return self.signal}
        let v=self.values[i];
        match i{
            0=>v,1=>self.signal*v,2=>self.signal+v,3=>self.signal+v,
            4=>if self.signal>=v{self.signal}else{0},_=>self.signal*v,
        }
    }
    pub(super) fn change(&mut self,op:Op){
        let n=self.selected;
        match op{
            Step=>{
                let i=self.current;
                self.signal=self.eval(i);
                self.steps+=1;self.selected=i;self.current=ROTATION[i];
            }
            Toggle=>self.disabled[n]^=true,
            Fold(i)=>self.folded[i]^=true,
            More|Less=>self.values[n]=(self.values[n]+if op==More{1}else{-1}).clamp(0,20),
            _=>{}
        }
    }
}
fn header(d:&mut Draw<'_>,r:Rect,t:&str){
    wash(d,r,0.,"#373940","#292b30");
    d.rect("#45484e",r.x,r.y,r.width,1.,0.);
    d.label(t,r.x+10.,r.center_y(),13,LIGHT);
}
fn diamond(d:&mut Draw<'_>,x:f64,y:f64,c:&str){
    d.path(c,&[(x-5.,y),(x,y-5.),(x+5.,y),(x,y+5.)],0.);
}
pub(super) fn outline(d:&mut Draw<'_>,s:&State,r:Rect){
    let p=&s.program;
    let (x,y,w)=(r.x,r.y,r.width);
    header(d,Rect::new(x,y,w,31.),"Компоненты");
    let family=GROUPS.iter().position(|g|g.contains(&p.selected)).unwrap();
    let mut at=y+53.;
    for (i,t) in ["Рабочая сцена","Ввод","Схема команд"].iter().enumerate(){
        let u=x+15.+i as f64*14.;
        diamond(d,u,at,if i==0{HOT}else{MUTED});
        d.label(t,u+13.,at,13,if i==2{WHITE}else{MUTED});
        if i!=2{d.path("#65656a",&[(u,at+7.),(u,at+28.),(u+6.,at+28.)],1.);}
        at+=28.;
    }
    if r.height>625.{
        d.rect("#121418",x+7.,at+8.,w-14.,97.,3.);
        let u=(w-33.)/6.;
        for i in 0..6{
            let v=x+16.+u*i as f64;
            let h=p.values[i] as f64*3.+4.;
            d.rect(if p.current==i{HOT}else{"#585e6a"},v,at+78.-h,u-4.,h,1.);
            d.mid(&format!("0{}",i+1),v+u/2.-2.,at+92.,10,MUTED);
        }
        at+=127.;
    }
    header(d,Rect::new(x,at,w,30.),"Узлы графа");
    at+=36.;
    for (i,group) in GROUPS.iter().enumerate(){
        let row=Rect::new(x+6.,at,w-12.,29.);
        let hot=hit(d,Fold(i),row);
        flat(d,row,if hot{"#40434c"}else{"#15161b"},2.);
        let cx=x+17.;
        let cy=at+15.;
        if p.folded[i]{d.path(MUTED,&[(cx-2.,cy-4.),(cx+2.,cy),(cx-2.,cy+4.)],1.4);}
        else{d.path(MUTED,&[(cx-4.,cy-2.),(cx,cy+2.),(cx+4.,cy-2.)],1.4);}
        d.label(["События","Логика","Вывод"][i],cx+13.,cy,13,if i==family{WHITE}else{MUTED});
        d.end("2",r.right()-16.,cy,11,MUTED);
        at+=30.;
        if p.folded[i]{continue}
        for &j in group{
            let item=Rect::new(x+7.,at,w-14.,29.);
            let active=p.selected==j;
            if hit(d,Choose(j),item)||active{flat(d,item,if active{"#5b4931"}else{"#353945"},3.);}
            d.path("#686975",&[(x+18.,at),(x+18.,at+15.),(x+27.,at+15.)],1.);
            diamond(d,x+37.,at+15.,if p.disabled[j]{GREY}else if i==0{"#f07071"}else{"#8bacfe"});
            d.label(NAMES[j],x+50.,at+15.,13,if active{WHITE}else{MUTED});
            if p.current==j{d.dot(HOT,r.right()-17.,at+15.,3.);}
            at+=30.;
        }
        at+=5.;
    }
}
pub(super) fn inspector(d:&mut Draw<'_>,s:&State,r:Rect){
    let p=&s.program;
    let n=p.selected;
    let (x,y,w)=(r.x,r.y,r.width);
    let z=r.right();
    header(d,Rect::new(x,y,w,29.),"Параметры");
    d.label(NAMES[n],x+3.,y+53.,16,LIGHT);
    d.end(&format!("#0{}",n+1),z-4.,y+53.,12,MUTED);
    let item=Rect::new(x,y+72.,w,31.);
    if hit(d,Toggle,item){flat(d,item,"#ffffff12",4.);}
    d.label("Активен",x+3.,y+88.,13,MUTED);
    let on=!p.disabled[n];
    d.rect(if on{"#398872"}else{"#494c54"},z-40.,y+79.,36.,18.,9.);
    d.dot(WHITE,z-if on{13.}else{31.},y+88.,6.);
    d.label(if n==4{"Порог"}else{"Число"},x+3.,y+128.,13,MUTED);
    let edit=Rect::new(z-113.,y+111.,110.,34.);
    flat(d,edit,"#15161a",5.);
    for (op,t,u) in [(Less,"−",edit.x),(More,"+",z-38.)]{link(d,op,Rect::new(u,edit.y,35.,34.),t,WHITE);}
    d.mid(&p.values[n].to_string(),edit.center_x(),edit.center_y(),14,WHITE);
    header(d,Rect::new(x,y+163.,w,28.),"Проверка");
    let mut cy=y+213.;
    for (t,v) in [("На входе",p.signal),("На выходе",p.eval(n))]{
        d.label(t,x+4.,cy,13,MUTED);d.end(&v.to_string(),z-6.,cy,14,GREEN);
        d.rect("#414347",x,cy+15.,w,1.,0.);cy+=32.;
    }
    if r.height<340.{return}
    header(d,Rect::new(x,y+287.,w,29.),"Исполнение");
    for (j,&name) in NAMES.iter().enumerate(){
        let at=y+344.+j as f64*33.;
        if at>r.bottom()-10.{break}
        if j>0{d.rect("#666772",x+13.,at-26.,1.,18.,0.);}
        d.dot(if p.current==j{HOT}else{"#6e737c"},x+13.,at,4.);
        d.label(name,x+26.,at,13,if j==p.current{LIGHT}else{MUTED});
        d.end(if p.disabled[j]{"Выкл."}else if p.current==j{"Далее"}else{"·"},z-5.,at,11,if p.current==j{HOT}else{MUTED});
    }
}
fn block(d:&mut Draw<'_>,s:&State,n:usize,b:Rect,k:f64){
    let p=&s.program;
    let active=p.selected==n;
    let hot=hit(d,Node(n),b);
    let (x,y,w)=(b.x,b.y,b.width);
    let color=if active{HOT}else if hot{"#73a4dd"}else{"#0b0c0e"};
    shadow(d,b,5.);
    flat(d,b,color,6.);
    flat(d,b.inset(if active{1.8}else{1.}),"#171819",5.);
    let hh=(25.*k).clamp(20.,36.);
    let h=Rect::new(x+2.,y+2.,w-4.,hh);
    let event=matches!(n,0|2|3);
    if s.skin==5{
        let (top,bottom)=if event{("#b13d39","#4d171c")}else{("#71747b","#343537")};
        wash(d,h,4.,top,bottom);
        d.rect("#ffffff65",x+6.,y+3.,w-12.,1.,0.);
        diamond(d,x+13.,h.center_y(),if p.disabled[n]{GREY}else{LIGHT});
        fitted(d,NAMES[n],x+24.,h.center_y(),w-28.,(13.*k).clamp(10.,17.) as i32,LIGHT);
    }else if s.skin==0{
        d.dot(if event{"#e76564"}else{MUTED},x+12.,h.center_y(),3.);
        fitted(d,NAMES[n],x+19.,h.center_y(),w-23.,if w<105.{11}else{14},LIGHT);
    }else{face(d,s,h,NAMES[n],if event{"#eb625b"}else{"#77d6c6"});}
    if b.height>hh+18.{
        let cy=y+hh+(b.height-hh)*0.43;
        if n>0{d.dot("#c4c6ce",x+5.,cy,3.8);}
        d.path(WHITE,&[(b.right()-13.,cy-5.),(b.right()-5.,cy),(b.right()-13.,cy+5.)],0.);
        let t=if p.disabled[n]{"Пропуск".into()}else{format!("{}  {}",["Импульс","Умножить","Сложить","Сдвиг","Порог","Множитель"][n],p.values[n])};
        fitted(d,&t,x+14.,cy,w-33.,(12.*k).clamp(10.,15.) as i32,MUTED);
        if b.height>hh+50.{
            d.dot(GREEN,b.right()-11.,b.bottom()-13.,3.4);
            d.label(&format!("Вых. {}",p.eval(n)),x+12.,b.bottom()-13.,11,GREEN);
        }
    }
}
pub(super) fn canvas(d:&mut Draw<'_>,s:&State,r:Rect,l:&mut Layout,_editor:bool){
    let p=&s.program;
    let (x,y,w)=(r.x,r.y,r.width);
    let thin=w<502.;
    let head=if thin{93.}else{126.};
    let v=Rect::new(x,y+head,w,r.height-head);
    l.canvas=abs(d,v);
    flat(d,r,"#27292c",0.);
    let grid=16.*s.zoom;
    for vertical in [true,false]{
        let (base,span,shift)=if vertical{(x,w,s.pan.0)}else{(y,r.height,s.pan.1)};
        for i in -1..=(span/grid) as i32+1{
            let u=base+shift.rem_euclid(grid)+i as f64*grid;
            let color=if (i-(shift/grid).floor() as i32)%8==0{"#111316"}else{"#343638"};
            if vertical{d.rect(color,u,y,1.,r.height,0.);}else{d.rect(color,x,u,w,1.,0.);}
        }
    }
    let top=Rect::new(x,y,w,head);
    if s.glass{wash(d,top,0.,"#46344daa","#16182173");}else{wash(d,top,0.,"#36373d","#17181b");}
    d.label("Схема команд",x+15.,y+18.,15,WHITE);
    if !thin{d.label(" /   Рабочая сцена",x+145.,y+18.,13,MUTED);}
    menu(d,l,Rect::new(r.right()-45.,y+2.,38.,32.),WHITE);
    let mut u=x+7.;
    for (op,t,width) in [(Tree,"Дерево",74.),(Step,"Шаг",73.),(Home,"Вписать",77.),(Zoom(false),"−",34.),(Zoom(true),"+",34.),
        (Expand,"Открыть",83.),(Pin,"Свойства",88.)]{
        if u+width>r.right()-5.{continue}
        let b=Rect::new(u,y+41.,width,35.);
        if op==Step{
            flat(d,b,"#376450",5.);
            d.path("#a4f6c3",&[(u+9.,y+52.),(u+9.,y+65.),(u+19.,y+58.)],0.);
        }
        link(d,op,b,t,if op==Step{"#d6ffed"}else{LIGHT});
        u+=width+3.;
    }
    if !thin{
        let crumb=Rect::new(x,y+87.,w,head-87.);
        flat(d,crumb,"#0a0c10a6",0.);
        diamond(d,x+18.,crumb.center_y(),HOT);
        d.label(&format!("Граф   /   {}",s.title()),x+33.,crumb.center_y(),14,LIGHT);
        d.end(&format!("Шаг {}    ·    Сигнал {}    ·    {:.0} %",p.steps,p.signal,s.zoom*100.),r.right()-15.,crumb.center_y(),13,MUTED);
    }
    clipped(d,v,|d|{
        let k=(v.width/850.).min(v.height/740.).clamp(0.57,1.3)*s.zoom;
        let start=d.hits.len();
        let tall=v.width<492.&&v.height>365.;
        let anchors=if tall{
            [(0.08,0.13,158.,101.),(0.56,0.13,167.,115.),(0.56,0.4,177.,115.),
             (0.08,0.4,160.,137.),(0.08,0.7,160.,106.),(0.56,0.7,162.,106.)]
        }else{
            [(0.035,0.21,132.,94.),(0.296,0.21,144.,118.),(0.715,0.27,190.,96.),
             (0.09,0.58,153.,144.),(0.42,0.74,167.,90.),(0.739,0.59,162.,98.)]
        };
        let mut nodes=[Rect::default();6];
        for (i,(a,b,ww,hh)) in anchors.into_iter().enumerate(){
            let (dx,dy)=p.offset[i];
            let u=v.center_x()+(v.width*(a-0.5)+dx)*s.zoom+s.pan.0;
            let z=v.center_y()+(v.height*(b-0.5)+dy)*s.zoom+s.pan.1;
            let area=Rect::new(u,z,(ww*k).max(78.),(hh*k).max(48.));
            nodes[i]=area;
            l.nodes[i]=abs(d,area);
        }
        for i in 0..6{
            let b=nodes[i];
            let n=nodes[ROTATION[i]];
            let out=|r:Rect|r.y+(25.*k).clamp(20.,36.)+(r.height-(25.*k).clamp(20.,36.))*0.43;
            let from=(b.right()-5.,out(b));let to=(n.x+4.,out(n));
            let color=if p.steps>0&&ROTATION[i]==p.current{HOT}else if i==5{"#418a85"}else{"#c1c4cb"};
            if to.0<from.0{
                // Return links take a lane around the blocks, even when two
                // endpoints lie on the same row of a narrow viewport.
                let a=(from.0+18.).min(v.right()-4.);
                let z=(to.0-18.).max(v.x+4.);
                let lane=if i==5{v.bottom()-if tall{51.}else{49.}}
                    else if (from.1-to.1).abs()<95.{b.bottom().max(n.bottom())+24.}
                    else{(from.1+to.1)/2.};
                for (fg,stroke) in [("#15171a",4.),(color,1.6)]{
                    let dy=if lane>from.1{1.}else{-1.};
                    let dz=if lane>to.1{1.}else{-1.};
                    d.c.begin_path();d.c.move_to(from.0,from.1);
                    d.c.quadratic_curve_to(a,from.1,a,from.1+12.*dy);
                    d.c.line_to(a,lane-12.*dy);d.c.quadratic_curve_to(a,lane,a-14.,lane);
                    d.c.line_to(z+14.,lane);d.c.quadratic_curve_to(z,lane,z,lane-12.*dz);
                    d.c.line_to(z,to.1+12.*dz);d.c.quadratic_curve_to(z,to.1,to.0,to.1);
                    d.c.set_stroke_width(stroke);d.c.set_stroke_color(fg);d.c.stroke();
                }
            }else{wire(d,from,to,"#121418",4.);wire(d,from,to,color,1.8);}
        }
        for (i,&b) in nodes.iter().enumerate(){
            if i==0||i==3{
                d.rect("#cdcfd2",b.x,b.y-32.,99.,23.,4.);
                d.label(if i==0{"Каждый шаг"}else{"Ввод"},b.x+8.,b.y-20.,11,DARK);
            }
            block(d,s,i,b,k);
        }
        backdrop(d,v,start);
    });
    let b=Rect::new(r.right()-137.,r.bottom()-45.,124.,33.);
    l.tray=abs(d,b);
    let hot=hit(d,Tray,b);
    flat(d,b,if hot{"#48495af4"}else{"#15161bcd"},17.);
    for i in 0..6{
        let h=(5.+p.values[i] as f64*2.).min(19.);
        d.rect(if p.current==i{HOT}else{GREEN},b.x+13.+i as f64*5.,b.y+23.-h,3.,h,1.);
    }
    d.label(&format!("Шаг {}",p.steps),b.x+52.,b.center_y(),12,LIGHT);
    d.path(MUTED,&[(b.right()-20.,b.y+18.),(b.right()-16.,b.y+14.),(b.right()-12.,b.y+18.)],1.4);
}
