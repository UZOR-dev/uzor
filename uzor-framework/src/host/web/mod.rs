//! Web (browser) host shell — brief F10 (design §2.4, §5.4, §5.5).
//!
//! DOM listeners, a RAF driver and a window command executor serve both painters.
//! With the `web-urx` feature, pass `WebOptions::default().urx_cpu()` to
//! [`run_web_with`] to rasterize the whole window in URX CPU. The browser
//! copies the finished RGBA frame into the canvas with `putImageData`.
//! The default painter still draws primitives directly through Canvas2D.
//!
//! The driver compiles on any target the `web` feature builds. It only
//! *runs* in a browser (`wasm32-unknown-unknown`).

#[cfg(feature = "a11y-dom")]
mod aria;
#[cfg(feature = "dev-control")]
mod dev_bridge;
mod executor;
mod ime;
mod listeners;
mod paint;
mod raf;
mod translate;

#[cfg(all(test, feature = "automation"))]
mod touch_tests;

pub use raf::{run_web, run_web_with, start_web, WebOptions};
#[cfg(feature = "dev-control")]
pub use dev_bridge::{dev_requested, WebDevControl};

/// Colour-emoji fallback for canvas text: the font families every `set_font` gets, and the
/// lazy loader of the bundled subset (a separate asset, not in the wasm).
pub use uzor_render_canvas2d::emoji;

use crate::types::bus::HostCaps;
use crate::types::error::FrameworkError;

/// What the web host reports on `WindowInput::Created`.
///
/// `multi_window: false` is the degradation flag: the kernel keeps drag-out
/// inside the page as a floating window instead of spawning a second OS window.
pub const WEB_CAPS: HostCaps = HostCaps {
    multi_window: false,
    os_resize_bezel: false,
    clipboard_async: true,
};

/// A DOM or canvas failure while installing the web host.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct WebHostError {
    message: String,
}

impl WebHostError {
    pub(super) fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl From<WebHostError> for FrameworkError {
    fn from(err: WebHostError) -> Self {
        FrameworkError::Host(err.message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_caps_are_the_single_canvas_contract() {
        assert!(!WEB_CAPS.multi_window);
        assert!(!WEB_CAPS.os_resize_bezel);
        assert!(WEB_CAPS.clipboard_async);
    }
}
