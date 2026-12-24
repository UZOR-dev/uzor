//! Right clicks require an opt-in and evidence of the actual delivery.
//! A matching replay alone would also accept a guest that always clicks left.
use super::{Session,guest};
use serde_json::{Value,json};

fn right(step:&Value)->bool {
    step["params"]["button"]=="right" &&
        matches!(step["method"].as_str(),Some("click"|"down"|"up"))
}

impl Session {
    // A v1 case always targets both sides. A seek only needs the capabilities
    // of the steps it will execute. Leave legacy left-only sessions untouched.
    pub(super) fn require_right(&mut self,cmd:&Value)->Result<(),String> {
        let steps=self.case["steps"].as_array().unwrap();
        let needed=match cmd["op"].as_str() {
            Some("step")=>steps.get(self.position()).is_some_and(right),
            Some("replay")=>{
                let end=steps.iter().position(|s|s["id"]==cmd["until"]).map_or(steps.len(),|i|i+1);
                steps[..end].iter().any(right)
            }
            _=>false,
        };
        if !needed {return Ok(());}
        let reply=self.guest.request(json!({"version":1,"op":"capabilities"}))
            .map_err(|why|format!("pointer_right capabilities request failed: {why}"))?;
        if let Some(why)=guest::missing_reason(&reply) {
            return Err(format!("pointer_right capabilities unavailable: {why}"));
        }
        for side in ["a","b"] {
            if reply["version"]!=1 || reply["op"]!="capabilities" ||
                !reply[side]["capabilities"].as_array().is_some_and(|v|v.iter().any(|c|c=="pointer_right")) {
                return Err(format!("guest {side} did not advertise pointer_right"));
            }
        }
        Ok(())
    }
}

// Recheck the completed prefix, including when a later guest report changes
// an earlier event. The trace and the case are both ordered by step.
pub(super) fn verify(steps:&[Value],trace:&Value)->Result<(),String> {
    let mut events=trace.as_array().into_iter().flatten().peekable();
    for step in steps.iter().filter(|s|right(s)) {
        let id=step["id"].as_str().ok_or("missing pointer_right step ID")?;
        let phases:&[&str]=match step["method"].as_str() {
            Some("click")=>&["moved","down","up"],
            Some("down")=>&["down"],
            _=>&["up"],
        };
        while events.peek().is_some_and(|e|e["step_id"]!=id) {events.next();}
        for &phase in phases {
            let e=events.next_if(|e|e["step_id"]==id)
                .ok_or_else(||format!("{id} missing pointer_right {phase} event"))?;
            for side in ["a","b"] {
                let input=&e["input"][side];
                if input["kind"]!="pointer" || input["phase"]!=phase {
                    return Err(format!("{id} input.{side} expected pointer_right phase {phase}"));
                }
                if phase=="moved" {
                    if !input["button"].is_null() {
                        return Err(format!("{id} input.{side} expected moved without a button before right down"));
                    }
                    continue;
                }
                if input["button"]!="right" {
                    return Err(format!("{id} input.{side} expected {phase} button=right, got {}",input["button"]));
                }
                let route=&e[side]["route"];
                if route["phase"]!=phase || route["button"]!="right" {
                    return Err(format!("{id} {side}.route expected {phase} button=right, got {} button={}",
                        route["phase"],route["button"]));
                }
            }
        }
        if events.peek().is_some_and(|e|e["step_id"]==id) {
            return Err(format!("{id} unexpected extra pointer_right event"));
        }
    }
    Ok(())
}
