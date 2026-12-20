//! Conservative key hints from the *source* melody. A repeated bass note
//! contributes duration, but cannot by itself establish the mode.
use serde_json::{Value,json};

const NAMES:[&str;12]=["C","C#","D","D#","E","F","F#","G","G#","A","A#","B"];

struct Candidate{
    root:usize,
    mode:&'static str,
    fit:f64,
    coverage:f64,
    third:f64,
}

impl Candidate{
    fn report(&self)->Value{
        json!({"tonic":NAMES[self.root],"mode":self.mode,"fit":self.fit,
            "scaleCoverage":self.coverage,"thirdShare":self.third})
    }
}

pub(super) fn estimate(pitches:impl Iterator<Item=u8>)->Value{
    let mut counts=[0u32;12];
    let (mut first,mut last)=(None,None);
    for pitch in pitches{
        let pc=pitch as usize%12;
        first.get_or_insert(pc);
        last=Some(pc);
        counts[pc]+=1;
    }
    let n=counts.iter().sum::<u32>();
    let mut result=json!({"status":"insufficient","basis":"source_dominant_pitch_steps",
        "tonic":null,"mode":null,"pitchClassesFromC":counts,"pitchedSteps":n,
        "candidates":[],"margin":null});
    if n<12||counts.iter().filter(|&&v|v>0).count()<5{return result;}
    let mut ranks=Vec::with_capacity(24);
    for root in 0..12{
        let share=|delta:usize|counts[(root+delta)%12] as f64/n as f64;
        for (mode,scale) in [("major",[0,2,4,5,7,9,11]),("minor",[0,2,3,5,7,8,10])]{
            let coverage=scale.into_iter().map(share).sum::<f64>();
            let third=share(scale[2]);
            // Same pitch set for relative keys. Give extra weight to
            // tonic-triad tones and phrase boundaries. Fits are not odds.
            let fit=0.62*coverage+0.16*share(0)+0.10*third+0.06*share(7)
                +0.02*u8::from(first==Some(root)) as f64+0.04*u8::from(last==Some(root)) as f64;
            ranks.push(Candidate{root,mode,fit,coverage,third});
        }
    }
    ranks.sort_by(|a,b|b.fit.total_cmp(&a.fit));
    let best=&ranks[0];
    let margin=best.fit-ranks[1].fit;
    result["candidates"]=json!([best.report(),ranks[1].report()]);
    result["margin"]=json!(margin);
    if best.coverage<0.76||best.third<0.03||margin<0.02||(counts[best.root] as f64)<0.09*n as f64{
        result["status"]=json!("ambiguous");
    }else{
        result["status"]=json!("estimated");
        result["tonic"]=json!(NAMES[best.root]);
        result["mode"]=json!(best.mode);
    }
    result
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn relative_keys_follow_the_phrase_in_all_transpositions(){
        for shift in 0..12{
            for (pitches,tonic,mode) in [
                ([60,62,64,65,67,69,71,72,72,71,69,67,65,64,62,60],0,"major"),
                ([57,60,64,69,67,65,64,62,60,62,64,65,64,59,57,57],9,"minor")]{
                let key=estimate(pitches.into_iter().map(|p|p+shift));
                assert_eq!(key["tonic"],NAMES[(tonic+shift as usize)%12]);
                assert_eq!(key["mode"],mode);
            }
        }
    }
    #[test]
    fn no_mode_without_evidence(){
        for pitches in [vec![],vec![60;64],vec![60,65,55,60].repeat(4)]{
            assert_eq!(estimate(pitches.into_iter())["status"],"insufficient");
        }
        let chromatic=estimate(48..84);
        assert_eq!(chromatic["status"],"ambiguous");
        assert!(chromatic["tonic"].is_null()&&chromatic["mode"].is_null());
    }
}
