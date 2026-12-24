//! A figure has a single model. Inline, companion and full are presentations.
//! Only the framework decides when pointer releases constitute a double click.
use super::*;
use blocks::{Block,Content,Op};
use data::Command;

impl Block{
    pub(super) fn supports_views(&self,work:&Workshop)->bool{
        match self.content{
            Content::Trace{..}|Content::Plot{..}|Content::Series{..}=>true,
            Content::Panel{panel,..}=>work.doc.get(panel).is_some_and(|p|p.kind==9),
            _=>false,
        }
    }
}

impl Boring{
    pub(super) fn figure_clicks(&mut self,cx:&mut PanelCx<'_,PageSpec>){
        if self.story.blocks.full.is_some()||self.console||self.work.overlay!=Overlay::None||self.block_click{
            self.story.previous_click=None;
            return
        }
        let Some(t)=self.work.thread().filter(|t|!t.blocks.is_empty())else{return};
        if cx.view.clicks().is_empty(){return}
        let Some((a,_))=self.hits.iter().rev().copied().find(|(a,_)|{
            cx.view.clicked(&uzor::WidgetId::from(a.id(self)))
        })else{self.story.previous_click=None;return};
        let prev=self.story.previous_click.replace(a);
        let widget=uzor::WidgetId::from(a.id(self));
        if prev!=Some(a)||cx.view.click_count(&widget)!=2||cx.view.click_position(&widget).is_none(){return}
        let id=match a{
            A::Work(W::Story(Act::Block(id,Op::Lift|Op::Shift|Op::Body|Op::Companion|Op::Scrub|Op::Trace|Op::Candle(_))|
                Act::Data(id,_,Command::Cell(_)|Command::Row(_)|Command::Range)))=>id,
            A::Work(W::Inspect(panel,_))=>{
                let Some(b)=t.blocks.iter().find(|b|matches!(b.content,Content::Panel{panel:p,..} if p==panel))else{return};
                b.id
            }
            _=>return,
        };
        if !t.blocks.iter().any(|b|b.id==id&&b.supports_views(&self.work)){return}
        self.story.previous_click=None;
        self.story.blocks.search=None;
        self.story.blocks.full=Some(id);
        self.story.blocks.full_scroll=0.;
        self.block_click=true;
        self.log(a,format!("bs/work/panel/thread/block/{id}/full"),2,"double_click".into());
        cx.out.request_frame();
    }

    pub(in crate::boring) fn full_navigation(&mut self,key:KeyCode){
        let rt=&mut self.story.blocks;
        let delta=match key{
            KeyCode::PageUp=>-165.,KeyCode::PageDown=>165.,
            KeyCode::ArrowUp=>-36.,KeyCode::ArrowDown=>36.,_=>return,
        };
        rt.full_scroll=(rt.full_scroll+delta).clamp(0.,rt.full_max.get());
    }
    pub(in crate::boring) fn view_control(&mut self,id:u16,op:Op){
        let Some(b)=self.work.thread().and_then(|t|t.blocks.iter().find(|b|b.id==id))else{return};
        let rt=&mut self.story.blocks;
        if let (Op::Candle(i),Content::Panel{panel,..})=(op,&b.content){
            self.apply_work(W::Inspect(*panel,i));
            return
        }
        if rt.full!=Some(id)&&self.work.doc.face(panels::Target::Block(id)).is_none(){return}
        if op==Op::Pin{
            let pinned=rt.side==Some(id)&&rt.spot==Place::Side;
            rt.exit_full();
            if pinned{rt.dismiss();}else{self.locate_block(id,Place::Side);}
            return
        }
        let Some(c)=rt.controls.get_mut(&id)else{return};
        match (op,&b.content){
            (Op::ResetView,content)=>{
                c.data=data::State::default();
                c.selected=match content{Content::Plot{initial,..}=>Some(*initial),_=>None};
                rt.full_scroll=0.;
            }
            (Op::Numbers,Content::Series{..})=>c.data.hide_numbers=!c.data.hide_numbers,
            (Op::RowScale,Content::Series{..})=>c.data.by_row=!c.data.by_row,
            (Op::FocusRange,Content::Trace{spans,..})=>{
                let Some(s)=c.selected.and_then(|i|spans.get(i))else{return};
                let end=spans.iter().map(data::Span::end).max().unwrap_or(1) as f64;
                let width=(s.duration_ms as f64/end*1.12).clamp(0.01,1.);
                let center=(s.start_ms as f64+s.duration_ms as f64/2.)/end;
                let left=(center-width/2.).clamp(0.,1.-width);
                c.data.window=[left,left+width];
                if !c.data.visible(s){c.data.alerts=false;c.data.query.clear();}
                c.data.folded=false;
            }
            (_,Content::Plot{values,initial,..})=>{
                let current=c.selected.unwrap_or(*initial);
                c.selected=match op{
                    Op::Peak=>values.iter().enumerate().max_by_key(|(_,v)|*v).map(|(i,_)|i),
                    Op::Previous=>Some(current.saturating_sub(1)),
                    Op::Next=>Some((current+1).min(values.len()-1)),
                    _=>c.selected,
                }
            }
            _=>{}
        }
    }
}
