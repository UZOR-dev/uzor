//! Run the native editor, review a storyboard or render a range of project frames.
use std::path::PathBuf;
use uzor_examples::{page_app::PageApp,studio::Studio};
use uzor_framework::host::native::{DevControlConfig,NativeOptions,run_native};

fn main()->Result<(),String>{
    let mut args=std::env::args_os().skip(1).peekable();
    if args.peek().is_some_and(|s|s=="--compose"){
        args.next();
        let out=PathBuf::from(args.next().ok_or("uzor-studio --compose NEW_DIR phase54|volta16|rally|relay|stamp|tide|blue|dust|spring|cinder|nod|glass")?);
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
            _=>return Err("uzor-studio --compose NEW_DIR phase54|volta16|rally|relay|stamp|tide|blue|dust|spring|cinder|nod|glass [--seed N] [--tone X] [--drive X]\nuzor-studio --analyze NEW_DIR MEDIA [BPM]\nuzor-studio --assemble NEW_DIR TAKE_OR_FILE...\nuzor-studio [--project DIR | --score SCORE] [--stems DIR] [--proxy RGBA] [--reel DIR] [--workspace | --feed NAME | --live-feed NAME] [--take NEW_DIR | --library DIR] [--dev | --headless] [--quiet] [--board STORY NEW_DIR | --pipe START COUNT | (--movie|--frames|--audio|--tracks) NEW_DIR START COUNT]".into()),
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
