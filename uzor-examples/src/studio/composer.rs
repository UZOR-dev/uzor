//! Source synthesis is shared by the native launcher, score reload, live
//! controls and WebAssembly. A recipe owns the dry source clock only.
//! The arrangement, stage, overrides and automation survive every rebuild.
use super::{CHANNELS, TRACKS, Studio, model, sound, extract, err, save};
use serde_json::{Value,json};
use std::path::Path;
use uzor_framework::production::{Timeline,RATE};
mod dsp;
mod phase;
mod volta;
mod volt;
pub(super) mod onair;
mod rally;
mod cuts;
mod venues;
mod miniatures;
const STUDIES:[&str;104]=[
    "S002","S003","S004","S005","S006","S007","S008","S009","S010","S011","S012","S013","S014",
    "S015","S016","S017","S018","S019","S020","S021","S022","S023","S024","S025","S026","S027",
    "S028","S029","S030","S031","S032","S034","S035","S036","S037","S038","S039","S040","S041",
    "S042","S043","S044","S045","S046","S047","S048","S049","S050","S052","S053","S054","S055",
    "S056","S057","S058","S059","S060","S061","S062","S063","S064","S065","S066","S067","S068",
    "S069","S070","S071","S072","S073","S074","S075","S076","S078","S079","S080","S081","S082",
    "S083","S084","S085","S086","S087","S088","S089","S090","S091","S092","S093","S094","S095",
    "S096","S097","S098","S099","S100","S102","S104","S105","S106","S107","S108","S109","S110",
];

pub(super) const PARAMS: [&str; 2] = ["tone", "drive"];
pub(super) type Parts = [Vec<[f32;2]>;5];

// An empty grid selects the written arrangement on the initial print.
// Later renders read the same velocities as the visible step sequencer.
#[derive(Default)]
struct Grid(Vec<[u8;4]>);

impl Grid {
    fn read(score:&Value,time:&Timeline)->Self{
        let rows=(0..time.beats*4)
            .take_while(|i|time.sample(*i as f64/4.)<dsp::N as u32)
            .map(|i|{
                let shot=model::Shot::at(score,time,time.frame(i as f64/4.));
                shot.cells.map(|row|b".xX"[row[i as usize%16] as usize])
            }).collect();
        Self(rows)
    }

    fn hit(&self,i:usize,lane:usize,written:u8)->u8{
        self.0.get(i).map_or(written,|row|row[lane])
    }

    fn note(&self,i:usize,token:&str)->u8{
        self.hit(i,3,if token=="."{b'.'}else if token.starts_with('+'){b'X'}else{b'x'})
    }

    fn row(&self,bar:usize,lane:usize,written:&str)->String{
        written.bytes().enumerate().map(|(i,b)|self.hit(bar*16+i,lane,b) as char).collect()
    }
}

#[derive(Clone, Copy)]
struct Song {
    id: &'static str,
    title: &'static str,
    bpm: u32,
    bars: u32,
    samples: usize,
    seed: u32,
    stage: &'static str,
    synth: Option<fn(u64,f64,f64,Grid)->(Parts,Value)>,
}

const SONGS: [Song;14] = [
    Song{id:"blue",title:"AFTER FIVE",bpm:144,bars:6,samples:cuts::N,seed:1051144,
        stage:include_str!("presets/venues/blue.json"),synth:Some(venues::blue)},
    Song{id:"dust",title:"NIGHT SHIFT",bpm:96,bars:4,samples:cuts::N,seed:100196,
        stage:include_str!("presets/venues/dust.json"),synth:Some(venues::dust)},
    Song{id:"spring",title:"SPIN CYCLE",bpm:144,bars:6,samples:cuts::N,seed:1101144,
        stage:include_str!("presets/venues/spring.json"),synth:Some(venues::spring)},
    Song{id:"cinder",title:"HOT FORGE",bpm:168,bars:7,samples:cuts::N,seed:1077168,
        stage:include_str!("presets/venues/cinder.json"),synth:Some(venues::cinder)},
    Song{id:"nod",title:"SOUND CHECK",bpm:120,bars:5,samples:cuts::N,seed:1103120,
        stage:include_str!("presets/venues/nod.json"),synth:Some(venues::nod)},
    Song{id:"glass",title:"DEEP CLICK",bpm:120,bars:5,samples:cuts::N,seed:1033120,
        stage:include_str!("presets/venues/glass.json"),synth:Some(venues::glass)},
    Song{id:"onair",title:"PIT RADIO",bpm:174,bars:11,samples:onair::N,seed:840174,
        stage:include_str!("presets/venues/onair.json"),synth:Some(onair::compose)},
    Song{id:"volt",title:"VOLT RUN",bpm:174,bars:6,samples:volt::N,seed:840174,
        stage:include_str!("presets/venues/volt.json"),synth:Some(volt::compose)},
    Song{id:"phase54",title:"PHASE 54",bpm:135,bars:14,samples:dsp::N,seed:540135,
        stage:include_str!("presets/acid/phase54.stage.json"),synth:Some(phase::compose)},
    Song{id:"volta16",title:"VOLTA 16",bpm:160,bars:16,samples:dsp::N,seed:126160,
        stage:include_str!("presets/acid/volta16.stage.json"),synth:Some(volta::compose)},
    Song{id:"rally",title:"APEX 50",bpm:125,bars:13,samples:dsp::N,seed:125050,
        stage:include_str!("presets/acid/rally.stage.json"),synth:Some(rally::compose)},
    Song{id:"relay",title:"ORBITAL CALL",bpm:168,bars:7,samples:cuts::N,seed:7250168,
        stage:include_str!("presets/cuts/relay.json"),synth:Some(cuts::relay)},
    Song{id:"stamp",title:"JUST ONE CLAP",bpm:144,bars:6,samples:cuts::N,seed:240144,
        stage:include_str!("presets/cuts/stamp.json"),synth:Some(cuts::stamp)},
    Song{id:"tide",title:"LOW WATER",bpm:96,bars:4,samples:cuts::N,seed:160096,
        stage:include_str!("presets/cuts/tide.json"),synth:Some(cuts::tide)},
];

fn song(name:&str)->Result<Song,String>{
    if let Some(s)=SONGS.iter().find(|s|s.id==name){return Ok(*s);}
    let id=if name=="delivery"{"delivery"}else{
        *STUDIES.iter().find(|s|**s==name).ok_or("unknown Studio composition")?
    };
    let k=study_number(id);
    let (bpm,bars)=miniatures::tempo(k);
    let samples=Timeline::new(30,bpm,bars,&[])?.samples() as usize;
    Ok(Song{id,title:miniatures::description(k),bpm,bars,samples,seed:51439+k,stage:"",synth:None})
}

fn study_number(name:&str)->u32{
    if name=="delivery"{26}else{name.trim_start_matches('S').parse().unwrap_or(0)}
}

fn defaults(s:Song)->Value{
    json!({"engine":1,"song":s.id,"seed":s.seed,"tone":1.0,"drive":1.0})
}

fn settings(s:Song,v:&Value)->Result<(u32,f64,f64),String>{
    if v["engine"]!=1 || v["song"]!=s.id{return Err("unsupported composer recipe".into());}
    let seed=v["seed"].as_u64().and_then(|n|u32::try_from(n).ok()).ok_or("seed must be an unsigned 32-bit integer")?;
    let read=|k:&str|v[k].as_f64().filter(|n|(0.5..=1.6).contains(n)).ok_or("expected tone and drive in 0.5..1.6");
    Ok((seed,read("tone")?,read("drive")?))
}

pub(super) fn revise(score:&mut Value,update:Option<&Value>)->Result<(),String>{
    let s=song(score["composer"]["song"].as_str().ok_or("no composition source")?)?;
    let mut recipe=score["composer"].clone();
    if let Some(changes)=update{
        let map=changes.as_object().filter(|m|!m.is_empty()).ok_or("expected composer controls")?;
        for (k,v) in map{
            if !matches!(k.as_str(),"seed"|"tone"|"drive"){return Err("unknown composer control".into());}
            recipe[k]=v.clone();
        }
    }else{recipe=defaults(s);}
    settings(s,&recipe)?;
    score["composer"]=recipe;
    Ok(())
}

pub(super) struct Program {
    pub parts:Parts,
    pub source:Value,
    pattern:Value,
}

fn render(s:Song,recipe:&Value,grid:Grid)->Result<Program,String>{
    let (seed,tone,drive)=settings(s,recipe)?;
    let (mut parts,mut pattern)=match s.synth{
        Some(f)=>f(seed as u64,tone,drive,grid),
        None=>miniatures::synth(study_number(s.id),seed as u64,tone,drive,grid),
    };
    let time=Timeline::new(30,s.bpm,s.bars,&[])?;
    let end=s.samples;
    if (time.samples() as usize)<end{return Err("short composition clock".into());}
    for lane in &mut parts{
        if lane.len()!=end || lane.iter().flatten().any(|v|!v.is_finite()||v.abs()>32.){
            return Err("invalid generator output".into());
        }
        lane.resize(time.samples() as usize,[0.;2]);
    }
    let bars=model::list(&pattern["bars"]);
    if bars.len()!=s.bars as usize{return Err("wrong phrase count".into());}
    let mut program=json!({});
    let mut events=vec![];
    let mut steps=vec![];
    let mut attacks=vec![];
    let mut notes=vec![None;s.bars as usize*16];
    for note in model::list(&pattern["events"]){
        let Some(at)=note["sample"].as_u64().filter(|x|*x<end as u64) else{continue};
        if note["type"]=="acid" || note["type"]=="hook"{
            let bar=note["bar"].as_u64().filter(|b|*b>0&&*b<=s.bars as u64).ok_or("invalid note bar")?;
            let k=note["step"].as_u64().filter(|i|*i<16).ok_or("invalid note step")?;
            notes[((bar-1)*16+k) as usize]=note["midi"].as_u64().filter(|m|*m<=127);
        }
        if !matches!(note["type"].as_str(),Some("cue"|"fx"|"automation")){attacks.push(at);}
    }
    attacks.sort_unstable();
    attacks.dedup();
    for (bar,row) in bars.iter().enumerate(){
        let mut cells=[[0u8;16];4];
        for (k,key) in TRACKS.iter().enumerate(){
            let mask=format!("mask({})",row[key].as_str().ok_or("missing generator row")?);
            cells[k]=uzor_framework::production::pattern(&mask)?;
            if bar==0{program[*key]=json!(mask);}
            else{events.push(json!({"beat":4*bar,"action":"pattern","key":key,"value":mask}));}
        }
        for j in 0..16{
            let index=bar*16+j;
            let a=time.sample(index as f64/4.) as usize;
            let b=(time.sample((index+1) as f64/4.) as usize).min(end);
            if b<=a{continue;}
            let levels=parts.each_ref().map(|lane|{
                let energy:f64=lane[a..b].iter().flatten().map(|x|(*x as f64).powi(2)).sum();
                (energy/((b-a)*2) as f64).sqrt() as f32
            });
            steps.push(json!({"sample":a,"pitch":notes[index],"levels":levels,"velocity":cells.map(|row|row[j])}));
        }
    }
    let stage:Value=if s.synth.is_none(){
        let n=s.bars*4;
        let cuts=if s.id=="delivery"{vec![0,n/4,3*n/4,n]}else{vec![0,n/2,n]};
        let shots=cuts.windows(2).enumerate().map(|(i,pair)|json!({
            "id":format!("take{i}"),"box":[0,0,1,1],"beats":pair,"feed":"desk/studies",
            "caption":if s.id=="delivery"{["Cab","Launch","Landing"][i]}else{["Subject","Response"][i]}
        })).collect::<Vec<_>>();
        json!({"paper":"#101013","brief":{"batch":s.id,"styles":[s.id],"route":"study"},"children":shots})
    }else{serde_json::from_str(s.stage).map_err(err)?};
    let mut source=json!({"version":1,"title":s.title,"composer":recipe,"bpm":s.bpm,"bars":s.bars,"fps":30,
        "rowLabels":["KICK","CLAP","HAT",if matches!(s.id,"phase54"|"volta16"|"volt"){"ACID"}else{"HOOK"}],
        "desk":{"ripple":true,"start":"desk/composer","channel":3,"voice":3},
        "performance":{"program":program,"events":events,"objects":[]},
        "transcription":{"method":"authored","rate":RATE,"sourceSamples":end,"steps":steps,"attacks":attacks},
        "stage":stage});
    if let Some(brief)=source["stage"].get("brief").cloned(){
        source["director"]=brief;
        source["desk"]["start"]=json!("desk/director");
        source["desk"]["voice"]=json!(1);
        source["live"]=json!({"orbit":0.44,"energy":0.61,"comp":"bypass"});
    }
    if s.id=="onair"{
        source["desk"]["start"]=json!("desk/air");
        source["slalom"]=json!(true);
        source["air"]=json!({"cuts":[],"notes":[]});
    }
    if s.id=="volt"{
        source["desk"]["start"]=json!("desk/ride");
        source["slalom"]=json!(true);
    }
    if end!=time.samples() as usize{source["durationSamples"]=json!(end);}
    let meta=json!({"seed":seed,"title":s.title,"bpm":s.bpm,"fps":30,"signature":[4,4],
        "rate":RATE,"samples":time.samples(),"durationSamples":end,"seconds":end as f64/RATE as f64,
        "frames":time.frames,"durationFrames":end.div_ceil(time.hop() as usize),"stems":CHANNELS,"composer":recipe});
    pattern.as_object_mut().ok_or("invalid event log")?.extend(meta.as_object().unwrap().clone());
    Ok(Program{parts,source,pattern})
}

pub(super) fn load(score:&mut Value)->Result<Option<Program>,String>{
    let Some(recipe)=score.get("composer") else{return Ok(None)};
    let s=song(recipe["song"].as_str().ok_or("missing composition name")?)?;
    if score["fps"]!=30||score["bars"]!=s.bars||score["bpm"]!=s.bpm||
        !model::list(&score["anchors"]).is_empty()||score.get("music").is_some(){
        return Err("recipe requires its authored source clock".into());
    }
    let time=model::source_clock(score)?;
    settings(s,recipe)?;
    let result=if let Some(base)=score["live"].get("base"){
        // A live edit keeps the source print addressable. Reopen using its
        // original oscillator settings and grid, then apply the live layer.
        let rows:Vec<[u8;4]>=serde_json::from_value(base["rows"].clone()).map_err(err)?;
        if rows.len()!=time.beats as usize*4||rows.iter().flatten().any(|&v|v>2){
            return Err("invalid live source grid".into());
        }
        let grid=Grid(rows.into_iter().map(|row|row.map(|v|b".xX"[v as usize])).collect());
        render(s,&base["recipe"],grid)?
    }else{
        let grid=Grid::read(score,&time);
        let mut program=render(s,recipe,grid)?;
        program.source["performance"]=score["performance"].clone();
        program
    };
    score["transcription"]=result.source["transcription"].clone();
    Ok(Some(result))
}

impl Studio {
    // Locate discontinuous camera changes on the actual source clock.
    // Continuous moves stay in one editable shot. No frame decoding here.
    fn stage_plan(&mut self)->Result<Value,String>{
        let mut cuts:Vec<(u32,String)>=vec![];
        let mut previous=None;
        for f in 0..self.time.frames{
            self.seek(f)?;
            let info=super::instruments::mechanism(self);
            let lens=[&info["eye"],&info["target"]].into_iter()
                .flat_map(|v|model::list(v).iter()).chain([&info["focal"]])
                .map(|v|v.as_f64().unwrap_or_default()).collect::<Vec<_>>();
            let jump=previous.as_ref().is_some_and(|p:&Vec<f64>|{
                p.iter().zip(&lens).map(|(a,b)|(a-b).powi(2)).sum::<f64>()>0.38
            });
            if f==0 || jump&&cuts.len()<32&&cuts.last().is_some_and(|cut|cut.0+2<=f){
                let label=info["controls"][0]["name"].as_str().unwrap_or("View").to_owned();
                cuts.push((f,label));
            }
            previous=Some(lens);
        }
        self.seek(0)?;
        let rows=cuts.iter().enumerate().map(|(i,(frame,label))|{
            let first=self.time.beat(*frame);
            let end=cuts.get(i+1).map_or(self.time.beat(self.time.frames),|z|self.time.beat(z.0));
            json!({"id":format!("take{i}"),"box":[0,0,1,1],"beats":[first,end],"feed":"desk/studies","caption":label})
        }).collect::<Vec<_>>();
        let mut stage=self.score["stage"].clone();
        stage["children"]=json!(rows);
        Ok(stage)
    }
    /// One renderer, small proof strips. A score remains editable without its proofs.
    pub fn studies(out:&Path,names:Vec<String>)->Result<(),String>{
        let names=if names.is_empty(){STUDIES.iter().map(|s|s.to_string()).collect()}else{names};
        let songs=names.iter().map(|id|song(id)).collect::<Result<Vec<_>,_>>()?;
        if songs.iter().any(|s|s.synth.is_some()){return Err("expected short study IDs".into());}
        std::fs::create_dir(out).map_err(err)?;
        for s in songs{
            let dir=out.join(s.id);
            std::fs::create_dir(&dir).map_err(err)?;
            let spec=defaults(s);
            let program=render(s,&spec,Grid::default())?;
            let write=|file:&str,v:&Value|save(dir.join(file),&serde_json::to_vec(v).map_err(err)?);
            write("pattern.json",&program.pattern)?;
            let mut page=Self::from_score(program.source,None,None,None,true)?;
            page.score["stage"]=page.stage_plan()?;
            page.deck=super::deck::Deck::load(&page.score)?;
            write("score.json",&page.score)?;
            page.feed("stage",false)?;
            save(dir.join("preview.wav"),&page.mix.wave(0,s.samples))?;
            let mut shots=vec![];
            let mut strip=Vec::with_capacity(6*480*270*4);
            for percent in [4,21,36,55,72,90]{
                page.seek(page.time.frames*percent/100)?;
                let (mut map,info)=page.painted(false)?;
                let (w,h)=(map.width() as usize,map.height() as usize);
                uzor_framework::offscreen::unpremultiply(map.pixels_mut());
                let bytes=map.pixels();
                for y in 0..270{
                    for x in 0..480{
                        let p=(((2*y+1)*h/540)*w+(2*x+1)*w/960)*4;
                        strip.extend_from_slice(&bytes[p..p+4]);
                    }
                }
                let scene=super::stagecraft::report(&page);
                shots.push(json!({"frame":page.frame,"sample":page.sample(),"controls":info["targets"],
                    "meters":info["meters"],"render":scene["renderer"],"scene":scene["mechanism"]}));
            }
            save(dir.join("strip.rgba"),&strip)?;
            write("receipt.json",&json!({"song":s.id,"frames":page.time.frames,"samples":s.samples,
                "bpm":s.bpm,"bars":s.bars,"width":480,"height":270,"cuts":super::direction::report(&page)["shots"],"shots":shots}))?;
            println!("{}",s.id);
        }
        Ok(())
    }

    /// Write a self-contained Rust score and an independently editable frozen take.
    pub fn compose(out:&Path,id:&str,seed:Option<u32>,tone:f64,drive:f64)->Result<(),String>{
        if out.exists(){return Err("composition needs a new directory".into());}
        let s=song(id)?;
        let mut spec=defaults(s);
        if let Some(n)=seed{spec["seed"]=json!(n);}
        spec["tone"]=json!(tone);
        spec["drive"]=json!(drive);
        let program=render(s,&spec,Grid::default())?;
        let mut score=program.source.clone();
        if s.synth.is_none(){
            score["stage"]=Self::from_score(score.clone(),None,None,None,true)?.stage_plan()?;
        }
        let clock=model::clock(&score)?;
        super::deck::Deck::load(&score)?;
        let n=model::source_clock(&score)?.samples();
        let frozen=out.join("Parts");
        std::fs::create_dir(out).map_err(err)?;
        std::fs::create_dir(&frozen).map_err(err)?;
        let write=|p:&Path,file:&str,v:&Value|save(p.join(file),&serde_json::to_vec_pretty(v).map_err(err)?);
        let mut dry=score.clone();
        dry.as_object_mut().unwrap().remove("composer");
        dry["desk"]["start"]=json!("desk/analysis");
        for (k,lane) in CHANNELS.iter().zip(&program.parts){
            extract::part(&frozen,k,lane,n)?;
        }
        write(&frozen,"score.json",&dry)?;
        write(out,"pattern.json",&program.pattern)?;
        let mix=sound::Mix::from_parts(&score,&clock,None,Some(program))?;
        save(out.join("preview.wav"),&mix.wave(0,s.samples))?;
        write(out,"score.json",&score)?;
        println!("{}",json!({"composer":spec,"title":s.title,"samples":s.samples,"frames":clock.frames,
            "bpm":s.bpm,"steps":model::list(&score["transcription"]["steps"]).len()}));
        Ok(())
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn recipe_controls_reject_unknown_keys_and_invalid_values_atomically(){
        let mut score=json!({"composer":defaults(SONGS[0])});
        let before=score.clone();
        for bad in [json!({"seed":-1}),json!({"tone":1.8}),json!({"drive":false}),
            json!({"seed":0,"song":"other"}),json!({"seed":4294967296u64})]{
            assert!(revise(&mut score,Some(&bad)).is_err());
            assert_eq!(score,before);
        }
        revise(&mut score,Some(&json!({"tone":0.83,"seed":0}))).unwrap();
        assert_eq!(score["composer"]["tone"],0.83);
        revise(&mut score,None).unwrap();
        assert_eq!(score,before);
    }

    #[test]
    fn changing_an_earlier_column_rewrites_only_the_current_bar(){
        let mut score=json!({"version":1,"bars":13,"fps":30,"bpm":125,"composer":defaults(SONGS[2]),
            "performance":{"program":{"kick":"every(4)|accent(4)"},"events":[
                {"beat":4,"action":"pattern","key":"kick","value":"every(4)|accent(4)"},
                {"beat":8,"action":"pattern","key":"kick","value":"every(4)|accent(4)"}
            ]}});
        let t=model::source_clock(&score).unwrap();
        let before=Grid::read(&score,&t);
        assert_eq!(before.0.len(),200);
        let frame=t.frame(6.5);
        model::write(&mut score,&t,frame,"pattern",Some("kick"),json!("mask(....X...X...X...)"));
        model::write(&mut score,&t,frame,"pattern",Some("bell"),json!("mask(.Xx.............)"));
        let after=Grid::read(&score,&t);
        assert_eq!(after.row(1,0,"................"),"....X...X...X...");
        assert_eq!(after.note(16,"+7~"),b'.');
        assert_eq!(after.note(17,"."),b'X');
        assert_eq!(after.note(18,"+7"),b'x');
        for i in 0..200{
            if i!=16{assert_eq!(before.0[i][0],after.0[i][0]);}
        }
        assert_eq!(before.0[16][0],b'X');
    }

    #[test]
    fn slalom_records_real_stage_inputs_and_changes_only_the_spatial_stems(){
        let song=song("volt").unwrap();
        let music=render(song,&defaults(song),Grid::default()).unwrap();
        let mut page=Studio::from_score(music.source,None,None,None,true).unwrap();
        page.feed("stage",false).unwrap();
        let track=|p:&Studio,k|p.mix.track(&p.score,&p.time,k,0,p.time.samples() as usize);
        let before=track(&page,3);
        let kit=track(&page,0);
        let cmd=json!({"revision":0,"feed":"stage","id":"studio/ride/right"});
        page.command(&cmd).unwrap();
        assert!(page.command(&cmd).is_err());
        page.seek(60).unwrap();
        assert_eq!(super::super::ride::telemetry(&page)["gates"][0]["status"],"miss");
        let lead=track(&page,3);
        assert!(before!=lead);
        assert!(kit==track(&page,0));
        let copy=Studio::from_score(page.score.clone(),None,None,None,true).unwrap();
        assert!(lead==track(&copy,3));
    }

    #[test]
    fn all_authored_clocks_cover_the_end_and_stage_names_resolve(){
        for s in SONGS{
            let t=Timeline::new(30,s.bpm,s.bars,&[]).unwrap();
            assert!(t.samples()>=s.samples as u32);
            assert_eq!(t.sample(s.bpm as f64*s.samples as f64/(60.*dsp::SR)),s.samples as u32);
            let stage:Value=serde_json::from_str(s.stage).unwrap();
            super::super::deck::Deck::load(&json!({"stage":stage})).unwrap();
        }
    }
}
