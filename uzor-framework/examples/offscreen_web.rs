//! Browser smoke for the CPU rasterizer used by headless frames and automation.
//! Build for wasm32-unknown-unknown with web,automation and pass the module
//! through wasm-bindgen --target web. From a module on the same origin,
//! check the cold glyph cache, scanline and tile paths, then the warm cache.
//! Each call returns 192 x 64 pixels with straight alpha.
//!
//! ```js
//! import init, {frame} from "./offscreen_web.js";
//! await init();
//! const ink = bytes => bytes.filter((n, i) => i % 4 === 3 && n !== 0).length;
//! const text = frame(0);
//! const row = 192 * 32 * 4;
//! if (!ink(text.slice(0, row)) || !ink(text.slice(row))) throw Error("missing text");
//! if (ink(frame(1)) !== 80 || ink(frame(2)) !== 8192) throw Error("rect coverage");
//! const again = frame(0);
//! if (again.some((n, i) => n !== text[i])) throw Error("text changed");
//! ```
#![cfg(target_arch = "wasm32")]

use uzor::render::{Painter, ShapeHelpers, TextBaseline, TextRenderer};
use uzor_render_urx::{offscreen, UrxRenderContext};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn frame(kind: u8) -> Result<Vec<u8>, JsValue> {
    let mut ctx = UrxRenderContext::new(1.0);
    ctx.begin_frame(192, 64);
    ctx.set_fill_color("#3388cc");
    match kind {
        0 => {
            ctx.set_font("18px Roboto");
            ctx.set_text_baseline(TextBaseline::Alphabetic);
            ctx.fill_text("URX 123", 8.0, 24.0);
            ctx.fill_text("Пример", 8.0, 52.0);
        }
        1 => ctx.fill_rect(4.0, 6.0, 8.0, 10.0),
        2 => {
            // Exceed the default tile routing threshold with solid rects.
            for x in 0..64 {
                ctx.fill_rect(f64::from(x * 3), 0.0, 2.0, 64.0);
            }
        }
        _ => return Err(JsValue::from_str("unknown frame")),
    }
    let pixels = offscreen::rasterize(&ctx, [0; 4]).map_err(|e| JsValue::from_str(&e))?;
    Ok(offscreen::straight_rgba(&pixels))
}
