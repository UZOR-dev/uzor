//! An anchor owns one popup chain. Only its tip receives input. Escape and a
//! backdrop press pop exactly one level, including above a movable dialog.
use super::*;
use paint::*;
use uzor::ui::widgets::composite::context_menu::ContextMenuState;

fn shield(d:&mut Draw<'_>,view:Rect,b:Rect){
    d.hits.clear();
    for (i,p) in [Rect::new(0.,0.,view.width,b.y),Rect::new(0.,b.bottom(),view.width,view.height-b.bottom()),
        Rect::new(0.,b.y,b.x,b.height),Rect::new(b.right(),b.y,view.width-b.right(),b.height)].into_iter().enumerate(){
        if p.width>0.&&p.height>0.{hit(d,Outside(i),p);}
    }
}
fn panel(d:&mut Draw<'_>,s:&State,b:Rect){
    shadow(d,b,12.);
    flat(d,b,if s.kind==Execution{"#30323b"}else{WHITE},11.);
}
fn menu_stack(d:&mut Draw<'_>,s:&State,v:Rect){
    let night=s.kind==Execution;
    let (fg,accent)=if night{(WHITE,"#a4ceff")}else{(INK,VIOLET)};
    let a=s.layout.get().menu;
    let mut anchor=Rect::new(a.x-d.x,a.y-d.y,a.width,a.height);
    let w=(v.width-24.).min(218.);
    let small=v.width<720.||s.layout.get().area.width<600.;
    let mut first=Rect::default();
    let mut leftward=false;
    for depth in 1..=s.menu{
        let side=if s.layout.get().area.width<786.||!s.pin{Pin}else{Unpin};
        let items:Vec<_>=match depth{
            1=>vec![(Sub(0),"Вид панели"),(side,if side==Pin{"Показать сбоку"}else{"Убрать панель"}),
                (Expand,"Открыть подробно"),(if s.window{Return}else{Pop},if s.window{"Вернуть в макет"}else{"В отдельное окно"})],
            2=>vec![(Sub(1),"Заголовок"),(Islands,if s.islands{"Стык в 1 px"}else{"Острова · 12 px"}),
                (Glass,if s.glass{"Сплошной фон"}else{"Сквозной фон"})],
            _=>FACES.iter().enumerate().map(|(i,f)|(Skin(i),*f)).collect(),
        };
        let count=items.len() as f64+if depth==1{0.}else{1.};
        let line=((v.height-30.)/count).min(if small{43.}else{37.});
        let h=line*count+12.;
        let mut state=ContextMenuState::default();
        let top=if depth==1{anchor.bottom()+5.}else{anchor.y-6.};
        let left=if depth==1{anchor.x}else{anchor.right()+10.};
        state.open_smart(left,top,v.width,v.height,w,h,Some(format!("scene/{depth}")));
        if state.y<top{state.y=if depth==1{anchor.y-h-6.}else{top};}
        if depth==1&&!small{
            // Reserve a contiguous run of columns, even near the middle of
            // the screen. A third menu must not cover the root again.
            leftward=anchor.center_x()>v.width/2.;
            if leftward{state.x=(anchor.right()-w).max(2.*(w+5.)+6.);}
            else{state.x=anchor.x.min(v.width-3.*w-16.);}
        }
        if depth>1&&!small{state.x=if leftward{anchor.x-w-10.}else{left};}
        if small&&depth>1{
            state.x=first.x;
            state.y=if first.center_y()>v.center_y(){first.bottom()-h}else{first.y};
        }
        let b=Rect::new(state.x.clamp(6.,(v.width-w-6.).max(6.)),state.y.clamp(6.,(v.height-h-6.).max(6.)),w,h);
        if depth==1{first=b;}
        if small&&depth<s.menu{continue}
        let active=depth==s.menu;
        if active{shield(d,v,b);}
        panel(d,s,b);
        let mut y=b.y+6.;
        if depth>1{
            if active{hit(d,Back,Rect::new(b.x+5.,y,w-10.,line));}
            d.label(if depth==2{"‹   Вид панели"}else{"‹   Заголовок"},b.x+16.,y+line/2.,14,accent);
            y+=line;
            d.rect("#8490a839",b.x+9.,y-1.,w-18.,1.,0.);
        }
        for (i,(op,t)) in items.into_iter().enumerate(){
            let row=Rect::new(b.x+5.,y,w-10.,line);
            if i==0{anchor=row;}
            let hot=active&&hit(d,op,row);
            if hot||i==0&&!active{flat(d,row,"#6993ff2b",6.);}
            if let Skin(n)=op{
                if s.skin==n{d.dot(accent,row.right()-13.,row.center_y(),3.4);}
                if n>0{
                    swatch(d,night,n,Rect::new(row.x+6.,y+4.,row.width-36.,line-8.),t,"#9588ff");
                }else{d.label(t,row.x+12.,row.center_y(),14,fg);}
            }else{
                d.label(t,row.x+12.,row.center_y(),14,fg);
                if matches!(op,Sub(_)){d.end(if leftward{"‹"}else{"›"},row.right()-12.,row.center_y(),20,fg);}
            }
            y+=line;
        }
    }
}
fn offset(s:&State,v:Rect,i:usize)->Rect{
    let (w,h):(f64,f64)=match i{0=>(358.,332.),1=>(532.,414.),_=>(360.,164.)};
    let (w,h)=(w.min(v.width-26.),h.min(v.height-28.));
    let (dx,dy)=s.shifts[i];
    let x=if i==0{v.width-w-32.}else{(v.width-w)/2.};
    Rect::new((x+dx).clamp(8.,v.width-w-8.),((v.height-h)/2.+dy).clamp(8.,v.height-h-8.),w,h)
}
fn dialog(d:&mut Draw<'_>,s:&State,v:Rect,i:usize){
    let night=s.kind==Execution;
    let (fg,accent)=if night{(WHITE,"#8cbaff")}else{(INK,if s.kind==Touch{MINT}else{VIOLET})};
    let b=offset(s,v,i);
    let sub=i==2;
    flat(d,v,if sub{"#0d102557"}else{"#0d102588"},0.);
    shield(d,v,b);panel(d,s,b);
    let header=Rect::new(b.x+8.,b.y+6.,b.width-56.,36.);
    if hit(d,Move(i),header){flat(d,header,"#5989dc18",5.);}
    fitted(d,if sub{"Сбросить изменения?"}else{s.title()},b.x+19.,header.center_y(),header.width-18.,17,fg);
    link(d,Close,Rect::new(b.right()-43.,b.y+5.,36.,36.),"×",fg);
    d.rect("#8391a636",b.x,b.y+48.,b.width,1.,0.);
    if sub{
        d.label("Значения вернутся к исходным.",b.x+19.,b.y+75.,14,fg);
        link(d,Cancel,Rect::new(b.right()-211.,b.bottom()-52.,84.,37.),"Отмена",fg);
        let yes=Rect::new(b.right()-119.,b.bottom()-52.,103.,37.);
        flat(d,yes,"#bb3b44",8.);link(d,Confirm,yes,"Сбросить",WHITE);
    }else{
        detail(d,s,Rect::new(b.x+19.,b.y+64.,b.width-38.,b.height-126.));
        d.rect("#8391a636",b.x,b.bottom()-57.,b.width,1.,0.);
        let y=b.bottom()-46.;
        link(d,Reset,Rect::new(b.x+8.,y,83.,36.),"Сбросить",fg);
        link(d,Pin,Rect::new(b.right()-195.,y,102.,36.),"Закрепить",accent);
        link(d,Pop,Rect::new(b.right()-92.,y,81.,36.),"В окно",accent);
    }
}
fn float(d:&mut Draw<'_>,s:&State,b:Rect,native:bool){
    let fg=if s.kind==Execution{WHITE}else{INK};
    if native{flat(d,b,if s.kind==Execution{DARK}else{WHITE},0.);}
    else{panel(d,s,b);}
    let h=Rect::new(b.x+7.,b.y+7.,b.width-114.,32.);
    if !native{hit(d,Move(0),h);}
    face(d,s,h,s.title(),VIOLET);
    link(d,Return,Rect::new(b.right()-102.,b.y+6.,94.,34.),"Вернуть",fg);
    detail(d,s,Rect::new(b.x+16.,b.y+58.,b.width-32.,b.height-65.));
}
fn ghost(d:&mut Draw<'_>,s:&State,g:Gesture,v:Rect){
    let l=s.layout.get();
    let t=l.drop();
    let outside=l.outside(g.at);
    let pin=pointer::inside(t,g.at);
    let target=l.nodes.iter().position(|b|b.width>0.&&pointer::inside(*b,g.at));
    let (x,y)=(t.x-d.x,t.y-d.y);
    d.rect(if pin{"#5089ff46"}else{"#5089ff18"},x,y,t.width,t.height,0.);
    d.rect("#6793f6",x,y,2.,t.height,0.);
    let b=Rect::new((g.at.0-d.x-99.).clamp(5.,v.width-213.),(g.at.1-d.y-48.).clamp(5.,v.height-113.),208.,105.);
    shadow(d,b,9.);
    flat(d,b,if s.kind==Execution{"#262932f9"}else{"#fffffff9"},9.);
    let i=if let Node(i)=g.op{i}else if s.kind==Mind{s.ideas.map.selected}else{s.program.selected};
    let name=match s.kind{Execution=>graph::NAMES[i],Mind=>&s.ideas.map.items[i].name,Route=>s.routes.name(i),Touch=>s.title()};
    face(d,s,Rect::new(b.x+6.,b.y+6.,196.,28.),name,VIOLET);
    let msg=match s.kind{
        Execution=>format!("Сигнал  {}   ×   {}",s.program.signal,s.program.values[i]),
        Route=>format!("Связей   {}",s.routes.degree(i)),
        Mind=>format!("Вложенных идей   {}",s.ideas.children(i).len()),
        Touch=>format!("Сценарий   {}",s.calc.ratio()),
    };
    d.label(&msg,b.x+15.,b.y+54.,13,if s.kind==Execution{LIGHT}else{INK});
    let hint=if outside{"Отдельное окно"}else if s.kind==Mind&&target.is_some(){"Изменить родителя"}
        else if pin{"Закрепить здесь"}else if s.kind==Mind{"На ветку или к краю"}else{"К краю для закрепления"};
    d.label(hint,b.x+15.,b.y+85.,13,if s.kind==Execution{"#a6cfff"}else{VIOLET});
}

impl Boring{
    pub(in crate::boring) fn scene_child(&self,d:&mut Draw<'_>,w:f64,h:f64){
        if let Some(s)=self.work.scene(){float(d,s,Rect::new(0.,0.,w,h),true);}
    }
    pub(in crate::boring) fn scene_overlays(&self,d:&mut Draw<'_>,v:Rect){
        let Some(s)=self.work.scene()else{return};
        if self.work.overlay!=Overlay::None||v.width<246.||v.height<170.{return}
        if s.window&&!self.story.detached{
            let b=offset(s,v,0);
            let block=abs(d,b);
            d.hits.retain(|(_,r)|!pointer::inside(block,(r.center_x(),r.center_y())));
            hit(d,Block,b);
            let old=d.hits.len();
            float(d,s,b,false);
            let ids=d.hits[old..].iter().map(|(a,_)|*a).collect::<Vec<_>>();
            let mut n=0;
            d.hits.retain(|(a,_)|{n+=1;n>old||!ids.contains(a)});
        }
        if let Some(g)=s.ghost(){ghost(d,s,g,v);}
        for i in 1..=s.depth{dialog(d,s,v,i);}
        if let Some((msg,time))=s.toast_at(self.clock){
            let t=(time as f64/160.).min(1.).min((1850.-time as f64)/240.);
            let compact=s.layout.get().area.width<600.;
            let y=v.bottom()-if compact{128.}else if s.kind==Mind{108.}else{82.}+12.*(1.-t);
            let w=(v.width-26.).min(279.);
            d.c.save();d.c.set_global_alpha(t);
            d.rect("#191c27ee",v.center_x()-w/2.,y,w,37.,18.);
            d.dot("#73e2c3",v.center_x()-w/2.+18.,y+18.,3.);
            d.mid(msg,v.center_x()+6.,y+18.,13,WHITE);
            d.c.restore();
        }
        if s.tray{
            let a=s.layout.get().tray;
            let w=(v.width-24.).min(279.);
            let b=Rect::new((a.right()-d.x-w).clamp(8.,v.width-w-8.),(a.y-d.y-164.).max(5.),w,154.);
            shield(d,v,b);panel(d,s,b);
            let p=&s.program;
            d.label(&format!("Шаг {}     /     Сигнал {}",p.steps,p.signal),b.x+14.,b.y+24.,15,LIGHT);
            let dx=(w-30.)/6.;
            for i in 0..6{
                let x=b.x+15.+dx*i as f64;
                let h=(9.+p.values[i] as f64*6.).min(45.);
                d.rect(if p.current==i{"#f0be6b"}else{"#5bc9b7"},x,b.y+87.-h,dx-6.,h,3.);
            }
            d.label(&format!("Далее · {}",graph::NAMES[p.current]),b.x+14.,b.y+122.,13,LIGHT);
            let next=Rect::new(b.right()-83.,b.y+105.,69.,36.);
            flat(d,next,"#43745e",7.);link(d,Step,next,"Шаг",WHITE);
        }
        if let Some((op,r,_))=s.hint.filter(|(op,_,at)|self.clock.saturating_sub(*at)>=450
            &&s.drag.is_none()&&s.menu==0&&s.depth==0&&s.picker.is_none()&&d.hot==Some(A::Work(W::Scene(*op)))){
            let text=match op{Zoom(true)=>"Приблизить",Zoom(false)=>"Отдалить",Add=>"Ветвь · Tab",Peer=>"Соседняя ветвь · Enter",_=>op.label()};
            d.c.set_font("12px Inter");
            let w=d.c.measure_text(text)+20.;
            let x=(r.center_x()-d.x-w/2.).clamp(4.,(v.width-w-4.).max(4.));
            let y=if r.bottom()-d.y<v.height-40.{r.bottom()-d.y+5.}else{r.y-d.y-33.};
            d.rect("#171934ed",x,y,w,28.,5.);
            d.mid(text,x+w/2.,y+14.,12,WHITE);
        }
        if s.menu>0{menu_stack(d,s,v);}
        if let Some(op)=s.picker{
            let anchor=s.layout.get().popup;
            let count=if op==Insert{3}else{branches::COLORS.len()};
            let step=((v.width-32.)/count as f64).min(46.);
            let width=count as f64*step+12.;
            let x=(anchor.center_x()-d.x-width/2.).clamp(15.,v.width-width-15.);
            let y=if anchor.bottom()-d.y+70.<v.height{anchor.bottom()-d.y+6.}else{(anchor.y-d.y-64.).max(15.)};
            let b=Rect::new(x,y,width,58.);
            shield(d,v,b);panel(d,s,b);
            for i in 0..count{
                let cell=Rect::new(b.x+6.+i as f64*step,b.y+6.,step,46.);
                if op==Insert{branches::glyph(d,cell,Shape(i),false);}
                else{
                    if hit(d,Tone(i),cell){flat(d,cell,"#ecebfa",6.);}
                    d.dot(branches::COLORS[i],cell.center_x(),cell.center_y(),11.);
                }
            }
        }
    }
}
