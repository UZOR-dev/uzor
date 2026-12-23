//! Optional local proof with a supplied, read-only GLB. The mapping below is
//! specific to the named edition. No fixture paths or materials enter the kit.
#![cfg(feature = "gpu-proof")]

mod support;
#[path = "support/film.rs"]
mod film;
use std::io::BufWriter;
use std::path::Path;
use std::sync::Arc;
use serde_json::{json, Value};
use support::*;
use uzor_3d::motion::Train;
use uzor_3d::urx::{Anchor, Playback};
use uzor_urx_3d::*;

fn bind(name: &str) -> Option<Anchor> {
    let (_, tag) = name.rsplit_once(' ').unwrap();
    let shaft = match tag.parse::<u32>().unwrap() {
        25..=29 => SHAFTS[tag.parse::<usize>().unwrap() - 25],
        30..=39 | 50..=59 | 70..=74 => 70,
        40..=49 | 60..=69 | 109..=113 => 109,
        75..=89 => 75,
        90..=93 => 90,
        94..=108 => 94,
        114..=131 => return Some(Anchor::Rocker),
        132..=138 => return Some(Anchor::Rod),
        _ => return None,
    };
    Some(Anchor::Shaft(ID.occurrence(shaft)))
}

fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(kind);
    out.extend(data);
}

fn accessor(doc: &mut Value, bin: &mut Vec<u8>, ty: &str, values: &[Vec<f32>]) -> usize {
    let view = doc["bufferViews"].as_array().unwrap().len();
    let offset = bin.len();
    for x in values.iter().flatten() { bin.extend(x.to_le_bytes()); }
    doc["bufferViews"].as_array_mut().unwrap().push(json!({
        "buffer":0, "byteOffset":offset, "byteLength":bin.len() - offset,
    }));
    let mut entry = json!({"bufferView":view,"componentType":5126,"count":values.len(),"type":ty});
    if ty == "SCALAR" {
        entry["min"] = json!(values.first().unwrap());
        entry["max"] = json!(values.last().unwrap());
    }
    let entries = doc["accessors"].as_array_mut().unwrap();
    entries.push(entry);
    entries.len() - 1
}

// Append a clip in the source node frame. Existing binary data stays intact.
// A moving parent carries long translations in metres.
fn append_clip(
    mut doc: Value, mut bin: Vec<u8>, bindings: &[(usize, Option<Anchor>)],
    frames: &[Vec<Node>], times: &[Vec<f32>], path: &Path, motion: Value,
    root_positions_m: Option<&[Vec<f32>]>,
) {
    let clock = accessor(&mut doc, &mut bin, "SCALAR", times);
    let mut channels = Vec::new();
    let mut samplers = Vec::new();
    if let Some(positions) = root_positions_m {
        let idx = accessor(&mut doc,&mut bin,"VEC3",positions);
        channels.push(json!({"sampler":0,"target":{"node":0,"path":"translation"}}));
        samplers.push(json!({"input":clock,"output":idx,"interpolation":"LINEAR"}));
    }
    for (i, &(id, anchor)) in bindings.iter().enumerate() {
        if anchor.is_none() { continue; }
        let mut positions = Vec::new();
        let mut rotations = Vec::new();
        let mut last = frames[0][i].rotation;
        for frame in frames {
            let node = &frame[i];
            positions.push(node.translation.to_array().to_vec());
            let mut rotation = node.rotation;
            if last.dot(rotation) < 0.0 { rotation = -rotation; }
            rotations.push(rotation.to_array().to_vec());
            last = rotation;
        }
        for (attr, ty, values) in [("translation","VEC3",positions), ("rotation","VEC4",rotations)] {
            let idx = accessor(&mut doc, &mut bin, ty, &values);
            channels.push(json!({"sampler":samplers.len(),"target":{"node":id, "path":attr}}));
            samplers.push(json!({"input":clock,"output":idx,"interpolation":"LINEAR"}));
        }
    }
    doc["animations"].as_array_mut().unwrap().push(json!({
        "name":motion["name"], "channels":channels, "samplers":samplers, "extras":motion["extras"]
    }));
    doc["buffers"][0]["byteLength"] = json!(bin.len());
    save_glb(doc, &bin, path);
}

fn save_glb(doc: Value, bin: &[u8], path: &Path) {
    let mut header = serde_json::to_vec(&doc).unwrap();
    while header.len() % 4 != 0 { header.push(b' '); }
    let mut out = b"glTF".to_vec();
    out.extend(2u32.to_le_bytes());
    out.extend(((28 + header.len() + bin.len()) as u32).to_le_bytes());
    chunk(&mut out, b"JSON", &header);
    chunk(&mut out, b"BIN\0", bin);
    std::fs::write(path, out).unwrap();
}

// Keep the accepted geometry and takes intact in the source. In the trial,
// reuse a single generated resource for every occurrence of each gear.
fn trial(model: &uzor_3d::Assembly, src: &Path, dst: &Path, bore_mm: f64) {
    let data = std::fs::read(src).unwrap();
    let length = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
    let mut doc: Value = serde_json::from_slice(&data[20..20+length]).unwrap();
    let mut bin = data[28+length..].to_vec();
    for gear in &model.revision().design.parts {
        let profile = narrowed(gear.id, TRIAL_WIDTH);
        let mesh = uzor_3d::urx::gear_mesh(gear,&profile,bore_mm,7.95,0.45,360).unwrap();
        let positions: Vec<_> = mesh.vertices.iter().map(|v| v.pos.map(|x| x*0.02).to_vec()).collect();
        let normals: Vec<_> = mesh.vertices.iter().map(|v| v.normal.to_vec()).collect();
        let p = accessor(&mut doc,&mut bin,"VEC3",&positions);
        let n = accessor(&mut doc,&mut bin,"VEC3",&normals);
        let mut min = [f32::INFINITY;3];
        let mut max = [f32::NEG_INFINITY;3];
        for pos in &positions {
            for i in 0..3 {
                min[i] = min[i].min(pos[i]);
                max[i] = max[i].max(pos[i]);
            }
        }
        doc["accessors"][p]["min"] = json!(min);
        doc["accessors"][p]["max"] = json!(max);
        let view = doc["bufferViews"].as_array().unwrap().len();
        doc["bufferViews"].as_array_mut().unwrap().push(json!({
            "buffer":0, "byteOffset":bin.len(), "byteLength":mesh.indices.len()*4,
        }));
        for index in &mesh.indices { bin.extend(index.to_le_bytes()); }
        let indices = doc["accessors"].as_array().unwrap().len();
        doc["accessors"].as_array_mut().unwrap().push(json!({
            "bufferView":view,"componentType":5125,"type":"SCALAR","count":mesh.indices.len()
        }));
        let mut shared = None;
        for axis in model.revision().design.occurrences.iter().filter(|o| o.part == gear.id) {
            let name = format!("Gear {:03}",axis.id.occurrence);
            let node = doc["nodes"].as_array().unwrap().iter().position(|v| v["name"]==name).unwrap();
            let old = doc["nodes"][node]["mesh"].as_u64().unwrap() as usize;
            let material = doc["meshes"][old]["primitives"][0]["material"].clone();
            let id = *shared.get_or_insert_with(|| {
                let meshes = doc["meshes"].as_array_mut().unwrap();
                meshes.push(json!({"name":"Trial flank","primitives":[{
                    "attributes":{"POSITION":p,"NORMAL":n},"indices":indices,"material":material
                }],"extras":{"profile":profile,"scope":"display_only"}}));
                meshes.len()-1
            });
            assert_eq!(doc["meshes"][id]["primitives"][0]["material"],material);
            doc["nodes"][node]["mesh"] = json!(id);
        }
    }
    doc["buffers"][0]["byteLength"] = json!(bin.len());
    doc["asset"]["extras"] = json!({
        "angular_width_fraction":TRIAL_WIDTH,
        "bore_mm":bore_mm,
        "limits":"Experimental mesh. No rolling, axial fit, strength or print validation.",
    });
    save_glb(doc,&bin,dst);
}

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;

fn backdrop() -> Node {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut row = |y: f32, z: f32, normal: Vec3, color: [f32;4]| {
        let n = vertices.len() as u32;
        for x in [-18.0, 18.0] {
            vertices.push(VertexLit::new(Vec3::new(x, y, z), normal, color));
        }
        if n > 0 { indices.extend([n-2, n-1, n, n-1, n+1, n]); }
    };
    let base = [0.049,0.081,0.094,1.0];
    row(0.0, 8.0, Vec3::Y, base);
    for i in 0..=48 {
        let t = i as f32 / 48.0;
        let (s,c) = (t * std::f32::consts::FRAC_PI_2).sin_cos();
        let k = 1.0 - 0.62 * t;
        row(3.0 - 3.0*c, -1.3 - 3.0*s, Vec3::new(0.0,c,s), [base[0]*k,base[1]*k,base[2]*k,1.0]);
    }
    row(12.0, -4.3, Vec3::Z, [0.008,0.014,0.022,1.0]);
    Node::new_lit(Arc::new(MeshLit::new(vertices, indices)))
}

fn writer(path: &Path, frames: usize) -> png::Writer<BufWriter<std::fs::File>> {
    let out = BufWriter::new(std::fs::File::create(path).unwrap());
    let mut enc = png::Encoder::new(out, WIDTH, HEIGHT);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    if frames > 1 {
        enc.set_animated(frames as u32, 0).unwrap();
        enc.set_frame_delay(1, 25).unwrap();
    }
    enc.write_header().unwrap()
}

#[test]
#[ignore = "requires an external GLB, output directory and GPU"]
fn bind_edition_and_render_ideal_drive() {
    let dir = std::path::PathBuf::from(std::env::var_os("UZOR_3D_EVIDENCE").unwrap());
    let asset = std::path::PathBuf::from(std::env::var_os("UZOR_3D_SOURCE_GLB").unwrap());
    let bytes = std::fs::read(&asset).unwrap();
    let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let doc: Value = serde_json::from_slice(&bytes[20..20 + length]).unwrap();
    assert_eq!(doc["animations"].as_array().unwrap().len(), 3);
    assert_eq!(doc["nodes"][0]["name"], "Paperwing");
    assert_eq!(doc["nodes"][0]["scale"], json!([0.05,0.05,0.05]));
    let bindings: Vec<_> = doc["nodes"][0]["children"].as_array().unwrap().iter().map(|child| {
        let id = child.as_u64().unwrap() as usize;
        let node = &doc["nodes"][id];
        let mesh = node["mesh"].as_u64().unwrap() as usize;
        assert_eq!(doc["meshes"][mesh]["primitives"].as_array().unwrap().len(), 1);
        assert!(node.get("children").is_none());
        (id, bind(node["name"].as_str().unwrap()))
    }).collect();
    assert_eq!(bindings.len(), 138);
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default()
    })).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let mut rest = load_gltf(&device, &queue, &asset).unwrap();
    assert_eq!(rest.len(), bindings.len());
    for (node, &(id, _)) in rest.iter_mut().zip(&bindings) {
        node.translation *= 20.0;
        node.scale *= 20.0;
        let original: [f32;3] = serde_json::from_value(doc["nodes"][id]["translation"].clone()).unwrap();
        assert!(node.translation.distance(Vec3::from(original)) < 1e-5);
    }
    let model = build(5,32.0);
    let take = Train::new(&model, rig()).unwrap().simulate(loads(500)).unwrap();
    export("take.json", &take);
    let playback = Playback::new(&model, &take, 0.02).unwrap();
    let mut frames = Vec::new();
    let mut times = Vec::new();
    for (i, pose) in take.samples.iter().enumerate() {
        times.push(vec![(f64::from(pose.step) * take.loads.pulse.dt_s) as f32]);
        let frame = rest.iter().zip(&bindings).map(|(node, &(_, anchor))| match anchor {
            None => node.clone(),
            Some(a) => playback.place(node, a, i).unwrap(),
        }).collect::<Vec<_>>();
        let endpoint = frame[bindings.iter().position(|&(id, _)| id == 136).unwrap()].translation;
        let [x,y] = pose.links.rocker_pin_mm;
        assert!(endpoint.distance(Vec3::new(x as f32 * 0.02, y as f32 * 0.02, 0.831)) < 2e-6);
        frames.push(frame);
    }
    let glb = dir.join("Paperwing-ideal.glb");
    assert_ne!(asset, glb);
    append_clip(doc, bytes[28 + length..].to_vec(), &bindings, &frames, &times, &glb, json!({
        "name":"Ideal drive - 80 ms torque pulse",
        "extras":{"source":"take.json","scope":"ideal_meshes_without_surface_contact"}
    }),None);
    assert_eq!(load_gltf(&device, &queue, &glb).unwrap().len(), 138);
    let candidate = dir.join("Paperwing-trial.glb");
    trial(&model,&glb,&candidate,7.0);
    assert_eq!(load_gltf(&device,&queue,&candidate).unwrap().len(),138);

    let size = (WIDTH, HEIGHT);
    let mut engine = Renderer3D::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, size, 1024);
    engine.set_sample_count(&device, 4);
    engine.set_ssao_strength(0.28);
    engine.set_ssao_radius_px(10.0);
    engine.set_ssao_max_delta(0.4);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None, size: wgpu::Extent3d { width: WIDTH, height: HEIGHT, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm, view_formats: &[],
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    });
    let target = Texture3D {
        view: texture.create_view(&Default::default()), texture, width: WIDTH, height: HEIGHT,
        sampler: device.create_sampler(&Default::default()),
    };
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None, size: u64::from(WIDTH*HEIGHT*4), mapped_at_creation: false,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
    });
    let mut movie = writer(&dir.join("drive.apng"), frames.len().div_ceil(2));
    let mut scene = Scene3D::new();
    scene.clear_color = [0.063,0.112,0.143,1.0];
    scene.ambient = [0.26,0.26,0.28];
    scene.push_light(Light::directional(Vec3::new(0.55,-1.0,-0.65),[1.0,0.95,0.84],3.05));
    scene.push_light(Light::directional(Vec3::new(-0.88,-0.52,0.85),[0.64,0.86,1.0],2.2));
    scene.push_light(Light::directional(Vec3::new(-0.36,0.13,-1.0),[0.87,0.93,1.0],0.84));
    let floor = backdrop();
    let mut camera = PerspectiveCamera::new(
        Vec3::new(3.2,3.2,9.3), Vec3::new(-0.08,1.72,0.0), WIDTH as f32 / HEIGHT as f32,
    );
    camera.fov_y = 0.428;
    let mut peak_ndc = 0.0_f32;
    for (i, frame) in frames.iter().enumerate().step_by(2) {
        for node in frame {
            let NodeMesh::Pbr(mesh, _) = &node.geometry else { panic!() };
            let mvp = camera.view_proj() * node.model_matrix();
            for v in &mesh.vertices {
                let p = mvp.project_point3(Vec3::from(v.pos));
                peak_ndc = peak_ndc.max(p.x.abs()).max(p.y.abs());
            }
        }
        scene.nodes.clone_from(frame);
        scene.push(floor.clone());
        let mut encoder = device.create_command_encoder(&Default::default());
        engine.render_to_texture(&device, &queue, &mut encoder, &target, &camera, &scene);
        encoder.copy_texture_to_buffer(target.texture.as_image_copy(), wgpu::TexelCopyBufferInfo {
            buffer: &buffer, layout: wgpu::TexelCopyBufferLayout {
                offset: 0, bytes_per_row: Some(4*WIDTH), rows_per_image: Some(HEIGHT),
            },
        }, target.texture.size());
        let id = queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        slice.map_async(wgpu::MapMode::Read, move |r| send.send(r).unwrap());
        device.poll(wgpu::PollType::Wait {
            submission_index: Some(id), timeout: Some(std::time::Duration::from_secs(30)),
        }).unwrap();
        receive.recv().unwrap().unwrap();
        {
            let data = slice.get_mapped_range();
            movie.write_image_data(&data).unwrap();
            if i == 30 {
                let mut still = writer(&dir.join("drive.png"), 1);
                still.write_image_data(&data).unwrap();
                still.finish().unwrap();
            }
        }
        buffer.unmap();
    }
    movie.finish().unwrap();
    export("scene.json", &json!({
        "adapter":adapter.get_info().name, "renderer":"uzor-urx-3d",
        "asset_nodes":bindings.len(), "bound":bindings.iter().filter(|b| b.1.is_some()).count(),
        "frames":frames.len(), "preview_fps":25, "preview_speed":0.5, "peak_ndc":peak_ndc,
        "load":"ideal torque pulse", "tooth_contact":false, "floor_contact":false
    }));
    assert!(peak_ndc < 0.95, "insufficient framing margin: {peak_ndc}");
}
