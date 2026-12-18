//! Percussion families. Position and velocity belong to the written grid.
//! Excitation, skin tension and damping are independent of grid activation.
use super::{Kit, Kit::*, Rng, SR, TAU, dsp, samples};

pub(super) fn level(k:Kit,lane:usize) -> f64 {
    let levels = match k {
        Air => [0.084,0.038,0.021],
        Radio|Wire|Field => [0.132,0.069,0.044],
        Leaf|Heel => [0.179,0.093,0.055],
        Wood|Timber => [0.262,0.174,0.104],
        Brush => [0.349,0.223,0.142],
        Funk|Tape|Night => [0.469,0.311,0.192],
        Pop|Dance|Chip => [0.527,0.376,0.212],
        Engine|Indie => [0.533,0.324,0.206],
        Garage|Punk|Doom => [0.577,0.448,0.264],
        Break|Trap|Phonk => [0.631,0.398,0.246],
        Hard|Dub => [0.679,0.411,0.246],
        Baile => [0.613,0.443,0.264],
    };
    levels[lane]
}

pub(super) fn drum(kit:Kit,lane:usize,accent:bool,tone:f64,rng:&mut Rng) -> Vec<f64> {
    let dry = matches!(kit,Leaf|Air|Wood|Timber|Heel|Radio|Wire|Field);
    let room = matches!(kit,Indie|Garage|Punk|Doom|Brush|Funk);
    let club = matches!(kit,Dance|Hard|Break|Trap|Phonk|Dub);
    let raw = matches!(kit,Engine|Doom|Phonk|Hard);
    let (base,tau) = match kit {
        Air => (90.,0.122), Leaf => (126.,0.038), Wood => (164.,0.051),
        Timber => (96.,0.071), Radio => (135.,0.034), Wire => (189.,0.024),
        Field => (81.,0.053), Heel => (127.,0.030), Brush => (74.,0.069),
        Tape => (62.,0.092), Garage => (66.,0.082), Funk => (71.,0.068),
        Night => (52.,0.097), Indie => (68.,0.085), Pop => (59.,0.082),
        Dance => (53.,0.114), Chip => (79.,0.044), Baile => (84.,0.061),
        Engine => (72.,0.061), Doom => (54.,0.102), Punk => (72.,0.066),
        Break => (61.,0.075), Trap => (48.,0.137), Hard => (52.,0.115),
        Dub => (51.,0.121), Phonk => (54.,0.113),
    };
    let loose = if club {1.} else {rng.uniform(0.962,1.036)};
    let mut y = match lane {
        0 => {
            let mut y = vec![0.;samples(4.4*tau)];
            let f = base*loose;
            let pitch = if dry {0.26} else if raw {2.31} else if room {0.98} else {1.64};
            for (i,x) in y.iter_mut().enumerate() {
                let t = i as f64/SR;
                let p = TAU*(f*t+pitch*(1.-(-t*71.).exp())+0.29*(1.-(-t*612.).exp()));
                let shell = if dry {0.32*(2.44*p).sin()} else {0.16*(1.93*p).sin()};
                let click = rng.noise()*if dry {0.14} else {0.28};
                let impulse = (p.sin()+shell*(-t*27.).exp())*(-t/tau).exp()+click*(-t*385.).exp();
                *x = if kit==Hard {(impulse*3.87).tanh()*(1.-t/(4.4*tau))}
                    else if raw {(impulse*2.35).tanh()} else {(impulse*1.54).tanh()};
            }
            dsp::low(&mut y,if dry {1580.*tone} else {5390.*tone},2);
            y
        }
        1 if matches!(kit,Pop|Dance|Trap) && accent => dsp::clap(rng,1.,false),
        1 => {
            let decay = if dry {0.031} else if kit==Punk {0.033} else if accent {0.075} else {0.039};
            let mut y:Vec<_> = (0..samples(decay*4.4)).map(|_|rng.noise()).collect();
            dsp::band(&mut y,if dry {430.} else {1320.},(10600.*tone).min(16200.),2);
            let f = loose*if dry {584.} else if kit==Baile {282.} else if club {216.} else {183.};
            for (i,x) in y.iter_mut().enumerate() {
                let t = i as f64/SR;
                let p = TAU*(f*t+0.51*(1.-(-t*157.).exp()));
                let stick = (p.sin()+0.41*(1.61*p).sin()+0.25*(2.13*p).sin())*(-t*31.).exp();
                let brush = if kit==Brush {(t*41.).min(1.)} else {1.};
                *x = if kit==Baile {0.82*stick+*x*0.69*(-t*87.).exp()}
                    else if dry {0.62*stick+*x*0.39*(-t*94.).exp()}
                    else {0.45*brush*stick+*x*0.78*(-t/decay).exp()*brush};
                if matches!(kit,Break|Garage|Doom) { *x=(*x*1.73).tanh(); }
            }
            y
        }
        _ => {
            let d = if dry {0.015} else if room {0.061} else if accent {0.034} else {0.016};
            let mut y:Vec<_> = (0..samples(4.7*d)).map(|_|rng.noise()).collect();
            dsp::band(&mut y,if dry {3010.} else {5750.},(13150.*tone).clamp(7550.,17400.),2);
            for (i,x) in y.iter_mut().enumerate() {
                let t = i as f64/SR;
                let edge = if dry || kit==Brush {0.} else {
                    0.079*(TAU*t*7406.*loose).sin()+0.051*(TAU*t*5167.*loose).sin()
                };
                *x = (0.74* *x+edge)*(-t/d).exp();
            }
            y
        }
    };
    if kit==Chip {
        for p in y.chunks_mut(5) {
            let value = (p[0]*15.).round()/15.;
            p.fill(value);
        }
    }
    if kit==Tape {dsp::low(&mut y,5510.*tone,3);}
    dsp::fade(&mut y,if kit==Brush {0.0043} else {0.00042},0.009);
    y
}
