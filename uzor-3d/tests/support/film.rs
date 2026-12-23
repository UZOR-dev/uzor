//! Local Paperwing binding. Every frame, including the direction change,
//! comes from the same coupled take. The close camera only changes the view.
use super::*;
use std::io::Write;
use uzor_3d::capture::Capture;
use uzor_3d::rolling::RollingTake;

fn ground() -> Node {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    // Cylindrical sweep into a matte studio wall. Subtle ambient occlusion
    // under the running gear stays in chassis coordinates.
    let nx = 256_u32;
    let nz = 192_u32;
    for iz in 0..=nz {
        let v = iz as f32/nz as f32;
        let (y,z,n) = if v < 0.6 {
            (0.0, 3.2-v*8.0+4.0*(1.0-v/0.6).powi(8), Vec3::Y)
        } else if v < 0.9 {
            let (s,c) = ((v-0.6)/0.3*std::f32::consts::FRAC_PI_2).sin_cos();
            (3.4*(1.0-c),-1.6-3.4*s, Vec3::new(0.0,c,s))
        } else {
            (3.4+(v-0.9)*90.0,-5.0,Vec3::Z)
        };
        for ix in 0..=nx {
            let t = (ix as f32/nx as f32)*2.0-1.0;
            let x = t * (3.5 + 13.0*t.powi(6));
            let spot = (-0.065*x*x-0.26*(y-0.5).powi(2)).exp();
            let contact = (-((x.abs()-1.28)/0.25).powi(2)-((z.abs()-0.46)/0.19).powi(2)).exp();
            let shade = 1.0-0.77*contact-0.16*(-0.55*x*x-2.0*z*z).exp();
            let color = [
                (0.009+0.009*spot)*shade,
                (0.022+0.039*spot)*shade,
                (0.036+0.053*spot)*shade,1.0,
            ];
            let i = vertices.len() as u32;
            vertices.push(VertexLit::new(Vec3::new(x,y,z),n,color));
            if ix > 0 && iz > 0 {
                let j = i-nx-1;
                indices.extend([j-1,j,i-1,j,i,i-1]);
            }
        }
    }
    let mut floor = Node::new_lit(Arc::new(MeshLit::new(vertices,indices)));
    floor.material.specular_strength = 0.0;
    floor.material.ambient_strength = 0.42;
    floor
}

fn scale_marks() -> Node {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut strip = |x: f32, z: f32, w: f32, d: f32, color| {
        let n = vertices.len() as u32;
        for (u,v) in [(-0.5,0.5),(0.5,0.5),(0.5,-0.5),(-0.5,-0.5)] {
            vertices.push(VertexLit::new(Vec3::new(x+u*w,0.001,z+v*d),Vec3::Y,color));
        }
        indices.extend([n,n+1,n+2,n,n+2,n+3]);
    };
    let ink = [0.087,0.16,0.18,1.0];
    let gold = [0.60,0.29,0.062,1.0];
    strip(0.0,1.22,38.0,0.019,ink);
    strip(0.0,-0.94,38.0,0.021,ink);
    for i in -75..=85 {
        let x = i as f32 * 0.2;
        let major = i%5 == 0;
        let accent = i == 0 || i == 40;
        let length = if accent { 0.265 } else if major { 0.17 } else { 0.085 };
        strip(x,1.20-length*0.5,if major { 0.025 } else { 0.011 },length,
            if accent { [0.61,0.065,0.018,1.0] } else if major { gold } else { ink });
        if major { strip(x,-0.88,0.024,0.085,ink); }
    }
    Node::new_lit(Arc::new(MeshLit::new(vertices,indices)))
}

fn camera(index: usize, close: bool) -> PerspectiveCamera {
    // All five mesh centres remain in view in both shots. Travel is in
    // world space in the GLB. Keep the shadow frustum local to the camera.
    let phase = (index as f32 * std::f32::consts::TAU / 800.0).cos();
    let (eye,target,fov) = if close {
        (Vec3::new(0.65+phase*0.86,1.35,8.2), Vec3::new(0.0,0.88,0.52),0.288)
    } else {
        (Vec3::new(1.45+phase*1.95,3.22+0.32*phase,9.45),
            Vec3::new(-0.04+phase*0.14,1.60,0.0),0.435)
    };
    let mut c = PerspectiveCamera::new(eye,target,16.0/9.0);
    c.fov_y = fov;
    c
}

struct Stage {
    floor: Node,
    marks: Node,
}

impl Stage {
    fn scene(&self, nodes: &[Node], shift: f32) -> Scene3D {
        let mut scene = Scene3D::new();
        scene.ambient = [0.17,0.185,0.225];
        scene.effects.bloom = false;
        scene.push_light(Light::directional(Vec3::new(0.52,-1.0,-0.56),[1.0,0.89,0.75],3.05));
        scene.push_light(Light::directional(Vec3::new(-0.72,-0.48,0.98),[0.61,0.84,1.0],2.65));
        scene.push_light(Light::directional(Vec3::new(-0.54,0.28,-1.0),[0.92,0.91,1.0],0.63));
        scene.nodes.extend_from_slice(nodes);
        scene.push(self.floor.clone());
        scene.push(self.marks.clone().with_translation(-Vec3::X*shift));
        scene
    }
}

struct Lens {
    size: [u32;2],
    engine: Renderer3D,
    capture: Capture,
    buffer: wgpu::Buffer,
}

impl Lens {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, size: [u32;2], factor: u32) -> Self {
        let [w,h] = size;
        assert_eq!(4*w % wgpu::COPY_BYTES_PER_ROW_ALIGNMENT,0);
        let capture = Capture::new(device,size,factor).unwrap();
        let size_in = (w*factor,h*factor);
        let mut engine = Renderer3D::new(device,queue,wgpu::TextureFormat::Rgba8Unorm,size_in,1024);
        engine.set_ssao_strength(0.32);
        engine.set_ssao_radius_px(0.015*size_in.1 as f32);
        engine.set_ssao_max_delta(0.33);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None, size: u64::from(w*h*4), mapped_at_creation: false,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        });
        Self { size,engine,capture,buffer }
    }

    fn expose(&mut self, device: &wgpu::Device, queue: &wgpu::Queue,
              camera: &PerspectiveCamera, scene: &Scene3D) -> Vec<u8> {
        let mut encoder = device.create_command_encoder(&Default::default());
        self.engine.render_to_texture(device,queue,&mut encoder,self.capture.target(),camera,scene);
        let texture = self.capture.resolve(&mut encoder);
        let [width,height] = self.size;
        encoder.copy_texture_to_buffer(texture.as_image_copy(),wgpu::TexelCopyBufferInfo {
            buffer: &self.buffer, layout: wgpu::TexelCopyBufferLayout {
                offset: 0, bytes_per_row: Some(4*width), rows_per_image: Some(height),
            },
        },texture.size());
        let id = queue.submit([encoder.finish()]);
        let slice = self.buffer.slice(..);
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        slice.map_async(wgpu::MapMode::Read,move |r| send.send(r).unwrap());
        device.poll(wgpu::PollType::Wait {
            submission_index: Some(id), timeout: Some(std::time::Duration::from_secs(60)),
        }).unwrap();
        receive.recv().unwrap().unwrap();
        let pixels = slice.get_mapped_range().to_vec();
        self.buffer.unmap();
        pixels
    }
}

fn save(path: &Path, [width,height]: [u32;2], pixels: &[u8]) {
    let out = BufWriter::new(std::fs::File::create(path).unwrap());
    let mut enc = png::Encoder::new(out,width,height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    let mut writer = enc.write_header().unwrap();
    writer.write_image_data(pixels).unwrap();
    writer.finish().unwrap();
}

fn mechanism_camera(i: usize) -> PerspectiveCamera {
    let theta = 0.61 * (i as f32 * std::f32::consts::TAU / 800.0).cos();
    let eye = Vec3::new(9.8*theta.sin(),4.95,9.8*theta.cos());
    let mut c = PerspectiveCamera::new(eye,Vec3::new(-0.02,1.58,0.0),16.0/9.0);
    c.fov_y = 0.436;
    c
}

// Only visibility and inspection colours change. Keep the two wings and
// the complete drivetrain so both rod ends remain visibly connected.
fn opened(scene: &mut Scene3D, bindings: &[(usize, Option<Anchor>)], bores: bool) {
    let mut index = 0;
    scene.nodes.retain_mut(|node| {
        let Some(&(id,_)) = bindings.get(index) else { return true; };
        index += 1;
        if bores {
            if matches!(id,19..=24) {
                node.color_tint = [0.23,0.6,0.57,1.0];
            }
            return matches!(id,19..=24);
        }
        !matches!(id,1..=18)
    });
}

fn render(proof_only: bool) {
    let dir = std::path::PathBuf::from(std::env::var_os("UZOR_3D_EVIDENCE").unwrap());
    let asset = std::path::PathBuf::from(std::env::var_os("UZOR_3D_SOURCE_GLB").unwrap());
    let model = build(5,32.0);
    let fitted = std::env::var_os("UZOR_3D_FITTED_GLB").map(std::path::PathBuf::from);
    let sketch = fitted.clone().unwrap_or_else(|| dir.join("flanks.glb"));
    assert_ne!(asset,sketch);
    // Rigid coaxial joint. Circumscribe the 7.1 mm shaft instead of leaving
    // the original 7.0 mm bore inside it. Allow 1 micron for mesh rounding.
    let bore_mm = 7.1 / (std::f64::consts::PI/360.0).cos() + 0.001;
    if fitted.is_none() { trial(&model,&asset,&sketch,bore_mm); }
    let bytes = std::fs::read(&sketch).unwrap();
    let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let mut doc: Value = serde_json::from_slice(&bytes[20..20+length]).unwrap();
    if fitted.is_some() {
        assert_eq!(doc["asset"]["extras"]["radial_clearance_mm"],0.1);
        assert_eq!(doc["asset"]["extras"]["angular_width_fraction"],TRIAL_WIDTH);
        assert_eq!(doc["animations"][0]["channels"].as_array().unwrap().len(),277);
    }
    let bindings: Vec<_> = doc["nodes"][0]["children"].as_array().unwrap().iter().map(|n| {
        let id = n.as_u64().unwrap() as usize;
        let name = doc["nodes"][id]["name"].as_str().unwrap();
        (id, Some(bind(name).unwrap_or(Anchor::Chassis)))
    }).collect();
    assert_eq!(bindings.len(),138);
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default()
    })).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let (d,q) = (&device,&queue);
    let mut rest = load_gltf(d,q,&sketch).unwrap();
    assert_eq!(rest.len(),bindings.len());
    let white = Arc::new(Texture3D::from_rgba8(d,q,1,1,&[255;4]));
    for (node,&(id,_)) in rest.iter_mut().zip(&bindings) {
        node.translation *= 20.0;
        node.scale *= 20.0;
        let src = &doc["nodes"][id];
        let original: [f32;3] = serde_json::from_value(src["translation"].clone()).unwrap();
        assert!(node.translation.distance(Vec3::from(original)) < 1e-5);
        // glTF factors are already linear. Do not send these numbers
        // through a second sRGB decode in an 8-bit albedo texture.
        let mesh = src["mesh"].as_u64().unwrap() as usize;
        let mat = doc["meshes"][mesh]["primitives"][0]["material"].as_u64().unwrap() as usize;
        let pbr = &doc["materials"][mat]["pbrMetallicRoughness"];
        assert!(pbr.get("baseColorTexture").is_none());
        let NodeMesh::Pbr(_,material) = &mut node.geometry else { panic!() };
        material.albedo = white.clone();
        node.color_tint = serde_json::from_value(pbr["baseColorFactor"].clone()).unwrap();
    }
    let take: RollingTake = if proof_only {
        rolling(100).simulate(&model).unwrap()
    } else {
        match std::fs::read(dir.join("roll-25.json")) {
            Ok(raw) => serde_json::from_slice(&raw).unwrap(),
            Err(_) => rolling(25).simulate(&model).unwrap(),
        }
    };
    if !proof_only {
        assert_eq!(take.drive,rolling(25));
    }
    let playback = Playback::rolling(&model,&take,0.02).unwrap();
    if !proof_only { export("roll-25.json",&take); }
    let mut frames = Vec::new();
    let mut times = Vec::new();
    let mut translations = Vec::new();
    let mut peak_pin = 0.0_f32;
    let mut peak_ndc = [0.0_f32;2];
    let mut peak_drive_ndc = 0.0_f32;
    let mut peak_open_ndc = 0.0_f32;
    let stage = Stage { floor: ground(), marks: scale_marks() };
    for (i,sample) in take.frames.iter().enumerate() {
        translations.push(vec![(sample.x_mm*0.001) as f32,0.0,0.0]);
        times.push(vec![(f64::from(sample.pose.step)*take.drive.dt_s) as f32]);
        let frame: Vec<_> = rest.iter().zip(&bindings).map(|(node,&(_,a))|
            playback.place_local(node,a.unwrap(),i).unwrap()).collect();
        let endpoint = frame[bindings.iter().position(|&(id,_)| id == 136).unwrap()].translation;
        let [x,y] = sample.pose.links.rocker_pin_mm;
        let expected = Vec3::new(x as f32 * 0.02,y as f32 * 0.02,0.831);
        peak_pin = peak_pin.max(endpoint.distance(expected)*50.0);
        let wide = camera(i,false).view_proj();
        let close = camera(i,true).view_proj();
        let inside = mechanism_camera(i).view_proj();
        for (node,&(id,_)) in frame.iter().zip(&bindings) {
            let NodeMesh::Pbr(mesh,_) = &node.geometry else { panic!() };
            let mw = wide * node.model_matrix();
            let mc = close * node.model_matrix();
            let mo = inside * node.model_matrix();
            for v in &mesh.vertices {
                let p = mw.project_point3(Vec3::from(v.pos));
                peak_ndc[0] = peak_ndc[0].max(p.x.abs());
                peak_ndc[1] = peak_ndc[1].max(p.y.abs());
                if matches!(id,19..=138) {
                    let p = mo.project_point3(Vec3::from(v.pos));
                    peak_open_ndc = peak_open_ndc.max(p.x.abs()).max(p.y.abs());
                }
                if (30..=113).contains(&id) {
                    let p = mc.project_point3(Vec3::from(v.pos));
                    peak_drive_ndc = peak_drive_ndc.max(p.x.abs()).max(p.y.abs());
                }
            }
        }
        frames.push(frame);
    }
    println!("Peak NDC {peak_ndc:?}, close {peak_drive_ndc}, pin {peak_pin} mm");
    assert_eq!(frames.len(),801);
    assert!(peak_pin < 0.0001);
    let scene = |i: usize| stage.scene(&frames[i],take.frames[i].x_mm as f32*0.02);
    println!("Open assembly peak NDC {peak_open_ndc}");
    if proof_only {
        let mut lens = Lens::new(d,q,[1280,720],3);
        for i in [40,250,410] {
            let mut view = scene(i);
            opened(&mut view,&bindings,false);
            let px = lens.expose(d,q,&mechanism_camera(i),&view);
            save(&dir.join(format!("mechanism-{i}.png")),lens.size,&px);
        }
        for (i,detail) in [(0,false),(105,false),(285,false),(400,false),(485,true),(670,true)] {
            let px = lens.expose(d,q,&camera(i,detail),&scene(i));
            save(&dir.join(format!("proof-{i}.png")),lens.size,&px);
        }
        return;
    }
    assert!(peak_ndc.into_iter().all(|v| v < 0.965) && peak_drive_ndc < 0.97);
    // Keep the author's takes in the source file. Make this stand-alone
    // export play the physical drive without selecting an animation.
    if fitted.is_none() {
        doc["animations"] = json!([]);
        doc["asset"]["extras"] = json!({
            "angular_width_fraction":TRIAL_WIDTH,
            "bore_mm":bore_mm,"joint":"rigid coaxial coupling",
            "limits":"Planar floating carriage. Rigid shafts. No axial fit, strength or print validation.",
        });
        let out = dir.join("Paperwing-rolling.glb");
        assert_ne!(asset,out);
        append_clip(doc,bytes[28+length..].to_vec(),&bindings,&frames,&times,&out,json!({
            "name":"Ground traction - forward and reverse",
            "extras":{"source":"roll-25.json","solver":take.solver,"scope":take.scope}
        }),Some(&translations));
        assert_eq!(load_gltf(d,q,&out).unwrap().len(),138);
    }
    let hd = [1920,1080];
    let hero = 105;
    {
        let mut lens = Lens::new(d,q,hd,1);
        let px = lens.expose(d,q,&camera(hero,false),&scene(hero));
        save(&dir.join("single-sample.png"),hd,&px);
    }
    {
        let mut lens = Lens::new(d,q,[3840,2160],2);
        let px = lens.expose(d,q,&camera(hero,false),&scene(hero));
        save(&dir.join("Paperwing-4K.png"),lens.size,&px);
    }
    let mut lens = Lens::new(d,q,hd,3);
    let mut shots = vec!["Paperwing","Gears"];
    if fitted.is_some() {
        assert!(peak_open_ndc<0.97);
        shots.push("Mechanism");
        let mut view = scene(hero);
        opened(&mut view,&bindings,true);
        let px = lens.expose(d,q,&camera(hero,true),&view);
        save(&dir.join("Journals.png"),hd,&px);
    }
    for &name in &shots {
        let mut movie = BufWriter::new(std::fs::File::create(dir.join(format!("{name}.rgba"))).unwrap());
        for i in (0..800).step_by(2) {
            let mut view = scene(i);
            let cam = if name=="Mechanism" {
                opened(&mut view,&bindings,false);
                mechanism_camera(i)
            } else { camera(i,name=="Gears") };
            let px = lens.expose(d,q,&cam,&view);
            movie.write_all(&px).unwrap();
            if i == 106 || i == 510 {
                save(&dir.join(format!("{name}-{i}.png")),hd,&px);
            }
        }
        movie.flush().unwrap();
    }
    let px = lens.expose(d,q,&camera(hero,false),&scene(hero));
    save(&dir.join("supersampled.png"),hd,&px);
    export("render.json",&json!({
        "adapter":adapter.get_info().name,"renderer":"uzor-urx-3d",
        "asset_nodes":bindings.len(),"bound":bindings.len(),"peak_pin_error_mm":peak_pin,
        "clip_samples":frames.len(),"wide_max_ndc":peak_ndc,"gears_max_ndc":peak_drive_ndc,
        "fps":50,"duration_s":8,"frames_per_view":400,"shots":shots,
        "machined":fitted.is_some(),"open_max_ndc":peak_open_ndc,
        "rgba_size":hd,"raster_size":[5760,3240],"resolve":"linear light 3x3 with one sample border",
        "solver":take.solver,"tooth_contact":true,"floor_contact":true
    }));
}

#[test]
#[ignore = "local GLB, GPU and output directory"]
fn rolling_camera_proof() { render(true); }

#[test]
#[ignore = "local GLB, GPU and output directory with 11 GB free"]
fn rolling_film() { render(false); }
