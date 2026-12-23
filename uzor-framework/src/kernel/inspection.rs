//! Optional delivery evidence. Reads the same engine queries used by routing.
use super::Kernel;
use crate::{InputEvent, Point, Seconds, Spec, WindowId, types::ops::Capture};
use crate::engine::overlays::OverlayHit;
use serde_json::{Value,json};
use uzor::input::driver::CoordinatorDriver;

#[derive(Default)]
pub(super) struct History {
    pub(super) widget: Option<String>,
    events: std::collections::VecDeque<(WindowId,Value)>,
    seq: u64,
    lost: u64,
}

impl<S:Spec> Kernel<S> {
    pub(crate) fn widget_metadata(&self, win:WindowId, widget:&uzor::input::core::WidgetInfo) -> Value {
        let c = self.input.view().coordinator(win);
        let sense = c.and_then(|c|c.widget_sense(&widget.id));
        let cursor = c.and_then(|c|c.widget_cursor(&widget.id));
        let mut gestures = vec![];
        if let Some(s) = sense {
            for (supported,name) in [(s.click,"click"),(s.scroll,"wheel"),(s.hover,"hover"),
                (s.drag,"drag"),(s.keyboard,"key"),(s.text,"text"),(s.ime,"ime"),(s.touch,"touch")] {
                if supported { gestures.push(name); }
            }
        }
        let parent = widget.parent.as_ref().map(|id| id.as_str());
        json!({"id":widget.id.as_str(),"registered":true,"input_parent":parent,"flat":parent.is_none(),
            "layout_parent":null,"overlay_owner":null,"rect":crate::parity::live::rect(widget.rect),
            "gestures":gestures,"cursor":cursor.map(|c|format!("{c:?}"))})
    }

    pub(crate) fn probe(&self, win:WindowId, x:f64, y:f64, kind:&str) -> Value {
        let point = Point::new(x,y);
        if !matches!(kind,"click"|"hover"|"wheel"|"drag") {
            return json!({"result":"unresolved","reason":"unsupported gesture"});
        }
        if let Some(cap) = self.input.view().capture(win) {
            return match cap {
                Capture::Widget(id) => json!({"result":"hit","target":id.as_str(),"capture":id.as_str()}),
                Capture::Engine(owner) => json!({"result":"unresolved","reason":"engine capture","capture":format!("{owner:?}")}),
            };
        }
        match self.overlays.hit(win,point) {
            OverlayHit::Shielded{slot,..} => return json!({"result":"blocked","blocker":slot.0,"target":null}),
            OverlayHit::Overlay{slot,..} => return json!({"result":"unresolved","slot":slot.0,"reason":"overlay intercept policy"}),
            OverlayHit::None => {}
        }
        if matches!(kind,"click"|"drag") && self.layout.hit(win,point).claims_press() {
            return json!({"result":"blocked","blocker":"layout","target":null});
        }
        let Some(c) = self.input.view().coordinator(win) else {
            return json!({"result":"unresolved","reason":"window has no coordinator"});
        };
        let widget = if kind=="wheel" { c.process_scroll(x,y) } else { c.hit_test_now(x,y) };
        json!({"target":widget.as_ref().map(|w|w.as_str()),
            "result":if widget.is_some() {"hit"} else {"unhandled"}})
    }

    pub(crate) fn scroll_hit(&self,win:WindowId,x:f64,y:f64) -> Option<String> {
        self.input.view().coordinator(win)?.process_scroll(x,y).map(|w|w.as_str().to_owned())
    }

    fn owners(&self,win:WindowId) -> Value {
        json!({"capture":self.captured_widget(win),
            "touch_capture":self.touch_capture.as_ref().filter(|(w,_)|*w==win).map(|(_,id)|id.as_str()),
            "focus":self.input.view().focused(win).map(|id|id.as_str()),
            "overlays":self.overlays.view().stack(win).map(|o|o.slot().0).collect::<Vec<_>>()})
    }

    fn candidates(&self,win:WindowId,x:f64,y:f64)->Vec<Value> {
        self.widget_snapshot(win).into_iter().filter(|w|w.rect.contains(x,y))
            .map(|w|json!({"id":w.id.as_str(),"rect":crate::parity::live::rect(w.rect)})).collect()
    }

    pub(crate) fn probe_details(&self,win:WindowId,x:f64,y:f64,kind:&str)->Value {
        let mut result=self.probe(win,x,y,kind);
        result["candidates"]=json!(self.candidates(win,x,y));
        let target=result["target"].clone();
        Self::explain(&mut result,&target);
        result
    }

    fn explain(e:&mut Value,target:&Value) {
        let blocked=e["blocked"]==true || e["result"]=="blocked";
        let captured=!e["capture"].is_null() || !e["before"]["capture"].is_null() || !e["after"]["capture"].is_null();
        for candidate in e["candidates"].as_array_mut().into_iter().flatten() {
            candidate["rejection"]=if &candidate["id"]==target {Value::Null}
                else if captured {json!("capture")}
                else if blocked {json!("shield or layout")}
                else {json!("not selected by router")};
        }
    }

    pub(super) fn observe_input(&mut self, win:WindowId, at:Seconds, e:&InputEvent) -> Value {
        self.history.widget = None;
        let input = crate::parity::live::safe_event(e);
        if input.is_null() { return Value::Null; }
        let mut evidence = json!({"input":input,"t_ms":(at.get()*1000.).round() as u64,
            "window":win.get(),"before":self.owners(win)});
        if let (Some(x),Some(y)) = (input["x"].as_f64(),input["y"].as_f64()) {
            let kind = if input["kind"]=="wheel" {"wheel"} else if input["phase"]=="moved" {"hover"} else {"click"};
            evidence["prediction"] = self.probe(win,x,y,kind);
            evidence["candidates"] = json!(self.candidates(win,x,y));
        }
        evidence
    }

    pub(super) fn finish_input(&mut self,win:WindowId,mut e:Value) {
        if e.is_null() { return; }
        let after = self.owners(win);
        let h = &mut self.history;
        h.seq+=1;
        e["after"] = after;
        e["event_id"] = json!(h.seq);
        e["widget"] = json!(h.widget.take());
        e["path"] = json!(self.trace);
        e["blocked"] = json!(self.trace.iter().any(|hop|matches!(*hop,"overlay:consumed"|"layout:zone")));
        let capture=self.trace.contains(&"capture:widget");
        if capture && e["widget"].is_null() {e["widget"]=e["before"]["capture"].clone();}
        if e["input"]["kind"]=="touch" && e["widget"].is_null() {
            e["widget"]=if e["after"]["touch_capture"].is_null() {e["before"]["touch_capture"].clone()}
                else {e["after"]["touch_capture"].clone()};
        }
        let target=e["widget"].clone();
        Self::explain(&mut e,&target);
        e["consumed"]=if e["blocked"]==true || !target.is_null() || self.trace.iter().any(|hop|
            matches!(*hop,"overlay:body"|"overlay:escape"|"capture:layout"|"capture:overlay"|"text"|"keymap")) {
            json!(true)
        } else if self.trace.contains(&"content") {json!(false)} else {Value::Null};
        if h.events.len()==512 { h.events.pop_front(); h.lost+=1; }
        h.events.push_back((win,e));
    }

    pub(crate) fn inspection_history(&self,win:WindowId) -> Value {
        let h = &self.history;
        json!({"seq":h.seq,"dropped_events":h.lost,"truncated":h.lost>0,
            "events":h.events.iter().filter(|(w,_)|*w==win).map(|(_,e)|e).collect::<Vec<_>>()})
    }
}
