//! Opt-in placement for a native dev session. Never used as a capture rectangle.

use std::path::Path;
use serde_json::json;

const FILE: &str = "capture-window.json";

/// Saved physical origin and logical client size for the main dev window.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Placement {
    /// Physical desktop coordinates, including negative monitor origins.
    pub origin: (i32,i32),
    /// Logical window size as expected by winit.
    pub size: (u32,u32),
}

impl Placement {
    fn decode(bytes: &[u8]) -> Option<Self> {
        let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
        if v["version"] != 1 { return None }
        let origin = serde_json::from_value(v["origin"].clone()).ok()?;
        let size: (u32,u32) = serde_json::from_value(v["logical_size"].clone()).ok()?;
        if ![size.0,size.1].iter().all(|n| (1..=16384).contains(n)) { return None }
        Some(Self { origin,size })
    }

    /// Ignore stale placement if the target display is no longer connected.
    pub fn load(dir: &Path) -> Option<Self> {
        let bytes = std::fs::read(dir.join(FILE)).ok()?;
        let value = Self::decode(&bytes)?;
        let (x,y) = value.origin;
        // SAFETY: POINT is passed by value. MONITOR_DEFAULTTONULL returns
        // NULL when this title bar would be off the virtual desktop.
        let monitor = unsafe { MonitorFromPoint(Point { x,y }, 0) };
        (monitor != 0).then_some(value)
    }

    /// Snapshot one visible, restored window of the explicitly selected process.
    pub fn remember(dir: &Path, pid: u32, hwnd: usize) -> Result<Self,String> {
        let mut owner = 0;
        let mut outer = [0i32;4];
        let mut client = [0i32;4];
        // SAFETY: user32 validates the opaque HWND, outputs point at local
        // DWORD and RECT storage. This command runs in the CLI, not the app.
        let dpi = unsafe {
            if hwnd == 0 || pid == 0 || GetWindowThreadProcessId(hwnd,&mut owner)==0 || owner!=pid
                || IsWindowVisible(hwnd)==0 || IsIconic(hwnd)!=0 || IsZoomed(hwnd)!=0 {
                return Err("select a visible restored window of this process".into());
            }
            let old = SetThreadDpiAwarenessContext(-4); // PER_MONITOR_AWARE_V2
            if old == 0 { return Err("cannot read physical coordinates".into()) }
            let ok = GetWindowRect(hwnd,outer.as_mut_ptr()) != 0
                && GetClientRect(hwnd,client.as_mut_ptr()) != 0;
            let dpi = GetDpiForWindow(hwnd);
            SetThreadDpiAwarenessContext(old);
            if !ok || dpi==0 { return Err("cannot measure window".into()) }
            dpi
        };
        let logical = |n:i32| (n as f64 * 96. / dpi as f64).round() as u32;
        let data = json!({"version":1,"origin":[outer[0],outer[1]],
            "logical_size":[logical(client[2]),logical(client[3])]});
        let bytes = data.to_string();
        let value = Self::decode(bytes.as_bytes()).ok_or("invalid placement")?;
        let path = dir.join(FILE);
        if path.is_symlink() { return Err("unexpected placement symlink".into()) }
        std::fs::write(path,bytes).map_err(|e| e.to_string())?;
        Ok(value)
    }
}

#[repr(C)]
struct Point { x:i32, y:i32 }

#[link(name = "user32")]
extern "system" {
    fn MonitorFromPoint(point:Point, flags:u32) -> usize;
    fn GetWindowRect(hwnd:usize, out:*mut i32) -> i32;
    fn GetClientRect(hwnd:usize, out:*mut i32) -> i32;
    fn GetWindowThreadProcessId(hwnd:usize, pid:*mut u32) -> u32;
    fn GetDpiForWindow(hwnd:usize) -> u32;
    fn SetThreadDpiAwarenessContext(ctx:isize) -> isize;
    fn IsWindowVisible(hwnd:usize) -> i32;
    fn IsIconic(hwnd:usize) -> i32;
    fn IsZoomed(hwnd:usize) -> i32;
}

#[test]
fn negative_origins_and_invalid_sizes() {
    let v = Placement::decode(br#"{"version":1,"origin":[-1200,-40],"logical_size":[804,621]}"#).unwrap();
    assert_eq!(v.origin,(-1200,-40));
    assert!(Placement::decode(br#"{"version":1,"origin":[1,2],"logical_size":[0,1]}"#).is_none());
    assert!(Placement::decode(b"").is_none());
}
