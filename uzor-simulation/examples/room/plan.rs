//! The map, visible cabinets and stereo mix share level geometry in metres.
use super::{door, motor::ROUTES, SOLIDS};
use glam::Vec3;
use std::cell::RefCell;

pub const MONITOR:Vec3=Vec3::new(3.094,1.438,-3.158);
pub fn speakers(level:usize)->impl Iterator<Item=Vec3>{
    let end=ROUTES[level].end();
    (0..).map(|i|Vec3::new(if i%2==0{3.445}else{-3.445},2.68,-3.36-i as f32*11.25))
        .take_while(move |p| -p.z<end-0.8)
}

// All groups of speakers reproduce one in-phase stem. Average the direction
// by squared pressure and use the loudest source for the attenuation envelope.
fn stereo(ear:Vec3,yaw:f32,emitters:impl Iterator<Item=Vec3>,radius:f32)->[f32;4]{
    let right=Vec3::new(yaw.cos(),0.,yaw.sin());
    let (mut gain,mut pan,mut weight,mut distance)=(0.,0.,0.,0.);
    for pos in emitters{
        let d=pos-ear;
        let level=1./(1.+d.length_squared()/(radius*radius));
        if level>gain{gain=level;distance=d.length();}
        let power=level*level;
        weight+=power;
        pan+=power*right.dot(d.normalize_or_zero());
    }
    [gain,0.87*(pan/weight.max(1e-8)).clamp(-1.,1.),distance,weight]
}

thread_local!{
    static PLAN:RefCell<Vec<f32>>=const{RefCell::new(Vec::new())};
    static MIX:RefCell<[f32;4]>=const{RefCell::new([0.;4])};
}

// Primary listener is the player. A chase boom or an inspection orbit must
// never change a track's balance. The keyboard close-up has a fixed listener.
#[no_mangle]
pub extern "C" fn room_sound(lean:u32)->*const f32{
    super::ROOM.with(|slot|MIX.with(|out|{
        let r=slot.borrow();
        let ear=Vec3::new(r.x,1.61+r.motion.height-r.motion.crouch*0.87,r.z);
        let mut mix=out.borrow_mut();
        *mix=if r.hall{stereo(ear,r.yaw,speakers(r.level),3.7)}
            else if lean!=0{stereo(Vec3::new(1.86,1.77,-2.36),0.,[MONITOR].into_iter(),3.4)}
            else{stereo(ear,r.yaw,[MONITOR].into_iter(),3.4)};
        mix.as_ptr()
    }))
}

// Packed plan: count followed by kind and two XZ points per element.
// 0 solid, 1 exit, 2 entry, 3 floor, 4 vault, 5 pit, 6 low bar, 7 speaker.
#[no_mangle]
pub extern "C" fn room_plan(level:u32,passage:u32)->*const f32{
    PLAN.with(|slot|{
        let mut v=slot.borrow_mut();
        v.clear();v.push(0.);
        let level=level as usize;
        let mut add=|kind:f32,x:f32,z:f32,b:f32,d:f32|v.extend([kind,x,z,b,d]);
        if passage!=0{
            if let Some(course)=ROUTES.get(level){
                for (i,pad) in course.pads.iter().enumerate(){
                    let (l,r)=(pad.x-pad.half,pad.x+pad.half);
                    add(3.,l,-pad.a,r,-pad.b);
                    if let Some(next)=course.pads.get(i+1){
                        add(if course.gaps.contains(&i){5.}else{4.},l,-pad.b,r,-next.a);
                    }
                }
                for &bar in course.bars{add(6.,-3.55,-bar+0.435,3.55,-bar-0.435);}
                for p in speakers(level){add(7.,p.x,p.z,p.x,p.z);}
            }
        }else if level<=ROUTES.len(){
            for [x,z,b,d] in SOLIDS{add(0.,x,z,b,d);}
            for back in [false,true]{
                if let Some(side)=door(level,back){
                    let [x,_,z]=side.center();
                    add(if back{2.}else{1.},x,z,x,z);
                }
            }
            add(7.,MONITOR.x,MONITOR.z,MONITOR.x,MONITOR.z);
        }
        v[0]=((v.len()-1)/5) as f32;
        v.as_ptr()
    })
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn opening_direction_and_distance_follow_the_same_source(){
        let room=|p,yaw|stereo(p,yaw,[MONITOR].into_iter(),3.4);
        let near=room(Vec3::new(2.,1.61,-2.),0.);
        let far=room(Vec3::new(-3.,1.61,2.),0.);
        let back=room(Vec3::new(2.,1.61,-2.),std::f32::consts::PI);
        assert!(near[0]>far[0]*3.&&near[1]>0.5);
        assert!((near[1]+back[1]).abs()<0.001);
        assert!(room(MONITOR,0.).iter().all(|v|v.is_finite()));
        for i in 0..6{
            let field=|z|stereo(Vec3::new(0.,1.61,z),0.,speakers(i),3.7);
            assert!(field(-3.36)[1]>0.&&field(-14.61)[1]<0.);
            assert!(field(-3.36)[0]>field(-9.)[0]);
        }
    }

    #[test]
    fn map_contains_only_actual_doors_and_course_obstacles(){
        for n in 0..7{
            room_plan(n,0);
            let count=|kind:f32|PLAN.with(|p|p.borrow()[1..].chunks_exact(5).filter(|r|r[0]==kind).count());
            assert_eq!(count(1.),usize::from(n<6));
            assert_eq!(count(2.),usize::from(n>0));
            room_plan(n,1);
            if let Some(route)=ROUTES.get(n as usize){
                assert_eq!(count(5.),route.gaps.len());
                assert_eq!(count(6.),route.bars.len());
                assert_eq!(count(7.),speakers(n as usize).count());
            }else{assert_eq!(count(3.),0);}
        }
    }
}
