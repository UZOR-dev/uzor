//! Frame-local 120 Hz capture. Values are metres, seconds and velocity
//! changes at contact. No assumed body mass, camera samples or rendering time.
use glam::Vec3;
pub const FIELDS:usize=19;
#[derive(Clone,Copy,Default)]
pub struct Step{
    pub position:Vec3,
    pub before:Vec3,
    pub after:Vec3,
    pub contact:Vec3,
    pub flags:u32,
    pub input:u32,
    pub grounded:bool,
    pub sliding:f32,
    pub boost:f32,
    pub chain:u32,
    pub area:u32,
}
impl Step{
    pub fn fields(&self,dt:f32)->[f32;FIELDS]{
        let acceleration=(self.after-self.before)/dt;
        let [x,y,z]=self.position.to_array();
        let [vx,vy,vz]=self.after.to_array();
        let [ax,ay,az]=acceleration.to_array();
        [x,y,z,vx,vy,vz,ax,ay,az,self.contact.x,self.contact.y,self.contact.z,
            self.flags as f32,self.input as f32,u8::from(self.grounded)as f32,
            self.sliding,self.boost,self.chain as f32,self.area as f32]
    }
}
#[derive(Default)]
pub struct Capture{rows:Vec<[f32;FIELDS]>}
impl Capture{
    pub fn begin_frame(&mut self){self.rows.clear();}
    pub fn tick(&mut self,step:Step,dt:f32){
        if dt>0.&&dt.is_finite(){self.rows.push(step.fields(dt));}
    }
    pub fn rows(&self)->&[[f32;FIELDS]]{&self.rows}
}
