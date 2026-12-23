//! Concrete [`RenderSurfaceFactory`] implementations for each backend.
//!
//! These factories live here (in the hub) rather than in the individual
//! backend crates to avoid circular dependencies: each backend crate is a
//! dependency of `uzor-render-hub`, so the backends cannot also depend on
//! `uzor-render-hub`.
//!
//! # Available factories
//!
//! | Factory | Backend | Status |
//! |---------|---------|--------|
//! | [`VelloGpuSurfaceFactory`] | `VelloGpu` | Functional |
//! | [`TinySkiaSurfaceFactory`] | `TinySkia` | Functional |
//! | [`VelloCpuSurfaceFactory`] | `VelloCpu` | Functional — pure CPU, no wgpu |
//! | [`VelloHybridSurfaceFactory`] | `VelloHybrid` | Functional — GPU init deferred to first submit |
//! | [`WgpuInstancedSurfaceFactory`] | `InstancedWgpu` | Functional — GPU init deferred to first submit |
//! | [`Canvas2dSurfaceFactory`] | web canvas | wasm32 full impl, native stub |

use uzor::layout::window::RawHandle;

use crate::{RenderBackend, RenderSurfaceFactory, SurfaceError, SurfaceSize, WindowRenderState};

#[cfg(all(not(target_arch = "wasm32"), any(feature = "tiny-skia", feature = "vello-cpu")))]
use std::sync::Mutex;
#[cfg(all(not(target_arch = "wasm32"), feature = "vello-gpu"))]
use vello::{AaSupport, Renderer, RendererOptions};
#[cfg(all(not(target_arch = "wasm32"), feature = "gpu"))]
use crate::factory::GpuDevicePool;
#[cfg(all(not(target_arch = "wasm32"), feature = "gpu"))]
use wgpu::PresentMode;
#[cfg(all(not(target_arch = "wasm32"), feature = "gpu"))]
use winit::raw_window_handle::{RawWindowHandle, RawDisplayHandle};
#[cfg(all(not(target_arch = "wasm32"), any(feature = "tiny-skia", feature = "vello-cpu")))]
use uzor::layout::window::SoftwarePresenter;
#[cfg(all(not(target_arch = "wasm32"), feature = "gpu"))]
use uzor_window_desktop::SendSyncHandlePair;
#[cfg(all(not(target_arch = "wasm32"), feature = "gpu", any(feature = "tiny-skia", feature = "urx")))]
use uzor_window_desktop::WinitSoftbufferPresenter;

// ─── Internal surface target helper (desktop only) ───────────────────────────

#[cfg(all(not(target_arch = "wasm32"), feature = "gpu"))]
/// Minimal `HasWindowHandle + HasDisplayHandle` wrapper around raw handles.
///
/// Allows calling `GpuDevicePool::create_surface` from a copied
/// `(RawWindowHandle, RawDisplayHandle)` pair without holding a live
/// `Arc<Window>`.
///
/// # Safety
///
/// The caller must guarantee that the underlying OS window outlives every
/// `wgpu::Surface` created from this target.
struct WinitSurfaceTarget {
    window: RawWindowHandle,
    display: RawDisplayHandle,
}

// SAFETY: raw handles are plain integer/pointer values.  The underlying OS
// window and display are guaranteed to outlive the factory call (the
// `Arc<Window>` in `WinitWindowProvider` keeps them alive for the entire
// runtime duration).  No thread-local state is accessed during wgpu surface
// creation on desktop platforms (Win32, X11, Wayland).
#[cfg(all(not(target_arch = "wasm32"), feature = "gpu"))]
unsafe impl Send for WinitSurfaceTarget {}
#[cfg(all(not(target_arch = "wasm32"), feature = "gpu"))]
unsafe impl Sync for WinitSurfaceTarget {}

#[cfg(all(not(target_arch = "wasm32"), feature = "gpu"))]
impl winit::raw_window_handle::HasWindowHandle for WinitSurfaceTarget {
    fn window_handle(
        &self,
    ) -> Result<winit::raw_window_handle::WindowHandle<'_>, winit::raw_window_handle::HandleError>
    {
        // SAFETY: caller guarantees the underlying window is still alive.
        Ok(unsafe { winit::raw_window_handle::WindowHandle::borrow_raw(self.window) })
    }
}

#[cfg(all(not(target_arch = "wasm32"), feature = "gpu"))]
impl winit::raw_window_handle::HasDisplayHandle for WinitSurfaceTarget {
    fn display_handle(
        &self,
    ) -> Result<winit::raw_window_handle::DisplayHandle<'_>, winit::raw_window_handle::HandleError>
    {
        // SAFETY: caller guarantees the underlying display is still alive.
        Ok(unsafe { winit::raw_window_handle::DisplayHandle::borrow_raw(self.display) })
    }
}

// ─── GPU pre-warm (run before HWND exists) ───────────────────────────────────

/// Heavy GPU init state that can be built ahead of the window handle.
///
/// `Renderer::new` (vello pipeline compilation, ~2.7s on a 4060 Ti)
/// only needs a `Device` — no `Surface`, no HWND.  By running this on
/// a background thread *during* winit's HWND construction, we overlap
/// ~3s of startup latency.  The remaining work after the HWND is
/// available (`Instance::create_surface` + `surface.configure` +
/// target_texture) is only ~50ms.
#[cfg(all(not(target_arch = "wasm32"), feature = "vello-gpu"))]
pub struct GpuPrewarm {
    pub gpu_pool: GpuDevicePool,
    pub dev_id:   usize,
    pub renderer: vello::Renderer,
}

/// Device-only pre-warm: Instance + Adapter + Device.  ~600ms on a
/// 4060 Ti — fast enough that the HWND is barely ready by the time
/// it lands.  Hands off to the caller, who can spin a lightweight
/// wgpu skeleton (CPU-rasterised frame uploaded each tick) on the
/// surface while [`Renderer::new`] continues compiling pipelines on
/// another thread.  See `start_renderer_in_background`.
#[cfg(all(not(target_arch = "wasm32"), feature = "gpu"))]
pub struct GpuDeviceReady {
    pub gpu_pool: GpuDevicePool,
    pub dev_id:   usize,
}

/// Build a wgpu device pool — Instance + Adapter + Device only.
/// Safe to call before `winit::Window` exists.
#[cfg(all(not(target_arch = "wasm32"), feature = "gpu"))]
pub fn prewarm_device() -> Result<GpuDeviceReady, SurfaceError> {
    let t_total = std::time::Instant::now();
    let mut gpu_pool = GpuDevicePool::new();
    eprintln!("[render-hub] prewarm_device: instance: {:?}", t_total.elapsed());

    let t_dev = std::time::Instant::now();
    let dev_id = pollster::block_on(gpu_pool.device(None))
        .ok_or_else(|| SurfaceError::InitFailed("prewarm: no compatible device".into()))?;
    eprintln!("[render-hub] prewarm_device: adapter + device: {:?}", t_dev.elapsed());
    eprintln!("[render-hub] prewarm_device: TOTAL: {:?}", t_total.elapsed());

    Ok(GpuDeviceReady { gpu_pool, dev_id })
}

/// Build a vello `Renderer` against a pre-warmed device.  ~2.7s on a
/// 4060 Ti.  Run this on a background thread alongside skeleton
/// rendering on the main thread.
#[cfg(all(not(target_arch = "wasm32"), feature = "vello-gpu"))]
pub fn build_renderer(device: &wgpu::Device) -> Result<vello::Renderer, SurfaceError> {
    build_renderer_with_cache(device, None)
}

/// [`build_renderer`] with vello's pipelines built through `pipeline_cache`
/// (see [`crate::prewarm`]).
#[cfg(all(not(target_arch = "wasm32"), feature = "vello-gpu"))]
pub fn build_renderer_with_cache(
    device: &wgpu::Device,
    pipeline_cache: Option<wgpu::PipelineCache>,
) -> Result<vello::Renderer, SurfaceError> {
    let t_renderer = std::time::Instant::now();
    let n_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let aa = vello::AaSupport { area: true, msaa8: false, msaa16: false };
    let renderer = vello::Renderer::new(
        device,
        vello::RendererOptions {
            use_cpu: false,
            antialiasing_support: aa,
            num_init_threads: std::num::NonZeroUsize::new(n_threads),
            pipeline_cache,
        },
    )
    .map_err(|e| SurfaceError::InitFailed(format!("build_renderer: {e}")))?;
    eprintln!("[render-hub] build_renderer: {:?}", t_renderer.elapsed());
    Ok(renderer)
}

/// Combined helper: device prewarm + renderer build, all-in-one.
/// Used when no skeleton is wanted (legacy path).
#[cfg(all(not(target_arch = "wasm32"), feature = "vello-gpu"))]
pub fn prewarm_vello_gpu() -> Result<GpuPrewarm, SurfaceError> {
    let ready = prewarm_device()?;
    let renderer = build_renderer(&ready.gpu_pool.devices[ready.dev_id].device)?;
    Ok(GpuPrewarm {
        gpu_pool: ready.gpu_pool,
        dev_id:   ready.dev_id,
        renderer,
    })
}

/// Bind a prewarmed device to a window before attaching renderer pipelines.
#[cfg(all(not(target_arch = "wasm32"), feature = "gpu"))]
pub fn build_surface_from_device(
    ready: GpuDeviceReady,
    handle: &RawHandle,
    size: SurfaceSize,
) -> Result<(GpuDevicePool, crate::RenderSurface<'static>, usize), SurfaceError> {
    let pair = extract_handle_pair(handle, RenderBackend::UrxWgpu)?;
    bind_prewarmed(ready, pair, size)
}

#[cfg(all(not(target_arch = "wasm32"), feature = "gpu"))]
fn window_surface(
    pool: &GpuDevicePool,
    pair: &SendSyncHandlePair,
) -> Result<wgpu::Surface<'static>, SurfaceError> {
    // Let wgpu retain the window when available. Raw-only callers own its lifetime.
    let surface = match &pair.2 {
        Some(window) => pool.instance.create_surface(window.clone()),
        None => pool.instance.create_surface(WinitSurfaceTarget { window: pair.0, display: pair.1 }),
    };
    surface.map_err(|e| SurfaceError::InitFailed(format!("create_surface: {e}")))
}

#[cfg(all(not(target_arch = "wasm32"), feature = "gpu"))]
fn bind_prewarmed(
    ready: GpuDeviceReady,
    pair: &SendSyncHandlePair,
    size: SurfaceSize,
) -> Result<(GpuDevicePool, crate::RenderSurface<'static>, usize), SurfaceError> {
    let GpuDeviceReady { gpu_pool, dev_id } = ready;
    let raw = window_surface(&gpu_pool, pair)?;
    let surface = gpu_pool.bind(raw, dev_id, size.width, size.height, PresentMode::Fifo)?;
    if std::env::var_os("UZOR_TRACE_STARTUP").is_some_and(|v| !v.is_empty() && v != "0") {
        let adapter = gpu_pool.devices[dev_id].adapter().get_info();
        eprintln!("[render-hub] surface adapter: {} ({:?}, {:?}), driver {} {}",
            adapter.name, adapter.device_type, adapter.backend, adapter.driver, adapter.driver_info);
    }
    Ok((gpu_pool, surface, dev_id))
}

/// Build a `RenderSurface` on top of a `GpuPrewarm` using the supplied
/// window handle.  Only the surface-bound work runs here (typically
/// 30–80ms): `instance.create_surface`, alpha-mode probe + configure,
/// target_texture + blitter.
#[cfg(all(not(target_arch = "wasm32"), feature = "vello-gpu"))]
fn finalize_gpu_surface(
    prewarm: GpuPrewarm,
    pair: &SendSyncHandlePair,
    size: SurfaceSize,
) -> Result<(GpuDevicePool, crate::RenderSurface<'static>, usize, vello::Renderer), SurfaceError> {
    let GpuPrewarm { gpu_pool, dev_id, renderer } = prewarm;
    let (pool, surface, id) = bind_prewarmed(GpuDeviceReady { gpu_pool, dev_id }, pair, size)?;
    Ok((pool, surface, id, renderer))
}

// ─── Shared GPU init helper (desktop only) ───────────────────────────────────

/// Build a wgpu `Instance` wired for DirectComposition on Windows.
///
/// `Dx12SwapchainKind::DxgiFromVisual` is the only path that makes
/// the DX12 backend report `CompositeAlphaMode::PreMultiplied` in
/// `Surface::get_capabilities()` — a plain HWND swapchain reports
/// `Opaque` only, so the swapchain discards the alpha channel even
/// if the HWND has `WS_EX_NOREDIRECTIONBITMAP` and vello renders
/// alpha=0 pixels.  See `docs/research/transparency-dcomp-research.md`.
///
/// The platform's `wgpu::Instance`: DX12 through DirectComposition on Windows
/// ([`build_dcomp_instance`]), Metal only on iOS, the default backends (or
/// `WGPU_BACKEND`) elsewhere.
#[cfg(all(not(target_arch = "wasm32"), feature = "gpu"))]
pub(crate) fn build_instance() -> wgpu::Instance {
    #[cfg(target_os = "windows")]
    {
        build_dcomp_instance()
    }
    #[cfg(target_os = "ios")]
    {
        // iOS has Metal only: an instance over every backend finds no device for a
        // UIView surface there, so the window stays black.
        build_plain_instance(wgpu::Backends::METAL)
    }
    #[cfg(not(any(target_os = "windows", target_os = "ios")))]
    {
        build_plain_instance(wgpu::Backends::from_env().unwrap_or_default())
    }
}

/// An `Instance` over `backends` with the flags and options from the environment.
#[cfg(all(not(target_arch = "wasm32"), feature = "gpu", not(target_os = "windows")))]
fn build_plain_instance(backends: wgpu::Backends) -> wgpu::Instance {
    let flags = wgpu::InstanceFlags::from_build_config().with_env();
    let memory_budget_thresholds = wgpu::MemoryBudgetThresholds::default();
    let backend_options = wgpu::BackendOptions::from_env_or_default();
    // wgpu 29: the descriptor goes by value and carries `display` (None = no display handle).
    wgpu::Instance::new(wgpu::InstanceDescriptor { backends, flags, memory_budget_thresholds, backend_options, display: None })
}

#[cfg(all(not(target_arch = "wasm32"), feature = "gpu", target_os = "windows"))]
fn build_dcomp_instance() -> wgpu::Instance {
    {
        let backends = wgpu::Backends::DX12;
        let flags = wgpu::InstanceFlags::from_build_config().with_env();
        let memory_budget_thresholds = wgpu::MemoryBudgetThresholds::default();
        let backend_options = wgpu::BackendOptions {
            dx12: wgpu::Dx12BackendOptions {
                presentation_system: wgpu::Dx12SwapchainKind::DxgiFromVisual,
                ..Default::default()
            },
            ..Default::default()
        };
        // wgpu 29: Instance::new takes the descriptor by value, the descriptor
        // gained a `display: Option<...>` field (None = no display handle).
        wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            flags,
            memory_budget_thresholds,
            backend_options,
            display: None,
        })
    }
}

/// Create a `GpuDevicePool` + `RenderSurface` from a `SendSyncHandlePair`.
///
/// Shared by all GPU-backed factories (VelloGpu, VelloHybrid, WgpuInstanced).
#[cfg(all(not(target_arch = "wasm32"), all(feature = "gpu", any(feature = "tiny-skia", feature = "vello-cpu", feature = "vello-gpu", feature = "vello-hybrid", feature = "wgpu-instanced", feature = "urx"))))]
fn init_gpu_surface(
    pair: &SendSyncHandlePair,
    size: SurfaceSize,
    backend: RenderBackend,
) -> Result<(GpuDevicePool, crate::RenderSurface<'static>, usize), SurfaceError> {
    let mut gpu_pool = GpuDevicePool::new();
    // Match prewarming: select the preferred adapter first. A window on
    // another display may require a different device.
    let missing = || SurfaceError::InitFailed(format!("{backend:?}: no compatible device"));
    let preferred = pollster::block_on(gpu_pool.device(None));
    let raw = match window_surface(&gpu_pool, pair) {
        Ok(raw) => raw,
        Err(_) if preferred.is_none() => return Err(missing()),
        Err(err) => return Err(err),
    };
    // A headless selection failure does not rule out a window-compatible device.
    let dev_id = match preferred {
        Some(id) if gpu_pool.devices[id].adapter().is_surface_supported(&raw) => id,
        _ => pollster::block_on(gpu_pool.device(Some(&raw))).ok_or_else(missing)?,
    };
    let surface = gpu_pool.bind(raw, dev_id, size.width, size.height, PresentMode::Fifo)?;
    Ok((gpu_pool, surface, dev_id))
}

/// Extract a `SendSyncHandlePair` from a `RawHandle::RawWindowHandle`.
#[cfg(all(not(target_arch = "wasm32"), feature = "gpu"))]
fn extract_handle_pair<'a>(
    handle: &'a RawHandle,
    backend: RenderBackend,
) -> Result<&'a SendSyncHandlePair, SurfaceError> {
    let RawHandle::RawWindowHandle(any) = handle else {
        return Err(SurfaceError::HandleMismatch(backend));
    };

    any.downcast_ref::<SendSyncHandlePair>().ok_or_else(|| {
        SurfaceError::InitFailed(
            "expected SendSyncHandlePair inside RawHandle — \
             use WinitWindowProvider to obtain the handle"
                .into(),
        )
    })
}

/// `init_gpu_surface` failed because no adapter could drive the window.
///
/// Any other init failure (bad handle, create_surface, configure) stays fatal
/// so a machine that does have a GPU is not silently demoted.
#[cfg(any(test, all(not(target_arch = "wasm32"), feature = "gpu", any(feature = "tiny-skia", feature = "urx"))))]
fn gpu_device_missing(err: &SurfaceError) -> bool {
    match err {
        SurfaceError::InitFailed(msg) => {
            msg.contains("no compatible device") || msg.contains("no adapter")
                || msg.contains("adapter does not support this window")
                || msg.contains("no supported surface format")
        }
        _ => false,
    }
}

/// TinySkia CPU window: the pixmap path plus the existing softbuffer presenter.
///
/// Called only after the GPU device request fails. The winit window rides on
/// [`SendSyncHandlePair`] so this does not need a presenter preinstalled.
#[cfg(all(not(target_arch = "wasm32"), feature = "tiny-skia", feature = "gpu"))]
fn tiny_skia_cpu_fallback(
    pair: &SendSyncHandlePair,
    size: SurfaceSize,
) -> Result<WindowRenderState, SurfaceError> {
    let Some(window) = pair.2.clone() else {
        return Err(SurfaceError::InitFailed(
            "TinySkia: GPU device missing and the window handle carries no winit window for the CPU presenter".into(),
        ));
    };
    let presenter = WinitSoftbufferPresenter::new(window).map_err(|e| {
        SurfaceError::InitFailed(format!("TinySkia: software presenter: {e}"))
    })?;
    eprintln!(
        "[render-hub] TinySkia: GPU device missing, presenting through the CPU software presenter"
    );
    Ok(WindowRenderState::new_cpu(size.width, size.height, Box::new(presenter)))
}

/// Error for a CPU factory asked to present through the wgpu swapchain in a
/// build without the `gpu` feature (no presenter was supplied).
#[cfg(all(not(target_arch = "wasm32"), not(feature = "gpu"), any(feature = "tiny-skia", feature = "vello-cpu")))]
fn no_gpu_swapchain(backend: RenderBackend) -> SurfaceError {
    SurfaceError::InitFailed(format!(
        "{backend:?}: no SoftwarePresenter supplied and uzor-render-hub was built \
         without the `gpu` feature, so the wgpu swapchain path is unavailable"
    ))
}

// ─── Desktop-only factories ───────────────────────────────────────────────────
// VelloGpuSurfaceFactory, TinySkiaSurfaceFactory, VelloCpuSurfaceFactory,
// VelloHybridSurfaceFactory, and WgpuInstancedSurfaceFactory all require a
// native OS window and wgpu / softbuffer. They are compiled out on wasm32.

// ─── VelloGpuSurfaceFactory ───────────────────────────────────────────────────

/// Surface factory for the [`RenderBackend::VelloGpu`] path.
///
/// On [`create_render_state`](RenderSurfaceFactory::create_render_state) it:
///
/// 1. Creates a `GpuDevicePool` (wgpu device + queue).
/// 2. Creates a `RenderSurface` bound to the OS window handle.
/// 3. Creates a vello `Renderer`.
/// 4. Moves **all three** into [`WindowRenderState::Gpu`].
#[cfg(all(not(target_arch = "wasm32"), feature = "vello-gpu"))]
pub struct VelloGpuSurfaceFactory;

#[cfg(all(not(target_arch = "wasm32"), feature = "vello-gpu"))]
impl VelloGpuSurfaceFactory {
    /// Create a new factory.
    pub fn new() -> Self {
        Self
    }
}

#[cfg(all(not(target_arch = "wasm32"), feature = "vello-gpu"))]
impl VelloGpuSurfaceFactory {
    /// Fast path: build the per-window `WindowRenderState` from a
    /// pre-warmed `GpuPrewarm` (Instance + Adapter + Device + vello
    /// Renderer already ready).  Only the surface-bound steps run
    /// here.  Caller produces the prewarm on a background thread
    /// during winit HWND creation; see `prewarm_vello_gpu`.
    pub fn create_render_state_with_prewarm(
        &self,
        prewarm: GpuPrewarm,
        handle: &RawHandle,
        size: SurfaceSize,
    ) -> Result<WindowRenderState, SurfaceError> {
        let pair = extract_handle_pair(handle, RenderBackend::VelloGpu)?;
        let (gpu_pool, surface, dev_id, renderer) = finalize_gpu_surface(prewarm, pair, size)?;
        Ok(WindowRenderState::new_gpu(gpu_pool, surface, renderer, dev_id))
    }
}

#[cfg(all(not(target_arch = "wasm32"), feature = "vello-gpu"))]
impl Default for VelloGpuSurfaceFactory {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(all(not(target_arch = "wasm32"), feature = "vello-gpu"))]
impl RenderSurfaceFactory for VelloGpuSurfaceFactory {
    fn create_render_state(
        &self,
        handle: &RawHandle,
        backend: RenderBackend,
        size: SurfaceSize,
    ) -> Result<WindowRenderState, SurfaceError> {
        if !matches!(backend, RenderBackend::VelloGpu) {
            return Err(SurfaceError::UnsupportedBackend(backend));
        }

        let pair = extract_handle_pair(handle, backend)?;
        let (gpu_pool, surface, dev_id) = init_gpu_surface(pair, size, backend)?;

        let device = &gpu_pool.devices[dev_id].device;

        let t_renderer = std::time::Instant::now();
        // Use all available cores to parallelise vello pipeline init —
        // the default of 1 takes ~14 s on a 4060 Ti, the parallel
        // path drops it to under 2 s.  AaSupport::all() compiles three
        // antialiasing variants (Area + MSAA8 + MSAA16); restrict to
        // just `area` if we ever want to cut it further.
        let n_threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        // AaSupport::all() compiles three antialiasing variants (Area
        // + MSAA8 + MSAA16) which roughly triples vello's pipeline
        // count.  Most workloads use only `Area`; MSAA is opt-in per
        // submit and we currently never request it from the dashboard.
        // Restricting to `area_only` cuts the cold start by ~2/3.
        let aa = AaSupport { area: true, msaa8: false, msaa16: false };
        let renderer = Renderer::new(
            device,
            RendererOptions {
                use_cpu: false,
                antialiasing_support: aa,
                num_init_threads: std::num::NonZeroUsize::new(n_threads),
                pipeline_cache: None,
            },
        )
        .map_err(|e| SurfaceError::InitFailed(e.to_string()))?;
        eprintln!("[render-hub] vello Renderer::new ({} threads, area-only AA): {:?}", n_threads, t_renderer.elapsed());

        Ok(WindowRenderState::new_gpu(gpu_pool, surface, renderer, dev_id))
    }

    fn supports(&self, handle: &RawHandle, backend: RenderBackend) -> bool {
        matches!(backend, RenderBackend::VelloGpu)
            && matches!(handle, RawHandle::RawWindowHandle(_))
    }
}

// ─── TinySkiaSurfaceFactory ───────────────────────────────────────────────────

/// Surface factory for the [`RenderBackend::TinySkia`] CPU software path.
///
/// Constructs a [`WindowRenderState`] backed by a `TinySkiaCpuRenderContext`
/// plus a [`SoftwarePresenter`] for OS-window presentation without a GPU.
///
/// Build via [`TinySkiaSurfaceFactory::with_presenter`] when a software surface
/// is needed, or [`TinySkiaSurfaceFactory::new`] when the presenter will be
/// supplied separately.
#[cfg(all(not(target_arch = "wasm32"), feature = "tiny-skia"))]
pub struct TinySkiaSurfaceFactory {
    presenter: Mutex<Option<Box<dyn SoftwarePresenter>>>,
}

#[cfg(all(not(target_arch = "wasm32"), feature = "tiny-skia"))]
impl TinySkiaSurfaceFactory {
    /// Create the factory without a presenter.
    ///
    /// Callers that need a software surface must call
    /// [`with_presenter`](Self::with_presenter) instead; using this constructor
    /// and then calling `create_render_state` will return a
    /// [`SurfaceError::HandleUnavailable`] error.
    pub fn new() -> Self {
        Self { presenter: Mutex::new(None) }
    }

    /// Create the factory with a pre-built software presenter.
    ///
    /// Obtain the presenter from
    /// [`WindowProvider::create_software_presenter`](uzor::layout::window::WindowProvider::create_software_presenter).
    /// The presenter is moved into the factory and transferred to the
    /// [`WindowRenderState`] on the first call to [`create_render_state`].
    pub fn with_presenter(presenter: Box<dyn SoftwarePresenter>) -> Self {
        Self { presenter: Mutex::new(Some(presenter)) }
    }
}

#[cfg(all(not(target_arch = "wasm32"), feature = "tiny-skia"))]
impl Default for TinySkiaSurfaceFactory {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(all(not(target_arch = "wasm32"), feature = "tiny-skia"))]
impl RenderSurfaceFactory for TinySkiaSurfaceFactory {
    fn create_render_state(
        &self,
        handle: &RawHandle,
        backend: RenderBackend,
        size: SurfaceSize,
    ) -> Result<WindowRenderState, SurfaceError> {
        if !matches!(backend, RenderBackend::TinySkia) {
            return Err(SurfaceError::UnsupportedBackend(backend));
        }

        // Software-presenter path (legacy / headless tests).
        if let Some(presenter) = self
            .presenter
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
        {
            return Ok(WindowRenderState::new_cpu(size.width, size.height, presenter));
        }

        // Default path: render into a tiny-skia pixmap. When a GPU device
        // exists, upload that pixmap through the wgpu swapchain. When it
        // does not (no adapter / no compatible device), present the same
        // pixmap through the CPU software presenter. A missing device must
        // not fail window spawn.
        #[cfg(feature = "gpu")]
        {
            let pair = extract_handle_pair(handle, backend)?;
            match init_gpu_surface(pair, size, backend) {
                Ok((gpu_pool, surface, dev_id)) => {
                    Ok(WindowRenderState::new_tiny_skia_gpu(gpu_pool, surface, dev_id))
                }
                Err(err) if gpu_device_missing(&err) => tiny_skia_cpu_fallback(pair, size),
                Err(err) => Err(err),
            }
        }
        #[cfg(not(feature = "gpu"))]
        {
            let _ = (handle, size);
            Err(no_gpu_swapchain(backend))
        }
    }

    fn supports(&self, _handle: &RawHandle, backend: RenderBackend) -> bool {
        matches!(backend, RenderBackend::TinySkia)
    }
}

// ─── VelloCpuSurfaceFactory ───────────────────────────────────────────────────

/// Surface factory for the [`RenderBackend::VelloCpu`] path.
///
/// Constructs a [`WindowRenderState`] backed by a `VelloCpuRenderContext`
/// plus a [`SoftwarePresenter`] for OS-window presentation without a GPU.
///
/// Build via [`VelloCpuSurfaceFactory::with_presenter`] when a software surface
/// is needed.
#[cfg(all(not(target_arch = "wasm32"), feature = "vello-cpu"))]
pub struct VelloCpuSurfaceFactory {
    /// Device pixel ratio.  Defaults to `1.0`.
    pub dpr: f64,
    presenter: Mutex<Option<Box<dyn SoftwarePresenter>>>,
}

#[cfg(all(not(target_arch = "wasm32"), feature = "vello-cpu"))]
impl VelloCpuSurfaceFactory {
    /// Create the factory with the given device pixel ratio but no presenter.
    ///
    /// Callers that need a software surface must call
    /// [`with_presenter`](Self::with_presenter) instead.
    pub fn new(dpr: f64) -> Self {
        Self { dpr, presenter: Mutex::new(None) }
    }

    /// Create the factory with a device pixel ratio and a software presenter.
    ///
    /// Obtain the presenter from
    /// [`WindowProvider::create_software_presenter`](uzor::layout::window::WindowProvider::create_software_presenter).
    pub fn with_presenter(dpr: f64, presenter: Box<dyn SoftwarePresenter>) -> Self {
        Self { dpr, presenter: Mutex::new(Some(presenter)) }
    }
}

#[cfg(all(not(target_arch = "wasm32"), feature = "vello-cpu"))]
impl Default for VelloCpuSurfaceFactory {
    fn default() -> Self {
        Self::new(1.0)
    }
}

#[cfg(all(not(target_arch = "wasm32"), feature = "vello-cpu"))]
impl RenderSurfaceFactory for VelloCpuSurfaceFactory {
    fn create_render_state(
        &self,
        handle: &RawHandle,
        backend: RenderBackend,
        size: SurfaceSize,
    ) -> Result<WindowRenderState, SurfaceError> {
        if !matches!(backend, RenderBackend::VelloCpu) {
            return Err(SurfaceError::UnsupportedBackend(backend));
        }

        // Software-presenter path (kept for headless tests).
        if let Some(presenter) = self
            .presenter
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
        {
            return Ok(WindowRenderState::new_vello_cpu(self.dpr, presenter));
        }

        // Default path: render into a vello-cpu pixmap, upload as a
        // texture, blit through the wgpu swapchain.
        #[cfg(feature = "gpu")]
        {
            let pair = extract_handle_pair(handle, backend)?;
            let (gpu_pool, surface, dev_id) = init_gpu_surface(pair, size, backend)?;
            Ok(WindowRenderState::new_vello_cpu_gpu(gpu_pool, surface, dev_id, self.dpr))
        }
        #[cfg(not(feature = "gpu"))]
        {
            let _ = (handle, size);
            Err(no_gpu_swapchain(backend))
        }
    }

    fn supports(&self, _handle: &RawHandle, backend: RenderBackend) -> bool {
        matches!(backend, RenderBackend::VelloCpu)
    }
}

// ─── VelloHybridSurfaceFactory ────────────────────────────────────────────────

/// Surface factory for the [`RenderBackend::VelloHybrid`] path.
///
/// Constructs a [`WindowRenderState::VelloHybrid`].  GPU surface and device
/// pool are initialised eagerly; the `vello_hybrid::Renderer` itself is
/// deferred to the first frame (requires the swapchain texture format, which
/// only becomes available when the first `get_current_texture` call is made).
#[cfg(all(not(target_arch = "wasm32"), feature = "vello-hybrid"))]
pub struct VelloHybridSurfaceFactory {
    /// Device pixel ratio passed to the `VelloHybridRenderContext`.
    pub dpr: f64,
}

#[cfg(all(not(target_arch = "wasm32"), feature = "vello-hybrid"))]
impl VelloHybridSurfaceFactory {
    /// Create the factory.
    pub fn new(dpr: f64) -> Self {
        Self { dpr }
    }
}

#[cfg(all(not(target_arch = "wasm32"), feature = "vello-hybrid"))]
impl Default for VelloHybridSurfaceFactory {
    fn default() -> Self {
        Self::new(1.0)
    }
}

#[cfg(all(not(target_arch = "wasm32"), feature = "vello-hybrid"))]
impl RenderSurfaceFactory for VelloHybridSurfaceFactory {
    fn create_render_state(
        &self,
        handle: &RawHandle,
        backend: RenderBackend,
        size: SurfaceSize,
    ) -> Result<WindowRenderState, SurfaceError> {
        if !matches!(backend, RenderBackend::VelloHybrid) {
            return Err(SurfaceError::UnsupportedBackend(backend));
        }

        let pair = extract_handle_pair(handle, backend)?;
        let (gpu_pool, surface, dev_id) = init_gpu_surface(pair, size, backend)?;

        Ok(WindowRenderState::new_vello_hybrid(gpu_pool, surface, dev_id, self.dpr))
    }

    fn supports(&self, handle: &RawHandle, backend: RenderBackend) -> bool {
        matches!(backend, RenderBackend::VelloHybrid)
            && matches!(handle, RawHandle::RawWindowHandle(_))
    }
}

// ─── WgpuInstancedSurfaceFactory ─────────────────────────────────────────────

/// Surface factory for the [`RenderBackend::InstancedWgpu`] path.
///
/// Constructs a [`WindowRenderState::WgpuInstanced`].  GPU surface and device
/// pool are initialised eagerly; the `InstancedRenderer` itself is deferred
/// to the first frame (requires the swapchain texture format).
#[cfg(all(not(target_arch = "wasm32"), feature = "wgpu-instanced"))]
pub struct WgpuInstancedSurfaceFactory;

#[cfg(all(not(target_arch = "wasm32"), feature = "wgpu-instanced"))]
impl WgpuInstancedSurfaceFactory {
    /// Create the factory.
    pub fn new() -> Self {
        Self
    }
}

#[cfg(all(not(target_arch = "wasm32"), feature = "wgpu-instanced"))]
impl Default for WgpuInstancedSurfaceFactory {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(all(not(target_arch = "wasm32"), feature = "wgpu-instanced"))]
impl RenderSurfaceFactory for WgpuInstancedSurfaceFactory {
    fn create_render_state(
        &self,
        handle: &RawHandle,
        backend: RenderBackend,
        size: SurfaceSize,
    ) -> Result<WindowRenderState, SurfaceError> {
        if !matches!(backend, RenderBackend::InstancedWgpu) {
            return Err(SurfaceError::UnsupportedBackend(backend));
        }

        let pair = extract_handle_pair(handle, backend)?;
        let (gpu_pool, surface, dev_id) = init_gpu_surface(pair, size, backend)?;

        Ok(WindowRenderState::new_wgpu_instanced(gpu_pool, surface, dev_id))
    }

    fn supports(&self, handle: &RawHandle, backend: RenderBackend) -> bool {
        matches!(backend, RenderBackend::InstancedWgpu)
            && matches!(handle, RawHandle::RawWindowHandle(_))
    }
}

// ─── UrxSurfaceFactory ────────────────────────────────────────────────────────

/// Native presentation factory for all URX backends.
///
/// URX CPU can fall back to a software presenter without a GPU device.
/// `UrxCpu` rasterises on the CPU and uploads its pixmap into the shared target
/// texture; the other URX variants render or composite directly on the GPU.
/// Backend-specific renderer resources remain lazy and are created by the
/// corresponding `submit_urx_*` path.
#[cfg(all(not(target_arch = "wasm32"), feature = "urx"))]
pub struct UrxSurfaceFactory;

#[cfg(all(not(target_arch = "wasm32"), feature = "urx"))]
impl UrxSurfaceFactory {
    fn resolve(
        gpu: Result<WindowRenderState, SurfaceError>,
        size: SurfaceSize,
        software: impl FnOnce(SurfaceError) -> Result<Box<dyn uzor::layout::window::SoftwarePresenter>, SurfaceError>,
    ) -> Result<WindowRenderState, SurfaceError> {
        match gpu {
            Err(err) if gpu_device_missing(&err) => {
                eprintln!("[render-hub] {err}, trying URX CPU software presentation");
                Ok(WindowRenderState::new_urx_cpu(size.width, size.height, software(err)?))
            }
            result => result,
        }
    }

    /// Create a native URX surface factory.
    pub fn new() -> Self {
        Self
    }
}

#[cfg(all(not(target_arch = "wasm32"), feature = "urx"))]
impl Default for UrxSurfaceFactory {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(all(not(target_arch = "wasm32"), feature = "urx"))]
impl RenderSurfaceFactory for UrxSurfaceFactory {
    fn create_render_state(
        &self,
        handle: &RawHandle,
        backend: RenderBackend,
        size: SurfaceSize,
    ) -> Result<WindowRenderState, SurfaceError> {
        if !matches!(
            backend,
            RenderBackend::UrxCpu
                | RenderBackend::UrxWgpu
                | RenderBackend::UrxHybrid
                | RenderBackend::UrxWgpuFull
        ) {
            return Err(SurfaceError::UnsupportedBackend(backend));
        }

        let pair = extract_handle_pair(handle, backend)?;
        let gpu = init_gpu_surface(pair, size, backend).map(|(pool, surface, id)| {
            WindowRenderState::new_gpu_no_vello(pool, surface, id, backend, 1.0)
        });
        Self::resolve(gpu, size, |err| {
            let window = pair.2.clone().ok_or(err)?;
            let presenter = WinitSoftbufferPresenter::new(window)
                .map_err(|e| SurfaceError::InitFailed(format!("UrxCpu: software presenter: {e}")))?;
            Ok(Box::new(presenter))
        })
    }

    fn supports(&self, handle: &RawHandle, backend: RenderBackend) -> bool {
        matches!(
            backend,
            RenderBackend::UrxCpu
                | RenderBackend::UrxWgpu
                | RenderBackend::UrxHybrid
                | RenderBackend::UrxWgpuFull
        ) && matches!(handle, RawHandle::RawWindowHandle(_))
    }
}

// ─── Canvas2dSurfaceFactory ───────────────────────────────────────────────────

/// Surface factory for the HTML Canvas 2D backend (wasm32 only).
///
/// On native targets this always returns [`SurfaceError::UnsupportedBackend`].
/// On `wasm32` targets it downcasts the [`RawHandle::Canvas`] payload to a
/// `web_sys::HtmlCanvasElement`, calls `getContext("2d")`, reads the device
/// pixel ratio from `window.devicePixelRatio`, and returns a fully initialized
/// [`WindowRenderState`] for DOM canvas rendering.
pub struct Canvas2dSurfaceFactory;

impl Canvas2dSurfaceFactory {
    /// Create the factory.
    pub fn new() -> Self {
        Self
    }
}

impl Default for Canvas2dSurfaceFactory {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_arch = "wasm32")]
impl RenderSurfaceFactory for Canvas2dSurfaceFactory {
    fn create_render_state(
        &self,
        handle: &RawHandle,
        backend: RenderBackend,
        _size: SurfaceSize,
    ) -> Result<WindowRenderState, SurfaceError> {
        if !matches!(backend, RenderBackend::Canvas2d) {
            return Err(SurfaceError::UnsupportedBackend(backend));
        }

        let RawHandle::Canvas(any) = handle else {
            return Err(SurfaceError::HandleMismatch(backend));
        };

        // The RawHandle::Canvas payload is a SendSyncCanvas (from uzor-window-web).
        let canvas = any
            .downcast_ref::<uzor_window_web::SendSyncCanvas>()
            .ok_or_else(|| {
                SurfaceError::InitFailed(
                    "expected SendSyncCanvas in RawHandle::Canvas — use WebWindowProvider".into(),
                )
            })?
            .0
            .clone();

        let raw_ctx = canvas
            .get_context("2d")
            .map_err(|e| {
                SurfaceError::InitFailed(format!("canvas.getContext(\"2d\") failed: {e:?}"))
            })?
            .ok_or_else(|| SurfaceError::InitFailed("canvas.getContext(\"2d\") returned null".into()))?;

        use wasm_bindgen::JsCast as _;
        let ctx2d = raw_ctx
            .dyn_into::<web_sys::CanvasRenderingContext2d>()
            .map_err(|_| {
                SurfaceError::InitFailed(
                    "getContext(\"2d\") object is not CanvasRenderingContext2d".into(),
                )
            })?;

        let dpr = web_sys::window()
            .map(|w| w.device_pixel_ratio())
            .unwrap_or(1.0);

        let render_ctx = uzor_render_canvas2d::Canvas2dRenderContext::new(ctx2d, dpr);

        Ok(WindowRenderState::new_canvas2d(canvas, render_ctx))
    }

    fn supports(&self, handle: &RawHandle, backend: RenderBackend) -> bool {
        matches!(backend, RenderBackend::Canvas2d) && matches!(handle, RawHandle::Canvas(_))
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl RenderSurfaceFactory for Canvas2dSurfaceFactory {
    fn create_render_state(
        &self,
        _handle: &RawHandle,
        backend: RenderBackend,
        _size: SurfaceSize,
    ) -> Result<WindowRenderState, SurfaceError> {
        Err(SurfaceError::UnsupportedBackend(backend))
    }

    fn supports(&self, _handle: &RawHandle, _backend: RenderBackend) -> bool {
        false
    }
}

// ─── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod tests {
    use super::*;

    // Helper: a dummy handle that is not a RawWindowHandle (for mismatch tests).
    fn canvas_handle() -> RawHandle {
        RawHandle::Canvas(Box::new(42u32))
    }

    #[cfg(any(feature = "tiny-skia", feature = "vello-cpu"))]
    fn raw_window_handle_dummy() -> RawHandle {
        // We can't construct a real SendSyncHandlePair in unit tests, but we
        // can verify the discriminant check at the `supports` level, which
        // only looks at the handle variant and backend, not the contents.
        RawHandle::Canvas(Box::new(99u32))
    }

    // ── VelloGpuSurfaceFactory ────────────────────────────────────────────────

    #[test]
    #[cfg(feature = "vello-gpu")]
    fn vello_gpu_supports_correct_pair() {
        let f = VelloGpuSurfaceFactory::new();
        // `supports` only checks the discriminant, not whether the inner Any
        // can be downcast to SendSyncHandlePair — so we can test with a dummy
        // RawWindowHandle variant.
        let handle = RawHandle::RawWindowHandle(Box::new(42u32));
        assert!(f.supports(&handle, RenderBackend::VelloGpu));
    }

    #[test]
    #[cfg(feature = "vello-gpu")]
    fn vello_gpu_rejects_wrong_backend() {
        let f = VelloGpuSurfaceFactory::new();
        let handle = RawHandle::RawWindowHandle(Box::new(42u32));
        assert!(!f.supports(&handle, RenderBackend::TinySkia));
        assert!(!f.supports(&handle, RenderBackend::VelloCpu));
    }

    #[test]
    #[cfg(feature = "vello-gpu")]
    fn vello_gpu_rejects_canvas_handle() {
        let f = VelloGpuSurfaceFactory::new();
        assert!(!f.supports(&canvas_handle(), RenderBackend::VelloGpu));
    }

    // ── TinySkiaSurfaceFactory ────────────────────────────────────────────────

    #[test]
    #[cfg(feature = "tiny-skia")]
    fn tiny_skia_supports_any_handle() {
        let f = TinySkiaSurfaceFactory::new();
        // TinySkia doesn't care about the handle type.
        assert!(f.supports(&canvas_handle(), RenderBackend::TinySkia));
        assert!(f.supports(&raw_window_handle_dummy(), RenderBackend::TinySkia));
    }

    #[test]
    #[cfg(feature = "tiny-skia")]
    fn tiny_skia_rejects_wrong_backend() {
        let f = TinySkiaSurfaceFactory::new();
        assert!(!f.supports(&canvas_handle(), RenderBackend::VelloGpu));
        assert!(!f.supports(&canvas_handle(), RenderBackend::VelloCpu));
    }

    #[test]
    #[cfg(feature = "urx")]
    fn urx_no_adapter_rejects_failed_present_then_recovers() {
        struct FailOnce(bool);
        impl uzor::layout::window::SoftwarePresenter for FailOnce {
            fn resize(&mut self, _: u32, _: u32) {}
            fn present(&mut self, _: &[u8], _: u32, _: u32) {
                panic!("URX must use the checked path");
            }
            fn try_present(&mut self, _: &[u8], _: u32, _: u32) -> bool {
                std::mem::replace(&mut self.0, true)
            }
        }
        let size = SurfaceSize { width: 30, height: 24 };
        let mut state = UrxSurfaceFactory::resolve(
            Err(SurfaceError::InitFailed("UrxWgpu: no compatible device (no adapter)".into())),
            size, |_| Ok(Box::new(FailOnce(false))),
        ).unwrap();
        assert_eq!(state.backend(), RenderBackend::UrxCpu);
        assert!(state.gpu_handles().is_none());
        for expected in [false, true] {
            state.begin_frame();
            state.with_render_context_at_dpr(3., |ctx| {
                ctx.scale(3., 3.);
                ctx.set_fill_color("#123456");
                ctx.fill_rect(0., 0., 10., 8.);
            }).unwrap();
            assert!(!crate::submit_urx::submit_urx_cpu(&mut state, &mut Default::default()));
            assert_eq!(state.urx_frame_presented(), expected);
            let pixels = state.software_readback();
            assert_eq!(pixels.is_some(), expected);
            if let Some((bytes, w, h)) = pixels {
                assert_eq!((w,h), (30,24));
                assert_eq!(&bytes[bytes.len()-4..], &[18,52,86,255]);
            }
        }
    }

    #[test]
    fn missing_gpu_device_falls_through_other_init_failures_do_not() {
        for reason in ["UrxWgpu: no compatible device (no adapter)",
            "adapter does not support this window", "no supported surface format"] {
            assert!(super::gpu_device_missing(&SurfaceError::InitFailed(reason.into())));
        }
        assert!(super::gpu_device_missing(&SurfaceError::InitFailed(
            "TinySkia: no compatible device".into()
        )));
        assert!(super::gpu_device_missing(&SurfaceError::InitFailed(
            "TinySkia: no adapter".into()
        )));
        assert!(!super::gpu_device_missing(&SurfaceError::InitFailed(
            "TinySkia: create_surface: lost".into()
        )));
        assert!(!super::gpu_device_missing(&SurfaceError::HandleUnavailable));
    }

    // ── VelloCpuSurfaceFactory ────────────────────────────────────────────────

    #[test]
    #[cfg(feature = "vello-cpu")]
    fn vello_cpu_supports_any_handle() {
        let f = VelloCpuSurfaceFactory::default();
        assert!(f.supports(&canvas_handle(), RenderBackend::VelloCpu));
        assert!(f.supports(&raw_window_handle_dummy(), RenderBackend::VelloCpu));
    }

    #[test]
    #[cfg(feature = "vello-cpu")]
    fn vello_cpu_rejects_wrong_backend() {
        let f = VelloCpuSurfaceFactory::default();
        assert!(!f.supports(&canvas_handle(), RenderBackend::VelloGpu));
        assert!(!f.supports(&canvas_handle(), RenderBackend::TinySkia));
    }

    // ── VelloHybridSurfaceFactory ─────────────────────────────────────────────

    #[test]
    #[cfg(feature = "vello-hybrid")]
    fn vello_hybrid_supports_raw_window_handle() {
        let f = VelloHybridSurfaceFactory::default();
        let handle = RawHandle::RawWindowHandle(Box::new(42u32));
        assert!(f.supports(&handle, RenderBackend::VelloHybrid));
    }

    #[test]
    #[cfg(feature = "vello-hybrid")]
    fn vello_hybrid_rejects_canvas_handle() {
        let f = VelloHybridSurfaceFactory::default();
        assert!(!f.supports(&canvas_handle(), RenderBackend::VelloHybrid));
    }

    #[test]
    #[cfg(feature = "vello-hybrid")]
    fn vello_hybrid_rejects_wrong_backend() {
        let f = VelloHybridSurfaceFactory::default();
        let handle = RawHandle::RawWindowHandle(Box::new(42u32));
        assert!(!f.supports(&handle, RenderBackend::VelloGpu));
        assert!(!f.supports(&handle, RenderBackend::TinySkia));
    }

    // ── WgpuInstancedSurfaceFactory ───────────────────────────────────────────

    #[test]
    #[cfg(feature = "wgpu-instanced")]
    fn wgpu_instanced_supports_raw_window_handle() {
        let f = WgpuInstancedSurfaceFactory::new();
        let handle = RawHandle::RawWindowHandle(Box::new(42u32));
        assert!(f.supports(&handle, RenderBackend::InstancedWgpu));
    }

    #[test]
    #[cfg(feature = "wgpu-instanced")]
    fn wgpu_instanced_rejects_canvas_handle() {
        let f = WgpuInstancedSurfaceFactory::new();
        assert!(!f.supports(&canvas_handle(), RenderBackend::InstancedWgpu));
    }

    #[test]
    #[cfg(feature = "wgpu-instanced")]
    fn wgpu_instanced_rejects_wrong_backend() {
        let f = WgpuInstancedSurfaceFactory::new();
        let handle = RawHandle::RawWindowHandle(Box::new(42u32));
        assert!(!f.supports(&handle, RenderBackend::VelloGpu));
        assert!(!f.supports(&handle, RenderBackend::TinySkia));
    }

    // ── UrxSurfaceFactory ─────────────────────────────────────────────────────

    #[test]
    #[cfg(feature = "urx")]
    fn urx_surface_factory_supports_all_urx_backends_only_on_native_handles() {
        let f = UrxSurfaceFactory::new();
        let handle = RawHandle::RawWindowHandle(Box::new(42u32));

        for backend in [
            RenderBackend::UrxCpu,
            RenderBackend::UrxWgpu,
            RenderBackend::UrxHybrid,
            RenderBackend::UrxWgpuFull,
        ] {
            assert!(f.supports(&handle, backend));
            assert!(!f.supports(&canvas_handle(), backend));
        }

        assert!(!f.supports(&handle, RenderBackend::VelloGpu));
        assert!(!f.supports(&handle, RenderBackend::InstancedWgpu));
    }

    // ── Canvas2dSurfaceFactory ────────────────────────────────────────────────

    #[test]
    fn canvas2d_never_supports() {
        let f = Canvas2dSurfaceFactory::new();
        // Canvas2d factory always returns false on native — no matching backend.
        assert!(!f.supports(&canvas_handle(), RenderBackend::VelloGpu));
        assert!(!f.supports(&canvas_handle(), RenderBackend::TinySkia));
        let handle = RawHandle::RawWindowHandle(Box::new(42u32));
        assert!(!f.supports(&handle, RenderBackend::VelloGpu));
    }
}
