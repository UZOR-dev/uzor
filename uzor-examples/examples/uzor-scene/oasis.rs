//! Headless export. The game and the editable Godot scene share the same
//! procedural model, skin, palette, weave, obstacle layout and walk cycle.
use super::{glb::Scene,Result,err};
use base64::{engine::general_purpose::STANDARD,Engine};
use std::{fs,path::Path,f32::consts::TAU};
use serde_json::json;
use uzor_simulation::{caravan::{self,PAINT,TRAIL,Mat,Caravan,Skeleton,Landscape},
    solid::{Solid,Quat,Vec3}};

fn scene()->Scene{
    let mut scene=Scene::default();
    for &m in PAINT{
        scene.material(m.name(),m.rgb(0),0.83-m.metal()*0.8,m.metal(),m.glow())
    }
    scene
}
fn names(materials:&[Mat])->Vec<&'static str>{
    materials.iter().map(|m|m.name()).collect()
}
fn local(rig:&Skeleton,i:usize)->(Vec3,Quat){
    let b=&rig.joints[i];
    if let Some(index)=b.parent{
        let parent=&rig.joints[index];
        let q=parent.rot.inverse();
        (q*(b.pos-parent.pos),(q*b.rot).normalize())
    }else{(b.pos,b.rot)}
}
fn caravan_glb(actor:&Caravan)->Result<Vec<u8>>{
    let mut s=scene();
    let mut nodes=Vec::new();
    let mut rest=Vec::new();
    for (i,b) in actor.bind.joints.iter().enumerate(){
        let (p,_)=local(&actor.bind,i);
        let id=s.node(&b.name,p,Quat::IDENTITY,b.parent.map(|n|nodes[n]),Solid::default());
        nodes.push(id);rest.push(b.pos);
    }
    let skin=s.skeleton(&nodes,&rest);
    let geo=&actor.geo;
    s.indexed("Caravan",&geo.mesh,&names(&geo.material),Some((skin,&geo.bones,&geo.mix)));
    for (name,moving) in [("Rest",false),("Pace",true)]{
        let mut clip=s.clip(name,24,144);
        let samples:Vec<_>=(0..=144).map(|k|{
            let t=(k%144) as f32/24.;
            Skeleton::sample(t,t*TAU*1.5,if moving{1.}else{0.})
        }).collect();
        for (i,&node) in nodes.iter().enumerate(){
            let (mut pos,mut rot)=(Vec::new(),Vec::new());
            for sample in &samples{
                let (p,q)=local(sample,i);
                pos.push(p);rot.push(q);
            }
            if pos.iter().any(|p|p.distance(pos[0])>1e-6){clip.position(&mut s,node,&pos)}
            if rot.iter().any(|q|q.xyz().length()>1e-5){clip.orientation(&mut s,node,&rot)}
        }
        s.finish_clip(clip)
    }
    s.encode(&[])
}

pub(super) fn export(dest:&Path,wasm:&Path)->Result<()> {
    let binary=fs::read(wasm).map_err(err)?;
    if !binary.starts_with(b"\0asm")||!binary.windows(12).any(|p|p==b"vertex_count"){
        return Err("Supply the oasis_core WASM module".into())
    }
    fs::create_dir(dest).map_err(err)?;
    let html=include_str!("oasis/Index.html")
        .replace("__CORE__",&STANDARD.encode(&binary))
        .replace("__DEV_POINTER__",include_str!("../../../uzor-devtools/tools/web-cursor.js"))
        .replace("__PRESENTATION__",include_str!("../../../uzor-window-web/src/presentation.js"))
        .replace("__SHADER__",include_str!("oasis/render.js"));
    fs::write(dest.join("Index.html"),html).map_err(err)?;
    fs::write(dest.join("oasis_core.wasm"),binary).map_err(err)?;
    let root=dest.join("Godot");
    fs::create_dir(&root).map_err(err)?;
    let actor=Caravan::new();
    fs::write(root.join("Caravan.glb"),caravan_glb(&actor)?).map_err(err)?;
    let mut ground=Landscape::new();
    let mut oasis=scene();
    for (v,c) in ground.mesh.vertices.iter_mut().zip(&ground.material){
        if *c==Mat::Sand{v.uv=[v.position.x*0.215,v.position.z*0.215]}
    }
    oasis.indexed("Lagoon",&ground.mesh,&names(&ground.material),None);
    fs::write(root.join("Dunes.glb"),oasis.encode(&[])?).map_err(err)?;
    let mut palette=serde_json::Map::new();
    for &m in PAINT{
        palette.insert(m.name().into(),json!([0,1,2,3].map(|i|format!("{:06x}",m.rgb(i)))));
    }
    for i in 0..3{
        let (n,layers)=caravan::textile(i);
        for (j,name) in ["Sand","Fur","Robe","Carpet"].iter().enumerate(){
            let data:Vec<_>=layers.chunks_exact(4).flat_map(|p|{
                let c=105+(p[j] as u16*150/255) as u8;
                [c,c,c,255]
            }).collect();
            let png=uzor_framework::automation::encode_rgba_png(&data,n as u32,n as u32)
                .ok_or("invalid terrain texture")?;
            fs::write(root.join(format!("{name}{i}.png")),png).map_err(err)?;
        }
    }
    let spec=json!({"colors":palette,"obstacles":ground.obstacles,"trail":TRAIL,
        "pool":caravan::POOL.to_array(),"radius":caravan::POOL_R.to_array(),
        "joints":actor.bind.joints.len(),"triangles":actor.geo.mesh.indices.len()/3});
    fs::write(root.join("layout.json"),spec.to_string()).map_err(err)?;
    for (path,text) in [("project.godot",include_str!("oasis/project.godot")),
        ("Oasis.tscn",include_str!("oasis/Oasis.tscn")),("oasis.gd",include_str!("oasis/oasis.gd"))]{
        fs::write(root.join(path),text).map_err(err)?;
    }
    println!("{} vertices, {} joints, {} obstacles, {}",actor.geo.mesh.vertices.len(),
        actor.bind.joints.len(),ground.obstacles.len(),dest.display());
    Ok(())
}
