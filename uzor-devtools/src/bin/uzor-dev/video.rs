//! Window-only recording. Never select a monitor or resolve targets by title.
//! The WGC source and encoder run separately: idle windows produce no updates,
//! but a movie must still include pauses and stop on time.
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::ExitCode;

pub(super) const USAGE: &str = r#"Windows, FFmpeg with gfxcapture on PATH:
  uzor-dev --pid PID video [hwnd=N] [duration_ms=15000] [fps=30] [cursor=false] [stop_file=PATH] -o demo.mov
  uzor-dev --pid PID screenshot source=compositor [hwnd=N] [cursor=false] -o shot.png
MOV keeps straight alpha (lossless Animation), WebM is VP9 with alpha, MP4 is opaque H.264.
Frames retain the compositor geometry and alpha. No desktop fallback."#;

pub(super) fn run(pid: Option<u32>, params: Value, out: Option<PathBuf>, still: bool) -> ExitCode {
    match Options::parse(pid, params, out, still).and_then(capture) {
        Ok(info) => {
            println!("{}", json!({"ok":true, "result":info}));
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("uzor-dev: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn capture(_: Options) -> Result<Value, String> {
    Err("compositor capture requires Windows Graphics Capture".into())
}

#[cfg_attr(not(windows), allow(dead_code))]
struct Options {
    start: Option<std::sync::mpsc::Sender<std::time::Instant>>,
    pid: u32,
    hwnd: Option<usize>,
    out: PathBuf,
    kind: String,
    fps: u32,
    frames: u32,
    cursor: bool,
    stop: Option<PathBuf>,
}

/// Notify the director only when both the selected window and the encoder are ready.
pub(super) fn shoot(pid:u32, params:Value, output:PathBuf, frames:u32,
    start:std::sync::mpsc::Sender<std::time::Instant>) -> Result<Value,String> {
    let mut opts=Options::parse(Some(pid),params,Some(output),false)?;
    opts.frames=frames;
    opts.start=Some(start);
    capture(opts)
}

impl Options {
    fn parse(pid: Option<u32>, p: Value, out: Option<PathBuf>, still: bool) -> Result<Self, String> {
        let pid = pid.filter(|&n| n > 0).ok_or("window capture needs an explicit --pid PID")?;
        let out = out.ok_or("provide -o FILE")?;
        let kind = out.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
        if (still && kind != "png") || (!still && !matches!(kind.as_str(), "mov"|"mp4"|"webm")) {
            return Err("use .png for a screenshot or .mov / .webm / .mp4 for a video".into());
        }
        let out = std::env::current_dir().map_err(|e| e.to_string())?.join(out);
        if out.exists() {
            return Err(format!("refusing to overwrite {}", out.display()));
        }
        for k in p.as_object().ok_or("expected an object")?.keys() {
            match k.as_str() {
                "cursor" | "hwnd" => {}
                "duration_ms" | "fps" | "stop_file" if !still => {}
                "source" if still => {}
                _ => return Err(format!("unexpected capture option: {k}")),
            }
        }
        let number = |key: &str, default: u64, max: u64| -> Result<u64, String> {
            let Some(v) = p.get(key) else { return Ok(default) };
            v.as_u64().filter(|n| (1..=max).contains(n))
                .ok_or_else(|| format!("{key} must be an integer in 1..={max}"))
        };
        let boolean = |key: &str| match p.get(key) {
            None => Ok(false),
            Some(v) => v.as_bool().ok_or_else(|| format!("{key} must be boolean")),
        };
        let hwnd = number("hwnd", 0, usize::MAX as u64)? as usize;
        let fps = number("fps", 30, 60)? as u32;
        let ms = number("duration_ms", 15_000, 3_600_000)?;
        let frames = if still { 1 } else { (ms * fps as u64).div_ceil(1000) as u32 };
        let stop = match p.get("stop_file") {
            Some(v) => {
                let path = PathBuf::from(v.as_str().filter(|v| !v.is_empty()).ok_or("invalid stop_file")?);
                if path.exists() || std::env::current_dir().map_err(|e| e.to_string())?.join(&path) == out {
                    return Err("stop_file must be a new, separate path".into());
                }
                Some(path)
            }
            None => None,
        };
        Ok(Self {
            pid, hwnd: (hwnd != 0).then_some(hwnd), out, kind, fps, frames,
            cursor: boolean("cursor")?, stop, start: None,
        })
    }
}

#[cfg(any(windows, test))]
struct Frame {
    w: usize,
    h: usize,
    rgba: Vec<u8>,
}

#[cfg(any(windows, test))]
impl Frame {
    // Encode the whole compositor surface. Keep straight alpha and the
    // original dimensions, including any fractional coverage at the edges.
    fn write_png(&self, out: impl std::io::Write) -> Result<(), String> {
        let mut png = png::Encoder::new(out, self.w as u32, self.h as u32);
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        let mut writer = png.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&self.rgba).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())
    }

    // PAM is a framed, uncompressed RGBA pipe, never a sequence of files.
    // Learn the physical dimensions from WGC, independent of host DPI.
    fn read(input: &mut impl std::io::BufRead) -> Result<Self, String> {
        use std::io::{BufRead, Read};
        let mut header = String::new();
        let mut capped = input.by_ref().take(256);
        while !header.ends_with("ENDHDR\n") {
            if capped.read_line(&mut header).map_err(|e| e.to_string())? == 0 {
                return Err("window stream ended or frame header was invalid".into());
            }
        }
        let field = |key: &str| header.lines().find_map(|s| s.strip_prefix(key));
        if !header.starts_with("P7\n") || field("DEPTH ") != Some("4") || field("MAXVAL ") != Some("255")
            || field("TUPLTYPE ") != Some("RGB_ALPHA") {
            return Err("expected straight RGBA8 from gfxcapture".into());
        }
        let size = |key: &str| field(key).and_then(|x| x.parse::<usize>().ok())
            .filter(|&x| x > 0 && x <= 16384).ok_or("invalid window dimensions");
        let (w, h) = (size("WIDTH ")?, size("HEIGHT ")?);
        if w * h > 40_000_000 { return Err("window exceeds the 40 MP frame limit".into()); }
        let mut rgba = vec![0; w * h * 4];
        input.read_exact(&mut rgba).map_err(|e| format!("incomplete RGBA frame: {e}"))?;
        Ok(Self { w, h, rgba })
    }
}

#[cfg(windows)]
use win::capture;

#[cfg(windows)]
mod win {
    use super::*;
    use std::io::{BufReader, Write};
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc::{sync_channel, TryRecvError};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(callback: extern "system" fn(usize, isize) -> i32, context: isize) -> i32;
        fn GetWindowThreadProcessId(hwnd: usize, pid: *mut u32) -> u32;
        fn IsWindowVisible(hwnd: usize) -> i32;
        fn IsIconic(hwnd: usize) -> i32;
        fn GetDesktopWindow() -> usize;
        fn GetShellWindow() -> usize;
    }

    fn eligible(hwnd: usize, pid: u32) -> bool {
        let mut owner = 0;
        // SAFETY: handles are opaque and user32 writes to a local DWORD.
        unsafe {
            hwnd != 0 && hwnd != GetDesktopWindow() && hwnd != GetShellWindow()
                && GetWindowThreadProcessId(hwnd, &mut owner) != 0 && owner == pid
                && IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0
        }
    }

    fn resolve(opts: &Options) -> Result<usize, String> {
        struct Search { pid: u32, matches: Vec<usize> }
        extern "system" fn visit(hwnd: usize, context: isize) -> i32 {
            // SAFETY: EnumWindows runs synchronously and never retains the pointer.
            let search = unsafe { &mut *(context as *mut Search) };
            if eligible(hwnd, search.pid) { search.matches.push(hwnd) }
            1
        }
        let mut search = Search { pid: opts.pid, matches: Vec::new() };
        // SAFETY: search lives through the final callback.
        if unsafe { EnumWindows(visit, &mut search as *mut Search as isize) } == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        if let Some(hwnd) = opts.hwnd { search.matches.retain(|&id| id == hwnd); }
        match search.matches.as_slice() {
            [hwnd] => Ok(*hwnd),
            [] => Err("no visible, restored top-level window for this PID and handle".into()),
            many => Err(format!("select one of these windows with hwnd=N: {many:?}")),
        }
    }

    struct ChildGuard(Child);
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn ffmpeg() -> Command {
        let mut cmd = Command::new("ffmpeg.exe");
        cmd.creation_flags(0x08000000) // CREATE_NO_WINDOW
            .stdin(Stdio::null()).stdout(Stdio::null())
            .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-n"]);
        cmd
    }

    // swscale's packed RGBA -> YUVA path rounds some coverage values
    // up by one. Convert only color and carry the unmodified plane
    // directly to the VP9 alpha encoder.
    fn webm(cmd: &mut Command) -> &mut Command {
        cmd.args(["-filter_complex",
            "split=2[rgb][rgba];[rgb]format=yuv420p[yuv];[rgba]alphaextract[alpha];[yuv][alpha]alphamerge,format=yuva420p",
            "-c:v", "libvpx-vp9", "-auto-alt-ref", "0", "-row-mt", "1", "-b:v", "0",
            "-qmin", "0", "-qmax", "0", "-crf", "0", "-lossless", "1", "-g", "90",
            "-deadline", "realtime", "-cpu-used", "6"])
    }

    #[test]
    #[ignore = "requires FFmpeg with libvpx-vp9 on PATH"]
    fn webm_preserves_all_256_alpha_levels() {
        // A 16x16 gradient exercises the same packed RGBA input as WGC.
        let rgba: Vec<u8> = (0..=255u8).flat_map(|alpha| [0x62, 0x71, 0x98, alpha]).collect();
        let mut cmd = ffmpeg();
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).args([
            "-f", "rawvideo", "-pix_fmt", "rgba", "-video_size", "16x16", "-i", "pipe:0",
        ]);
        let mut enc = webm(&mut cmd).args(["-f", "webm", "pipe:1"]).spawn().unwrap();
        enc.stdin.take().unwrap().write_all(&rgba).unwrap();
        let data = enc.wait_with_output().unwrap();
        assert!(data.status.success());
        let mut dec = ffmpeg().stdin(Stdio::piped()).stdout(Stdio::piped()).args([
            "-c:v", "libvpx-vp9", "-i", "pipe:0", "-vf", "alphaextract", "-f", "rawvideo", "pipe:1",
        ]).spawn().unwrap();
        dec.stdin.take().unwrap().write_all(&data.stdout).unwrap();
        let output = dec.wait_with_output().unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, (0..=255u8).collect::<Vec<_>>());
    }

    pub(super) fn capture(opts: Options) -> Result<Value, String> {
        let hwnd = resolve(&opts)?;
        // Only numeric, validated fields can reach the source filter. Never
        // supply a monitor, title regex, or bounds on the desktop.
        let filter = format!(
            "gfxcapture=hwnd={hwnd}:capture_border=1:capture_cursor={}:max_framerate={}:\
             resize_mode=scale_aspect:premultiplied=0,hwdownload,format=bgra,format=rgba",
            u8::from(opts.cursor), opts.fps
        );
        let mut source = ChildGuard(ffmpeg().args(["-filter_complex", &filter, "-threads", "1",
            "-c:v", "pam", "-enc_time_base", "filter", "-fps_mode", "passthrough",
            "-f", "image2pipe", "-flush_packets", "1", "pipe:1"])
            .stdout(Stdio::piped()).spawn().map_err(|e| format!("start FFmpeg with gfxcapture: {e}"))?);
        let mut input = BufReader::new(source.0.stdout.take().unwrap());
        // Keep memory bounded. Drain updates every tick, retaining only the latest.
        let (tx, rx) = sync_channel(2);
        std::thread::spawn(move || loop {
            let frame = Frame::read(&mut input);
            let failed = frame.is_err();
            if tx.send(frame).is_err() || failed { break }
        });
        let mut frame = rx.recv_timeout(Duration::from_secs(8))
            .map_err(|_| "no window frame within 8s, check FFmpeg gfxcapture support")??;
        if !eligible(hwnd, opts.pid) { return Err("target changed during capture startup".into()) }
        let (w,h) = (frame.w, frame.h);
        if opts.kind == "png" {
            drop(source);
            let file = std::fs::File::create_new(&opts.out).map_err(|e| e.to_string())?;
            frame.write_png(file)?;
            return Ok(json!({
                "pid":opts.pid, "hwnd":hwnd, "width":w, "height":h, "frames":1,
                "source":"windows-graphics-capture","alpha":true,"out":opts.out,
            }));
        }
        let mut command = ffmpeg();
        command.stdin(Stdio::piped()).args(["-f", "rawvideo", "-pix_fmt", "rgba",
            "-video_size", &format!("{w}x{h}"), "-framerate", &opts.fps.to_string(),
            "-i", "pipe:0", "-an", "-threads", "4"]);
        match opts.kind.as_str() {
            "mov" => command.args(["-c:v", "qtrle", "-pix_fmt", "argb", "-movflags", "+faststart"]),
            "webm" => webm(&mut command),
            _ => command.args(["-c:v", "libx264", "-crf", "14", "-preset", "veryfast",
                "-pix_fmt", if w % 2 == 0 && h % 2 == 0 { "yuv420p" } else { "yuv444p" },
                "-movflags", "+faststart"]),
        };
        let mut encoder = ChildGuard(command.arg(&opts.out).spawn().map_err(|e| e.to_string())?);
        let mut pipe = encoder.0.stdin.take().unwrap();
        let start = Instant::now();
        let epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
        if let Some(tx)=opts.start {tx.send(start).map_err(|_|"director disconnected")?;}
        eprintln!("window {hwnd}, {w}x{h}, started_ms={epoch}");
        let mut count = 0;
        let mut reason = "complete";
        let mut failure = None;
        'ticks: for n in 0..opts.frames {
            if n > 0 {
                let t = Duration::from_secs_f64(n as f64 / opts.fps as f64);
                std::thread::sleep(t.saturating_sub(start.elapsed()));
                if opts.stop.as_ref().is_some_and(|p| p.exists()) {
                    reason = "stop_file";
                    break;
                }
                if !eligible(hwnd, opts.pid) {
                    reason = "window_unavailable";
                    break;
                }
                if start.elapsed() > t + Duration::from_secs(2) {
                    failure = Some("encoder too slow, lower fps".to_string());
                    break;
                }
                let mut newest = None;
                loop {
                    match rx.try_recv() {
                        Ok(Ok(update)) if (update.w,update.h) == (w,h) => newest = Some(update),
                        Err(TryRecvError::Empty) => break,
                        _ => {
                            failure = Some("window stream interrupted or dimensions changed".to_string());
                            break 'ticks;
                        }
                    }
                }
                if let Some(update) = newest {
                    frame = update;
                }
            }
            pipe.write_all(&frame.rgba).map_err(|e| format!("writing to FFmpeg: {e}"))?;
            count += 1;
        }
        drop(pipe);
        drop(source);
        let status = encoder.0.wait().map_err(|e| e.to_string())?;
        if !status.success() { return Err(format!("FFmpeg encoder exited with {status}")) }
        if let Some(err) = failure { return Err(format!("{err}, saved {count} frames")) }
        Ok(json!({
            "pid":opts.pid, "hwnd":hwnd, "width":w, "height":h, "frames":count, "fps":opts.fps,
            "started_ms":epoch, "end":reason, "alpha":opts.kind != "mp4", "out":opts.out,
            "source":"windows-graphics-capture",
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_must_identify_a_process_and_never_falls_back_to_monitor() {
        let parse = |pid, p| Options::parse(pid, p, Some("unit-video-output.mov".into()), false);
        assert!(parse(None, json!({"hwnd":12})).is_err());
        assert!(parse(Some(0), json!({})).is_err());
        for v in [json!({"hwnd":0}), json!({"monitor_idx":0}), json!({"fps":0}),
                  json!({"duration_ms":0}), json!({"cursor":"no"}), json!({"hwnd":"0,crop"})] {
            assert!(parse(Some(1), v).is_err());
        }
        let o = parse(Some(1), json!({"duration_ms":1050,"hwnd":12})).unwrap();
        assert_eq!((o.frames, o.hwnd, o.cursor), (32, Some(12), false));
        assert!(Options::parse(Some(1), json!({}), Some("shot.mp4".into()), true).is_err());
    }

    #[test]
    fn stream_is_framed_and_rejects_truncation() {
        let header = b"P7\nWIDTH 1\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n";
        let bytes = [&header[..], &[10,20,30,40], &header[..], &[1,2]].concat();
        let mut reader = &bytes[..];
        assert_eq!(Frame::read(&mut reader).unwrap().rgba, [10,20,30,40]);
        assert!(Frame::read(&mut reader).is_err());
        assert!(Frame::read(&mut &b"P7\nENDHDR\n"[..]).is_err());
    }

    #[test]
    fn window_alpha_and_shape_pass_through_unmodified() {
        let header = b"P7\nWIDTH 3\nHEIGHT 2\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n";
        let pixels = [0,0,0,0, 7,11,45,33, 99,50,12,255, 0,0,0,92, 3,6,9,180, 191,10,87,255];
        let bytes = [&header[..], &pixels[..]].concat();
        let f = Frame::read(&mut &bytes[..]).unwrap();
        assert_eq!((f.w, f.h), (3, 2));
        assert_eq!(f.rgba, pixels);
        let mut output = Vec::new();
        f.write_png(&mut output).unwrap();
        let mut reader = png::Decoder::new(&output[..]).read_info().unwrap();
        let mut decoded = vec![0;reader.output_buffer_size()];
        let info = reader.next_frame(&mut decoded).unwrap();
        assert_eq!((info.width, info.height), (3,2));
        assert_eq!(decoded, pixels);
    }
}
