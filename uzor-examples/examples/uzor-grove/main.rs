//! Grove, an original level editor, playable client and offline asset compiler.
#![cfg_attr(all(windows, not(test), feature="native"), windows_subsystem="windows")]
mod assets;
#[allow(dead_code)]
#[path = "../common/ground.rs"]
mod ground;
mod stage;
#[allow(dead_code)]
#[path = "../../src/surface.rs"]
mod surface;
#[path = "../common/simulation_frame.rs"]
mod simulation_frame;
mod tools;
mod ui;
mod world;
#[cfg(test)]
mod tests;

use std::path::{Path,PathBuf};
use serde_json::{json,Value};
use uzor::render::{InvalidateBits,TickRate};
use uzor_examples::page_app::{PageAction, PagePanel, PageOverlay};
use uzor_framework::{
    App, AppCommand, CadenceCmd, DockTarget, Intent, IntentCx, LayoutCmd, OverlayCx,
    OverlayModel, PanelCx, RuntimeConfig, SizePx, UnhandledInput, WindowId, WindowIntent, WindowSpec,
};
use uzor_simulation::game::Span;
use ui::Desk;

#[derive(Clone, Copy, Debug, Default)]
pub struct PageSpec;

impl uzor_framework::Spec for PageSpec {
    type Panel = PagePanel;
    type Overlay = PageOverlay;
    type Action = PageAction;

    fn continuous_key(code: uzor::input::KeyCode) -> bool {
        use uzor::input::KeyCode::*;
        matches!(code, A|D|W|S|ArrowLeft|ArrowRight|ArrowUp|ArrowDown|Space)
    }

    fn decode_panel(_: uzor_framework::PanelHome, _: &str) -> Option<PagePanel> {
        Some(PagePanel)
    }
}

fn config() -> RuntimeConfig {
    RuntimeConfig {
        windows:vec![WindowSpec::new("main","Поляна  /  Uzor Simulation Engine",SizePx::new(1360,765))],
        dark:true, tick:TickRate::Dirty, ..RuntimeConfig::default()
    }
}

impl App for Desk {
    type Spec = PageSpec;
    fn overlay_model(&self,_:WindowId,id:PageOverlay) -> OverlayModel { match id {} }
    fn overlay_body(&mut self,cx:&mut OverlayCx<'_,PageSpec>) { match cx.id {} }
    fn panel(&mut self,cx:&mut PanelCx<'_,PageSpec>) { Desk::panel(self,cx); }
    fn intent(&mut self, intent:Intent<PageSpec>, cx:&mut IntentCx<'_,PageSpec>) {
        match intent {
            Intent::Window(WindowIntent::Opened { win,.. }) => {
                cx.command(AppCommand::Layout(LayoutCmd::SetChrome { win,visible:false,height:0. }));
                cx.command(AppCommand::Layout(LayoutCmd::OpenPanel {win,panel:PagePanel,at:DockTarget::Root}));
            }
            Intent::Window(WindowIntent::FocusChanged {focused:false,..}) => self.lose_focus(),
            Intent::Unhandled(UnhandledInput::Key {win,key}) => {
                self.key(key.code,key.state,key.mods.ctrl || key.mods.meta);
                cx.command(AppCommand::Cadence(CadenceCmd::Invalidate {win,region:None,bits:InvalidateBits::ALL}));
            }
            _ => {}
        }
    }

    fn automation_state(&self) -> Option<String> { Some(self.w.state().to_string()) }
    fn dev_methods(&self) -> Vec<(String,bool)> {
        tools::QUERIES.iter().map(|s|(s.to_string(),true))
            .chain([("app-command".into(),false)]).collect()
    }
    fn dev_rpc(&self, name:&str, params:&Value) -> Option<Result<Value,String>> {
        tools::QUERIES.contains(&name).then(|| tools::query(&self.w,name,params))
    }
    fn automation_command(&mut self, cmd:&Value) -> Option<Result<Value,String>> {
        if self.dragging() { return Some(Err("gesture in progress".into())); }
        Some(tools::command(&mut self.w,cmd))
    }
}

fn frame(d: &Desk, file: &Path) -> Result<(),String> {
    let mut surface = simulation_frame::Frame::new(ui::W as u32,ui::H as u32);
    surface.paint(|c| { d.draw(c,uzor::Rect::new(0.,0.,ui::W,ui::H)); })?;
    let bytes = surface.png()?;
    std::fs::write(file,bytes).map_err(|e|e.to_string())
}

fn main() -> Result<(),String> {
    let mut args = std::env::args_os().skip(1);
    let mut level = None;
    let mut save = option_env!("UZOR_SIMULATION_HOME").map(PathBuf::from);
    let mut bake = None;
    let mut run = None;
    let mut check = false;
    let mut play = false;
    while let Some(flag) = args.next() {
        let path = |args: &mut std::iter::Skip<std::env::ArgsOs>| args.next().map(PathBuf::from).ok_or("missing path");
        match flag.to_str() {
            Some("--dev" | "--headless") => {}
            Some("--level") => level = Some(path(&mut args)?),
            Some("--saves") => save = Some(path(&mut args)?),
            Some("--bake") => bake = Some(path(&mut args)?),
            Some("--run") => run = Some(path(&mut args)?),
            Some("--check") => check = true,
            Some("--play") => play = true,
            _ => return Err("uzor-grove [--level FILE] [--play] [--check] [--run INPUTS] [--bake NEW_DIR] [--saves DIR] [--dev | --headless]".into()),
        }
    }
    let mut desk = Desk::new(tools::load(level.as_deref())?,save);
    if play { desk.game_view = Some(ground::View::Perspective); }
    if let Some(file) = &run {
        let input: Vec<Span> = tools::read(file)?;
        tools::command(&mut desk.w,&json!({"revision":0,"id":"drive","value":input}))?;
    }
    if let Some(dir) = &bake {
        tools::bake(&desk.w,dir)?;
        frame(&desk,&dir.join(if play { "play.png" } else { "editor.png" }))?;
    }
    if check || bake.is_some() || run.is_some() {
        println!("{}",desk.w.state());
        return Ok(());
    }
    #[cfg(feature="native")]
    {
        use uzor_framework::host::native::{DevControlConfig,NativeOptions,run_native};
        if play { desk.w.play(); }
        let opts = NativeOptions {
            dev_control:DevControlConfig::from_args_env("uzor-grove","Grove","UZOR_GROVE_DEV"),
            ..NativeOptions::default()
        };
        run_native(desk,config(),opts).map_err(|e|e.to_string())
    }
    #[cfg(not(feature="native"))]
    Err("Enable native for the interactive host".into())
}
