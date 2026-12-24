//! Binary glTF 2.0 writer for the local scene graph. No editor or GPU required.
use super::{Result,err};
use serde_json::{Value,json};
use std::collections::BTreeMap;
use uzor_simulation::{mesh::Mesh,solid::{Solid,Vec3,Quat}};

#[derive(Default)]
pub struct Scene {
    nodes: Vec<Value>,
    roots: Vec<usize>,
    materials: Vec<Value>,
    slots: BTreeMap<String,usize>,
    meshes: Vec<Value>,
    views: Vec<Value>,
    access: Vec<Value>,
    bytes: Vec<u8>,
    animations: Vec<Value>,
    skins: Vec<Value>,
}

impl Scene {
    pub fn material(&mut self, name: &str, rgb: u32, rough: f32, metal: f32, glow: f32) {
        if self.slots.contains_key(name) { return; }
        let c = [16,8,0].map(|n| (((rgb>>n)&255) as f32/255.).powf(2.2));
        let mut m = json!({"name":name,"doubleSided":true,"pbrMetallicRoughness":{
            "baseColorFactor":[c[0],c[1],c[2],1],"roughnessFactor":rough,"metallicFactor":metal}});
        if glow>0. {
            m["emissiveFactor"] = json!(c.map(|v|v*glow.min(1.)));
            if glow>1. { m["extensions"] = json!({"KHR_materials_emissive_strength":{"emissiveStrength":glow}}); }
        }
        self.slots.insert(name.into(),self.materials.len());
        self.materials.push(m);
    }

    fn view(&mut self, start: usize) -> usize {
        self.views.push(json!({"buffer":0,"byteOffset":start,"byteLength":self.bytes.len()-start}));
        while self.bytes.len()%4!=0 { self.bytes.push(0); }
        self.views.len()-1
    }

    fn attribute<const N: usize>(&mut self, data: impl Iterator<Item=[f32;N]>, bounds: bool) -> usize {
        let start = self.bytes.len();
        let mut lo = [f32::INFINITY;N];
        let mut hi = [f32::NEG_INFINITY;N];
        for v in data {
            for i in 0..N {
                lo[i]=lo[i].min(v[i]);
                hi[i]=hi[i].max(v[i]);
                self.bytes.extend(v[i].to_le_bytes());
            }
        }
        let count = (self.bytes.len()-start)/(4*N);
        let kind=match N {1=>"SCALAR".to_owned(),16=>"MAT4".to_owned(),_=>format!("VEC{N}")};
        let mut a = json!({"bufferView":self.view(start),"componentType":5126,"count":count,"type":kind});
        if bounds { a["min"]=json!(&lo[..]); a["max"]=json!(&hi[..]); }
        self.access.push(a);
        self.access.len()-1
    }

    fn primitive(&mut self, m: &Mesh, material: &str) -> Value {
        let verts = ||m.indices.iter().map(|&i|m.vertices[i as usize]);
        let mut attrs = json!({
            "POSITION":self.attribute(verts().map(|v|v.position.to_array()),true),
            "NORMAL":self.attribute(verts().map(|v|v.normal.to_array()),false)
        });
        if material=="Atlas" { attrs["TEXCOORD_0"]=json!(self.attribute(verts().map(|v|v.uv),false)); }
        json!({"attributes":attrs,"material":self.slots[material]})
    }

    pub fn node(&mut self, name: &str, position: Vec3, rotation: Quat, parent: Option<usize>, batch: Solid) -> usize {
        let index = self.nodes.len();
        let mut node = json!({"name":name,"translation":position.to_array(),"rotation":rotation.to_array()});
        let parts: Vec<_> = batch.0.iter().filter(|(_,m)|!m.indices.is_empty()).map(|(k,m)|self.primitive(m,k)).collect();
        if !parts.is_empty() {
            node["mesh"]=json!(self.meshes.len());
            self.meshes.push(json!({"name":name,"primitives":parts}));
        }
        if let Some(i) = parent {
            let group = &mut self.nodes[i]["children"];
            if group.is_null() { *group=json!([]); }
            group.as_array_mut().unwrap().push(json!(index));
        } else { self.roots.push(index); }
        self.nodes.push(node);
        index
    }

    pub fn add(&mut self, name: &str, p: Vec3, batch: Solid) {
        self.node(name,p,Quat::IDENTITY,None,batch);
    }

    /// Translation-only rest pose in the Y-up coordinate system of the mesh.
    pub fn skeleton(&mut self, nodes: &[usize], bind: &[Vec3]) -> usize {
        assert_eq!(nodes.len(),bind.len());
        let inverse=self.attribute(bind.iter().map(|p|[
            1.,0.,0.,0., 0.,1.,0.,0., 0.,0.,1.,0., -p.x,-p.y,-p.z,1.
        ]),false);
        self.skins.push(json!({"joints":nodes,"skeleton":nodes[0],"inverseBindMatrices":inverse}));
        self.skins.len()-1
    }

    /// Share a vertex stream across material groups and optional two-bone skin.
    pub fn indexed(&mut self, name:&str, mesh:&Mesh, paint:&[&str], skin:Option<(usize,&[[u16;2]],&[f32])>) {
        let node=self.node(name,Vec3::ZERO,Quat::IDENTITY,None,Solid::default());
        let mut attrs=json!({
            "POSITION":self.attribute(mesh.vertices.iter().map(|v|v.position.to_array()),true),
            "NORMAL":self.attribute(mesh.vertices.iter().map(|v|v.normal.to_array()),false),
            "TEXCOORD_0":self.attribute(mesh.vertices.iter().map(|v|v.uv),false)
        });
        if let Some((id,joints,mix))=skin {
            assert_eq!(joints.len(),mesh.vertices.len());
            assert_eq!(mix.len(),joints.len());
            self.nodes[node]["skin"]=json!(id);
            let start=self.bytes.len();
            for &[a,b] in joints {
                for j in [a,if a==b{0}else{b},0,0]{self.bytes.extend(j.to_le_bytes())}
            }
            let view=self.view(start);
            attrs["JOINTS_0"]=json!(self.access.len());
            self.access.push(json!({"bufferView":view,"componentType":5123,"count":joints.len(),"type":"VEC4"}));
            attrs["WEIGHTS_0"]=json!(self.attribute(mix.iter().map(|&s|[1.-s,s,0.,0.]),false));
        }
        let mut batches=BTreeMap::<usize,Vec<u32>>::new();
        for t in mesh.indices.chunks_exact(3){
            batches.entry(self.slots[paint[t[0] as usize]]).or_default().extend_from_slice(t);
        }
        let mut parts=Vec::new();
        for (mat,indices) in batches{
            let start=self.bytes.len();
            for index in &indices{self.bytes.extend(index.to_le_bytes())}
            let view=self.view(start);
            parts.push(json!({"material":mat,"indices":self.access.len(),"attributes":attrs}));
            self.access.push(json!({"bufferView":view,"componentType":5125,"count":indices.len(),"type":"SCALAR"}));
        }
        self.nodes[node]["mesh"]=json!(self.meshes.len());
        self.meshes.push(json!({"name":name,"primitives":parts}));
    }

    pub fn encode(mut self, atlas: &[u8]) -> Result<Vec<u8>> {
        let image = if atlas.is_empty() { None } else {
            let start = self.bytes.len();
            self.bytes.extend(atlas);
            self.materials[self.slots["Atlas"]]["pbrMetallicRoughness"]["baseColorTexture"]=json!({"index":0});
            Some(self.view(start))
        };
        let mut doc = json!({
            "asset":{"version":"2.0","generator":"Uzor Simulation"},
            "scene":0,"scenes":[{"nodes":self.roots}],
            "nodes":self.nodes,"meshes":self.meshes,"materials":self.materials,
            "extensionsUsed":["KHR_materials_emissive_strength"],
            "buffers":[{"byteLength":self.bytes.len()}],"bufferViews":self.views,"accessors":self.access
        });
        if !self.animations.is_empty() { doc["animations"] = json!(self.animations); }
        if !self.skins.is_empty() { doc["skins"] = json!(self.skins); }
        if let Some(view) = image {
            doc["textures"]=json!([{"source":0}]);
            doc["images"]=json!([{"name":"UzorAtlas","mimeType":"image/png","bufferView":view}]);
        }
        let mut header=serde_json::to_vec(&doc).map_err(err)?;
        while header.len()%4!=0 {header.push(b' ');}
        let total=u32::try_from(28+header.len()+self.bytes.len()).map_err(err)?;
        let mut out=Vec::with_capacity(total as usize);
        out.extend(*b"glTF");
        out.extend(2_u32.to_le_bytes());
        out.extend(total.to_le_bytes());
        for (kind,chunk) in [(b"JSON",header),(b"BIN\0",self.bytes)] {
            out.extend((chunk.len() as u32).to_le_bytes());
            out.extend(kind);
            out.extend(chunk);
        }
        Ok(out)
    }
}

/// Transform channels for a single take. Keys share a simulation clock.
#[derive(Default)]
pub struct Clip {
    name: String,
    samplers: Vec<Value>,
    channels: Vec<Value>,
    time: usize,
    count: usize,
}

impl Scene {
    pub fn clip(&mut self, name: &str, hz: u32, ticks: u32) -> Clip {
        assert!(hz > 0 && ticks > 0);
        let time = self.attribute((0..=ticks).map(|i|[i as f32 / hz as f32]), true);
        Clip { name: name.into(), time, count: ticks as usize + 1, ..Clip::default() }
    }

    pub fn finish_clip(&mut self, clip: Clip) {
        self.animations.push(json!({"name":clip.name,"channels":clip.channels,"samplers":clip.samplers}));
    }
}

impl Clip {
    fn channel(&mut self, node: usize, path: &str, output: usize, mode: &str) {
        self.channels.push(json!({
            "sampler":self.samplers.len(), "target":{"node":node,"path":path}
        }));
        self.samplers.push(json!({"input":self.time,"output":output,"interpolation":mode}));
    }

    pub fn position(&mut self, scene: &mut Scene, node: usize, values: &[Vec3]) {
        assert_eq!(values.len(), self.count);
        let output = scene.attribute(values.iter().map(|v|v.to_array()), false);
        self.channel(node, "translation", output, "LINEAR");
    }

    pub fn orientation(&mut self, scene: &mut Scene, node: usize, values: &[Quat]) {
        assert_eq!(values.len(), self.count);
        let output = scene.attribute(values.iter().map(|q|q.to_array()), false);
        self.channel(node, "rotation", output, "LINEAR");
    }

    pub fn hide_at(&mut self, scene: &mut Scene, node: usize, tick: u32) {
        let output = scene.attribute((0..self.count).map(|i|[if i < tick as usize {1.} else {0.};3]), false);
        self.channel(node, "scale", output, "STEP");
    }
}
