//! Offline stereo synthesis, channel envelopes and a small Windows audition sink.
//! The editor owns the buffers, so moving a fader never needs a device callback.
use super::model::{lines, value, Shot, CHANNELS};
use serde_json::Value;
use uzor_framework::production::{Timeline, RATE};
use uzor_framework::production::instrument::{strike,Equalizer};
pub const BINS:usize=16;
use std::{f32::consts::TAU, path::Path};

pub struct Mix {
    parts:[Vec<[f32;2]>;5],
    pcm:Vec<[i16;2]>,
    pub peaks:Vec<f32>,
    pub levels:Vec<[f32;5]>,
    pub traces:[Vec<[f32;2]>;5],
    pub knobs:Vec<[f64;6]>,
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
            traces:std::array::from_fn(|_|vec![[0.;2];t.frames as usize*BINS]),
            knobs:vec![[0.;6];t.frames as usize],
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
                Self::drum_hit(part,start,step,k,v,dynamics);
            }
        }
    }
    fn drum_hit(part:&mut [[f32;2]],start:usize,step:u32,k:usize,v:u8,dynamics:f32){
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

    /// Audition one new note while stopped. The same oscillators are used by
    /// the sequencer. An audition never modifies the mix or score.
    pub fn audition(&mut self,frame:u32,voice:Option<(usize,u8)>,pitch:u8){
        let mut part=vec![[0.;2];48000];
        let p=self.knobs[frame as usize];
        if let Some((k,v))=voice{
            if v==0{return;}
            part.truncate(16000);
            Self::drum_hit(&mut part,0,0,k,v,0.65);
        }else if pitch>0{
            strike(&mut part,pitch,p[0] as f32,p[1] as f32,p[2] as f32);
        }else{return;}
        let mut eq=Equalizer::default();
        let gains=std::array::from_fn(|k|10f32.powf((p[k+3] as f32-0.5)*1.2));
        let mut bytes=Self::header(part.len());
        for pair in part{
            for v in eq.tick(pair,gains){bytes.extend((((v*1.18).tanh()*24902.) as i16).to_le_bytes());}
        }
        self.play_bytes(bytes);
    }

    pub fn remix(&mut self,score:&Value,t:&Timeline,rebuild:bool){
        if rebuild{self.drums(score,t);}
        self.process(score,t,|_,_,_|{});
    }
    /// Aligned stereo PCM for each post-trim channel before the master bus.
    pub fn tracks(&mut self,score:&Value,t:&Timeline,a:usize,b:usize)->[Vec<u8>;5]{
        let mut files=std::array::from_fn(|_|Self::header(b-a));
        self.process(score,t,|k,ix,samples|{
            if (a..b).contains(&ix){
                for v in samples{files[k].extend(((v*32767.) as i16).to_le_bytes());}
            }
        });
        files
    }
    fn process(&mut self,score:&Value,t:&Timeline,mut output:impl FnMut(usize,usize,[f32;2])){
        let hop=t.hop() as usize;
        let mut sum=vec![[0f32;2];self.pcm.len()];
        let controls=super::model::controls(score,t);
        for (frame,knob) in self.knobs.iter_mut().enumerate(){
            *knob=std::array::from_fn(|i|value(&controls[i],(frame*hop) as u32));
        }
        let mut keys=vec![[0f32;2];self.pcm.len()];
        for j in 0..t.beats*4{
            let beat=j as f64/4.;
            let at=t.sample(beat) as usize;
            if at>=keys.len(){continue;}
            let f=t.frame(beat).min(t.frames-1);
            let note=super::model::notes(score,t,f)[(j%16) as usize];
            if note>0{
                let p=self.knobs[f as usize];
                strike(&mut keys[at..],note as u8,p[0] as f32,p[1] as f32,p[2] as f32);
            }
        }
        for (k,name) in CHANNELS.iter().enumerate(){
            let [a,b]=super::model::region(score,t,k);
            let spans=super::arrange::segments(&score["audioEdits"],k,t.frames);
            let mut segment=0;
            let silent=score["mute"][name]==true||score["solo"].as_str().is_some_and(|s|s!=*name);
            let trace=&mut self.traces[k];
            trace.fill([0.;2]);
            let line=lines(score,t,name);
            let gain=score["mix"][name].as_f64().unwrap_or(1.).clamp(0.,2.);
            let mut ride=vec![];
            for row in super::model::list(&score["rides"][name]){
                let (Some(b),Some(v))=(row[0].as_f64(),row[1].as_f64()) else {continue};
                ride.push((t.sample(b),v.clamp(0.,1.)));
            }
            for (frame,chunk) in sum.chunks_mut(hop).enumerate(){
                let at=(frame*hop) as u32;
                let f=frame as u32;
                while segment<spans.len()&&spans[segment][1]<=f{segment+=1;}
                let active=spans.get(segment).filter(|p|f>=p[0]&&f>=a&&f<b);
                let Some(&[left,right,source])=active else{
                    self.levels[frame][k]=0.;
                    for j in 0..hop{output(k,frame*hop+j,[0.;2]);}
                    continue;
                };
                let start=left.max(a) as usize*hop;
                let end=right.min(b) as usize*hop;
                let from=(source+f-left)*t.hop();
                let volume=|s| (gain*value(&line,s)*if ride.is_empty(){1.}else{value(&ride,from+(s-at))}) as f32;
                let first=volume(at);
                let delta=(volume(at+hop as u32)-first)/hop as f32;
                let mut power=0.;
                for (j,pair) in chunk.iter_mut().enumerate(){
                    let ix=frame*hop+j;
                    let mut g=first+delta*j as f32;
                    if start>0{g*=((ix-start) as f32/120.).min(1.);}
                    if end<self.pcm.len(){g*=((end-ix) as f32/120.).min(1.);}
                    let bin=&mut trace[frame*BINS+j*BINS/hop];
                    let mut side=[0.;2];
                    for ch in 0..2{
                        let input=from as usize+j;
                        let raw=self.parts[k][input][ch]+if k==3{keys[input][ch]}else{0.};
                        let v=raw*g;
                        bin[0]=bin[0].min(v);bin[1]=bin[1].max(v);
                        if !silent{side[ch]=v;pair[ch]+=v;power+=v*v;}
                    }
                    output(k,ix,side);
                }
                self.levels[frame][k]=((power/(2*hop) as f32).sqrt()*3.5).min(1.);
            }
        }
        self.peaks.fill(0.);
        let mut eq=Equalizer::default();
        let gains=|p:[f64;6]|std::array::from_fn::<f32,3,_>(|k|10f32.powf((p[k+3] as f32-0.5)*1.2));
        let mut first=gains(self.knobs[0]);
        let mut slope=[0.;3];
        for (i,s) in sum.into_iter().enumerate(){
            if i%hop==0{
                first=gains(self.knobs[i/hop]);
                let last=gains(self.knobs[(i/hop+1).min(self.knobs.len()-1)]);
                slope=std::array::from_fn(|k|(last[k]-first[k])/hop as f32);
            }
            let s=eq.tick(s,std::array::from_fn(|k|first[k]+slope[k]*(i%hop) as f32));
            let fade=((self.pcm.len()-i) as f32/2400.).min(1.);
            for ch in 0..2{
                let v=0.76*(s[ch]*1.18).tanh()*fade;
                self.peaks[i/hop]=self.peaks[i/hop].max(v.abs());
                self.pcm[i][ch]=(v*32767.) as i16;
            }
        }
    }
    /// Thirty log-spaced Goertzel bins over the stereo master, kept
    /// independent of the order in which the user visits frames.
    pub fn spectrum(&self,frame:u32,hop:u32)->[f64;30]{
        let end=((frame as usize+1)*hop as usize).min(self.pcm.len());
        let samples=&self.pcm[end.saturating_sub(2048)..end];
        let mut window=[0f64;2048];
        for (i,p) in samples.iter().enumerate(){
            let w=0.5-0.5*(std::f64::consts::TAU*i as f64/samples.len() as f64).cos();
            window[i]=(p[0] as f64+p[1] as f64)/65536.*w;
        }
        std::array::from_fn(|i|{
            let hz=48.*2f64.powf(i as f64/3.6);
            let c=2.*(std::f64::consts::TAU*hz/RATE as f64).cos();
            let (mut a,mut b)=(0.,0.);
            for x in &window[..samples.len()]{(a,b)=(x+c*a-b,a);}
            let amp=(a*a+b*b-c*a*b).max(0.).sqrt()*4./samples.len() as f64;
            (1.+(amp+1e-8).log10()/3.6).clamp(0.,1.)
        })
    }
    pub fn scope(&self,frame:u32,hop:u32)->[f64;144]{
        let at=(frame*hop) as usize;
        std::array::from_fn(|i|{
            let s=self.pcm[at+i*(hop as usize).min(700)/144];
            (s[0] as f64+s[1] as f64)/65536.
        })
    }
    fn header(length:usize)->Vec<u8>{
        let size=(length*4) as u32;
        let mut data=Vec::with_capacity(44+size as usize);
        data.extend_from_slice(b"RIFF");data.extend((36+size).to_le_bytes());
        data.extend_from_slice(b"WAVEfmt ");data.extend(16u32.to_le_bytes());
        data.extend([1,0,2,0]);data.extend(RATE.to_le_bytes());data.extend((4*RATE).to_le_bytes());
        data.extend([4,0,16,0]);data.extend_from_slice(b"data");data.extend(size.to_le_bytes());
        data
    }
    pub fn wave(&self,from:usize,to:usize)->Vec<u8>{
        let mut data=Self::header(to-from);
        for pair in &self.pcm[from..to]{for ch in pair{data.extend(ch.to_le_bytes());}}
        data
    }
    pub fn stop(&mut self){
        if !self.listening{return;}
        #[cfg(all(feature="studio-web",target_arch="wasm32"))]
        super::play_web(&[],false);
        #[cfg(windows)]
        // SAFETY: null asks the process-local player to finish before the
        // backing allocation is retired. Retain the bytes on a stop failure.
        if unsafe {PlaySoundW(std::ptr::null(),0,0)}==0 {
            std::mem::forget(std::mem::take(&mut self.buffer));
        }
        self.listening=false;
    }
    pub fn play(&mut self,start:usize){
        self.play_bytes(self.wave(start,self.pcm.len()));
    }
    pub fn cycle(&mut self,start:usize,end:usize){
        let mut wav=self.wave(start,end);
        // A short taper at the wrap avoids clicks in a non-zero crossing.
        let taper=120.min((end-start)/2);
        for i in 0..taper{
            for f in [i,end-start-1-i]{
                for ch in [0,2]{
                    let ix=44+f*4+ch;
                    let sample=i16::from_le_bytes([wav[ix],wav[ix+1]]) as i32;
                    let v=(sample*i as i32/taper as i32) as i16;
                    wav[ix..ix+2].copy_from_slice(&v.to_le_bytes());
                }
            }
        }
        self.start_bytes(wav,true);
    }
    fn play_bytes(&mut self,bytes:Vec<u8>){
        self.start_bytes(bytes,false);
    }
    fn start_bytes(&mut self,bytes:Vec<u8>,_repeat:bool){
        self.stop();
        self.buffer=bytes;
        #[cfg(all(feature="studio-web",target_arch="wasm32"))]
        {self.listening=super::play_web(&self.buffer,_repeat);}
        #[cfg(windows)]
        // SAFETY: SND_MEMORY | SND_ASYNC | SND_NODEFAULT. This is a complete
        // PCM RIFF. The private Vec is stable until stop(), including Drop.
        {self.listening=unsafe {PlaySoundW(self.buffer.as_ptr(),0,if _repeat{0x000f}else{0x0007})}!=0;}
    }
}
impl Drop for Mix {fn drop(&mut self){self.stop();}}
#[cfg(windows)]
#[link(name="winmm")]
extern "system" { fn PlaySoundW(sound:*const u8,module:usize,flags:u32)->i32; }
