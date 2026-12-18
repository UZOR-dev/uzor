//! Native short-form scores. The authored note, drum and gesture data live
//! independently of frame rendering and the final trim. Grid indices always
//! follow the sequencer; the sounding attack may lean behind the grid.
use super::{Grid, Parts, dsp::{self, Rng, Pair, SR, hz, samples}};
use serde_json::{Value,json};
use std::f64::consts::TAU;
use uzor_framework::production::Timeline;

mod scores;
mod voices;
mod rhythm;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Kit {
    Leaf, Air, Wood, Brush, Tape, Radio, Heel, Garage, Timber, Pop, Chip,
    Funk, Dance, Night, Engine, Wire, Doom, Trap, Indie, Punk, Break,
    Hard, Dub, Field, Phonk, Baile,
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Sound {
    Soft, Sine, Warm, Pick, Slap, Rubber, Slide, Clip, Crush, Triangle, Pulse, Saw,
    Stack, Fold, Reese, Growl, Bark, ReverseBass, Gliss, Scoop, Dial, Port, Beacon,
    Nylon, Steel, Pluck, Pizz, Bamboo, Chorus, Fall, Tremolo, Fuzz, Chug, Pinch,
    Tine, Felt, Clav, TapeKeys, Bow, Viola, Reed, Pipe, Organ, Halo, Strings,
    Cup, Horn, Brass, Choir, Harp, Glass, Chime, Celesta, Toy, Bell, Marimba,
    MusicBox, Ceramic, Star, Spring, Iron, Clank, Block, Cow, Water, Pop,
    Bend, Croak, Wheel, Skid, Doppler, Motor, Rev, Brake, Hum, Wire, Fan,
    Rustle, Wind, Surf, Scrape, Breath, Paper, Brush, Shake, Swell, Crash,
    Thud, Shutter, Ratchet, Bits, Gate, Whip, Switch, Reverse, Static,
    Gravel, Chain, Crowd, Snap,
    Vox(&'static str), Bright(&'static str), Low(&'static str), Tenor(&'static str),
    Talk(&'static str), Shout(&'static str), Whisper(&'static str), Radio(&'static str),
}

type Note = (u8,u8,u8,Sound);

struct Score {
    id:u32,
    bpm:u32,
    kit:Kit,
    text:&'static str,
    drums:[&'static [u8];3],
    notes:[&'static [Note];4],
}

fn score(id:u32) -> Option<&'static Score> {
    scores::SCORES.iter().find(|s|s.id==id)
}

pub(crate) fn tempo(id:u32) -> (u32,u32) {
    score(id).map_or((0,0),|s|(s.bpm,s.drums[0].len() as u32/16))
}

pub(crate) fn description(id:u32) -> &'static str {
    score(id).map_or("",|s|s.text)
}

impl Score {
    fn beat(&self,step:usize) -> f64 {
        let q = step/4;
        let straight = step as f64/4.;
        match self.id {
            // Three equal accent weights inside one four-quarter video loop.
            14 => match step {5 => 4./3., 11 => 8./3., _=>straight},
            79 if q<3 => q as f64+[0.,1./3.,0.5,2./3.][step%4],
            37|17 => straight+[0.,0.060,0.12,0.060][step%4],
            49 if q>=2 && step%2==1 => straight+0.057,
            16|34|41|43|44|50|95|98 if step%2==1 => straight+0.031,
            91 => straight+[0.,0.071,-0.063,0.039][step%4],
            _=>straight,
        }
    }

    fn pan(&self,k:usize,j:usize,order:usize,patch:Sound) -> f64 {
        match (self.id,k) {
            (18,2) => -0.63,
            (18,3) => 0.63,
            (8,3) => if j<8 {-0.33} else {0.34},
            (23|26|95|102,3) => if j<16 {-0.35} else {0.35},
            (27,3) => if j<8 {-0.47} else {0.47},
            (93|108,4) => if order%2==0 {-0.81} else {0.81},
            (97,3) => if j<8 {-0.35} else {0.35},
            (_,1) => 0.,
            (_,2) => [-0.42,0.32,0.13,-0.26][order%4],
            (_,3) => if matches!(patch,Sound::Talk(_)|Sound::Vox(_)) {0.} else {0.032},
            _ => [-0.31,0.47,-0.18,0.25][order%4],
        }
    }

    // Balance at the source. Keep a quiet pickup, a ringing accent and a
    // deliberate rest independent of the output level or the final limiter.
    fn trim(&self,patch:Sound,step:usize) -> f64 {
        use Sound::*;
        match (self.id,patch) {
            (2|7,Rustle)|(3,Water)|(6|66|72,Breath)|(8,Surf) => 0.53,
            (3,Swell)|(41,Chime)|(70,Reverse|Whisper(_)) => 0.63,
            (3|95,Sine)|(55|66,Organ)|(70,Warm) => 0.66,
            (32,Saw) if step>=16 => 0.58,
            (32,Switch) => 1.24,
            (41,TapeKeys)|(66,Choir) => 1.24,
            (55,Viola)|(69|74,Steel) => 0.76,
            (58,Bow) if step==0 => 0.80,
            (58,Scrape)|(70,Tremolo) => 1.41,
            (71|73|78|79,Pinch)|(79,Brass) => 0.62,
            (71|78|79|80|85,Clip)|(87,Pulse) => 0.62,
            (71|73..=75|78..=80,Chug|Fuzz) => 1.51,
            (69|72,Chorus) => 1.25,
            (97|102,Slide) => 0.71,
            (97|102,Cow) => 1.18,
            _ => 1.,
        }
    }

    fn drum_trim(&self,lane:usize) -> f64 {
        let levels = match self.id {
            32|41 => [0.71,0.64,0.73],
            69..=75|78..=80 => [0.75,0.81,0.76],
            85|95|97|102 => [0.73,0.88,0.97],
            106 => [1.,2.2,0.73],
            _ => return 1.,
        };
        levels[lane]
    }
}

fn identity(sound:Sound) -> (String,Option<&'static str>) {
    use Sound::*;
    let (name,syllable) = match sound {
        Vox(s)=>("vowel",s), Bright(s)=>("bright",s), Low(s)=>("low",s),
        Tenor(s)=>("tenor",s), Talk(s)=>("speech",s), Whisper(s)=>("whisper",s),
        Radio(s)=>("radio",s), Shout(s)=>("group",s),
        _=>return (format!("{sound:?}"),None),
    };
    (name.into(),Some(syllable))
}

fn note_gain(lane:usize,patch:Sound,voices:usize) -> f64 {
    use Sound::*;
    let gain = match lane {
        1 => 0.331,
        2 => 0.181/(voices as f64).sqrt(),
        3 => 0.217,
        _ => 0.166,
    };
    gain*match patch {
        Hum|Fan|Wire => 0.43,
        Static => 0.55,
        Fuzz|Chug|Fold|Stack|Crush|Bark => 0.83,
        Talk(_)|Radio(_)|Whisper(_)|Tenor(_)|Bright(_)|Vox(_)|Low(_)|Shout(_)=>1.15,
        Switch|Snap|Shutter|Thud|Whip => 1.48,
        _=>1.,
    }
}

fn place(out:&mut [Pair],at:usize,y:&[f64],patch:Sound,pan:f64,amp:f64) {
    if matches!(patch,Sound::Doppler|Sound::Rev|Sound::Surf) {
        let inv = 1./y.len().max(1) as f64;
        for (i,(dst,x)) in out.iter_mut().skip(at).zip(y).enumerate() {
            let pos = (pan+1.4*(i as f64*inv-0.5)).clamp(-0.88,0.88);
            dst[0] += amp*x*(1.-pos).sqrt();
            dst[1] += amp*x*(1.+pos).sqrt();
        }
    } else {
        dsp::add(out,at as isize,y,amp,pan);
    }
}

pub(super) fn synth(id:u32,seed:u64,tone:f64,drive:f64,grid:Grid) -> (Parts,Value) {
    let Some(s) = score(id) else {return (Default::default(),json!({"bars":[],"events":[]}))};
    let (bpm,count) = tempo(id);
    let time = Timeline::new(30,bpm,count,&[]).expect("constant miniature clock");
    let len = time.samples() as usize;
    let mut tracks:[Vec<Pair>;5] = std::array::from_fn(|_|vec![[0.;2];len]);
    let beat = 60./bpm as f64;
    let tone = tone.clamp(0.5,1.6);
    let drive = drive.clamp(0.5,1.6);
    let mut bars = Vec::new();
    let mut events = Vec::new();
    let mut kicks = Vec::new();
    let mut lead:Vec<(Note,bool)> = Vec::new();
    let seed = seed^((id as u64)<<32);
    let stream = |k:usize,j:usize,sub:usize| {
        let tag = (k*4096+j*64+sub+1) as u64;
        Rng::new(seed^tag.wrapping_mul(0x9e3779b97f4a7c15))
    };
    for bar in 0..count as usize {
        let mut masks:[String;4] = Default::default();
        for step in 0..16 {
            let j = bar*16+step;
            let written = s.notes[2].iter().find(|n|n.0 as usize==j).copied();
            for (lane,row) in masks.iter_mut().enumerate() {
                let base = if lane<3 {s.drums[lane][j]} else if written.is_none() {b'.'}
                    else if j%4==0 {b'X'} else {b'x'};
                let hit = grid.hit(j,lane,base);
                row.push(hit as char);
                if hit==b'.' {continue;}
                let accent = hit==b'X';
                if lane==3 {
                    let n = written.unwrap_or_else(|| {
                        let (_,pitch,_,patch) = s.notes[2].iter().min_by_key(|n|(n.0 as usize).abs_diff(j))
                            .copied().unwrap_or((0,60,2,Sound::Pluck));
                        (j as u8,pitch,2,patch)
                    });
                    lead.push((n,accent));
                    continue;
                }
                let onset = s.beat(j);
                let at = time.sample(onset) as usize;
                if at>=len {continue;}
                let mut rng = stream(0,j,lane);
                let mut y = if id==106 && lane==1 {
                    dsp::clap(&mut rng,1.,false)
                } else {rhythm::drum(s.kit,lane,accent,tone,&mut rng)};
                if id==85 && lane==0 {
                    // A parallel, overdriven cone keeps the falling kick
                    // audible through small speakers without clipping the sub.
                    let mut edge=y.clone();
                    dsp::high(&mut edge,108.,2);
                    for x in &mut edge {*x=(*x*7.4).tanh();}
                    dsp::band(&mut edge,168.,3690.*tone,2);
                    for (x,e) in y.iter_mut().zip(edge) {*x=0.90* *x+0.69*e;}
                }
                let reverse = id==83 && lane==0 && (j==6 || j==18);
                if reverse {
                    y.truncate(samples(0.25*beat));
                    y.reverse();
                    dsp::fade(&mut y,0.007,0.001);
                }
                let velocity = if accent {1.} else if lane==1 {0.37} else {0.58};
                let amp = velocity*rhythm::level(s.kit,lane)*s.drum_trim(lane)*rng.uniform(0.947,1.01);
                let pan = match lane {0=>0.,1=>-0.078,_=>rng.uniform(0.16,0.52)};
                dsp::add(&mut tracks[0],at as isize,&y,amp,pan);
                if lane==0 {kicks.push((at,velocity));}
                events.push(json!({"bar":bar+1,"step":step,"sample":at,"beat":onset,
                    "type":(["kick","clap","hat"][lane]),"accent":accent,"reverse":reverse}));
            }
        }
        bars.push(json!({"bar":bar+1,"startSample":time.sample(4.*bar as f64),
            "kick":masks[0],"clap":masks[1],"hat":masks[2],"bell":masks[3]}));
    }
    for k in 1..=4 {
        let lane = s.notes[k-1];
        let count = if k==3 {lead.len()} else {lane.len()};
        for order in 0..count {
            let ((step,key,gate,patch),strong) = if k==3 {lead[order]} else {(lane[order],true)};
            let j = step as usize;
            let onset = s.beat(j);
            let at = time.sample(onset) as usize;
            if at>=len {continue;}
            let release = if id==79 && patch==Sound::Chug {
                // Equal palm-mute lengths even on a triplet passing through
                // the sixteenth-note editor.
                onset+0.235
            } else {(step as f64+gate as f64)*0.25};
            let end = (time.sample(release) as usize).min(len);
            let duration = end.saturating_sub(at).max(1);
            let poly = if k==3 {1} else {lane.iter().filter(|n|n.0==step).count()};
            let amp = note_gain(k,patch,poly)*s.trim(patch,j)*if strong {1.} else {0.81};
            let guitar = matches!(id,69..=75|78..=80) && k==2 &&
                matches!(patch,Sound::Chug|Sound::Fuzz|Sound::Tremolo|Sound::Chorus);
            let pan = if guitar {0.} else {s.pan(k,j,order,patch)};
            // The tape and kitchen answers are literal repeats of the first
            // articulation. Ordinary notes have independent excitation noise.
            let repeat = (id==100 || id==96) && k==3;
            let mut rng = if repeat {stream(k,key as usize,0)} else {stream(k,j,order)};
            if guitar {
                let pair = poly==1 && patch==Sound::Chug;
                let mut other = stream(6,j,order);
                let lag = samples(other.uniform(0.004,0.009)).min(duration/5);
                let l=voices::electric(patch,key,duration,tone,j,pair,&mut rng);
                let r=voices::electric(patch,key,duration-lag,tone,j,pair,&mut other);
                dsp::add(&mut tracks[k],at as isize,&l,0.73*amp,-0.79);
                dsp::add(&mut tracks[k],(at+lag) as isize,&r,0.73*amp,0.79);
            } else {
                let y = voices::note(patch,key,duration,tone,j,id,&mut rng);
                place(&mut tracks[k],at,&y,patch,pan,amp);
            }
            let (voice,syllable) = identity(patch);
            let mut event = json!({"bar":1+j/16,"step":j%16,"beat":onset,"sample":at,
                "type":(["","bass","chord","hook","fx"][k]),"midi":key,"voice":voice,
                "durationSamples":duration,"accent":strong,"pan":pan});
            if let Some(text)=syllable {event["syllable"]=json!(text);}
            if guitar {event["takes"]=json!(2);}
            events.push(event);
        }
    }
    events.sort_by_key(|e|e["sample"].as_u64());
    let parts = mix(s,tracks,beat,drive,&kicks,&mut stream(8,0,0));
    (parts,json!({"bars":bars,"events":events,"description":s.text,"kit":format!("{:?}",s.kit)}))
}

fn mix(s:&Score,mut tracks:[Vec<Pair>;5],beat:f64,drive:f64,kicks:&[(usize,f64)],rng:&mut Rng) -> Parts {
    use Kit::*;
    let len=tracks[0].len();
    let (decay,room,echo,duck):(f64,f64,f64,f64) = match s.kit {
        Tape if s.id==41 => (1.42,0.52,0.51,0.13),
        Indie if s.id==70 => (2.64,0.61,0.27,0.08),
        Garage|Indie|Punk|Doom if matches!(s.id,69..=75|78..=80) => (0.53,0.31,0.07,0.11),
        Air => (1.62,0.54,0.15,0.06),
        Leaf|Wood|Heel|Brush|Timber => (0.46,0.29,0.04,0.09),
        Tape|Night|Indie => (0.82,0.37,0.15,0.26),
        Radio|Field|Wire => (0.29,0.18,0.02,0.06),
        Garage|Punk|Doom|Engine => (0.42,0.24,0.09,0.29),
        Hard|Dance|Dub|Phonk => (0.69,0.26,0.13,0.55),
        Trap|Break|Baile => (0.42,0.20,0.08,0.36),
        Chip|Pop|Funk => (0.54,0.26,0.13,0.32),
    };
    let dry = matches!(s.id,10|16|59|79|95|100|105|107);
    if !dry {
        let source:Vec<Pair> = (0..len).map(|i|std::array::from_fn(|c| {
            let front = if s.id==18 {0.} else {0.64*tracks[3][i][c]};
            0.24*tracks[0][i][c]+tracks[2][i][c]+front
        })).collect();
        let reverb = dsp::room(&source,decay,0.013,235.,6850.,rng);
        dsp::mix(&mut tracks[4],0,&reverb,room);
        if s.id!=18 && echo>0. {
            let delay = if s.id==30 {0.5} else {0.75};
            let feedback=if s.id==41 {0.63} else {0.42};
            let taps = dsp::echo(&tracks[3],SR*beat*delay,feedback,4,306.,5840.);
            dsp::mix(&mut tracks[4],0,&taps,echo);
        }
    }
    let mut side = vec![1.0_f64;len];
    for &(at,v) in kicks {
        let a = at.saturating_sub(144);
        for (j,p) in side[a..].iter_mut().take(samples(0.23)).enumerate() {
            let t = (a+j) as f64-at as f64;
            let amount = if t<0. {1.+t/144.} else {(-(t/3420.).powi(2)).exp()};
            *p = p.min(1.-duck*v*amount);
        }
    }
    std::array::from_fn(|k| {
        let channel = &mut tracks[k];
        dsp::fade_pair(channel,0.00055,if matches!(s.kit,Air|Tape|Leaf|Wire) {0.126} else {0.053});
        channel.iter().enumerate().map(|(i,x)| {
            let pull = if k==1 || k==2 {side[i]} else {1.};
            x.map(|p| ((p*drive*1.17).tanh()*pull) as f32)
        }).collect()
    })
}
