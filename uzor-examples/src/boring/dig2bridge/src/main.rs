//! Single-guest stdio adapter for the native Boring host.
//! The child owns one isolated target. No system input or user profile.
mod site;
use dig2browser::cdp::{CdpClient,CdpSession};
use serde_json::{json,Value};
use std::{io,process::Stdio,path::PathBuf,time::{Duration,SystemTime}};
use tokio::{io::{AsyncBufReadExt,AsyncWriteExt,BufReader},process::{Child,Command},time::timeout};

type Result<T> = std::result::Result<T,Box<dyn std::error::Error>>;
const TIMEOUT:Duration=Duration::from_secs(12);

async fn launch(remote:bool,sound:bool)->Result<(Child,CdpSession)>{
    let shell=PathBuf::from(std::env::var_os("UZOR_BORING_MEDIA_SHELL").ok_or("media shell missing")?);
    if !shell.is_absolute()||!matches!(shell.file_name().and_then(|s|s.to_str()),Some("chrome-headless-shell.exe"|"chrome-headless-shell")){
        return Err("select a dedicated headless shell".into())
    }
    let base=std::env::current_dir()?;
    let suffix=SystemTime::now().duration_since(SystemTime::UNIX_EPOCH)?.as_nanos();
    let profile=base.join(format!("guest-{}-{suffix}",std::process::id()));
    std::fs::create_dir(&profile)?;
    let mut command=Command::new(shell);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let mut resolver="--host-resolver-rules=MAP * ~NOTFOUND".to_owned();
    if remote&&site::public(){resolver.clear();}
    else if remote{for host in site::sites(){resolver.push_str(&format!(", EXCLUDE {host}"));}}
    if !sound||std::env::var_os("UZOR_BORING_MEDIA_SILENT").is_some(){command.arg("--mute-audio");}
    let mut child=command.args(["--headless","--disable-gpu","--disable-background-networking",
        "--no-first-run","--disable-sync","--remote-debugging-address=127.0.0.1",
        "--remote-debugging-port=0","--disable-quic","--disable-notifications","--disable-extensions",
        "--autoplay-policy=no-user-gesture-required"]).args((!resolver.is_empty()).then_some(resolver))
        .arg(format!("--user-data-dir={}",profile.display())).arg("about:blank")
        .kill_on_drop(true).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn()?;
    let mut log=BufReader::new(child.stderr.take().ok_or("missing browser pipe")?).lines();
    let url=loop{
        let line=log.next_line().await?.ok_or("headless renderer stopped")?;
        if let Some(s)=line.trim().strip_prefix("DevTools listening on "){
            if !s.starts_with("ws://127.0.0.1:"){return Err("non-local renderer".into())}
            break s.to_owned()
        }
    };
    tokio::spawn(async move{while let Ok(Some(_))=log.next_line().await{}});
    let client=CdpClient::connect(&url).await?;
    let root=client.root_session();
    let target=root.call("Target.createTarget",Some(json!({"url":"about:blank"}))).await?;
    let session=root.call("Target.attachToTarget",Some(json!({"targetId":target["targetId"],"flatten":true}))).await?;
    let page=CdpSession::with_session_id(session["sessionId"].as_str().ok_or("target unavailable")?.to_owned(),client);
    page.call("Network.enable",None).await?;
    page.call("Network.setBlockedURLs",Some(json!({"urls":["http://*","https://*","file://*","ws://*","wss://*"]}))).await?;
    Ok((child,page))
}

async fn js(page:&CdpSession,expression:&str)->Result<Value>{
    let reply=page.call("Runtime.evaluate",Some(json!({"expression":expression,"returnByValue":true,"awaitPromise":true}))).await?;
    if reply.get("exceptionDetails").is_some(){return Err("guest host error".into())}
    Ok(reply["result"]["value"].clone())
}

async fn update(page:&CdpSession,remote:bool,audio:bool,request:&Value)->Result<Value>{
    let w=request["w"].as_u64().ok_or("width")?.clamp(1,4096);
    let h=request["h"].as_u64().ok_or("height")?.clamp(1,4096);
    // A tall sidebar needs its full layout height. Limit the backing store instead.
    let scale=(1600./w.max(h) as f64).min(1.);
    page.call("Emulation.setDeviceMetricsOverride",Some(json!({"width":w,"height":h,"deviceScaleFactor":scale,"mobile":false}))).await?;
    let mut settle=false;
    let mut mark=request.get("resume");
    if let Some(model)=request.get("source"){
        if remote{
            site::open(page,model["url"].as_str().ok_or("no url")?,site::sites()).await?;
            settle=true;
        }else if model["src"]=="local"{
            // A dedicated blank document gets one dropped file as a Blob. No file:
            // navigation, script guest, path in the project or full-size base64 copy.
            if !matches!(model["kind"].as_str(),Some("audio"|"video"|"image")){return Err("invalid file kind".into())}
            let file=request["file"].as_str().ok_or("missing drop")?;
            js(page,"document.body.innerHTML='<input hidden type=file id=transfer>';true").await?;
            let doc=page.call("DOM.getDocument",None).await?;
            let el=page.call("DOM.querySelector",Some(json!({"nodeId":doc["root"]["nodeId"],"selector":"#transfer"}))).await?;
            page.call("DOM.setFileInputFiles",Some(json!({"nodeId":el["nodeId"],"files":[file]}))).await?;
            let slice=&request["slice"];
            js(page,&format!("({})({model},{slice})",include_str!("host.js"))).await?;
        }else{
            js(page,&format!("({})({model})",include_str!("host.js"))).await?;
        }
    }
    for ev in request["events"].as_array().into_iter().flatten().take(128){
        match ev[0].as_str().unwrap_or_default(){
            "visit" if remote=>{
                site::visit(page,&ev[1]).await?;
                mark=Some(&ev[1]);settle=true;
            }
            "nav" if remote=>{
                site::navigate(page,ev[1].as_i64().ok_or("history direction")?).await?;
                settle=true;
            }
            kind @ ("tap"|"move"|"down"|"up"|"wheel")=>{
                settle|=remote&&matches!(kind,"tap"|"up");
                let x=ev[1].as_f64().ok_or("x")?.clamp(0.,1.)*(w-1) as f64;
                let y=ev[2].as_f64().ok_or("y")?.clamp(0.,1.)*(h-1) as f64;
                let phases:&[&str]=match kind{
                    "tap"=>&["mouseMoved","mousePressed","mouseReleased"],
                    "down"=>&["mousePressed"],"up"=>&["mouseReleased"],"wheel"=>&["mouseWheel"],_=>&["mouseMoved"],
                };
                for &phase in phases{
                    let pressed=phase=="mousePressed"||phase=="mouseMoved"&&ev[3]==true;
                    let mut params=json!({"type":phase,"x":x,"y":y,"buttons":if pressed{1}else{0}});
                    if phase=="mouseWheel"{params["deltaX"]=json!(0);params["deltaY"]=ev[3].clone();}
                    if matches!(phase,"mousePressed"|"mouseReleased"){params["button"]=json!("left");params["clickCount"]=json!(1);}
                    page.call("Input.dispatchMouseEvent",Some(params)).await?;
                }
            }
            "text"=>if let Some(text)=ev[1].as_str().filter(|v|v.len()<=1024){
                page.call("Input.insertText",Some(json!({"text":text}))).await?;
            }
            "key"=>if let Some(key)=ev[1].as_str().filter(|v|matches!(*v,"Enter"|"Backspace"|"Tab"|"ArrowRight"|"ArrowLeft"|"ArrowUp"|"ArrowDown")){
                let vk=match key{
                    "Backspace"=>8,"Tab"=>9,"Enter"=>13,"ArrowLeft"=>37,"ArrowUp"=>38,
                    "ArrowRight"=>39,"ArrowDown"=>40,_=>unreachable!(),
                };
                settle|=remote&&key=="Enter";
                for event in ["keyDown","keyUp"]{
                    let mut params=json!({"type":event,"key":key,"code":key,"windowsVirtualKeyCode":vk});
                    if key=="Enter"&&event=="keyDown"{params["text"]=json!("\r");}
                    page.call("Input.dispatchKeyEvent",Some(params)).await?;
                }
            }
            "seek"|"play" if !remote=>{js(page,&format!("window.control({ev})")).await?;}
            _=>return Err("unsupported input".into())
        }
    }
    let mut info=if remote{site::observe(page,settle).await?}else{js(page,"window.observe()").await?};
    if let Some(mark)=mark.filter(|_|remote){info=site::restore(page,mark).await?;}
    if !audio&&info["png"].is_null(){
        let pixels=page.call("Page.captureScreenshot",Some(json!({"format":"png","fromSurface":true,"captureBeyondViewport":false}))).await?;
        info["png"]=pixels["data"].clone();
    }
    info["engine"]=json!("dig2browser");
    info["viewport"]=json!([w,h]);
    Ok(info)
}

#[tokio::main(flavor="current_thread")]
async fn main()->Result<()>{
    let mut lines=BufReader::new(tokio::io::stdin()).lines();
    let mut out=tokio::io::stdout();
    let mut next=lines.next_line().await?;
    let first:Value=serde_json::from_str(next.as_deref().ok_or("empty media request")?)?;
    let remote=first["source"]["url"].as_str().is_some_and(|s|!s.is_empty());
    let audio=first["source"]["kind"]=="audio";
    let (mut child,page)=timeout(TIMEOUT,launch(remote,audio)).await??;
    while let Some(line)=next{
        if line.len()>850000{return Err(io::Error::other("oversize request").into())}
        let request:Value=serde_json::from_str(&line)?;
        let result=timeout(TIMEOUT,update(&page,remote,audio,&request)).await??;
        out.write_all(format!("{result}\n").as_bytes()).await?;
        out.flush().await?;
        next=lines.next_line().await?;
    }
    let _=timeout(Duration::from_secs(1),page.client().root_session().call("Browser.close",None)).await;
    if timeout(Duration::from_secs(2),child.wait()).await.is_err(){let _=child.kill().await;}
    Ok(())
}
