//! A reusable 3D take. Meter-scale, Y up. Root travel follows -Z.
//! Use the same bike geometry and 120 Hz physics as the Studio picture.
use crate::{
    courier::{AXLES, WHEEL_RADIUS},
    glb::Scene,
    model,
    race::{Bike,Run,END,DIST,GATES,HZ},
    Result,
};
use uzor_simulation::solid::{Solid,Vec3,Quat};

/// The track is a cross section extruded along the actual freehand profile.
/// Keep grade breaks, including the two automatic approaches at the stroke ends.
fn deck(run: &Run) -> Solid {
    let mut rail = Solid::default();
    let mut stations = vec![-9., DIST+9.];
    if let (Some(a),Some(b)) = (run.road.first(),run.road.last()) {
        stations.push(a.0-a.1/0.48);
        stations.extend(run.road.iter().map(|p|p.0));
        stations.push(b.0+b.1/0.48);
    }
    stations.sort_by(f64::total_cmp);
    stations.dedup();
    for span in stations.windows(2) {
        let p = |i: usize, x:f32, h:f32| Vec3::new(x, run.ground(span[i]) as f32 + h, -span[i] as f32);
        for (l,r,key) in [
            (-1.6,-1.56,"Tail"),(-1.56,-1.42,"Frame"),(-1.42,-1.38,"Lamp"),
            (-1.38,1.38,"Deck"),(1.38,1.42,"Lamp"),(1.42,1.56,"Frame"),(1.56,1.6,"Tail")
        ] {
            rail.face(&[p(0,l,0.),p(0,r,0.),p(1,r,0.),p(1,l,0.)],key);
        }
        for x in [-1.6,1.6] {
            for (top,bottom,key) in [(0.,-0.09,"Tail"),(-0.09,-0.27,"Frame"),(-0.27,-0.32,"Beam"),
                                     (-0.32,-0.68,"Deck")] {
                let mut side = [p(0,x,top),p(1,x,top),p(1,x,bottom),p(0,x,bottom)];
                if x>0. { side.reverse(); }
                rail.face(&side,key);
            }
        }
        rail.face(&[p(0,-1.6,-0.68),p(1,-1.6,-0.68),p(1,1.6,-0.68),p(0,1.6,-0.68)],"Frame");
    }
    rail
}

pub fn block() -> Solid {
    let mut mesh = Solid::default();
    mesh.panel(Vec3::Y*0.37,[2.32,0.64,0.74],0.,"Frame");
    mesh.panel(Vec3::Y*0.735,[2.35,0.66,0.05],0.,"Tail");
    for i in -4..=4 {
        let x = i as f32*0.245;
        for z in [-0.326,0.326] {
            mesh.rod(Vec3::new(x-0.085,0.1,z),Vec3::new(x+0.085,0.64,z),0.047,0.047,6,"Tail");
        }
    }
    mesh
}

pub fn cell() -> Solid {
    let mut mesh = Solid::default();
    let point = |angle:f32| Vec3::new(0.,angle.cos(),angle.sin())*0.32;
    let mut last = point(0.);
    for i in 1..=36 {
        let next = point(std::f32::consts::TAU*i as f32/36.);
        mesh.rod(last,next,0.018,0.018,6,"Charge");
        last = next;
    }
    let a = Vec3::new(0.,0.23,-0.085);
    let b = Vec3::new(0.,0.,0.085);
    mesh.rod(a,b,0.036,0.056,8,"Charge");
    mesh.rod(b,-b,0.056,0.056,8,"Charge");
    mesh.rod(-b,-a,0.056,0.036,8,"Charge");
    mesh
}

pub fn glb(run: &Run) -> Result<Vec<u8>> {
    let mut scene = Scene::default();
    for (name,color,glow) in [
        ("Deck",0x262540,0.),("Frame",0x403876,0.),("Beam",0x745dff,1.3),
        ("Tail",0xff3255,1.6),("Lamp",0xffcf9b,1.6),("Charge",0xe1ff32,3.8)
    ] {
        scene.material(name,color,0.36,0.28,glow);
    }
    let [frame,rear,front] = model::parts(&mut scene,true);
    let rider = scene.node("Courier",Vec3::ZERO,Quat::IDENTITY,None,frame);
    let mut clip = scene.clip("Run",HZ,END);
    let mut positions = Vec::new();
    let mut pitch = Vec::new();
    let mut spin = Vec::new();
    let mut bike = Bike::new(run);
    for tick in 0..=END {
        if tick>0 { bike.step(run); }
        positions.push(Vec3::new(0.,bike.y as f32,-bike.x as f32));
        pitch.push(Quat::from_rotation_x(bike.pitch as f32));
        // Rotation in the parent frame. Remove the parent's nose-up angle.
        spin.push(Quat::from_rotation_x(-bike.x as f32 / WHEEL_RADIUS - bike.pitch as f32));
    }
    clip.position(&mut scene,rider,&positions);
    clip.orientation(&mut scene,rider,&pitch);
    for ((name,mut wheel),z) in [("Rear",rear),("Front",front)].into_iter().zip(AXLES) {
        let center = Vec3::new(0.,WHEEL_RADIUS,z);
        for mesh in wheel.0.values_mut() {
            for v in &mut mesh.vertices { v.position -= center; }
        }
        let axle = scene.node(name,center,Quat::IDENTITY,Some(rider),wheel);
        clip.orientation(&mut scene,axle,&spin);
    }
    scene.add("Viaduct",Vec3::ZERO,deck(run));
    for (i,distance) in GATES.into_iter().enumerate() {
        let p = Vec3::NEG_Z * distance as f32;
        scene.add(&format!("Barrier{i}"),p,block());
        let target = scene.node(&format!("Cell{i}"),p+Vec3::Y*2.51,Quat::IDENTITY,None,cell());
        if let Some(&(tick,_,_)) = bike.events.iter().find(|&&(_,event,id)|event=="pickup" && id==i) {
            clip.hide_at(&mut scene,target,tick);
        }
    }
    scene.finish_clip(clip);
    scene.encode(&[])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn animated_asset_follows_the_edited_take_on_the_physics_clock() {
        let mut run = Run::demo();
        run.jumps.remove(0);
        run.draw(vec![
            uzor_simulation::contact::P(15.,0.),uzor_simulation::contact::P(20.,1.61),
            uzor_simulation::contact::P(24.,1.75),uzor_simulation::contact::P(29.,0.)
        ]).unwrap();
        let data = glb(&run).unwrap();
        let json_len = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
        let doc: Value = serde_json::from_slice(&data[20..20+json_len]).unwrap();
        let blob = &data[28+json_len..];
        let motion = &doc["animations"][0];
        let value = |node:&str,path:&str,tick:u32| -> Vec<f32> {
            let channel = motion["channels"].as_array().unwrap().iter().find(|c|{
                let index = c["target"]["node"].as_u64().unwrap() as usize;
                doc["nodes"][index]["name"]==node && c["target"]["path"]==path
            }).unwrap();
            let sampler = &motion["samplers"][channel["sampler"].as_u64().unwrap() as usize];
            let keys = &doc["accessors"][sampler["output"].as_u64().unwrap() as usize];
            let time = &doc["accessors"][sampler["input"].as_u64().unwrap() as usize];
            assert_eq!(time["type"],"SCALAR");
            assert_eq!(time["count"],END+1);
            assert_eq!(keys["count"],END+1);
            let view = &doc["bufferViews"][keys["bufferView"].as_u64().unwrap() as usize];
            let n = if path=="rotation" {4} else {3};
            let start = view["byteOffset"].as_u64().unwrap() as usize + tick as usize*n*4;
            blob[start..start+n*4].chunks_exact(4).map(|p|f32::from_le_bytes(p.try_into().unwrap())).collect()
        };
        let sample = run.replay(225);
        assert!(sample.y>1.);
        assert_eq!(value("Courier","translation",225),vec![0.,sample.y as f32,-sample.x as f32]);
        assert_ne!(value("Front","rotation",225),value("Front","rotation",224));
        assert_eq!(value("Front","rotation",225),value("Rear","rotation",225));
        let tick = sample.events.iter().find(|e|e.1=="pickup").unwrap().0;
        assert_eq!(value("Cell0","scale",tick-1),vec![1.;3]);
        assert_eq!(value("Cell0","scale",tick),vec![0.;3]);
    }
}
