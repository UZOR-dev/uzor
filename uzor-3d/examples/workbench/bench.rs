//! The browser host and the Framework automation host share this controller.
//! Only the handle applies drive force. Presentation tracks suspend the clock.
use serde::Deserialize;
use serde_json::{json,Value};
use uzor::input::MouseButton;
use uzor_3d::controls::{Axes, Empty};
use uzor_3d::motion::Pose;
use uzor_3d::rolling::{Drive,spatial::{Carrier,Surface,ToothBand,Vehicle,Wrench}};
use uzor_3d::{Assembly, CheckMode, Design};
use uzor_framework::WindowId;
use uzor_framework::handle::{App, IntentCx, OverlayCx, PanelCx};
use uzor_framework::types::bus::PointerInput;
use uzor_framework::types::intent::{Intent, UnhandledInput, WindowIntent};
use uzor_framework::types::overlay_model::OverlayModel;

#[derive(Deserialize,serde::Serialize)]
pub struct Setup {
    pub design: Design,
    pub drive: Drive,
    pub frame: Carrier,
    pub bands: Vec<ToothBand>,
    pub surface: Surface,
}

#[derive(Deserialize)]
#[serde(tag="op",rename_all="snake_case",deny_unknown_fields)]
enum Action {
    Down { x:f64,y:f64,orbit:bool },
    Move { x:f64,y:f64 },
    Up,
    Tick { seconds:f64 },
    Zoom { factor:f64 },
    View { yaw:f64,pitch:f64,zoom:f64 },
    Shell { show:bool },
    Contacts { show:bool },
    Press { newtons:f64 },
    Brake { paused:bool },
    Auto { direction:i8 },
    Material { surface:Surface },
    Track { assembly:bool, fraction:f64, play:i8 },
    Reset,
}

struct Drag {
    pointer:[f64;2],
    orbit:bool,
    target_mm:f64,
}

pub struct Bench {
    pub vehicle:Vehicle,
    pub rest:Pose,
    pub shell:bool,
    pub contacts:bool,
    press:f64,
    pub yaw:f64,
    pub pitch:f64,
    pub zoom:f64,
    pub fraction:f64,
    pub assembly:bool,
    play:i8,
    auto:i8,
    paused:bool,
    distance:f64,
    elapsed:f64,
    force:f64,
    drag:Option<Drag>,
    material:Surface,
    window:Option<WindowId>,
}

impl Bench {
    pub fn new(setup:Setup) -> Result<Self,String> {
        let model = Assembly::new(setup.design,CheckMode::NominalGeometryAndIdealKinematics)
            .map_err(|e| format!("{e:?}"))?;
        let vehicle = Vehicle::new(&model,setup.drive,setup.frame,setup.bands).map_err(|e| format!("{e:?}"))?;
        setup.surface.validate().map_err(|e|format!("{e:?}"))?;
        Ok(Self {
            rest:vehicle.sample().pose.clone(),vehicle,shell:true,yaw:0.31,pitch:0.20,zoom:1.0,
            fraction:0.0,assembly:false,play:0,auto:0,paused:false,distance:0.0,elapsed:0.0,force:0.0,
            drag:None,material:setup.surface,window:None,contacts:false,press:0.0,
        })
    }

    pub fn state(&self) -> Value {
        let s = self.vehicle.sample();
        json!({
            "sample":s, "material":self.material, "carrier":self.vehicle.frame(),
            "direction":self.auto,"shell":self.shell,"paused":self.paused,
            "contacts":self.contacts,"press_n":self.press,
            "yaw":self.yaw,"pitch":self.pitch,"zoom":self.zoom,"dragging":self.drag.is_some(),
            "fraction":self.fraction,"assembly":self.assembly,"play":self.play,
            "force_n":self.force,"travel_mm":self.distance,"dt_s":self.vehicle.dt(),
            "rocker_deg":(s.pose.links.rocker_rad-self.rest.links.rocker_rad).to_degrees(),
            "loss_j":s.rolling_j+s.slip_j+s.tyre_damping_j+s.bearing_j+s.brake_j+
                s.gears.iter().map(|g|g.friction_j).sum::<f64>(),
            "wear_mm3":s.gears.iter().map(|g|g.wear_mm3).sum::<f64>(),
        })
    }

    fn apart(&self) -> bool { self.fraction>0.0 || self.play!=0 }

    pub fn tick(&mut self, seconds:f64) -> Result<(),String> {
        if !(0.0..=1.0).contains(&seconds) { return Err("Invalid clock interval".into()); }
        if self.apart() {
            let duration = if self.assembly { 10.08 } else { 2.92 };
            self.fraction = (self.fraction+f64::from(self.play)*seconds/duration).clamp(0.0,1.0);
            if self.fraction==0.0 || self.fraction==1.0 { self.play=0; }
            self.force = 0.0;
            return Ok(());
        }
        if self.paused { return Ok(()); }
        let dt = self.vehicle.dt();
        self.elapsed += seconds;
        // Hold the commanded effort for at most 5 ms, even on a slow frame.
        while self.elapsed+1e-12>=dt {
            let steps = ((self.elapsed+1e-12)/dt).floor().min((0.005/dt).floor().max(1.0)) as u32;
            let s = self.vehicle.sample();
            let x = s.position_mm[0];
            let demand = if let Some(d) = self.drag.as_ref().filter(|d| !d.orbit) {
                Some(((d.target_mm-x)*0.012).clamp(-0.175,0.175))
            } else if self.auto!=0 {
                Some(f64::from(self.auto)*0.135)
            } else { None };
            self.force = demand.map_or(0.0,|speed|
                (22.0*(speed-s.velocity_m_s[0])).clamp(-0.75,0.75));
            // Downward fingertip load, 32 mm forward and 13 mm towards
            // the exposed gears. Keep the horizontal handle at the COM.
            let local=glam::DQuat::from_array(s.orientation_xyzw).conjugate()
                *glam::DVec3::NEG_Y*self.press;
            let torque=glam::DVec3::new(0.032,0.0,0.013).cross(local);
            let handle = Wrench { force_n:[self.force,-self.press,0.0],
                at_mm:self.vehicle.frame().centre_mm,torque_nm:torque.to_array() };
            match self.vehicle.advance(steps,handle,self.material) {
                Ok(now) => self.distance += (now.position_mm[0]-x).abs(),
                Err(e) => {
                    self.paused=true;
                    self.elapsed=0.0;
                    self.drag=None;
                    self.auto=0;
                    return Err(format!("{e:?}"));
                }
            }
            self.elapsed -= f64::from(steps)*dt;
        }
        Ok(())
    }

    pub fn command(&mut self, v:Value) -> Result<(),String> {
        let action:Action = serde_json::from_value(v).map_err(|e|e.to_string())?;
        self.act(action)
    }

    fn act(&mut self, action:Action) -> Result<(),String> {
        match action {
            Action::Down{x,y,orbit} => {
                let orbit = orbit || self.apart();
                if !orbit { self.paused=false; self.auto=0; }
                self.drag=Some(Drag{pointer:[x,y],orbit,target_mm:self.vehicle.sample().position_mm[0]});
            }
            Action::Move{x,y} => if let Some(d) = &mut self.drag {
                let dx=x-d.pointer[0];
                if d.orbit {
                    self.yaw -= dx*0.008;
                    self.pitch = (self.pitch+(y-d.pointer[1])*0.008).clamp(0.01,1.49);
                } else {
                    let sign = if self.yaw.cos()<0.0 { -1.0 } else { 1.0 };
                    d.target_mm += sign*0.55*dx/self.zoom;
                }
                d.pointer=[x,y];
            },
            Action::Up => self.drag=None,
            Action::Tick{seconds} => self.tick(seconds)?,
            Action::Zoom{factor} => self.zoom=(self.zoom*factor).clamp(0.45,3.8),
            Action::View{yaw,pitch,zoom} => {
                self.yaw=yaw;
                self.pitch=pitch.clamp(0.01,1.49);
                self.zoom=zoom.clamp(0.45,3.8);
            }
            Action::Shell{show} => self.shell=show,
            Action::Contacts{show} => self.contacts=show,
            Action::Press{newtons} => {
                if !(0.0..=1.5).contains(&newtons) { return Err("Invalid load".into()); }
                self.press=newtons;
            }
            Action::Brake{paused} => { self.paused=paused; self.drag=None; }
            Action::Auto{direction} => {
                if self.apart() || direction.abs_diff(0)>1 { return Err("Drive unavailable".into()); }
                self.auto=direction;
                self.drag=None;
                self.paused=false;
            }
            Action::Material{surface} => {
                surface.validate().map_err(|e| format!("{e:?}"))?;
                self.material=surface;
            }
            Action::Track{assembly,fraction,play} => {
                if !(0.0..=1.0).contains(&fraction) || play.abs_diff(0)>1 {
                    return Err("Invalid track position".into());
                }
                self.assembly=assembly;
                self.fraction=fraction;
                self.play=play;
                self.auto=0;
                self.drag=None;
                self.force=0.0;
            }
            Action::Reset => {
                self.vehicle.reset().map_err(|e| format!("{e:?}"))?;
                self.paused=false;
                self.drag=None;
                self.auto=0;
                self.fraction=0.0;
                self.play=0;
                self.elapsed=0.0;
                self.force=0.0;
                self.distance=0.0;
            }
        }
        Ok(())
    }
}

impl App for Bench {
    type Spec = Axes;

    fn overlay_model(&self,_:WindowId,id:Empty)->OverlayModel { match id {} }
    fn overlay_body(&mut self,_:&mut OverlayCx<'_,Axes>) {}
    fn panel(&mut self,_:&mut PanelCx<'_,Axes>) {}

    fn intent(&mut self,intent:Intent<Axes>,cx:&mut IntentCx<'_,Axes>) {
        match intent {
            Intent::Window(WindowIntent::Opened{win,..}) if self.window.is_none() => {
                self.window=Some(win);
                uzor_framework::host::mount_canvas(cx,win,Axes);
            }
            Intent::Window(WindowIntent::FocusChanged{win,focused:false}) if Some(win)==self.window =>
                self.drag=None,
            Intent::Unhandled(UnhandledInput::Pointer{win,pointer}) if Some(win)==self.window => {
                let action=match pointer {
                    PointerInput::Down{pos,button,..} =>
                        Action::Down{x:pos.x,y:pos.y,orbit:button!=MouseButton::Left},
                    PointerInput::Moved{pos,..} => Action::Move{x:pos.x,y:pos.y},
                    PointerInput::Up{..}|PointerInput::Cancelled|PointerInput::Left => Action::Up,
                    _ => return,
                };
                let _ = self.act(action);
            }
            _ => {}
        }
    }

    fn automation_state(&self)->Option<String> { Some(self.state().to_string()) }
    fn dev_methods(&self)->Vec<(String,bool)> { vec![("app-command".into(),false)] }
    fn automation_command(&mut self,cmd:&Value)->Option<Result<Value,String>> {
        Some(self.command(cmd.clone()).map(|_| self.state()))
    }
}
