//! Run the native editor, review a storyboard or render a range of project frames.
use std::path::PathBuf;
use uzor_examples::{page_app::PageApp,studio::Studio};
use uzor_framework::host::native::{DevControlConfig,NativeOptions,run_native};

// Ship the analysis adapter in the executable. No checkout or agent session
// is needed at runtime. Only static modules from this build enter stdin.
fn inspect(args:Vec<std::ffi::OsString>)->Result<(),String>{
    use std::{io::Write,process::{Command,Stdio}};
    let [source,out,opts @ ..]=args.as_slice() else{
        return Err("uzor-studio --inspect SOURCE NEW_DIR [--allow-network] [--mode speech|music] [--asr-model DIR] [--pose-model TASK --hand-model TASK] [--face-model TASK --face-box X,Y,W,H --face-actor echo|rook --face-profile FILE] [--start S --duration S] [--open]".into());
    };
    let exe=std::env::current_exe().map_err(|e|e.to_string())?;
    let root=PathBuf::from(out);
    if root.exists(){return Err("expected a new review directory".into());}
    let mut python=Command::new("python");
    python.args(["-B","-P","-c",r#"
import sys,json,types
for name,body in json.load(sys.stdin.buffer):
    m=types.ModuleType(name)
    sys.modules[name]=m
    if '.' in name:
        parent,key=name.split('.')
        setattr(sys.modules[parent],key,m)
    exec(compile(body,name,'exec'),m.__dict__)
"#]).arg(source).arg("--out").arg(out).arg("--extract").arg("--studio").arg(&exe);
    let mut open=false;
    let mut extra=opts.iter();
    while let Some(k)=extra.next(){
        match k.to_str(){
            Some("--open")=>open=true,
            Some("--allow-network"|"--allow-loopback")=>{python.arg(k);}
            Some("--start"|"--duration"|"--origin"|"--attach"|"--captions"|"--caption-offset"|"--caption-kind"|
                 "--pose-model"|"--hand-model"|"--face-model"|"--face-profile"|"--face-box"|"--face-actor"|"--mode"|"--asr-model"|"--lang"|"--query"|"--threshold"|"--hot"|"--video-stream"|"--audio-stream")=>{
                python.arg(k).arg(extra.next().ok_or("missing inspect argument")?);
            }
            _=>return Err("unknown inspect option".into()),
        }
    }
    #[cfg(windows)] {
        use std::os::windows::process::CommandExt;
        python.creation_flags(0x08000000);
    }
    let modules=[("analysis",""),("analysis.listen",include_str!("../studio/analysis/listen.py")),
        ("eyelids",include_str!("../studio/eyelids.py")),
        ("gesture_capture",include_str!("../studio/gesture_capture.py")),
        ("face_capture",include_str!("../studio/face_capture.py")),
        ("broadcast",include_str!("../studio/broadcast.py")),("speech",include_str!("../studio/speech.py")),
        ("media_window",include_str!("../studio/media_window.py")),("__main__",include_str!("../studio/inspect_media.py"))];
    let bytes=serde_json::to_vec(&modules).map_err(|e|e.to_string())?;
    let mut child=python.stdin(Stdio::piped()).spawn().map_err(|e|format!("Python 3.11+ required: {e}"))?;
    let sent=child.stdin.take().unwrap().write_all(&bytes);
    let status=child.wait().map_err(|e|e.to_string())?;
    sent.map_err(|e|e.to_string())?;
    let project=root.join("Project");
    if !status.success()||!project.join("score.json").is_file(){
        return Err("analysis incomplete, check report.json for source and track availability".into());
    }
    if open{
        let library=root.join("Edits");
        std::fs::create_dir(&library).map_err(|e|e.to_string())?;
        let result=Command::new(exe).arg("--project").arg(project).args(["--dev","--library"])
            .arg(library).status().map_err(|e|e.to_string())?;
        if !result.success(){return Err("could not open media desk".into());}
    }
    Ok(())
}

fn main()->Result<(),String>{
    let mut args=std::env::args_os().skip(1).peekable();
    if args.peek().is_some_and(|s|s=="--inspect"){return inspect(args.skip(1).collect());}
    if args.peek().is_some_and(|s|s=="--studies"){
        let mut words=std::env::args().skip(2);
        let root=words.next().ok_or("uzor-studio --studies NEW_DIR [S002 ...]")?;
        return Studio::studies(&PathBuf::from(root),words.collect());
    }
    if args.peek().is_some_and(|s|s=="--compose"){
        args.next();
        let out=PathBuf::from(args.next().ok_or("uzor-studio --compose NEW_DIR phase54|volta16|rally|relay|stamp|tide|blue|dust|spring|cinder|nod|glass|volt|onair")?);
        let name=args.next().ok_or("expected composition name")?;
        let (mut seed,mut tone,mut drive)=(None,1.,1.);
        while let Some(flag)=args.next(){
            let raw=args.next().ok_or("missing composer value")?;
            let value=raw.to_str().ok_or("invalid composer value")?;
            match flag.to_str(){
                Some("--seed")=>seed=Some(value.parse().map_err(|_|"invalid seed")?),
                Some("--tone")=>tone=value.parse().map_err(|_|"invalid tone")?,
                Some("--drive")=>drive=value.parse().map_err(|_|"invalid drive")?,
                _=>return Err("expected --seed, --tone or --drive".into()),
            }
        }
        return Studio::compose(&out,&name.to_string_lossy(),seed,tone,drive);
    }
    if args.peek().is_some_and(|s|s=="--analyze"){
        args.next();
        let out=PathBuf::from(args.next().ok_or("uzor-studio --analyze NEW_DIR MEDIA [BPM]")?);
        let media=PathBuf::from(args.next().ok_or("missing audio or video path")?);
        let bpm=args.next().map(|n|n.to_string_lossy().parse::<u32>().map_err(|_|"invalid BPM")).transpose()?;
        if args.next().is_some(){return Err("unexpected analysis option".into());}
        return Studio::analyze(&out,&media,bpm);
    }
    if args.peek().is_some_and(|s|s=="--assemble"){
        args.next();
        let out=PathBuf::from(args.next().ok_or("uzor-studio --assemble NEW_DIR TAKE_OR_FILE...")?);
        let movies=args.map(PathBuf::from).collect::<Vec<_>>();
        return Studio::assemble(&out,&movies);
    }
    let (mut score,mut stems,mut proxy,mut take,mut board,mut movie)=(None,None,None,None,None,None);
    let mut quiet=false;
    let mut reel=None;
    let mut workspace=false;
    let mut feed=None;
    let mut live=false;
    let mut pipe=None;
    let mut library=None;
    while let Some(flag)=args.next(){
        let mut path=||args.next().map(PathBuf::from).ok_or("missing path");
        let option=flag.to_str();
        match option{
            Some("--feed"|"--live-feed")=>{
                if feed.is_some(){return Err("select one output feed".into());}
                live=option==Some("--live-feed");
                feed=Some(args.next().and_then(|v|v.into_string().ok()).ok_or("expected feed name")?);
            }
            Some("--pipe")=>{
                let mut n=||args.next().and_then(|v|v.to_str()?.parse::<u32>().ok()).ok_or("expected frame number");
                pipe=Some((n()?,n()?));
            }
            Some("--reel")=>reel=Some(path()?),
            Some("--workspace")=>workspace=true,
            Some("--project")=>{
                let dir=path()?;
                score=Some(dir.join("score.json"));
                stems=Some(dir.clone());
                reel=dir.join("source.rgba").is_file().then_some(dir);
            }
            Some("--score")=>score=Some(path()?),
            Some("--stems")=>stems=Some(path()?),
            Some("--proxy")=>proxy=Some(path()?),
            Some("--take")=>take=Some(path()?),
            Some("--library")=>library=Some(path()?),
            Some("--board")=>board=Some((path()?,path()?)),
            Some("--movie"|"--frames"|"--audio"|"--tracks")=>{
                if movie.is_some(){return Err("only one output range allowed".into());}
                let out=path()?;
                let mut n=||args.next().and_then(|v|v.to_str()?.parse::<u32>().ok()).ok_or("expected frame number");
                movie=Some((out,n()?,n()?,option.unwrap().to_string()));
            }
            Some("--quiet"|"--headless")=>quiet=true,
            Some("--dev")=>{}
            _=>return Err("uzor-studio --inspect SOURCE NEW_DIR [--start S --duration S] [--allow-network] [--captions FILE] [--pose-model TASK --hand-model TASK] [--face-model TASK --face-box X,Y,W,H --face-actor echo|rook --face-profile FILE] [--open]\nuzor-studio --studies NEW_DIR [S002 ... delivery]\nuzor-studio --compose NEW_DIR phase54|volta16|rally|relay|stamp|tide|blue|dust|spring|cinder|nod|glass|volt|onair [--seed N] [--tone X] [--drive X]\nuzor-studio --analyze NEW_DIR MEDIA [BPM]\nuzor-studio --assemble NEW_DIR TAKE_OR_FILE...\nuzor-studio [--project DIR | --score SCORE] [--stems DIR] [--proxy RGBA] [--reel DIR] [--workspace | --feed NAME | --live-feed NAME] [--take NEW_DIR | --library DIR] [--dev | --headless] [--quiet] [--board STORY NEW_DIR | --pipe START COUNT | (--movie|--frames|--audio|--tracks) NEW_DIR START COUNT]".into()),
        }
    }
    if [board.is_some(),movie.is_some(),pipe.is_some(),live].iter().filter(|v|**v).count()>1 {
        return Err("select one board, range, pipe or live output".into());
    }
    if workspace&&feed.is_some(){return Err("choose --workspace or --feed".into());}
    if let Some(dir)=library{
        if take.is_some()||!dir.is_dir(){return Err("use --library with an existing folder".into());}
        let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?;
        take=Some(dir.join(format!("take-{}-{}",stamp.as_millis(),std::process::id())));
    }
    let mut page=Studio::load(score.as_deref(),stems.as_deref(),proxy.as_deref(),take,quiet)?;
    page.bind_reel(reel.as_deref(),workspace)?;
    if let Some(route)=feed{page.feed(&route,live)?;}
    page.print_transport(pipe.is_some()||board.is_some()||movie.as_ref().is_some_and(|m|m.3=="--movie"));
    if let Some((start,count))=pipe{return page.pipe(start,count);}
    if let Some((story,out))=board{return page.board(&story,&out);}
    if let Some((out,start,count,kind))=movie{
        if kind=="--movie"{return page.movie(&out,start,count);}
        if kind=="--tracks"{return page.tracks(&out,start,count);}
        return page.frames(&out,start,count,kind=="--frames");
    }
    page.enable_movie_export(stems,proxy)?;
    let app=PageApp::new(page);
    let config=app.runtime_config();
    let options=NativeOptions{
        dev_control:DevControlConfig::from_args_env("uzor-studio","Uzor Studio","UZOR_STUDIO_DEV"),
        ..NativeOptions::default()
    };
    run_native(app,config,options).map_err(|e|e.to_string())
}
