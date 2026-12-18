//! Authoring and play share one validated level. Visual edits keep the live game.
use serde_json::{json, Value};
use uzor_framework::Revision;
use uzor_simulation::{
    contact::{P, Wall, simplify}, game::{Control, Game, Outcome, Span, HZ},
};
use crate::assets::{Assets, Level};
use crate::ground::View;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool { Crown, Trunk, Aim, Fence, Pickup, Hazard, Spawn, Exit }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Param { Height, Opacity, Softness, Offset }

impl Param {
    pub fn range(self) -> (f64,f64) {
        match self {
            Self::Height => (2.,10.), Self::Opacity => (0.,1.),
            Self::Softness => (0.,0.6), Self::Offset => (-3.,3.),
        }
    }

    pub fn get(self, l: &Level) -> f64 {
        match self {
            Self::Height => l.tree.height, Self::Opacity => l.light.opacity,
            Self::Softness => l.light.softness, Self::Offset => l.tree.root.1,
        }
    }
}

pub enum Edit {
    Ink(Tool,Vec<P>),
    Point(Tool,P),
    Adjust(Param,f64),
    Sun(P),
    Flip,
    Undo,
    New(Level),
}

pub struct World {
    pub rev: Revision,
    pub level: Level,
    pub assets: Assets,
    pub history: Vec<Level>,
    pub game: Game,
    pub running: bool,
    pub log: Vec<Span>,
    pub input: Control,
    pub destination: Option<P>,
    // Index and first tick of the current run of equal controls.
    pub replay: Option<(usize,u32)>,
    pub jump_pending: bool,
    last: Option<u64>,
    fraction: u64,
}

impl World {
    pub fn new(level: Level) -> Result<Self, &'static str> {
        let assets = Assets::build(&level)?;
        let game = Game::new(&level.course)?;
        Ok(Self { rev: Revision::ZERO, level, assets, game, running:false,
            history: vec![], log: vec![], input: Control::default(), destination: None,
            replay: None, jump_pending:false, last: None, fraction: 0 })
    }

    pub fn edit(&mut self, edit: Edit) -> Result<(), &'static str> {
        if self.running { return Err("pause to edit"); }
        let undo = matches!(edit, Edit::Undo);
        let mut next = self.level.clone();
        match edit {
            Edit::Undo => next = self.history.last().ok_or("empty history")?.clone(),
            Edit::New(l) => next = l,
            Edit::Ink(tool, raw) => {
                let mut pts = simplify(&raw).ok_or("invalid stroke")?;
                match tool {
                    Tool::Crown => next.tree.crown = pts,
                    Tool::Trunk => {
                        if pts[0].1 > pts.last().unwrap().1 { pts.reverse(); }
                        if pts[0].len() < 0.1 { pts[0] = P(0.,0.); }
                        else { pts.insert(0,P(0.,0.)); }
                        next.tree.trunk = pts;
                    }
                    Tool::Fence => next.course.wall = Some(Wall { points:pts, block_left:true }),
                    _ => return Err("expected a drawing tool"),
                }
            }
            Edit::Point(tool,p) => {
                let toggle = |items: &mut Vec<P>| {
                    if let Some(i) = items.iter().position(|&q| (q-p).len() < 0.45) {
                        items.remove(i);
                    } else { items.push(p); }
                };
                match tool {
                    Tool::Aim => next.aim(p),
                    Tool::Pickup => toggle(&mut next.course.pickups),
                    Tool::Hazard => toggle(&mut next.course.hazards),
                    Tool::Spawn => next.course.spawn = p,
                    Tool::Exit => next.course.exit = p,
                    _ => return Err("expected a placement tool"),
                }
            }
            Edit::Adjust(param, value) => {
                let (lo,hi) = param.range();
                if !(lo..=hi).contains(&value) { return Err("outside parameter range"); }
                match param {
                    Param::Height => next.tree.height = value,
                    Param::Opacity => next.light.opacity = value,
                    Param::Softness => next.light.softness = value,
                    Param::Offset => next.tree.root.1 = value,
                }
            }
            Edit::Sun(slope) => next.light.slope = slope,
            Edit::Flip => {
                let w = next.course.wall.as_mut().ok_or("no boundary")?;
                w.block_left = !w.block_left;
            }
        }
        next.validate()?;
        if self.level == next { return Err("unchanged"); }
        let mut geometry = next.tree.clone();
        geometry.root = self.level.tree.root;
        if geometry != self.level.tree || next.leaves != self.level.leaves || next.bark != self.level.bark
            || next.grass != self.level.grass || next.path != self.level.path {
            self.assets = Assets::build(&next)?;
        } else if next.light != self.level.light || next.tree.root != self.level.tree.root {
            self.assets.relight(&next)?;
        }
        if next.course != self.level.course {
            self.game = Game::new(&next.course)?;
            self.log.clear();
            self.replay = None;
            self.fraction = 0;
        }
        let old = std::mem::replace(&mut self.level, next);
        if undo { self.history.pop(); }
        else {
            if self.history.len() == 32 { self.history.remove(0); }
            self.history.push(old);
        }
        self.rev.bump();
        Ok(())
    }

    pub fn pause(&mut self) {
        self.running = false;
        self.last = None;
        self.input = Control::default();
        self.jump_pending = false;
        self.destination = None;
    }

    pub fn reset(&mut self) {
        self.pause();
        self.game = Game::new(&self.level.course).unwrap();
        self.replay = None;
        self.log.clear();
        self.fraction = 0;
    }

    pub fn play(&mut self) {
        if self.game.state().outcome != Outcome::Playing { self.reset(); }
        self.running = true;
        self.last = None;
    }

    pub fn repeat(&mut self) -> Result<(), &'static str> {
        if self.log.is_empty() { return Err("nothing recorded"); }
        self.seek(0)?;
        self.play();
        Ok(())
    }

    pub fn seek(&mut self, tick: u32) -> Result<(), &'static str> {
        if tick > self.log.iter().map(|s| s.ticks).sum::<u32>() { return Err("tick outside recording"); }
        let mut game = Game::new(&self.level.course)?;
        let mut left = tick;
        let mut cursor = (0,0);
        for (i,span) in self.log.iter().enumerate() {
            let count = left.min(span.ticks);
            for _ in 0..count { game.step(span.input); }
            left -= count;
            if count == span.ticks { cursor = (i+1, tick-left); }
            if left == 0 { break; }
        }
        self.pause();
        self.game = game;
        self.fraction = 0;
        self.replay = (cursor.0 < self.log.len()).then_some(cursor);
        Ok(())
    }

    pub fn advance(&mut self, now: u64) {
        if !self.running { return; }
        let last = self.last.replace(now).unwrap_or(now);
        self.fraction += now.saturating_sub(last).min(300_000_000)*HZ as u64;
        while self.running && self.fraction >= 1_000_000 {
            self.fraction -= 1_000_000;
            let tick = self.game.state().tick;
            let command = if let Some((index,start)) = self.replay {
                let span = self.log[index];
                if tick+1 == start+span.ticks { self.replay = Some((index+1,tick+1)); }
                span.input
            } else {
                let mut command = self.input;
                command.jump |= std::mem::take(&mut self.jump_pending);
                if let Some(target) = self.destination {
                    let delta = target - self.game.state().position;
                    let dir = |d: f64| if d.abs() < 0.05 { 0 } else { d.signum() as i8 };
                    command.x = dir(delta.0);
                    command.z = dir(delta.1);
                    if command.x == 0 && command.z == 0 { self.destination = None; }
                }
                if let Some(span) = self.log.last_mut().filter(|s| s.input == command) {
                    span.ticks += 1;
                } else { self.log.push(Span { ticks:1, input:command }); }
                command
            };
            self.game.step(command);
            if self.replay.is_some_and(|(index,_)| index == self.log.len()) {
                self.replay = None;
                self.pause();
            } else if self.game.state().outcome != Outcome::Playing { self.pause(); }
        }
    }

    pub fn state(&self) -> Value {
        let s = self.game.state();
        json!({"revision":self.rev.get(),"running":self.running,"replaying":self.replay.is_some(),
            "hz":HZ, "state":s, "probe":self.probe(s.position), "assets":self.assets.stats(),
            "light":self.level.light, "undo":self.history.len(), "recorded":self.log.len()})
    }

    pub fn probe(&self, p: P) -> Value {
        json!({"xz":p, "shadow":self.assets.shadow.sample(p), "top":View::Top.project(p,0.),
            "perspective":View::Perspective.project(p,0.)})
    }
}
