//! One dynamic sphere, URX floor response, optional swept boundary and spatial triggers.
//! Controls are sampled at tick boundaries. Cameras and light never enter the simulation.
use glam::Vec3;
use serde::{Deserialize, Serialize};
use uzor_urx_physics::{BodyId, Collider, PhysicsWorld};
use crate::contact::{Event, Motion, P, Pair, Wall, MAX_VERTICES};

pub const HZ: u32 = 120;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Course {
    pub half_extent: P,
    pub radius: f64,
    pub speed: f64,
    pub limit: u32,
    pub spawn: P,
    pub exit: P,
    pub pickups: Vec<P>,
    pub hazards: Vec<P>,
    pub wall: Option<Wall>,
}

impl Course {
    pub fn validate(&self) -> Result<(), &'static str> {
        let P(w, h) = self.half_extent;
        if !(2.0..=128.).contains(&w) || !(2.0..=128.).contains(&h)
            || !(0.1..=0.75).contains(&self.radius) || !(0.1..=10.).contains(&self.speed)
            || !(HZ..=HZ*300).contains(&self.limit) || self.pickups.len() > 64 || self.hazards.len() > 64 {
            return Err("invalid world dimensions, movement or budget");
        }
        let inside = |p: P, r: f64| p.0.abs() <= w-r && p.1.abs() <= h-r;
        for &p in [self.spawn,self.exit].iter().chain(&self.pickups).chain(&self.hazards) {
            if !inside(p, self.radius) { return Err("entity outside level"); }
        }
        if self.hazards.iter().any(|&p| (p-self.spawn).len() < self.radius + 0.3) {
            return Err("hazard at spawn");
        }
        if let Some(wall) = &self.wall {
            if !(2..=MAX_VERTICES).contains(&wall.points.len())
                || wall.points.iter().any(|&p| !inside(p, 0.))
                || wall.points.windows(2).any(|s| (s[1]-s[0]).len() < 0.01)
                || wall.edges().any(|e| (self.spawn-e.closest(self.spawn)).len() < self.radius) {
                return Err("invalid wall or occupied spawn");
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Control {
    pub x: i8,
    pub z: i8,
    #[serde(default)]
    pub jump: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub ticks: u32,
    pub input: Control,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome { Playing, Won, Hit, Timeout }

#[derive(Debug, PartialEq, Serialize)]
pub struct State {
    pub tick: u32,
    pub position: P,
    pub height: f64,
    pub outcome: Outcome,
    pub collected: Vec<bool>,
    pub contacts: Vec<Event>,
    pub events: Vec<(u32, &'static str, usize)>,
}

pub struct Game {
    physics: PhysicsWorld,
    player: BodyId,
    course: Course,
    state: State,
    pair: Pair,
    last_jump: bool,
}

impl Game {
    pub fn new(course: &Course) -> Result<Self, &'static str> {
        course.validate()?;
        let P(w, h) = course.half_extent;
        let mut physics = PhysicsWorld::new();
        physics.spawn_static(Collider::aabb(Vec3::new(w as f32, 0.5, h as f32)), Vec3::new(0.,-0.5,0.));
        let p = course.spawn;
        let r = course.radius as f32;
        let player = physics.spawn_dynamic(Collider::sphere(r), Vec3::new(p.0 as f32,r,p.1 as f32), 1.);
        let body = physics.body_mut(player).unwrap();
        body.restitution = 0.;
        body.damping = 0.;
        let state = State {
            tick: 0, position: p, height: 0., outcome: Outcome::Playing,
            collected: vec![false; course.pickups.len()], contacts: vec![], events: vec![],
        };
        Ok(Self { physics, player, course: course.clone(), state, pair: Pair::default(), last_jump: false })
    }

    pub fn state(&self) -> &State { &self.state }
    pub fn course(&self) -> &Course { &self.course }

    pub fn step(&mut self, input: Control) {
        let s = &mut self.state;
        if s.outcome != Outcome::Playing { return; }
        let c = &self.course;
        let dir = P(input.x as f64, input.z as f64);
        let speed = dir * (c.speed / dir.len().max(1.));
        let body = self.physics.body_mut(self.player).unwrap();
        body.velocity.x = speed.0 as f32;
        body.velocity.z = speed.1 as f32;
        let grounded = s.height <= 1e-5;
        s.tick += 1;
        if input.jump && !self.last_jump && grounded {
            body.velocity.y = 4.5;
            s.events.push((s.tick, "jump", 0));
        }
        self.last_jump = input.jump;
        self.physics.step(1. / HZ as f32);
        let body = self.physics.body_mut(self.player).unwrap();
        s.height = (body.position.y as f64 - c.radius).max(0.);
        if !grounded && s.height <= 1e-5 { s.events.push((s.tick, "land", 0)); }
        let P(w, h) = c.half_extent - P(c.radius, c.radius);
        let clamp = |p: P| P(p.0.clamp(-w,w), p.1.clamp(-h,h));
        let target = clamp(P(body.position.x as f64, body.position.z as f64));
        let motion = match &c.wall {
            Some(wall) => wall.slide(s.position, target - s.position, c.radius),
            None => Motion { to: target, first: None, resting: None },
        };
        self.pair.observe(s.tick as usize, motion, &mut s.contacts);
        s.position = clamp(motion.to);
        body.position.x = s.position.0 as f32;
        body.position.z = s.position.1 as f32;
        if s.height < 0.38 {
            if let Some(i) = c.hazards.iter().position(|&p| (p-s.position).len() <= c.radius + 0.3) {
                s.events.push((s.tick, "hit", i));
                s.outcome = Outcome::Hit;
                return;
            }
        }
        for (i, &p) in c.pickups.iter().enumerate() {
            if !s.collected[i] && (p-s.position).len() <= c.radius + 0.35 {
                s.collected[i] = true;
                s.events.push((s.tick, "pickup", i));
            }
        }
        if s.collected.iter().all(|b| *b) && (c.exit-s.position).len() <= c.radius + 0.45 {
            s.outcome = Outcome::Won;
            s.events.push((s.tick, "exit", 0));
        } else if s.tick == c.limit {
            s.outcome = Outcome::Timeout;
            s.events.push((s.tick, "timeout", 0));
        }
    }

    pub fn validate_inputs(spans: &[Span]) -> Result<(), &'static str> {
        if spans.len() > 36_000 || spans.iter().any(|s| s.ticks == 0
            || s.input.x.unsigned_abs() > 1 || s.input.z.unsigned_abs() > 1)
            || spans.iter().map(|s| u64::from(s.ticks)).sum::<u64>() > 36_000 {
            return Err("invalid input sequence");
        }
        Ok(())
    }

    /// Reject a malformed batch before executing any of it.
    pub fn run(&mut self, spans: &[Span]) -> Result<(), &'static str> {
        Self::validate_inputs(spans)?;
        for span in spans {
            for _ in 0..span.ticks {
                self.step(span.input);
                if self.state.outcome != Outcome::Playing { return Ok(()); }
            }
        }
        Ok(())
    }
}
