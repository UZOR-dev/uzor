//! Source-time step edits. A voice is cached once per sound and velocity.
//! A pad invalidates its old/new footprint, including tails crossing bars.
use super::{Mix,Pair};
use super::super::{machines,live::Patch,model};
use serde_json::Value;
use uzor_framework::production::{Timeline,pattern_at,instrument::strike};

const PAGE:usize=2048;

#[derive(Default)]
pub(super) struct Rack{
    sounds:[Vec<Pair>;8],
    shaped:super::Kit,
    bank:Option<(usize,u32,[u32;4])>,
    grid:Vec<[u8;4]>,
    current:bool,
    pub hits:u64,
    pub changed:usize,
    pub rendered:usize,
    dirty:Vec<bool>,
    erase:Vec<bool>,
    onsets:Vec<usize>,
}

pub(super) fn grid(score:&Value,t:&Timeline)->Vec<[u8;4]>{
    let mut names=model::initial_patterns(score);
    let mut events=model::events(score).iter().filter(|e|e["action"]=="pattern").peekable();
    let mut cells=[[0u8;16];4];
    (0..t.beats*4).map(|i|{
        let mut refresh=i%16==0;
        let f=t.frame(i as f64/4.);
        while let Some(&e)=events.peek(){
            if t.frame(e["beat"].as_f64().unwrap_or_default())>f{break;}
            if let Some(k)=model::TRACKS.iter().position(|k|e["key"]==*k){
                names[k]=e["value"].as_str().unwrap_or_default();
                refresh=true;
            }
            events.next();
        }
        if refresh{cells=names.map(|name|pattern_at(name,i/16).unwrap_or_default());}
        cells.map(|row|row[(i%16) as usize])
    }).collect()
}

// Resample from the decoded source on every new patch. Never compound
// pitch shifts or apply a second transform to exported source data.
fn shape(dry:&[Pair],p:Patch)->Vec<Pair>{
    if p.kit>=3||p.p[..4]==[0.5;4]{return dry.to_vec();}
    let speed=(2f64).powf(2.*p.p[0] as f64-1.);
    let len=(dry.len() as f64/speed).ceil() as usize;
    let pole=1.-(-std::f32::consts::TAU*2400./48000.).exp();
    let mut low=[0.;2];
    let color=(p.p[2]-0.5)*1.8;
    let drive=(2.*p.p[3]).powi(2);
    let release=(0.5-p.p[1])*10.;
    let mut out=Vec::with_capacity(len);
    for i in 0..len{
        let at=i as f64*speed;
        let j=at.floor() as usize;
        let read=|k:usize|dry[k.min(dry.len()-1)];
        let (a,b)=(read(j),read(j+1));
        let amp=(-release*i as f32/48000.).clamp(-12.,0.52).exp();
        let fade=((len-1-i) as f32/56.).min(1.);
        out.push(std::array::from_fn(|ch|{
            let x=a[ch]+(b[ch]-a[ch])*at.fract() as f32;
            low[ch]+=pole*(x-low[ch]);
            let y=(x+color*(x-low[ch]))*amp;
            let v=if drive<0.001{y}else{(y*drive).tanh()/drive.min(1.3)};
            v*fade
        }));
    }
    out
}

impl Rack{
    fn select(&mut self,patch:Patch)->bool{
        let key=(patch.kit,patch.seed,std::array::from_fn(|i|patch.p[i].to_bits()));
        if self.bank==Some(key){return false;}
        self.bank=Some(key);
        for sound in &mut self.sounds{sound.clear();}
        true
    }
    fn get(&mut self,patch:Patch,k:usize,v:u8)->&[Pair]{
        let index=k*2+(v==2) as usize;
        if self.sounds[index].is_empty(){
            self.sounds[index]=machines::hit(patch.kit%3,k,v==2,patch.seed,patch.p);
            self.hits+=1;
        }
        &self.sounds[index]
    }
    pub(super) fn sample(&self,k:usize)->Option<&[Pair]>{self.shaped[k].as_deref()}
    pub fn invalidate(&mut self){
        self.current=false;
        self.dirty.clear();
        self.bank=None;
        self.shaped=Default::default();
    }
}

impl Mix{
    pub fn pin(&self,next:&mut Value,old:&Value){
        if old["composer"].is_object() && !next["live"]["base"].is_object(){
            next["live"]["base"]=serde_json::json!({"recipe":old["composer"],"rows":self.imported});
        }
    }

    pub(super) fn rack_drums(&mut self,score:&Value,patch:Patch){
        let t=&self.source;
        let n=t.samples() as usize;
        let mut cells=grid(score,t);
        let machine=patch.kit<3;
        let fresh=self.rack.select(patch)||!self.rack.current||self.overdub.len()!=n;
        if fresh{
            self.rack.shaped=std::array::from_fn(|i|self.kit[i].as_deref().map(|dry|shape(dry,patch)));
        }
        self.rack.current=machine;
        self.redrum=machine;
        self.overdub.resize(n,[0.;2]);
        let at=|step:usize|t.sample(step as f64/4.) as usize;
        if self.rack.onsets.is_empty(){
            self.rack.onsets=(0..cells.len()).map(at).collect();
        }
        let pages=n.div_ceil(PAGE);
        self.rack.dirty.resize(pages,false);
        self.rack.changed=0;
        if fresh || !machine{
            self.rack.changed=n;
            self.rack.dirty.fill(true);
        }else{
            for (i,row) in cells.iter().enumerate(){
                let old=self.rack.grid[i];
                if *row==old{continue;}
                let mut width=0;
                for k in 0..4{
                    if old[k]==row[k]{continue;}
                    for velocity in [row[k],old[k]]{
                        if velocity==0{continue;}
                        let voice=if self.kit[k].is_some(){self.rack.shaped[k].as_deref().unwrap()}
                            else{self.rack.get(patch,k,velocity)};
                        width=width.max(voice.len());
                    }
                }
                let a=at(i);
                let b=(a+width).min(n);
                if b>a{
                    self.rack.changed+=b-a;
                    self.rack.dirty[a/PAGE..b.div_ceil(PAGE)].fill(true);
                }
            }
        }
        if !machine{
            // Keep untouched original transients. Revoice a changed beat
            // in the printed layer alone and leave its other stems intact.
            self.rack.erase=vec![false;cells.len()];
            for (i,row) in cells.iter_mut().enumerate(){
                if self.imported.as_ref().is_some_and(|base|base[i][..3]==row[..3]){
                    *row=[0;4];continue;
                }
                self.rack.erase[i]=self.imported.is_some();
                row[3]=0;
            }
        }
        self.rack.grid=cells;
    }

    /// The cache is indexed in source time. A splice can visit any page
    /// more than once, and a long kick can start many pages before it.
    fn drum_pages(&mut self,patch:Patch,start:usize,end:usize){
        let n=self.overdub.len();
        if self.rack.dirty.is_empty() || start>=end || start>=n{return;}
        let mut tails=machines::tails(patch.kit%3,patch.p);
        for (i,sample) in self.rack.shaped.iter().enumerate(){
            if let Some(data)=sample{tails[i]=data.len();}
        }
        let tail=tails.into_iter().max().unwrap_or(0);
        for page in start/PAGE..end.min(n).div_ceil(PAGE){
            if !self.rack.dirty[page]{continue;}
            let a=page*PAGE;
            let b=(a+PAGE).min(n);
            self.overdub[a..b].fill([0.;2]);
            self.rack.rendered+=b-a;
            let first=self.rack.onsets.partition_point(|&s|s+tail<=a).saturating_sub(1);
            let stop=self.rack.onsets.partition_point(|&s|s<b);
            if !self.rack.current{
                for i in first..stop{
                    if !self.rack.erase[i]{continue;}
                    let left=self.rack.onsets[i].max(a);
                    let right=self.rack.onsets.get(i+1).copied().unwrap_or(n).min(b);
                    for j in left..right{self.overdub[j]=self.parts[0][j].map(|x|-x);}
                }
            }
            for i in first..stop{
                let onset=self.rack.onsets[i];
                let left=a.max(onset);
                for (k,v) in self.rack.grid[i].into_iter().enumerate(){
                    if v==0{continue;}
                    let custom=self.kit[k].is_some();
                    let len=tails[k];
                    if onset+len<=left{continue;}
                    let voice=if custom{self.rack.shaped[k].as_deref().unwrap()}else{self.rack.get(patch,k,v)};
                    let gain=if custom&&v==2{1.25}else{1.};
                    let right=b.min(onset+voice.len());
                    if left>=right{continue;}
                    for (dst,s) in self.overdub[left..right].iter_mut().zip(&voice[left-onset..]){
                        dst[0]+=s[0]*gain;dst[1]+=s[1]*gain;
                    }
                }
            }
            self.rack.dirty[page]=false;
        }
    }

    pub(super) fn drum_window(&mut self,patch:Patch,lane:&super::Lane,start:usize,end:usize){
        if self.rack.dirty.is_empty(){return;}
        let left=lane.spans.partition_point(|p|p[1] as usize<=start);
        for &[a,b,src] in &lane.spans[left..]{
            let (a,b,src)=(a as usize,b as usize,src as usize);
            if a>=end{break;}
            self.drum_pages(patch,src+(start.max(a)-a),src+(end.min(b)-a));
        }
    }

    pub(super) fn finish_drums(&mut self,patch:Patch){
        self.drum_pages(patch,0,self.overdub.len());
    }

    pub(super) fn live_lead(&mut self,score:&Value,patch:Patch){
        if !patch.pinned||patch.kit<3||self.rescore{return;}
        let Some(base)=&self.imported else{return};
        let now=grid(score,&self.source);
        for (i,row) in now.iter().enumerate(){
            if row[3]==base[i][3]{continue;}
            if self.keys.is_empty(){self.keys.resize(self.parts[3].len(),[0.;2]);}
            let start=self.source.sample(i as f64/4.) as usize;
            let end=(self.source.sample((i+1) as f64/4.) as usize).min(self.keys.len());
            for j in start..end{
                self.keys[j][0]-=self.parts[3][j][0];
                self.keys[j][1]-=self.parts[3][j][1];
            }
            if row[3]!=0{
                let midi=model::pitch(score,i).unwrap_or(match score["composer"]["song"].as_str(){
                    Some("phase54")=>42,Some("volta16")=>43,_=>48,
                });
                strike(&mut self.keys[start..end],midi,0.6,0.31,if row[3]==2{1.}else{0.62});
            }
        }
    }

    pub fn monitor_voice(&mut self,k:usize,v:u8,step:usize,score:&Value){
        if v==0 || !self.listening{return;}
        let patch=Patch::read(score);
        let muted=score["mute"]["drums"]==true||score["solo"].as_str().is_some_and(|name|name!="drums");
        let mut short=Vec::new();
        let data=if k==3 && patch.kit==3 && patch.pinned{
            if score["mute"]["lead"]==true||score["solo"].as_str().is_some_and(|n|n!="lead"){return;}
            short.resize(9600,[0.;2]);
            strike(&mut short,model::pitch(score,step).unwrap_or(48),0.6,0.31,0.95);
            &short[..]
        }else{
            if muted{return;}
            self.rack.select(patch);
            if self.kit[k].is_some(){self.assigned(k).unwrap()}else{self.rack.get(patch,k,v)}
        };
        let n=data.len().min(12000);
        let frames:Vec<_>=data[..n].iter().enumerate().map(|(j,p)|{
            let fade=((n-1-j) as f32/320.).min(1.);
            p.map(|x|(x*fade*17800.) as i16)
        }).collect();
        self.send_shot(frames);
    }
}
