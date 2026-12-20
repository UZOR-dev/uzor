//! Desktop system surfaces. Forecast data and switches are local to the simulated session.
use super::*;
use super::system::{glyph,LABEL,THEME_LABEL};

pub(super) const HOURS:[(&str,i32,&str);5]=[
    ("Сейчас",-12,"Облачно"),("11:00",-11,"Небольшой снег"),
    ("13:00",-9,"Прояснения"),("15:00",-10,"Облачно"),("17:00",-13,"Снег"),
];

fn cloud(d:&mut Draw<'_>,x:f64,y:f64,s:f64,hour:usize){
    d.c.save();d.c.translate(x,y);d.c.scale(s,s);
    if hour==2{d.dot("#ffcf62",7.,-7.,7.);}
    let lobes=[(-8.,1.,5.),(-2.,-2.,7.),(6.,0.,5.),(9.,2.,4.)];
    for (u,v,r) in lobes{d.dot("#7496c9",u,v,r+0.8);}
    d.rect("#7496c9",-13.6,-1.7,27.2,9.3,4.6);
    for (u,v,r) in lobes{d.dot("#e5f4ff",u,v,r);}
    art::wash(d,Rect::new(-13.,-2.,26.,9.),4.5,"#e5f4ff","#7595d2");
    if matches!(hour,1|4){
        for n in 0..3{d.dot("#abe0ff",n as f64*7.-8.,10.+(n%2) as f64*2.,1.4);}
    }
    d.c.restore();
}

// Reserve both ends before centering. Narrow hosts must never overlap the tray and dock.
pub(super) fn windows_slots(w:f64)->(f64,f64){
    let edge=if w>=850.{228.}else if w>=540.{164.}else{98.};
    let count=(HOME+1) as f64;
    let cell=((w-58.-edge)/count).clamp(8.,51.);
    (cell,((w-count*cell)*0.5).min(w-edge-cell*count).max(58.))
}

impl Human{
    pub(super) fn windows_bar(&self,d:&mut Draw<'_>,w:f64,h:f64){
        let p=self.sys.palette();
        let y=h-27.;
        d.rect(p.bar,0.,h-54.,w,54.,0.);
        d.rect(p.rule,0.,h-54.,w,1.,0.);
        if d.hit(A::Weather,4.,y-23.,50.,46.)||self.sys.panel==Some(Panel::Weather){
            d.rect(p.card,4.,y-23.,50.,46.,6.);
        }
        cloud(d,24.,y+6.,1.,0);
        d.rect(if p.dark{"#383840"}else{"#263750"},17.,y-17.,32.,16.,8.);
        d.mid(&format!("{}°",HOURS[0].1),33.,y-9.,11,"#ffffff");
        let (cell,start)=windows_slots(w);
        if d.hit(A::Menu,start,h-51.,cell,48.)||self.sys.menu{
            d.rect(p.card,start+2.,h-50.,cell-4.,45.,6.);
        }
        super::shell::grid(d,start+cell/2.,y,p.accent);
        let full=w>=850.;
        let clock=w>=540.;
        if clock{
            d.end("09:41",w-12.,y-9.,13,p.ink);
            d.end("18.12.26",w-12.,y+9.,12,p.ink);
        }
        let edge=if clock{w-73.}else{w-7.};
        let sw=if full{59.}else{33.};
        if d.hit(A::Status,edge-sw,y-21.,sw,42.)||self.sys.panel==Some(Panel::Status){
            d.rect(p.card,edge-sw,y-21.,sw,42.,6.);
        }
        glyph(d,if self.sys.flags[2]{2}else if self.sys.flags[0]{0}else{1},edge-sw+16.,y,21.,p.ink);
        if !self.sys.flags[0]&&!self.sys.flags[1]&&!self.sys.flags[2]{
            d.path(p.ink,&[(edge-sw+6.,y+10.),(edge-sw+26.,y-10.)],1.6);
        }
        if full{
            glyph(d,3,edge-16.,y,18.,p.ink);
            d.mid("РУС",edge-sw-20.,y,12,p.ink);
        }
        let right=edge-sw-if full{40.}else{0.};
        if self.running&&self.guest.linked(){
            if d.hit(A::Widget,right-30.,y-21.,30.,42.)||self.guest.popup{
                d.rect(p.card,right-30.,y-21.,30.,42.,5.);
            }
            d.rect("#172133",right-27.,y-12.,24.,24.,6.);
            self.app_mark(d,self.guest.product.index(),right-26.,y-11.,22.);
        }
        let cx=right-if self.running&&self.guest.linked(){43.}else{13.};
        if d.hit(A::Tray,cx-12.,y-21.,24.,42.)||self.sys.panel==Some(Panel::Tray){
            d.rect(p.card,cx-12.,y-21.,24.,42.,5.);
        }
        let v=if self.sys.panel==Some(Panel::Tray){-2.5}else{2.5};
        d.path(p.ink,&[(cx-5.,y+v),(cx,y-v),(cx+5.,y+v)],1.5);
    }

    pub(super) fn theme_picker(&self,d:&mut Draw<'_>,r:Rect){
        let p=self.sys.palette();
        let step=(r.width+8.)/3.;
        for (i,title) in THEME_LABEL.iter().enumerate(){
            let (x,y,w,h)=(r.x+i as f64*step,r.y,step-8.,r.height);
            let active=i==self.sys.theme;
            let hot=d.hit(A::Theme(i),x,y,w,h);
            d.rect(if hot{p.hover}else{p.card},x,y,w,h,7.);
            d.c.set_stroke_color(if active{p.accent}else{p.rule});d.c.set_stroke_width(if active{2.}else{1.});
            d.c.stroke_rounded_rect(x,y,w,h,7.);
            if h>=58.{
                let q=Palette::for_theme(i);
                let (a,b)=[("#9edfff","#144ada"),("#1a112b","#bf224e"),("#ffd398","#c05237")][i];
                let hh=h-30.;
                art::wash(d,Rect::new(x+6.,y+5.,w-12.,hh),4.,a,b);
                d.rect(q.base,x+w*0.25,y+9.,w*0.54,hh-7.,3.);
                d.rect(q.card,x+w*0.31,y+12.,w*0.42,hh-13.,2.);
                d.rect(q.bar,x+6.,y+hh,w-12.,5.,1.);
                d.rect(q.action,x+w*0.5-6.,y+hh+1.,12.,3.,1.);
            }
            d.mid(title,x+w/2.,if h>=58.{y+h-12.}else{y+h/2.},13,if active{p.accent}else{p.ink});
        }
    }

    pub(super) fn dismiss_regions(&self,d:&mut Draw<'_>,w:f64,h:f64,r:Rect){
        d.hits.clear();
        self.guest.cover.set(Some(Rect::new(d.x+r.x,d.y+r.y,r.width,r.height)));
        for (x,y,a,b) in [(0.,0.,w,r.y),(0.,r.bottom(),w,h-r.bottom()),
            (0.,r.y,r.x,r.height),(r.right(),r.y,w-r.right(),r.height)]{
            if a>0.&&b>0.{d.hit(A::Outside(d.hits.len()),x,y,a,b);}
        }
    }

    pub(super) fn system_panel(&self,d:&mut Draw<'_>,b:Rect,panel:Panel){
        let p=self.sys.palette();
        let (w,h)=(b.width,b.height);
        let win=self.recipe.os==0;
        let (pw,ph)=match panel{Panel::Tray=>(248.,202.),Panel::Weather=>(354.,272.),Panel::Status=>(354.,319.)};
        let k=((w-20.)/pw).min((h-80.)/ph).clamp(0.1,1.);
        let x=match panel{Panel::Weather=>10.,Panel::Tray=>(w-135.-pw*k).max(10.),Panel::Status=>w-pw*k-10.};
        let y=if win{h-ph*k-64.}else{40.};
        self.dismiss_regions(d,w,h,Rect::new(x,y,pw*k,ph*k));
        d.c.save();d.c.translate(b.x+x,b.y+y);d.c.scale(k,k);
        let mut inner:Draw=Surface{c:d.c,x:b.x+x,y:b.y+y,scale:k,hot:d.hot,hits:vec![],geometry:None};
        let a=&mut inner;
        for n in (1..=12).rev(){
            let q=n as f64;
            a.rect("#080c2009",-q,4.-q,pw+q*2.,ph+q*2.,13.+q);
        }
        a.rect(p.base,0.,0.,pw,ph,13.);
        a.c.set_stroke_color(p.rule);a.c.set_stroke_width(1.);
        a.c.stroke_rounded_rect(0.,0.,pw,ph,13.);
        match panel{
            Panel::Weather=>self.weather(a,pw),
            Panel::Tray=>{
                a.label("Виджеты",16.,22.,16,p.ink);
                for (j,action) in [A::Switcher,A::Launch(3),A::Status].into_iter().enumerate(){
                    let x=pw-109.+j as f64*34.;
                    if a.hit(action,x,6.,32.,32.){a.rect(p.hover,x,6.,32.,32.,5.);}
                    if j==2{glyph(a,0,x+16.,22.,21.,p.accent);}
                    else{art::icon(a,if j==0{6}else{3},x+6.,12.,20.);}
                }
                for (j,i) in [HATCH,MARKET,OASIS,JOURNAL].into_iter().enumerate(){
                    let (x,y)=(8.+(j%2) as f64*116.,43.+(j/2) as f64*52.);
                    if a.hit(A::AppWidget(i),x,y,116.,50.){a.rect(p.hover,x,y,116.,50.,7.);}
                    self.app_mark(a,i,x+4.,y+11.,28.);
                    a.label(APPS[i].1,x+37.,y+25.,if i==MARKET{11}else{13},p.ink);
                }
                a.rect(p.rule,13.,149.,pw-26.,1.,0.);
                if a.hit(A::AppWidget(HQ),8.,153.,pw-16.,43.){a.rect(p.hover,8.,153.,pw-16.,43.,7.);}
                self.app_mark(a,HQ,12.,160.,28.);
                a.label("Мультивиджет",49.,174.,14,p.ink);
                a.end("›",pw-21.,174.,18,p.sub);
            }
            Panel::Status=>{
                a.label("Быстрые настройки",17.,24.,17,p.ink);
                super::paint::clear(a,A::Switcher,Rect::new(pw-126.,6.,115.,36.),"Устройство  ›",p.accent);
                let step=(pw-26.)/3.;
                for (j,i) in [0,5,2,3,4,1].into_iter().enumerate(){
                    let (u,v)=(16.+step*(j%3) as f64,49.+(j/3) as f64*69.);
                    let hot=a.hit(A::Quick(i),u,v,step-6.,64.);
                    let on=self.sys.enabled(i);
                    a.rect(if on{p.action}else if hot{p.hover}else{p.card},u,v,step-6.,39.,7.);
                    let cx=u+(step-6.)*0.5;
                    glyph(a,i,cx,v+19.,22.,if on{"#ffffff"}else{p.ink});
                    a.mid(LABEL[i],cx,v+53.,13,p.ink);
                }
                a.rect(p.rule,0.,193.,pw,1.,0.);
                a.label("Системная тема",17.,215.,15,p.ink);
                self.theme_picker(a,Rect::new(16.,235.,pw-32.,68.));
            }
        }
        d.hits.extend(inner.hits);
        d.c.restore();
    }

    fn weather(&self,d:&mut Draw<'_>,w:f64){
        let p=self.sys.palette();
        let i=self.sys.hour;
        let (name,temp,sky)=HOURS[i];
        let (top,bottom)=match (self.sys.theme,i){
            (_,4)=>("#251a47","#c5737e"),(_,3)=>("#504d83","#ffa372"),
            (1,_)=>("#121a34","#515780"),(2,_)=>("#71333c","#eca067"),
            (_,2)=>("#16549a","#72ceff"),_=>("#28466f","#82b5df"),
        };
        d.label("Погода",17.,24.,17,p.ink);
        d.end("Демопрогноз  ·  18 декабря",w-16.,24.,12,p.sub);
        d.c.save();d.c.begin_path();d.c.rounded_rect(12.,46.,w-24.,127.,9.);d.c.clip();
        art::wash(d,Rect::new(12.,46.,w-24.,127.),0.,top,bottom);
        for j in 0..3{
            let v=137.+j as f64*12.;
            d.c.begin_path();d.c.move_to(0.,180.);
            for n in 0..=50{
                let x=w*n as f64/50.;
                d.c.line_to(x,v+10.*(x/60.+j as f64*2.).sin()+4.*(x/27.).cos());
            }
            d.c.line_to(w,180.);d.c.close_path();
            d.c.fill_linear_gradient(&[(0.,"#f7ffffb0"),(1.,"#b2d8ffc0")],0.,v-10.,0.,v+17.);
        }
        cloud(d,w-70.,99.,2.55,i);
        d.label(&format!("{temp}°"),28.,89.,46,"#ffffff");
        d.label(name,145.,81.,13,"#e1edff");
        d.label(sky,145.,105.,15,"#ffffff");
        d.c.restore();
        let step=(w-20.)/5.;
        for (j,(time,temp,_)) in HOURS.iter().enumerate(){
            let x=12.+step*j as f64;
            let hot=d.hit(A::Forecast(j),x,182.,step-4.,79.);
            if hot||i==j{d.rect(if hot{p.hover}else{p.card},x,182.,step-4.,79.,7.);}
            let cx=x+step/2.-2.;
            d.mid(time,cx,196.,12,if i==j{p.accent}else{p.sub});
            cloud(d,cx,219.,0.76,j);
            d.mid(&format!("{temp}°"),cx,246.,15,p.ink);
        }
    }
}
