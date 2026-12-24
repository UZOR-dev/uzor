//! Pointer ownership is computed from the painted hit map, including the host transform.
use super::*;
use uzor::CursorIcon as Icon;

pub(crate) fn inside(r:Rect,p:(f64,f64))->bool{
    p.0>=r.x&&p.0<r.right()&&p.1>=r.y&&p.1<r.bottom()
}
impl Boring{
    /// Longest exposed segment along the handle centreline, in DevControl coordinates.
    /// A rail toggle or a cross handle painted later wins the same way it does in over().
    pub(super) fn split_aim(&self,path:u32,vertical:bool)->Option<[f64;2]>{
        let target=A::Work(W::Split(path,vertical));
        let index=self.hits.iter().rposition(|(a,_)|*a==target)?;
        let r=self.hits[index].1;
        let axes=|r:Rect|if vertical{(r.x,r.right(),r.y,r.bottom())}else{(r.y,r.bottom(),r.x,r.right())};
        let (lo,hi,start,end)=axes(r);
        let mid=(lo+hi)*0.5;
        let mut covered:Vec<_>=self.hits[index+1..].iter().filter_map(|(_,b)|{
            let (l,h,a,z)=axes(*b);
            (mid>=l&&mid<h&&z>start&&a<end).then_some((a.max(start),z.min(end)))
        }).collect();
        covered.sort_by(|a,b|a.0.total_cmp(&b.0));
        let mut cursor=start;
        let mut best=(0.,start);
        for (a,z) in covered.into_iter().chain([(end,end)]){
            if a-cursor>best.0{best=(a-cursor,(a+cursor)*0.5);}
            cursor=cursor.max(z);
        }
        let (x,y)=if vertical{(mid,best.1)}else{(best.1,mid)};
        (best.0>0.&&self.over((x,y))==Some(target)).then_some([x,y])
    }
    pub(crate) fn over(&self,p:(f64,f64))->Option<A>{
        self.hits.iter().rev().find(|(_,r)|inside(*r,p)).map(|(a,_)|*a)
    }
    pub(crate) fn app_layer(&self,a:A)->&'static str{
        use story::{blocks::Op,Place};
        if (self.inline_full()||self.story.blocks.full.is_some())&&!self.story.in_child{return "modal"}
        if let A::Work(W::Scene(op))=a{return self.scene_layer(op)}
        if let A::Work(W::Inline(op))=a{return self.inline_layer(op)}
        if matches!(a,A::Work(W::Surface(_,panels::Op::Menu(_)|panels::Op::Choose(..)|panels::Op::ToggleEditor|
            panels::Op::Cancel|panels::Op::Defaults))){return "editor"}
        if matches!(a,A::Work(W::Story(story::Act::Block(_,Op::Guest|Op::Element(_)|Op::Detail)))){return "web"}
        if let Some(owner)=self.panels.owner(a){
            if let Some(spec)=self.work.doc.face(owner){return spec.container.layer()}
        }
        match a{
            A::Work(_) if self.work.overlay!=Overlay::None=>"overlay",
            A::Work(W::Story(story::Act::Data(_,true,_)|
                story::Act::Block(_,Op::PaceDetail|Op::Rest|Op::Trace|Op::Point(_)|Op::Shift|Op::FloatBody|Op::Companion|Op::Candle(_))))=>{
                match self.story.blocks.spot{
                    Place::Window=>"window",Place::Side=>"sidebar",Place::Dock=>"dock",Place::Text=>"inline",
                }
            }
            A::Work(W::Story(story::Act::Block(..)))=>"inline",
            A::Work(W::Story(story::Act::Layout(_,story::layout::Action::Move)))=>"window",
            A::Work(W::Story(story::Act::Layout(..)))=>"inline",
            A::Work(W::Story(story::Act::Data(_,false,_)))=>"inline",
            A::Work(W::Story(_))=>"message",
            A::Work(W::Ink)=>"ink",
            A::Work(W::Split(..)|W::Cross(_)|W::Rail(_)|W::Move(_))=>"dock",
            A::Work(W::Band(_)|W::ToolAction(..))=>"toolbar",
            A::Work(op) if op.path().starts_with("work/panel/")=>"widget",
            _=>"app",
        }
    }
    pub(crate) fn app_icon(&self,a:A,pressed:bool)->Icon{
        match a{
            A::Work(W::Activate(id)) if self.work.thread().is_some_and(|t|t.owns(id))=>Icon::Default,
            A::Work(W::Scene(scenes::Op::Resize(_)|scenes::Op::Track(_)))=>Icon::ResizeHorizontal,
            A::Work(W::Scene(scenes::Op::Outside(_)))=>Icon::Default,
            A::Work(W::Scene(op)) if op.drag()=>if pressed{Icon::Grabbing}else{Icon::Grab},
            A::Work(W::Inline(inplace::Op::Resize(false)))=>Icon::ResizeHorizontal,
            A::Work(W::Inline(inplace::Op::Resize(true)))=>Icon::ResizeVertical,
            A::Work(W::Inline(inplace::Op::Plot))=>Icon::Crosshair,
            A::Work(W::Inline(inplace::Op::Backdrop(_)))=>Icon::Default,
            A::Work(W::Inline(op)) if op.drag()=>if pressed{Icon::Grabbing}else{Icon::Grab},
            A::Work(W::Split(_,true))=>Icon::ResizeHorizontal,
            A::Work(W::Cross(_))=>Icon::Move,
            A::Work(W::Surface(_,panels::Op::Move))=>Icon::Move,
            A::Work(W::Story(story::Act::Block(_,story::blocks::Op::Element(_))))=>Icon::PointingHand,
            A::Work(W::Story(story::Act::Block(_,story::blocks::Op::Guest|story::blocks::Op::Detail)))=>Icon::Default,
            A::Work(W::Surface(_,panels::Op::Grip))=>if pressed{Icon::Grabbing}else{Icon::Grab},
            A::Work(W::Surface(_,panels::Op::Shield|panels::Op::Outside|panels::Op::Cancel))=>Icon::Default,
            A::Work(W::Split(_,false))=>Icon::ResizeVertical,
            A::Work(W::Ink)=>Icon::Crosshair,
            A::Work(W::Story(story::Act::Block(_,story::blocks::Op::FloatBody|story::blocks::Op::Shield)))=>Icon::Default,
            A::Work(W::Story(story::Act::Layout(_,story::layout::Action::Move)))=>Icon::Move,
            A::Work(W::Story(story::Act::Layout(_,story::layout::Action::Dismiss|story::layout::Action::Surface)))=>Icon::Default,
            A::Work(W::Story(story::Act::Data(_,_,story::data::Command::Cell(_)|story::data::Command::Row(_))))=>
                if pressed&&self.story.blocks.full.is_none(){Icon::Grabbing}else{Icon::PointingHand},
            A::Work(W::Story(story::Act::Data(_,_,story::data::Command::Search)))=>Icon::Text,
            A::Work(W::Story(story::Act::Data(_,_,story::data::Command::Left|story::data::Command::Right)))=>Icon::ResizeHorizontal,
            A::Work(W::Story(story::Act::Block(_,story::blocks::Op::Scrub|story::blocks::Op::Trace)))=>Icon::Crosshair,
            A::Work(W::Story(story::Act::Block(_,story::blocks::Op::Zoom)))=>Icon::ZoomIn,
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
