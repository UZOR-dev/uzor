//! Breakline. A self-contained contact and replay experiment on Uzor Framework.
#![cfg_attr(all(windows, not(test), feature = "native"), windows_subsystem = "windows")]

use uzor_simulation::contact;
mod dev;
#[path = "../common/simulation_frame.rs"]
mod simulation_frame;
mod evidence;
mod lab;
mod replay;
mod sketch;
mod stage;
// This page only needs the painter and hit map of the shared example surface.
#[allow(dead_code)]
#[path = "../../src/surface.rs"]
mod surface;
mod ui;
#[cfg(test)]
mod tests;

use serde_json::Value;
use uzor::input::KeyCode;
use uzor::render::{InvalidateBits, TickRate};
use uzor_examples::page_app::{PageOverlay, PagePanel, PageSpec};
use uzor_framework::{
    App, AppCommand, CadenceCmd, DockTarget, Intent, IntentCx, KeyState, LayoutCmd,
    OverlayCx, OverlayModel, PanelCx, RuntimeConfig, SizePx, UnhandledInput, WindowId,
    WindowIntent, WindowSpec,
};
use ui::{Desk, Target};

fn config() -> RuntimeConfig {
    RuntimeConfig {
        windows: vec![WindowSpec::new("main", "Разлом  /  Uzor Simulation Engine",
            SizePx::new(ui::W as u32, ui::H as u32))],
        tick: TickRate::Dirty, dark: true, ..RuntimeConfig::default()
    }
}

impl App for Desk {
    type Spec = PageSpec;
    fn overlay_model(&self, _: WindowId, id: PageOverlay) -> OverlayModel { match id {} }
    fn overlay_body(&mut self, cx: &mut OverlayCx<'_, PageSpec>) { match cx.id {} }
    fn panel(&mut self, cx: &mut PanelCx<'_, PageSpec>) { Desk::panel(self, cx); }

    fn intent(&mut self, intent: Intent<PageSpec>, cx: &mut IntentCx<'_, PageSpec>) {
        match intent {
            Intent::Window(WindowIntent::Opened { win, .. }) => {
                cx.command(AppCommand::Layout(LayoutCmd::SetChrome { win, visible: false, height: 0. }));
                cx.command(AppCommand::Layout(LayoutCmd::OpenPanel { win, panel: PagePanel, at: DockTarget::Root }));
            }
            Intent::Unhandled(UnhandledInput::Key { win, key }) if !self.dragging() => {
                if key.state == KeyState::Up { return; }
                let op = match key.code {
                    KeyCode::ArrowLeft => Target::Step(-1),
                    KeyCode::ArrowRight => Target::Step(1),
                    _ if key.state == KeyState::Repeat => return,
                    KeyCode::Space => Target::Play,
                    KeyCode::ArrowUp => Target::Steer(-1),
                    KeyCode::ArrowDown => Target::Steer(1),
                    KeyCode::X => Target::Steer(0),
                    KeyCode::R => Target::Replay,
                    KeyCode::Enter => Target::Apply,
                    KeyCode::Escape => Target::Discard,
                    KeyCode::Z if key.mods.ctrl || key.mods.meta => Target::Undo,
                    _ => return,
                };
                self.activate(op);
                cx.command(AppCommand::Cadence(CadenceCmd::Invalidate { win, region: None, bits: InvalidateBits::ALL }));
            }
            _ => {}
        }
    }

    fn automation_state(&self) -> Option<String> { Some(self.lab.state().to_string()) }
    fn dev_methods(&self) -> Vec<(String, bool)> {
        vec![("sim-state".into(), true), ("sim-pose".into(), true),
             ("sim-trace".into(), true), ("app-command".into(), false)]
    }
    fn dev_rpc(&self, method: &str, params: &Value) -> Option<Result<Value, String>> {
        self.lab.inspect(method, params).map(|r| r.map_err(String::from))
    }
    fn automation_command(&mut self, cmd: &Value) -> Option<Result<Value, String>> {
        if self.dragging() { return Some(Err("gesture in progress".into())); }
        Some(self.lab.command(cmd).map_err(String::from))
    }
}

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let [flag, path] = args.as_slice() {
        if flag == "--frames" || flag == "--reel" {
            return evidence::export(std::path::Path::new(path), flag == "--reel");
        }
    }
    if args.iter().any(|a| a != "--dev" && a != "--headless") {
        return Err("uzor-simulation [--dev | --headless | --frames NEW_DIR | --reel NEW_DIR]".into());
    }
    #[cfg(feature = "native")]
    {
        use uzor_framework::host::native::{DevControlConfig, NativeOptions, run_native};
        let opts = NativeOptions {
            dev_control: DevControlConfig::from_args_env("uzor-simulation", "Breakline", "UZOR_SIMULATION_DEV"),
            ..NativeOptions::default()
        };
        run_native(Desk::default(), config(), opts).map_err(|e| e.to_string())
    }
    #[cfg(not(feature = "native"))]
    Err("Enable native for the interactive host, or pass --frames NEW_DIR".into())
}
