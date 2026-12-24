use super::*;

pub(super) const PAPER:&str="#ffffff";
pub(super) const INK:&str="#1e303f";
pub(super) const DIM:&str="#647584";
pub(super) const RULE:&str="#dde3e8";
pub(super) const BLUE:&str="#0a70cb";
pub(super) const AQUA:&str="#008caa";
pub(super) const DARK:&str="#191a1c";
pub(super) const MUTE:&str="#a1a7ad";
pub(super) const LIGHT:&str="#e5e9ec";
pub(super) fn hit(d:&mut Draw<'_>,op:Op,r:Rect)->bool{
    d.hit(A::Work(W::Inline(op)),r.x,r.y,r.width,r.height)
}
pub(super) fn link(d:&mut Draw<'_>,op:Op,r:Rect,t:&str,fg:&str){
    if hit(d,op,r){d.rect("#599ddd23",r.x,r.y,r.width,r.height,4.);}
    d.mid(t,r.center_x(),r.center_y(),if t.chars().count()==1{18}else{13},fg);
}
fn heading(k:Kind)->&'static str{match k{Ledger=>"Поток средств",Timeline=>"Событие",Recipe=>"Расчёт"}}
fn detail(d:&mut Draw<'_>,r:Rect,k:Kind,s:&Model,full:bool,now:u64){
    let (fg,bg,rule)=match k{Ledger=>(INK,PAPER,RULE),Timeline=>(LIGHT,DARK,"#353638"),Recipe=>(INK,"#fbfaf6","#e4e0d6")};
    d.rect(bg,r.x,r.y,r.width,r.height,0.);
    let (x,y,w)=(r.x+16.,r.y,r.width-32.);
    let right=x+w;
    d.label(heading(k),x,y+21.,15,fg);
    if full{
        if !s.pinned&&w>235.{link(d,Pin,Rect::new(right-128.,y+5.,94.,32.),"Закрепить",fg);}
        link(d,Close,Rect::new(right-28.,y+5.,34.,32.),"×",fg);
    }else{
        link(d,Expand,Rect::new(right-64.,y+5.,32.,32.),"↗",fg);
        link(d,Unpin,Rect::new(right-28.,y+5.,34.,32.),"×",fg);
    }
    d.rect(rule,r.x,y+42.,r.width,1.,0.);
    let b=Rect::new(x,y+48.,w,r.height-56.);
    if b.height>=100.{
        match k{
            Ledger=>ledger::detail(d,b,s,full),
            Timeline=>timeline::detail(d,b,s,full),
            Recipe=>recipe::detail(d,b,s,full,now),
        }
    }
}

fn display(d:&mut Draw<'_>,r:Rect,k:Kind,id:Id,s:&Model,now:u64){
    d.c.save();
    d.c.clip_rect(r.x,r.y,r.width,r.height);
    let at=d.hits.len();
    match k{
        Ledger=>ledger::display(d,r,s),
        Timeline=>timeline::display(d,r,id,s),
        Recipe=>recipe::display(d,r,s,now),
    }
    d.c.restore();
    // Cropping paint alone must never leave a hit target in the companion.
    for (_,b) in &mut d.hits[at..]{
        b.width=b.width.min(d.x+r.right()*d.scale-b.x).max(0.);
        b.height=b.height.min(d.y+r.bottom()*d.scale-b.y).max(0.);
    }
    d.hits.retain(|(_,b)|b.width>0.&&b.height>0.);
}

fn ghost(d:&mut Draw<'_>,s:&Model,r:Rect,op:Op,at:(f64,f64),now:u64){
    let g=s.geo.get();
    let t=g.drop();
    let tx=(t.x-d.x)/d.scale;
    let ty=(t.y-d.y)/d.scale;
    let tw=t.width/d.scale;
    let th=t.height/d.scale;
    d.rect(if s.ready(){"#1d91e445"}else{"#398ad11a"},tx,ty,tw,th,0.);
    d.rect("#1c8bda",tx,ty,if g.bottom{tw}else{2.},if g.bottom{2.}else{th},0.);
    let w=186.;
    let x=((at.0-d.x)/d.scale-w*0.52).clamp(r.x+6.,r.right()-w-6.);
    let y=((at.1-d.y)/d.scale-90.).clamp(r.y+4.,r.bottom()-89.);
    d.rect("#0c1b3224",x-3.,y+2.,w+6.,84.,10.);
    let dark=op==Annotation;
    d.rect(if dark{"#202124"}else{PAPER},x,y,w,82.,8.);
    let b=Rect::new(x+10.,y+8.,w-20.,47.);
    match op{
        Trend(i)=>ledger::preview(d,b,s,i),
        Annotation=>timeline::preview(d,b,s),
        Weight(i)=>recipe::preview(d,b,s,i,now),
        _=>{}
    }
    d.mid(if s.ready(){"Закрепить здесь"}else if g.bottom{"Потяни вниз"}else{"Потяни вправо"},
        x+w/2.,y+67.,12,if dark{"#73d7f0"}else{BLUE});
}

impl Boring{
    pub(in crate::boring) fn composed_view(&self,d:&mut Draw<'_>,r:Rect){
        let Some((kind,id))=self.work.study_model()else{return};
        let s=&self.work.live[&id].in_place;
        let bottom=r.width<645.;
        let mut b=r;
        let mut companion=r;
        let avail=if bottom{r.height-178.}else{r.width-344.};
        let compact=avail<182.;
        let extent=if bottom{
            let v=s.extent[1];
            (if v==0.{r.height*0.42}else{v}).clamp(182.,avail.clamp(182.,484.))
        }else{
            let v=s.extent[0];
            (if v==0.{r.width*0.33}else{v}).clamp(264.,avail.min(548.))
        };
        let area=Rect::new(d.x+r.x*d.scale,d.y+r.y*d.scale,r.width*d.scale,r.height*d.scale);
        s.geo.set(Geometry{area,scale:d.scale,bottom,extent});
        self.work.viewport.set(area);
        if s.pinned&&!compact{
            if bottom{b.height-=extent;companion.y=b.bottom();companion.height=extent;}
            else{b.width-=extent;companion.x=b.right();companion.width=extent;}
        }
        let doc=&self.work.doc;
        self.meter.panel(d,doc,&doc.panels[0],b);
        display(d,b,kind,id,s,self.clock);
        if self.browsing.is_none(){
            let x=b.right()-28.;
            if d.hit(A::Work(W::Run),x,b.y,26.,29.){d.rect("#548cd635",x,b.y,26.,29.,4.);}
            let c=if kind==Recipe{DIM}else{MUTE};
            for i in 0..3{d.dot(c,x+8.+i as f64*5.,b.y+15.,1.4);}
        }
        if s.pinned{
            if compact{d.hits.clear();}
            self.meter.panel(d,doc,&doc.panels[1],companion);
            detail(d,companion,kind,s,false,self.clock);
            if !compact{
                let (x,y)=(companion.x,companion.y);
                let (w,h)=if bottom{(r.width,1.)}else{(1.,r.height)};
                let pad=if self.story.touch{10.}else{5.};
                let grip=if bottom{Rect::new(x,y-pad,w,pad*2.)}else{Rect::new(x-pad,y,pad*2.,h)};
                let hot=hit(d,Resize(bottom),grip);
                let color=if hot{BLUE}else if kind==Timeline{"#4b5155"}else{"#c9d2dc"};
                d.rect(color,x,y,w,h,0.);
                if self.meter.active()&&!s.full{
                    let which=if bottom{"bottom"}else{"right"};
                    self.meter.seam(json!({"id":A::Work(W::Inline(Resize(bottom))).id(self),
                        "axis":if bottom{"y"}else{"x"},"path":which,"side":which,"gap":0,
                        "width":1,"paint_px":d.scale,"color":color,"mode":"pinned","open":true,
                        "line":[d.x+x*d.scale,d.y+y*d.scale,w*d.scale,h*d.scale],
                        "draggable":true,"fold_on_drag":false}));
                }
            }
        }
        if let Some((op,at))=s.ghost{ghost(d,s,r,op,at,self.clock);}
    }
    pub(in crate::boring) fn inline_widget(&self,d:&mut Draw<'_>,p:&workshop::Panel,r:Rect)->bool{
        let Some((k,id))=self.work.study_model()else{return false};
        let s=&self.work.live[&id].in_place;
        let doc=&self.work.doc;
        let case=&atlas::CASES[doc.case.unwrap()];
        // Match only the first connected instance of the original role.
        // Deleted or unrelated panels must never acquire a different view by index.
        let role=|zone:usize|p.source==Some(id)&&Some(p.kind)==atlas::kind(case.panes[zone])
            &&doc.panels.iter().find(|q|q.kind==p.kind&&q.source==Some(id)).is_some_and(|q|q.id==p.id);
        if role(3){
            if r.width<268.||r.height<100.{
                d.mid(&p.name,r.center_x(),r.center_y(),13,DIM);return true
            }
            match k{Ledger=>ledger::months(d,r,s),Timeline=>timeline::journal(d,r,s),Recipe=>return false}
            return true
        }
        if p.id==id{
            if r.width<272.||r.height<174.{d.mid(heading(k),r.center_x(),r.center_y(),14,DIM);return true}
            let mut g=s.geo.get();
            g.area=Rect::new(d.x+r.x*d.scale,d.y+r.y*d.scale,r.width*d.scale,r.height*d.scale);
            g.scale=d.scale;g.bottom=r.width<645.;s.geo.set(g);
            display(d,r,k,id,s,self.clock);
            if let Some((op,at))=s.ghost{ghost(d,s,r,op,at,self.clock);}
        }else if role(2){
            let bg=if k==Timeline{DARK}else{PAPER};
            d.rect(bg,r.x,r.y,r.width,r.height,0.);
            let b=r.inset(12.);
            if b.width<184.||b.height<100.{
                d.mid(heading(k),r.center_x(),r.center_y(),14,MUTE);
                return true
            }
            match k{
                Ledger=>ledger::detail(d,b,s,false),
                Timeline=>timeline::detail(d,b,s,false),
                Recipe=>recipe::detail(d,b,s,false,self.clock),
            }
        }else{return false}
        true
    }
    pub(in crate::boring) fn inline_modal(&self,d:&mut Draw<'_>,r:Rect){
        let Some((k,id))=self.work.study_model()else{return};
        let s=&self.work.live[&id].in_place;
        if !s.full||self.console||self.work.overlay!=Overlay::None||r.width<260.||r.height<170.{return}
        d.hits.clear();
        d.rect("#090e17a8",r.x,r.y,r.width,r.height,0.);
        let w=(r.width-if r.width<540.{40.}else{84.}).min(if k==Recipe{544.}else{822.});
        let h=(r.height-if r.height<410.{36.}else{70.}).min(if k==Recipe{462.}else{586.});
        let b=Rect::new(r.center_x()-w/2.,r.center_y()-h/2.,w,h);
        // Only outside strips dismiss. Blank space inside is inert.
        for (i,area) in [Rect::new(0.,0.,r.width,b.y),Rect::new(0.,b.bottom(),r.width,b.y),
            Rect::new(0.,b.y,b.x,h),Rect::new(b.right(),b.y,b.x,h)].into_iter().enumerate(){
            hit(d,Backdrop(i),area);
        }
        d.c.save();d.c.clip_rect(b.x,b.y,w,h);
        detail(d,b,k,s,true,self.clock);
        d.c.restore();
    }
}
