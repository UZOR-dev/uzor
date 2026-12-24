use super::*;

pub(super) const DARK:&str="#1c1e23";
pub(super) const INK:&str="#16263b";
pub(super) const WHITE:&str="#ffffff";
pub(super) const LIGHT:&str="#e9ebee";
pub(super) const VIOLET:&str="#5534eb";
pub(super) const MINT:&str="#007460";
pub(super) const GREY:&str="#617085";

pub(super) fn abs(d:&Draw<'_>,r:Rect)->Rect{
    Rect::new(d.x+r.x*d.scale,d.y+r.y*d.scale,r.width*d.scale,r.height*d.scale)
}
pub(super) fn hit(d:&mut Draw<'_>,op:Op,r:Rect)->bool{
    d.hit(A::Work(W::Scene(op)),r.x,r.y,r.width,r.height)
}
pub(super) fn flat(d:&mut Draw<'_>,r:Rect,bg:&str,rad:f64){
    d.rect(bg,r.x,r.y,r.width,r.height,rad);
}
pub(super) fn wash(d:&mut Draw<'_>,r:Rect,rad:f64,top:&str,bottom:&str){
    d.c.begin_path();d.c.rounded_rect(r.x,r.y,r.width,r.height,rad);
    d.c.fill_linear_gradient(&[(0.,top),(1.,bottom)],r.x,r.y,r.x,r.bottom());
}
pub(super) fn shadow(d:&mut Draw<'_>,r:Rect,rad:f64){
    for (n,c) in [(7.,"#13214106"),(4.,"#13214109"),(2.,"#1321410a"),(1.,"#13214111")]{
        d.rect(c,r.x-n,r.y-n*0.52,r.width+2.*n,r.height+2.*n,rad+n);
    }
}
pub(super) fn link(d:&mut Draw<'_>,op:Op,r:Rect,text:&str,fg:&str){
    if hit(d,op,r){flat(d,r,"#6798ed26",5.);}
    d.mid(text,r.center_x(),r.center_y(),if text.chars().count()==1{18}else{13},fg);
}
pub(super) fn tiny(d:&mut Draw<'_>,x:f64,y:f64,fg:&str){
    for i in -1..=1{d.dot(fg,x+6.*i as f64,y,1.7);}
}
pub(super) fn menu(d:&mut Draw<'_>,l:&mut Layout,r:Rect,fg:&str){
    l.menu=abs(d,r);
    if hit(d,Menu,r){flat(d,r,"#8c93cc26",6.);}
    tiny(d,r.center_x(),r.center_y(),fg);
}
pub(super) fn fitted(d:&mut Draw<'_>,name:&str,x:f64,y:f64,w:f64,size:i32,c:&str){
    d.c.set_font(&format!("{size}px Inter"));
    let mut t=name.to_owned();
    if d.c.measure_text(&t)>w{
        while !t.is_empty()&&d.c.measure_text(&t)+size as f64>w{t.pop();}
        t.push('…');
    }
    d.label(&t,x,y,size,c);
}
pub(super) fn clipped(d:&mut Draw<'_>,b:Rect,draw:impl FnOnce(&mut Draw<'_>)){
    if b.width<=0.||b.height<=0.{return}
    let start=d.hits.len();
    d.c.save();d.c.clip_rect(b.x,b.y,b.width,b.height);
    draw(d);d.c.restore();
    let clip=abs(d,b);
    for (_,r) in &mut d.hits[start..]{
        let (x,y)=(r.x.max(clip.x),r.y.max(clip.y));
        *r=Rect::new(x,y,r.right().min(clip.right())-x,r.bottom().min(clip.bottom())-y);
    }
    d.hits.retain(|(_,r)|r.width>0.&&r.height>0.);
}
// Two uninterrupted background regions let the agent grab empty space on
// either side of the content. Pick their division from the actual foreground
// layout. The union always covers the entire pan surface.
pub(super) fn backdrop(d:&mut Draw<'_>,v:Rect,start:usize){
    let area=abs(d,v);
    let regions=|t:f64,vertical:bool|if vertical{
        [Rect::new(area.x,area.y,area.width*t,area.height),
         Rect::new(area.x+area.width*t,area.y,area.width*(1.-t),area.height)]
    }else{
        [Rect::new(area.x,area.y,area.width,area.height*t),
         Rect::new(area.x,area.y+area.height*t,area.width,area.height*(1.-t))]
    };
    let split=[false,true].into_iter().find_map(|vertical|{
        // Keep the largest balanced pair that also works for a dense diagram.
        (0..=45).flat_map(|i|[0.5+i as f64/100.,0.5-i as f64/100.])
            .map(|t|regions(t,vertical)).find(|pair|pair.iter().all(|b|
                b.width.min(b.height)>=18.&&!d.hits[start..].iter().any(|(_,h)|
                pointer::inside(*h,(b.center_x(),b.center_y())))))
    }).unwrap_or_else(||regions(0.5,false));
    for (n,b) in split.into_iter().enumerate(){
        d.hits.insert(start+n,(A::Work(W::Scene(if n==0{Scroll}else{Pan})),b));
    }
}
pub(super) fn wire(d:&mut Draw<'_>,a:(f64,f64),b:(f64,f64),color:&str,width:f64){
    let dist=((b.0-a.0).abs()*0.5).max(23.);
    d.c.begin_path();d.c.move_to(a.0,a.1);
    d.c.bezier_curve_to(a.0+dist,a.1,b.0-dist,b.1,b.0,b.1);
    d.c.set_stroke_color(color);d.c.set_stroke_width(width);d.c.stroke();
}

// The same treatments fit a node, formula or sidecar. A face changes
// only the visual title and its grip. Controls keep their own hit geometry.
pub(super) fn face(d:&mut Draw<'_>,s:&State,r:Rect,title:&str,accent:&str){
    swatch(d,s.kind==Execution,s.skin,r,title,accent);
}
pub(super) fn swatch(d:&mut Draw<'_>,night:bool,skin:usize,r:Rect,title:&str,accent:&str){
    let c=if night{LIGHT}else{INK};
    match skin{
        0=>{}
        1=>{
            flat(d,r,if night{"#32353f"}else{"#e6e9f1"},2.);
            d.rect(accent,r.x,r.y,r.width,2.,0.);
        }
        2=>{
            let u=r.inset(2.);
            shadow(d,u,u.height/2.);
            wash(d,u,u.height/2.,if night{"#515560"}else{WHITE},if night{"#30333c"}else{"#f0eefb"});
            d.dot(accent,r.x+13.,r.center_y(),3.4);
        }
        3=>{
            wash(d,r,5.,"#555866","#20232d");
            d.rect("#ffffff45",r.x+5.,r.y+1.,r.width-10.,1.,0.);
            for i in 0..3{d.dot("#ffffff84",r.x+11.,r.center_y()+i as f64*4.-4.,1.1);}
        }
        5=>{
            wash(d,r,4.,"#bc5346","#651f2b");
            d.path("#ffd2be",&[(r.x+7.,r.center_y()),(r.x+11.,r.center_y()-4.),(r.x+15.,r.center_y()),(r.x+11.,r.center_y()+4.)],0.);
        }
        _=>{
            wash(d,r,6.,"#fffffffb","#d7ddf0e2");
            d.rect("#8087b24a",r.x+5.,r.bottom()-1.,r.width-10.,1.,0.);
            if r.width>115.{for i in 0..3{d.dot(["#ef816b","#f6ba62","#73b897"][i],r.right()-11.-i as f64*10.,r.center_y(),3.4);}}
        }
    }
    let indent=if matches!(skin,2|3|5){22.}else{10.};
    let inset=if skin==4&&r.width>115.{42.}else{9.};
    fitted(d,title,r.x+indent,r.center_y(),r.width-indent-inset,if r.width<106.{11}else{13},match skin{3|5=>WHITE,4=>INK,_=>c});
}

fn primary(d:&mut Draw<'_>,s:&State,r:Rect,l:&mut Layout,editor:bool){
    l.area=abs(d,r);l.scale=d.scale;
    clipped(d,r,|d|match s.kind{
        Touch=>mobile::book(d,s,r,l,editor),
        Mind=>branches::board(d,s,r,l),
        Route=>routes::board(d,s,r,l),
        Execution=>graph::canvas(d,s,r,l,editor),
    });
}
fn outline(d:&mut Draw<'_>,s:&State,b:Rect){
    clipped(d,b,|d|match s.kind{
        Execution=>graph::outline(d,s,b),Mind=>branches::outline(d,s,b),Route=>routes::outline(d,s,b),_=>{}
    });
}
pub(super) fn detail(d:&mut Draw<'_>,s:&State,r:Rect){
    clipped(d,r,|d|match s.kind{
        Execution=>graph::inspector(d,s,r),
        Mind=>branches::inspector(d,s,r),
        Route=>routes::inspector(d,s,r),
        Touch=>mobile::inspector(d,s,r),
    });
}
fn side(d:&mut Draw<'_>,s:&State,r:Rect,editor:bool){
    let fg=if s.kind==Execution{LIGHT}else{INK};
    let title=if s.kind==Execution{"Свойства"}else{"Подробно"};
    let head=Rect::new(r.x+5.,r.y+5.,r.width-80.,29.);
    if s.skin==0||s.skin==5{d.label(title,r.x+13.,head.center_y(),14,fg);}
    else{hit(d,Grip,head);face(d,s,head,title,"#968cff");}
    if !editor{
        link(d,Enlarge,Rect::new(r.right()-70.,r.y+3.,32.,32.),"↗",fg);
        link(d,Unpin,Rect::new(r.right()-36.,r.y+3.,32.,32.),"×",fg);
    }
    d.rect("#8d98b338",r.x,r.y+39.,r.width,1.,0.);
    detail(d,s,Rect::new(r.x+12.,r.y+51.,r.width-24.,r.height-60.));
}
impl Boring{
    pub(in crate::boring) fn scene_view(&self,d:&mut Draw<'_>,r:Rect){
        let s=self.work.scene().unwrap();
        let doc=&self.work.doc;
        let mut l=Layout::default();
        let night=s.kind==Execution;
        let gap=if s.islands{12.}else{0.};
        let radius=if s.islands{9.}else{0.};
        l.gap=gap;
        let mut b=r.inset(gap);
        flat(d,r,if night{"#101116"}else{"#d9dfea"},0.);
        if s.glass{
            wash(d,r,0.,if night{"#542a70"}else{"#c1d5fc"},if night{"#146460"}else{"#75c8c0"});
            d.path("#7487fc63",&[(r.x,r.bottom()),(r.right(),r.y),(r.right(),r.y+r.height*0.38)],0.);
        }
        let narrow=r.width<786.;
        let left=if narrow{s.drawer==Some(0)}else{s.tree&&s.kind!=Touch};
        let right=if narrow{s.drawer==Some(1)}else{s.pin};
        let drawer=narrow&&(left||right);
        let mut pane=[None;2];
        for i in 0..2{
            if !(if i==0{left}else{right}){continue}
            let max=if drawer{(b.width-42.).min(344.)}else{(b.width-350.-gap-if i==0&&right{214.}else{0.}).min(518.)};
            let default=if i==0{r.width*0.17}else{r.width*0.25};
            let width=if drawer{max}else{(if s.widths[i]==0.{default.max(if i==0{184.}else{258.})}else{s.widths[i]})
                .clamp(if i==0{164.}else{202.},max.max(202.))}.round();
            l.lanes[i]=width;
            pane[i]=Some(Rect::new(if i==0{b.x}else{b.right()-width},b.y,width,b.height));
            if !drawer{
                b.width-=width+gap;
                if i==0{b.x+=width+gap;}
            }
        }
        let base=if night{"#222429"}else{WHITE};
        flat(d,b,base,radius);
        self.meter.panel(d,doc,&doc.panels[0],b);
        d.c.save();d.c.begin_path();d.c.rounded_rect(b.x,b.y,b.width,b.height,radius);d.c.clip();
        primary(d,s,b,&mut l,false);
        d.c.restore();
        l.area=abs(d,r);
        self.work.viewport.set(l.area);
        for (i,p) in pane.into_iter().enumerate(){
            let Some(p)=p else{continue};
            if drawer{
                d.hits.clear();flat(d,r,"#0a142f6c",0.);
                let outside=if i==0{Rect::new(p.right(),r.y,r.right()-p.right(),r.height)}
                    else{Rect::new(r.x,r.y,p.x-r.x,r.height)};
                hit(d,Shade,outside);
            }
            if let Some(panel)=doc.panels.get(if i==0{2}else{1}){self.meter.panel(d,doc,panel,p);}
            flat(d,p,if !s.glass{base}else if night{"#15161eb4"}else{"#ffffffbd"},radius);
            if i==0{outline(d,s,p);}
            else{clipped(d,p,|d|side(d,s,p,false));}
            if drawer{continue}
            let x=if i==0{p.right()+gap/2.}else{p.x-gap/2.};
            let pad=if self.story.touch{9.}else{5.};
            let active=hit(d,Resize(i),Rect::new(x-pad,p.y,pad*2.,p.height));
            let fg=if active{"#689bff"}else if night{"#101116"}else{"#ccd5df"};
            if active||!s.islands{d.rect(fg,x,p.y,1.,p.height,0.);}
            if self.meter.active(){
                let edge=if i==0{"left"}else{"right"};
                self.meter.seam(json!({"id":A::Work(W::Scene(Resize(i))).id(self),"axis":"x","path":edge,"side":edge,
                    "gap":gap,"width":1,"paint_px":if active||gap==0.{d.scale}else{0.},"color":fg,
                    "line":coords(abs(d,Rect::new(x,p.y,1.,p.height))),"mode":"pinned","open":true,"draggable":true,"fold_on_drag":false}));
            }
        }
        s.layout.set(l);
    }

    pub(in crate::boring) fn scene_widget(&self,d:&mut Draw<'_>,p:&workshop::Panel,r:Rect)->bool{
        let Some(s)=self.work.scene()else{return false};
        let doc=&self.work.doc;
        let owner=doc.panels[0].id;
        let c=&atlas::CASES[doc.case.unwrap()];
        if p.id!=owner&&(p.source!=Some(owner)||!doc.panels.iter().find(|q|q.kind==p.kind&&q.source==Some(owner))
            .is_some_and(|q|q.id==p.id)||!c.panes[1..].iter().any(|k|atlas::kind(*k)==Some(p.kind))){return false}
        let dark=s.kind==Execution;
        flat(d,r,if dark{DARK}else{WHITE},0.);
        if r.width<160.||r.height<142.{d.mid(&p.name,r.center_x(),r.center_y(),13,GREY);return true}
        if p.id==owner{
            let mut l=Layout::default();
            primary(d,s,r,&mut l,true);
            s.layout.set(l);
        }else if p.kind==15{clipped(d,r,|d|side(d,s,r,true));}
        else{outline(d,s,r);}
        true
    }
}
