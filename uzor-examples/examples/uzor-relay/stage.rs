//! Neutral scene for both realtime clients. Geometry has the same origin
//! in WebGL and Interchange. Moving parts have local pivots at their axes.
use crate::{animation, courier, glb::Scene, model, Result};
use uzor_simulation::solid::{Solid, Vec3};
use std::f32::consts::TAU;

fn road() -> Solid {
    let mut m=Solid::default();
    let mut slab=|x:f32,y:f32,d:f32,w:f32,l:f32,h:f32,key:&str|m.panel(Vec3::new(x,y,-d),[w,l,h],0.,key);
    slab(0.,-0.42,210.,8.26,510.,0.84,"Asphalt");
    for i in -5..64 {
        let t=i as f32*8.;
        for side in [-1.,1.] {
            slab(side*1.2,0.008,t,0.066,4.2,0.01,"Ivory");
            slab(side*3.77,0.012,t,0.14,7.99,0.02,"Stripe");
            slab(side*4.02,0.17,t,0.21,7.99,0.34,"Graphite");
            slab(side*4.02,0.36,t,0.21,7.99,0.06,"Tail");
            slab(side*4.02,0.56,t,0.092,0.105,0.46,"Ivory");
            slab(side*4.12,-0.46,t,0.09,7.96,0.11,"Blue");
        }
    }
    for k in 0..=7 {
        let d=k as f32*66.+12.;
        for side in [-1.,1.] {
            slab(side*4.55,0.,d,0.66,1.08,24.,"Frame");
            slab(side*4.55,8.,d+0.55,0.27,0.09,7.6,"Blue");
            slab(side*4.55,12.16,d,0.29,0.6,0.32,"Tail");
        }
        slab(0.,10.4,d,9.3,0.75,0.5,"Frame");
        slab(0.,10.12,d+0.13,8.52,0.52,0.073,"Lamp");
        slab(0.,-1.6,d,10.,2.,1.5,"Frame");
    }
    for x in 0..16 {
        for z in 0..3 {
            if (x+z)%2==0 {
                slab((x as f32-7.5)*0.46,0.021,426.+z as f32*0.46,0.46,0.46,0.02,"Lamp");
            }
        }
    }
    for k in 0..7 {
        let d=k as f32*66.+12.;
        for side in [-4.55,4.55] {
            for j in -5..=5 {
                if j==0 {continue;}
                let edge=Vec3::new(side,0.,-d-j as f32*5.7);
                m.rod(Vec3::new(side,10.4,-d),edge,0.045,0.048,5,"Frame");
            }
        }
    }
    m
}

fn city() -> Solid {
    let mut m=Solid::default();
    let mut seed=417_u32;
    let mut rand=|| {
        seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed>>8) as f32 / 16777216.
    };
    m.panel(Vec3::new(0.,-14.,-200.),[560.,920.,1.],0.,"Water");
    for side in [-1.,1.] {
        for row in 0..3 {
            for k in 0..44 {
                let x=side*([22.,44.,81.][row]+rand()*14.);
                let y=4.+rand()*[24.,36.,52.][row];
                let z=60.-k as f32*14.5+rand()*3.;
                let w=4.+rand()*6.;
                let hue=["Frame","Night","Plum"][row];
                m.panel(Vec3::new(x,y*0.5-14.,z),[w,10.,y],0.,hue);
                m.panel(Vec3::new(x,y-13.,z),[w*0.62,6.,2.],0.,hue);
                let neon=if rand()<0.5{"Violet"}else{"Blush"};
                m.panel(Vec3::new(x-side*w*0.5,y*0.5-12.,z-4.5),[0.18,0.22,y*0.83],0.,neon);
                for i in 1..=(y/2.) as u32 {
                    let h=y-14.6-i as f32*1.5;
                    if rand()<0.46 {
                        m.panel(Vec3::new(x-side*w*0.5,h,z-1.1),[0.06,5.4,0.19],0.,neon);
                    }
                    if rand()<0.38 {
                        m.panel(Vec3::new(x,h,z+5.01),[w*0.66,0.06,0.18],0.,neon);
                    }
                }
            }
        }
    }
    m
}

fn sky(scene:&mut Scene) -> Solid {
    let mut mesh=Solid::default();
    let band=|y| (0..32).map(|k|{
        let t=TAU*k as f32/32.;
        Vec3::new(t.cos()*380.,y,t.sin()*380.)
    }).collect::<Vec<_>>();
    let mut prev=band(-370.);
    for i in 0..=48 {
        let t=i as f32/48.;
        let rgb=[(251.-229.*t.sqrt()) as u8,(110.-87.*t.sqrt()) as u8,(104.+89.*(t*3.14).sin()-36.*t) as u8];
        let key=format!("Sky{i}");
        scene.material(&key,u32::from_be_bytes([0,rgb[0],rgb[1],rgb[2]]),1.,0.,0.94);
        let edge=band(if i==48 {650.} else {t*215.});
        mesh.skin(&prev,&edge,&key);
        prev=edge;
    }
    mesh.rod(Vec3::new(-48.,31.,-306.),Vec3::new(-48.,31.,-305.),39.,39.,72,"Lamp");
    mesh
}

pub fn build()->Result<Vec<u8>> {
    let mut scene=Scene::default();
    for (name,color,glow) in [
        ("Deck",0x29233e,0.),("Frame",0x29234a,0.02),("Beam",0x725bfa,1.3),
        ("Tail",0xff3049,2.1),("Lamp",0xffdf8d,2.7),("ChargeLight",0xdeff26,3.8),
        ("Blue",0x53e8ff,1.52),("Ivory",0xf4e7fd,0.43),("Asphalt",0x232035,0.02),
        ("Stripe",0xf78e51,0.8),("Graphite",0x141327,0.02),("Violet",0x947bff,0.86),
        ("Blush",0xff517e,0.93),("Plum",0x5b3261,0.11),("Night",0x382850,0.04),
        ("Water",0x2d1f58,0.1)
    ] {scene.material(name,color,0.48,0.17,glow);}
    let [body,rear,front]=model::parts(&mut scene,true);
    scene.add("Courier",Vec3::ZERO,body);
    for ((name,mut wheel),z) in [("Rear",rear),("Front",front)].into_iter().zip(courier::AXLES) {
        for mesh in wheel.0.values_mut() {
            for v in &mut mesh.vertices { v.position-=Vec3::new(0.,courier::WHEEL_RADIUS,z); }
        }
        scene.add(name,Vec3::ZERO,wheel);
    }
    scene.add("Barrier",Vec3::ZERO,animation::block());
    let mut cell=animation::cell();
    let mut charge=cell.0.remove("Charge").unwrap();
    for v in &mut charge.vertices {v.position*=1.36;}
    cell.0.insert("ChargeLight".into(),charge);
    scene.add("Charge",Vec3::ZERO,cell);
    scene.add("Expressway",Vec3::ZERO,road());
    scene.add("Skyline",Vec3::ZERO,city());
    let dome=sky(&mut scene);
    scene.add("Sky",Vec3::ZERO,dome);
    scene.encode(&[])
}
