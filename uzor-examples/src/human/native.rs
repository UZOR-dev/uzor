//! Native desktop and mobile simulator with independent application surfaces.
mod offscreen;
#[path="../bin/simulator/launch.rs"]
mod launch;
use uzor_examples::human::Human;

fn main()->Result<(),String>{
    let help="uzor-human [--boring | --workspace] [--project PROJECT.json | --example] [--play] [--frames NEW_DIR] [--dev | --headless]";
    let mut template=include_str!("../boring/boring.html")
        .replace("Uzor Boring · Разработка и тестирование интерфейсов","Uzor HUS · Human User Simulator")
        .replace("/* HOST_BRIDGE */",include_str!("../human/bridge.js"))
        .replace("/* PEER_BRIDGE */",include_str!("peer.js"))
        .replace("wasm_bindgen.open_boring(project,example,play);","wasm_bindgen.open_human(project,example,play,route(args,importing),humanMark('HAT_BYTES'),humanMark('PALM_BYTES'));");
    // The pinned HQ preview is a module. Expose its own selection function only
    // inside the dedicated sibling used by this package, leaving the original intact.
    let mut args=std::env::args_os().skip_while(|a|a!="--pack");
    if let Some(output)=args.nth(3){
        use base64::Engine;
        let output=std::path::Path::new(&output).parent().ok_or("missing output directory")?;
        let root=std::env::current_exe().map_err(|e|e.to_string())?;
        let assets=root.parent().ok_or("missing workspace marks")?;
        for (marker,file) in [("HAT_BYTES","magic_hat.svg"),("PALM_BYTES","palm64.rgba")]{
            let data=std::fs::read(assets.join(file)).map_err(|e|e.to_string())?;
            template=template.replace(marker,&base64::engine::general_purpose::STANDARD.encode(data));
        }
        let source=std::fs::read_to_string(output.join("hq-workspaces.html")).map_err(|e|e.to_string())?;
        let hook="export function place_surface(action, key, ratio) {";
        if source.matches(hook).count()!=1{return Err("Unsupported HQ preview".into());}
        let page=source.replacen(hook,&format!("{}\n{}\n{hook}",include_str!("peer.js"),include_str!("web_workspace.js")),1);
        // HQ decides the layout from its virtual client area. A startup media query
        // cannot track a later change of device inside the same HUS session.
        let mount="if (!app.main) mount(app);";
        if page.matches(mount).count()!=1{return Err("Unsupported HQ mount".into());}
        let page=page.replacen(mount,include_str!("market.js"),1);
        std::fs::write(output.join("human-hq.html"),page).map_err(|e|e.to_string())?;
    }
    let Some(options)=launch::Options::parse(true,&template,help)? else{return Ok(());};
    hq_app::with_native_animations(||{
    let mut page=Human::open(options.source.as_deref())?;
    page.install_workspace(Box::new(offscreen::Local::new()?));
    if options.editor||options.example||options.play{page.open_boring();}
    if options.example{page.example();}
    if options.play{page.play();}
    if options.workspace{page.open_workspace();}
    if let Some(dir)=options.frames{return page.frames(std::path::Path::new(&dir));}
    launch::run(page,"uzor-human","Uzor HUS · Human User Simulator","UZOR_HUMAN_DEV")
    })
}
