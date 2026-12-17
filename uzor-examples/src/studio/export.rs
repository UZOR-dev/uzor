//! Run the installed Studio renderer on a completed, numbered snapshot.
//! Only the native entry point supplies this capability. No command payload
//! may choose an executable, media path, output directory or encoder options.
use super::{err, File, Path, PathBuf, Value, json};
use std::process::{Child, Command, Stdio};

pub(super) struct Exporter {
    binary: PathBuf,
    stems: Option<PathBuf>,
    proxy: Option<PathBuf>,
    reel: Option<PathBuf>,
    workspace: bool,
    child: Option<Child>,
    revision: u32,
    result: &'static str,
}

impl Exporter {
    pub fn new(stems: Option<PathBuf>, proxy: Option<PathBuf>,reel: Option<PathBuf>,workspace:bool) -> Result<Self,String> {
        Ok(Self {
            binary: std::env::current_exe().map_err(err)?, stems, proxy,
            child: None, revision: 0, result: "idle", reel, workspace,
        })
    }

    pub fn active(&self) -> bool { self.child.is_some() }

    pub fn state(&self) -> Value {
        json!({"revision":self.revision,"status":self.result})
    }

    pub fn start(&mut self, root: &Path, rev: u32, frames: u32,feed:Option<&str>) -> Result<(),String> {
        if self.active() { return Err("movie already rendering".into()); }
        self.revision=rev;
        self.result="failed";
        let mut cmd=Command::new(&self.binary);
        cmd.arg("--score").arg(root.join(format!("{rev:05}.score.json")));
        if let Some(dir)=&self.stems { cmd.arg("--stems").arg(dir); }
        if let Some(path)=&self.proxy { cmd.arg("--proxy").arg(path); }
        if let Some(path)=&self.reel { cmd.arg("--reel").arg(path); }
        if self.workspace { cmd.arg("--workspace"); }
        if let Some(name)=feed {cmd.arg("--feed").arg(name);}
        let log=File::create_new(root.join(format!("film-{rev:05}.log"))).map_err(err)?;
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let child=cmd.arg("--movie").arg(root.join(format!("film-{rev:05}")))
            .arg("0").arg(frames.to_string()).stdin(Stdio::null())
            .stdout(Stdio::null()).stderr(log).spawn().map_err(err)?;
        self.child=Some(child);
        self.result="rendering";
        Ok(())
    }

    pub fn completion(&mut self) -> Option<String> {
        let rev=self.revision;
        let done=match self.child.as_mut()?.try_wait() {
            Ok(None)=>return None,
            Ok(Some(status))=>status.success(),
            Err(_)=>false,
        };
        self.child=None;
        self.result=if done {"ready"} else {"failed"};
        Some(if done { format!("Saved film-{rev:05}/studio.mp4") }
             else { format!("Export failed. See film-{rev:05}.log") })
    }
}
