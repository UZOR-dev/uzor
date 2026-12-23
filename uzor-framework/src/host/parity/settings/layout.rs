//! The neutral guest's composition. These slots drive painting and registration.
//! Input ancestry is queried from the coordinator independently.
use super::{Dialog, icon};
use crate::parity::Target;
use serde_json::{Value,json};
use uzor::render::RenderContext;

type Box4 = [f64;4];

pub(super) fn intersect([x,y,w,h]:Box4,[a,b,c,d]:Box4) -> Box4 {
    let (l,t) = (x.max(a),y.max(b));
    [l,t,((x+w).min(a+c)-l).max(0.),((y+h).min(b+d)-t).max(0.)]
}

pub(super) struct Slot {
    pub name:String,
    role:&'static str,
    label:String,
    binding:Option<&'static str>,
    parent:Option<&'static str>,
    pub layer:&'static str,
    pub rect:Box4,
    pub visible:Box4,
    pub hit:Option<Box4>,
    clips:Vec<Box4>,
    pub row:Option<i64>,
    pub blocked:Option<&'static str>,
    pub enabled:bool,
    paint_order:usize,
}

impl Slot {
    fn new(name:&str,role:&'static str,label:&str,parent:Option<&'static str>,layer:&'static str,
           rect:Box4,binding:Option<&'static str>) -> Self {
        Self { name:name.into(),role,label:label.into(),binding,parent,layer,rect,visible:rect,
            hit:None,clips:vec![],row:None,blocked:None,enabled:true,paint_order:0 }
    }

    fn control(mut self) -> Self { self.hit=Some(self.rect); self }

    fn clip(mut self, bounds:Box4) -> Self {
        self.clips.push(bounds);
        self.visible = intersect(self.visible,bounds);
        self.hit = self.hit.map(|r|intersect(r,bounds));
        self
    }

    pub fn json(&self, d:&Dialog, dpr:f64, reg:Option<&Value>) -> Value {
        let [x,y,w,h]=self.rect;
        let [px,py,_,_] = self.parent.and_then(|id|d.parts.iter().find(|p|p.name==id))
            .map_or([0.;4],|p|p.rect);
        let id = d.widget(&self.name);
        let input_parent = reg.and_then(|v|v.get("input_parent"));
        let gestures = if self.hit.is_none() { vec![] } else { match self.name.as_str() {
            "value" => vec!["click","hover","key","type"],
            "list"|"background" => vec!["click","hover","wheel"],
            "drag" => vec!["down","drag","move","up"],
            "shield" => vec![],
            _ => vec!["click","hover"],
        }};
        let scroll = match self.name.as_str() {
            "list" => json!({"offset":d.scroll,"extent":2200,"viewport":108}),
            "background" => json!({"offset":d.background_scroll,"extent":1118,"viewport":118}),
            _ => Value::Null,
        };
        let widget = d.scene.iter().find(|t|t.name==self.name && Some(t.clipped)==self.hit);
        let mut v = json!({"selector":self.name,"id":id,"role":self.role,"label":self.label,"masked":false,
            "component":"settings","slot":self.name,"binding":self.binding,"enabled":self.enabled,
            "layout_parent":self.parent,"input_parent":input_parent,"flat":widget.is_some() && reg.is_none_or(|v|v["flat"]==true),
            "registered":widget.is_some(),"registry":if widget.is_none() {None} else if d.legacy {Some("canvas")} else {Some("coordinator")},
            "overlay_owner":(self.layer=="popup").then_some("popup"),"layer":self.layer,
            "rect":self.rect,"local_rect":[x-px,y-py,w,h],"transform":[1,0,0,1,px,py],
            "padding":[0,0,0,0],"margin":[0,0,0,0],"visible":self.visible,"clip_chain":self.clips,
            "hit":widget.map(|t|t.clipped),"hit_extent":self.hit,"paint_order":self.paint_order,"dpr":dpr,
            "gestures":gestures,"scroll":scroll,"blocker":self.blocked,
            "overlay_policy":(self.layer=="popup").then_some("modal"),
            "clip_policy":if self.row.is_some() {"scroll"} else {"viewport"},
            "cursor":widget.map(|_|format!("{:?}",d.cursor_for(&self.name)))});
        if let Some(i)=self.row { v["family"]=json!("list.row"); v["instance"]=json!(i); }
        v
    }
}

impl Dialog {
    pub(super) fn widget(&self,name:&str) -> String {
        format!("{}.{name}", if self.legacy {"canvas"} else {"ui"})
    }

    pub(super) fn cursor_for(&self,name:&str) -> uzor::CursorIcon {
        if self.defect=="cursor" && name=="value" { uzor::CursorIcon::Default }
        else { icon(Some(name)) }
    }

    fn place(&mut self, slot:Slot) {
        let [w,h]=self.size;
        let mut s=slot.clip([0.,0.,w,h]);
        s.paint_order=self.parts.len();
        if self.popup && s.layer!="popup" &&
            !(s.name=="background" && matches!(self.defect.as_str(),"leak"|"wheel_leak")) {
            s.blocked=Some("popup");
        }
        if self.isolated && !matches!(s.name.as_str(),"settings"|"value") { return; }
        self.parts.push(s);
    }

    pub(super) fn compose(&mut self) {
        self.scene.clear();
        self.parts.clear();
        let [w,h]=self.size;
        let root=Some("settings");
        self.place(Slot::new("settings","root","Settings",None,"root",[0.,0.,w,h],None));
        self.place(Slot::new("panel","group","Settings",root,"dialog",[10.,12.,256.,218.],None));
        let panel=Some("panel");
        self.place(Slot::new("title","heading","Settings",panel,"dialog",[24.,20.,160.,28.],None));
        let field = |x,y| Slot::new("value","number","Value",if self.isolated {root} else {panel},
            "dialog",[x,y,116.,34.],Some("state.value")).control();
        let x=if self.defect=="shift_1px" {25.} else {24.};
        let edit=field(x,58.);
        let extra=(self.defect=="duplicate").then(||field(268.,58.));
        self.place(if self.defect=="clip_1px" {edit.clip([x,58.,115.,34.])} else {edit});
        if let Some(slot)=extra { self.place(slot); }
        self.place(Slot::new("popup","button","Options",panel,"dialog",[156.,58.,94.,34.],
            Some("interaction.overlays")).control());
        let list=[24.,106.,226.,108.];
        self.place(Slot::new("list","list","Items",panel,"dialog",list,Some("state.selected")).control());
        for i in self.scroll/22..=(self.scroll/22+5).min(99) {
            let y=106.+(i*22-self.scroll) as f64;
            let mut slot=Slot::new(&format!("row.{i}"),"listitem",&format!("Item {:02}",i+1),
                Some("list"),"dialog",[24.,y,220.,22.],Some("state.selected")).clip(list);
            slot.row=Some(i);
            if self.defect=="dead_row" && i==2 { slot.enabled=false;slot.blocked=Some("disabled"); }
            if slot.visible[3]>0. { self.place(slot); }
        }
        self.place(Slot::new("scrollbar","indicator","Scroll position",Some("list"),"dialog",
            [245.,106.+self.scroll as f64/2092.*87.,3.,21.],Some("interaction.scroll")));
        self.place(Slot::new("background","button","Behind",root,"background",[288.,102.,96.,118.],
            Some("state.background")).control());
        self.place(Slot::new("drag","slider","Position",root,"dialog",[24.,248.,198.,34.],
            Some("state.slider")).control());
        let mut save=Slot::new("save","button","Save",root,"dialog",[252.,248.,112.,34.],
            Some("effects.counts.save")).control();
        if let Some(hit)=&mut save.hit {
            hit[0]+=match self.defect.as_str() {"shift"=>8., "hit_1px"=>1., _=>0.};
        }
        self.place(save);
        if self.motion_enabled {
            self.place(Slot::new("progress","indicator","Save progress",root,"dialog",
                [252.+self.motion as f64,288.,20.,4.],Some("state.motion")));
        }
        if self.popup {
            self.place(Slot::new("shield","backdrop","Modal shield",root,"popup",[0.,0.,w,h],None).control());
            self.place(Slot::new("picker","dialog","Pick an option",root,"popup",[180.,98.,186.,98.],None));
            self.place(Slot::new("option","button","Choose",Some("picker"),"popup",[188.,111.,164.,32.],
                Some("interaction.overlays")).control());
        }
        for s in &self.parts {
            let Some(hit)=s.hit else { continue };
            if s.blocked.is_some() || hit[2]<=0. || hit[3]<=0. { continue; }
            self.scene.push(Target{name:s.name.clone(),widget:self.widget(&s.name),layer:s.layer.into(),
                bounds:if s.name=="save" {[hit[0],hit[1],112.,34.]} else {s.rect},clipped:hit});
        }
        // The leak fixture deliberately registers a receiving layer above the shield.
        if self.popup && self.defect=="leak" {
            if let Some(i)=self.scene.iter().position(|t|t.name=="background") {
                let t=self.scene.remove(i);
                self.scene.insert(1,t);
            }
        }
    }

    pub(super) fn draw(&self,c:&mut dyn RenderContext) {
        fn rect(c:&mut dyn RenderContext,color:&str,[x,y,w,h]:Box4) {
            c.set_fill_color(color);
            c.fill_rect(x,y,w,h);
        }
        fn text(c:&mut dyn RenderContext,color:&str,s:&str,x:f64,y:f64) {
            c.set_fill_color(color); c.fill_text(s,x,y);
        }
        let (bg,card,ink,soft,muted)=if self.theme=="dark" {
            ("#151622","#262837","#f7f6fc","#333648","#bec3dc")
        } else {
            ("#e9edf4","#ffffff","#182442","#eff3fa","#485979")
        };
        c.set_font("14px sans-serif");
        for s in &self.parts {
            let [x,y,w,h]=s.rect;
            if s.visible[2]<=0. || s.visible[3]<=0. { continue; }
            let clip=s.visible!=s.rect;
            if clip { c.save(); c.clip_rect(s.visible[0],s.visible[1],s.visible[2],s.visible[3]); }
            match s.name.as_str() {
                "settings"=>rect(c,bg,s.rect),
                "panel"=>rect(c,card,s.rect),
                "title"=>{
                    c.set_font("bold 17px sans-serif"); text(c,ink,&s.label,x,y+19.);
                    c.set_font("14px sans-serif");
                }
                "value"=>{
                    rect(c,if self.focus.as_deref()==Some("value"){&self.accent}else{soft},s.rect);
                    rect(c,card,[x+2.,y+2.,w-4.,h-4.]); text(c,ink,&self.draft,x+12.,y+16.);
                }
                "popup"=>{rect(c,soft,s.rect);text(c,ink,&s.label,x+18.,y+16.);}
                "list"=>rect(c,soft,s.rect),
                "scrollbar"=>rect(c,muted,s.rect),
                "background"=>{
                    rect(c,card,s.rect); text(c,muted,"Behind",x+12.,y+24.);
                    text(c,ink,&format!("Clicks {}",self.background),x+12.,y+56.);
                    text(c,muted,&format!("Y {}",self.background_scroll),x+12.,y+92.);
                }
                "drag"=>{
                    rect(c,muted,[x,y+15.,w,3.]);
                    rect(c,&self.accent,[x+self.slider as f64*1.86,y+7.,12.,19.]);
                }
                "save"|"option"=>{
                    rect(c,&self.accent,s.rect);
                    text(c,"#ffffff",&s.label,x+if s.name=="save"{38.}else{12.},y+16.);
                }
                "progress"=>rect(c,&self.accent,s.rect),
                "picker"=>{rect(c,card,s.rect);text(c,muted,"Esc to close",x+20.,y+75.);}
                _=>if let Some(row)=s.row {
                    if row==self.selected {rect(c,&self.accent,[x,y,w,21.]);}
                    text(c,if !s.enabled {muted} else if row==self.selected {"#ffffff"} else {ink},&s.label,x+10.,y+10.);
                }
            }
            if clip { c.restore(); }
        }
    }
}
