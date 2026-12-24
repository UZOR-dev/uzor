//! Only explicitly supplied local executables are started, with fixed argument names.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

fn command(exe:&Path, dir:&Path)->Result<Command> {
    let path=exe.canonicalize()?;
    if !path.is_file(){return Err("Expected an executable".into());}
    let mut cmd=Command::new(&path);
    #[cfg(windows)] {
        use std::os::windows::process::CommandExt;
        if !path.extension().is_some_and(|s|s.eq_ignore_ascii_case("exe")){
            return Err("Select an EXE directly".into());
        }
        cmd.creation_flags(0x08000000);
    }
    cmd.current_dir(dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(fs::File::create(dir.join("child.log"))?);
    Ok(cmd)
}
pub fn explore(exe:&Path, dest:&Path, opt:&Options)->Result<i32> {
    let mut cmd=command(exe,&opt.out)?;
    cmd.arg("--explore").arg("--out").arg(dest);
    if let Some(g)=&opt.guest {cmd.arg("--guest").arg(g.canonicalize()?);}
    if let Some(c)=&opt.case {cmd.arg("--case").arg(c.canonicalize()?);}
    Ok(cmd.status()?.code().unwrap_or(2))
}

pub fn record(exe:&Path, file:&Path, dest:&Path)->Result<()> {
    let case=read(file)?;
    if case["version"]!=1 || !case["steps"].is_array() || rows(&case["steps"]).len()>512 {
        return Err("Expected a synthetic v1 case with up to 512 steps".into());
    }
    fs::create_dir(dest)?;
    write(&dest.join("case.json"),&case)?;
    let mut child=command(exe,dest)?.arg("--stdio").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let mut stdin=child.stdin.take().unwrap();
    let mut stdout=BufReader::new(child.stdout.take().unwrap());
    let (tx,rx)=mpsc::sync_channel::<V>(0);
    let (out,answers)=mpsc::sync_channel(0);
    let (closed,eof)=mpsc::channel();
    std::thread::spawn(move || {
        for request in rx {
            let response=(|| -> Result<V> {
                serde_json::to_writer(&mut stdin,&request)?;
                stdin.write_all(b"\n")?;
                stdin.flush()?;
                let mut line=Vec::new();
                (&mut stdout).take(64<<20).read_until(b'\n',&mut line)?;
                if line.last()!=Some(&b'\n'){return Err("Guest EOF or oversized response".into());}
                Ok(serde_json::from_slice(&line)?)
            })().map_err(|e|e.to_string());
            if out.send(response).is_err(){break;}
        }
        drop(stdin);
        let mut buf=[0;1];
        let _=closed.send(matches!(stdout.read(&mut buf),Ok(0)));
    });
    let outcome=(|| -> Result<()> {
        let mut frames=Vec::new();
        let mut report=V::Null;
        for p in 0..=rows(&case["steps"]).len() {
            let request=if p==0 { json!({"op":"load","case":case,"version":1,"images":true}) }
                else {json!({"op":"step","version":1,"images":true})};
            tx.send(request).map_err(|_|"Guest stopped")?;
            report=answers.recv_timeout(Duration::from_secs(90))??;
            if report["version"]!=1 || report["case_id"]!=case["id"] || report["position"]!=p {
                write(&dest.join("rejected.json"),&report)?;
                return Err("Guest did not confirm case, v1 and step position".into());
            }
            let last=rows(&report["events"]).last().unwrap_or(&V::Null);
            let mut frame=json!({"step_id":if p==0 {"load"}else{name(&case["steps"][p-1]["id"])},
                "seq":num(&last["seq"]),"t_ms":last["t_ms"].as_u64().unwrap_or(num(&case["initial_ms"])),
                "hit_summary":report["hits"],"render":report["pixels"],"inspection":report["inspection"]["findings"]});
            for key in ["a","b","hits","gpu_a","gpu_b"] {
                if let Some(image)=report["images"][key].as_str() {
                    let filename=format!("step-{p:03}.{key}.png");
                    fs::write(dest.join(&filename),STANDARD.decode(image)?)?;
                    frame[key]=json!(filename);
                }
            }
            report.as_object_mut().unwrap().remove("images");
            frames.push(frame);
            if !rows(&report["missing"]).is_empty(){break;}
        }
        report["frames"]=V::Array(frames);
        write(&dest.join("report.json"),&report)
    })();
    drop(tx);
    // Bound lifetime even if a misbehaving child ignores stdin EOF.
    drop(answers);
    let graceful=outcome.is_ok() && matches!(eof.recv_timeout(Duration::from_secs(5)),Ok(true));
    if !graceful { let _=child.kill(); }
    let exit=child.wait()?;
    outcome?;
    if !graceful || !matches!(exit.code(),Some(0..=2)){return Err("Unexpected guest shutdown".into());}
    Ok(())
}
