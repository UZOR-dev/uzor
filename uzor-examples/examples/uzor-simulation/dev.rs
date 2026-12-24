//! Read-only inspection has no clock or renderer side effects.
use serde_json::{json, Value};

use crate::contact::{Contact, P};
use crate::lab::{Edit, Lab};
use crate::replay::{Event, Pose, BARRIER, BODY, END, HZ, RADIUS, SPEED, START};
use crate::sketch::{Stroke, View, HEIGHT, MAX_INK, WIDTH};

type Reply = Result<Value, &'static str>;

fn index(v: &Value) -> Result<usize, &'static str> {
    v.as_u64().and_then(|n| n.try_into().ok()).ok_or("expected an unsigned index")
}

fn view(cmd: &Value) -> Result<View, &'static str> {
    match cmd["view"].as_str() {
        Some("top") => Ok(View::Top),
        Some("perspective") => Ok(View::Perspective),
        _ => Err("expected top or perspective"),
    }
}

fn pixel(v: &Value) -> Result<P, &'static str> {
    if v.as_array().is_none_or(|a| a.len() != 2) { return Err("expected [x,y]"); }
    let p = P(v[0].as_f64().ok_or("missing x")?, v[1].as_f64().ok_or("missing y")?);
    if p.0.abs() > WIDTH * 4. || p.1.abs() > HEIGHT * 4. { return Err("sample outside margin"); }
    Ok(p)
}

fn parse(cmd: &Value) -> Result<Edit, &'static str> {
    if cmd.get("wall").is_some_and(|id| id != BARRIER) { return Err("unknown wall"); }
    let v = &cmd["value"];
    Ok(match cmd["id"].as_str().ok_or("missing id")? {
        "play" => Edit::Play,
        "pause" => Edit::Pause,
        "replay" => Edit::Replay,
        "seek" => Edit::Seek(index(v)?),
        "steer" => Edit::Steer(v.as_i64().and_then(|n| n.try_into().ok()).ok_or("invalid direction")?),
        "sample" => Edit::Sample,
        "draw" => {
            let raw = v.as_array().ok_or("expected pixels")?;
            if raw.len() > MAX_INK { return Err("too many samples"); }
            let side = match cmd["block"].as_str() {
                Some("left") => true, Some("right") => false, _ => return Err("choose left or right"),
            };
            Edit::Draw(view(cmd)?, raw.iter().map(pixel).collect::<Result<_, _>>()?, side)
        }
        "select" => Edit::Select(view(cmd)?, pixel(v)?),
        "move" => Edit::Move(view(cmd)?, index(&cmd["vertex"])?, pixel(v)?),
        "flip" => Edit::Flip,
        "apply" => Edit::Apply,
        "discard" => Edit::Discard,
        "undo" => Edit::Undo,
        _ => return Err("unknown operation"),
    })
}

fn hit(c: Contact) -> Value {
    json!({"point":c.point.pair(), "normal":c.normal.pair(), "edge":c.edge})
}

pub fn event(e: &Event) -> Value {
    let kind = if e.start { "start" } else { "end" };
    json!({"id":format!("{BODY}/{BARRIER}/{}/{kind}", e.tick), "tick":e.tick,
           "body":BODY, "wall":BARRIER, "kind":kind, "contact":hit(e.hit)})
}

fn mark(s: &Stroke) -> Value {
    let points = |camera: View| s.wall.as_ref().map(|w| {
        w.points.iter().map(|&p| camera.project(p, 0.).pair()).collect::<Vec<_>>()
    });
    json!({"id": BARRIER, "source":{"view":s.view.name(), "tick":s.tick, "size":[WIDTH,HEIGHT],
           "pixels":s.raw.iter().map(|p| p.pair()).collect::<Vec<_>>()},
           "pending":s.valid().err(), "block":s.wall.as_ref().map(|w| if w.block_left {"left"} else {"right"}),
           "xz":s.wall.as_ref().map(|w| w.points.iter().map(|p| p.pair()).collect::<Vec<_>>()),
           "top":points(View::Top), "perspective":points(View::Perspective)})
}

fn pose(t: usize, p: Pose) -> Value {
    json!({"id":BODY, "tick":t, "xz":p.p.pair(), "lateral_motor":p.lateral, "support":p.support.map(hit)})
}

impl Lab {
    pub fn state(&self) -> Value {
        let t = self.clock.tick;
        json!({"revision":self.revision.get(), "world":self.world.get(), "playing":self.clock.playing,
               "tick":t, "hz":HZ, "end":END, "body":pose(t, self.trace.poses[t]),
               "divergence":self.trace.divergence(&self.baseline), "undo":self.history.len(),
               "selected":self.selected.map(|i|json!({"id":BARRIER,"vertex":i})),
               "preview":self.draft.as_ref().map(mark), "wall":self.scene.stroke.as_ref().map(mark),
               "delivered":self.clock.delivered.iter().map(|&i| event(&self.trace.events[i])).collect::<Vec<_>>()})
    }

    pub fn trace_json(&self) -> Value {
        json!({"revision":self.revision.get(), "world":self.world.get(), "hz":HZ, "end":END,
               "initial":{"body":BODY,"xz":START.pair(),"radius":RADIUS,"speed":SPEED,"lateral_motor":0.},
               "inputs":self.scene.inputs, "wall":self.scene.stroke.as_ref().map(mark),
               "divergence":self.trace.divergence(&self.baseline),
               "events":self.trace.events.iter().map(event).collect::<Vec<_>>()})
    }

    pub fn inspect(&self, method: &str, params: &Value) -> Option<Reply> {
        match method {
            "sim-state" => Some(Ok(self.state())),
            "sim-trace" => Some(Ok(self.trace_json())),
            "sim-pose" => Some(index(&params["tick"]).and_then(|t| {
                if t > END { return Err("tick outside take"); }
                Ok(json!({"world":self.world.get(), "before":pose(t, self.baseline.poses[t]),
                          "current":pose(t, self.trace.poses[t])}))
            })),
            _ => None,
        }
    }

    pub fn command(&mut self, cmd: &Value) -> Reply {
        let rev = cmd["revision"].as_u64().ok_or("missing revision")?;
        if cmd.get("tick").is_some_and(|v| v.as_u64() != Some(self.clock.tick as u64)) {
            return Err("stale tick");
        }
        self.apply(rev, parse(cmd)?)?;
        Ok(self.state())
    }
}
