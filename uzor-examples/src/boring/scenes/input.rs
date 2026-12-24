use super::*;

impl State{
    fn select(&mut self,n:usize){
        match self.kind{
            Touch=>self.calc.show(n),
            Route=>self.routes.choose(Node(n)),
            Mind=>{self.ideas.edit=None;self.ideas.map.selected=n;}
            Execution=>self.program.selected=n,
        }
    }
    fn change(&mut self,op:Op,now:u64){
        if self.picker.take().is_some()&&matches!(op,Outside(_)|Back|Close){return}
        if op==Insert||op==Color&&matches!(self.kind,Mind|Route){
            self.picker=Some(op);return
        }
        if self.tray{
            self.tray=false;
            if matches!(op,Outside(_)|Back|Close){return}
        }
        if let Menu|Sub(_)=op{
            self.menu=match op{Menu=>1,Sub(n)=>n+2,_=>unreachable!()};
            self.ideas.edit=None;
            return
        }
        if matches!(op,Outside(_)|Back|Close|Cancel){
            if self.menu>0{self.menu-=1;}
            else if self.depth>0{self.depth-=1;}
            else if self.calc.pages.pop().is_some(){self.calc.scroll=0.;}
            return
        }
        self.menu=0;
        match op{
            Preview=>{self.phone=!self.phone;self.drawer=None;}
            Tray=>self.tray=true,
            Skin(n)=>{self.skin=n;self.inform(FACES[n],now);}
            Islands=>{self.islands=!self.islands;self.inform(if self.islands{"Острова · 12 px"}else{"Стык · 1 px"},now);}
            Glass=>{self.glass=!self.glass;self.inform(if self.glass{"Сквозной фон"}else{"Сплошной фон"},now);}
            Sprout=>self.change(Add,now),
            Tree=>{
                if self.layout.get().area.width<786.{self.drawer=Some(0);}else{self.tree=!self.tree;}
            }
            Shade=>self.drawer=None,
            Pin|Unpin=>{
                self.pin=op==Pin;self.depth=0;
                self.drawer=(self.pin&&self.layout.get().area.width<786.).then_some(1);
                self.inform(if self.pin{"Панель закреплена"}else{"Панель откреплена"},now);
            }
            Enlarge|Expand=>{self.depth=1;self.shifts[1]=(0.,0.);self.ideas.edit=None;}
            Pop=>{self.window=true;self.depth=0;self.shifts[0]=(0.,0.);}
            Return=>{self.window=false;self.inform("Окно возвращено",now);}
            Reset=>{self.depth=2;self.shifts[2]=(0.,0.);}
            Confirm=>{
                let clean=State::new(self.kind);
                self.program=clean.program;self.ideas=clean.ideas;self.routes=clean.routes;self.calc=clean.calc;
                self.pan=(0.,0.);self.zoom=1.;self.depth=1;
                self.inform("Исходные значения восстановлены",now);
            }
            Node(_) if self.kind==Touch=>self.calc.formula=!self.calc.formula,
            Choose(n) if self.kind==Route=>{self.routes.choose(Edge(n));self.drawer=None;}
            Choose(n)|Node(n)=>{self.select(n);self.drawer=None;}
            Zoom(up)=>self.zoom=(self.zoom*if up{1.15}else{1./1.15}).clamp(0.55,2.4),
            Home if self.kind==Touch=>self.calc.show(0),
            Home=>{self.pan=(0.,0.);self.zoom=1.;}
            Pan|Scroll if self.kind==Route=>self.routes.choose(op),
            Move(_)|Scroll|Grip|Resize(_)|Track(_)=>{}
            Edge(_) if self.kind==Route=>{self.routes.choose(op);self.drawer=None;}
            _=>match self.kind{
                Touch=>self.calc.change(op),
                Route=>if let Some(msg)=self.routes.change(op){self.inform(msg,now);},
                Mind=>if let Some(msg)=self.ideas.change(op){self.inform(msg,now);},
                Execution=>self.program.change(op),
            }
        }
    }
}
impl Boring{
    pub(in crate::boring) fn scene_action(&mut self,op:Op){
        if let Some(s)=self.work.scene_mut(){
            if s.ideas.edit.is_some()&&op!=Rename{s.ideas.commit();}
            if op!=Rename{s.routes.commit();}
            if op==Shade{s.toast=None;}
            s.change(op,self.clock);
            self.story.detached=s.window&&cfg!(not(target_arch="wasm32"))&&self.mount.is_none();
        }
    }
    pub(in crate::boring) fn scene_cancel(&mut self){
        if let Some(s)=self.work.scene_mut(){s.drag=None;}
    }
    pub(in crate::boring) fn scene_key(&mut self,key:&KeyInput)->bool{
        if self.work.overlay!=Overlay::None||self.work.typing.is_some(){return false}
        let Some(s)=self.work.scene_mut()else{return false};
        if s.kind==Route&&s.routes.key(key){self.revision+=1;return true}
        if let Some(text)=&mut s.ideas.edit{
            match key.code{
                KeyCode::Escape=>s.ideas.edit=None,
                KeyCode::Enter=>s.ideas.commit(),
                KeyCode::Backspace=>{text.pop();}
                _=>text.extend(key.text.as_deref().unwrap_or("").chars().filter(|c|!c.is_control()).take(18-text.chars().count())),
            }
            self.revision+=1;return true
        }
        if key.code==KeyCode::Escape&&s.menu==0&&s.depth==0&&s.drawer.is_some(){
            self.activate(A::Work(W::Scene(Shade)));return true
        }
        if key.code==KeyCode::Escape&&s.drag.is_some(){
            self.cancel_drag();self.block_click=true;return true
        }
        if s.tray||s.picker.is_some()||s.menu>0||s.depth>0||key.code==KeyCode::Escape&&!s.calc.pages.is_empty(){
            if key.code==KeyCode::Escape{self.activate(A::Work(W::Scene(Back)));}
            return true
        }
        if matches!(s.kind,Mind|Route)&&s.drag.is_none()&&s.drawer.is_none()&&!key.mods.alt{
            if (key.mods.ctrl||key.mods.meta)&&matches!(key.code,KeyCode::Z|KeyCode::Y){
                self.activate(A::Work(W::Scene(if key.code==KeyCode::Y||key.mods.shift{Redo}else{Undo})));return true
            }
        }
        if s.kind==Mind&&s.drag.is_none()&&s.drawer.is_none()&&!key.mods.ctrl&&!key.mods.meta&&!key.mods.alt{
            if let Some(op)=s.ideas.shortcut(key.code){
                self.activate(A::Work(W::Scene(op)));return true
            }
        }
        false
    }
    pub(in crate::boring) fn scene_frame(&mut self,cx:&mut PanelCx<'_,PageSpec>,now:u64){
        if self.console||self.work.overlay!=Overlay::None{return}
        let Some(s)=self.work.scene_mut()else{return};
        if s.toast_at(now).is_some(){cx.out.request_frame();}
        if s.tray||s.picker.is_some()||s.menu!=0||s.depth!=0||s.drawer.is_some(){s.hint=None;return}
        if matches!(s.kind,Mind|Route){
            let pointer=cx.view.raw_pointer().filter(|_|s.drag.is_none()&&!self.down);
            s.hint=pointer.and_then(|p|self.hits.iter().rev().find(|(_,r)|pointer::inside(*r,p)))
                .and_then(|&(a,r)|{
                    let A::Work(W::Scene(op))=a else{return None};
                    if !matches!(op,Axis|Peer|Add|Color|Lock|Strong|Stroke|Rename|Fold(12)|Swap|Head|Insert
                        |Tree|Zoom(_)|Home|Undo|Redo|Expand|Pin|Menu){return None}
                    let start=s.hint.filter(|h|h.0==op&&h.1.x==r.x&&h.1.y==r.y).map(|h|h.2).unwrap_or(now);
                    Some((op,r,start))
                });
            if s.hint.is_some_and(|h|now.saturating_sub(h.2)<500){cx.out.request_frame();}
        }
        let dy=cx.view.scroll().1;
        if dy!=0.&&cx.view.raw_pointer().is_some_and(|p|pointer::inside(s.layout.get().canvas,p)){
            if s.kind==Touch{s.calc.scroll=(s.calc.scroll-dy*32.).clamp(0.,s.layout.get().scroll);}
            else{s.change(Zoom(dy>0.),now);}
            cx.out.request_frame();
        }
        if cx.view.clicks().is_empty()||self.block_click{return}
        let dbl=self.hits.iter().rev().map(|(a,_)|*a).find(|a|{
            let id=uzor::WidgetId::from(a.id(self));
            matches!(a,A::Work(W::Scene(Node(_)|Grip)))&&cx.view.clicked(&id)&&cx.view.click_count(&id)==2
        });
        if let Some(a)=dbl{
            self.scene_action(Expand);self.block_click=true;
            self.log(a,"bs/work/panel/scene/expand".into(),2,"double_click".into());
            cx.out.request_frame();
        }
    }
    pub(in crate::boring) fn scene_track(&mut self,i:usize,r:Rect,p:(f64,f64)){
        if let Some(s)=self.work.scene_mut(){
            let unit=((p.0-r.x)/r.width).clamp(0.,1.);
            s.calc.inputs[i]=if i==2{(unit*20.).round() as i32*5}else{(unit*20.).round() as i32*5-50};
        }
    }
    pub(in crate::boring) fn scene_drag(&mut self,op:Op,r:Rect,ev:Drag){
        let now=self.clock;
        let p=match ev{Drag::Start{pos,..}|Drag::Move{pos,..}|Drag::End{pos,..}=>pos};
        let end=matches!(ev,Drag::End{..});
        if let Track(i)=op{self.scene_track(i,r,p);}
        let Some(s)=self.work.scene_mut()else{return};
        let l=s.layout.get();
        if let Drag::Start{origin,..}=ev{
            let base=match op{
                Move(i)=>s.shifts[i],Resize(i)=>(l.lanes[i],0.),
                Scroll|Pan if s.kind==Touch=>(0.,s.calc.scroll),Scroll|Pan=>s.pan,
                Node(n) if s.kind==Execution=>s.program.offset[n],_=>Default::default()
            };
            s.toast=None;
            if s.kind==Route{s.routes.commit();}
            if s.kind==Mind{s.ideas.commit();}
            s.drag=Some(Gesture{op,at:p,origin,base});
        }
        let Some(mut g)=s.drag else{return};
        if g.op!=op{return}
        g.at=p;
        s.drag=(!end).then_some(g);
        let dx=p.0-g.origin.0;
        let dy=p.1-g.origin.1;
        let (x,y)=g.base;
        let scale=l.scale.max(0.01);
        match op{
            Move(i)=>s.shifts[i]=(x+dx,y+dy),
            Resize(i)=>s.widths[i]=(x+if i==0{dx/scale}else{-dx/scale}).clamp(166.,520.),
            Scroll|Pan if s.kind==Touch=>s.calc.scroll=(y-dy/scale).clamp(0.,l.scroll),
            Pan|Scroll=>s.pan=(x+dx/scale,y+dy/scale),
            End(from) if end&&s.kind==Route=>{
                let target=l.nodes.iter().position(|b|b.width>0.&&pointer::inside(*b,p));
                if let Some(msg)=s.routes.reconnect(from,target){s.inform(msg,now);}
            }
            Node(_)|Grip if end=>{
                if let Node(i)=op{if s.kind!=Touch{s.select(i);}}
                let target=l.nodes.iter().position(|b|b.width>0.&&pointer::inside(*b,p));
                if l.outside(p){
                    self.scene_action(Pop);
                }else if let (Mind,Node(i),Some(j))=(s.kind,op,target){
                    let msg=s.ideas.attach(i,j);
                    s.inform(msg,now);
                }else if let (Route,Node(n))=(s.kind,op){
                    if pointer::inside(l.canvas,p){s.routes.relocate(n,dx/s.zoom,dy/s.zoom,l.canvas);}
                }else if pointer::inside(l.drop(),p){
                    s.change(Pin,now);
                }else if let (Execution,Node(n))=(s.kind,op){
                    if pointer::inside(l.canvas,p){s.program.offset[n]=(x+dx/(scale*s.zoom),y+dy/(scale*s.zoom));}
                }
            }
            _=>{}
        }
        if end{self.block_click=true;self.record(A::Work(W::Scene(op)));}
    }
}
