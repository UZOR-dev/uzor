//! Offline URX mechanical workbench. Assets enter as an edition pack
//! produced by workbench/package.py, separate from the solver and renderer.
#![cfg(target_arch="wasm32")]

#[path="workbench/bench.rs"]
mod bench;

use bench::{Bench,Setup};
use std::sync::Arc;
use uzor_3d::urx::{Anchor,Playback};
use uzor_urx_3d::*;
use wasm_bindgen::prelude::*;

struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn u32(&mut self) -> Result<u32,String> {
        let (word,tail) = self.0.split_at_checked(4).ok_or("Truncated edition pack")?;
        self.0=tail;
        Ok(u32::from_le_bytes(word.try_into().unwrap()))
    }
    fn floats<const N:usize>(&mut self) -> Result<[f32;N],String> {
        let mut a=[0.0;N];
        for v in &mut a {
            *v=f32::from_bits(self.u32()?);
            if !v.is_finite() { return Err("Invalid float".into()); }
        }
        Ok(a)
    }
    fn key(&mut self)->Result<Key,String> {
        Ok(Key { p:Vec3::from_array(self.floats()?),q:Quat::from_array(self.floats()?).normalize() })
    }
}

#[derive(Clone,Copy)]
struct Key { p:Vec3,q:Quat }

struct Part {
    id:u32,
    anchor:Anchor,
    node:Node,
    assemble:Vec<Key>,
    spread:Vec<Key>,
}

fn parts(pack:&[u8],device:&wgpu::Device,queue:&wgpu::Queue,setup:&Setup)->Result<Vec<Part>,String> {
    let white=Arc::new(Texture3D::from_rgba8(device,queue,1,1,&[255;4]));
    let mut r=Reader(pack);
    let mut out=Vec::new();
    if r.u32()?!=u32::from_le_bytes(*b"PW01") { return Err("Unknown edition".into()); }
    for id in 1..=138 {
        let anchor=match r.u32()? {
            0 => Anchor::Chassis,
            1 => Anchor::Rod,
            2 => Anchor::Rocker,
            n => Anchor::Shaft(setup.design.assembly.occurrence(n)),
        };
        let key=r.key()?;
        let color=r.floats()?;
        let [metal,roughness]=r.floats()?;
        let count=r.u32()?;
        let size=r.u32()?;
        if count>500_000 || size>3_000_000 { return Err("Oversized part".into()); }
        let mut vertices=Vec::with_capacity(count as usize);
        for _ in 0..count {
            let p=Vec3::from_array(r.floats()?);
            let n=Vec3::from_array(r.floats()?);
            vertices.push(VertexPbr::new(p,n,[1.0,0.0,0.0,1.0],[0.0;2]));
        }
        let mut indices=Vec::with_capacity(size as usize);
        for _ in 0..size {
            let i=r.u32()?;
            if i>=count { return Err("Invalid mesh index".into()); }
            indices.push(i);
        }
        let material=PbrMaterial::new(white.clone()).with_roughness(roughness).with_metalness(metal);
        let node=Node::new_pbr(Arc::new(MeshPbr::new(vertices,indices)),material)
            .with_translation(key.p).with_rotation(key.q).with_tint(color);
        let mut clip=|count| (0..count).map(|_|r.key()).collect::<Result<Vec<_>,String>>();
        out.push(Part{id,anchor,node,assemble:clip(253)?,spread:clip(74)?});
    }
    if !r.0.is_empty() { return Err("Unexpected trailing data".into()); }
    Ok(out)
}

impl Part {
    fn place(&self,live:&Playback,bench:&Bench)->Result<Node,String> {
        let mut node=live.place_local(&self.node,self.anchor,1).map_err(|e|format!("{e:?}"))?;
        let f=bench.fraction as f32;
        if f>0.0 {
            // Fade out only the offset from the frozen live pose. The rest
            // of the shot uses the author's translations and quaternions.
            let (clip,t)=if bench.assembly { (&self.assemble,1.0-f) } else { (&self.spread,f) };
            let index=t*(clip.len()-1) as f32;
            let a=clip[index.floor() as usize];
            let b=clip[index.ceil() as usize];
            let w=(f*14.0).min(1.0);
            let blend=w*w*(3.0-2.0*w);
            node.rotation=node.rotation.slerp(a.q.slerp(b.q,index.fract()),blend);
            node.translation=node.translation.lerp(a.p.lerp(b.p,index.fract()),blend);
        }
        Ok(node)
    }
}

fn table()->Node {
    let mut vertices=Vec::new();
    let mut indices=Vec::new();
    for row in 0..=96 {
        let f=row as f32/96.0;
        let (r,y,n,h)=if f<0.7 {
            (f*10.0,0.0,0.0,1.0)
        } else {
            let (s,c)=((f-0.7)*5.235988).sin_cos();
            (7.0+2.0*s,2.0*(1.0-c)+40.0*(f-0.85).max(0.0),s,c)
        };
        for i in 0..=128 {
            let (s,c)=(i as f32*std::f32::consts::TAU/128.0).sin_cos();
            let p=Vec3::new(r*c,y,r*s);
            let shade=1.0-0.35*(-0.55*p.x*p.x-2.0*p.z*p.z).exp();
            let light=0.46+0.54*(-0.045*r*r-0.14*y*y).exp();
            let color=[0.018*light*shade,0.061*light*shade,0.092*light*shade,1.0];
            let j=vertices.len() as u32;
            vertices.push(VertexLit::new(p,Vec3::new(-n*c,h,-n*s),color));
            if row>0 && i>0 { indices.extend([j-130,j-129,j-1,j-1,j-129,j]); }
        }
    }
    let mut node=Node::new_lit(Arc::new(MeshLit::new(vertices,indices)));
    node.material.specular_strength=0.0;
    node.material.ambient_strength=0.45;
    node
}

fn marks()->Node {
    let mut v=Vec::new();
    let mut ix=Vec::new();
    for z in [-1.13,1.13] {
        for i in -35..=35 {
            let major=i%5==0;
            let x=i as f32*0.2;
            let w=if major { 0.011 } else { 0.006 };
            let d=if major { 0.095 } else { 0.04 };
            let color=if major { [0.61,0.31,0.075,1.0] } else { [0.098,0.19,0.23,1.0] };
            let j=v.len() as u32;
            for (dx,dz) in [(-w,d),(w,d),(w,-d),(-w,-d)] {
                v.push(VertexLit::new(Vec3::new(x+dx,0.001,z+dz),Vec3::Y,color));
            }
            ix.extend([j,j+1,j+2,j,j+2,j+3]);
        }
    }
    Node::new_lit(Arc::new(MeshLit::new(v,ix)))
}

#[wasm_bindgen]
pub struct Workbench {
    surface:wgpu::Surface<'static>,
    config:wgpu::SurfaceConfiguration,
    device:wgpu::Device,
    queue:wgpu::Queue,
    renderer:Renderer3D,
    bench:Bench,
    parts:Vec<Part>,
    table:Node,
    ticks:Node,
    contact:Node,
}

#[wasm_bindgen]
pub async fn start(canvas:web_sys::HtmlCanvasElement,setup:&str,pack:Vec<u8>) -> Result<Workbench,JsValue> {
    std::panic::set_hook(Box::new(|p| web_sys::console::error_1(&p.to_string().into())));
    let setup:Setup=serde_json::from_str(setup).map_err(|e|e.to_string())?;
    let (w,h)=(canvas.width(),canvas.height());
    let instance=wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let surface=instance.create_surface(wgpu::SurfaceTarget::Canvas(canvas)).map_err(|e|e.to_string())?;
    let adapter=instance.request_adapter(&wgpu::RequestAdapterOptions {
        compatible_surface:Some(&surface),power_preference:wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }).await.map_err(|e|e.to_string())?;
    let (device,queue)=adapter.request_device(&Default::default()).await.map_err(|e|e.to_string())?;
    let config=surface.get_default_config(&adapter,w,h).ok_or("No canvas format")?;
    surface.configure(&device,&config);
    let parts=parts(&pack,&device,&queue,&setup)?;
    let bench=Bench::new(setup)?;
    let mut renderer=Renderer3D::new(&device,&queue,config.format,(w,h),256);
    renderer.set_ssao_strength(0.32);
    renderer.set_ssao_radius_px(0.015*h as f32);
    renderer.set_ssao_max_delta(0.33);
    let mut contact=Node::new_lit(Arc::new(MeshLit::sphere(1.0,12,16,[1.0,0.72,0.05,1.0])));
    contact.material.ambient_strength=2.3;
    Ok(Workbench{surface,config,device,queue,renderer,bench,parts,table:table(),ticks:marks(),contact})
}

#[wasm_bindgen]
impl Workbench {
    pub fn command(&mut self,cmd:&str)->Result<(),JsValue> {
        self.bench.command(serde_json::from_str(cmd).map_err(|e|e.to_string())?)?;
        Ok(())
    }

    pub fn state(&self)->String { self.bench.state().to_string() }

    pub fn frame(&mut self,seconds:f64,w:u32,h:u32)->Result<(),JsValue> {
        if w==0 || h==0 { return Ok(()); }
        if (w,h)!=(self.config.width,self.config.height) {
            self.config.width=w;
            self.config.height=h;
            self.surface.configure(&self.device,&self.config);
            self.renderer.resize(&self.device,(w,h));
            self.renderer.set_ssao_radius_px(0.015*h as f32);
        }
        self.bench.tick(seconds)?;
        let b=&self.bench;
        let sample=b.vehicle.sample();
        let live=Playback::live(&b.vehicle,0.02).map_err(|e|format!("{e:?}"))?;
        let mut scene=Scene3D::new();
        scene.ambient=[0.17,0.185,0.225];
        scene.clear_color=[0.012,0.031,0.049,1.0];
        scene.effects.bloom=false;
        scene.push_light(Light::directional(Vec3::new(0.52,-1.0,-0.56),[1.0,0.89,0.75],3.05));
        scene.push_light(Light::directional(Vec3::new(-0.72,-0.48,0.98),[0.61,0.84,1.0],2.65));
        scene.push_light(Light::directional(Vec3::new(-0.54,0.28,-1.0),[0.92,0.91,1.0],0.63));
        let origin=Vec3::from_array(b.vehicle.frame().centre_mm.map(|x|x as f32))*0.02;
        let q=Quat::from_array(sample.orientation_xyzw.map(|x|x as f32)).normalize();
        let travel=sample.position_mm[0]*0.02;
        let slide=(travel*0.26).tanh() as f32*0.46/b.zoom as f32;
        let centre=Vec3::new(slide,sample.position_mm[1] as f32*0.02,sample.position_mm[2] as f32*0.02);
        for part in &self.parts {
            if !b.shell && part.id<=18 { continue; }
            let mut node=part.place(&live,b)?;
            node.translation=centre+q*(node.translation-origin);
            node.rotation=q*node.rotation;
            scene.push(node);
        }
        if b.contacts && b.fraction==0.0 {
            // Pull diagnostic markers onto the visible face. The reported
            // contact coordinates remain at the centre of the loaded line.
            for mesh in &sample.gears {
                for hit in &mesh.active {
                    let mut p=Vec3::from_array(hit.point_mm.map(|x|x as f32));
                    p.z+=(mesh.overlap_mm*0.5+1.6) as f32;
                    let r=0.024+0.013*(hit.normal_n as f32).sqrt().min(2.0);
                    scene.push(self.contact.clone().with_scale(Vec3::splat(r))
                        .with_translation(centre+q*(p*0.02-origin)));
                }
            }
        }
        scene.push(self.table.clone());
        scene.push(self.ticks.clone().with_translation(Vec3::X*(slide-travel.fract() as f32)));
        let aspect=w as f32/h as f32;
        let f=b.fraction as f32;
        let (sy,cy)=(b.yaw as f32).sin_cos();
        let (sp,cp)=(b.pitch as f32).sin_cos();
        let close=((b.zoom as f32-1.0)*0.82).clamp(0.0,1.0)*(1.0-f);
        let spread=if b.assembly { (f*3.0).min(1.0) } else { f*0.72 };
        let height=1.61-0.97*close+if b.assembly { -0.6*f } else { 0.18*f };
        let target=Vec3::new(slide*close,height,0.54*close);
        let eye=target+Vec3::new(sy*cp,sp,cy*cp)*9.55;
        let mut cam=PerspectiveCamera::new(eye,target,aspect);
        let span=((4.52-0.45*close).max(5.52/aspect)+spread*(3.1_f32.max(6.7/aspect)))/b.zoom as f32;
        cam.fov_y=2.0*(span/19.1).atan();
        let frame=match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f)|wgpu::CurrentSurfaceTexture::Suboptimal(f)=>f,
            wgpu::CurrentSurfaceTexture::Timeout|wgpu::CurrentSurfaceTexture::Occluded=>return Ok(()),
            wgpu::CurrentSurfaceTexture::Outdated=>{
                self.surface.configure(&self.device,&self.config);
                return Ok(());
            }
            _=>return Err("GPU surface lost".into()),
        };
        let mut encoder=self.device.create_command_encoder(&Default::default());
        let target=frame.texture.create_view(&Default::default());
        self.renderer.render(&self.device,&self.queue,&mut encoder,&target,&cam,&scene);
        self.queue.submit([encoder.finish()]);
        frame.present();
        Ok(())
    }
}
