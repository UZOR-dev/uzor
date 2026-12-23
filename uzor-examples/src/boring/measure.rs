//! Opt-in live measurements. Rectangles use logical window coordinates throughout.
use super::*;
use canvas::rect_json;
use std::cell::RefCell;
use std::collections::BTreeMap;
mod paint;

#[derive(Default)]
pub(super) struct Meter{
    pub enabled:bool,pub collect:bool,
    pub scope:std::cell::Cell<&'static str>,
    #[cfg(feature="boring-inspection")]
    pub shooting:std::cell::Cell<bool>,
    frames:[RefCell<Option<Value>>;2],
    panels:RefCell<Vec<Value>>,seams:RefCell<Vec<Value>>,
}
fn intersect(a:Rect,b:Rect)->Option<Rect>{
    let x=a.x.max(b.x);let y=a.y.max(b.y);
    let w=a.right().min(b.right())-x;let h=a.bottom().min(b.bottom())-y;
    (w>0.&&h>0.).then_some(Rect::new(x,y,w,h))
}
fn rect(v:&Value)->Option<Rect>{
    Some(Rect::new(v[0].as_f64()?,v[1].as_f64()?,v[2].as_f64()?,v[3].as_f64()?))
}
fn area(r:Rect)->f64{r.width*r.height}
fn center(r:Rect)->(f64,f64){(r.center_x(),r.center_y())}

// Subtract actual foreground registrations, not all overlaps. The remaining
// rectangles are disjoint, including when several foreground controls overlap.
fn exposed(b:Rect,viewport:Rect,later:&[(A,Rect)])->(f64,Option<[f64;2]>,bool){
    let Some(v)=intersect(b,viewport)else{return (0.,None,false)};
    let mut pieces=vec![v];
    for (_,cover) in later.iter().rev(){
        if intersect(v,*cover).is_none(){continue}
        let mut next=Vec::new();
        for r in pieces{
            let Some(k)=intersect(r,*cover)else{next.push(r);continue};
            for p in [Rect::new(r.x,r.y,r.width,k.y-r.y),Rect::new(r.x,k.bottom(),r.width,r.bottom()-k.bottom()),
                Rect::new(r.x,k.y,k.x-r.x,k.height),Rect::new(k.right(),k.y,r.right()-k.right(),k.height)]{
                if p.width>0.&&p.height>0.{next.push(p);}
            }
        }
        pieces=next;
        if pieces.is_empty(){break}
    }
    let fraction=pieces.iter().map(|r|area(*r)).sum::<f64>()/area(b);
    let middle=pointer::inside(v,center(b))&&!later.iter().any(|(_,r)|pointer::inside(*r,center(b)));
    let best=pieces.into_iter().max_by(|a,b|area(*a).total_cmp(&area(*b)));
    let aim=best.map(|r|if middle{[b.center_x(),b.center_y()]}else{[r.center_x(),r.center_y()]});
    (fraction.clamp(0.,1.),aim,middle)
}
impl Meter{
    pub fn active(&self)->bool{self.enabled||self.collect}
    fn start(&self){self.scope.set("app");self.panels.borrow_mut().clear();self.seams.borrow_mut().clear();}
    pub fn panel(&self,d:&Draw<'_>,doc:&workshop::Document,p:&workshop::Panel,b:Rect){
        if !self.active(){return}
        let loc=doc.canvas.as_ref().and_then(|c|c.location(p.id));
        let path=loc.map(|v|v.0);
        let mut ancestors=vec![];
        if let Some(mut n)=path{while n>1{n/=2;ancestors.push(n);}ancestors.reverse();}
        let r=Rect::new(d.x+b.x*d.scale,d.y+b.y*d.scale,b.width*d.scale,b.height*d.scale);
        self.panels.borrow_mut().push(json!({"id":p.id,"kind":workshop::KINDS[p.kind],"rect":rect_json(r),
            "zone":workshop::ZONES[p.zone],"path":path,"tab":loc.map(|v|v.1),"parents":ancestors,"depth":path.map(u32::ilog2)}));
    }
    pub fn seam(&self,value:Value){self.seams.borrow_mut().push(value);}
    pub fn get(&self,child:bool)->Result<Value,String>{
        self.frames[usize::from(child)].borrow().clone().ok_or_else(||"enable measurements first with F8 or bs/work/measure".into())
    }
    pub fn clear(&self){for slot in &self.frames{slot.replace(None);}}
}
impl Boring{
    pub(super) fn toggle_meter(&mut self){
        if self.down||self.story.in_child{return}
        self.meter.enabled=!self.meter.enabled;
        self.meter.clear();
        if self.work.overlay==Overlay::Breakdown{self.work.overlay=Overlay::None;}
    }
    pub(super) fn metered_draw(&self,c:&mut dyn RenderContext,b:Rect,
        paint:impl FnOnce(&mut dyn RenderContext)->Vec<(A,Rect)>)->Vec<(A,Rect)>{
        if !self.meter.active(){return paint(c)}
        let badge=|hits:&[(A,Rect)]|{
            if !self.meter.enabled||self.story.in_child||b.width<=120.{return None}
            let mut r=Rect::new(b.center_x()-34.,b.y+8.,68.,24.);
            let mut best=f64::INFINITY;
            for step in 0..=(b.width/16.) as i32{
                let offset=(step+1)/2*if step%2==0{16}else{-16};
                let q=Rect::new(b.center_x()-34.+offset as f64,b.y+8.,68.,24.);
                if q.x<b.x+8.||q.right()>b.right()-8.{continue}
                let score=hits.iter().filter(|(a,_)|!matches!(a,A::Work(W::Activate(_)|W::Outside(_))))
                    .filter_map(|(_,h)|intersect(q,*h)).map(area).sum::<f64>();
                if score<best{r=q;best=score;}
                if best==0.{break}
            }
            Some((A::Work(W::Measure),r))
        };
        // Advance gets a recording painter with no font metrics in deterministic
        // HeadlessHost. Use the same URX text layout for hit registration as for the PNG.
        #[cfg(feature="boring-inspection")]
        if self.meter.collect&&!self.meter.shooting.get(){
            let mut hits=Vec::new();
            self.meter.start();
            uzor_framework::offscreen::render(1,1,1.,[0;4],|ctx|hits=paint(ctx))
                .expect("URX layout surface");
            let exit=badge(&hits);
            hits.extend(exit);
            return hits
        }
        self.meter.start();
        let mut trace=paint::Trace::new(c,b,&self.meter.scope);
        let mut hits=paint(&mut trace);
        let exit=badge(&hits);
        hits.extend(exit);
        let mut counts=BTreeMap::new();
        for (a,_) in &hits{*counts.entry(a.id(self)).or_insert(0usize)+=1;}
        let mut warnings=vec![];
        let mut targets=vec![];
        // PageApp owns an undecorated root. The headless host has no OS bezel.
        // Leave the host margin out of the available area of a press.
        let margin=if self.mount.is_none()&&!self.story.in_child{uzor_framework::LayoutPolicy::default().bezel_px}else{0.};
        let safe=b.inset(margin);
        for (i,&(a,r)) in hits.iter().enumerate(){
            let id=a.id(self);
            let (fraction,aim,middle)=exposed(r,safe,&hits[i+1..]);
            let duplicate=counts[&id]>1;
            if duplicate||aim.is_none()||!middle{
                warnings.push(json!({"id":id,"kind":if duplicate{"duplicate"}else if aim.is_none(){"covered"}else{"center_blocked"}}));
            }
            targets.push(json!({"id":id,"rect":rect_json(r),"available":intersect(r,safe).map(rect_json),"aim":aim,"center":middle,"visible_fraction":fraction,
                "duplicate":duplicate,"layer":self.app_layer(a),"draggable":a.draggable(),"cursor":self.app_icon(a,false).css_name()}));
        }
        let mut fonts=BTreeMap::<String,usize>::new();
        for (i,run) in trace.text.iter().enumerate(){
            if let Some(font)=run["font"].as_str(){*fonts.entry(font.into()).or_default()+=1;}
            if run["clip_x"].as_f64().unwrap_or_default()>1.{
                warnings.push(json!({"kind":"clipped_text","run":i}));
            }
        }
        let mut seams=self.meter.seams.take();
        for seam in &mut seams{
            if let Some(t)=targets.iter().find(|t|t["id"]==seam["id"]){
                seam["hit"]=t["available"].clone();seam["aim"]=t["aim"].clone();
                seam["hit_px"]=t["available"][if seam["axis"]=="x"{2}else{3}].clone();
            }
        }
        let frame=json!({"format":"uzor.bs.measure/1","viewport":rect_json(b),"bezel_px":margin,"dpr":trace.dpr(),
            "pointer":self.app_pointer(),"overlay":self.meter.enabled,"child":self.story.in_child,"clock_ms":self.clock,
            "panels":self.meter.panels.take(),"seams":seams,"fonts":fonts,"text":trace.text,
            "boxes":trace.boxes,"targets":targets,"warnings":warnings,"omitted":trace.omitted});
        drop(trace);
        if self.meter.enabled{self.measure_overlay(c,b,&frame,exit);}
        self.meter.frames[usize::from(self.story.in_child)].replace(Some(frame));
        hits
    }

    fn measure_overlay(&self,c:&mut dyn RenderContext,b:Rect,frame:&Value,exit:Option<(A,Rect)>){
        let mouse=self.work.pointer;
        let mut d:Draw=Surface{c,x:0.,y:0.,scale:1.,hot:self.hot,hits:vec![],geometry:None};
        let list=|k:&str|frame[k].as_array().unwrap().as_slice();
        let selected=mouse.and_then(|pt|list("targets").iter().rev().find(|t|rect(&t["rect"]).is_some_and(|r|pointer::inside(r,pt))));
        let glyph=mouse.and_then(|pt|list("text").iter().rev().find(|t|rect(&t["visible"]).is_some_and(|r|pointer::inside(r,pt))));
        let outline=|d:&mut Draw<'_>,r:Rect,tone:&str|{
            d.path(tone,&[(r.x,r.y),(r.right(),r.y),(r.right(),r.bottom()),(r.x,r.bottom()),(r.x,r.y)],1.);
        };
        d.c.save();d.c.clip_rect(b.x,b.y,b.width,b.height);
        for p in list("panels"){
            if let Some(r)=rect(&p["rect"]){outline(&mut d,r.inset(1.),"#b39bff");}
        }
        for t in list("targets"){
            let Some(r)=rect(&t["rect"])else{continue};
            let active=selected.is_some_and(|it|std::ptr::eq(it,t));
            let bad=t["aim"].is_null()||t["duplicate"]==true;
            let col=if bad{"#ff8275"}else if active{"#34edc4"}else if t["draggable"]==true{"#ffb456"}else{"#61c2ff78"};
            if active{d.rect("#21dcb928",r.x,r.y,r.width,r.height,0.);}
            outline(&mut d,r,col);
        }
        for seam in list("seams"){
            if let Some(r)=rect(&seam["hit"]){outline(&mut d,r,"#ffb456");}
        }
        if let Some(r)=glyph.and_then(|t|rect(&t["visible"])){outline(&mut d,r,"#fff49b");}
        let w=(b.width-20.).min(392.);
        if w>=200.&&b.height>=118.{
            let x=if mouse.is_some_and(|p|p.0>b.center_x())&&b.width>2.*w+30.{b.x+10.}else{b.right()-w-10.};
            let y=if mouse.is_some_and(|p|p.1>b.bottom()-122.&&p.0>x-4.){b.y+10.}else{b.bottom()-112.};
            d.rect("#121822f7",x,y,w,102.,9.);
            d.label("ИЗМЕРЕНИЯ   /   F8",x+13.,y+17.,11,"#74e3cf");
            d.end(&format!("{} × {} px",b.width.round(),b.height.round()),x+w-12.,y+17.,12,"#d7e1fb");
            let mut line=|s:&str,dy:f64,col:&str|{
                d.c.set_font("13px Inter");
                let t=uzor::ui::css_box::ellipsize(d.c,s,w-26.);
                d.label(&t,x+13.,y+dy,13,col);
            };
            let id=selected.and_then(|t|t["id"].as_str());
            line(id.unwrap_or("Наведи на надпись или элемент"),40.,"#f1f5ff");
            let detail=if let Some(s)=list("seams").iter().find(|s|s["id"].as_str()==id){
                format!("Линия {:.0}    ·    Зазор {:.0}    ·    Захват {:.1} px",s["paint_px"].as_f64().unwrap_or(0.),s["gap"].as_f64().unwrap_or(0.),s["hit_px"].as_f64().unwrap_or(0.))
            }else if let Some(t)=selected{
                let r=rect(&t["rect"]).unwrap();
                format!("x {:.0}   y {:.0}     {:.1} × {:.1} px    ·    доступно {:.0}%",r.x,r.y,r.width,r.height,t["visible_fraction"].as_f64().unwrap_or(0.)*100.)
            }else{format!("Панелей {}    ·    Целей {}    ·    Замечаний {}",list("panels").len(),list("targets").len(),list("warnings").len())};
            line(&detail,62.,"#c0d0e6");
            if let Some(t)=glyph{
                line(&format!("{}    ·    {}",t["font"].as_str().unwrap_or(""),t["text"].as_str().unwrap_or("")),84.,"#fff49b");
            }else{
                line("Бирюза — цель    ·    Оранжевый — захват",84.,"#a3b8cf");
            }
        }
        // The diagnostic card never steals a hit.
        if let Some((_,r))=exit{
            d.rect("#0e554f",r.x,r.y,r.width,r.height,6.);
            d.mid("F8  ×",r.center_x(),r.center_y(),13,"#ffffff");
        }
        d.c.restore();
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn occlusion_and_clipping_choose_a_reachable_point(){
        let r=Rect::new(0.,0.,100.,20.);
        let key=A::Work(W::Measure);
        let covers=[(key,Rect::new(40.,0.,30.,20.)),(key,Rect::new(50.,0.,40.,20.))];
        let viewport=Rect::new(10.,0.,100.,20.);
        assert_eq!(exposed(r,viewport,&covers),(0.4,Some([25.,10.]),false));
        assert_eq!(exposed(r,viewport,&[(key,r)]),(0.,None,false));
        assert_eq!(exposed(r,r,&[]),(1.,Some([50.,10.]),true));
    }
}
