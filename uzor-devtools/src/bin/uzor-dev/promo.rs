//! Local postproduction. Explicit live sessions re-enter this same binary.
//! Scores, footage and stdin cannot select an executable or app endpoint.
use std::path::Path;
use std::process::{Command, ExitCode};

pub const USAGE: &str = "uzor-dev promo control SCORE.json [EXISTING_ROOT]
uzor-dev promo control SCORE.json EXISTING_ROOT --live APP PID WINDOW
uzor-dev promo desk SCORE.json NEW.html [ALPHA.webm]
uzor-dev promo render --score SCORE.json --out NEW_DIR [--capture MOV] [--stems | --audio FILE] [--still FRAME]
Set UZOR_PROMO_TOOLS to the absolute path of the trusted uzor-devtools/tools/promo directory. Requires Node.js.";

fn command(dir: &Path, args: &[String]) -> Result<Command, &'static str> {
    let script = match args.first().map(String::as_str) {
        Some("control") => "control.cjs",
        Some("desk") => "desk.cjs",
        Some("render") => "render.cjs",
        _ => return Err(USAGE),
    };
    if !dir.is_absolute() || !dir.join(script).is_file() {
        return Err("UZOR_PROMO_TOOLS must point to a trusted absolute promo tools directory");
    }
    let mut cmd = Command::new("node");
    cmd.arg(dir.join(script)).args(&args[1..]);
    cmd.env_remove("UZOR_PROMO_CLI");
    if script == "control.cjs" && args.get(3).is_some_and(|s| s == "--live") {
        cmd.env("UZOR_PROMO_CLI", std::env::current_exe().map_err(|_| "cannot locate uzor-dev")?);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    Ok(cmd)
}

pub fn run(args: &[String]) -> ExitCode {
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let Some(dir) = std::env::var_os("UZOR_PROMO_TOOLS") else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let mut child = match command(Path::new(&dir), args) {
        Ok(cmd) => cmd,
        Err(msg) => { eprintln!("{msg}"); return ExitCode::from(2); }
    };
    match child.status() {
        Ok(status) if status.success() => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(e) => { eprintln!("uzor-dev promo: {e}"); ExitCode::FAILURE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn promo_only_forwards_known_local_commands() {
        let args = ["render", "--score", "two words.json", "--out", "my dir"].map(String::from);
        assert!(command(Path::new("."), &args).is_err());
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/promo");
        assert!(command(&dir, &["../other".into()]).is_err());
        let cmd = command(&dir, &args).unwrap();
        let actual: Vec<_> = cmd.get_args().collect();
        assert_eq!(actual[0], dir.join("render.cjs"));
        assert_eq!(actual[1..], ["--score", "two words.json", "--out", "my dir"]);
    }

    #[test]
    fn promo_control_reads_and_writes_one_json_object_per_line_when_supplied() {
        use std::io::Write;
        use std::process::Stdio;
        let Some(dir) = std::env::var_os("UZOR_PROMO_TOOLS") else { return };
        let dir = Path::new(&dir);
        let args = ["control".into(), dir.join("orbit.json").to_string_lossy().into_owned()];
        let mut child = command(dir, &args).unwrap().stdin(Stdio::piped()).stdout(Stdio::piped())
            .stderr(Stdio::piped()).spawn().unwrap();
        writeln!(child.stdin.take().unwrap(), "{}", serde_json::json!({"op":"snap","beat":4})).unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let reply: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(reply["result"]["sample"], 90_000);
    }
}
