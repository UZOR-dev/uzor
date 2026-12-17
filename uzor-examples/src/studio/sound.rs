//! Offline stereo synthesis, channel envelopes and a small Windows audition sink.
//! The editor owns the buffers, so moving a fader never needs a device callback.
use super::model::{lines, value, Shot, CHANNELS};
use serde_json::Value;
use uzor_framework::production::{Timeline, RATE};
use uzor_framework::production::instrument::{strike,Equalizer};
pub const BINS:usize=16;
use std::{f32::consts::TAU, path::Path};

type Pair=[f32;2];
type Kit=[Option<Vec<Pair>>;4];

pub struct Mix {
    // Arranging changes the destination clock only. The bank, dry stems,
    // drum overdub and FM performance stay on the original project clock.
    source:Timeline,
    parts:[Vec<Pair>;5],
    kit:Kit,
    imported:Option<Vec<[u8;4]>>,
    overdub:Vec<Pair>,
    keys:Vec<Pair>,
    rescore:bool,
    redrum:bool,
    end:usize,
    pcm:Vec<[i16;2]>,
    pub peaks:Vec<f32>,
    pub levels:Vec<[f32;5]>,
    pub traces:[Vec<[f32;2]>;5],
    pub knobs:Vec<[f64;6]>,
    pub listening:bool,
    buffer:Vec<u8>,
}

#[derive(Clone,Copy)]
pub(super) enum Stems<'a>{
    Folder(&'a Path),
    #[cfg(any(test,all(feature="studio-web",target_arch="wasm32")))]
    Packed(&'a [u8]),
}

fn read_part(bytes:&[u8],n:usize)->Result<Vec<[f32;2]>,String>{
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

/// One channel's immutable playback schedule. A source sample and its ride
/// move together, while trim, fader automation and the bus stay in project time.
struct Lane {
    spans:Vec<[u32;3]>,
    gain:f64,
    line:Vec<(u32,f64)>,
    ride:Vec<(u32,f64)>,
    hop:usize,
    trim:[u32;2],
    exact:bool,
    silent:bool,
    end:u32,
}

impl Lane {
    fn new(score:&Value,t:&Timeline,source:&Timeline,k:usize,end:u32)->Self{
        let name=CHANNELS[k];
        let trim=super::model::region(score,t,k).map(|f|f.min(t.frames)*t.hop());
        let mut spans=super::arrange::sample_segments(score,k,t);
        spans.retain_mut(|p|{
            let [a,b,src]=*p;
            let available=source.samples().saturating_sub(src);
            let left=a.max(trim[0]);
            let right=b.min(trim[1]).min(end).min(a.saturating_add(available));
            if left>=right{return false;}
            *p=[left,right,src+(left-a)];
            true
        });
        let mut ride=vec![];
        for row in super::model::list(&score["rides"][name]){
            if let (Some(b),Some(v))=(row[0].as_f64(),row[1].as_f64()){
                ride.push((source.sample(b),v.clamp(0.,1.)));
            }
        }
        Self{
            spans,trim,ride,end,hop:t.hop() as usize,line:lines(score,t,name),
            gain:score["mix"][name].as_f64().unwrap_or(1.).clamp(0.,2.),
            silent:score["mute"][name]==true||score["solo"].as_str().is_some_and(|s|s!=name),
            exact:score["sampleEdits"].get(name).is_some(),
        }
    }

    /// The slope always starts at a frame or edit boundary. Requesting only
    /// part of a block therefore gives the same PCM as rendering the song.
    fn read(&self,dry:&[Pair],extra:&[Pair],first:usize,out:&mut [Pair]){
        out.fill([0.;2]);
        let end=first+out.len();
        let start=self.spans.partition_point(|p|(p[1] as usize)<=first);
        for &[a,b,source] in &self.spans[start..]{
            if a as usize>=end{break;}
            // Legacy frame trims have automatic tapers. A new sample cut
            // keeps both its endpoints, including a one-sample transient.
            let fade_in=a>0&&(!self.exact||a==self.trim[0])&&b-a>=240;
            let fade_out=b<self.end&&(!self.exact||b==self.trim[1])&&b-a>=240;
            let (left,right)=(a as usize,b as usize);
            let stop=right.min(end);
            let volume=|s:usize|{
                let ride=if self.ride.is_empty(){1.}else{value(&self.ride,source+(s-left) as u32)};
                (self.gain*value(&self.line,s as u32)*ride) as f32
            };
            let mut cursor=left.max(first);
            while cursor<stop{
                let frame=cursor/self.hop*self.hop;
                let origin=left.max(frame);
                let limit=right.min(frame+self.hop);
                let base=volume(origin);
                let slope=(volume(limit)-base)/(limit-origin) as f32;
                let last=limit.min(stop);
                for i in cursor..last{
                    let mut g=base+slope*(i-origin) as f32;
                    if fade_in{g*=((i-left) as f32/120.).min(1.);}
                    if fade_out{g*=((right-i) as f32/120.).min(1.);}
                    let ix=source as usize+(i-left);
                    let mut p=dry[ix];
                    if let Some(add)=extra.get(ix){
                        p[0]+=add[0];
                        p[1]+=add[1];
                    }
                    out[i-first]=[p[0]*g,p[1]*g];
                }
                cursor=last;
            }
        }
    }
}

impl Mix {
    pub fn new(score:&Value,t:&Timeline,stems:Option<Stems<'_>>)->Result<Self,String>{
        Self::from_parts(score,t,stems,None)
    }

    pub(super) fn from_parts(score:&Value,t:&Timeline,stems:Option<Stems<'_>>,program:Option<super::composer::Program>)->Result<Self,String>{
        let kit=super::bank::voices(score)?;
        let source=super::model::source_clock(score)?;
        let n=source.samples() as usize;
        let authored=program.is_some()||stems.is_some();
        let mut parts=std::array::from_fn(|_|if authored{Vec::new()}else{vec![[0.;2];n]});
        let mut original=None;
        if let Some(generated)=program{
            if generated.parts.iter().any(|lane|lane.len()!=n){return Err("recipe duration mismatch".into());}
            parts=generated.parts;
            original=Some(generated.source);
        }else if let Some(input)=stems{
            match input{
                Stems::Folder(dir)=>{
                    for (i,k) in CHANNELS.iter().enumerate(){
                        let file=dir.join(format!("{k}.wav"));
                        if std::fs::metadata(&file).map_err(super::err)?.len()!=(44+n*8) as u64{return Err("wrong stem duration".into());}
                        parts[i]=read_part(&std::fs::read(file).map_err(super::err)?,n)?;
                    }
                    let file=dir.join("score.json");
                    if file.is_file(){original=Some(super::read(&file)?);}
                }
                #[cfg(any(test,all(feature="studio-web",target_arch="wasm32")))]
                Stems::Packed(bytes)=>{
                    let unit=44+n*8;
                    let extra=bytes.get(unit*5..).filter(|v|v.len()<=8*1024*1024).ok_or("invalid stem package")?;
                    for (i,part) in parts.iter_mut().enumerate(){
                        *part=read_part(&bytes[unit*i..unit*(i+1)],n)?;
                    }
                    if !extra.is_empty(){original=Some(serde_json::from_slice(extra).map_err(super::err)?);}
                }
            }
        }else if let Some(style)=score.get("music"){
            super::music::compose(&mut parts,&source,style.as_str().ok_or("invalid music")?)?;
        }else{
            // A small playable four-bar phrase for the standalone instrument.
            let t=&source;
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
        super::music::effects(&mut parts[4],score,&source)?;
        // A flattened imported kit cannot be separated into individual hits.
        // Only overdub edits to the grid or explicitly assigned sample voices.
        let imported=if authored{
            let base=if let Some(saved)=original{
                let rhythm=super::model::events(&saved).iter().filter(|e|e["action"]=="pattern")
                    .cloned().collect::<Vec<_>>();
                if rhythm.iter().any(|e|e["beat"].as_f64().is_none()){
                    return Err("invalid stem rhythm".into());
                }
                serde_json::json!({"performance":{"program":saved["performance"]["program"],"events":rhythm}})
            }else{
                serde_json::json!({"performance":{"program":score["performance"]["program"]}})
            };
            Some((0..source.beats*4).map(|step|Self::cells(&base,&source,step)).collect())
        }else{None};
        let mut mix=Self{source,parts,kit,imported,overdub:vec![],keys:vec![],end:0,rescore:false,redrum:false,
            pcm:vec![],peaks:vec![],traces:Default::default(),knobs:vec![],levels:vec![],
            listening:false,buffer:vec![]};
        mix.remix(score,t,true);
        Ok(mix)
    }
    /// Decode replacements first so a bad sample cannot partially update a kit.
    pub fn change_kit(&mut self,score:&Value,t:&Timeline)->Result<(),String>{
        self.kit=super::bank::voices(score)?;
        self.remix(score,t,true);
        Ok(())
    }

    fn cells(score:&Value,t:&Timeline,step:u32)->[u8;4]{
        let shot=Shot::at(score,t,t.frame(step as f64/4.));
        shot.cells.map(|row|row[step as usize%16])
    }

    fn drums(&mut self,score:&Value){
        let t=&self.source;
        let part=if self.imported.is_some(){&mut self.overdub}else{&mut self.parts[0]};
        self.redrum=self.imported.is_some() && score["redrum"]==true;
        if self.redrum{part.resize(t.samples() as usize,[0.;2]);}
        part.fill([0.;2]);
        for step in 0..t.beats*4{
            let beat=step as f64/4.;
            let start=t.sample(beat) as usize;
            let cells=Self::cells(score,t,step);
            let dynamics=match score["music"].as_str(){
                Some(_) if t.beats>8 && step>=t.beats*4-15=>0.,
                Some(_) if t.beats>20 && step/16==t.beats/8=>0.,
                Some("Felt")=>0.24,
                Some("Glass") if step<16=>0.48,
                Some("Pulse")=>1.07,
                _=>1.,
            };
            for (k,v) in cells.into_iter().enumerate(){
                let voice=self.kit[k].as_deref();
                if v==0||!self.redrum&&voice.is_none()&&self.imported.as_ref().is_some_and(|base|base[step as usize][k]==v){
                    continue;
                }
                if part.is_empty(){part.resize(t.samples() as usize,[0.;2]);}
                Self::drum_hit(part,start,step,k,v,dynamics,voice);
            }
        }
    }
    fn drum_hit(part:&mut [Pair],start:usize,step:u32,k:usize,v:u8,dynamics:f32,voice:Option<&[Pair]>){
        let offset=start.min(part.len());
        if let Some(wav)=voice{
            let gain=dynamics*if v==2{1.25}else{1.};
            for (dst,sample) in part[offset..].iter_mut().zip(wav){
                for ch in 0..2{dst[ch]+=sample[ch]*gain;}
            }
            return;
        }
        let mut seed=step.wrapping_mul(5237)+k as u32+83;
        let n=[14000,8500,3900,16000][k];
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

    /// Play the actual printed step, including the swing and filter state.
    pub fn audition_step(&mut self,frame:u32,voice:usize,step:usize){
        if step>=self.source.beats as usize*4{return;}
        let a=self.source.sample(step as f64/4.) as usize;
        let b=(self.source.sample((step+1) as f64/4.) as usize).min(self.parts[0].len());
        if a>=b{return;}
        let lead=voice==3 && !self.redrum;
        let (source,extra)=if lead{(&self.parts[3],&self.keys)}else{(&self.parts[0],&self.overdub)};
        let replace=if lead{self.rescore}else{self.redrum};
        let part=(a..b).map(|i|{
            let gain=((i-a) as f32/32.).min((b-1-i) as f32/240.).min(1.);
            let dry=if replace{[0.;2]}else{source[i]};
            let add=extra.get(i).copied().unwrap_or_default();
            [(dry[0]+add[0])*gain,(dry[1]+add[1])*gain]
        }).collect();
        self.audition_part(frame,part);
    }

    /// Audition one new note while stopped. The same oscillators are used by
    /// the sequencer. An audition never modifies the mix or score.
    pub fn audition(&mut self,frame:u32,voice:Option<(usize,u8)>,pitch:u8){
        let mut part=vec![[0.;2];48000];
        let p=self.knobs[frame as usize];
        if let Some((k,v))=voice{
            if v==0{return;}
            let sample=self.kit[k].as_deref();
            part.resize(sample.map_or(16000,|s|s.len()),[0.;2]);
            Self::drum_hit(&mut part,0,0,k,v,0.65,sample);
        }else if pitch>0{
            strike(&mut part,pitch,p[0] as f32,p[1] as f32,p[2] as f32);
        }else{return;}
        self.audition_part(frame,part);
    }
    fn audition_part(&mut self,frame:u32,part:Vec<Pair>){
        let p=self.knobs[frame as usize];
        let mut eq=Equalizer::default();
        let gains=std::array::from_fn(|k|10f32.powf((p[k+3] as f32-0.5)*1.2));
        let mut bytes=Self::header(part.len());
        for pair in part{
            for v in eq.tick(pair,gains){bytes.extend((((v*1.18).tanh()*24902.) as i16).to_le_bytes());}
        }
        self.play_bytes(bytes);
    }

    pub fn remix(&mut self,score:&Value,t:&Timeline,rebuild:bool){
        if rebuild{self.drums(score);}
        let frames=t.frames as usize;
        self.end=super::arrange::duration(score,t) as usize;
        let samples=t.samples() as usize;
        if samples>self.pcm.capacity(){
            // A one-sample extension must not double a long PCM allocation.
            self.pcm.reserve_exact(samples-self.pcm.len());
        }
        self.pcm.resize(samples,[0;2]);
        self.levels.resize(frames,[0.;5]);
        self.knobs.resize(frames,[0.;6]);
        self.peaks.resize(frames,0.);
        for trace in &mut self.traces{trace.resize(frames*BINS,[0.;2]);}
        self.process(score,t);
    }

    fn lane(&self,score:&Value,t:&Timeline,k:usize)->Lane{
        Lane::new(score,t,&self.source,k,self.end as u32)
    }

    fn read_lane(&self,lane:&Lane,k:usize,start:usize,out:&mut [Pair]){
        let extra:&[Pair]=match k{0=>&self.overdub,3=>&self.keys,_=>&[]};
        if k==0&&self.redrum||k==3&&self.rescore{
            lane.read(extra,&[],start,out);
        }else{
            lane.read(&self.parts[k],extra,start,out);
        }
    }

    /// Extract only the requested channel and interval. The output follows
    /// trim, automation and mute/solo, before master bus processing.
    pub fn track(&self,score:&Value,t:&Timeline,k:usize,a:usize,b:usize)->Vec<u8>{
        let lane=self.lane(score,t,k);
        let mut data=Self::header(b-a);
        if lane.silent{
            data.resize(44+(b-a)*4,0);
            return data;
        }
        let mut block=[[0.;2];1024];
        for start in (a..b).step_by(block.len()){
            let n=(b-start).min(block.len());
            self.read_lane(&lane,k,start,&mut block[..n]);
            for pair in &block[..n]{
                for v in pair{data.extend(((*v*32767.) as i16).to_le_bytes());}
            }
        }
        data
    }

    #[cfg(test)]
    pub fn tracks(&self,score:&Value,t:&Timeline,a:usize,b:usize)->[Vec<u8>;5]{
        std::array::from_fn(|k|self.track(score,t,k,a,b))
    }

    /// Exact pre-mute extrema per visible column. Reuse complete signed
    /// peak bins and read only their fractional edges from the arrangement.
    pub fn detail(&self,score:&Value,t:&Timeline,k:usize,first:u32,end:u32,columns:usize)->Vec<Pair>{
        let first=first as usize;
        let end=(end as usize).min(self.pcm.len());
        let count=end.saturating_sub(first);
        let n=columns.min(count);
        if n==0||k>=CHANNELS.len(){return vec![];}
        let lane=self.lane(score,t,k);
        let hop=t.hop() as usize;
        let mut result=vec![[f32::INFINITY,f32::NEG_INFINITY];n];
        let column=|i:usize|((i-first) as u64*n as u64/count as u64) as usize;
        let mut block=[[0.;2];1024];
        let mut at=first;
        while at<end{
            let frame=at/hop;
            let bin=(at%hop)*BINS/hop;
            let boundary=|i:usize|frame*hop+(i*hop).div_ceil(BINS);
            let next=boundary(bin+1);
            let x=column(at);
            if at==boundary(bin)&&next<=end&&column(next-1)==x{
                let [lo,hi]=self.traces[k][frame*BINS+bin];
                result[x][0]=result[x][0].min(lo);
                result[x][1]=result[x][1].max(hi);
                at=next;
            }else{
                let len=(next.min(end)-at).min(block.len());
                self.read_lane(&lane,k,at,&mut block[..len]);
                for &[l,r] in &block[..len]{
                    let p=&mut result[column(at)];
                    p[0]=p[0].min(l).min(r);
                    p[1]=p[1].max(l).max(r);
                    at+=1;
                }
            }
        }
        result
    }

    fn process(&mut self,score:&Value,t:&Timeline){
        let hop=t.hop() as usize;
        let controls=super::model::controls(score,t);
        for (frame,knob) in self.knobs.iter_mut().enumerate(){
            *knob=std::array::from_fn(|i|value(&controls[i],(frame*hop) as u32));
        }

        // Generate every source note, even when its original onset lies
        // beyond a shortened output. An edit can move it to the first sample.
        self.keys.fill([0.;2]);
        let source=&self.source;
        self.rescore=score["rescore"]==true;
        if self.rescore{self.keys.resize(source.samples() as usize,[0.;2]);}
        for j in 0..source.beats*4{
            let beat=j as f64/4.;
            let at=source.sample(beat) as usize;
            if at>=source.samples() as usize{break;}
            let f=source.frame(beat).min(source.frames-1);
            let note=if self.rescore{
                super::model::pitch(score,j as usize).unwrap_or(0) as i16
            }else{super::model::notes(score,source,f)[(j%16) as usize]};
            if note>0{
                if self.keys.is_empty(){self.keys.resize(source.samples() as usize,[0.;2]);}
                let p:[f32;3]=std::array::from_fn(|i|value(&controls[i],f*source.hop()) as f32);
                strike(&mut self.keys[at..],note as u8,p[0],p[1],p[2]);
            }
        }
        let lanes:[Lane;5]=std::array::from_fn(|k|self.lane(score,t,k));
        let mut eq=Equalizer::default();
        let gains=|p:[f64;6]|std::array::from_fn::<f32,3,_>(|k|10f32.powf((p[k+3] as f32-0.5)*1.2));
        let mut sum=vec![[0f32;2];hop];
        let mut block=vec![[0f32;2];hop];
        // Preserve the original music bed's end fade on untrimmed scores.
        // Authored sample endpoints, including a one-sample project, are exact.
        let fade_end=score.get("durationSamples").is_none()&&score.get("sampleEdits").is_none();
        let linear=score["master"]=="linear";
        for frame in 0..t.frames as usize{
            let start=frame*hop;
            sum.fill([0.;2]);
            for (k,lane) in lanes.iter().enumerate(){
                self.read_lane(lane,k,start,&mut block);
                let bins=&mut self.traces[k][frame*BINS..(frame+1)*BINS];
                bins.fill([f32::INFINITY,f32::NEG_INFINITY]);
                let mut power=0.;
                for (j,&[l,r]) in block.iter().enumerate(){
                    let bin=&mut bins[j*BINS/hop];
                    bin[0]=bin[0].min(l).min(r);
                    bin[1]=bin[1].max(l).max(r);
                    if !lane.silent{
                        sum[j][0]+=l;
                        sum[j][1]+=r;
                        power+=l*l;
                        power+=r*r;
                    }
                }
                self.levels[frame][k]=((power/(2*hop) as f32).sqrt()*3.5).min(1.);
            }
            let first=gains(self.knobs[frame]);
            let last=gains(self.knobs[(frame+1).min(self.knobs.len()-1)]);
            let slope:[f32;3]=std::array::from_fn(|k|(last[k]-first[k])/hop as f32);
            let mut peak=0f32;
            for (j,&pair) in sum.iter().enumerate(){
                let ix=start+j;
                if ix>=self.end{
                    // Padded video-frame samples stay silent even with EQ tails.
                    self.pcm[ix]=[0;2];
                    continue;
                }
                let s=eq.tick(pair,std::array::from_fn(|k|first[k]+slope[k]*j as f32));
                let fade=if fade_end{((self.end-ix) as f32/2400.).min(1.)}else{1.};
                for ch in 0..2{
                    let v=if linear{s[ch].clamp(-1.,1.)}else{0.76*(s[ch]*1.18).tanh()*fade};
                    peak=peak.max(v.abs());
                    self.pcm[ix][ch]=(v*32767.) as i16;
                }
            }
            self.peaks[frame]=peak;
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
        if start>=self.end{self.stop();return;}
        self.play_bytes(self.wave(start,self.end));
    }
    pub fn cycle(&mut self,start:usize,end:usize){
        let end=end.min(self.end);
        if start>=end{self.stop();return;}
        let mut wav=self.wave(start,end);
        // A short taper at the wrap avoids clicks in a non-zero crossing.
        let taper=if end-start>=240{120}else{0};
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

#[cfg(test)]
mod tests{
    use super::*;
    use super::super::model;
    use serde_json::json;

    fn project()->Value{
        json!({"version":1,"bars":1,"bpm":120,"fps":30,"performance":{}})
    }

    #[test]
    fn exact_samples_cross_frames_and_survive_shortening_and_extension(){
        let mut score=project();
        let original=model::source_clock(&score).unwrap();
        let mut mix=Mix::new(&score,&original,None).unwrap();
        let tail=original.samples()-1;
        mix.parts[1][tail as usize]=[0.5,-0.25];
        mix.parts[1][1]=[-0.125,-0.25];
        mix.parts[1][2]=[0.125,0.25];
        score["solo"]=json!("bass");
        score["durationSamples"]=json!(1605);
        score["sampleEdits"]=json!({"bass":[[1599,1600,tail],[1600,1601,1],[1604,1605,2]]});
        let short=original.for_samples(1605).unwrap();
        mix.remix(&score,&short,false);
        assert_eq!(mix.detail(&score,&short,1,1599,1605,100),vec![
            [-0.25,0.5],[-0.25,-0.125],[0.;2],[0.;2],[0.;2],[0.125,0.25],
        ]);
        assert_eq!(mix.detail(&score,&short,1,0,3200,2),vec![[-0.25,0.5],[-0.25,0.25]]);
        let track=mix.track(&score,&short,1,1599,1605);
        let samples:Vec<_>=track[44..].chunks_exact(2)
            .map(|pair|i16::from_le_bytes([pair[0],pair[1]])).collect();
        assert_eq!(samples,[16383,-8191,-4095,-8191,0,0,0,0,0,0,4095,8191]);
        assert_ne!(mix.pcm[1604],[0;2]);
        assert!(mix.pcm[1605..].iter().all(|p|*p==[0;2]));

        let length=original.samples()+17;
        let long=original.for_samples(length).unwrap();
        score["durationSamples"]=json!(length);
        score["sampleEdits"]["bass"]=json!([[length-1,length,tail]]);
        mix.remix(&score,&long,true);
        assert_eq!(mix.levels.len(),long.frames as usize);
        assert_eq!(mix.parts[1].len(),original.samples() as usize);
        assert_eq!(mix.track(&score,&long,1,length as usize-1,length as usize)[44..],track[44..48]);

        score["durationSamples"]=json!(1);
        score["sampleEdits"]["bass"]=json!([[0,1,tail]]);
        mix.remix(&score,&original.for_samples(1).unwrap(),false);
        assert_eq!(mix.wave(0,1).len(),48);
        assert_ne!(mix.pcm[0],[0;2]);
        assert!(mix.pcm[1..].iter().all(|p|*p==[0;2]));
    }

    #[test]
    fn instrument_keeps_a_late_note_and_subrange_exports_keep_gain_phase(){
        let mut score=project();
        score["sequence"]=json!([0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,74]);
        let original=model::source_clock(&score).unwrap();
        let late=original.sample(3.75);
        let before=Mix::new(&score,&original,None).unwrap();
        let full=before.track(&score,&original,3,late as usize,(late+4096) as usize);
        score["durationSamples"]=json!(4097);
        score["sampleEdits"]=json!({"lead":[[1,4097,late]]});
        let short=original.for_samples(4097).unwrap();
        let mut mix=Mix::new(&score,&short,None).unwrap();
        assert_eq!(mix.track(&score,&short,3,1,4097),full);
        score["performance"]["events"]=json!([
            {"beat":0.0,"action":"fader","key":"lead","value":0.1},
            {"beat":0.12,"action":"fader","key":"lead","value":1.0}
        ]);
        mix.remix(&score,&short,false);
        let complete=mix.track(&score,&short,3,0,4097);
        let excerpt=mix.track(&score,&short,3,37,4062);
        assert_eq!(excerpt[44..],complete[44+4*37..44+4*4062]);
        assert_ne!(complete[44+4..],full[44..]);
    }

    #[test]
    fn assigned_one_shot_overdubs_a_stem_without_destroying_it(){
        use base64::{Engine,engine::general_purpose::STANDARD};
        let mut score=project();
        let t=model::source_clock(&score).unwrap();
        let mut mix=Mix::new(&score,&t,None).unwrap();
        mix.imported=Some((0..t.beats*4).map(|s|Mix::cells(&score,&t,s)).collect());
        mix.parts[0].fill([0.125,-0.125]);
        let stem=mix.parts[0].clone();
        let mut wav=Mix::header(1);
        wav.extend(16384i16.to_le_bytes());
        wav.extend((-8192i16).to_le_bytes());
        score["bank"]=json!([{"id":"test","label":"Impulse","wav":STANDARD.encode(wav)}]);
        score["kit"]=json!({"kick":"test"});
        mix.change_kit(&score,&t).unwrap();
        assert_eq!(mix.parts[0],stem);
        assert_eq!(mix.detail(&score,&t,0,0,2,2),vec![[-0.375,0.625],[-0.125,0.125]]);
        let previous=mix.track(&score,&t,0,0,20);
        score["kit"]["kick"]=json!("missing");
        assert!(mix.change_kit(&score,&t).is_err());
        assert_eq!(mix.track(&score,&t,0,0,20),previous);
        score["kit"]=json!({});
        mix.change_kit(&score,&t).unwrap();
        assert!(mix.kit.iter().all(Option::is_none));
        assert_eq!(mix.detail(&score,&t,0,0,2,2),vec![[-0.125,0.125];2]);
        score["performance"]["program"]=json!({"kick":"every(1)"});
        mix.remix(&score,&t,true);
        assert_eq!(mix.parts[0],stem);
        assert!(mix.overdub[6000..7000].iter().any(|pair|pair[0]!=0.));
    }
}
