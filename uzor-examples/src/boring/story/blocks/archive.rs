//! A chat keeps the recipe and a validated reading position. Binary media
//! stay outside JSON. No serialized value can designate a local file.
use super::*;

#[cfg(not(target_arch="wasm32"))]
mod disk;
#[cfg(not(target_arch="wasm32"))]
pub(super) use disk::Source;

#[derive(Clone,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct PageMark{
    url:String,
    x:u32,
    y:u32,
}
#[derive(Default,Clone,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Trail{
    pages:Vec<PageMark>,
    index:usize,
    // After reopen the old process and its CDP history IDs no longer exist.
    #[serde(skip)] portable:bool,
    #[cfg(not(target_arch="wasm32"))]
    #[serde(skip)] last_index:Option<i64>,
    #[serde(skip)] travelling:bool,
}
impl Trail{
    fn current(&self)->Option<&PageMark>{self.pages.get(self.index)}
    fn valid(&self)->bool{
        (self.pages.is_empty()&&self.index==0||self.index<self.pages.len()&&self.pages.len()<=16)
            &&self.pages.iter().all(|p|intake::address(&p.url).as_ref()==Some(&p.url))
    }
    pub(super) fn navigation(&mut self,dir:i32)->Value{
        let next=(self.index as i32+dir).max(0) as usize;
        if dir!=0&&self.portable&&next!=self.index&&next<self.pages.len(){
            self.index=next;
            self.travelling=true;
            return json!(["visit",self.pages[next]])
        }
        json!(["nav",dir])
    }
    #[cfg(not(target_arch="wasm32"))]
    pub(super) fn observe(&mut self,row:&Value,state:&mut Value){
        let Some(url)=row["address"].as_str().and_then(intake::address)else{return};
        let coord=|k:&str|state[k].as_u64().unwrap_or_default().min(u32::MAX as u64) as u32;
        let mark=PageMark{url,x:coord("scroll_x"),y:coord("scroll")};
        let physical=state["index"].as_i64();
        let delta=physical.zip(self.last_index).map_or(0,|(a,b)|a-b);
        self.last_index=physical;
        let adjacent=(self.index as i64+delta) as usize;
        if !self.travelling&&delta!=0&&self.pages.get(adjacent).is_some_and(|p|p.url==mark.url){
            self.index=adjacent;
        }else if self.pages.is_empty()||!self.travelling&&self.current().is_some_and(|p|p.url!=mark.url){
            self.pages.truncate(self.index+1);
            if self.pages.len()==16{self.pages.remove(0);}
            self.index=self.pages.len();
            self.pages.push(mark.clone());
        }
        self.travelling=false;
        self.pages[self.index]=mark;
        if self.portable{
            state["index"]=json!(self.index);
            state["back"]=json!(self.index>0);
            state["forward"]=json!(self.index+1<self.pages.len());
        }
    }
}

#[derive(Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct View{
    id:u16,selected:Option<usize>,position_ms:u64,duration_ms:u64,
    site:bool,trail:Trail,
    chart:Option<(usize,Option<usize>)>,
    range:[f64;2],folded:bool,alerts:bool,hide_numbers:bool,by_row:bool,query:String,
    study:Option<(layout::Style,bool,bool,bool,Option<(f64,f64)>)>,
    guide:Option<(u64,bool)>,
    #[serde(default)] media_size:Option<[u32;2]>,
    #[serde(default)] monitor:Option<application::Cue>,
}
#[derive(Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Asset{id:u16,ext:String,size:u64}
#[derive(Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Chat{
    format:String,project:Value,draft:String,scroll:f64,
    side:Option<u16>,spot:Place,summary:bool,
    views:Vec<View>,assets:Vec<Asset>,
}
fn local(c:&Content)->bool{
    matches!(c,Content::Video{src,..}|Content::Audio{src,..}|Content::Image{src,..} if src=="local")
}
fn site(c:&Content)->bool{matches!(c,Content::Web{url,..} if !url.is_empty())}
const INVALID:&str="Файл чата повреждён или имеет другой формат";
const LIMIT:u64=8*1024*1024*1024;
impl Chat{
    // Run before replacing the current page or attaching any File objects.
    fn check(&self)->Result<Boring,String>{
        let fail=||INVALID.to_string();
        if self.format!="uzor.bs.chat/1"||self.project["format"]!="uzor.bs.app/1"
            ||self.draft.len()>4096||!(0.0..=1e7).contains(&self.scroll){return Err(fail())}
        let page=Boring::open(Some(&self.project.to_string()))?;
        let items=&page.work.thread().ok_or_else(fail)?.blocks;
        if self.views.len()!=items.len()||items.is_empty()||self.assets.len()>items.len(){return Err(fail())}
        let mut ids=BTreeSet::new();
        let mut total=0;
        for a in &self.assets{
            let b=items.iter().find(|b|b.id==a.id).ok_or_else(fail)?;
            if !ids.insert(a.id)||!local(&b.content)||a.ext.len()>5||!a.ext.bytes().all(|x|x.is_ascii_alphanumeric())
                ||intake::attachment(&format!("asset.{}",a.ext)).is_none_or(|v|v.kind()!=b.content.kind())
                ||a.size==0||a.size>LIMIT-total{return Err(fail())}
            total+=a.size;
        }
        if self.side.is_some_and(|id|!items.iter().any(|b|b.id==id&&(b.supports_views(&page.work)||matches!(b.content,Content::Web{..}))))
            ||self.side.is_some()!=(self.spot!=Place::Text){return Err(fail())}
        for (v,b) in self.views.iter().zip(items){
            let limit=match &b.content{
                Content::Plot{values,..}=>values.len(), Content::Trace{spans,..}=>spans.len(),
                Content::Series{rows,columns,display,..}=>rows.len()*if *display==data::Display::Bars{1}else{columns.len()},
                _=>0,
            };
            if v.id!=b.id||v.selected.is_some_and(|i|i>=limit)||v.query.len()>4096
                ||v.position_ms>v.duration_ms||v.duration_ms>31_536_000_000
                ||!matches!(b.content,Content::Audio{..}|Content::Video{..})&&v.duration_ms>0
                ||!v.trail.valid()||(!site(&b.content)&&(v.site||v.trail.current().is_some()))
                ||v.range[0]<0.||v.range[1]>1.||v.range[1]-v.range[0]<0.0099
                ||v.chart.is_some_and(|(p,i)|p>2||i.is_some_and(|j|j>=64))
                ||v.media_size.is_some_and(|[w,h]|!matches!(b.content,Content::Video{..}|Content::Image{..})||w==0||h==0||w>100000||h>100000)
                ||v.monitor.is_some_and(|m|!matches!(b.content,Content::App{..})||!m.valid())
                ||v.guide.is_some_and(|(p,_)|p>2||!b.content.builtin_guide())
                ||v.study.is_some_and(|(_,_,_,_,pos)|layout::style(b).is_none()||pos.is_some_and(|(x,y)|x.abs()>1e6||y.abs()>1e6)){
                return Err(fail())
            }
        }
        Ok(page)
    }
}

#[derive(Default)]
pub(in crate::boring) struct Library{
    status:&'static str, name:String, message:String, at:u64, count:usize,
    pub(in crate::boring) recent:Vec<String>,
    #[cfg(not(target_arch="wasm32"))]
    task:Option<std::sync::mpsc::Receiver<Result<Outcome,String>>>,
    #[cfg(not(target_arch="wasm32"))]
    flush:bool,
}
enum Outcome{
    Saved(String,usize),Opened(String,Chat,u64),
}
impl Library{
    pub(in crate::boring) fn busy(&self)->bool{matches!(self.status,"saving"|"opening")}
    pub(super) fn state(&self)->Value{
        json!({"status":self.status,"name":self.name,"attachments":self.count,"recent":self.recent,
            "error":(self.status=="error").then_some(&self.message)})
    }
    pub(in crate::boring) fn notice(&self,now:u64)->Option<(&str,bool)>{
        (self.busy()||!self.message.is_empty()&&now.saturating_sub(self.at)<4200).then_some((&self.message,self.status=="error"))
    }
    fn begin(&mut self,action:&'static str){
        self.recent.clear();self.status=action;
        self.message=if action=="saving"{"Сохраняю чат и вложения…"}else{"Проверяю файл чата…"}.into();
    }
}

impl Boring{
    fn snapshot_chat(&self)->Result<Chat,String>{
        let t=self.work.thread().filter(|t|!t.blocks.is_empty()).ok_or(INVALID)?;
        let rt=&self.story.blocks;
        let draft=match &self.work.typing{
            Some((W::Compose(id),text)) if *id==t.chat=>text.clone(),
            _=>self.work.live[&t.chat].draft.clone(),
        };
        let mut views=Vec::new();
        for b in &t.blocks{
            let c=rt.controls.get(&b.id).ok_or(INVALID)?;
            let l=&c.layout;
            let d=&c.data;
            let chart=if let Content::Panel{panel,..}=b.content{
                self.work.live.get(&panel).filter(|_|b.supports_views(&self.work)).map(|p|(p.route,p.inspect))
            }else{None};
            views.push(View{id:b.id,selected:c.selected,chart,
                position_ms:if c.started.is_some(){c.time(self.clock)}else{c.offset},duration_ms:c.duration,
                site:c.active&&site(&b.content),trail:c.trail.clone(),
                range:d.window,folded:d.folded,alerts:d.alerts,hide_numbers:d.hide_numbers,by_row:d.by_row,query:d.query.clone(),
                study:layout::style(b).map(|_|(l.style,l.collapsed,l.list,l.maximized,l.position)),
                media_size:if matches!(b.content,Content::Video{..}|Content::Image{..}){
                    c.guest["width"].as_u64().zip(c.guest["height"].as_u64()).map(|(w,h)|[w as u32,h as u32])
                }else{None},
                monitor:if matches!(b.content,Content::App{..}){c.cue.or_else(||application::Cue::from_state(&c.guest))}else{None},
                guide:(c.status=="uzor").then(||(c.guest["pace"].as_u64().unwrap_or(1),c.guest["rest"]==true)),
            });
        }
        Ok(Chat{format:"uzor.bs.chat/1".into(),project:self.project(),draft,scroll:self.story.scroll,
            side:rt.side,spot:rt.spot,summary:rt.summary,views,assets:vec![]})
    }
    fn install_chat(&mut self,chat:Chat,name:&str,offset:u64)->Result<(),String>{
        let page=chat.check()?;
        #[cfg(not(target_arch="wasm32"))]
        let sources=disk::ranges(name,&chat,offset);
        let edit=self.work.edit;
        #[cfg(not(target_arch="wasm32"))]
        let settling=self.story.blocks.settling.get();
        self.cancel_drag();
        self.reset_thread();
        self.hits.clear();self.hot=None;
        self.work=page.work;self.jobs=page.jobs;self.document=page.document;
        self.work.edit=edit;
        let t=self.work.thread().unwrap();
        let (items,chat_id)=(t.blocks.clone(),t.chat);
        self.work.live.get_mut(&chat_id).unwrap().draft=chat.draft;
        let rt=&mut self.story.blocks;
        rt.reconcile(&items);
        #[cfg(not(target_arch="wasm32"))]
        rt.settling.set(settling);
        #[cfg(target_arch="wasm32")]
        let _=(name,offset);
        rt.side=chat.side;rt.spot=chat.spot;rt.summary=chat.summary;
        self.story.scroll=chat.scroll;
        for (b,v) in items.iter().zip(chat.views){
            let c=rt.controls.get_mut(&b.id).unwrap();
            c.selected=v.selected;
            c.data.window=v.range;c.data.folded=v.folded;c.data.alerts=v.alerts;
            c.data.hide_numbers=v.hide_numbers;c.data.by_row=v.by_row;c.data.query=v.query;
            if let Some((style,collapsed,list,maximized,pos))=v.study{
                c.layout.style=style;c.layout.collapsed=collapsed;c.layout.list=list;
                c.layout.maximized=maximized;c.layout.position=pos;
            }
            if let (Content::Panel{panel,..},Some((route,inspect)))=(&b.content,v.chart){
                if let Some(p)=self.work.live.get_mut(panel){p.route=route;p.inspect=inspect;}
            }
            if let Some((pace,rest))=v.guide{if c.status=="uzor"{c.itinerary(pace,rest);}}
            c.offset=v.position_ms;c.duration=v.duration_ms;
            if let Some([w,h])=v.media_size{c.guest=json!({"width":w,"height":h});}
            c.cue=v.monitor;
            c.trail=v.trail;
            if site(&b.content){
                c.active=v.site;
                c.trail.portable=true;
                c.trail.travelling=c.trail.current().is_some();
            }
            #[cfg(not(target_arch="wasm32"))]
            {
                if let Some(source)=sources.get(&v.id){
                    c.media.file=Some(source.clone());c.status="loading".into();
                }
                if let Some(mark)=c.trail.current(){c.media.resume=Some(json!(mark));}
                if c.offset>0&&matches!(&b.content,Content::Video{src,..}|Content::Audio{src,..} if src!="uzor:ridge"){
                    c.media.seek_on_start=Some(c.offset);
                }
            }
        }
        #[cfg(all(feature="studio",not(target_arch="wasm32")))]
        for block in &items{
            if rt.controls[&block.id].cue.is_some(){rt.app_input(block.id,Op::AppOpen,0.);}
        }
        #[cfg(target_arch="wasm32")]
        port("chat-bind",json!(rt.controls.iter().map(|(id,c)|json!([id,c.offset,c.trail.current()])).collect::<Vec<_>>()));
        self.revision+=1;
        Ok(())
    }

    fn finish_chat(&mut self,result:Result<Outcome,String>){
        let now=self.clock;
        let result=result.and_then(|outcome|{
            match outcome{
                Outcome::Opened(path,chat,offset)=>{
                    let count=chat.assets.len();
                    self.install_chat(chat,&path,offset)?;
                    Ok(("opened",path,count))
                }
                Outcome::Saved(path,count)=>Ok(("saved",path,count)),
            }
        });
        let lib=&mut self.story.blocks.library;
        lib.at=now;
        match result{
            Ok((status,path,count))=>{
                let name=std::path::Path::new(&path).file_name().unwrap_or_default().to_string_lossy().to_string();
                lib.message=if status=="saved"{format!("Сохранено · {name}")}else{format!("Чат открыт · Вложений {count}")};
                lib.status=status;lib.name=name;lib.count=count;
            }
            Err(e)=>{
                #[cfg(target_arch="wasm32")]
                port("chat-reject",Value::Null);
                lib.status="error";lib.message=e;
            }
        }
        self.story.blocks.intake_error=None;
    }
    pub(super) fn save_chat(&mut self){
        if self.story.blocks.library.busy(){return}
        // A wheel, seek or link activation may still be in the guest queue.
        // Drain it before persisting the reading position.
        #[cfg(not(target_arch="wasm32"))]
        if self.story.blocks.controls.values().any(|c|c.media.pending()){
            let lib=&mut self.story.blocks.library;
            lib.begin("saving");lib.flush=true;return
        }
        let chat=match self.snapshot_chat(){Ok(v)=>v,Err(e)=>return self.finish_chat(Err(e))};
        self.story.blocks.library.begin("saving");
        #[cfg(not(target_arch="wasm32"))]
        {
            let mut chat=chat;
            let sources=self.story.blocks.controls.iter().filter_map(|(id,c)|
                c.media.file.clone().map(|s|(*id,s))).collect::<Vec<_>>();
            self.story.blocks.library.run(move||disk::write(&mut chat,sources));
        }
        #[cfg(target_arch="wasm32")]
        {
            if port("chat-save",json!(chat))!="pending"{self.finish_chat(Err("Не удалось скачать чат".into()));}
        }
    }
    pub(super) fn browse_chats(&mut self){
        let lib=&mut self.story.blocks.library;
        if lib.busy(){return}
        #[cfg(not(target_arch="wasm32"))]
        {
            if !lib.recent.is_empty(){lib.recent.clear();return}
            lib.recent=disk::recent();
            if lib.recent.is_empty(){
                self.finish_chat(Err("Перетащи файл .uzchat в ленту. Здесь пока нет сохранений".into()));
            }
        }
        #[cfg(target_arch="wasm32")]
        if port("chat-pick",Value::Null)=="pending"{lib.begin("opening");}
    }
    #[cfg(target_arch="wasm32")]
    pub(super) fn receive_chat(&mut self){self.story.blocks.library.begin("opening");}
    pub(super) fn recent_chat(&mut self,_index:usize){
        #[cfg(not(target_arch="wasm32"))]
        if let Some(name)=self.story.blocks.library.recent.get(_index){
            if let Ok(dir)=disk::folder(){self.read_chat(dir.join(name));}
        }
    }
    #[cfg(not(target_arch="wasm32"))]
    pub(super) fn read_chat(&mut self,path:std::path::PathBuf){
        let lib=&mut self.story.blocks.library;
        if lib.busy(){return}
        lib.begin("opening");
        lib.run(move||disk::read(path));
    }
    pub(in crate::boring) fn poll_chat(&mut self)->bool{
        if !self.story.blocks.library.busy(){return false}
        #[cfg(not(target_arch="wasm32"))]
        let reply={
            if self.story.blocks.library.flush{
                self.story.blocks.library.flush=false;
                self.story.blocks.library.status="";
                self.save_chat();
                return true
            }
            use std::sync::mpsc::TryRecvError;
            let lib=&mut self.story.blocks.library;
            let result=match lib.task.as_ref().map(|rx|rx.try_recv()){
                Some(Ok(outcome))=>outcome,
                Some(Err(TryRecvError::Empty))=>return true,
                _=>Err("Не удалось закончить работу с чатом".into()),
            };
            lib.task=None;
            result
        };
        #[cfg(target_arch="wasm32")]
        let reply={
            let raw=port("chat-result",Value::Null);
            if raw=="pending"{return false}
            if raw=="cancel"{
                self.story.blocks.library=Library::default();
                return true
            }
            let value:Value=serde_json::from_str(&raw).unwrap_or_default();
            if let Some(name)=value["name"].as_str(){
                if let Some(n)=value["saved"].as_u64(){Ok(Outcome::Saved(name.to_owned(),n as usize))}
                else{serde_json::from_value(value["chat"].clone()).map(|chat|Outcome::Opened(name.to_owned(),chat,0)).map_err(|_|INVALID.into())}
            }else{Err(value["error"].as_str().unwrap_or(INVALID).to_string())}
        };
        self.finish_chat(reply);
        true
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn page()->Boring{
        let mut p=Boring::open(Some(&json!({"format":"uzor.bs.ade/1","heading":"Test","blocks":[
            {"id":5,"content":{"kind":"plot","title":"A","unit":"ms","values":[7,9],"x":["a","b"],"initial":0}},
            {"id":8,"content":{"kind":"image","title":"B","src":"local"}},
            {"id":3,"content":{"kind":"web","title":"C","url":"https://example.org/","height":300,"fallback":"Offline"}}
        ]}).to_string())).unwrap();
        p.story.blocks.reconcile(&p.work.thread().unwrap().blocks);
        p
    }
    #[test]
    fn snapshot_keeps_draft_selection_and_sidebar(){
        let mut p=page();
        let chat=p.work.thread().unwrap().chat;
        p.work.typing=Some((W::Compose(chat),"Draft".into()));
        p.story.scroll=79.;
        p.story.blocks.controls.get_mut(&5).unwrap().selected=Some(1);
        p.story.blocks.side=Some(5);p.story.blocks.spot=Place::Side;
        let s=p.snapshot_chat().unwrap();
        let mut q=page();
        q.install_chat(s,"sample.uzchat",0).unwrap();
        assert_eq!(q.work.live[&chat].draft,"Draft");
        assert_eq!(q.story.scroll,79.);
        assert_eq!(q.story.blocks.controls[&5].selected,Some(1));
        assert!(q.story.blocks.at(Place::Side));
        assert_eq!(p.project(),q.project());
    }
    #[test]
    fn invalid_chat_cannot_replace_the_open_document(){
        let mut p=page();
        let doc=p.project();
        let mut snapshot=p.snapshot_chat().unwrap();
        snapshot.views[0].selected=Some(99);
        assert!(p.install_chat(snapshot,"bad",0).is_err());
        assert_eq!(p.project(),doc);
        let mut snapshot=p.snapshot_chat().unwrap();
        snapshot.views[2].trail.pages.push(PageMark{url:"file:///invalid".into(),x:0,y:0});
        assert!(snapshot.check().is_err());
    }
    #[test]
    fn attachments_must_match_exactly_one_local_block(){
        let mut s=page().snapshot_chat().unwrap();
        s.assets.push(Asset{id:8,ext:"png".into(),size:5000000});
        assert!(s.check().is_ok());
        s.assets.push(Asset{id:8,ext:"png".into(),size:5000000});
        assert!(s.check().is_err());
        s.assets.pop();
        s.assets[0].ext="mp4".into();assert!(s.check().is_err());
        s.assets[0].ext="../png".into();assert!(s.check().is_err());
        s.assets[0].ext="png".into();s.assets[0].size=LIMIT+1;assert!(s.check().is_err());
    }
    #[cfg(not(target_arch="wasm32"))]
    #[test]
    fn reopened_history_has_no_navigation_until_the_user_requests_it(){
        let mut t=Trail::default();
        for (i,u) in ["a","b","c"].iter().enumerate(){
            t.observe(&json!({"address":format!("https://example.org/{u}?p=2#end")}),&mut json!({"index":i,"scroll":i*30}));
        }
        let mut t:Trail=serde_json::from_value(json!(t)).unwrap();
        t.portable=true;t.travelling=true;
        let mut state=json!({"index":0,"scroll":60});
        t.observe(&json!({"address":"https://example.org/c?p=2#end"}),&mut state);
        assert_eq!(state["back"],true);
        assert_eq!(t.navigation(-1),json!(["visit",{"url":"https://example.org/b?p=2#end","x":0,"y":30}]));
        t.observe(&json!({"address":"https://example.org/b?p=2#end"}),&mut json!({"index":1,"scroll":30}));
        t.observe(&json!({"address":"https://example.org/d"}),&mut json!({"index":2}));
        assert_eq!(t.pages.len(),3);
        assert_eq!(t.current().unwrap().url,"https://example.org/d");
    }
}
