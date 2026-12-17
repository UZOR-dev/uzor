//! Offline stereo synthesis, channel envelopes and a small Windows audition sink.
//! The editor owns the buffers, so moving a fader never needs a device callback.
use super::model::{lines, value, Shot, CHANNELS};
use serde_json::Value;
use uzor_framework::production::{Timeline, RATE};
use std::{f32::consts::TAU, path::Path};

pub struct Mix {
    parts:[Vec<[f32;2]>;5],
    pcm:Vec<[i16;2]>,
    pub peaks:Vec<f32>,
    pub levels:Vec<[f32;5]>,
    pub listening:bool,
    buffer:Vec<u8>,
}

fn read_part(path:&Path,n:usize)->Result<Vec<[f32;2]>,String>{
    let bytes=std::fs::read(path).map_err(|e|e.to_string())?;
    if bytes.len()!=44+n*8 || &bytes[0..4]!=b"RIFF" || &bytes[8..16]!=b"WAVEfmt "
        || bytes[20..24]!=[3,0,2,0] || bytes[24..28]!=RATE.to_le_bytes()
        || bytes[34]!=32 || &bytes[36..40]!=b"data" {return Err("expected matching stereo float stem".into());}
    let mut out=Vec::with_capacity(n);
    for b in bytes[44..].chunks_exact(8){
        let s=[f32::from_le_bytes(b[0..4].try_into().unwrap()),f32::from_le_bytes(b[4..8].try_into().unwrap())];
        if s.iter().any(|v|!v.is_finite()||v.abs()>32.){return Err("invalid stem".into());}
        out.push(s);
    }
    Ok(out)
}

impl Mix {
    pub fn new(score:&Value,t:&Timeline,stems:Option<&Path>)->Result<Self,String>{
        let n=t.samples() as usize;
        let mut parts:[Vec<[f32;2]>;5]=std::array::from_fn(|_|vec![[0.;2];n]);
        if let Some(dir)=stems{
            for (i,k) in CHANNELS.iter().enumerate(){parts[i]=read_part(&dir.join(format!("{k}.wav")),n)?;}
        }else if let Some(style)=score.get("music"){
            super::music::compose(&mut parts,t,style.as_str().ok_or("invalid music")?)?;
        }else{
            // A small playable four-bar phrase for the standalone instrument.
            for i in 0..t.beats*2 {
                let b=i as f64/2.;
                let root=[55.,41.203,48.999,36.708][(i/8%4) as usize];
                let lead=[4.,6.,8.,9.,12.,8.,6.,5.][(i%8) as usize];
                let start=t.sample(b) as usize;
                let end=(t.sample(b+0.5) as usize).min(n);
                for j in start..end{
                    let u=(j-start) as f32/RATE as f32;
                    let env=(u*250.).min(1.)*((end-j) as f32/320.).min(1.);
                    let a=TAU*u*root;
                    let bass=(a.sin()+0.21*(2.*a).sin())*0.18*env*(-4.*u).exp();
                    let chord=((2.*a).sin()+(2.5*a).sin()+(3.*a).sin())*0.047*env;
                    let melody=(lead*a+0.7*(lead*a*2.).sin()).sin()*0.1*env*(-10.*u).exp();
                    parts[1][j]=[bass;2];parts[2][j]=[chord,chord*0.84];
                    parts[3][j]=[melody*0.8,melody];
                    if j>=18000{parts[4][j]=[parts[3][j-18000][1]*0.26,parts[3][j-18000][0]*0.19];}
                }
            }
        }
        super::music::effects(&mut parts[4],score,t)?;
        let mut mix=Self{parts,pcm:vec![[0;2];n],peaks:vec![0.;t.frames as usize],
            levels:vec![[0.;5];t.frames as usize],listening:false,buffer:vec![]};
        // A saved pad edit must still be audible after reopening an imported
        // take. Compare rhythm material only, so a fader edit keeps the stem.
        let changed=if let Some(dir)=stems{
            let original=dir.join("score.json");
            if original.is_file(){
                let base=super::read(&original)?;
                let rhythm=|v:&Value|super::model::events(v).iter().filter(|e|e["action"]=="pattern")
                    .cloned().collect::<Vec<_>>();
                base["performance"]["program"]!=score["performance"]["program"]||rhythm(&base)!=rhythm(score)
            }else{false}
        }else{true};
        mix.remix(score,t,changed);
        Ok(mix)
    }
    fn drums(&mut self,score:&Value,t:&Timeline){
        let part=&mut self.parts[0];
        part.fill([0.;2]);
        for step in 0..t.beats*4{
            let beat=step as f64/4.;
            let start=t.sample(beat) as usize;
            let shot=Shot::at(score,t,t.frame(beat));
            let dynamics=match score["music"].as_str(){
                Some(_) if t.beats>8 && step>=t.beats*4-15=>0.,
                Some(_) if t.beats>20 && step/16==t.beats/8=>0.,
                Some("Felt")=>0.24,
                Some("Glass") if step<16=>0.48,
                Some("Pulse")=>1.07,
                _=>1.,
            };
            for k in 0..4{
                let v=shot.cells[k][(step%16) as usize];
                if v==0 {continue;}
                let mut seed=step.wrapping_mul(5237)+k as u32+83;
                let n=[14000,8500,3900,16000][k];
                let offset=start.min(part.len());
                for (j,pair) in part[offset..].iter_mut().take(n).enumerate(){
                    let u=j as f32/RATE as f32;
                    seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    let noise=seed as i32 as f32/i32::MAX as f32;
                    let sample=match k {
                        0=>(TAU*(48.*u+1.9*(1.-(-60.*u).exp()))).sin()*(-14.*u).exp()*0.64,
                        1=>noise*(-25.*u).exp()*(0.6+0.38*(395.*u).cos())*0.32,
                        2=>noise*(-78.*u).exp()*0.13,
                        _=>(TAU*880.*u+1.5*(TAU*1730.*u).sin()).sin()*(-19.*u).exp()*0.12,
                    }*(if v==2 {1.25} else {1.})*((n-j) as f32/190.).min(1.);
                    let sample=sample*dynamics;
                    pair[0]+=sample;pair[1]+=if k==3 {sample*0.68}else{sample};
                }
            }
        }
    }
    pub fn remix(&mut self,score:&Value,t:&Timeline,rebuild:bool){
        if rebuild{self.drums(score,t);}
        let hop=t.hop() as usize;
        let mut sum=vec![[0f32;2];self.pcm.len()];
        for (k,name) in CHANNELS.iter().enumerate(){
            let line=lines(score,t,name);
            let gain=score["mix"][name].as_f64().unwrap_or(1.).clamp(0.,2.);
            let mut ride=vec![];
            for row in super::model::list(&score["rides"][name]){
                let (Some(b),Some(v))=(row[0].as_f64(),row[1].as_f64()) else {continue};
                ride.push((t.sample(b),v.clamp(0.,1.)));
            }
            for (frame,chunk) in sum.chunks_mut(hop).enumerate(){
                let at=(frame*hop) as u32;
                let volume=|s| (gain*value(&line,s)*if ride.is_empty(){1.}else{value(&ride,s)}) as f32;
                let first=volume(at);
                let delta=(volume(at+hop as u32)-first)/hop as f32;
                let mut power=0.;
                for (j,pair) in chunk.iter_mut().enumerate(){
                    let g=first+delta*j as f32;
                    let src=self.parts[k][frame*hop+j];
                    for ch in 0..2{let v=src[ch]*g;pair[ch]+=v;power+=v*v;}
                }
                self.levels[frame][k]=((power/(2*hop) as f32).sqrt()*3.5).min(1.);
            }
        }
        self.peaks.fill(0.);
        for (i,s) in sum.into_iter().enumerate(){
            let fade=((self.pcm.len()-i) as f32/2400.).min(1.);
            for ch in 0..2{
                let v=0.76*(s[ch]*1.18).tanh()*fade;
                self.peaks[i/hop]=self.peaks[i/hop].max(v.abs());
                self.pcm[i][ch]=(v*32767.) as i16;
            }
        }
    }
    pub fn wave(&self,from:usize,to:usize)->Vec<u8>{
        let size=((to-from)*4) as u32;
        let mut data=Vec::with_capacity(44+size as usize);
        data.extend_from_slice(b"RIFF");data.extend((36+size).to_le_bytes());
        data.extend_from_slice(b"WAVEfmt ");data.extend(16u32.to_le_bytes());
        data.extend([1,0,2,0]);data.extend(RATE.to_le_bytes());data.extend((4*RATE).to_le_bytes());
        data.extend([4,0,16,0]);data.extend_from_slice(b"data");data.extend(size.to_le_bytes());
        for pair in &self.pcm[from..to]{for ch in pair{data.extend(ch.to_le_bytes());}}
        data
    }
    pub fn stop(&mut self){
        if !self.listening{return;}
        #[cfg(windows)]
        // SAFETY: null asks the process-local player to finish before the
        // backing allocation is retired. Retain the bytes on a stop failure.
        if unsafe {PlaySoundW(std::ptr::null(),0,0)}==0 {
            std::mem::forget(std::mem::take(&mut self.buffer));
        }
        self.listening=false;
    }
    pub fn play(&mut self,start:usize){
        self.stop();
        self.buffer=self.wave(start,self.pcm.len());
        #[cfg(windows)]
        // SAFETY: SND_MEMORY | SND_ASYNC | SND_NODEFAULT. This is a complete
        // PCM RIFF. The private Vec is stable until stop(), including Drop.
        {self.listening=unsafe {PlaySoundW(self.buffer.as_ptr(),0,0x0007)}!=0;}
    }
}
impl Drop for Mix {fn drop(&mut self){self.stop();}}
#[cfg(windows)]
#[link(name="winmm")]
extern "system" { fn PlaySoundW(sound:*const u8,module:usize,flags:u32)->i32; }
