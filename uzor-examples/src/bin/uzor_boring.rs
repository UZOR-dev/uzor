//! Native Uzor application constructor. No simulator host is linked by this feature.
#[path="simulator/launch.rs"]
mod launch;
use uzor_examples::boring::Boring;

fn main()->Result<(),String>{
    #[cfg(feature="boring-inspection")]
    match uzor_examples::boring::inspection::launch(){
        Ok(Some(page))=>return launch::run(page,"uzor-boring","Uzor Boring","UZOR_BORING_DEV"),
        Ok(None)=>{},
        Err(e)=>{eprintln!("{e}");std::process::exit(2)}
    }
    let help="uzor-boring [--project PROJECT.json | --example] [--play] [--frames NEW_DIR] [--dev | --headless]";
    let Some(options)=launch::Options::parse(None,include_str!("../boring/boring.html"),help)? else{return Ok(());};
    let mut page=Boring::open(options.source.as_deref())?;
    if options.source.is_none()&&!options.example&&!options.play{page.browse("")?;}
    if options.example{page.example();}
    if options.play{page.play();}
    if let Some(dir)=options.frames{return page.frames(std::path::Path::new(&dir));}
    launch::run(page,"uzor-boring","Uzor Boring","UZOR_BORING_DEV")
}
