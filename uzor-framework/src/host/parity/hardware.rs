//! URX hardware companion. Both renderers consume the same immutable scene.
use crate::{automation::block_on,host::native::capture_screenshot_texture};
use serde_json::{Value,json};
use uzor_render_hub::{GpuDevicePool,NativeUrxRenderer,UrxViewport,wgpu};
use uzor_render_urx::{UrxRenderContext,offscreen};

const FORMAT:wgpu::TextureFormat=wgpu::TextureFormat::Rgba8Unorm;

pub(super) struct Hardware {
    pub metadata:Value,
    device:wgpu::Device,
    queue:wgpu::Queue,
    renderer:NativeUrxRenderer,
}

impl Hardware {
    pub fn open(fallback:bool)->Result<Self,String> {
        std::panic::catch_unwind(|| Self::new(fallback)).map_err(|_|"GPU initialization failed")?
    }

    fn new(fallback:bool)->Result<Self,String> {
        let pool=GpuDevicePool::new();
        let adapter=block_on(pool.instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference:wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter:fallback,
            compatible_surface:None,
        })).map_err(|e|format!("no URX adapter (fallback={fallback}): {e}"))?;
        let info=adapter.get_info();
        if fallback || !matches!(info.device_type,wgpu::DeviceType::DiscreteGpu|wgpu::DeviceType::IntegratedGpu) {
            return Err(format!("hardware required, adapter {} is {:?} (fallback={fallback})",info.name,info.device_type));
        }
        let (device,queue)=block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label:Some("URX parity capture"),..Default::default()
        })).map_err(|e|format!("URX device unavailable: {e}"))?;
        let renderer=NativeUrxRenderer::with_sample_count(device.clone(),queue.clone(),FORMAT,1);
        let metadata=json!({"status":"hardware","backend":"urx-wgpu","source":"offscreen",
            "adapter":info.name,"driver":info.driver,"driver_info":info.driver_info,
            "device_type":format!("{:?}",info.device_type),"api":format!("{:?}",info.backend),
            "fallback":false,"format":"RGBA8Unorm","sample_count":1,"alpha":"straight","color_space":"sRGB"});
        Ok(Self{metadata,device,queue,renderer})
    }

    pub fn draw(&mut self,ctx:&UrxRenderContext)->Result<Vec<u8>,String> {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(||self.render(ctx)))
            .map_err(|_|"hardware URX capture failed")?
    }

    fn render(&mut self,ctx:&UrxRenderContext)->Result<Vec<u8>,String> {
        let (width,height)=ctx.size();
        let texture=self.device.create_texture(&wgpu::TextureDescriptor {
            label:Some("URX parity frame"),
            size:wgpu::Extent3d{width,height,depth_or_array_layers:1},
            mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2,
            format:FORMAT,usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::COPY_SRC,
            view_formats:&[],
        });
        let view=texture.create_view(&Default::default());
        let mut encoder=self.device.create_command_encoder(&Default::default());
        self.renderer.render_into_encoder(ctx.scene(),&mut encoder,&view,UrxViewport{width,height})
            .map_err(|e|format!("hardware URX draw failed: {e:?}"))?;
        self.queue.submit(Some(encoder.finish()));
        let (mut bytes,w,h)=capture_screenshot_texture(&self.device,&self.queue,&texture,None)
            .ok_or("hardware readback unavailable")?;
        if (w,h)!=(width,height) || bytes.len()!=width as usize*height as usize*4 {
            return Err("incomplete hardware readback".into());
        }
        offscreen::unpremultiply(&mut bytes);
        Ok(bytes)
    }
}
