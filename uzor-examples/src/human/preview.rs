//! A single offline document owned by its worker thread. The window owner is
//! disabled and never shown. Only this WebView can supply preview bytes.
use std::{cell::Cell,num::NonZeroIsize,path::Path,sync::{Arc,atomic::{AtomicUsize,Ordering}}};
use windows::{core::w,Win32::{
    Foundation::HWND,System::Com::STREAM_SEEK_SET,
    UI::{Shell::{SHCreateMemStream,IStream_Size},WindowsAndMessaging::*},
}};
use wry::{WebView,WebViewBuilder,WebViewExtWindows,NewWindowResponse,
    raw_window_handle::{HandleError,HasWindowHandle,RawWindowHandle,Win32WindowHandle,WindowHandle}};
use webview2_com::{CapturePreviewCompletedHandler,Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG};
use uzor_export::RgbaImage;

// CapturePreview supplies a PNG. A frame belongs to this WebView only. Release
// the temporary URX handle immediately, including when a newer capture wins.
pub fn decode_preview(bytes:&[u8])->Option<RgbaImage>{
    if bytes.get(..8)?!=b"\x89PNG\r\n\x1a\n"||bytes.get(12..16)?!=b"IHDR"{return None;}
    let w=u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
    let h=u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
    if w==0||h==0||w.checked_mul(h)?>8_388_608{return None;}
    let id=uzor_urx_image::decode_and_register(bytes).ok()?;
    let data=uzor_urx_image::lookup_image(id);
    uzor_urx_image::unregister_image(id);
    let image=Arc::into_inner(data?)?;
    if (image.width,image.height)!=(w,h){return None;}
    // ImagePainter accepts straight alpha. Most WebView pixels are opaque.
    let mut rgba=image.bytes;
    for pixel in rgba.chunks_exact_mut(4){
        let alpha=u32::from(pixel[3]);
        if (1..255).contains(&alpha){
            for v in &mut pixel[..3]{*v=((u32::from(*v)*255+alpha/2)/alpha).min(255) as u8;}
        }
    }
    Some(RgbaImage{width:w,height:h,rgba})
}


// This revision of URX interns a changed RGBA plane globally. Bound the total
// presented payload, even across repeated mounts. Do not release foreign IDs.
pub const BUDGET:usize=96<<20;
static PRESENTED:AtomicUsize=AtomicUsize::new(0);

pub fn used()->usize { PRESENTED.load(Ordering::Relaxed) }

pub fn replace(current:&mut Option<RgbaImage>,image:RgbaImage)->Result<(),String>{
    if current.as_ref().is_some_and(|p|p.width==image.width&&p.height==image.height&&p.rgba==image.rgba){
        return Ok(());
    }
    PRESENTED.fetch_update(Ordering::Relaxed,Ordering::Relaxed,|n|{
        n.checked_add(image.rgba.len()).filter(|v|*v<=BUDGET)
    }).map_err(|_|"presentation budget exhausted, restart the isolated host")?;
    *current=Some(image);
    Ok(())
}

struct Owner(HWND);
impl HasWindowHandle for Owner{
    fn window_handle(&self)->Result<WindowHandle<'_>,HandleError>{
        let id=NonZeroIsize::new(self.0.0 as isize).ok_or(HandleError::Unavailable)?;
        // The owner and webview have the same thread lifetime. Drop the webview first.
        Ok(unsafe{WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(id)))})
    }
}
impl Drop for Owner{
    fn drop(&mut self){unsafe{let _=DestroyWindow(self.0);}}
}

pub struct Page{
    pub web:WebView,
    _owner:Owner,
    busy:std::rc::Rc<Cell<bool>>,
}

impl Page{
    pub fn create(path:&Path,boot:&str,receive:impl Fn(&str)+'static)->Result<Self,String>{
        let owner=Owner(unsafe{
            CreateWindowExW(WS_EX_NOACTIVATE|WS_EX_TOOLWINDOW,w!("STATIC"),w!("Uzor offline surface"),
                WS_POPUP|WS_DISABLED,0,0,1,1,None,None,None,None).map_err(|e|e.to_string())?
        });
        let data=std::fs::read(path).map_err(|e|e.to_string())?;
        let web=WebViewBuilder::new().with_incognito(true).with_devtools(false).with_focused(false).with_clipboard(false)
            .with_custom_protocol("uzorpage".into(),move|_,req|{
                let ok=req.uri().path()=="/"&&req.method()=="GET";
                wry::http::Response::builder().status(if ok{200}else{404})
                    .header("Content-Type","text/html; charset=utf-8")
                    .header("Content-Security-Policy","default-src 'none'; script-src 'unsafe-inline' 'wasm-unsafe-eval' blob: data:; style-src 'unsafe-inline'; font-src data:; img-src data: blob:; media-src data: blob:; connect-src 'none'; form-action 'none'; base-uri 'none'")

                    .body(std::borrow::Cow::Owned(if ok{data.clone()}else{vec![]})).unwrap()
            })
            .with_navigation_handler(|url|matches!(url.as_str(),"http://uzorpage.localhost/"|"uzorpage://localhost/"|"about:blank"))
            .with_new_window_req_handler(|_,_|NewWindowResponse::Deny)
            .with_initialization_script_for_main_only(boot.to_owned(),true)
            .with_ipc_handler(move|req|receive(req.body()))
            .with_url("uzorpage://localhost/").build_as_child(&owner).map_err(|e|e.to_string())?;
        Ok(Self{web,_owner:owner,busy:Default::default()})
    }
    pub fn pending(&self)->bool { self.busy.get() }
    pub fn capture(&self,ready:impl Fn(RgbaImage)+'static){
        if self.busy.get(){return;}
        let Some(stream)=(unsafe{SHCreateMemStream(None)})else{return;};
        let read=stream.clone();
        let busy=self.busy.clone();
        let callback=CapturePreviewCompletedHandler::create(Box::new(move|result|{
            busy.set(false);
            if result.is_err(){return Ok(());}
            unsafe{
                let len=IStream_Size(&read)?;
                if len==0||len>32*1024*1024{return Ok(());}
                read.Seek(0,STREAM_SEEK_SET,None)?;
                let mut bytes=vec![0u8;len as usize];
                let mut used=0;
                read.Read(bytes.as_mut_ptr().cast(),len as u32,Some(&mut used)).ok()?;
                if let Some(p)=decode_preview(&bytes[..used as usize]){
                    ready(p);
                }
            }
            Ok(())
        }));
        self.busy.set(true);
        if unsafe{self.web.webview().CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,&stream,&callback)}.is_err(){
            self.busy.set(false);
        }
    }
}
