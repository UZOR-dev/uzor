//! Run the native editor, review a storyboard or render a range of project frames.
use std::path::PathBuf;
use uzor_examples::{page_app::PageApp,studio::Studio};
use uzor_framework::host::native::{DevControlConfig,NativeOptions,run_native};

fn main()->Result<(),String>{
    let mut args=std::env::args_os().skip(1);
    let (mut score,mut stems,mut proxy,mut take,mut board,mut movie)=(None,None,None,None,None,None);
    let mut quiet=false;
    let mut library=None;
    while let Some(flag)=args.next(){
        let mut path=||args.next().map(PathBuf::from).ok_or("missing path");
        match flag.to_str(){
            Some("--score")=>score=Some(path()?),
            Some("--stems")=>stems=Some(path()?),
            Some("--proxy")=>proxy=Some(path()?),
            Some("--take")=>take=Some(path()?),
            Some("--library")=>library=Some(path()?),
            Some("--board")=>board=Some((path()?,path()?)),
            Some("--movie")=>{
                let out=path()?;
                let mut n=||args.next().and_then(|v|v.to_str()?.parse::<u32>().ok()).ok_or("expected frame number");
                movie=Some((out,n()?,n()?));
            }
            Some("--quiet"|"--headless")=>quiet=true,
            Some("--dev")=>{}
            _=>return Err("uzor-studio [--score SCORE] [--stems DIR] [--proxy RGBA] [--take NEW_DIR | --library DIR] [--dev | --headless] [--quiet] [--board STORY NEW_DIR | --movie NEW_DIR START COUNT]".into()),
        }
    }
    if board.is_some()&&movie.is_some(){return Err("choose board or movie".into());}
    if let Some(dir)=library{
        if take.is_some()||!dir.is_dir(){return Err("use --library with an existing folder".into());}
        let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?;
        take=Some(dir.join(format!("take-{}-{}",stamp.as_millis(),std::process::id())));
    }
    let mut page=Studio::load(score.as_deref(),stems.as_deref(),proxy.as_deref(),take,quiet)?;
    if let Some((story,out))=board{return page.board(&story,&out);}
    if let Some((out,start,count))=movie{return page.movie(&out,start,count);}
    page.enable_movie_export(stems,proxy)?;
    let app=PageApp::new(page);
    let config=app.runtime_config();
    let options=NativeOptions{
        dev_control:DevControlConfig::from_args_env("uzor-studio","Uzor Studio","UZOR_STUDIO_DEV"),
        ..NativeOptions::default()
    };
    run_native(app,config,options).map_err(|e|e.to_string())
}
