//! One reducer for the host, direct manipulation and app-command.
use uzor_framework::Revision;

use crate::contact::{P, Wall};
use crate::replay::{recorded, Inputs, Trace, Transport, END};
use crate::sketch::{Stroke, View, MAX_INK};

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub inputs: Inputs,
    pub stroke: Option<Stroke>,
}

pub struct Lab {
    pub revision: Revision,
    pub world: Revision,
    pub scene: Scene,
    pub draft: Option<Stroke>,
    pub selected: Option<usize>,
    pub baseline: Trace,
    pub trace: Trace,
    pub clock: Transport,
    pub history: Vec<Scene>,
}

#[derive(Clone, Debug)]
pub enum Edit {
    Play,
    Pause,
    Replay,
    Seek(usize),
    Steer(i8),
    Sample,
    Draw(View, Vec<P>, bool),
    Select(View, P),
    Move(View, usize, P),
    Flip,
    Apply,
    Discard,
    Undo,
}

impl Default for Lab {
    fn default() -> Self {
        let inputs = recorded();
        Self {
            revision: Revision::ZERO, world: Revision::ZERO,
            baseline: Trace::record(&inputs, None), trace: Trace::record(&inputs, None),
            scene: Scene { inputs, stroke: None }, clock: Transport::default(),
            draft: None, selected: None, history: vec![],
        }
    }
}

impl Lab {
    pub fn stroke(&self) -> Option<&Stroke> {
        self.draft.as_ref().or(self.scene.stroke.as_ref())
    }

    pub fn wall(&self) -> Option<&Wall> { self.stroke()?.wall.as_ref() }

    fn install(&mut self, scene: Scene, undo: bool) {
        let old = std::mem::replace(&mut self.scene, scene);
        if !undo {
            // Same bounded, one-snapshot-per-accepted-edit policy as Studio.
            if self.history.len() == 32 { self.history.remove(0); }
            self.history.push(old);
        }
        let wall = self.scene.stroke.as_ref().and_then(|s| s.wall.as_ref());
        self.baseline = Trace::record(&self.scene.inputs, None);
        self.trace = Trace::record(&self.scene.inputs, wall);
        self.clock.delivered.clear();
        self.draft = None;
        self.selected = None;
        self.world.bump();
    }

    pub fn apply(&mut self, revision: u64, op: Edit) -> Result<(), &'static str> {
        use Edit::*;
        if revision != self.revision.get() { return Err("stale revision"); }
        let tick = self.clock.tick;
        if self.clock.playing && !matches!(op, Pause | Seek(_) | Replay | Steer(_)) {
            return Err("pause to edit");
        }
        if self.draft.is_some() && matches!(op, Play | Replay | Undo | Steer(_)) {
            return Err("apply or discard the preview");
        }
        match op {
            Play => self.clock.play(),
            Pause => self.clock.seek(tick),
            Replay => { self.clock.seek(0); self.clock.play(); }
            Seek(t) if t <= END => self.clock.seek(t),
            Seek(_) => return Err("tick outside take"),
            Steer(value) => {
                if !(-1..=1).contains(&value) || tick == END { return Err("invalid steering step"); }
                let mut next = self.scene.clone();
                let i = next.inputs.partition_point(|e| e.0 < tick);
                if next.inputs.get(i).is_some_and(|e| e.0 == tick) {
                    next.inputs[i].1 = value;
                } else {
                    next.inputs.insert(i, (tick, value));
                }
                if next == self.scene { return Err("steering unchanged"); }
                // A steering edit cannot change events at or before its input tick.
                let delivered = std::mem::take(&mut self.clock.delivered);
                self.install(next, false);
                self.clock.delivered = delivered.into_iter()
                    .filter(|&i| self.trace.events.get(i).is_some_and(|e| e.tick <= tick)).collect();
            }
            Sample => {
                self.draft = Some(Stroke::example(tick));
                self.selected = None;
            }
            Draw(view, samples, side) => {
                if !(2..=MAX_INK).contains(&samples.len()) { return Err("invalid sample count"); }
                self.draft = Some(Stroke::draw(view, tick, samples, side));
                self.selected = None;
            }
            Select(view, pixel) => {
                let w = self.wall().ok_or("no wall")?;
                let i = view.vertex(w, pixel).ok_or("no vertex here")?;
                self.selected = Some(i);
            }
            Move(view, i, pixel) => {
                let mut stroke = self.stroke().cloned().ok_or("no wall")?;
                let w = stroke.wall.as_mut().ok_or("pending ground projection")?;
                let p = view.ground(pixel).ok_or("vertex outside ground")?;
                *w.points.get_mut(i).ok_or("unknown vertex")? = p;
                self.draft = Some(stroke);
                self.selected = Some(i);
            }
            Flip => {
                let mut stroke = self.stroke().cloned().ok_or("no wall")?;
                let w = stroke.wall.as_mut().ok_or("pending ground projection")?;
                w.block_left = !w.block_left;
                self.draft = Some(stroke);
            }
            Apply => {
                let preview = self.draft.as_ref().ok_or("no preview")?;
                preview.valid()?;
                let mut next = self.scene.clone();
                next.stroke = Some(preview.clone());
                if next == self.scene { return Err("wall unchanged"); }
                self.install(next, false);
            }
            Discard => {
                if self.draft.take().is_none() { return Err("no preview"); }
                self.selected = None;
            }
            Undo => {
                let previous = self.history.pop().ok_or("nothing to undo")?;
                self.install(previous, true);
            }
        }
        self.revision.bump();
        Ok(())
    }
}
