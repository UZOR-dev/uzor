//! Offscreen resolve for opaque URX colour frames. PBR and textured scenes
//! can take the single-sample path even when MSAA was requested. Render URX
//! at an integer multiple of output resolution, then integrate the samples
//! on the GPU. Keep picking / ID passes entirely separate.

use crate::Error;
use uzor_urx_3d::Texture3D;
use wgpu::{Device, TextureFormat, TextureUsages};

pub struct Capture {
    input: Texture3D,
    output: wgpu::Texture,
    pipeline: wgpu::ComputePipeline,
    group: wgpu::BindGroup,
}

impl Capture {
    pub fn new(device: &Device, [w,h]: [u32;2], factor: u32) -> Result<Self, Error> {
        let limit = device.limits().max_texture_dimension_2d;
        if !(1..=4).contains(&factor) || w == 0 || h == 0 || w.max(h) > limit/factor {
            return Err(Error::InvalidProjection);
        }
        let texture = |label, width, height, usage| device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label), size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm, view_formats: &[], usage,
        });
        let (width,height) = (w*factor,h*factor);
        let source = texture("URX supersampled colour",width,height,
            TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING);
        let input = Texture3D {
            view: source.create_view(&Default::default()), texture: source, width, height,
            sampler: device.create_sampler(&Default::default()),
        };
        let output = texture("URX resolved colour",w,h,TextureUsages::STORAGE_BINDING
            | TextureUsages::COPY_SRC | TextureUsages::TEXTURE_BINDING);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("URX display gamma resolve"),
            source: wgpu::ShaderSource::Wgsl(include_str!("resolve.wgsl").into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None, layout: None, module: &shader, entry_point: Some("main"),
            compilation_options: Default::default(), cache: None,
        });
        let view = output.create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None, layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&input.view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
            ],
        });
        Ok(Self { input, output, pipeline, group })
    }

    /// Render to this target using URX Rgba8Unorm and display gamma 2.2.
    pub fn target(&self) -> &Texture3D { &self.input }

    /// Encode after URX rendering, before copying or sampling the result.
    pub fn resolve(&self, encoder: &mut wgpu::CommandEncoder) -> &wgpu::Texture {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.dispatch_workgroups(self.output.width().div_ceil(8), self.output.height().div_ceil(8), 1);
        &self.output
    }
}
