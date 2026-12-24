//! Common pointer, scroll, typing and layout for the original companion view.
use uzor::{Rect,input::KeyCode,render::RenderContext,ui::{dom,style::State}};
use uzor_examples::human::{Palette,Product,WorkspaceInput,WorkspaceTarget};
use uzor_framework::{KeyInput,KeyState};
#[cfg(target_arch="wasm32")]
use crate::companion::Companion;
#[cfg(windows)]
use hq_app::companion::Companion;

// Theme only the system popup. Keep HQ's slots, hit IDs, glass preference and
// application paint callbacks intact, including the colors of the plots.
fn theme_body(root:&mut dom::El,p:Palette)->bool{
    let css=root.css.get_or_insert_with(String::new);
    // The companion emits an RGBA root in glass mode and an opaque RGB root in
    // compact mode. Map that choice onto the simulated OS rather than its app theme.
    let glass=css.split(';').filter_map(|s|s.trim().strip_prefix("background:#"))
        .any(|hex|hex.len()==8&&!hex.ends_with("ff"));
    // Tint each surface only once. An almost opaque card on an almost opaque
    // root would hide the window even if both colors contained an alpha channel.
    let (base,card,chat,control,hover,rule)=if !glass{("","","","","","")}
        else if p.dark{("7d","46","24","90","bf","80")}
        else{("76","38","23","9a","bf","78")};
    let (ink,sub)=if !glass{(p.ink,p.sub)}else if p.dark{("#ffffff","#e5e9f2")}
        else if p==Palette::for_theme(2){("#27190c","#392411")}else{("#101a28","#1b2c42")};
    let variables=format!(
        "background:{bg}{base};--ws-ink:{ink};--ws-sub:{sub};--ws-control:{button}{control};--ws-card:{tile}{card};--ws-side:{bg}{chat};--ws-hover:{over}{hover};--ws-rule:{line}{rule};--ws-accent:{accent};--ws-dim:{dim};--ws-action:{action};",
        bg=p.base,button=p.control,tile=p.card,over=p.hover,line=p.rule,accent=p.accent,dim=p.dim,action=p.action);
    let layout=css.split(';').filter(|v|!v.starts_with("background:")&&!v.starts_with("--ws-")).collect::<Vec<_>>().join(";");
    *css=variables+&layout;
    fn tint(el:&mut dom::El,p:Palette,outgoing:bool){
        let outgoing=outgoing||el.spec.contains(".outgoing");
        let value=match el.spec.as_str(){
            "div.bubble" if outgoing=>Some("#ffffff"),
            "div.agent-name"|"div.bubble"|"button.person"|"button.tray-button"=>Some(p.ink),
            "button.map-node.selected"|"span.task-active"|"span.task-review"|"span.task-returned"=>Some(p.accent),
            "span.task-done"=>Some(if p.dark{"#8fdfbe"}else{"#146650"}),
            "div.task-detail"=>{el.css.get_or_insert_with(String::new).push_str(&format!(";background:{}",p.control));None}
            _=>None,
        };
        if let Some(value)=value{el.css.get_or_insert_with(String::new).push_str(&format!(";color:{value}"));}
        if !p.dark{
            if let Some(s)=el.css.as_mut(){
                *s=s.replace("#66dfc8","#00715e").replace("#e9c18c","#934506");
            }
        }
        for child in &mut el.children{tint(child,p,outgoing);}
    }
    for child in &mut root.children{tint(child,Palette{ink,sub,..p},false);}
    glass
}

#[derive(Default)]
pub(super) struct Flyout{
    pub widget:Product,
    hover:String,
    pub scroll:f64,
    sheet:Option<uzor::ui::style::Sheet>,
}
impl Flyout{
    pub fn key(&self,view:&Companion,key:&KeyInput){
        if key.state!=KeyState::Down{return;}
        match key.code{
            KeyCode::Enter=>view.submit(),
            KeyCode::Backspace=>view.backspace(),
            _=>if let Some(s)=&key.text{view.text(s);},
        }
    }
    pub fn paint(&mut self,view:&Companion,c:&mut dyn RenderContext,i:WorkspaceInput)->Vec<WorkspaceTarget>{
        let area=i.area;
        let w=(area.width-22.).clamp(150.,430.);
        let limit=(area.height-82.).clamp(80.,960.);
        if self.widget!=i.widget{
            self.widget=i.widget;
            self.scroll=0.;
            self.hover.clear();
        }
        if i.widget!=Product::Multi{view.select(i.widget.key());}
        let mut body=view.body();
        if i.widget!=Product::Multi{
            // The product widget is a single destination. Multi-app actions
            // remain on the separate companion instance.
            fn trim(el:&mut dom::El){
                el.children.retain(|child|child.id.as_deref()!=Some("ws:beside"));
                for child in &mut el.children{trim(child);}
            }
            trim(&mut body);
            if let Some(head)=body.children.iter_mut().find(|el|el.spec=="div.ws-switch"){
                head.children.retain(|el|el.spec=="span.ws-title"||el.spec=="button.ws-mark.selected");
                for child in &mut head.children{
                    child.tab=false;
                    child.id=None;
                    if child.spec=="span.ws-title"{
                        child.text=Some(i.widget.name().to_owned());
                        child.css=Some("text-align:left;margin-left:6px".into());
                    }
                }
                if i.widget==Product::Hatchery{
                    head.children.push(dom::El::new("button.tray-button").id("ws:open").tab()
                        .name("Открыть Hatchery").text("Открыть").css("min-height:28px;padding:4px 12px"));
                }
            }
        }
        let glass=theme_body(&mut body,i.palette);
        let sheet=self.sheet.get_or_insert_with(||view.sheet());
        let full=dom::lay_out_in(c,sheet,&body,0.,0.,w,Some(Rect::new(0.,0.,w,limit)),&|id|{
            if self.hover==id{if i.down{State::ACTIVE}else{State::HOVER}}else{State::NONE}
        });
        let h=full.root.height.ceil().clamp(1.,limit);
        let (x,y)=(area.right()-w-11.,area.bottom()-h-64.);
        let p=i.point.map(|(u,v)|(u-x,v-y)).filter(|&(u,v)|u>=0.&&u<w&&v>=0.&&v<h);
        let wheel=i.wheel.1;
        if wheel!=0.&&p.is_some(){
            let chat=full.rect("chat-history").zip(p).is_some_and(|(r,(a,b))|a>=r.x&&a<=r.right()&&b+self.scroll>=r.y&&b+self.scroll<=r.bottom());
            if !chat||!view.scroll_chat(if wheel>0.{1}else{-1}){self.scroll-=wheel*36.;}
        }
        self.scroll=self.scroll.clamp(0.,(full.root.height-h).max(0.));
        let tree=full.moved(0.,-self.scroll);
        let hit=p.and_then(|(a,b)|tree.hit(a,b));
        view.pointer(p);
        view.hover(hit);
        self.hover=hit.unwrap_or("").to_string();
        c.save();c.translate(x,y);
        if glass{
            // The web compositor separately filters the live iframe below this canvas.
            c.blur_backdrop(0.,0.,w,h,4.,19.);
        }
        c.begin_path();c.rounded_rect(0.,0.,w,h,19.);c.clip();
        dom::paint(c,&tree);
        view.paint(c,&tree,i.seconds,false);
        c.restore();
        if glass{
            c.save();
            c.set_stroke_width(1.);
            c.set_stroke_color(if i.palette.dark{"#ffffff4d"}else{"#ffffff95"});
            c.stroke_rounded_rect(x+0.5,y+0.5,w-1.,h-1.,19.);
            c.restore();
        }
        let mut targets=vec![WorkspaceTarget{id:"body".into(),name:if i.widget==Product::Multi{"Мультивиджет"}else{i.widget.name()}.into(),rect:Rect::new(x,y,w,h)}];
        for id in tree.tabbable(){
            if let Some(r)=tree.rect(id){
                let (top,bottom)=(r.y.max(0.),r.bottom().min(h));
                if bottom>top&&r.width>0.{targets.push(WorkspaceTarget{id:id.into(),name:id.into(),
                    rect:Rect::new(x+r.x,y+top,r.width,bottom-top)});}
            }
        }
        targets
    }
}
