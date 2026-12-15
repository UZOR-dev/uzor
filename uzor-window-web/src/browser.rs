//! Browser services independent of window ownership and the rendering backend.
use js_sys::{Array, Uint8Array};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{Blob, BlobPropertyBag, HtmlAnchorElement, Url};

/// Request one file download during a user action. The return value reports
/// dispatch, since a page cannot observe acceptance of the download dialog.
pub fn download(filename: &str, mime: &str, bytes: &[u8]) -> Result<(), JsValue> {
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("No browser window"))?;
    let doc = window.document().ok_or_else(|| JsValue::from_str("No browser document"))?;
    let link: HtmlAnchorElement = doc.create_element("a")?.dyn_into()?;
    let options = BlobPropertyBag::new();
    options.set_type(mime);
    let parts = Array::of1(&Uint8Array::from(bytes));
    let blob = Blob::new_with_u8_array_sequence_and_options(&parts, &options)?;
    let url = Url::create_object_url_with_blob(&blob)?;
    link.set_href(&url);
    link.set_download(filename);
    link.click();

    // Let the browser consume the URL before revoking it, even on mobile.
    let handle = url.clone();
    let release = Closure::once(move || { let _ = Url::revoke_object_url(&handle); });
    if window.set_timeout_with_callback_and_timeout_and_arguments_0(
        release.as_ref().unchecked_ref(), 30_000,
    ).is_ok() {
        release.forget();
    } else {
        let _ = Url::revoke_object_url(&url);
    }
    Ok(())
}
