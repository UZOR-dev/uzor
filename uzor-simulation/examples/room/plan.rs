//! The map, visible cabinets and stereo mix share level geometry in metres.
use super::{door, arena::Layout, SOLIDS};
use glam::Vec3;
use std::cell::RefCell;

pub const MONITOR:Vec3=Vec3::new(3.094,1.438,-3.158);
pub fn speakers(level:usize)->impl Iterator<Item=Vec3>{
    let (w,end)=Layout::bounds(level);
    (0..).map(move |i|Vec3::new(if i%2==0{w-0.18}else{0.18-w},7.36,-3.36-i as f32*11.25))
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
        *mix=if r.hall{stereo(ear,r.yaw,speakers(r.level),10.)}
            else if lean!=0{stereo(Vec3::new(1.86,1.77,-2.36),0.,[MONITOR].into_iter(),3.4)}
            else{stereo(ear,r.yaw,[MONITOR].into_iter(),3.4)};
        mix.as_ptr()
    }))
}

// Packed plan: count followed by kind and two XZ points per element.
// 0 solid, 1 exit, 2 entry, 3 floor, 4 deck, 5 bank, 6 ramp, 7 speaker, 8 socket.
#[no_mangle]
pub extern "C" fn room_plan(level:u32,passage:u32)->*const f32{
    PLAN.with(|slot|{
        let mut v=slot.borrow_mut();
        v.clear();v.push(0.);
        let level=level as usize;
        let mut add=|kind:f32,x:f32,z:f32,b:f32,d:f32|v.extend([kind,x,z,b,d]);
        if passage!=0{
            if level<6{
                let map=Layout::new(level);
                add(3.,-map.w,3.,map.w,-map.end);
                for slab in map.decks.iter(){
                    let k=if slab.bank(){5.}else if slab.slope.y!=0.{6.}else{4.};
                    add(k,slab.x-slab.w,slab.z+slab.d,slab.x+slab.w,slab.z-slab.d);
                }
                for side in [-map.w,map.w]{
                    for (z,_) in map.panels(){add(8.,side,z+2.45,side,z-2.45);}
                }
                for p in speakers(level){add(7.,p.x,p.z,p.x,p.z);}
            }
        }else if level<=6{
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
            let source=speakers(i).next().unwrap();
            let field=|z|stereo(Vec3::new(source.x-2.,1.61,z),0.,speakers(i),10.);
            assert!(field(source.z)[1]>0.&&field(source.z)[0]>field(-9.)[0]);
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
            if n<6{
                assert_eq!(count(5.),2);
                assert_eq!(count(6.),9); // Five approaches plus four upper ramps.
                assert_eq!(count(8.),4);
                assert_eq!(count(4.)+count(5.)+count(6.),Layout::new(n as usize).decks.len());
                assert_eq!(count(7.),speakers(n as usize).count());
            }else{assert_eq!(count(3.),0);}
        }
    }
}
