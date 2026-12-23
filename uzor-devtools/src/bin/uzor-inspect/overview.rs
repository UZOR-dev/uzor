//! Selection is presentation only. Keep the complete ordered observations in
//! the report, including empty frames and the original first failure.
use super::*;
use std::cmp::Reverse;

const LIMIT:usize=8;
type Groups=BTreeMap<String,Vec<usize>>;

#[derive(Default)]
pub struct Selection {
    pub frames:Vec<usize>,
    pub preferred:Option<usize>,
}

fn first_frame(views:&[V],first:&V)->Option<usize>{
    if first.is_null(){return None;}
    first["frame"].as_u64().and_then(|n|usize::try_from(n).ok()).filter(|&i|i<views.len())
        .or_else(||views.iter().position(|v|v["seq"]==first["seq"] && v["step_id"]==first["step_id"]))
        .or_else(||views.iter().position(|v|v["step_id"]==first["step_id"]))
        .or_else(||views.iter().position(|v|v["seq"]==first["seq"]))
}

fn motion(v:&V)->(u64,u64,u64){
    let m=&v["motion"];
    (num(&v["pixels"]["changed"]),num(&m["a_only"])+num(&m["b_only"]),num(&m["both"]))
}

pub fn select(views:&mut [V],first:&V)->Selection{
    let mut picks=BTreeSet::new();
    let failure=first_frame(views,first);
    if let Some(i)=failure {
        picks.insert(i.saturating_sub(1));
        picks.insert(i);
    }
    // A close often causes the largest motion on both sides. Retain the
    // transition for the timeline and show the last visible state as well.
    let controls=|v:&V|v["controls"].as_object().is_some_and(|c|!c.is_empty());
    let instrumented=views.iter().any(controls);
    let peak=views.iter().map(|v|num(&v["preview"]["edges"])).max().unwrap_or(0);
    for v in views.iter_mut().filter(|v|v["preview"].is_object()){
        let visible=if instrumented{controls(v)}else{num(&v["preview"]["edges"])>peak/8};
        v["preview"]["visible"]=json!(visible);
    }
    let visible=|v:&V|v["preview"]["visible"]==true;
    let before=views.windows(2).enumerate().filter(|(_,pair)|visible(&pair[0]) && !visible(&pair[1]))
        .max_by_key(|(_,pair)|motion(&pair[1])).map(|(i,_)|i);
    let best=views.iter().enumerate().filter(|(_,v)|visible(v))
        .max_by_key(|(_,v)|motion(v)).map(|(i,_)|i);
    let peak_motion=views.iter().enumerate().max_by_key(|(_,v)|motion(v)).map(|(i,_)|i);
    picks.extend([before,best,peak_motion,views.len().checked_sub(1)].into_iter().flatten());
    Selection{frames:picks.into_iter().collect(),preferred:failure.or(before).or(best).or(peak_motion)}
}

pub fn choose(cases:&[V],groups:&Groups)->(Vec<(usize,usize)>,Groups){
    let mut group_of=vec![0;cases.len()];
    for (group,indices) in groups.values().enumerate(){
        for &i in indices{group_of[i]=group;}
    }
    let mut visual=Groups::new();
    let mut candidates=Vec::new();
    for (i,c) in cases.iter().enumerate(){
        for frame in rows(&c["selected"]){
            let j=num(frame) as usize;
            let v=&c["views"][j];
            let Some(state)=v["preview"]["state"].as_str() else {continue};
            let preferred=c["preferred"]==j;
            let first=preferred && !c["first"].is_null();
            if preferred{visual.entry(state.to_string()).or_default().push(i);}
            candidates.push((i,j,state,first,preferred,v["preview"]["visible"]==true));
        }
    }

    // One row per distinct case before repeating any case. Balance defect
    // groups, then fill the largest gap in the ordered series. Never let a
    // repeated screenshot hide the first occurrence of a distinct defect.
    let mut chosen:Vec<(usize,usize)>=Vec::new();
    let mut seen=BTreeSet::new();
    let mut counts=vec![0;groups.len()];
    let any_visible=candidates.iter().any(|c|c.5);
    while chosen.len()<LIMIT {
        let next=candidates.iter().filter(|&&(i,j,state,first,_,visible)|{
            !chosen.contains(&(i,j)) && ((first && counts[group_of[i]]==0)
                || (!seen.contains(state) && (visible || !any_visible)))
        }).max_by_key(|&&(i,j,_,first,preferred,_)|{
            let gap=chosen.iter().map(|(k,_)|i.abs_diff(*k)).min().unwrap_or(usize::MAX);
            (gap>0,Reverse(counts[group_of[i]]),first,cases[i]["status"]!="pass",preferred,gap,Reverse(i),Reverse(j))
        });
        let Some(&(i,j,state,_,_,_))=next else {break};
        seen.insert(state);
        counts[group_of[i]]+=1;
        chosen.push((i,j));
    }
    chosen.sort_unstable();
    (chosen,visual)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(i:usize,state:&str,visible:bool,moved:usize)->V{
        json!({"seq":i,"step_id":format!("s{i}"),"action":"input","target":"common",
            "preview":{"state":state,"edges":if visible{120}else{2}},
            "controls":if visible{json!({"field":{}})}else{json!({})},"motion":{"both":moved}})
    }

    fn case(mut views:Vec<V>,first:V)->V{
        let picks=select(&mut views,&first);
        json!({"status":if first.is_null(){"pass"}else{"fail"},"first":first,
            "views":views,"preferred":picks.preferred,"selected":picks.frames})
    }

    #[test]
    fn four_distinct_dialogs_survive_identical_actions_and_empty_closes(){
        let cases:Vec<_>=(0..4).map(|i|case(vec![
            view(0,"empty",false,0),view(1,&format!("dialog-{i}"),true,1),
            view(2,"empty",false,20_000)],V::Null)).collect();
        let (chosen,visual)=choose(&cases,&Groups::from([("pass||".into(),vec![0,1,2,3])]));
        assert_eq!(chosen,[(0,1),(1,1),(2,1),(3,1)]);
        assert_eq!(visual.len(),4);
        for c in cases {assert_eq!(c["selected"],json!([1,2]));assert_eq!(c["preferred"],1);}
    }

    #[test]
    fn cover_the_whole_series_before_repeating_cases_in_one_group(){
        let cases:Vec<_>=(0..39).map(|i|case(vec![
            view(0,&format!("initial-{i}"),true,0),view(1,&format!("change-{i}"),true,70),
            view(2,&format!("end-{i}"),true,1),view(3,"close",false,90)],V::Null)).collect();
        let groups=Groups::from([("pass||".into(),(0..39).collect())]);
        let (chosen,_)=choose(&cases,&groups);
        assert_eq!(chosen.len(),LIMIT);
        assert_eq!(chosen.first(),Some(&(0,2)));
        assert_eq!(chosen.last(),Some(&(38,2)));
        assert!(chosen.windows(2).all(|p|p[0].0<p[1].0 && p[1].0-p[0].0<=10));
        assert_eq!(chosen,choose(&cases,&groups).0);
    }

    #[test]
    fn late_first_failure_is_pinned_even_on_a_blank_or_repeated_frame(){
        let mut cases:Vec<_>=(0..135).map(|i|case(vec![view(0,&i.to_string(),true,0)],V::Null)).collect();
        for field in ["state","route"]{
            cases.push(case(vec![view(0,"before",true,0),view(1,"blank",false,0),view(2,"blank",false,0)],
                json!({"field":field,"frame":1,"seq":1,"step_id":"s1"})));
        }
        let groups=Groups::from([("pass||".into(),(0..135).collect()),("fail|state|".into(),vec![135]),
            ("fail|route|".into(),vec![136])]);
        let (chosen,_)=choose(&cases,&groups);
        assert!(chosen.contains(&(135,1)) && chosen.contains(&(136,1)));
        assert_eq!(cases[135]["preferred"],1);
        assert_eq!(cases[135]["selected"],json!([0,1,2]));
        assert!(chosen.windows(2).all(|p|p[0]<p[1]));
    }

    #[test]
    fn raster_only_and_terminal_only_evidence_remain_usable(){
        let mut active=view(0,"content",true,0);
        active["controls"]=json!({});
        let screenshot=case(vec![active,view(1,"close",false,200)],V::Null);
        let text=case(vec![json!({"cells":{"changed":0}})],V::Null);
        assert_eq!(screenshot["preferred"],0);
        assert_eq!(text["selected"],json!([0]));
        let groups=Groups::from([("pass||".into(),vec![0,1])]);
        assert_eq!(choose(&[screenshot,text],&groups).0,[(0,0)]);
    }
}
