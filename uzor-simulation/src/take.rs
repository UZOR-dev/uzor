//! A read-only recording. The same tick drives pose sampling, the audio clock,
//! event inspection and the first video frame that can show a change.
use crate::contact::{Contact, P};
use crate::game::{Course, Game, HZ, Outcome, Span};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Stamp {
    pub tick: u32,
    pub sample: u64,
    pub frame: u32,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Clock {
    hz: u32,
    rate: u32,
    fps: u32,
}

impl Clock {
    pub fn new(rate: u32, fps: u32) -> Result<Self, &'static str> {
        if rate == 0 || rate % HZ != 0 || !(1..=60).contains(&fps)
            || rate % fps != 0 || HZ % fps != 0 {
            return Err("unsupported sample or picture clock");
        }
        Ok(Self { hz: HZ, rate, fps })
    }

    pub fn fps(self) -> u32 { self.fps }
    pub fn rate(self) -> u32 { self.rate }

    pub fn stamp(self, tick: u32) -> Stamp {
        Stamp {
            tick,
            sample: u64::from(tick)*u64::from(self.rate/HZ),
            frame: tick.div_ceil(HZ/self.fps),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Pose {
    pub position: [f64;3],
    pub forward: P,
    pub distance: f64,
}

#[derive(Debug, Serialize)]
pub struct Cue {
    pub at: Stamp,
    pub kind: &'static str,
    pub index: usize,
    pub object: String,
    #[serde(skip_serializing_if="Option::is_none")]
    pub contact: Option<Contact>,
}

#[derive(Debug, Serialize)]
pub struct Take {
    pub clock: Clock,
    pub frames: u32,
    pub poses: Vec<Pose>,
    pub cues: Vec<Cue>,
    pub outcome: Outcome,
}

impl Take {
    /// Object numbers refer to the immutable course snapshot accompanying this take.
    pub fn record(course: &Course, inputs: &[Span], clock: Clock) -> Result<Self, &'static str> {
        Game::validate_inputs(inputs)?;
        let mut game = Game::new(course)?;
        let mut pose = Pose {
            position: [course.spawn.0, 0., course.spawn.1],
            forward: P(0.,1.),
            distance: 0.,
        };
        let mut poses = vec![pose];
        let mut cues = vec![];
        'capture: for span in inputs {
            for _ in 0..span.ticks {
                let before = game.state();
                let (events, contacts, p) = (before.events.len(),before.contacts.len(),before.position);
                game.step(span.input);
                let state = game.state();
                let displacement = state.position - p;
                let travel = displacement.len();
                if travel > 1e-6 {
                    pose.forward = displacement * (1./travel);
                    pose.distance += travel;
                }
                pose.position = [state.position.0,state.height,state.position.1];
                poses.push(pose);
                let at = clock.stamp(state.tick);
                for e in &state.contacts[contacts..] {
                    cues.push(Cue { at, kind: if e.start { "touch" } else { "release" },
                        object:"wall".into(), index:e.hit.edge, contact:Some(e.hit) });
                }
                for &(_,kind,id) in &state.events[events..] {
                    let object = match kind {
                        "pickup" => format!("pickup/{id}"),
                        "hit" => format!("hazard/{id}"),
                        "exit" => "exit".into(),
                        _ => "player".into(),
                    };
                    cues.push(Cue { at, kind, index:id, object, contact:None });
                }
                if state.outcome != Outcome::Playing { break 'capture; }
            }
        }
        let frames = clock.stamp(game.state().tick).frame+1;
        Ok(Self { clock, frames, poses, cues, outcome:game.state().outcome })
    }

    /// The last frame holds the terminal pose even between two frame boundaries.
    pub fn frame(&self, index: u32) -> Option<(u32,Pose)> {
        if index >= self.frames { return None; }
        let tick = (index*(HZ/self.clock.fps)).min(self.poses.len() as u32-1);
        Some((tick,self.poses[tick as usize]))
    }
}
