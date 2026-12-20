//! Hit ownership for browser chrome, device surfaces and nested workspace content.
use super::*;
use uzor::CursorIcon as Icon;
use pointer::inside;

impl Human{
    pub(super) fn layer(&self,a:A)->&'static str{
        match a{
            A::Tab(_)|A::Back|A::Forward|A::Refresh|A::ExitWeb if self.recipe.web=>"browser",
            A::Weather|A::Forecast(_)|A::Status|A::Tray|A::Switcher|A::Frame(1|2|7)|A::NavBack|A::Recents|A::Home|A::Quick(_)|A::Theme(_)|A::Launch(_)|A::Shortcut(_)|A::Menu|A::Outside(_)=>"system",
            A::Frame(_)|A::Raise(_)=>"window",
            A::Work(W::Target(_)|W::Devices|W::Browser|W::Shell|W::Turn|W::Study|W::Resume)=>"system",
            A::Widget|A::AppWidget(_)|A::WidgetItem(_)|A::WidgetDismiss=>"widget",
            A::Guest=>self.guest.product.id(),
            _=>self.app.app_layer(a),
        }
    }
    pub(super) fn icon(&self,a:A,pressed:bool)->Icon{
        match a{
            A::Frame(3|4)=>Icon::ResizeVertical,
            A::Frame(5|6)=>Icon::ResizeHorizontal,
            A::Guest=>self.guest.cursor(),
            A::Brush=>Icon::Crosshair,
            A::Split if self.recipe.side==2=>Icon::ResizeVertical,
            A::Split=>Icon::ResizeHorizontal,
            A::Frame(0|11..=33)=>if pressed{Icon::Grabbing}else{Icon::Move},
            _=>self.app.app_icon(a,pressed),
        }
    }
    pub(super) fn pointer_snapshot(&self)->Value{
        let point=self.app.work.pointer;
        let hit=point.and_then(|p|self.app.over(p));
        let target=self.app.pressed.or(hit);
        let mut layer=target.map_or(if self.screen==HOME{"system"}else{"background"},|a|self.layer(a));
        let mut local=point;
        if let Some(p)=point{
            if !self.app.work.standalone&&!self.sys.covered()&&!self.guest.popup{
                if let Some(l)=self.sim.layout(self.device_area(self.app.area)).filter(|l|inside(l.screen,p)){
                    let y=if self.bottom_browser(){0.}else{self.top()};
                    let u=(p.0-l.screen.x)/l.scale;
                    let v=(p.1-l.screen.y)/l.scale;
                    let bar=self.recipe.web&&(v<y||self.bottom_browser()&&v>=l.screen.height/l.scale-self.top());
                    if target.is_none()&&self.screen!=HOME{layer=if bar{"browser"}else{"app"};}
                    local=Some((u,v-if layer=="browser"{0.}else{y}));
                }
            }
            if let Some((r,k))=self.guest.view.get().filter(|(r,_)|inside(*r,p)&&matches!(target,None|Some(A::Guest))){
                layer=self.guest.product.id();local=Some(((p.0-r.x)/k,(p.1-r.y)/k));
            }
        }
        let guest_hit=point.filter(|_|layer==self.guest.product.id()).and_then(|p|self.guest.target(p));
        let icon=target.map(|a|self.icon(a,self.app.down)).unwrap_or_default();
        json!({"surface":layer,"xy":point,"local":local,"down":self.app.down,
            "cursor":if layer==self.guest.product.id(){self.guest.cursor().css_name()}else{icon.css_name()},
            "guestHit":guest_hit,
            "hit":hit.map(|a|a.id(self)),"capture":self.app.pressed.map(|a|a.id(self)),"guest":self.guest.status()})
    }
}
