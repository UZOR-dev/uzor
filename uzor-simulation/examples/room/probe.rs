//! Pull all physics samples for the last submitted input frame.
use std::cell::RefCell;
use uzor_simulation::telemetry::{Capture,Step};
use glam::Vec3;
thread_local!{static TRACE:RefCell<Capture>=RefCell::new(Capture::default());}
pub fn begin(){TRACE.with(|v|v.borrow_mut().begin_frame());}
pub fn append(step:Step){TRACE.with(|v|v.borrow_mut().tick(step,1./120.));}

pub fn walk(m:&super::motor::Motion)->Vec3{Vec3::new(m.velocity.x,m.vy,m.velocity.y)}
pub fn drive(driver:&super::ring::Driver)->Vec3{
    // Track coordinates are lateral, vertical and longitudinal.
    Vec3::new(driver.side,driver.vy,driver.v)
}

#[no_mangle]
pub extern "C" fn sim_trace()->*const f32{TRACE.with(|v|v.borrow().rows().as_ptr().cast())}
#[no_mangle]
pub extern "C" fn sim_ticks()->usize{TRACE.with(|v|v.borrow().rows().len())}
