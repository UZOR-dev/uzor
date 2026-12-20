//! Shared wgpu presentation for all backends. A surface keeps its adapter
//! index and one readable, uploadable RGBA target across backend changes.

use crate::SurfaceError;
use wgpu::{Device, PresentMode, Surface, TextureFormat, TextureUsages};

pub struct GpuDevicePool {
    pub instance: wgpu::Instance,
    pub devices: Vec<GpuDevice>,
}

pub struct GpuDevice {
    adapter: wgpu::Adapter,
    pub device: Device,
    pub queue: wgpu::Queue,
}

impl GpuDevice {
    pub fn adapter(&self) -> &wgpu::Adapter {
        &self.adapter
    }
}

pub struct RenderSurface<'w> {
    pub surface: Surface<'w>,
    pub config: wgpu::SurfaceConfiguration,
    pub dev_id: usize,
    pub format: TextureFormat,
    pub target_texture: wgpu::Texture,
    pub target_view: wgpu::TextureView,
    pub blitter: wgpu::util::TextureBlitter,
}

impl Default for GpuDevicePool {
    fn default() -> Self {
        Self::new()
    }
}

impl GpuDevicePool {
    pub fn new() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let instance = crate::factories::build_instance();
        #[cfg(target_arch = "wasm32")]
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        Self { instance, devices: Vec::new() }
    }

    pub async fn device(&mut self, surface: Option<&Surface<'_>>) -> Option<usize> {
        if let Some(id) = self.devices.iter().position(|d| {
            surface.is_none_or(|s| d.adapter.is_surface_supported(s))
        }) {
            return Some(id);
        }
        let adapter = wgpu::util::initialize_adapter_from_env_or_default(&self.instance, surface).await.ok()?;
        let optional = wgpu::Features::PIPELINE_CACHE | wgpu::Features::CLEAR_TEXTURE;
        let (device, queue) = adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("uzor-render-hub"),
            required_features: adapter.features() & optional,
            ..Default::default()
        }).await.ok()?;
        let id = self.devices.len();
        self.devices.push(GpuDevice { adapter, device, queue });
        Some(id)
    }

    pub async fn create_surface<'w>(
        &mut self,
        window: impl Into<wgpu::SurfaceTarget<'w>>,
        width: u32,
        height: u32,
        mode: PresentMode,
    ) -> Result<RenderSurface<'w>, SurfaceError> {
        let surface = self.instance.create_surface(window)
            .map_err(|e| SurfaceError::InitFailed(format!("create_surface: {e}")))?;
        self.create_render_surface(surface, width, height, mode).await
    }

    pub async fn create_render_surface<'w>(
        &mut self,
        surface: Surface<'w>,
        width: u32,
        height: u32,
        mode: PresentMode,
    ) -> Result<RenderSurface<'w>, SurfaceError> {
        let id = self.device(Some(&surface)).await
            .ok_or_else(|| SurfaceError::InitFailed("no compatible device".into()))?;
        self.bind(surface, id, width, height, mode)
    }

    pub(crate) fn bind<'w>(
        &self,
        surface: Surface<'w>,
        dev_id: usize,
        width: u32,
        height: u32,
        present_mode: PresentMode,
    ) -> Result<RenderSurface<'w>, SurfaceError> {
        let gpu = &self.devices[dev_id];
        if !gpu.adapter.is_surface_supported(&surface) {
            return Err(SurfaceError::InitFailed("adapter does not support this window".into()));
        }
        let caps = surface.get_capabilities(&gpu.adapter);
        // URX writes display-space values. Prefer a non-sRGB swapchain
        // to avoid another conversion in the final blit.
        let format = caps.formats.iter().copied()
            .find(|f| matches!(f, TextureFormat::Bgra8Unorm | TextureFormat::Rgba8Unorm))
            .or_else(|| caps.formats.first().copied())
            .ok_or_else(|| SurfaceError::InitFailed("no supported surface format".into()))?;
        // DirectComposition needs premultiplied alpha on the very first configure.
        let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::PreMultiplied) {
            wgpu::CompositeAlphaMode::PreMultiplied
        } else {
            wgpu::CompositeAlphaMode::Auto
        };
        let config = wgpu::SurfaceConfiguration {
            usage: TextureUsages::RENDER_ATTACHMENT | (caps.usages & TextureUsages::COPY_DST),
            format,
            width: width.max(1),
            height: height.max(1),
            present_mode,
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: vec![],
        };
        if config.width.max(config.height) > gpu.device.limits().max_texture_dimension_2d {
            return Err(SurfaceError::InitFailed("window exceeds device texture limits".into()));
        }
        surface.configure(&gpu.device, &config);
        let (target_texture, target_view) = frame_target(&gpu.device, config.width, config.height);
        let blitter = wgpu::util::TextureBlitter::new(&gpu.device, format);
        Ok(RenderSurface { surface, config, dev_id, format, target_texture, target_view, blitter })
    }

    pub fn configure_surface(&self, surface: &RenderSurface<'_>) {
        surface.surface.configure(&self.devices[surface.dev_id].device, &surface.config);
    }

    pub fn set_present_mode(&self, surface: &mut RenderSurface<'_>, mode: PresentMode) {
        surface.config.present_mode = mode;
        self.configure_surface(surface);
    }

    pub fn resize_surface(&self, surface: &mut RenderSurface<'_>, width: u32, height: u32) {
        let device = &self.devices[surface.dev_id].device;
        if width == 0 || height == 0 || width.max(height) > device.limits().max_texture_dimension_2d
            || (surface.config.width, surface.config.height) == (width, height)
        {
            return;
        }
        surface.config.width = width;
        surface.config.height = height;
        self.configure_surface(surface);
        (surface.target_texture, surface.target_view) = frame_target(device, width, height);
    }
}

fn frame_target(device: &Device, width: u32, height: u32) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("uzor_target_texture"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING
            | TextureUsages::COPY_SRC | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    (texture, view)
}
