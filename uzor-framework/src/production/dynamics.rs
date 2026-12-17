//! Camera and contact primitives for a Y-up scene. All times are source seconds.
//! Nothing here depends on a window, render cadence, or a particular score.
use super::geometry::V3;

/// Projected location in normalized image space, with reciprocal depth.
#[derive(Clone,Copy,Debug)]
pub struct Projection(pub f32,pub f32,pub f32);

/// Right-handed look-at camera. Focal length is in units of image height.
pub struct Camera {
    eye:V3,
    right:V3,
    up:V3,
    ahead:V3,
    focal:f32,
    aspect:f32,
}

impl Camera {
    /// Build a camera looking along the eye-to-target vector, with positive vertical focal length.
    pub fn look_at(eye:V3, target:V3, focal:f32, aspect:f32)->Option<Self>{
        let ahead=(target-eye).unit();
        let right=ahead.cross(V3(0.,1.,0.)).unit();
        if right==V3::default()||!focal.is_finite()||focal<=0.||!aspect.is_finite()||aspect<=0.{return None;}
        Some(Self{eye,right,up:right.cross(ahead),ahead,focal,aspect})
    }

    /// Project a world point. Points behind the near plane are clipped.
    #[inline]
    pub fn project(&self,point:V3)->Option<Projection>{
        let v=point-self.eye;
        let z=v.dot(self.ahead);
        if z<0.08||!z.is_finite(){return None;}
        let inv=1./z;
        Some(Projection(0.5+v.dot(self.right)*self.focal*inv/self.aspect,
            0.5-v.dot(self.up)*self.focal*inv,inv))
    }

    /// Eye position in world units.
    pub fn position(&self)->V3{self.eye}
}

/// A ballistic particle over a horizontal floor. Solve the impact within
/// each step so a low preview frame rate cannot change the bounce time.
#[derive(Clone,Copy,Debug)]
pub struct Ball {
    /// Centre of the particle in world units.
    pub position:V3,
    /// Linear velocity in world units per second.
    pub velocity:V3,
}

impl Ball {
    /// Advance by source seconds under downward gravity and a bounded coefficient of restitution.
    pub fn at(self,seconds:f32,gravity:f32,floor:f32,restitution:f32)->Self{
        let mut v=self.velocity;
        let mut p=self.position;
        let mut left=seconds.max(0.);
        let g=gravity.max(0.001);
        let bounce=restitution.clamp(0.,1.);
        p.1=p.1.max(floor);
        for _ in 0..32{
            let impact=(v.1+(v.1*v.1+2.*g*(p.1-floor)).sqrt())/g;
            let dt=left.min(impact);
            p=p+v*dt;
            p.1-=0.5*g*dt*dt;
            v.1-=g*dt;
            if left<impact{break;}
            left-=dt;
            p.1=floor;
            v=V3(v.0*0.79,-v.1*bounce,v.2*0.79);
            if v.1<0.018{v=V3::default();break;}
        }
        Self{position:p,velocity:v}
    }
}

/// A two-link rig whose elbow is biased towards the pole. Return the
/// reachable tool location so hands cannot detach at full extension.
pub fn two_link(root:V3,goal:V3,pole:V3,a:f32,b:f32)->Option<(V3,V3)>{
    let arm=goal-root;
    let direction=arm.unit();
    let side=direction.cross(pole-root).cross(direction).unit();
    if side==V3::default()||!(a>0.&&b>0.&&a.is_finite()&&b.is_finite()){return None;}
    let length=arm.dot(arm).sqrt().clamp((a-b).abs(),a+b);
    let along=(a*a-b*b+length*length)/(2.*length);
    let height=(a*a-along*along).max(0.).sqrt();
    Some((root+direction*along+side*height,root+direction*length))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn shot_is_independent_of_cadence_and_reach_is_bounded(){
        let start=Ball{position:V3(1.,1.,0.),velocity:V3(2.,0.,1.)};
        let step=|v:Ball,t|v.at(t,10.,0.,0.7);
        let end=step(start,0.9);
        let diff=step(step(start,0.32),0.58).position-end.position;
        assert!(diff.dot(diff)<1e-8 && end.position.1>=0.);
        let (elbow,tip)=two_link(V3::default(),V3(3.,0.,0.),V3(0.,1.,0.),1.,1.).unwrap();
        assert_eq!((elbow.0,tip.0),(1.,2.));
        let lens=Camera::look_at(V3(0.,0.,5.),V3::default(),1.,1.).unwrap();
        assert!(lens.project(V3(0.,0.,6.)).is_none());
        assert_eq!(lens.project(V3::default()).unwrap().0,0.5);
    }
}
