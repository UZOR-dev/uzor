//! uzor-render-hub: unified rendering backend hub.
//!
//! Single abstraction layer over uzor's render backends.  Apps (and
//! `uzor-framework`) talk only to this crate — they never depend on
//! `uzor-backend-*` directly.
//!
//! Responsibilities:
//! - **Detect**: pick a backend from a wgpu adapter.
//! - **Init**: per-backend wgpu device features / limits / MSAA / fps defaults.
//! - **Create**: instantiate the right `WindowRenderState` via a factory.
//! - **Submit**: dispatch frame submission across backends.
//! - **Metrics**: collect frame_time / gpu_submit / draw_calls.
//! - **Hub**: unified `RenderHub` owning pool + settings + metrics.
//!
//! # Cargo features
//!
//! The default includes URX 2D and 3D. Select only `urx` for 2D or
//! `all-backends` for comparisons. The `gpu` feature provides a shared
//! wgpu device pool and swapchain without selecting a renderer.
//! URX CPU also supports a software presenter without a GPU device.
//! [`RenderBackend`] keeps every variant in every build; use
//! [`is_backend_compiled`] to ask whether a variant is usable.

pub mod backend;
pub mod detect;
pub mod hub;
pub mod metrics;
pub mod factory;
#[cfg(feature = "gpu")]
mod gpu;
pub mod submit;
#[cfg(feature = "urx")]
pub mod submit_urx;
#[cfg(feature = "urx-3d")]
pub mod compose;
pub mod runtime;
pub mod surface;
pub mod factories;
pub mod retained;
#[cfg(feature = "urx")]
pub mod urx_engine_handle;
#[cfg(all(not(target_arch = "wasm32"), feature = "gpu"))]
pub mod prewarm;

pub use backend::{is_backend_compiled, RenderBackend, RenderFamily};
pub use detect::{
    default_perf, no_adapter_backend_for_family, resolve_render_family,
    resolve_render_family_from_process_env, PerfDefaults, RecommendedBackend,
};
#[cfg(feature = "gpu")]
pub use detect::{detect, detect_backend, detect_backend_for_family, detect_backend_urx, GpuInfo};

// URX cold-start skeleton types — re-exported so consumers
// (tessera-window etc.) don't need a direct `uzor-urx-core` dep
// just to pass a spec into `WindowRenderState::paint_skeleton`.
pub use uzor_urx_core::{SkeletonSpec, SkeletonFrame};
pub use hub::{BackendPool, HubError, PerfSettings, RenderHub};
pub use metrics::RenderMetrics;
pub use factory::{BackendContext, Submit3DError, WindowRenderState};
#[cfg(feature = "gpu")]
pub use gpu::{GpuDevicePool, RenderSurface};
#[cfg(feature = "gpu")]
pub use wgpu;
#[cfg(feature = "urx")]
pub use uzor_urx_wgpu::{NativeUrxRenderer, Viewport as UrxViewport};
#[cfg(feature = "urx-3d")]
pub use factory::UrxCapture3D;
pub use retained::RetainedCache;
#[cfg(feature = "urx-3d")]
pub use compose::{
    CachedOverlayJob, Compose3DJob, ComposeParticlesJob, ComposedOutcome,
    submit_urx_composed, submit_urx_composed_with_scene, submit_particles_composed,
};
#[cfg(feature = "urx")]
pub use urx_engine_handle::UrxEngineHandle;
pub use submit::{submit_frame, SubmitOutcome, SubmitParams};
#[cfg(feature = "urx")]
pub use submit_urx::{submit_urx_regions, RegionSubmitOutcome};
pub use uzor::layout::window::SoftwarePresenter;
pub use runtime::RuntimeBackend;
pub use surface::{RenderSurfaceFactory, SurfaceError, SurfaceSize};
pub use factories::Canvas2dSurfaceFactory;

#[cfg(all(not(target_arch = "wasm32"), feature = "tiny-skia"))]
pub use factories::TinySkiaSurfaceFactory;
#[cfg(all(not(target_arch = "wasm32"), feature = "vello-cpu"))]
pub use factories::VelloCpuSurfaceFactory;
#[cfg(all(not(target_arch = "wasm32"), feature = "vello-gpu"))]
pub use factories::{VelloGpuSurfaceFactory, GpuPrewarm, prewarm_vello_gpu, build_renderer};
#[cfg(all(not(target_arch = "wasm32"), feature = "vello-hybrid"))]
pub use factories::VelloHybridSurfaceFactory;
#[cfg(all(not(target_arch = "wasm32"), feature = "wgpu-instanced"))]
pub use factories::WgpuInstancedSurfaceFactory;
#[cfg(all(not(target_arch = "wasm32"), feature = "urx"))]
pub use factories::UrxSurfaceFactory;
#[cfg(all(not(target_arch = "wasm32"), feature = "gpu"))]
pub use factories::{GpuDeviceReady, prewarm_device, build_surface_from_device};
#[cfg(all(not(target_arch = "wasm32"), feature = "vello-gpu"))]
pub use factories::build_renderer_with_cache;
#[cfg(all(not(target_arch = "wasm32"), feature = "gpu"))]
pub use prewarm::{prewarm, prewarm_supported, app_pipeline_cache_dir, PipelineCacheStore, Prewarmed, PrewarmOptions, PrewarmTimings};
