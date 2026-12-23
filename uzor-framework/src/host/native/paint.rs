//! Host paint path through `uzor-render-hub` (design §5.5).

use color::{AlphaColor, Srgb};
use uzor::render::RetainedSurface;
use uzor_render_hub::{submit_frame, RenderHub, SubmitParams, WindowRenderState};

use crate::runtime::Runtime;
use crate::types::error::FrameworkError;
use crate::types::frame::FrameRequest;
use crate::{App, Spec};

/// Paint one [`FrameRequest`] into the window's render state and submit.
pub fn paint_frame<S, A>(
    runtime: &mut Runtime<S, A>,
    hub: &mut RenderHub,
    render_state: &mut WindowRenderState,
    req: &FrameRequest,
) -> Result<(), FrameworkError>
where
    S: Spec,
    A: App<Spec = S>,
{
    let (width, height) = (req.size.width, req.size.height);
    if width == 0 || height == 0 { return Err(FrameworkError::Host("zero-sized frame".into())); }
    if render_state.surface_config_size() != (width, height) {
        render_state.resize_surface(width, height);
        if render_state.surface_config_size() != (width, height) {
            return Err(FrameworkError::Host("frame exceeds surface limits".into()));
        }
    }
    render_state.begin_frame();

    for (scope, bits) in &req.invalidations {
        render_state.retained_cache_mut().invalidate(*scope, *bits);
    }

    // Inline backends: all regions in one context (design §5.5). The
    // VelloGpu multi-scene branch is equivalent when regions.len() <= 1;
    // for multiple regions we still paint each into the same context so
    // every compiled backend works without a second Scene allocation.
    let urx = render_state.backend().is_urx();
    let dpr = if req.dpr.is_finite() && req.dpr > 0.0 { req.dpr } else { 1.0 };
    let painted = render_state.with_render_context_at_dpr(dpr, |ctx| {
        if urx {
            begin_urx_viewport(ctx, width, height, dpr, req.background);
        }
        if req.regions.is_empty() {
            runtime.paint(req, ctx);
        } else {
            for r in &req.regions {
                let mut region_req = req.clone();
                region_req.regions = smallvec::smallvec![*r];
                runtime.paint(&region_req, ctx);
            }
        }
    });
    if painted.is_none() {
        return Err(FrameworkError::Host(format!("missing paint context for {:?}", render_state.backend())));
    }

    let msaa = hub.settings().msaa_samples;
    let outcome = submit_frame(
        render_state,
        SubmitParams {
            base_color: color_from_u32(req.background),
            msaa_samples: msaa,
        },
    );
    hub.update_metrics(outcome.metrics);
    if outcome.surface_lost {
        return Err(FrameworkError::Host(format!(
            "surface lost for window {:?}",
            req.window
        )));
    }
    Ok(())
}

/// Clear the physical target before entering logical coordinates exactly once.
fn begin_urx_viewport(ctx: &mut dyn uzor::render::RenderContext, width: u32, height: u32, dpr: f64, background: u32) {
    if background & 0xff != 0 {
        ctx.save();
        ctx.set_fill_color(&format!("#{:08x}", background));
        ctx.fill_rect(0.0, 0.0, width as f64, height as f64);
        ctx.restore();
    }
    ctx.scale(dpr, dpr);
}

/// `FrameRequest.background` is `0xRRGGBBAA`.
fn color_from_u32(rgba: u32) -> AlphaColor<Srgb> {
    let r = ((rgba >> 24) & 0xff) as f32 / 255.0;
    let g = ((rgba >> 16) & 0xff) as f32 / 255.0;
    let b = ((rgba >> 8) & 0xff) as f32 / 255.0;
    let a = (rgba & 0xff) as f32 / 255.0;
    AlphaColor::new([r, g, b, a])
}

#[cfg(all(test, feature = "native-urx"))]
mod tests {
    use super::*;
    use uzor::layout::window::SoftwarePresenter;
    use uzor::render::RenderContext;
    use uzor_render_hub::{NativeUrxRenderer, UrxViewport, wgpu};
    use crate::host::native::capture_screenshot_texture;

    struct Recorder;
    impl SoftwarePresenter for Recorder {
        fn resize(&mut self, _: u32, _: u32) {}
        fn present(&mut self, bytes: &[u8], w: u32, h: u32) {
            assert_eq!(bytes.len(), (w*h*4) as usize);
        }
    }

    fn pattern(ctx: &mut dyn RenderContext, w: u32, h: u32, dpr: f64) {
        begin_urx_viewport(ctx, w, h, dpr, 0);
        let (width,height) = (w as f64/dpr,h as f64/dpr);
        ctx.set_fill_color("#12426e");
        ctx.fill_rect(0.,0.,width,height);
        ctx.set_fill_color("#ff3300");
        ctx.fill_rect(width-10.,height-10.,10.,10.);
        ctx.set_fill_color("#00ff00");
        ctx.fill_rect(width/2.-2.,height/2.-2.,4.,4.);
    }

    // Only the test fixture has guaranteed opaque coverage. Real window tickets
    // permit arbitrary transparency as long as some visible content exists.
    fn verify(pixels: &[u8], w: u32, h: u32, scale: u32) -> Result<(), &'static str> {
        if pixels.len()!=(w*h*4) as usize {return Err("wrong size");}
        if pixels.chunks_exact(4).all(|p|p[3]==0) {return Err("empty");}
        let at=|x:u32,y:u32| &pixels[((y*w+x)*4) as usize..][..4];
        // The analytic corner filter blends the last sample with its neighbours.
        // Require coverage there and exact colours just inside the edges.
        if [at(0,0),at(w-1,0),at(0,h-1),at(w-1,h-1)].iter().any(|p|p[3]==0) ||
            at(2,2)!=[18,66,110,255] || at(w-3,2)!=[18,66,110,255] ||
            at(2,h-3)!=[18,66,110,255] || at(w-3,h-3)!=[255,51,0,255] {return Err("clipped");}
        if at(w/2,h/2)!=[0,255,0,255] || at(w-10*scale,h-4)[0]<128 ||
            at(w-10*scale-1,h-4)[0]>=128 || at(w-4,h-10*scale)[0]<128 ||
            at(w-4,h-10*scale-1)[0]>=128 {return Err("wrong scale");}
        Ok(())
    }

    #[test]
    fn native_urx_rejects_empty_and_corner_only_fixtures() {
        let (w,h)=(1170,2532);
        let mut pixels=vec![0;(w*h*4) as usize];
        assert_eq!(verify(&pixels,w,h,3),Err("empty"));
        for y in 0..844 {
            for px in pixels[y*1170*4..][..390*4].chunks_exact_mut(4) {
                px.copy_from_slice(&[18,66,110,255]);
            }
        }
        assert_eq!(verify(&pixels,w,h,3),Err("clipped"));
    }

    #[test]
    fn native_urx_software_validates_scale_and_presentation_after_resize() {
        let mut rs=WindowRenderState::new_urx_cpu(390,844,Box::new(Recorder));
        assert_eq!(rs.backend(),uzor::RenderBackend::UrxCpu);
        assert!(rs.gpu_handles().is_none());
        for (w,h,scale) in [(390,844,1),(1170,2532,3),(960,600,2)] {
            rs.resize_surface(w,h);
            assert!(!rs.urx_frame_presented());
            rs.begin_frame();
            rs.with_render_context_at_dpr(scale as f64,|ctx| {
                assert_eq!(ctx.dpr(),scale as f64);
                pattern(ctx,w,h,scale as f64);
            }).unwrap();
            assert!(!rs.urx_frame_presented());
            let outcome=submit_frame(&mut rs,SubmitParams{base_color:color_from_u32(0),msaa_samples:1});
            assert!(!outcome.surface_lost);
            assert!(rs.urx_frame_presented());
            let (rgba,width,height)=rs.software_readback().unwrap();
            assert_eq!((width,height),(w,h));
            eprintln!("checking physical target {w}x{h} at DPR {scale}");
            verify(&rgba,w,h,scale).unwrap();
            assert_eq!(verify(&rgba,w,h,scale+1),Err("wrong scale"));
        }
    }

    #[test]
    fn native_urx_same_surface_recovers_after_failed_present_and_visibility_return() {
        use crate::{Ticket, WindowId};
        use super::super::{capture_queue::Captures, screenshot::{visible_frame, encode_window_png}};
        use std::{sync::Arc, time::{Instant, Duration}};
        use winit::event::WindowEvent;
        struct Gate(bool);
        impl SoftwarePresenter for Gate {
            fn resize(&mut self, _: u32, _: u32) {}
            fn present(&mut self, _: &[u8], _: u32, _: u32) { unreachable!() }
            fn try_present(&mut self, _: &[u8], _: u32, _: u32) -> bool {
                std::mem::replace(&mut self.0, true)
            }
        }
        let win = WindowId::FIRST;
        let mut rs = WindowRenderState::new_urx_cpu(960, 600, Box::new(Gate(false)));
        let mut q = Captures::default();
        q.open(win);
        let mut now = Instant::now();
        q.request(win, Ticket(9001), now);
        let paint = |rs: &mut WindowRenderState, w, h| {
            rs.begin_frame();
            rs.with_render_context_at_dpr(1., |ctx| pattern(ctx, w, h, 1.)).unwrap();
            submit_frame(rs, SubmitParams { base_color: color_from_u32(0), msaa_samples: 1 });
            rs.urx_frame_presented()
        };
        assert_eq!(q.presented(win, paint(&mut rs, 960, 600)), 0);
        assert!(!q.window_event(win, &WindowEvent::Occluded(true)));
        assert!(q.finish(now, false, |_, _| unreachable!()).answers.is_empty());
        now += Duration::from_secs(4);
        let expired = q.finish(now, false, |_, _| unreachable!());
        assert_eq!(expired.answers, [(win, Ticket(9001), Err("window occluded"))]);
        assert!(q.window_event(win, &WindowEvent::Occluded(false)));
        for (i, (w, h)) in [(960, 600), (960, 600), (800, 520)].into_iter().enumerate() {
            if i == 2 {
                rs.resize_surface(w, h);
                q.window_event(win, &WindowEvent::Resized(winit::dpi::PhysicalSize::new(w, h)));
                assert!(!q.readable(win));
            }
            let ticket = Ticket(9002 + i as u64);
            q.request(win, ticket, now);
            assert_eq!(q.presented(win, paint(&mut rs, w, h)), 1 + i as u64);
            let batch = q.finish(now, false, |_, _| {
                let (rgba, width, height) = rs.software_readback().unwrap();
                assert!(visible_frame(&rgba, width, height, (w, h)));
                verify(&rgba, w, h, 1).unwrap();
                Ok(Arc::from(encode_window_png(rgba, width, height).unwrap()))
            });
            assert_eq!(batch.answers.len(), 1);
            let (id, reply, png) = &batch.answers[0];
            assert_eq!((*id, *reply), (win, ticket));
            let bytes = png.as_ref().unwrap();
            let reader = png::Decoder::new(std::io::Cursor::new(bytes.as_ref())).read_info().unwrap();
            assert_eq!((reader.info().width, reader.info().height), (w, h));
            eprintln!("recovered {ticket:?} {w}x{h} frame {}", i + 1);
        }
    }

    #[test]
    #[ignore = "requires a hardware URX adapter"]
    fn native_urx_gpu_reads_the_submitted_scaled_target() {
        let auto=super::super::window_create::build_hub(None);
        assert!(auto.active().is_urx());
        eprintln!("default backend {:?}",auto.active());
        let ready=uzor_render_hub::prewarm_device().unwrap();
        let gpu=&ready.gpu_pool.devices[ready.dev_id];
        let info=gpu.adapter().get_info();
        eprintln!("URX hardware {} {:?} {:?}",info.name,info.backend,info.device_type);
        assert!(matches!(info.device_type,wgpu::DeviceType::IntegratedGpu|wgpu::DeviceType::DiscreteGpu));
        let format=wgpu::TextureFormat::Rgba8Unorm;
        let mut renderer=NativeUrxRenderer::with_sample_count(gpu.device.clone(),gpu.queue.clone(),format,4);
        let mut ctx=uzor_render_urx::UrxRenderContext::new(1.);
        for (width,height,scale) in [(960,600,1),(960,600,1),(800,520,1),(960,600,2),(1170,2532,3)] {
            ctx.begin_frame_at_dpr(width,height,scale as f64);
            pattern(&mut ctx,width,height,scale as f64);
            let texture=gpu.device.create_texture(&wgpu::TextureDescriptor {
                label:Some("URX readback target"),
                size:wgpu::Extent3d{width,height,depth_or_array_layers:1},
                mip_level_count:1,sample_count:1,dimension:wgpu::TextureDimension::D2, format,
                usage:wgpu::TextureUsages::RENDER_ATTACHMENT|wgpu::TextureUsages::COPY_SRC,
                view_formats:&[],
            });
            let view=texture.create_view(&Default::default());
            let mut enc=gpu.device.create_command_encoder(&Default::default());
            renderer.render_retained_into_encoder(ctx.scene(),ctx.revision(),&mut enc,&view,
                UrxViewport{width,height}).unwrap();
            gpu.queue.submit(Some(enc.finish()));
            let (rgba,w,h)=capture_screenshot_texture(&gpu.device,&gpu.queue,&texture,None).unwrap();
            assert_eq!((w,h),(width,height));
            eprintln!("checking physical target {w}x{h} at DPR {scale}");
            verify(&rgba,w,h,scale).unwrap();
            assert_eq!(verify(&rgba,w,h,scale+1),Err("wrong scale"));
        }
    }
}
