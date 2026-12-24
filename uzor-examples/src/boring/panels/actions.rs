use super::*;
use super::Op::*;
use story::{Act,data::Command as Data,blocks::Op as BlockOp};
use uzor_framework::widgets::mobile::Drag;

impl Boring{
    pub(in crate::boring) fn external_panel(&self,id:Id)->bool{
        self.work.doc.face(Target::Panel(id)).is_some_and(|s|s.container!=Host::Origin)
    }
    pub(in crate::boring) fn surface_modal(&self)->bool{
        self.work.doc.surfaces.iter().any(|e|e.settings.container==Host::Modal)
    }
    pub(super) fn surface_blocked(&self)->bool{self.story.blocks.shielded()}
    pub(in crate::boring) fn panel_key(&mut self,key:&KeyInput)->bool{
        if self.work.overlay!=Overlay::None||self.work.typing.is_some()||self.down||self.surface_blocked(){return false}
        if key.code==KeyCode::F6{
            if let Some(t)=self.focused_target(){self.activate(A::Work(W::Surface(t,ToggleEditor)));return true}
        }
        if key.code!=KeyCode::Escape{return false}
        if self.panels.menu.take().is_some(){return true}
        if let Some(e)=self.work.doc.surfaces.iter().find(|e|e.settings.container==Host::Modal)
            .or_else(||self.work.doc.surfaces.iter().find(|e|e.settings.container==Host::Popover)){
            self.activate(A::Work(W::Surface(e.target,Back)));
            return true
        }
        false
    }

    // Resolve these at invocation as well as paint. No commands outlive the recipient.
    pub(in crate::boring) fn surface_tools(&self,t:Target)->Vec<(&'static str,W)>{
        let w=&self.work;
        match t{
            Target::Panel(i)=>{
                let Some(p)=w.doc.get(i)else{return vec![]};
                match p.kind{
                    0|1=>vec![("Порядок",W::Sort(i))],
                    2 if w.selected(i,&self.jobs).is_some()=>vec![("Открыть",W::Open(i))],
                    3|19|20=>{let src=w.parameter(i).0;vec![("− 5",W::Number(src,false)),("+ 5",W::Number(src,true))]}
                    5=>vec![("Изменить",W::Write(i))],
                    7=>vec![("Рамка",W::Sample(i)),("Сброс",W::Clear(i))],
                    8=>vec![("Написать",W::Compose(i))],
                    9=>vec![("Период",W::Primary(i))],
                    10=>vec![("Связь",W::Power(i))],
                    11=>vec![("Канал",W::Room(i,(w.route(i)+1)%6))],
                    12=>vec![("Пауза / пуск",W::Primary(i))],
                    13..=18=>{let v=w.route(w.entry_owner(i));vec![("Назад",W::Entry(i,(v+5)%6)),("Далее",W::Entry(i,(v+1)%6))]}
                    _=>vec![],
                }
            }
            Target::Block(i)=>{
                let block=|op|W::Story(Act::Block(i,op));
                let data=|cmd|W::Story(Act::Data(i,false,cmd));
                match t.kind(&w.doc){
                    "video"|"audio"=>vec![("Пуск / пауза",block(BlockOp::Play))],
                    "app"=>vec![("Назад",block(BlockOp::StepBack)),("Вперёд",block(BlockOp::StepNext))],
                    "web"=>vec![("Сбоку",W::Surface(t,SideView)),("Раскрыть",W::Surface(t,FullView))],
                    "trace"=>vec![("Сигналы",data(Data::Alerts)),("Приблизить",data(Data::In))],
                    "series"=>vec![("Числа",block(BlockOp::Numbers)),("По строкам",block(BlockOp::RowScale))],
                    "plot"=>vec![("Пик",block(BlockOp::Peak)),("Далее",block(BlockOp::Next))],
                    _=>vec![],
                }
            }
        }
    }

    pub(in crate::boring) fn surface_action(&mut self,t:Target,op:Op){
        if !t.valid(&self.work.doc){self.panels.menu=None;return}
        let mut doc=self.work.doc.clone();
        let mut spec=doc.face(t).unwrap_or_default();
        let mut focus=t;
        let editor=self.panels.editor;
        self.panels.menu=None;
        match op{
            Menu(i)=>{self.panels.menu=Some(i);return}
            Cancel|Select|Shield|Move=>return,
            ToggleEditor=>{self.panels.editor=!editor;return}
            Choose(0,j)=>{
                if let Some(target)=targets(&doc).get(j){self.panels.focus=Some(*target);}
                return
            }
            Choose(i,j)=>{
                let mut v=json!(spec);
                v[AXES[i-1]]=axes()[i-1][j].clone();
                let Ok(updated)=serde_json::from_value(v)else{return};
                spec=updated;
            }
            Defaults=>doc.surfaces.retain(|e|e.target!=t),
            First|Second=>{
                if let Some((_,a))=self.surface_tools(t).get(usize::from(op==Second)){
                    match *a{
                        W::Story(Act::Block(id,b @ (BlockOp::Play|BlockOp::StepBack|BlockOp::StepNext)))=>self.apply_work(W::Story(Act::Block(id,b))),
                        W::Story(Act::Block(id,b))=>self.view_control(id,b),
                        _=>self.apply_work(*a),
                    }
                }
                return
            }
            Collapse|Grip=>spec.collapsed=!spec.collapsed,
            Enlarge=>{spec.size=if spec.size==Size::Full{Size::Inline}else{Size::Full};spec.collapsed=false;}
            SideView=>{
                spec.container=if matches!(spec.container,Host::Left|Host::Right){Host::Origin}else{Host::Right};
                spec.collapsed=false;
            }
            FullView if spec.container!=Host::Modal=>{
                self.panels.restore=Some((t,spec.container));
                spec.container=Host::Modal;spec.collapsed=false;
            }
            Back|Home|Outside|FullView=>{
                spec.container=if op==Home{Host::Origin}else{
                    self.panels.restore.filter(|v|v.0==t).map_or(Host::Origin,|v|v.1)
                };
                spec.collapsed=false;
            }
        }
        if op!=Defaults{doc.assign(t,spec);}
        if let Some(modal)=doc.surfaces.iter().find(|e|e.settings.container==Host::Modal){focus=modal.target;}
        if let Err(err)=self.install_surfaces(doc,Some(focus),editor){
            self.work.notice=err;self.notice_at=self.clock;
        }
    }

    pub(in crate::boring) fn surface_drag(&mut self,t:Target,op:Op,ev:Drag){
        let Some(mut s)=self.work.doc.face(t)else{return};
        if let Drag::Start{origin,..}=ev{self.panels.drag=Some((t,origin,origin));return}
        let Some((target,a,_))=self.panels.drag else{return};
        if t!=target{return}
        let point=match ev{Drag::Move{pos,..}=>pos,Drag::End{pos,..}=>self.work.pointer.unwrap_or(pos),_=>return};
        self.panels.drag=Some((t,a,point));
        if !matches!(ev,Drag::End{..}){return}
        self.panels.drag=None;
        self.block_click=true;
        let Some(area)=self.panels.area.get()else{return};
        let scale=self.panels.scale.get().max(0.01);
        let rim=48.*scale;
        if op==Move{
            s.offset=[s.offset[0].saturating_add(((point.0-a.0)/scale).round() as i16),
                s.offset[1].saturating_add(((point.1-a.1)/scale).round() as i16)];
        }else if pointer::inside(area,point){
            s.container=if point.1>=area.bottom()-rim{Host::Dock}
                else if point.0<=area.x+rim{Host::Left}
                else if point.0>=area.right()-rim{Host::Right}
                else if point.1<=area.y+rim{Host::Window}
                else{Host::Origin};
        }else{return}
        let mut doc=self.work.doc.clone();doc.assign(t,s);
        if self.install_surfaces(doc,Some(t),self.panels.editor).is_ok(){
            self.record(A::Work(W::Surface(t,op)));
        }
    }
}
