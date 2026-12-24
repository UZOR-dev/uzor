//! Explicit delivery into a live ADE message. The project keeps attachment slots,
//! never local paths, file bytes, browser handles or network permissions.
use super::*;
use uzor_framework::{DropIntent,Intent,UnhandledInput};

pub(super) fn address(raw:&str)->Option<String>{
    let s=raw.trim();
    if s.len()>2048||s.chars().any(|c|c.is_whitespace()||c.is_control()||matches!(c,'\\'|'<'|'>'|'"')){return None}
    let (scheme,rest)=match s.split_once("://"){
        Some((scheme,rest)) if scheme.eq_ignore_ascii_case("https")=>("https",rest),
        Some((scheme,rest)) if scheme.eq_ignore_ascii_case("http")=>("http",rest),
        None if s.starts_with("www.")=>("https",s),
        _=>return None,
    };
    let authority=rest.split(['/','?','#']).next()?;
    if authority.is_empty()||authority.contains('@'){return None}
    let (name,port)=if authority.starts_with('['){
        let (ip,end)=authority[1..].split_once(']')?;
        ip.parse::<std::net::Ipv6Addr>().ok()?;
        (ip,if end.is_empty(){None}else{Some(end.strip_prefix(':')?)})
    }else{
        let mut parts=authority.split(':');
        let name=parts.next()?;
        let port=parts.next();
        if parts.next().is_some()||!name.contains('.')||name.trim_end_matches('.').split('.').any(|p|
            p.is_empty()||p.len()>63||!p.chars().all(|c|c.is_alphanumeric()||c=='-')){return None}
        (name,port)
    };
    if name.len()>253||port.is_some_and(|s|s.parse::<u16>().unwrap_or(0)==0){return None}
    let normalized=format!("{scheme}://{rest}");
    (normalized.len()<=2048).then_some(normalized)
}
fn site(url:String)->Content{
    let title=url.split_once("://").unwrap().1.split(['/','?','#']).next().unwrap().chars().take(36).collect();
    Content::Web{title,height:388,html:String::new(),url,scripts:false,
        fallback:"Сайт откроется в этой вкладке.".into()}
}
fn message(text:&str)->Vec<Content>{
    let text=text.trim();
    if let Some(url)=address(text){return vec![site(url)]}
    // Clear the next float only after placing the prose that follows a URL.
    let mut list=Vec::new();
    let mut start=0;
    for word in text.split_whitespace(){
        let candidate=word.trim_start_matches(['<','(']).trim_end_matches(['>',',',';','.','!']);
        let candidate=if word.starts_with('('){candidate.trim_end_matches(')')}else{candidate};
        let Some(url)=address(candidate)else{continue};
        let offset=word.as_ptr() as usize-text.as_ptr() as usize;
        let before=text[start..offset].trim();
        if !before.is_empty(){list.push(Content::Text{body:before.to_owned()});}
        list.push(site(url));
        start=offset+word.len();
    }
    let tail=text[start..].trim();
    if !tail.is_empty(){list.push(Content::Text{body:tail.to_owned()});}
    list
}
pub(super) fn attachment(name:&str)->Option<Content>{
    let title:String=std::path::Path::new(name).file_name()?.to_str()?.chars().filter(|c|!c.is_control()).take(36).collect();
    let src="local".to_owned();
    match name.rsplit_once('.')?.1.to_ascii_lowercase().as_str(){
        "png"|"jpg"|"jpeg"|"gif"|"webp"|"avif"=>Some(Content::Image{title,src}),
        "mp4"|"webm"|"m4v"|"mov"|"ogv"=>Some(Content::Video{title,src}),
        "wav"|"ogg"|"oga"|"flac"|"opus"|"mp3"|"m4a"|"aac"=>Some(Content::Audio{title,src,peaks:vec![]}),
        _=>None,
    }
}
impl Boring{
    fn feed_chat(&self)->Option<Id>{
        self.work.thread().filter(|t|!t.blocks.is_empty()).map(|t|t.chat)
    }
    fn intake_issue(&mut self,why:&str){
        self.story.blocks.intake_error=Some((self.clock,why.into()));
    }
    fn append_feed(&mut self,parts:Vec<Content>)->Option<u16>{
        let mut blocks=self.work.thread()?.blocks.clone();
        if parts.is_empty(){return None}
        if blocks.len()+parts.len()>48{
            self.intake_issue("В ленте помещается 48 блоков");return None
        }
        let mut ids=Vec::new();
        for content in parts{
            let id=(1..=u16::MAX).find(|i|!blocks.iter().any(|b|b.id==*i))?;
            ids.push((id,matches!(content,Content::Web{..})));
            blocks.push(Block{id,content,flow:Flow::Full});
        }
        // A drop while composing must not send or discard the current draft.
        let typing=self.work.typing.take();
        let change=self.edit_blocks(&json!({"blocks":blocks}));
        self.work.typing=typing;
        if change.is_err(){
            self.intake_issue("Не удалось добавить. Проверь размер ленты и закрой открытые окна");return None
        }
        let rt=&mut self.story.blocks;
        for &(id,web) in &ids{
            if web{rt.controls.get_mut(&id)?.active=true;}
        }
        rt.intake_error=None;rt.reveal=true;rt.web_focus=None;
        Some(ids[0].0)
    }
    pub(in crate::boring) fn send_to_feed(&mut self,chat:Id)->bool{
        if self.feed_chat()!=Some(chat){return false}
        let text=match &self.work.typing{
            Some((W::Compose(id),text)) if *id==chat=>text.clone(),
            Some(_)=>return false,
            None=>self.work.live[&chat].draft.clone(),
        };
        if text.trim().is_empty()||self.append_feed(message(&text)).is_some(){
            self.work.typing=None;
            if let Some(l)=self.work.live.get_mut(&chat){l.draft.clear();}
        }
        true
    }
    pub(in crate::boring) fn feed_key(&mut self,key:&KeyInput)->bool{
        let Some(chat)=self.feed_chat()else{return false};
        let Some((W::Compose(id),text))=&mut self.work.typing else{return false};
        if *id!=chat{return false}
        match key.code{
            KeyCode::Enter=>return self.send_to_feed(chat),
            KeyCode::Escape=>self.work.typing=None,
            KeyCode::Backspace=>{text.pop();}
            _ if !key.mods.ctrl&&!key.mods.meta&&!key.mods.alt=>{
                if let Some(chars)=&key.text{
                    if text.len()+chars.len()<=4096{text.extend(chars.chars().filter(|c|!c.is_control()));}
                    else{self.intake_issue("Сообщение длиннее 4 КБ");}
                }
            }
            _=>return false,
        }
        self.revision+=1;true
    }
    fn paste_feed(&mut self,text:&str){
        let Some(chat)=self.feed_chat()else{return};
        if self.work.typing.is_none(){
            if let Some(id)=self.story.blocks.web_focus{
                let rt=&mut self.story.blocks;
                if rt.placements.borrow().iter().any(|p|p["id"]==id&&p["ghost"]!=true){
                    if let Some(c)=rt.controls.get_mut(&id){c.media_event(id,json!(["text",text]));}
                    return
                }
            }
        }
        let draft=match &self.work.typing{
            Some((W::Compose(id),s)) if *id==chat=>s,
            Some(_)=>return,
            None=>&self.work.live[&chat].draft,
        };
        if draft.is_empty(){
            if let Some(url)=address(text){
                if self.append_feed(vec![site(url)]).is_some(){self.work.typing=None;}
                return
            }
        }
        if draft.len()+text.len()>4096{self.intake_issue("Сообщение длиннее 4 КБ");return}
        let mut value=draft.clone();
        value.extend(text.chars().map(|c|if c.is_control(){' '}else{c}));
        self.work.typing=Some((W::Compose(chat),value));
        self.revision+=1;
    }
    #[cfg(not(target_arch="wasm32"))]
    fn drop_native(&mut self,file:&uzor_framework::DroppedFile){
        let Some(path)=file.path.as_ref().filter(|p|p.is_absolute()&&p.is_file())else{
            self.intake_issue("Недоступный файл");return
        };
        if path.extension().is_some_and(|ext|ext.eq_ignore_ascii_case("uzchat")){
            self.read_chat(path.clone());return
        }
        let Some(part)=path.file_name().and_then(|n|n.to_str()).and_then(attachment)else{
            self.intake_issue("Подойдут изображение, аудио или видео");return
        };
        if !native::Media::enabled(){self.intake_issue("Медиаплеер не подключён");return}
        if let Some(id)=self.append_feed(vec![part]){
            let c=self.story.blocks.controls.get_mut(&id).unwrap();
            c.media.file=Some(archive::Source::from_file(path.clone()));
            c.status="loading".into();
        }
    }
    pub(in crate::boring) fn feed_transfer(&mut self,ev:&Intent<PageSpec>)->Option<WindowId>{
        self.feed_chat()?;
        let win=match ev{
            Intent::Drop(DropIntent::Left{win}|DropIntent::Hovering{win,..}|DropIntent::Files{win,..}|DropIntent::Window{win,..})|
            Intent::Unhandled(UnhandledInput::Paste{win,..})=>*win,
            _=>return None,
        };
        if self.story.child==Some(win)||self.work.overlay!=Overlay::None||self.console||self.surface_modal()||self.story.blocks.shielded(){return None}
        self.story.blocks.dragging_file=matches!(ev,Intent::Drop(DropIntent::Hovering{..}));
        match ev{
            Intent::Unhandled(UnhandledInput::Paste{text,..})=>self.paste_feed(text),
            #[cfg(not(target_arch="wasm32"))]
            Intent::Drop(DropIntent::Files{files,..}|DropIntent::Window{files,..})=>{
                for file in files{self.drop_native(file);}
            }
            #[cfg(target_arch="wasm32")]
            Intent::Drop(DropIntent::Files{files,..}|DropIntent::Window{files,..})=>{
                for file in files{port("deliver",json!(file.name));}
            }
            _=>{}
        }
        Some(win)
    }
    #[cfg(target_arch="wasm32")]
    pub(super) fn drain_transfers(&mut self)->bool{
        if self.feed_chat().is_none()||self.story.blocks.importing||self.story.blocks.library.busy(){return false}
        let Some(id)=(1..=u16::MAX).find(|i|!self.story.blocks.controls.contains_key(i))else{return false};
        let raw=port("drop",json!(id));
        if raw.is_empty(){return false}
        self.story.blocks.dragging_file=false;
        if raw=="chat:"{self.receive_chat();}
        else if let Some(link)=raw.strip_prefix("url:"){
            if let Some(url)=address(link){self.append_feed(vec![site(url)]);}
        }else if let Some(part)=attachment(&raw){
            if self.append_feed(vec![part]).is_none(){port("reject",Value::Null);}
        }else{
            port("reject",Value::Null);self.intake_issue("Подойдут изображение, аудио или видео");
        }
        true
    }
}
