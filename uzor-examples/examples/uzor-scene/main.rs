//! Headless scene tools. All file and executable paths come from the local operator.
#[allow(dead_code)]
#[path = "../common/ground.rs"]
mod ground;
#[allow(dead_code)]
#[path = "../uzor-grove/assets.rs"]
mod assets;
#[allow(dead_code)]
#[path = "../uzor-grove/world.rs"]
mod world;
#[allow(dead_code)]
#[path = "../uzor-grove/tools.rs"]
mod tools;
mod studio;
#[allow(dead_code)] // Animation channels are also compiled by the Relay client.
mod glb;
mod lagoon;
mod oasis;
mod unreal;
#[cfg(test)]
mod tests;

use std::{collections::BTreeMap, fs, path::{Path,PathBuf}, process::{Command,Stdio}};
use serde_json::{json,Value};
use uzor_framework::production::RATE;
use uzor_simulation::{game::{Game,Span},take::{Clock,Take}};

type Result<T> = std::result::Result<T,String>;
const USAGE: &str = "uzor-scene oasis NEW_DIR --wasm FILE
uzor-scene pack NEW_DIR [--blender EXE] [--godot EXE] [--level FILE --edits FILE | --blend FILE] [--route FILE] [--fps N]
uzor-scene workshop OUTPUT --saves DIR --godot EXE [--blender EXE] [--open]
uzor-scene record NEW_DIR [--level FILE] [--edits FILE] [--route FILE] [--fps N]
uzor-scene cut PACKAGE NEW_DIR --blender EXE --studio EXE [--route FILE] [--fps N]
uzor-scene unreal PACKAGE NEW_DIR [--unreal UnrealEditor-Cmd.exe] [--animated]";
const ROUTE: &str = include_str!("../uzor-grove/route.json");

fn err(e: impl std::fmt::Display) -> String { e.to_string() }

struct Options(BTreeMap<String,PathBuf>);

impl Options {
    fn parse(args: &[String], allowed: &[&str]) -> Result<Self> {
        let mut map = BTreeMap::new();
        for pair in args.chunks(2) {
            let [k,v] = pair else { return Err(USAGE.into()) };
            if !allowed.contains(&k.as_str()) || v.is_empty() || map.insert(k.clone(),PathBuf::from(v)).is_some() {
                return Err(format!("invalid or repeated argument {k}\n{USAGE}"));
            }
        }
        Ok(Self(map))
    }
    fn get(&self, key: &str) -> Option<&Path> { self.0.get(key).map(PathBuf::as_path) }
    fn exe(&self, key: &str) -> Result<&Path> {
        self.get(key).filter(|p|p.is_absolute() && p.is_file())
            .ok_or_else(||format!("supply {key} with an absolute executable path"))
    }
    fn clock(&self, default: u32) -> Result<Clock> {
        let fps = self.get("--fps").map(|v|v.to_string_lossy().parse::<u32>().map_err(err))
            .transpose()?.unwrap_or(default);
        Clock::new(RATE,fps).map_err(err)
    }
    fn route(&self, default: Option<&Path>) -> Result<Vec<Span>> {
        let input: Vec<Span> = match self.get("--route").or(default) {
            Some(path) => tools::read(path)?,
            None => serde_json::from_str(ROUTE).map_err(err)?,
        };
        Game::validate_inputs(&input)?;
        if input.is_empty() { return Err("empty route".into()); }
        Ok(input)
    }
}

fn run(cmd: &mut Command, root: &Path, log: &str) -> Result<()> {
    #[cfg(windows)] {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let path = root.join(format!("{log}.log"));
    let file = fs::File::create_new(&path).map_err(err)?;
    let status = cmd.current_dir(root).stdin(Stdio::null()).stderr(file.try_clone().map_err(err)?)
        .stdout(file).status().map_err(|e|format!("{log} failed to start: {e}"))?;
    if !status.success() { return Err(format!("{status}, see {}",path.display())); }
    Ok(())
}

fn blend(exe: &Path, open: Option<&Path>, root: &Path, name: &str, script: &str, paths: &[&Path]) -> Result<()> {
    let file = root.join(format!("tools/{name}.py"));
    fs::write(&file,script).map_err(err)?;
    let mut cmd = Command::new(exe);
    cmd.args(["--background","--factory-startup","--disable-autoexec","--threads","4"]);
    if let Some(stage) = open { cmd.arg(stage); }
    cmd.args(["--python-exit-code","1","--python"]).arg(file).arg("--").args(paths);
    run(&mut cmd,root,name)
}

fn edit(w: &mut world::World, edits: &[Value]) -> Result<()> {
    if edits.len()>128 { return Err("too many strokes".into()); }
    for op in edits {
        match op["id"].as_str() {
            Some("wall"|"crown"|"trunk"|"aim"|"height"|"sun"|"offset"|"softness"|"opacity"|
                 "spawn"|"exit"|"pickup"|"hazard"|"flip"|"undo") => { tools::command(w,op)?; }
            _ => return Err("expected a scene edit".into()),
        }
    }
    Ok(())
}

fn check_run(take: &Take, report: &Value) -> Result<Value> {
    let mut events = vec![];
    let mut touches = vec![];
    for cue in &take.cues {
        if cue.contact.is_some() {
            touches.push(json!([cue.at.tick,cue.kind=="touch"]));
        } else {
            events.push(json!([cue.at.tick,cue.kind,cue.index]));
        }
    }
    let pose = take.poses.last().ok_or("no poses")?;
    let pos = &report["position"];
    let mut distance = 0.0_f64;
    for (field,expected) in [&pos[0],&report["height"],&pos[1]].into_iter().zip(pose.position) {
        distance = distance.hypot(field.as_f64().ok_or("invalid Jolt position")?-expected);
    }
    let matches = report["events"] == json!(events) && report["touches"] == json!(touches)
        && report["tick"] == take.poses.len()-1 && report["outcome"] == json!(take.outcome) && distance<0.002;
    Ok(json!({"matches":matches,"distance_m":distance,"tolerance_m":0.002,
        "expected":{"events":events,"touches":touches,"tick":take.poses.len()-1,"outcome":take.outcome}}))
}

fn godot(exe: &Path, root: &Path, take: &Take) -> Result<()> {
    let project = root.join("game");
    let result = root.join("jolt.json");
    for (name,import) in [("import",true),("replay",false)] {
        let mut cmd = Command::new(exe);
        cmd.args(["--headless","--path"]).arg(&project).arg("--log-file").arg(root.join(format!("{name}.godot.log")));
        if import { cmd.arg("--import"); }
        else {
            cmd.args(["--fixed-fps","120","--quit-after","38000","--","--take=res://route.json"])
                .arg(format!("--result={}",result.to_string_lossy().replace('\\',"/")));
        }
        run(&mut cmd,root,name)?;
    }
    let check = check_run(take,&tools::read(&result)?)?;
    tools::dump(root,"comparison.json",&check)?;
    if check["matches"] != true {
        return Err("Jolt replay differs from Rust, see comparison.json and jolt.json".into());
    }
    Ok(())
}

fn pack(root: &Path, opts: Options, build: bool) -> Result<()> {
    let clock = opts.clock(24)?;
    let route = opts.route(None)?;
    let edits: Vec<Value> = opts.get("--edits").map(tools::read).transpose()?.unwrap_or_default();
    let source = opts.get("--blend");
    let mut original = if let Some(stage) = source {
        if !stage.is_file() || opts.get("--level").is_some() || opts.get("--edits").is_some() {
            return Err("use one existing Blender file or a level and strokes".into());
        }
        None
    } else {
        let mut w = tools::load(opts.get("--level"))?;
        edit(&mut w,&edits)?;
        Some(w)
    };
    let blender = opts.get("--blender").map(|_|opts.exe("--blender")).transpose()?;
    if source.is_some() && blender.is_none() { return Err("--blend needs --blender".into()); }
    let engine = opts.get("--godot").map(|_|opts.exe("--godot")).transpose()?;
    fs::create_dir(root).map_err(err)?;
    let baked = root.join("uzor");
    let game = root.join("game");
    if let Some(w) = &original { tools::bake(w,&baked)?; }
    fs::create_dir(&game).map_err(err)?;
    let w = if let Some(file) = source {
        let stage = root.join("Lagoon.blend");
        fs::copy(file,&stage).map_err(err)?;
        fs::create_dir(root.join("tools")).map_err(err)?;
        blend(opts.exe("--blender")?,Some(&stage),root,"publish",include_str!("../uzor-grove/production/publish.py"),&[&game])?;
        let verified = tools::load(Some(&game.join("level.json")))?;
        tools::bake(&verified,&baked)?;
        verified
    } else {
        let w = original.take().ok_or("no level")?;
        tools::dump(&game,"level.json",&json!(w.level))?;
        if build {
            let atlas = fs::read(baked.join("atlas.png")).map_err(err)?;
            fs::write(game.join("Island.glb"),lagoon::generate(&w,&atlas)?).map_err(err)?;
            fs::create_dir(root.join("tools")).map_err(err)?;
            if let Some(exe) = blender {
                blend(exe,None,root,"lagoon",include_str!("../uzor-grove/production/lagoon.py"),&[&game,root])?;
            }
        }
        w
    };
    if build {
        for (name,text) in [
            ("project.godot",include_str!("../uzor-grove/production/godot/project.godot")),
            ("Harbor.tscn",include_str!("../uzor-grove/production/godot/Harbor.tscn")),
            ("harbor.gd",include_str!("../uzor-grove/production/godot/harbor.gd")),
        ] { fs::write(game.join(name),text).map_err(err)?; }
        fs::write(root.join("tools/render.py"),include_str!("../uzor-grove/production/render.py")).map_err(err)?;
    }
    tools::dump(&game,"route.json",&json!(route))?;
    let take = Take::record(&w.level.course,&route,clock)?;
    tools::dump(root,"scene.json",&json!({"version":1,"clock":clock,"edits":edits,
        "origin":if source.is_some() { "blender" } else { "uzor" },
        "level":w.level,"frames":take.frames,"outcome":take.outcome,"cues":take.cues}))?;
    fs::write(root.join("motion.json"),serde_json::to_vec(&take).map_err(err)?).map_err(err)?;
    if let Some(exe) = engine { godot(exe,root,&take)?; }
    println!("{}",json!({"scene":root,"frames":take.frames,"outcome":take.outcome,"checked_jolt":engine.is_some()}));
    Ok(())
}

/// Explicit, user-launched bridge from the last Grove save to a new project.
/// There is no watcher and no implicit launch after pack, cut, or record.
fn workshop(out: &Path, mut opts: Options, open: bool) -> Result<()> {
    let saves=opts.get("--saves").ok_or("missing --saves directory")?;
    let mut latest=None;
    if saves.is_dir() {
        for entry in fs::read_dir(saves).map_err(err)? {
            let item=entry.map_err(err)?;
            if !item.file_type().map_err(err)?.is_dir() { continue; }
            let name=item.file_name();
            let Some(stamp)=name.to_str().and_then(|s|s.strip_prefix("grove-"))
                .and_then(|s|s.parse::<u128>().ok()) else { continue; };
            let dir=item.path();
            if dir.join("build.json").is_file() && dir.join("level.json").is_file()
                && latest.as_ref().is_none_or(|(t,_)|stamp>*t) {
                latest=Some((stamp,dir));
            }
        }
    }
    let godot=opts.exe("--godot")?.to_owned();
    let mut recording=false;
    if let Some((_,dir))=latest {
        opts.0.insert("--level".into(),dir.join("level.json"));
        let path=dir.join("recording.json");
        if path.is_file() && !tools::read::<Vec<Span>>(&path)?.is_empty() {
            opts.0.insert("--route".into(),path);
            recording=true;
        }
    }
    let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(err)?.as_millis();
    let root=out.join(format!("harbor-{stamp}"));
    // A player's route is allowed to end mid-game. Compare on explicit pack only.
    opts.0.remove("--godot");
    pack(&root,opts,true)?;
    let dir=root.join("game");
    run(Command::new(&godot).args(["--headless","--path"]).arg(&dir)
        .arg("--log-file").arg(root.join("import.godot.log")).arg("--import"),&root,"import")?;
    if !dir.join("Island.glb.import").is_file() { return Err("GLB import failed".into()); }
    if open {
        let mut game=Command::new(godot);
        game.arg("--path").arg(&dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)] {
            use std::os::windows::process::CommandExt;
            game.creation_flags(0x0800_0000);
        }
        if recording { game.args(["--","--autoplay"]); }
        game.spawn().map_err(err)?;
    }
    Ok(())
}

fn cli(args: &[String]) -> Result<()> {
    match args {
        [cmd,dest,opt,wasm] if cmd=="oasis" && opt=="--wasm" => {
            oasis::export(Path::new(dest),Path::new(wasm))
        }
        [cmd,dest,rest @ ..] if cmd=="workshop" => {
            let open=rest.last().is_some_and(|s|s=="--open");
            let options=Options::parse(&rest[..rest.len()-open as usize],&["--godot","--saves","--blender"])?;
            workshop(&std::path::absolute(dest).map_err(err)?,options,open)
        }
        [cmd,dest,rest @ ..] if cmd=="record" || cmd=="pack" => {
            let mut keys = vec!["--level","--edits","--fps","--route"];
            if cmd=="pack" { keys.extend(["--blend","--blender","--godot"]); }
            pack(&std::path::absolute(dest).map_err(err)?,Options::parse(rest,&keys)?,cmd=="pack")
        }
        [cmd,src,dest,rest @ ..] if cmd=="cut" || cmd=="unreal" => {
            let src = std::path::absolute(src).map_err(err)?;
            let root = std::path::absolute(dest).map_err(err)?;
            if cmd=="cut" && !src.join("game/Island.glb").is_file() { return Err("expected a packed scene".into()); }
            if cmd=="cut" {
                studio::cut(&src,&root,Options::parse(rest,&["--studio","--blender","--route","--fps"])?)
            } else {
                let animated=rest.last().is_some_and(|s|s=="--animated");
                let opts=Options::parse(&rest[..rest.len()-animated as usize],&["--unreal"])?;
                unreal::project(&src,&root,opts,animated)
            }
        }
        _ => Err(USAGE.into()),
    }
}

fn main() {
    if let Err(e) = cli(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
