//! One process per variant. No executable, arguments or environment from evidence.
use crate::{err, Result};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

const MAX_LINE: u64 = 224 * 1024 * 1024;

pub fn identity(path: &Path) -> Result<(PathBuf, Value)> {
    let path = path.canonicalize().map_err(err)?;
    if !path.is_file() { return Err("guest is not a file".into()); }
    #[cfg(windows)]
    if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe")) {
        return Err("select a native .exe guest".into());
    }
    let mut file = std::fs::File::open(&path).map_err(err)?;
    let mut buf = [0; 65536];
    let mut hash = 0xcbf29ce484222325u64;
    let mut len = 0;
    loop {
        let n = file.read(&mut buf).map_err(err)?;
        if n == 0 { break; }
        len += n;
        for b in &buf[..n] { hash = (hash ^ u64::from(*b)).wrapping_mul(0x100000001b3); }
    }
    let info = json!({"executable":path,"bytes":len,"fnv1a64":format!("{hash:016x}"),
        "transport":"stdio","input":"guest-owned Uzor Dev virtual cursor (v1 contract)"});
    Ok((path, info))
}

pub struct Guest {
    child: Child,
    input: Option<Sender<Vec<u8>>>,
    output: Receiver<Result<Vec<u8>>>,
    timeout: Duration,
    closed: bool,
}

impl Guest {
    pub fn pid(&self) -> u32 { self.child.id() }

    pub fn spawn(exe: &Path, dir: &Path, timeout: Duration) -> Result<Self> {
        let home = dir.join("guest");
        std::fs::create_dir(&home).map_err(err)?;
        let home = home.canonicalize().map_err(err)?;
        let mut cmd = Command::new(exe);
        cmd.arg("--stdio").current_dir(&home).env_clear()
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        for key in ["SystemRoot","WINDIR","LANG"] {
            if let Some(value) = std::env::var_os(key) { cmd.env(key, value); }
        }
        for key in ["TEMP","TMP","TMPDIR","HOME","USERPROFILE","APPDATA","LOCALAPPDATA","XDG_CONFIG_HOME"] {
            cmd.env(key, &home);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = cmd.spawn().map_err(err)?;
        let mut stdin = child.stdin.take().ok_or("missing guest input")?;
        let mut lines = BufReader::new(child.stdout.take().ok_or("missing guest output")?);
        let (input, requests) = mpsc::channel::<Vec<u8>>();
        let (replies, output) = mpsc::channel();
        // Keep writes on the worker too. A stalled reader must not block the deadline.
        std::thread::spawn(move || {
            while let Ok(request) = requests.recv() {
                let mut read = || -> Result<Vec<u8>> {
                    stdin.write_all(&request).and_then(|_| stdin.flush()).map_err(err)?;
                    let mut line = Vec::new();
                    (&mut lines).take(MAX_LINE+1).read_until(b'\n', &mut line).map_err(err)?;
                    if line.len() as u64 > MAX_LINE { return Err("oversized v1 reply".into()); }
                    if line.last() != Some(&b'\n') { return Err("guest closed without a complete line".into()); }
                    Ok(line)
                };
                if replies.send(read()).is_err() { break; }
            }
        });
        Ok(Self { child, input:Some(input), output, timeout, closed:false })
    }

    pub fn request(&self, request: &Value) -> Result<(Value,f64)> {
        let mut buf = serde_json::to_vec(request).map_err(err)?;
        buf.push(b'\n');
        let start = Instant::now();
        self.input.as_ref().ok_or("closed guest")?.send(buf).map_err(err)?;
        let line = self.output.recv_timeout(self.timeout)
            .map_err(|why| format!("{}: {why}", request["op"]))??;
        let elapsed = start.elapsed().as_secs_f64()*1000.;
        let reply: Value = serde_json::from_slice(&line).map_err(|e| format!("invalid v1 JSON: {e}"))?;
        if reply["version"] != 1 || !matches!(reply["status"].as_str(),Some("pass"|"fail"|"incomplete")) {
            return Err("invalid v1 report envelope".into());
        }
        Ok((reply, elapsed))
    }

    pub fn close(mut self, status: &Value) -> Result<()> {
        self.input.take();
        // EOF asks the adapter to exit with its final v1 verdict.
        let end = Instant::now() + self.timeout.min(Duration::from_secs(3));
        loop {
            if let Some(code) = self.child.try_wait().map_err(err)? {
                self.closed = true;
                return match (code.code(), status.as_str()) {
                    (Some(0),_) | (Some(1),Some("fail")) | (Some(2),Some("incomplete")) => Ok(()),
                    _ => Err(format!("unexpected guest exit {code}")),
                };
            }
            if Instant::now() >= end { return Err("guest did not exit on EOF".into()); }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Guest {
    fn drop(&mut self) {
        if !self.closed {
            self.input.take();
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
