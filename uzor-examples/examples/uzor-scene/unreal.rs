//! Native Unreal project and headless import. Never launch the graphical editor.
use super::{Command,Options,Path,Result,err,fs,json,run,tools};

fn assets(base:&Path, path:&Path, list:&mut Vec<String>) -> Result<()> {
    for entry in fs::read_dir(path).map_err(err)? {
        let entry=entry.map_err(err)?;
        let ty=entry.file_type().map_err(err)?;
        if ty.is_dir() { assets(base,&entry.path(),list)?; }
        if ty.is_file() && entry.path().extension().is_some_and(|s|s=="uasset") && entry.metadata().map_err(err)?.len()>0 {
            let full=entry.path();
            let relative=full.strip_prefix(base).map_err(err)?;
            list.push(relative.to_string_lossy().replace('\\',"/"));
        }
    }
    Ok(())
}

/// Check the specific packages emitted by Interchange. A partial import can
/// write all the materials without producing the requested mesh or sequence.
fn verify(asset:&str,paths:&[String])->Result<()> {
    let required:&[&str]=match asset {
        "Ride"=>&["SkeletalMeshes/Ride_Anim.uasset","SkeletalMeshes/Courier.uasset",
                  "SkeletalMeshes/Front.uasset","SkeletalMeshes/Rear.uasset","StaticMeshes/Viaduct.uasset"],
        "Courier"=>&["StaticMeshes/Courier.uasset"],
        "Island"=>&["StaticMeshes/UzorCanopy.uasset"],
        _=>return Err("unknown Unreal import type".into()),
    };
    for &file in required {
        if !paths.iter().any(|name|Path::new(name).ends_with(file)) {
            return Err(format!("Unreal did not import {file}, inspect import.log"));
        }
    }
    Ok(())
}

pub fn project(src:&Path,root:&Path,opts:Options,animated:bool)->Result<()> {
    let exe=opts.get("--unreal").map(|_|opts.exe("--unreal")).transpose()?;
    if let Some(editor)=exe {
        if !editor.file_name().is_some_and(|f|f.eq_ignore_ascii_case("UnrealEditor-Cmd.exe")) {
            return Err("only the Unreal commandlet executable is supported".into());
        }
    }
    let (project,asset,model,inputs) = if animated {
        if !src.join("Ride.glb").is_file() {
            return Err("animated import requires a Relay take with Ride.glb".into());
        }
        ("Relay.uproject","Ride","Ride.glb",["score.json","motion.json","ride.json"])
    } else if src.join("game/Island.glb").is_file() {
        ("Harbor.uproject","Island","game/Island.glb",["scene.json","motion.json","game/route.json"])
    } else if src.join("Courier.glb").is_file() {
        ("Relay.uproject","Courier","Courier.glb",["score.json","motion.json","ride.json"])
    } else { return Err("expected a scene pack or a published Relay take".into()); };
    fs::create_dir(root).map_err(err)?;
    for folder in ["Content","Config","SourceArt"] {fs::create_dir(root.join(folder)).map_err(err)?;}
    tools::dump(root,project,&json!({"FileVersion":3,"EngineAssociation":"5.9",
        "Category":"Games","Description":format!("Uzor Simulation / {asset}"),
        "Plugins":[{"Name":"Interchange","Enabled":true}]}))?;
    let source=format!("SourceArt/{asset}.glb");
    let glb=root.join(&source);
    fs::copy(src.join(model),&glb).map_err(err)?;
    for path in inputs {
        let name=Path::new(path).file_name().ok_or("missing asset name")?;
        fs::copy(src.join(path),root.join("SourceArt").join(name)).map_err(err)?;
    }
    if asset == "Courier" && src.join("Ride.glb").is_file() {
        fs::copy(src.join("Ride.glb"),root.join("SourceArt/Ride.glb")).map_err(err)?;
    }
    let Some(editor)=exe else {
        println!("{}",json!({"unreal":root,"status":"staged"}));
        return Ok(());
    };
    let mut command=Command::new(editor);
    command.arg(root.join(project)).arg("-run=ImportAssets")
        .arg(format!("-source={}",glb.display())).arg(format!("-dest=/Game/{asset}"))
        .args(["-unattended","-nullrhi","-nosplash","-nop4","-nosourcecontrol","-nosound","-NoLiveCoding",
               "-NoCrashDialog","-NoLoadingScreen","-stdout","-FullStdOutLogOutput"]);
    run(&mut command,root,"import")?;
    let mut files=vec![];
    let content=root.join("Content");
    assets(root,&content.join(asset),&mut files)?;
    files.sort();
    verify(asset,&files)?;
    tools::dump(root,"import.json",&json!({"files":files,"source":source,"animated":animated}))?;
    println!("{}",json!({"unreal":root,"assets":files.len()}));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_an_animated_take_only_with_its_motion_and_wheels() {
        let mut files=vec![
            "Content/Ride/SkeletalMeshes/Courier.uasset".into(),
            "Content/Ride/SkeletalMeshes/Front.uasset".into(),
            "Content/Ride/SkeletalMeshes/Rear.uasset".into(),
            "Content/Ride/StaticMeshes/Viaduct.uasset".into(),
            "Content/Ride/Materials/Ride_Anim.uasset".into(),
        ];
        assert!(verify("Ride",&files).unwrap_err().contains("Ride_Anim"));
        files.push("Content/Ride/SkeletalMeshes/Ride_Anim.uasset".into());
        verify("Ride",&files).unwrap();
        files.remove(1);
        assert!(verify("Ride",&files).unwrap_err().contains("Front"));
    }
}
