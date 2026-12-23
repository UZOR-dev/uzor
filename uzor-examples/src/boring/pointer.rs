//! Pointer ownership is computed from the painted hit map, including the host transform.
use super::*;
use uzor::CursorIcon as Icon;

pub(crate) fn inside(r:Rect,p:(f64,f64))->bool{
    p.0>=r.x&&p.0<r.right()&&p.1>=r.y&&p.1<r.bottom()
}
impl Boring{
    pub(crate) fn over(&self,p:(f64,f64))->Option<A>{
        self.hits.iter().rev().find(|(_,r)|inside(*r,p)).map(|(a,_)|*a)
    }
    pub(crate) fn app_layer(&self,a:A)->&'static str{
        match a{
            A::Work(_) if self.work.overlay!=Overlay::None=>"overlay",
            A::Work(W::Ink)=>"ink",
            A::Work(W::Split(..)|W::Cross(_)|W::Rail(_)|W::Move(_))=>"dock",
            A::Work(W::Band(_)|W::ToolAction(..))=>"toolbar",
            A::Work(op) if op.path().starts_with("work/panel/")=>"widget",
            _=>"app",
        }
    }
    pub(crate) fn app_icon(&self,a:A,pressed:bool)->Icon{
        match a{
            A::Work(W::Split(_,true))=>Icon::ResizeHorizontal,
            A::Work(W::Cross(_))=>Icon::Move,
            A::Work(W::Split(_,false))=>Icon::ResizeVertical,
            A::Work(W::Ink)=>Icon::Crosshair,
            A::Work(W::Adjust(_)|W::Ratio(3)|W::Scroll(_))=>Icon::ResizeVertical,
            A::Work(W::Ratio(_)|W::Slide(_))=>Icon::ResizeHorizontal,
            A::Work(W::Write(_)|W::Compose(_))=>Icon::Text,
            A::Work(W::Brush(_)|W::Scrub(_))=>Icon::Crosshair,
            _ if a.draggable()=>if pressed{Icon::Grabbing}else{Icon::Grab},
            _=>Icon::PointingHand,
        }
    }
    pub(crate) fn app_pointer(&self)->Value{
        let point=self.work.pointer;
        let hit=point.and_then(|p|self.over(p));
        let target=self.pressed.or(hit);
        let layer=target.map_or("app",|a|self.layer(a));
        let icon=target.map(|a|self.icon(a,self.down)).unwrap_or_default();
        json!({"surface":layer,"xy":point,"local":point,"down":self.down,
            "cursor":icon.css_name(),"hit":hit.map(|a|a.id(self)),"capture":self.pressed.map(|a|a.id(self))})
    }
}
