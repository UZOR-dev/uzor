//! Sample only a pinned scope. No synthetic ticks, accessibility tree,
//! screenshot or full event stream are needed to watch registered widgets.
use super::*;
use std::collections::BTreeMap;

const MAX_BYTES: usize = 1024 * 1024;
type Item = (String, Rect, bool, bool);

struct Scope {
    ids: Vec<String>,
    region: Option<Rect>,
    paths: Vec<String>,
}

fn bounded(p:&Value, name:&str, default:u64, min:u64, max:u64) -> R<u64> {
    let Some(value) = p.get(name) else { return Ok(default) };
    value.as_u64().filter(|v| (min..=max).contains(v))
        .ok_or_else(|| RpcError::bad(format!("{name} must be {min}..{max}")))
}

fn names(p:&Value, key:&str) -> R<Vec<String>> {
    let Some(v) = p.get(key) else { return Ok(Vec::new()) };
    let list = v.as_array().filter(|a| a.len() <= 64)
        .ok_or_else(|| RpcError::bad(format!("{key} must be an array of up to 64 strings")))?;
    let mut names = Vec::new();
    for item in list {
        let s = item.as_str().filter(|s| !s.is_empty() && s.len() <= 256)
            .ok_or_else(|| RpcError::bad(format!("invalid entry in {key}")))?;
        if key == "paths" && (!s.starts_with('/') || s.split('~').skip(1).any(|s| !s.starts_with(['0','1']))) {
            return Err(RpcError::bad("paths must contain JSON pointers"));
        }
        if !names.iter().any(|id| id == s) { names.push(s.to_owned()); }
    }
    Ok(names)
}

impl Scope {
    fn parse(p:&Value) -> R<Self> {
        let mut ids = names(p,"ids")?;
        if let Some(id) = p.get("id") {
            if p.get("ids").is_some() { return Err(RpcError::bad("use id or ids")); }
            ids = names(&json!({"ids":[id]}),"ids")?;
        }
        let paths = names(p,"paths")?;
        let region = if let Some(bounds) = p.get("region") {
            let [x,y,w,h]: [f64;4] = serde_json::from_value(bounds.clone())
                .map_err(|_| RpcError::bad("region must be [x,y,width,height]"))?;
            if w<=0. || h<=0. || !(x+w).is_finite() || !(y+h).is_finite() {
                return Err(RpcError::bad("region needs a finite positive extent"));
            }
            Some(Rect::new(x,y,w,h))
        } else {None};
        if region.is_none() && ids.is_empty() && paths.is_empty() {
            return Err(RpcError::bad("watch needs at least one of ids, region or paths"));
        }
        Ok(Self {ids, region, paths})
    }
}

struct Sample {
    window: WindowId,
    items: Vec<Item>,
    total: usize,
    fields: Map<String,Value>,
}

fn row((id,r,hovered,focused):&Item) -> Value {
    json!([id,r.x,r.y,r.width,r.height,hovered,focused])
}

impl Sample {
    fn baseline(&self) -> Value {
        json!({"items":self.items.iter().map(row).collect::<Vec<_>>(),
            "total":self.total,"fields":self.fields})
    }

    fn diff(&self, before:&Self, ms:u64) -> Option<Value> {
        if self.items == before.items && self.fields == before.fields && self.total == before.total {
            return None;
        }
        let mut out = Map::new();
        if self.items != before.items {
            let index = |items: &[Item]| -> BTreeMap<String,usize> {
                items.iter().enumerate().map(|(i,item)|(item.0.clone(),i)).collect()
            };
            let mut old = index(&before.items);
            let mut set = Vec::new();
            for item in &self.items {
                if old.remove(&item.0).is_none_or(|i| before.items[i] != *item) {
                    set.push(row(item));
                }
            }
            if !set.is_empty() { out.insert("set".into(), Value::Array(set)); }
            if !old.is_empty() { out.insert("removed".into(), json!(old.into_keys().collect::<Vec<_>>())); }
        }
        if self.fields != before.fields {
            let changed:Map<_,_> = self.fields.iter().filter(|(k,v)| before.fields.get(*k)!=Some(*v))
                .map(|(k,v)|(k.clone(),v.clone())).collect();
            let gone:Vec<_> = before.fields.keys().filter(|k|!self.fields.contains_key(*k)).collect();
            if !changed.is_empty() { out.insert("fields".into(), Value::Object(changed)); }
            if !gone.is_empty() { out.insert("unset".into(), json!(gone)); }
        }
        if self.total != before.total { out.insert("total".into(),json!(self.total)); }
        if out.is_empty() { return None; }
        out.insert("t_ms".into(),json!(ms));
        Some(Value::Object(out))
    }
}

impl Dispatcher {
    async fn observe(&self, win:Option<WindowId>, scope:&Scope) -> R<Sample> {
        let reply = self.host(AutoCmd::Observe { win, ids:scope.ids.clone(), region:scope.region, paths:scope.paths.clone() }).await?;
        let AutoReply::Observed {window,items,total,fields} = reply else {return Err(unexpected(reply))};
        let Value::Object(mut fields) = fields else {return Err(RpcError::new("failed","invalid field projection"))};
        fields.retain(|name,_|scope.paths.contains(name));
        if fields.values().any(|v|v.is_array() || v.is_object() || v.as_str().is_some_and(|s|s.len()>4096)) {
            return Err(RpcError::bad("watch only accepts scalar fields up to 4096 bytes"));
        }
        Ok(Sample {window,items,total,fields})
    }

    /// Literal IDs may contain punctuation reserved by the selector grammar.
    pub(super) async fn exact_target(&self,win:Option<WindowId>, id:&Value) -> R<(Option<WindowId>,Option<String>,Point)> {
        let scope = Scope::parse(&json!({"id":id}))?;
        let sample = self.observe(win,&scope).await?;
        if sample.total>1 {return Err(RpcError::new("ambiguous","multiple widgets share this id"));}
        let Some((id,r,..))=sample.items.into_iter().next() else {return Err(RpcError::new("not_found","no registered widget has this id"))};
        Ok((Some(sample.window),Some(id),Point::new(r.x+r.width/2., r.y+r.height/2.)))
    }

    pub(super) async fn watch(&self, p:&Value) -> R<Value> {
        let scope = Scope::parse(p)?;
        let duration = bounded(p,"duration_ms",800,0,30_000)? as f64;
        let interval = bounded(p,"interval_ms",40,16,2_000)? as f64;
        let cap = bounded(p,"max_changes",64,1,256)? as usize;
        let shots = match p.get("screenshots") {
            None => false,
            Some(Value::Bool(v)) => *v,
            _ => return Err(RpcError::bad("screenshots must be boolean")),
        };
        let mut current = self.observe(window_param(p)?,&scope).await?;
        let win = current.window;
        let mut action = None;
        if let Some(a) = p.get("action") {
            let method = a["method"].as_str().unwrap_or_default();
            if !matches!(method,"click"|"hover"|"focus"|"key"|"scroll"|"drag"|"input"|APP_COMMAND) {
                return Err(RpcError::bad("watch accepts one input action or app-command"));
            }
            let mut args = a.get("params").cloned().unwrap_or_else(|| json!({}));
            if !args.is_object() || window_param(&args)?.is_some_and(|w| w!=win) {
                return Err(RpcError::bad("the action must target the observed window"));
            }
            args["window"] = json!(win.get());
            action=Some((method,args));
        }
        let mut report = json!({"window":win.get(),"baseline":current.baseline()});
        let mut bytes=report.to_string().len();
        if bytes>MAX_BYTES {return Err(RpcError::bad("watch baseline exceeds 1 MiB"));}
        let shot = json!({"window":win.get(),"source":p.get("source")});
        if shots { report["before"]=self.screenshot(&shot).await?; }
        let first = self.frames().await?;
        let started = now_ms();
        let acted = action.is_some();
        if let Some((method,args))=action {
            self.call(method,&args).await?;
            report["action_ms"]=json!((now_ms()-started).round() as u64);
        }
        // The observation period starts after the action commits. Read its
        // result immediately even if the operation never requested a repaint.
        let deadline = now_ms()+duration;
        let mut samples=1u64;
        let mut seen = if acted {self.frames().await?} else {first};
        let mut changes = Vec::new();
        let mut truncated = current.items.len()<current.total;
        let mut immediate = acted;
        let mut last = started;
        loop {
            if !immediate {
                let left = deadline-now_ms();
                if left<=0. {break;}
                let wait = if scope.paths.is_empty() {left} else {left.min(RECHECK_MS)};
                match self.next_frame(seen,wait).await? {
                    Some(frame)=>seen=frame,
                    None if scope.paths.is_empty()=>break,
                    None=>{}
                }
                let delay = (last+interval).min(deadline)-now_ms();
                if delay>=1. {
                    Delay::ms(delay).await;
                    seen = self.frames().await?;
                }
            }
            immediate=false;
            let sample=self.observe(Some(win),&scope).await?;
            last=now_ms();
            samples+=1;
            truncated |= sample.items.len()<sample.total;
            if let Some(change)=sample.diff(&current,(last-started).round() as u64) {
                bytes+=change.to_string().len();
                if bytes>MAX_BYTES || changes.len()>=cap {truncated=true;break;}
                changes.push(change);
            }
            current=sample;
        }
        report["elapsed_ms"]=json!((now_ms()-started).round() as u64);
        report["samples"]=json!(samples);
        report["frames"]=json!(seen.saturating_sub(first));
        report["changes"]=Value::Array(changes);
        report["truncated"]=json!(truncated);
        if shots { report["after"]=self.screenshot(&shot).await?; }
        Ok(report)
    }
}
