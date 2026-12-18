//! A five second take. Compile once per edit, then read any tick without a cursor.
use crate::contact::{Contact, Motion, P, Wall};

pub const HZ: usize = 120;
pub const END: usize = HZ * 5;
pub const BODY: &str = "disc-01";
pub const BARRIER: &str = "wall-01";
pub const RADIUS: f64 = 0.34;
pub const START: P = P(-6., 0.8);
pub const SPEED: f64 = 2.4;

// (first affected step, latched lateral direction). Step t integrates [t, t+1].
pub type Inputs = Vec<(usize, i8)>;
pub fn recorded() -> Inputs {
    vec![(0, 0), (42, -1), (158, 0), (225, 1), (350, 0), (405, -1), (505, 0)]
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub p: P,
    pub lateral: f64,
    pub support: Option<Contact>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Event {
    pub tick: usize,
    pub start: bool,
    pub hit: Contact,
}

// A bend can change the supporting edge while the object pair stays in contact.
#[derive(Default)]
pub struct Pair(Option<Contact>);

impl Pair {
    pub fn observe(&mut self, tick: usize, motion: Motion, out: &mut Vec<Event>) {
        if self.0.is_none() {
            if let Some(hit) = motion.first {
                out.push(Event { tick, start: true, hit });
            }
        }
        if motion.resting.is_none() {
            if let Some(hit) = self.0.or(motion.first) {
                out.push(Event { tick, start: false, hit });
            }
        }
        self.0 = motion.resting;
    }
}

#[derive(Debug, PartialEq)]
pub struct Trace {
    pub poses: Vec<Pose>,
    pub events: Vec<Event>,
}

impl Trace {
    pub fn record(inputs: &Inputs, wall: Option<&Wall>) -> Self {
        let mut pair = Pair::default();
        let mut events = Vec::new();
        let mut pose = Pose { p: START, ..Pose::default() };
        let mut poses = Vec::with_capacity(END + 1);
        poses.push(pose);
        let mut controls = inputs.iter().peekable();
        let mut steer = 0;
        for t in 0..END {
            while let Some(&&(_, value)) = controls.peek().filter(|e| e.0 <= t) {
                steer = value;
                controls.next();
            }
            let dt = 1. / HZ as f64;
            pose.lateral += (steer as f64 * 1.85 - pose.lateral) * (12. * dt);
            let z = (pose.p.1 + pose.lateral * dt).clamp(-3.5, 3.5);
            let delta = P(SPEED * dt, z - pose.p.1);
            if let Some(w) = wall {
                let motion = w.slide(pose.p, delta, RADIUS);
                pair.observe(t + 1, motion, &mut events);
                pose.p = motion.to;
                pose.support = motion.resting;
            } else {
                pose.p = pose.p + delta;
            }
            poses.push(pose);
        }
        Self { poses, events }
    }

    pub fn divergence(&self, original: &Self) -> Option<usize> {
        self.poses.iter().zip(&original.poses).position(|(a, b)| a.p != b.p)
    }
}

/// Only forward playback can deliver events. A seek changes the cursor alone.
/// Rewinding or re-reading a pose never re-arms a delivered event.
#[derive(Default)]
pub struct Transport {
    pub tick: usize,
    pub playing: bool,
    origin: Option<(u64, usize)>,
    pub delivered: Vec<usize>,
}

impl Transport {
    pub fn seek(&mut self, tick: usize) {
        self.tick = tick.min(END);
        self.playing = false;
        self.origin = None;
    }

    pub fn play(&mut self) {
        if self.tick == END { self.tick = 0; }
        self.playing = true;
        self.origin = None;
    }

    pub fn advance(&mut self, now_us: u64, trace: &Trace, mut emit: impl FnMut(&Event)) {
        if !self.playing { return; }
        let (start, at) = *self.origin.get_or_insert((now_us, self.tick));
        let elapsed = now_us.saturating_sub(start).min(5_000_000);
        // The host rounds its timestamps to microseconds. Absorb the one
        // microsecond of error from subtracting two rounded timestamps.
        let next = (at + ((elapsed + 1) * HZ as u64 / 1_000_000) as usize).min(END);
        if next <= self.tick { return; }
        let from = trace.events.partition_point(|e| e.tick <= self.tick);
        for (i, event) in trace.events.iter().enumerate().skip(from) {
            if event.tick > next { break; }
            if !self.delivered.contains(&i) {
                self.delivered.push(i);
                emit(event);
            }
        }
        self.tick = next;
        self.playing = next < END;
    }
}
