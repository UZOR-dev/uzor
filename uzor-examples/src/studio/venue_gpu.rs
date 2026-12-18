//! Headless Studio shot. URX owns the HDR scene, shadow pass, IBL, SSAO and
//! bloom. One cached device serves all shots. Only the resolved RGBA frame
//! crosses back to Studio, in top-to-bottom order.
use super::cinder::{World, Kind};
use std::f32::consts::TAU;
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::Duration;
use uzor_urx_3d::{
    Light, Mat3, Mesh, MeshPbr, Node, PbrMaterial, PerspectiveCamera, Quat,
    Renderer3D, Scene3D, Texture3D, Vec3, Vertex, VertexPbr,
};

// The URX composite pass already encodes gamma after its ACES curve.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
static GPU: OnceLock<Result<Mutex<Stage>,String>> = OnceLock::new();

pub(super) fn render(world:&World, w:u32, h:u32) -> Result<Vec<u8>,String> {
    let limits = wgpu::Limits::default();
    let row = w.saturating_mul(4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let bytes = row as u64 * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as u64;
    if w==0 || h==0 || w.max(h)>limits.max_texture_dimension_2d ||
        bytes.saturating_mul(h as u64)>limits.max_buffer_size {
        return Err(format!("invalid URX frame size {w}x{h}"));
    }
    let eye = Vec3::from_array(world.eye);
    let target = Vec3::from_array(world.target);
    let forward = (target-eye).normalize_or_zero();
    if forward==Vec3::ZERO || !world.focal.is_finite() || world.focal<=0. || !world.grain.is_finite() {
        return Err("invalid Studio perspective or grain".into());
    }
    let mut camera = PerspectiveCamera::new(eye,target,w as f32/h as f32);
    camera.fov_y = 2.*(0.5/world.focal).atan();
    camera.z_near = 0.035;
    if forward.y.abs()>0.9999 { camera.up = Vec3::Z; }
    let state = GPU.get_or_init(|| Stage::new(w,h).map(Mutex::new));
    let mut stage = state.as_ref().map_err(Clone::clone)?.lock()
        .map_err(|_|"URX render lock poisoned".to_string())?;
    stage.frame(world,&camera,w,h)
}

struct Shape {
    solid: Arc<MeshPbr>,
    bulb: Arc<Mesh>,
}

impl Shape {
    fn new(mesh:MeshPbr) -> Self {
        let v = mesh.vertices.iter().map(|p| Vertex::new(Vec3::from_array(p.pos),[1.;4])).collect();
        Self {bulb:Arc::new(Mesh::new(v,mesh.indices.clone())),solid:Arc::new(mesh)}
    }
}

fn quad(indices:&mut Vec<u32>, a:u32, stride:u32) {
    indices.extend_from_slice(&[a,a+1,a+stride+1,a,a+stride+1,a+stride]);
}

// Corners of a box inset by a constant radius, projected back onto the
// rounded hull. A short bevel gives a catchlight even on near-black panels.
fn block(dim:Vec3) -> MeshPbr {
    let mut vertices = Vec::with_capacity(96);
    let mut indices = Vec::with_capacity(324);
    let bevel = 0.058;
    let core = dim-Vec3::splat(bevel);
    for (n,u) in [(Vec3::Z,Vec3::X),(-Vec3::Z,-Vec3::X),(Vec3::X,-Vec3::Z),
                  (-Vec3::X,Vec3::Z),(Vec3::Y,Vec3::X),(-Vec3::Y,Vec3::X)] {
        let v = n.cross(u);
        let half_u = u.dot(dim).abs();
        let half_v = v.dot(dim).abs();
        let base = vertices.len() as u32;
        for (j,y) in [-half_v,-half_v+bevel,half_v-bevel,half_v].into_iter().enumerate() {
            for (i,x) in [-half_u,-half_u+bevel,half_u-bevel,half_u].into_iter().enumerate() {
                let p = n*dim+x*u+y*v;
                let inner = p.clamp(-core,core);
                let normal = (p-inner).normalize();
                let tangent = (u-normal*u.dot(normal)).normalize();
                let tex = [0.5*(x+half_u),0.5*(y+half_v)];
                vertices.push(VertexPbr::new(inner+bevel*normal,normal,tangent.extend(1.).to_array(),tex));
                if i<3 && j<3 { quad(&mut indices,base+(4*j+i) as u32,4); }
            }
        }
    }
    MeshPbr::new(vertices,indices)
}

// Seam-duplicated lathe profile, including both end caps. The profile runs
// top to bottom so the cross product of the two tangents faces outwards.
fn barrel(half:f32) -> MeshPbr {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let r = 0.055*half.min(1.);
    let rings = [
        (0.,half,0.,1.), (1.-r,half,0.,1.), (1.-r*0.29,half-r*0.29,1.,1.),
        (1.,half-r,1.,0.), (1.,-half+r,1.,0.), (1.-r*0.29,-half+r*0.29,1.,-1.),
        (1.-r,-half,0.,-1.), (0.,-half,0.,-1.),
    ];
    const SIDES:u32 = 48;
    for (j,(radius,y,out,up)) in rings.into_iter().enumerate() {
        for i in 0..=SIDES {
            let u = i as f32/SIDES as f32;
            let (s,c) = (TAU*u).sin_cos();
            let radial = Vec3::new(c,0.,s);
            let point = radius*radial+Vec3::Y*y;
            let normal = out*radial+Vec3::Y*up;
            let (tangent,uv) = if out==0. {
                ([1.,0.,0.,1.],[point.x*0.5+0.5,0.5-point.z*up*0.5])
            } else {
                ([-s,0.,c,1.],[u*3.,(half-y)*0.5])
            };
            vertices.push(VertexPbr::new(point,normal,tangent,uv));
            if i<SIDES && j+1<rings.len() {
                quad(&mut indices,j as u32*(SIDES+1)+i,SIDES+1);
            }
        }
    }
    MeshPbr::new(vertices,indices)
}

struct Library {
    boxes: Vec<(Vec3,Shape)>,
    barrels: Vec<(f32,Shape)>,
    sphere: Shape,
    finishes: [PbrMaterial;13],
}

impl Library {
    fn new(device:&wgpu::Device,queue:&wgpu::Queue) -> Self {
        // Reuse a few representative aspect ratios. The final node scale is
        // exact, and an elongated guard rail keeps tight corners and correct UVs.
        let boxes:Vec<(Vec3,Shape)> = [[1.,1.,1.],[3.,1.,1.],[10.,1.,1.],[4.,4.,1.],[10.,3.,1.],[15.,10.,1.]]
            .map(|v| {let dim=Vec3::from_array(v); (dim,Shape::new(block(dim)))}).into();
        let barrels:Vec<(f32,Shape)> = [0.18,1.,4.].map(|y| (y,Shape::new(barrel(y)))).into();
        let mut sphere = MeshPbr::sphere_pbr(1.,24,36);
        // URX's latitude-first sphere indices are inward-facing; use CCW
        // exterior triangles in both the depth-only and material passes.
        for tri in sphere.indices.chunks_exact_mut(3) { tri.swap(1,2); }
        let finishes = std::array::from_fn(|i| finish(device,queue,i as u8));
        Self {boxes,barrels,sphere:Shape::new(sphere),finishes}
    }

    fn scene(&self, world:&World, scene:&mut Scene3D) {
        scene.nodes.clear();
        scene.lights.clear();
        scene.clear_color = world.sky.map(|c|{
            let [r,g,b]=c.map(|v|(v as f32/255.).powf(2.2));
            [r,g,b,1.]
        }).unwrap_or([0.0024,0.0038,0.0071,1.]);
        if let Some(sky)=world.sky{
            // A set's ambient follows its sky. Raking rear lights should
            // separate silhouettes without mirroring a white bar on the floor.
            let tint=sky.map(|x|x as f32/255.);
            let day=(tint[0]*0.26+tint[1]*0.60+tint[2]*0.14).clamp(0.,1.);
            let side=if tint[0]>tint[2]{-1.}else{1.};
            scene.ambient=tint.map(|c|0.084+c*0.136);
            let key=Vec3::new(side*(0.6+day*0.4),-1.,-0.65-day*0.46);
            scene.push_light(Light::directional(key,[1.,0.825+0.12*day,0.717+0.21*day],2.42+day*0.54));
            let edge=tint.map(|c|0.51+c*0.44);
            scene.push_light(Light::directional(Vec3::new(-side,-0.81,0.34),edge,1.34));
            scene.push_light(Light::directional(Vec3::new(-0.2*side,0.14,-0.91),
                [0.42+day*0.3,0.45,0.57],0.49));
        }else{
        scene.ambient = [0.048,0.065,0.094];
        // Key, cold separation from the rear and a long amber edge source.
        scene.push_light(Light::directional(Vec3::new(0.64,-1.,-0.54),[1.,0.88,0.71],3.08));
        scene.push_light(Light::directional(Vec3::new(-0.56,-0.43,0.92),[0.35,0.63,1.],2.42));
        scene.push_light(Light::directional(Vec3::new(-0.91,0.18,-0.25),[1.,0.38,0.093],1.22));
        }
        let mut practicals:Vec<(f32,Vec3,[f32;3])> = Vec::new();
        for part in &world.parts {
            let center = Vec3::from_array(part.center);
            let mut columns = part.basis.map(Vec3::from_array);
            if part.kind==Kind::Box {
                // Reflections of a centred primitive are redundant. Permute
                // only the box axes, never the cylinder's longitudinal axis.
                columns.sort_by(|a,b| b.length_squared().total_cmp(&a.length_squared()));
            }
            let [x,y,z] = columns;
            let mut size = Vec3::new(x.length(),y.length(),z.length());
            if !center.is_finite() || !size.is_finite() || size.min_element()<1e-6 { continue; }
            let radius = size.max_element();
            let right = x/size.x;
            let up = y/size.y;
            let back = right.cross(up).normalize_or_zero();
            if back==Vec3::ZERO { continue; }
            let rotation = Quat::from_mat3(&Mat3::from_cols(up.cross(back),up,back)).normalize();
            let shape = match part.kind {
                Kind::Box => {
                    let a = size.x/size.z;
                    let b = size.y/size.z;
                    let index = if b>6. {5} else if b>2.1 {if a>7. {4} else {3}}
                        else if a>6. {2} else if a>1.8 {1} else {0};
                    let (dim,shape) = &self.boxes[index];
                    size /= *dim;
                    shape
                }
                Kind::Cylinder => {
                    let ratio = size.y/size.x;
                    let (height,shape) = &self.barrels[if ratio<0.44 {0} else if ratio>2.3 {2} else {1}];
                    size.y /= *height;
                    shape
                }
                Kind::Sphere => &self.sphere,
            };
            let mut rgb = part.tint.map(|v| (v as f32/255.).powf(2.2));
            let node = if part.surface==4 {
                let power = radius*rgb[0].max(rgb[1]).max(rgb[2]);
                if power>0.015 { practicals.push((power,center,rgb)); }
                rgb = rgb.map(|c| c*4.3);
                Node::new(shape.bulb.clone())
            } else {
                // The safety enamel gets its yellow from the atlas. Steel
                // retains a small specular floor even on blackened parts.
                if part.surface==3 { rgb=[1.;3]; }
                if part.surface==1 { rgb=rgb.map(|c| 0.055+c*0.91); }
                let ground=world.sky.is_some() && part.kind==Kind::Box &&
                    part.basis[1][1].abs()<0.31 && part.basis[0][0].abs()>2.9 &&
                    part.basis[2][2].abs()>1.4 && matches!(part.surface,0|1|2|6|8|10);
                let mat = self.finishes.get(if ground{12}else{part.surface as usize}).unwrap_or(&self.finishes[0]);
                Node::new_pbr(shape.solid.clone(),mat.clone())
            };
            scene.push(node.with_scale(size).with_rotation(rotation).with_translation(center)
                .with_tint([rgb[0],rgb[1],rgb[2],1.]));
        }
        practicals.sort_by(|a,b| b.0.total_cmp(&a.0));
        for (power,pos,color) in practicals.into_iter().take(3) {
            scene.push_light(Light::point(pos,color,4.7,(1.25+3.2*power).min(4.8)));
        }
    }
}

// Tileable albedo and tangent-space relief. The regular Texture3D loader
// stores sRGB, so encode the normal samples for hardware linear decoding too.
fn finish(device:&wgpu::Device,queue:&wgpu::Queue,id:u8) -> PbrMaterial {
    const N:usize = 128;
    let mut albedo = Vec::with_capacity(N*N*4);
    let mut normal = Vec::with_capacity(N*N*4);
    let mut height = vec![0.;N*N];
    let mut seed = 0x9fe5_ffffu32;
    let mut random = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed>>8) as f32/16777216.-0.5
    };
    for y in 0..N {
        let line = random();
        for x in 0..N {
            let grit = random();
            let scuff = if random()>0.488 {0.72} else {1.};
            let mut hue = [1.;3];
            let (level,relief) = match id {
                1 => {
                    let brush = line*0.86+grit*0.23;
                    ((0.91+brush*0.14)*scuff,brush*0.116)
                }
                2 => ((0.95+grit*0.08)*scuff,grit*0.083),
                3 => {
                    let phase = (x+y)%N;
                    hue = if phase<N/2 {[1.,0.704,0.072]} else {[0.086,0.092,0.107]};
                    ((0.98+grit*0.10)*scuff,if phase<N/2 {0.15} else {0.})
                }
                5 => {
                    let a = ((x+y)%16) as i32;
                    let b = ((x+N-y)%16) as i32;
                    let edge = (a-8).abs().min((b-8).abs()) as f32;
                    let ridge = (1.-edge/2.5).clamp(0.,1.);
                    (0.18+0.82*ridge+grit*0.063,ridge*0.79)
                }
                6 => {
                    let tread = if (x+y)%16<4 {0.24} else {0.};
                    (0.78+tread+grit*0.093,tread*0.68)
                }
                7 => {
                    let u=x as f32/N as f32*std::f32::consts::TAU;
                    let v=y as f32/N as f32*std::f32::consts::TAU;
                    let wood=(v*17.+u.sin()*1.8+(u+v*2.).cos()).sin();
                    (0.88+0.105*wood+0.07*line,wood*0.113+grit*0.039)
                }
                8 => (0.987+grit*0.014,grit*0.012),
                9 => (0.92+line*0.12,line*0.16+grit*0.028),
                10 => (0.996+grit*0.004,grit*0.004),
                11 => {
                    let warp=((x+y)%8) as f32;
                    let weft=((N+x-y)%8) as f32;
                    let braid=(warp.min(8.-warp)*weft.min(8.-weft))*0.0625;
                    (0.78+0.18*braid+grit*0.051,braid*0.53+grit*0.095)
                }
                _ => (0.945+grit*0.071,grit*0.036),
            };
            height[y*N+x] = relief;
            albedo.extend(hue.map(|c| (c*level*255.) as u8));
            albedo.push(255);
        }
    }
    for y in 0..N {
        for x in 0..N {
            let du = height[y*N+(x+N-1)%N]-height[y*N+(x+1)%N];
            let dv = height[((y+N-1)%N)*N+x]-height[((y+1)%N)*N+x];
            let n = Vec3::new(du,dv,1.).normalize();
            normal.extend(n.to_array().map(|c| {
                let v = c*0.5+0.5;
                let s = if v<=0.0031308 {12.92*v} else {1.055*v.powf(1./2.4)-0.055};
                (s*255.).round() as u8
            }));
            normal.push(255);
        }
    }
    let upload = |data:&[u8]| Arc::new(Texture3D::from_rgba8_mipped(device,queue,N as u32,N as u32,data));
    let (metal,rough,ambient) = match id {
        1 => (0.77,0.30,0.56),
        2 => (0.22,0.39,0.41),
        3 => (0.10,0.54,0.38),
        5 => (0.63,0.51,0.40),
        6 => (0.02,0.83,0.24),
        7 => (0.02,0.59,0.49),
        8 => (0.04,0.27,0.61),
        9 => (0.83,0.29,0.69),
        10 => (0.14,0.17,0.55),
        11 => (0.01,0.89,0.52),
        12 => (0.0,0.97,0.44),
        _ => (0.04,0.72,0.35),
    };
    PbrMaterial::new(upload(&albedo)).with_normal_map(upload(&normal))
        .with_metalness(metal).with_roughness(rough).with_ao(ambient)
}

// URX multisampling applies to untextured scenes. Follow high-contrast
// contours in the resolved PBR image and leave flat regions at full detail.
const FINISH:&str = r#"
@group(0) @binding(0) var frame: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;
@group(0) @binding(2) var<uniform> settings: vec4<f32>;

@vertex
fn vs(@builtin(vertex_index) i:u32) -> @builtin(position) vec4<f32> {
    let v = vec2<f32>(f32((i<<1u)&2u), f32(i&2u));
    return vec4<f32>(2.0*v-1.0,0.0,1.0);
}

fn tex(uv:vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(frame,linear_sampler,uv,0.0).rgb;
}

fn luma(c:vec3<f32>) -> f32 {
    return dot(c,vec3<f32>(0.299,0.587,0.114));
}

@fragment
fn fs(@builtin(position) pos:vec4<f32>) -> @location(0) vec4<f32> {
    let px = 1.0/vec2<f32>(textureDimensions(frame,0));
    let uv = pos.xy*px;
    let a = luma(tex(uv+px*vec2<f32>(-1.0,-1.0)));
    let b = luma(tex(uv+px*vec2<f32>( 1.0,-1.0)));
    let c = luma(tex(uv+px*vec2<f32>(-1.0, 1.0)));
    let d = luma(tex(uv+px*vec2<f32>( 1.0, 1.0)));
    let mid = tex(uv);
    let lo = min(min(a,b),min(c,d));
    let hi = max(max(a,b),max(c,d));
    let dir = vec2<f32>((c+d)-(a+b),(a+c)-(b+d));
    let slope = px*dir/(max(abs(dir.x),abs(dir.y))+0.03125);
    let near_pair = 0.5*(tex(uv+0.56*slope)+tex(uv-0.56*slope));
    let wide_pair = 0.5*near_pair+0.25*(tex(uv+1.42*slope)+tex(uv-1.42*slope));
    let lum = luma(wide_pair);
    let smoothed = select(wide_pair,near_pair,lum<lo || lum>hi);
    let color = mix(mid,smoothed,0.79*smoothstep(0.048,0.25,hi-lo));
    let delta = uv-vec2<f32>(0.5);
    let vignette = 1.0-0.31*dot(delta,delta);
    let grain = fract(52.982 * fract(dot(pos.xy,vec2<f32>(0.06711056,0.00583715))))-0.5;
    let rgb = color*vignette+vec3<f32>(grain*0.044*settings.x);
    return vec4<f32>(rgb,1.0);
}
"#;

fn finish_pipeline(device:&wgpu::Device) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label:Some("Studio contour AA"), source:wgpu::ShaderSource::Wgsl(FINISH.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label:Some("Studio resolve"), layout:None,
        vertex:wgpu::VertexState {
            module:&module, entry_point:Some("vs"), buffers:&[], compilation_options:Default::default(),
        },
        fragment:Some(wgpu::FragmentState {
            module:&module, entry_point:Some("fs"), compilation_options:Default::default(),
            targets:&[Some(wgpu::ColorTargetState {format:FORMAT,blend:None,write_mask:wgpu::ColorWrites::ALL})],
        }),
        primitive:Default::default(), depth_stencil:None, multisample:Default::default(),
        multiview_mask:None, cache:None,
    })
}

struct Targets {
    scene: Texture3D,
    output: wgpu::Texture,
    view: wgpu::TextureView,
    settings: wgpu::Buffer,
    resolve: wgpu::BindGroup,
    readback: wgpu::Buffer,
    stride: u32,
}

impl Targets {
    fn new(device:&wgpu::Device,pipeline:&wgpu::RenderPipeline,w:u32,h:u32) -> Self {
        let texture = |label,usage| device.create_texture(&wgpu::TextureDescriptor {
            label:Some(label),size:wgpu::Extent3d {width:w,height:h,depth_or_array_layers:1},
            mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,format:FORMAT,
            usage:wgpu::TextureUsages::RENDER_ATTACHMENT | usage, view_formats:&[],
        });
        let source = texture("Studio URX color",wgpu::TextureUsages::TEXTURE_BINDING);
        let scene = Texture3D {
            view:source.create_view(&Default::default()),texture:source,width:w,height:h,
            sampler:device.create_sampler(&wgpu::SamplerDescriptor {
                label:Some("Studio AA"), mag_filter:wgpu::FilterMode::Linear,
                min_filter:wgpu::FilterMode::Linear, ..Default::default()
            }),
        };
        let output = texture("Studio RGBA",wgpu::TextureUsages::COPY_SRC);
        let view = output.create_view(&Default::default());
        let settings = device.create_buffer(&wgpu::BufferDescriptor {
            label:Some("Studio finish controls"), size:16, mapped_at_creation:false,
            usage:wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let resolve = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label:Some("Studio AA inputs"),layout:&pipeline.get_bind_group_layout(0),
            entries:&[
                wgpu::BindGroupEntry {binding:0,resource:wgpu::BindingResource::TextureView(&scene.view)},
                wgpu::BindGroupEntry {binding:1,resource:wgpu::BindingResource::Sampler(&scene.sampler)},
                wgpu::BindGroupEntry {binding:2,resource:settings.as_entire_binding()},
            ],
        });
        let stride = (4*w).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label:Some("Studio URX readback"), size:u64::from(stride)*u64::from(h), mapped_at_creation:false,
            usage:wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        });
        Self {scene,output,view,settings,resolve,readback,stride}
    }

    fn finish(&self,encoder:&mut wgpu::CommandEncoder,pipeline:&wgpu::RenderPipeline) {
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label:Some("Studio resolve"),
                color_attachments:&[Some(wgpu::RenderPassColorAttachment {
                    view:&self.view,resolve_target:None,depth_slice:None,
                    ops:wgpu::Operations {load:wgpu::LoadOp::Clear(wgpu::Color::BLACK),store:wgpu::StoreOp::Store},
                })],
                depth_stencil_attachment:None,occlusion_query_set:None,timestamp_writes:None,multiview_mask:None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0,&self.resolve,&[]);
            pass.draw(0..3,0..1);
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture:&self.output,mip_level:0,origin:wgpu::Origin3d::ZERO,aspect:wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer:&self.readback,layout:wgpu::TexelCopyBufferLayout {
                    offset:0,bytes_per_row:Some(self.stride),rows_per_image:Some(self.scene.height),
                },
            },
            self.output.size(),
        );
    }

    fn pixels(&self,device:&wgpu::Device,index:wgpu::SubmissionIndex) -> Result<Vec<u8>,String> {
        let slice = self.readback.slice(..);
        let (send,recv) = mpsc::sync_channel(1);
        slice.map_async(wgpu::MapMode::Read,move |r| { let _ = send.send(r); });
        if let Err(e) = device.poll(wgpu::PollType::Wait {
            submission_index:Some(index),timeout:Some(Duration::from_secs(15)),
        }) {
            self.readback.unmap();
            return Err(format!("URX frame submission: {e:?}"));
        }
        let mapped = recv.recv_timeout(Duration::from_secs(1));
        match mapped {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(format!("URX readback map: {e}")),
            Err(e) => {
                self.readback.unmap();
                return Err(format!("URX map callback: {e}"));
            }
        }
        let row = self.scene.width as usize*4;
        let mut pixels = Vec::with_capacity(row*self.scene.height as usize);
        {
            let raw = slice.get_mapped_range();
            if row==self.stride as usize {
                pixels.extend_from_slice(&raw);
            } else {
                for src in raw.chunks_exact(self.stride as usize) {
                    pixels.extend_from_slice(&src[..row]);
                }
            }
        }
        self.readback.unmap();
        Ok(pixels)
    }
}

struct Stage {
    device: wgpu::Device,
    queue: wgpu::Queue,
    engine: Renderer3D,
    library: Library,
    scene: Scene3D,
    resolve: wgpu::RenderPipeline,
    targets: Targets,
}

// wgpu 29 scopes must be popped in the reverse order on the same thread.
fn checked<T>(device:&wgpu::Device,label:&str,work:impl FnOnce()->T) -> Result<T,String> {
    let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let value = work();
    let errors = [pollster::block_on(validation.pop()),pollster::block_on(internal.pop()),pollster::block_on(oom.pop())];
    if let Some(error) = errors.into_iter().flatten().next() {
        return Err(format!("URX {label}: {error}"));
    }
    Ok(value)
}

impl Stage {
    fn new(w:u32,h:u32) -> Result<Self,String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface:None,force_fallback_adapter:false,power_preference:wgpu::PowerPreference::HighPerformance,
        })).map_err(|e|format!("URX headless adapter: {e}"))?;
        let info = adapter.get_info();
        if std::env::var_os("UZOR_STUDIO_GPU_TRACE").is_some() {
            eprintln!("Studio URX {} {:?} {:?} {w}x{h}",info.name,info.backend,info.device_type);
        }
        let (device,queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label:Some("Studio URX"),required_features:wgpu::Features::empty(),
            required_limits:wgpu::Limits::default(), memory_hints:wgpu::MemoryHints::default(),
            trace:wgpu::Trace::Off, experimental_features:wgpu::ExperimentalFeatures::default(),
        })).map_err(|e|format!("URX device {}: {e}",info.name))?;
        let mut engine = checked(&device,"renderer creation",|| Renderer3D::new(&device,&queue,FORMAT,(w,h),512))?;
        engine.set_bloom_threshold(1.05);
        engine.set_bloom_strength(0.20);
        engine.set_ssao_strength(0.78);
        engine.set_ssao_max_delta(0.54);
        let resolve = checked(&device,"resolve shader",||finish_pipeline(&device))?;
        let targets = checked(&device,"targets",||Targets::new(&device,&resolve,w,h))?;
        let library = checked(&device,"materials",||Library::new(&device,&queue))?;
        Ok(Self {device,queue,engine,library,scene:Scene3D::new(),resolve,targets})
    }

    fn frame(&mut self,world:&World,camera:&PerspectiveCamera,w:u32,h:u32) -> Result<Vec<u8>,String> {
        let Self {device,queue,engine,library,scene,resolve,targets} = self;
        if (targets.scene.width,targets.scene.height)!=(w,h) {
            *targets = checked(device,"resize",|| Targets::new(device,resolve,w,h))?;
        }
        library.scene(world,scene);
        engine.set_bloom_strength(if world.sky.is_some(){0.117}else{0.20});
        engine.set_ssao_radius_px((h as f32*0.012).clamp(3.,20.));
        let index = checked(device,"frame",|| {
            queue.write_buffer(&targets.settings,0,&world.grain.clamp(0.,1.).to_le_bytes());
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label:Some("Studio URX frame"),
            });
            engine.render_to_texture(device,queue,&mut encoder,&targets.scene,camera,scene);
            targets.finish(&mut encoder,resolve);
            queue.submit(Some(encoder.finish()))
        })?;
        targets.pixels(device,index)
    }
}
