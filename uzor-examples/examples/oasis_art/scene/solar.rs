//! Local civil clock. Day length follows the original illustrated latitude.
//! The caller can supply local time explicitly on any target.
use std::f64::consts::{PI, TAU};
use super::interpolate;

#[derive(Clone,Copy,Debug)]
pub struct Civil {
    pub hour:f64,
    pub ordinal:u16,
    pub dst:bool,
}
impl Civil {
    pub fn new(hour:f64,ordinal:u16,dst:bool)->Self {
        assert!(hour.is_finite() && (1..=366).contains(&ordinal));
        Self{hour:hour.rem_euclid(24.),ordinal,dst}
    }

    /// Take a single OS sample for hour, calendar day and daylight saving.
    #[cfg(windows)]
    pub fn local()->Self{
        #[repr(C)]
        #[derive(Default)]
        struct LocalTime {
            sec:i32,min:i32,hour:i32,day:i32,month:i32,year:i32,weekday:i32,ordinal:i32,dst:i32,
        }
        unsafe extern "C" {
            fn _localtime64_s(output:*mut LocalTime,stamp:*const i64)->i32;
        }
        let secs=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        let mut local=LocalTime::default();
        // The CRT writes exactly the nine integer fields of the Windows tm layout.
        assert_eq!(unsafe{_localtime64_s(&mut local,&secs)},0);
        Self::new(local.hour as f64+local.min as f64/60.+local.sec as f64/3600.,
            local.ordinal as u16+1,local.dst>0)
    }
}

#[derive(Clone,Copy,Debug)]
pub struct Orbit {
    pub civil:Civil,
    pub sunrise:f64,
    pub sunset:f64,
    pub altitude:f64,
    pub phase:f64,
    pub night:f64,
    pub moon:bool,
    pub strength:f64,
    pub elevation:f64,
    pub dusk:f64,
}
impl Orbit {
    pub fn sample(civil:Civil)->Self {
        let lat=55_f64.to_radians();
        let decl=23.44_f64.to_radians()*(TAU*(civil.ordinal as f64-81.)/365.).sin();
        let half=(-lat.tan()*decl.tan()).clamp(-1.,1.).acos()*12./PI;
        let noon=if civil.dst {13.}else{12.};
        let (sunrise,sunset)=(noon-half,noon+half);
        let hour_angle=PI*(civil.hour-noon)/12.;
        let elevation=lat.sin()*decl.sin()+lat.cos()*decl.cos()*hour_angle.cos();
        let altitude=elevation.clamp(-1.,1.).asin().to_degrees();
        let moon=civil.hour<sunrise || civil.hour>=sunset;
        let phase=if moon{(civil.hour-sunset).rem_euclid(24.)/(24.-2.*half)}
            else{(civil.hour-sunrise)/(2.*half)};
        let night=(-altitude/14.).clamp(0.,1.);
        let dusk=(-((altitude-1.)/8.).powi(2)).exp();
        let strength=interpolate(phase.min(1.-phase)*12.);
        Self{civil,sunrise,sunset,altitude,phase,night,moon,strength,
            elevation:(phase*PI).sin(),dusk}
    }
    // A continuous left-to-right passage with a low arc. The disc starts
    // and ends fully outside the viewport. The moon takes the opposite shift.
    pub fn location(self,w:f64,h:f64,print:bool)->(f64,f64,f64){
        if print {
            let r=(w*0.13).min(h*0.16)*if self.moon{0.38}else{1.};
            return ((w+2.*r)*self.phase-r,super::Poster::fit(w,h).at(0.,240.)[1],r);
        }
        let size=(w/1140.).min(h/1000.);
        let radius=if self.moon{70.}else{124.};
        let radius=radius*size;
        let x=(w+radius*2.)*self.phase-radius;
        let p=interpolate((1.48-w/h)/0.82);
        let height=0.367-0.058*p;
        let zenith=0.148-0.045*p;
        let y=h*(height-(height-zenith)*self.elevation);
        (x,y,radius)
    }
}
