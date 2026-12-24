//! Pure recorded values. Player actions can never dispatch a command in the transcript.
use super::*;

#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Event{
    pub phase:String,pub revision:usize,pub request:String,pub reply:Vec<String>,
    pub fields:[(String,String);2],pub accent:bool,
}

#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Feed{
    pub events:Vec<Event>,pub interval_ms:u64,pub initial:usize,
}
impl Feed{
    pub(super) fn validate(&self)->Result<(),String>{
        if !(2..=128).contains(&self.events.len())||!(1..=self.events.len()).contains(&self.initial)
            ||!(100..=60000).contains(&self.interval_ms){return Err("invalid replay clock or range".into())}
        for e in &self.events{
            let fields=e.fields.iter().flat_map(|(k,v)|[k,v]);
            if !(1..=8).contains(&e.reply.len())||fields.chain([&e.phase,&e.request]).chain(&e.reply)
                .any(|v|v.trim().is_empty()||v.chars().count()>256||v.chars().any(char::is_control)){
                return Err("invalid replay entry".into())
            }
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Player{
    index:Option<usize>,origin:Option<(u64,usize)>,pub info:bool,
    pub track:Cell<Option<Rect>>,pub knob:Cell<Option<[f64;2]>>,pub response:Cell<Option<Rect>>,
}
impl Player{
    pub fn running(&self)->bool{self.origin.is_some()}
    pub fn index(&self,feed:&Feed)->usize{self.index.unwrap_or(feed.initial-1).min(feed.events.len()-1)}
    pub fn update(&mut self,feed:&Feed,now:u64){
        if let Some((start,base))=self.origin{
            let elapsed=now.saturating_sub(start)/feed.interval_ms;
            let last=feed.events.len()-1;
            let at=(base+elapsed.min(last as u64) as usize).min(last);
            self.index=Some(at);
            if at==last{self.origin=None;}
        }
    }
    pub fn seek(&mut self,feed:&Feed,p:f64){
        let Some(bar)=self.track.get()else{return};
        let fraction=((p-bar.x)/bar.width.max(1.)).clamp(0.,1.);
        self.index=Some((fraction*(feed.events.len()-1) as f64).round() as usize);
        self.origin=None;
    }
    pub fn change(&mut self,feed:&Feed,op:Act,now:u64,point:Option<(f64,f64)>){
        let at=self.index(feed);
        let last=feed.events.len()-1;
        match op{
            Act::Playback if self.running()=>self.origin=None,
            Act::Playback=>{
                let pos=if at==last{0}else{at};
                self.index=Some(pos);
                self.origin=Some((now,pos));
            }
            Act::Next|Act::Previous=>{
                self.origin=None;
                self.index=Some(if op==Act::Next{(at+1).min(last)}else{at.saturating_sub(1)});
            }
            Act::Timeline=>if let Some((x,_))=point{self.seek(feed,x);},
            Act::Info=>self.info=!self.info,
            _=>{}
        }
    }
    pub fn state(&self,feed:&Feed)->Value{
        let at=self.index(feed);
        json!({"step":at+1,"total":feed.events.len(),"playing":self.running(),"event":feed.events[at],
            "info":self.info,"knob":self.knob.get(),"track":self.track.get().map(rect_json),"response":self.response.get().map(rect_json)})
    }
}
impl Boring{
    pub(in crate::boring) fn feed_stopped_at(&self,step:usize)->bool{
        let p=&self.story.player;
        self.work.thread().and_then(|t|t.feed.as_ref()).is_some_and(|f|p.index(f)+1==step&&!p.running())
    }
}

pub(super) fn demo()->Feed{
    let mut events=vec![];
    let mut queue=std::collections::VecDeque::new();
    let mut last="—".to_owned();
    let mut done=0;
    for i in 0usize..37{
        let second=i>=18;
        let mut reply=vec![];
        let request=if i==0||i==18{
            queue.clear();done=0;
            reply.push(format!("[\"ready\", {}, 4]",if second{2}else{1}));
            "Открыть сеанс".into()
        }else if i==36{
            reply.push("[\"closed\"]".into());
            "[\"close\"]".into()
        }else if i==1||i%7==1{
            reply.push(format!("[\"state\", {queue:?}, {done}]"));
            "[\"state\"]".into()
        }else if i==4||i==11||i==19{
            last=format!("Лист {:02} · {}",i,if second{"передан"}else{"сохранён"});
            reply.push(format!("[\"stored\", {i}, 13]"));
            format!("[\"store\", {i}, \"page\"]")
        }else if i==10||i>=15&&i%3==0&&!queue.is_empty(){
            let job=queue.pop_front().unwrap_or(0);
            done+=1;
            last=format!("Задание {job} · готово");
            reply.push(format!("[\"started\", {job}, \"page\"]"));
            reply.push(format!("[\"done\", {job}, 1, \"sheet-{job:02}\"]"));
            reply.push(format!("[\"state\", {queue:?}, {done}]"));
            "[\"step\"]".into()
        }else{
            queue.push_back(i);
            reply.push(format!("[\"queued\", {i}, {}]",queue.len()));
            format!("[\"queue\", \"page\", {i}]")
        };
        let queue_text=if queue.is_empty(){"Пусто".into()}else{queue.iter().map(|n|format!("#{n}")).collect::<Vec<_>>().join(" → ")};
        let fields=if second{[("Состояние сеанса".into(),if i==36{"Завершён"}else{"Активен"}.into()),("Результат".into(),last.clone())]}
            else{[(format!("В очереди · обработано {done}"),queue_text),("Последняя запись".into(),last.clone())]};
        events.push(Event{phase:if second{"Выдача · 128 МиБ"}else{"Обработка · 16 МиБ"}.into(),
            revision:if second{i-18}else{i.saturating_sub(1)},request,reply,fields,accent:second});
    }
    Feed{events,interval_ms:1100,initial:37}
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn replay_uses_elapsed_time_and_never_skips_past_the_end(){
        let mut f=demo();assert!(f.validate().is_ok());
        let mut p=Player::default();
        p.change(&f,Act::Playback,55,None);
        p.update(&f,1154);assert_eq!(p.index(&f),0);
        p.update(&f,1155);assert_eq!(p.index(&f),1);
        p.update(&f,11055);assert_eq!(f.events[p.index(&f)].reply.len(),3);
        p.change(&f,Act::Playback,11055,None);
        p.update(&f,99999);assert_eq!(p.index(&f),10);
        p.change(&f,Act::Playback,99999,None);p.update(&f,u64::MAX);
        assert_eq!(p.index(&f),36);assert!(!p.running());
        f.events[0].reply.clear();assert!(f.validate().is_err());
    }
}
