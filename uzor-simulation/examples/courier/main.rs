//! The same fixed-step game ships as WebAssembly and a DLL for Unreal.
//! Positions in metres, time in seconds. A command is an edge at the next tick.
#[cfg(windows)]
mod link;
#[cfg(target_arch="wasm32")]
#[path="../common/software.rs"]
mod software;

use std::cell::RefCell;

const HZ: u32 = 120;
const DT: f32 = 1. / HZ as f32;
const LANE: f32 = 2.4;
const GOAL: f32 = 426.;
const SPEED: f32 = 16.;
const LANES: [i32;12] = [0,-1,0,1,1,-1,0,1,0,-1,1,0];
const JUMPS: [bool;12] = [true,false,true,false,true,false,true,false,true,false,false,true];

fn gate(i: usize) -> [f32;4] {
    let x = LANES[i] as f32 * LANE;
    [x, 32. + i as f32 * 33., if JUMPS[i] {2.47} else {1.02},
        if JUMPS[i] {x} else if x == 0. {-LANE} else {0.}]
}

#[derive(Default,Clone)]
struct State {
    tick: u32,
    phase: u8,
    camera: u8,
    lane: i32,
    x: f32,
    dx: f32,
    travel: f32,
    altitude: f32,
    vy: f32,
    lean: f32,
    pitch: f32,
    speed: f32,
    hits: u8,
    cells: u16,
    hit_tick: Option<u32>,
    flash_tick: Option<u32>,
}

impl State {
    fn control(&mut self, cmd: u8) {
        match cmd {
            2 if self.altitude <= 0. && self.vy <= 0. => self.vy = 9.,
            3 => self.lane = (self.lane-1).max(-1),
            4 => self.lane = (self.lane+1).min(1),
            _ => {}
        }
    }

    fn demo_input(&self) -> u8 {
        for i in 0..LANES.len() {
            let distance = gate(i)[1] - self.travel;
            if distance < -1. { continue; }
            if self.lane < LANES[i] { return 4; }
            if self.lane > LANES[i] { return 3; }
            if JUMPS[i] && distance > 0. && distance <= self.speed*0.41 && self.altitude<=0. {return 2;}
            break;
        }
        0
    }

    fn step(&mut self) {
        self.tick += 1;
        let old = self.travel;
        self.speed = (self.speed+DT*9.).min(SPEED);
        self.travel += self.speed*DT;
        let target = self.lane as f32 * LANE;
        self.dx += ((target-self.x)*116. - self.dx*19.)*DT;
        self.x += self.dx*DT;
        self.lean += (self.dx*0.048-self.lean)*0.13;
        self.vy -= 22.*DT;
        self.altitude = (self.altitude+self.vy*DT).max(0.);
        if self.altitude <= 0. { self.vy=0.; }
        self.pitch += ((self.vy*0.033).clamp(-0.2,0.31)-self.pitch)*0.19;
        for i in 0..LANES.len() {
            let [x,d,y,block] = gate(i);
            if old < d-0.98 && self.travel >= d-0.98 && self.altitude < 0.75
                && (self.x-block).abs()<1.38 {
                self.hits+=1;
                self.hit_tick=Some(self.tick);
                self.speed=7.;
                if self.hits==3 {self.phase=4;}
            }
            if old < d && self.travel >= d && (self.x-x).abs() < 0.94 && (self.altitude+0.9-y).abs()<0.86 {
                self.cells |= 1<<i;
                self.flash_tick=Some(self.tick);
            }
        }
        if self.travel>=GOAL {
            self.phase = if self.cells.count_ones()>=8 && self.hits<3 {3} else {4};
        }
    }

    fn snapshot(&self, out: &mut [f32;72], mode:u8) {
        let pulse = |at:Option<u32>| at.map_or(0.,|tick|(1.-(self.tick-tick) as f32/48.).max(0.));
        let (x,d,y)=(self.x,self.travel,self.altitude);
        let hit=pulse(self.hit_tick);
        let shake=(self.tick as f32*1.7).sin()*hit*0.065;
        let camera=match self.camera {
            // Keep both cameras inside the bridge cables and below the crossbeams.
            1 => [3.62,d-3.81,1.45+y*0.65, x*0.95,d+0.51,0.91+y*0.62,66.],
            2 => [x*0.22,d-2.85,9.45, x*0.29,d+3.45,0.,65.],
            3 => [x,d+0.36,1.42+y, x+self.dx*0.26,d+13.8,1.16+y,84.],
            _ => [x*0.87+0.46+shake,d-5.3,2.4+y*0.6, x*0.74,d+3.9,0.78+y*0.53,68.+hit*5.],
        };
        out[..16].copy_from_slice(&[self.tick as f32,self.phase as f32,self.camera as f32,x,d,y,self.lean,self.pitch,
            self.dx*0.024,self.speed,self.cells.count_ones() as f32,self.hits as f32,self.cells as f32,hit,
            pulse(self.flash_tick),mode as f32]);
        out[16..23].copy_from_slice(&camera);
        out[23]=GOAL;
        for i in 0..LANES.len(){out[24+i*4..28+i*4].copy_from_slice(&gate(i));}
    }
}

#[derive(Default)]
struct Game {
    state:State,
    fraction:f64,
    inputs:Vec<(u32,u8)>,
    pending:Vec<u8>,
    end:u32,
    mode:u8,
    cursor:usize,
}

impl Game {
    fn start(&mut self, mode:u8) {
        self.state=State{phase:1,camera:self.state.camera,..State::default()};
        if mode!=2 {self.inputs.clear();self.end=0;}
        self.fraction=0.;
        self.pending.clear();
        self.mode=mode;
        self.cursor=0;
    }

    fn command(&mut self, cmd:u8) {
        match cmd {
            1 => match self.state.phase {
                1 => self.state.phase=2,
                2 => self.state.phase=1,
                _ => self.start(0),
            },
            2..=4 if self.mode==0 && self.state.phase<=1 => {
                if self.state.phase==0 {self.start(0);}
                if self.pending.len()<8 {self.pending.push(cmd);}
            }
            5 => {
                self.state=State{camera:self.state.camera,..State::default()};
                self.pending.clear();
                self.mode=0;
                self.fraction=0.;
            }
            6 => self.state.camera=(self.state.camera+1)%4,
            7 => self.start(1),
            8 if self.end>0 => self.start(2),
            10..=13 => self.state.camera=cmd-10,
            _ => {}
        }
    }

    fn advance(&mut self, seconds:f32) {
        if self.state.phase!=1 {return;}
        self.fraction+=seconds.clamp(0.,0.25) as f64 * HZ as f64;
        while self.fraction>=1. && self.state.phase==1 {
            self.fraction-=1.;
            let tick=self.state.tick+1;
            if self.mode==2 {
                while self.cursor < self.inputs.len() && self.inputs[self.cursor].0==tick {
                    self.state.control(self.inputs[self.cursor].1);
                    self.cursor+=1;
                }
            } else {
                if self.mode==1 {
                    let event=self.state.demo_input();
                    if event!=0 {self.pending.push(event);}
                }
                for cmd in self.pending.drain(..) {
                    self.inputs.push((tick,cmd));
                    self.state.control(cmd);
                }
                self.end=tick;
            }
            self.state.step();
            if self.mode==2 && tick>=self.end && self.state.phase==1 {self.state.phase=2;}
        }
    }
}

thread_local! {
    static RUN:RefCell<(Game,[f32;72])> = RefCell::new((Game::default(),[0.;72]));
}

/// Returned storage lives until the next call on this thread. Native and WASM
/// hosts read the same 72 floats. Only the game thread owns the simulation.
#[no_mangle]
pub extern "C" fn courier_step(dt:f32, cmd:u32)->*const f32 {
    RUN.with(|cell| {
        let mut run=cell.borrow_mut();
        let (game,snapshot)=&mut *run;
        #[cfg(windows)]
        link::process(|op|game.command(op));
        if cmd<=13 {game.command(cmd as u8);}
        game.advance(dt);
        game.state.snapshot(snapshot,game.mode);
        snapshot.as_ptr()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn four_cameras_do_not_change_the_recorded_race() {
        let mut game=Game::default();
        game.command(7);
        while game.state.phase==1 { game.advance(1./30.); }
        assert_eq!((game.state.phase,game.state.cells.count_ones(),game.state.hits),(3,12,0));
        let a=game.state.clone();
        game.command(8);
        while game.state.phase==1 {game.command(6);game.advance(1./60.);}
        assert_eq!((a.tick,a.travel,a.cells,a.hits),(game.state.tick,game.state.travel,game.state.cells,game.state.hits));
    }
    #[test]
    fn manual_controls_move_the_bike_and_pause_freezes_it() {
        let mut game=Game::default();
        game.command(3); game.command(2); game.advance(0.25);
        assert!(game.state.x < -1. && game.state.altitude>1.);
        game.command(1);
        let frozen=game.state.tick;
        game.advance(0.25);
        assert_eq!(game.state.tick,frozen);
        game.command(5);game.command(1);
        while game.state.phase==1 {game.advance(0.1);}
        assert_eq!((game.state.phase,game.state.hits),(4,3));
    }
}
