//! Guest coordinates are in logical points. Display DPR and the comparison
//! buffer's physical dimensions never enter input routing.
use super::{Action, Viewer};
use serde_json::{json, Value};
use uzor::{Rect, input::{KeyCode,MouseButton}};
use uzor_framework::{KeyInput,KeyState,Point,PointerInput,WheelInput,WheelDelta};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Lane { A, B }
impl Lane {
    pub fn id(self) -> &'static str { match self { Self::A=>"a", Self::B=>"b" } }
}

#[derive(Clone, Copy)]
pub(super) struct Owner {
    pub lane: Lane,
    linked: bool,
    area: Rect,
}

impl Owner {
    fn coordinates(self, pos: Point, [w,h]: [f64;2]) -> (f64,f64) {
        let r = self.area;
        // Reversing two display scales can move an exact edge by a few
        // ulps (254 becomes 253.9999999999999). Preserve fractional input.
        let snap = |p:f64| if (p-p.round()).abs()<1e-9 { p.round() } else { p };
        (snap((pos.x-r.x)*w/r.width),snap((pos.y-r.y)*h/r.height))
    }

    fn destination(self) -> &'static str {
        if self.linked { "both" } else { self.lane.id() }
    }
}

#[derive(Default)]
pub(super) struct Pointer {
    pub owner: Option<Owner>,
    pub hot: Option<Action>,
    pressed: Option<Action>,
    // A pointer pressed in an empty gutter must not become a fresh guest
    // press or a host button click when it crosses a boundary.
    pub(super) down: bool,
}

fn inside(r: Rect, pos: Point) -> bool {
    pos.x>=r.x && pos.x<r.max_x() && pos.y>=r.y && pos.y<r.max_y()
}

impl Viewer {
    fn lane_at(&self, pos: Point) -> Option<Owner> {
        [Lane::A,Lane::B].into_iter().find_map(|lane| {
            let area = self.panels[lane as usize];
            inside(area,pos).then_some(Owner {lane,area,linked:self.linked})
        })
    }

    pub(super) fn manual(&mut self, side: &str, method: &str, params: Value) -> Result<(),String> {
        self.playing = false;
        self.offset = 0;
        self.session.manual += 1;
        let dt_ms = std::mem::take(&mut self.session.next_delta_ms);
        self.session.execute(json!({
            "op":"input","side":side,"step":{
                "id":format!("manual-{}",self.session.manual),"dt_ms":dt_ms,"mode":"spatial",
                "method":method,"params":params
            }
        }))
    }

    fn spatial(&mut self, owner: Owner, pos: Point, method: &str) -> Result<(),String> {
        let (x,y) = owner.coordinates(pos,self.session.viewport);
        self.manual(owner.destination(),method,json!({"x":x,"y":y}))
    }

    fn destination(&self) -> &'static str {
        self.pointer.owner.map(Owner::destination)
            .unwrap_or(if self.linked { "both" } else { self.selected.id() })
    }

    pub(super) fn blur(&mut self) -> Result<(),String> {
        let side = self.destination();
        self.pointer = Pointer::default();
        // A pressed window emits Cancelled before FocusChanged(false).
        // They describe one loss of ownership, including its original lane.
        if self.session.blurred.is_some() { return Ok(()); }
        self.session.blurred = Some(side);
        self.manual(side,"blur",json!({}))
    }

    pub(super) fn refocus(&mut self) -> Result<(),String> {
        let Some(side) = self.session.blurred.take() else { return Ok(()) };
        self.manual(side,"focus",json!({}))
    }

    pub(super) fn point(&mut self, event: PointerInput) -> Result<(),String> {
        use PointerInput::*;
        let pos = match event {
            Moved{pos,..} | Down{pos,button:MouseButton::Left,..} | Up{pos,button:MouseButton::Left,..} => pos,
            Cancelled => return self.blur(),
            Left => { self.pointer.hot = None; return Ok(()); }
            _ => return Ok(()),
        };
        let hot = self.controls.iter().find(|(_,r)|inside(*r,pos)).map(|(a,_)|*a);
        self.pointer.hot = hot;
        match event {
            Down{..} if !self.pointer.down => {
                self.pointer.down = true;
                self.pointer.pressed = hot;
                if hot.is_none() {
                    if let Some(owner) = self.lane_at(pos) {
                        // A stand-alone cancellation may have no window
                        // focus transition before the next gesture.
                        self.refocus()?;
                        self.selected = owner.lane;
                        self.pointer.owner = Some(owner);
                        return self.spatial(owner,pos,"down");
                    }
                }
            }
            Moved{..} => {
                let owner = if self.pointer.down { self.pointer.owner } else { self.lane_at(pos) };
                if let Some(owner) = owner { return self.spatial(owner,pos,"move"); }
            }
            Up{..} if self.pointer.down => {
                self.pointer.down = false;
                let pressed = self.pointer.pressed.take();
                // Do not clamp an outside up. Use the original transform even
                // after resize, crossing the centre gutter or entering a button.
                if let Some(owner) = self.pointer.owner.take() {
                    return self.spatial(owner,pos,"up");
                }
                if let Some(action) = pressed.filter(|a|Some(*a)==hot) {
                    return self.act(action);
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn wheel(&mut self, wheel: WheelInput) -> Result<(),String> {
        if self.pointer.down && self.pointer.owner.is_none() { return Ok(()); }
        let Some(owner) = self.pointer.owner.or_else(||self.lane_at(wheel.pos)) else { return Ok(()) };
        let (x,y) = owner.coordinates(wheel.pos,self.session.viewport);
        let (dx,dy) = match wheel.delta {
            WheelDelta::Pixels{x,y} => (x,y),
            WheelDelta::Lines{x,y} => (x*40.,y*40.),
        };
        self.manual(owner.destination(),"scroll",json!({"x":x,"y":y,"dx":dx,"dy":dy}))
    }

    pub(super) fn typed(&mut self, text: &str) -> Result<(),String> {
        // Only the neutral numeric fixture declares its text safe to trace.
        if text.is_empty() || text.len()>32 || !text.bytes().all(|c|c.is_ascii_digit()) { return Ok(()); }
        self.manual(self.destination(),"type",json!({"text":text}))
    }

    pub(super) fn key(&mut self, key: KeyInput) -> Result<(),String> {
        if key.state == KeyState::Up || key.mods.alt { return Ok(()); }
        if key.mods.ctrl || key.mods.meta {
            if key.code == KeyCode::A && !key.mods.shift {
                return self.manual(self.destination(),"key",json!({"key":"Ctrl+A"}));
            }
            return Ok(());
        }
        use KeyCode::*;
        match key.code {
            Enter|Tab|Escape|Backspace|Delete|Home|End|ArrowLeft|ArrowRight|ArrowUp|ArrowDown|Space =>
                self.manual(self.destination(),"key",json!({"key":format!("{:?}",key.code)})),
            Num0|Num1|Num2|Num3|Num4|Num5|Num6|Num7|Num8|Num9 => self.typed(&format!("{:?}",key.code)[3..]),
            _ => self.typed(key.text.as_deref().unwrap_or("")),
        }
    }
}
