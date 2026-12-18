//! Agent tools. RPCs never choose a path. File I/O is limited to explicit CLI
//! invocations and the local editor's save button.
use std::{fs, io::{BufWriter, Read, Write}, path::Path};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use uzor_simulation::{contact::P, game::{Game, Span}, texture::Image};
use crate::{assets::Level, world::{Edit, Param, Tool, World}};

fn parse<T: DeserializeOwned>(v: &Value) -> Result<T,String> {
    serde_json::from_value(v.clone()).map_err(|e|e.to_string())
}

pub fn read<T: DeserializeOwned>(file: &Path) -> Result<T,String> {
    let mut bytes = vec![];
    fs::File::open(file).map_err(|e|e.to_string())?.take(2_097_153)
        .read_to_end(&mut bytes).map_err(|e|e.to_string())?;
    if bytes.len() > 2_097_152 { return Err("file exceeds two MiB".into()); }
    serde_json::from_slice(&bytes).map_err(|e|e.to_string())
}

pub fn plan(world: &World, spans: &[Span]) -> Result<Value,String> {
    let mut game = Game::new(&world.level.course)?;
    game.run(spans)?;
    Ok(json!({"revision":world.rev.get(),"state":game.state(),
        "probe":world.probe(game.state().position)}))
}

pub const QUERIES: [&str;5] = ["world-state","world-level","world-probe","world-run","world-log"];

pub fn query(world: &World, method: &str, params: &Value) -> Result<Value,String> {
    match method {
        "world-state" => Ok(world.state()),
        "world-level" => Ok(json!({"revision":world.rev.get(),"level":world.level})),
        "world-probe" => {
            let p: P = parse(&params["xz"])?;
            if p.0.abs() > 7. || p.1.abs() > 4. { return Err("outside field".into()); }
            Ok(world.probe(p))
        }
        "world-run" => plan(world,&parse::<Vec<Span>>(&params["inputs"])?),
        "world-log" => Ok(json!({"revision":world.rev.get(),"inputs":world.log})),
        _ => Err("unknown query".into()),
    }
}

pub fn command(w: &mut World, cmd: &Value) -> Result<Value,String> {
    if cmd["revision"].as_u64() != Some(w.rev.get()) { return Err("stale revision".into()); }
    if cmd.get("tick").is_some_and(|t| t.as_u64() != Some(w.game.state().tick as u64)) {
        return Err("stale tick".into());
    }
    let v = &cmd["value"];
    let n = || v.as_f64().ok_or("expected number");
    let op = match cmd["id"].as_str().ok_or("missing id")? {
        "load" => Some(Edit::New(parse(v)?)),
        "crown" => Some(Edit::Ink(Tool::Crown,parse(v)?)),
        "trunk" => Some(Edit::Ink(Tool::Trunk,parse(v)?)),
        "wall" => Some(Edit::Ink(Tool::Fence,parse(v)?)),
        "flip" => Some(Edit::Flip),
        "sun" => Some(Edit::Sun(parse(v)?)),
        "aim" => Some(Edit::Point(Tool::Aim,parse(v)?)),
        "pickup" => Some(Edit::Point(Tool::Pickup,parse(v)?)),
        "hazard" => Some(Edit::Point(Tool::Hazard,parse(v)?)),
        "spawn" => Some(Edit::Point(Tool::Spawn,parse(v)?)),
        "exit" => Some(Edit::Point(Tool::Exit,parse(v)?)),
        "height" => Some(Edit::Adjust(Param::Height,n()?)),
        "opacity" => Some(Edit::Adjust(Param::Opacity,n()?)),
        "softness" => Some(Edit::Adjust(Param::Softness,n()?)),
        "offset" => Some(Edit::Adjust(Param::Offset,n()?)),
        "undo" => Some(Edit::Undo),
        "play" => { w.play(); None }
        "pause" => { w.pause(); None }
        "reset" => { w.reset(); None }
        "replay" => { w.repeat()?; None }
        "seek" => { w.seek(parse(v)?)?; None }
        "drive" => {
            let spans: Vec<Span> = parse(v)?;
            if w.running || w.replay.is_some() { return Err("reset or pause before driving".into()); }
            if spans.iter().map(|s|s.ticks as u64).sum::<u64>() + w.game.state().tick as u64 > 36_000 {
                return Err("recording budget exceeded".into());
            }
            // Validate the full batch first. Log only steps consumed before a terminal state.
            Game::validate_inputs(&spans)?;
            for span in spans {
                let t = w.game.state().tick;
                w.game.run(&[span])?;
                let ticks = w.game.state().tick-t;
                if ticks == 0 { break; }
                w.log.push(Span { ticks, ..span });
            }
            None
        }
        _ => return Err("unknown operation".into()),
    };
    if let Some(op) = op { w.edit(op)?; } else { w.rev.bump(); }
    Ok(w.state())
}

fn png(path: &Path, image: &Image) -> Result<(),String> {
    let f = BufWriter::new(fs::File::create(path).map_err(|e|e.to_string())?);
    let mut enc = png_codec::Encoder::new(f,image.width as u32,image.height as u32);
    enc.set_color(png_codec::ColorType::Rgba);
    enc.set_depth(png_codec::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e|e.to_string())?;
    writer.write_image_data(&image.pixels).map_err(|e|e.to_string())?;
    writer.finish().map_err(|e|e.to_string())
}

fn obj(dir: &Path, world: &World) -> std::io::Result<()> {
    let mesh = &world.assets.mesh;
    let mut f = BufWriter::new(fs::File::create(dir.join("tree.obj"))?);
    writeln!(f,"mtllib tree.mtl\no Tree\nusemtl Atlas")?;
    for v in &mesh.vertices {
        let [x,y,z] = v.position.to_array();
        writeln!(f,"v {x} {y} {z}")?;
    }
    for v in &mesh.vertices { writeln!(f,"vt {} {}",v.uv[0],1.-v.uv[1])?; }
    for v in &mesh.vertices {
        let [x,y,z] = v.normal.to_array();
        writeln!(f,"vn {x} {y} {z}")?;
    }
    for tri in mesh.indices.chunks_exact(3) {
        let (a,b,c) = (tri[0]+1,tri[1]+1,tri[2]+1);
        writeln!(f,"f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}")?;
    }
    f.flush()?;
    fs::write(dir.join("tree.mtl"),"newmtl Atlas\nKd 1 1 1\nmap_Kd atlas.png\n")
}

pub fn dump(dir: &Path, name: &str, value: &Value) -> Result<(),String> {
    let data = serde_json::to_vec_pretty(value).map_err(|e|e.to_string())?;
    fs::write(dir.join(name),data).map_err(|e|e.to_string())
}

pub fn bake(w: &World, dir: &Path) -> Result<(),String> {
    fs::create_dir(dir).map_err(|e|e.to_string())?;
    dump(dir,"level.json",&json!(w.level))?;
    dump(dir,"recording.json",&json!(w.log))?;
    let a = &w.assets;
    let mask = Image::from_fn(a.shadow.width,a.shadow.height,|x,y|
        [0,0,0,a.shadow.alpha[x+y*a.shadow.width]]);
    for (name,img) in [("atlas",&a.atlas),("terrain",&a.terrain),("shadow",&mask),
        ("tree",&a.front),("tree-angled",&a.angled),("top",&a.views[0]),("perspective",&a.views[1])] {
        png(&dir.join(format!("{name}.png")),img)?;
    }
    obj(dir,w).map_err(|e|e.to_string())?;
    #[cfg(feature = "simulation-urx")]
    let urx = {
        let buffer = a.mesh.urx();
        json!({"vertices":buffer.vertices.len(),"indices":buffer.indices.len()})
    };
    #[cfg(not(feature = "simulation-urx"))]
    let urx = Value::Null;
    dump(dir,"build.json",&json!({"state":w.state(),"urx":urx}))
}

pub fn load(file: Option<&Path>) -> Result<World,String> {
    let l = match file { Some(path) => read(path)?, None => Level::example() };
    World::new(l).map_err(String::from)
}
