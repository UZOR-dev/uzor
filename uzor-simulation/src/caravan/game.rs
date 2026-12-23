use super::*;
use glam::Vec2;
use world::{bank,TRAIL};

#[derive(Default,Debug)]
pub struct Ride {
    pub position:Vec2,
    pub heading:f32,
    pub speed:f32,
    pub elapsed:f32,
    pub stride:f32,
    pub contacts:u32,
    pub found:u32,
    remainder:f32,
    touching:bool,
}
impl Ride {
    /// Nudge the camera boom around columns and trunks. Keep the rider and
    /// collision body on the original route. The previous offset breaks ties
    /// between the two sides of an obstacle without changing player heading.
    pub fn camera_offset(&self,world:&Landscape,boom:Vec2,previous:f32,margin:f32)->f32{
        let length=boom.length();
        if length<0.01{return 0.}
        let ray=boom/length;
        let mut best=(0.,f32::INFINITY);
        for i in -54..=54 {
            let angle=i as f32*0.024;
            let mut score=angle*angle+0.9*(angle-previous).powi(2);
            if score>=best.1{continue}
            let dir=Vec2::from_angle(-angle).rotate(ray);
            for &[x,z,r] in &world.obstacles{
                let delta=Vec2::new(x,z)-self.position;
                let d=delta.dot(dir).clamp(0.,length);
                let width=r+0.12+margin*(1.-d/length);
                let dist_sq=(delta-dir*d).length_squared();
                if dist_sq<width*width{score+=18.*(width-dist_sq.sqrt()).powi(2)}
            }
            if score<best.1{best=(angle,score)}
        }
        best.0
    }

    pub fn origin(&self)->V {
        v(self.position.x,ground(self.position),self.position.y)
    }
    pub fn pose(&self)->Skeleton{
        Skeleton::sample(self.elapsed,self.stride,(self.speed.abs()/1.75).min(1.))
    }
    pub fn advance(&mut self,world:&Landscape,mask:u32,dt:f32){
        let axis=|a,b|i32::from(mask&a!=0) as f32-i32::from(mask&b!=0) as f32;
        let turn=axis(4,8);
        let speed=axis(1,2)*if mask&16!=0{3.65}else{1.86};
        const STEP:f32=1./120.;
        self.remainder+=dt.clamp(0.,0.15);
        while self.remainder>=STEP{
            self.remainder-=STEP;
            self.elapsed=(self.elapsed+STEP)%120.;
            self.speed+=(speed-self.speed).clamp(-STEP*4.8,STEP*4.8);
            self.heading=(self.heading+turn*STEP*1.52).rem_euclid(TAU);
            let dir=Vec2::from_angle(-self.heading);
            let p=self.position+dir*self.speed*STEP;
            // After a stop the first acceleration step is sub-millimetre.
            // Keep the contact until there is room to actually move away.
            let blocked=|q:Vec2|q.x.abs()>18.||q.y< -19.75||q.y>13.||bank(q)<1.02||
                world.obstacles.iter().any(|&[x,z,r]|(q-Vec2::new(x,z)).length()<r+0.52);
            let block=blocked(p)||(self.touching&&speed!=0.&&blocked(p+dir*speed.signum()*0.04));
            if block{
                if !self.touching{self.contacts+=1}
                self.speed=0.;
            }else{
                self.stride=(self.stride+self.speed*STEP*TAU/(515./WIDTH)).rem_euclid(TAU);
                self.position=p;
            }
            self.touching=block;
            for (i,p) in TRAIL.iter().enumerate(){
                if self.position.distance(Vec2::from_array(*p))<1.38{self.found|=1<<i}
            }
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn rig_is_periodic_and_planted(){
        let model=Caravan::new();
        let initial=&model.bind;
        let end=Skeleton::sample(6.,0.,0.);
        let mut mesh=Mesh::default();
        for (a,b) in initial.joints.iter().zip(&end.joints){
            assert_eq!(a.pos,b.pos);assert_eq!(a.rot,b.rot);
            assert!(a.rot.angle_between(Quat::IDENTITY)<0.002,"{}",a.name);
            assert!(a.pos.distance(point(a.pivot))<0.0001,"{}",a.name);
        }
        let mut lamp=0_f32;
        for i in 0..=72 {
            let frame=Skeleton::sample(i as f32/12.,0.,0.);
            for j in frame.feet{assert!(frame.joints[j].pos.distance(initial.joints[j].pos)<1e-5)}
            for [_,knee] in frame.legs{
                assert!(frame.joints[knee].pos.distance(initial.joints[knee].pos)<1e-5)
            }
            let length:f32=frame.reins.windows(2).map(|p|frame.joints[p[0]].pos.distance(frame.joints[p[1]].pos)).sum();
            assert!((length-674./WIDTH).abs()<0.004);
            lamp=lamp.max(frame.joints[frame.lamp].rot.angle_between(Quat::IDENTITY));
            if i%12==0{
                model.skin(&frame,&mut mesh);
                assert!(mesh.vertices.iter().all(|v|v.position.is_finite()&&v.normal.is_finite()))
            }
        }
        assert!(lamp>0.065);
        for i in 0..=32{
            let frame=Skeleton::sample(i as f32/24.,i as f32*TAU/32.,1.);
            assert!(frame.joints.iter().all(|j|j.pos.is_finite()&&j.rot.is_normalized()));
            assert!(frame.feet.iter().any(|&j|frame.joints[j].pos.y<0.144));
        }
    }
    #[test]
    fn chase_camera_clears_the_first_arch_after_turning_left(){
        let world=Landscape::new();
        let ride=Ride{position:Vec2::new(9.57,-1.58),heading:0.697,..Ride::default()};
        let boom=Vec2::from_angle(-ride.heading-0.23)*-6.26;
        let blocked=|v:Vec2|world.obstacles.iter().any(|&[x,z,r]|{
            let d=Vec2::new(x,z)-ride.position;
            (d-v*(d.dot(v)/v.length_squared()).clamp(0.,1.)).length()<r
        });
        assert!(blocked(boom));
        let offset=ride.camera_offset(&world,boom,0.,0.62);
        assert!(!blocked(Vec2::from_angle(-offset).rotate(boom)));
        assert_eq!(Ride::default().camera_offset(&world,Vec2::Y*6.26,0.,1.24),0.);
    }
    #[test]
    fn collecting_and_shore_collision(){
        let world=Landscape::new();
        let mut visit=Ride::default();
        for marker in TRAIL {
            visit.position=Vec2::from_array(marker);
            visit.advance(&world,0,0.02);
        }
        assert_eq!((visit.found,visit.contacts),(63,0));
        let mut r=Ride::default();
        for _ in 0..40{r.advance(&world,1,0.1)}
        assert_eq!(r.found,1);
        let mut r=Ride{heading:PI/2.,..Ride::default()};
        for _ in 0..40{r.advance(&world,17,0.1)}
        assert_eq!(r.contacts,1);assert!(bank(r.position)>=1.02);assert_eq!(r.speed,0.);
    }
}
