//! Logical guest state and input mapping shared by the two hosts.
use super::*;

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
pub(in crate::boring) struct Target{
    pub key:String,
    pub rect:[f64;4],
}
impl Target{
    pub fn valid(&self)->bool{
        let [x,y,w,h]=self.rect;
        !self.key.is_empty()&&self.key.len()<=48&&self.key.bytes().all(|c|c.is_ascii_alphanumeric()||b"._-".contains(&c))&&
            x>=0.&&y>=0.&&w>0.&&h>0.&&x+w<=1.0001&&y+h<=1.0001
    }
}
pub(in crate::boring) fn available()->bool{
    #[cfg(target_arch="wasm32")]
    {true}
    #[cfg(not(target_arch="wasm32"))]
    {native::Media::enabled()}
}
impl Control{
    pub(super) fn media_state(&self,b:&Block)->Option<Value>{
        if let Content::App{app,..}=&b.content{
            return Some(json!({"engine":app,"session":self.application.as_ref().map(|p|p.id),"targets":[]}))
        }
        if !matches!(b.content,Content::Video{..}|Content::Web{..}|Content::Audio{..}){return None}
        let mut engine="unavailable";
        let mut session=0;
        if self.status=="uzor"||matches!(&b.content,Content::Video{src,..} if src=="uzor:ridge"){engine="uzor";}
        #[cfg(target_arch="wasm32")]
        if engine!="uzor"&&matches!(self.status.as_str(),"mounted"|"ready"){
            engine="web";session=self.instance;
        }
        #[cfg(not(target_arch="wasm32"))]
        if self.media.live(){engine="dig2browser";session=self.media.identity();}
        Some(json!({"engine":engine,"session":session,"targets":self.targets.iter().enumerate()
            .filter(|(_,t)|t.valid()).take(64).map(|(i,t)|json!({"key":t.key,"rect":t.rect,
                "id":format!("bs/work/panel/thread/block/{}/element/{i}",b.id)})).collect::<Vec<_>>()}))
    }
    pub(super) fn media_event(&mut self,_id:u16,ev:Value){
        #[cfg(target_arch="wasm32")]
        port("media",json!([_id,ev]));
        #[cfg(not(target_arch="wasm32"))]
        if self.media.live(){self.media.push(ev);}
    }
}
impl Runtime{
    pub(in crate::boring) fn element_name(&self,id:u16,n:usize)->Option<&str>{
        Some(&self.controls.get(&id)?.targets.get(n)?.key)
    }
    pub(in crate::boring) fn guest_pointer(&mut self,id:u16,p:(f64,f64),kind:&str,arg:Value,detail:bool){
        let Some(c)=self.controls.get_mut(&id)else{return};
        let slots=self.placements.borrow();
        let Some(slot)=slots.iter().find(|r|r["id"]==id&&r["side"]==detail&&r["ghost"]!=true)else{return};
        let Ok([x,y,w,h])=serde_json::from_value::<[f64;4]>(slot["rect"].clone())else{return};
        let u=((p.0-x)/w.max(1.)).clamp(0.,1.);
        let v=((p.1-y)/h.max(1.)).clamp(0.,1.);
        c.media_event(id,json!([kind,u,v,arg,detail]));
    }
    pub(in crate::boring) fn guest_key(&mut self,key:&KeyInput)->bool{
        let Some(id)=self.web_focus else{return false};
        if key.code==KeyCode::Escape{self.web_focus=None;return false}
        if !self.placements.borrow().iter().any(|r|r["id"]==id){return false}
        let Some(c)=self.controls.get_mut(&id)else{return false};
        let code=format!("{:?}",key.code);
        if matches!(code.as_str(),"Enter"|"Backspace"|"Tab"|"ArrowDown"|"ArrowUp"|"ArrowLeft"|"ArrowRight"){
            c.media_event(id,json!(["key",code]));return true
        }
        if let Some(text)=key.text.as_ref().filter(|s|!s.is_empty()&&s.len()<=1024){
            c.media_event(id,json!(["text",text]));return true
        }
        false
    }
}
