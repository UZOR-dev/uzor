//! Assemble an offline arcade from already-published local web builds.
use std::{path::Path,fs,io::Write};
use base64::{engine::general_purpose::STANDARD,Engine};
use crate::{err,Result};

// This native packer embeds the same adapter exported by uzor-window-web
// without linking the web platform dependencies into the desktop example.
pub const PRESENTATION:&str=include_str!("../../../uzor-window-web/src/presentation.js");

const APPS:[&str;11]=["courier","depth","night","studio","office","boring","chart","miso","anchor","hatch","mirage"];

// The original peers already verify their sender and ticket. Preserve their
// file-origin fallback for the opaque origins of sandboxed browser guests.
fn peer(html:String)->String{
    html.replace("location.protocol === \"file:\" ? \"*\" : location.origin",
        "(location.protocol === \"file:\" || self.origin === \"null\") ? \"*\" : location.origin")
        .replace("location.protocol === \"file:\" && origin === \"null\"",
        "(location.protocol === \"file:\" || self.origin === \"null\") && origin === \"null\"")
}

// The generated guests retain wasm-bindgen import names but have no
// permission or reason to acquire or release a host pointer.
fn local_pointer_only(html:String)->Result<String>{
    let html=html.replace("arg0.requestPointerLock();","return;")
        .replace("arg0.exitPointerLock();","return;");
    if html.contains(".requestPointerLock(")||html.contains(".exitPointerLock("){
        return Err("unsupported guest pointer binding".into());
    }
    Ok(html)
}

// Add the activation handshake to generated, self-contained guest copies.
// Original app releases under apps/ remain unchanged.
fn guest(app:&str,mut html:String)->Result<String>{
    if matches!(app,"hatch"|"mirage"){
        html=peer(html);
        if app=="hatch"{
            html=html.replace("oasis-surface.html","mirage.html")
                .replace("window.hqReady.catch(","window.hqReady.then(()=>window.arcadePrepared?.());window.hqReady.catch(");
        }else{
            html=html.replace("  start().catch(error => {","  start().then(()=>window.arcadePrepared?.()).catch(error => {");
        }
        if !html.contains("window.arcadePrepared?.()"){return Err(format!("unknown {app} release"));}
    }else{
    let ready=match app{
        "boring"=>"canvas.focus();",
        "office"=>"$('open').disabled=$('sample').disabled=false;",
        "chart"=>"    syncDock();",
        "courier"=>"update(0,0);requestAnimationFrame(tick);",
        "anchor"|"miso"=>"film.currentTime=point;frame();",
        _=>"statusText.remove();",
    };
    let end=html.rfind(ready).ok_or_else(||format!("unknown {app} boot sequence"))?;
    html.insert_str(end+ready.len(),"window.arcadePrepared?.();");
    if app=="boring"{
        html.insert_str(end,"if(window===parent)");
        // Serialize the 40 MB guest only when the player exports a standalone app.
        let snapshot=r"const template='<!doctype html>\n'+document.documentElement.outerHTML;";
        let export="case 'html': {";
        if html.contains(snapshot)&&html.contains(export){
            html=html.replacen(snapshot,"",1)
                .replacen(export,&format!("{export}\n        {snapshot}"),1);
        }
        let start="const bytes=Uint8Array.from(atob('";
        let last="'),c=>c.charCodeAt(0));";
        if let Some(a)=html.rfind(start){
            if let Some(b)=html[a..].find(last){
                html.replace_range(a+b..a+b+last.len(),"');");
                html.replace_range(a..a+start.len(),"const decode=s=>Uint8Array.fromBase64?Uint8Array.fromBase64(s):Uint8Array.from(atob(s),c=>c.charCodeAt(0));const bytes=decode('");
            }
        }
    }
    }
    let i=html.find("<script").ok_or_else(||format!("no script for {app}"))?;
    html.insert_str(i,&format!("<script>{}</script>",include_str!("live/room/guest.js")));
    local_pointer_only(html)
}

pub fn write(source:&Path,out:&Path,wasm:&Path)->Result<()> {
    if out.exists(){return Err("choose a new entry file".into());}
    let code=fs::read(wasm).map_err(|e|format!("{}: {e}",wasm.display()))?;
    if !code.starts_with(b"\0asm\x01\0\0\0"){return Err("expected room_core.wasm".into());}
    let root=out.parent().ok_or("missing output folder")?;
    let desk=root.join("desk");
    fs::create_dir_all(&desk).map_err(err)?;
    fs::create_dir_all(root.join("audio")).map_err(err)?;
    // File-origin media elements cannot feed an origin-clean Web Audio graph.
    // Keep an inline fallback for offline playback, parallel to the WASM fallback.
    let mut tracks=serde_json::Map::new();
    for level in 0..=6{
        for stem in ["room","run"]{
            if stem=="run"&&level==0{continue;}
            let key=format!("audio/{stem}-{level}.mp3");
            let input=source.join(&key);
            if !input.is_file(){return Err(format!("missing {key}"));}
            let bytes=fs::read(&input).map_err(err)?;
            tracks.insert(format!("{stem}-{level}"),serde_json::Value::String(STANDARD.encode(bytes)));
            let dest=root.join(key);
            if !dest.exists()||input.canonicalize().map_err(err)?!=dest.canonicalize().map_err(err)?{
                fs::copy(&input,&dest).map_err(err)?;
            }
        }
    }
    for name in ["mlc-chart","mlc-desktop","mlc-journal"]{
        let path=format!("{name}.html");
        let body=fs::read_to_string(source.join("apps").join(&path)).map_err(err)?;
        fs::write(desk.join(path),local_pointer_only(peer(body))?).map_err(err)?;
    }
    let copy=root.join("room_core.wasm");
    if !copy.exists()||copy.canonicalize().map_err(err)?!=wasm.canonicalize().map_err(err)?{
        fs::write(copy,&code).map_err(err)?;
    }
    let mut art=serde_json::Map::new();
    for app in APPS{
        if !source.join("apps").join(format!("{app}.html")).is_file(){return Err(format!("missing {app}.html"));}
        let template=fs::read_to_string(source.join("apps").join(format!("{app}.html"))).map_err(err)?;
        fs::write(desk.join(format!("{app}.html")),guest(app,template)?).map_err(err)?;
        let pixels=fs::read(source.join("art").join(format!("{app}.jpg"))).map_err(err)?;
        art.insert(app.into(),serde_json::Value::String(format!("data:image/jpeg;base64,{}",STANDARD.encode(pixels))));
    }
    let template=include_str!("live/room/Index.html");
    let html=template.replace("__PRESENTATION__",PRESENTATION)
        .replace("__COMBAT_JS__",include_str!("live/room/combat.js"))
        .replace("__COMBAT_CSS__",include_str!("live/room/combat.css"))
        .replace("__DEV_POINTER__",include_str!("../../../uzor-devtools/tools/web-cursor.js"))
        .replace("__DEV_SCOPE__",include_str!("../../../uzor-devtools/tools/web-scope.js"))
        .replace("__ROOM__",&STANDARD.encode(code))
        .replace("__ART__",&serde_json::to_string(&art).map_err(err)?)
        .replace("__TRACKS__",&serde_json::to_string(&tracks).map_err(err)?);
    let mut output=fs::File::create_new(out).map_err(err)?;
    output.write_all(html.as_bytes()).map_err(err)
}
