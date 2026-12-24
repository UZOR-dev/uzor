//! Native launch and offline WASM packaging shared by the two executables.
use uzor_examples::{page_app::{Page,PageApp},boring::Boring};
use uzor_framework::host::native::{DevControlConfig,NativeOptions,run_native};

#[derive(Default)]
pub struct Options{
    pub source:Option<String>,
    pub play:bool,
    pub example:bool,
    pub editor:bool,
    pub workspace:bool,
    pub frames:Option<std::ffi::OsString>,
}

impl Options{
    pub fn parse(human_bindings:Option<fn(String)->Result<String,String>>,template:&str,help:&str)->Result<Option<Self>,String>{
        let human=human_bindings.is_some();
        let mut options=Self::default();
        let mut args=std::env::args_os().skip(1);
        while let Some(arg)=args.next(){
            match arg.to_str(){
                Some("--dev"|"--headless")=>{},
                Some("--standalone") if !human=>{},
                Some("--boring") if human=>options.editor=true,
                Some("--workspace") if human=>options.workspace=true,
                Some("--example")=>options.example=true,
                Some("--play")=>options.play=true,
                Some("--pack")=>{
                    let bindings=args.next().ok_or("missing bindings")?;
                    let wasm=args.next().ok_or("missing wasm")?;
                    let output=args.next().ok_or("missing html path")?;
                    if args.next().is_some(){return Err("unexpected pack arguments".into());}
                    let bindings=std::fs::read_to_string(bindings).map_err(|e|e.to_string())?;
                    let bindings=if let Some(pack)=human_bindings{pack(bindings)?}else{bindings};
                    let wasm=std::fs::read(wasm).map_err(|e|e.to_string())?;
                    if let Some(data)=options.source.as_deref(){Boring::open(Some(data))?;}
                    let html=uzor_export::html::standalone(template,&bindings,&wasm,&[
                        ("PROJECT",options.source.as_deref().unwrap_or("").as_bytes()),
                        ("FONT",include_bytes!("../../../../uzor-fonts/fonts/Inter-400.ttf")),
                        ("LICENSE",include_bytes!("../../../../uzor-fonts/fonts/Inter-OFL.txt")),
                    ])?;
                    std::fs::write(output,html).map_err(|e|e.to_string())?;
                    return Ok(None);
                }
                Some("--project")=>{
                    let path=args.next().ok_or("missing recipe path")?;
                    use std::io::Read;
                    let file=std::fs::File::open(path).map_err(|e|e.to_string())?;
                    let mut data=String::new();
                    file.take(131073).read_to_string(&mut data).map_err(|e|e.to_string())?;
                    if data.len()>131072{return Err("project exceeds 128 KiB".into());}
                    options.source=Some(data);
                }
                Some("--frames")=>options.frames=Some(args.next().ok_or("missing output directory")?),
                _=>return Err(help.into()),
            }
        }
        if options.workspace&&(options.play||options.editor||options.example){return Err(help.into());}
        Ok(Some(options))
    }
}

pub fn run<P:Page>(page:P,name:&'static str,title:&'static str,env:&'static str)->Result<(),String>{
    let app=PageApp::new(page);
    let mut config=app.runtime_config();
    // Only the OS owns the real window frame. All simulation controls belong to the page.
    config.windows[0].decorations=true;
    let options=NativeOptions{
        // DevControl never creates a desktop window or changes the host cursor.
        dev_control:DevControlConfig::from_args_env(name,title,env).map(|mut c|{c.headless=true;c}),
        ..NativeOptions::default()
    };
    run_native(app,config,options).map_err(|e|e.to_string())
}
