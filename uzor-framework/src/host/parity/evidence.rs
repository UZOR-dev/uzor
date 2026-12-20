//! Behavioral comparison is independent of both visualizations.
use super::{Lab, Target, field, offscreen};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn validate(v: &Value) -> Result<(), String> {
    for k in ["window","route.target","route.widget","route.layer","route.consumed","route.blocker",
              "route.capture","interaction.hover","interaction.press","interaction.focus",
              "interaction.capture","interaction.cursor","interaction.overlays","interaction.scroll",
              "interaction.bounds","state","effects.counts","effects.items"] {
        if field(v, k).is_none() { return Err(format!("missing evidence {k}")); }
    }
    if !v["state"].is_object() || !v["effects"]["items"].is_array() || !v["effects"]["counts"].is_object()
        || !v["interaction"]["bounds"].is_array() || !v["interaction"]["overlays"].is_array()
        || !v["route"]["consumed"].is_boolean() || v["route"]["result"] == "unresolved" {
        return Err("unsupported or unresolved observation".into());
    }
    if v["truncated"] == true || v["missing"].as_array().is_some_and(|v| !v.is_empty()) {
        return Err("guest reported incomplete evidence".into());
    }
    Ok(())
}

pub(super) fn difference(a: &Value, b: &Value, step: &Value,
                         last: bool, seq: usize, input: &Value) -> Result<Value, String> {
    let id = &step["id"];
    let expect = step["expect"].as_object();
    let mut keys: Vec<String> = ["route.target", "route.layer", "route.blocker", "route.consumed",
        "route.capture","interaction.capture","interaction.press","interaction.focus","interaction.hover",
        "interaction.overlays","interaction.scroll"].iter().map(|k| k.to_string()).collect();
    for key in ["interaction.cursor_icon","interaction.cursor_pressed"] {
        if field(a,key).is_some() || field(b,key).is_some() { keys.push(key.into()); }
    }
    for path in ["state", "effects.counts"] {
        let names = [a,b].into_iter().filter_map(|v| field(v, path)?.as_object())
            .flat_map(|m| m.keys()).collect::<BTreeSet<_>>();
        keys.extend(names.into_iter().map(|k| format!("{path}.{k}")));
    }
    keys.push("effects.items".into());
    if let Some(e) = expect.filter(|_| last) { keys.extend(e.keys().cloned()); }
    for k in keys {
        let (Some(left), Some(right)) = (field(a,&k),field(b,&k)) else {
            return Err(format!("{id} missing comparison field {k}"));
        };
        let expected = expect.and_then(|m| m.get(&k));
        if left != right || (last && expected.is_some_and(|v| v != left || v != right)) {
            return Ok(json!({"step_id":id,"seq":seq,"field":k,"a":left,"b":right,
                "expected":expected,"has_expectation":expected.is_some(),"input":input,
                "step_expectations":step["expect"],
                "observations":{"a":a,"b":b}}));
        }
    }
    Ok(Value::Null)
}

fn samples(w: f64, h: f64, targets: &[Target]) -> Result<BTreeSet<(i32,i32)>,String> {
    // Fixed-point set merges coincident edges without float ordering ambiguity.
    let mut points = BTreeSet::new();
    let mut add = |x: f64, y: f64| {
        if x >= 0. && x < w && y >= 0. && y < h {
            points.insert(((x*16.).round() as i32,(y*16.).round() as i32));
        }
    };
    let stride = ((w*h/2048.).sqrt().ceil() as usize).max(12);
    for y in (0..h.ceil() as usize).step_by(stride) {
        for x in (0..w.ceil() as usize).step_by(stride) { add(x as f64 + 0.5,y as f64 + 0.5); }
    }
    if targets.len() > 256 { return Err("target sample budget exceeded".into()); }
    for t in targets {
        let [l,top,width,height] = t.clipped;
        let (r,b) = (l+width, top+height);
        add(l+width/2.,top+height/2.);
        for d in [-0.5, 0., 0.5] {
            for x in [l,r] {
                for y in [top,b,top+height/2.] { add(x+d,y); add(x+d,y+d); }
            }
            for y in [top,b] {
                add(l+width/2.,y+d);
                for other in targets {
                    let [ox,oy,ow,oh] = other.clipped;
                    if y >= oy && y <= oy+oh {
                        for x in [ox,ox+ow] {
                            if x >= l && x <= r { add(x+d,y+d); add(x-d,y+d); }
                        }
                    }
                }
            }
        }
    }
    if points.len() > 16384 { return Err("truncated hit map".into()); }
    Ok(points)
}

impl Lab {
    fn hit_map(&mut self, targets: &[Target]) -> Result<Value,String> {
        let (w,h) = (self.width as f64/self.dpr, self.height as f64/self.dpr);
        let mut pairs = BTreeMap::<String,usize>::new();
        let mut examples = Vec::new();
        let points = samples(w,h,targets)?;
        let mut changed = 0;
        let mut unresolved = 0;
        let mut kinds = BTreeMap::new();
        let mut map = [21,29,47,255].repeat((self.width*self.height) as usize);
        for kind in ["click","hover","wheel","drag"] {
            let before = changed;
            for &(ix,iy) in &points {
                let (x,y) = (ix as f64/16.,iy as f64/16.);
                let a = self.pair[0].probe(x,y,kind);
                let b = self.pair[1].probe(x,y,kind);
                if [&a,&b].iter().any(|v| v["result"]=="unresolved" || v.get("target").is_none()) {
                    unresolved += 1;
                    continue;
                }
                let different = ["target","blocker","layer","capture","consumed","result"].iter().any(|k| a[k]!=b[k]);
                if different {
                    changed += 1;
                    *pairs.entry(format!("{} -> {}",a["target"],b["target"])).or_default() += 1;
                    if examples.len() < 12 {
                        examples.push(json!({"x":x,"y":y,"kind":kind,"a":a,"b":b}));
                    }
                }
                if kind != "click" && !different { continue; }
                let (px,py) = ((x*self.dpr) as u32,(y*self.dpr) as u32);
                let radius = if different { (3.*self.dpr).ceil() as u32 } else { 0 };
                for row in py.saturating_sub(radius)..=(py+radius).min(self.height-1) {
                    for col in px.saturating_sub(radius)..=(px+radius).min(self.width-1) {
                        let j = ((row*self.width+col)*4) as usize;
                        if map[j] != 255 {
                            let rgb = if different { [255,104,75] } else { [83,125,149] };
                            map[j..j+3].copy_from_slice(&rgb);
                        }
                    }
                }
            }
            kinds.insert(kind,changed-before);
        }
        self.frames[2] = map;
        Ok(json!({"sampled":points.len()*4,"changed":changed,"by_kind":kinds,
            "pairs":pairs,"examples":examples,"unresolved":unresolved}))
    }

    pub(super) fn capture(&mut self, report: &mut Value) -> Result<(),String> {
        let before = [self.pair[0].observe(),self.pair[1].observe()];
        let mut targets = vec![];
        let mut ids = Vec::new();
        for (i,key) in ["a","b"].iter().enumerate() {
            validate(&before[i])?;
            report[*key] = before[i].clone();
            targets.extend(self.pair[i].targets());
            let frame = offscreen::render(self.width,self.height,self.dpr,[0;4],|ctx| {
                ctx.scale(self.dpr,self.dpr);
                self.pair[i].paint(ctx);
            })?;
            let rgba = offscreen::straight_rgba(&frame);
            let hash = rgba.iter().fold(0xcbf29ce484222325u64,|acc,&b| (acc ^ b as u64).wrapping_mul(0x100000001b3));
            ids.push(format!("{hash:016x}"));
            self.frames[i] = rgba;
        }
        report["hits"] = self.hit_map(&targets)?;
        let mut heat = Vec::with_capacity(self.frames[0].len());
        let mut count = 0;
        let mut max = 0;
        for (a,b) in self.frames[0].chunks_exact(4).zip(self.frames[1].chunks_exact(4)) {
            let d = a.iter().zip(b).map(|(x,y)| x.abs_diff(*y)).max().unwrap_or(0);
            if d > 0 { count += 1; }
            max = max.max(d);
            heat.extend_from_slice(&if d==0 { [12,22,44,255] } else { [255,200-d.min(200),0,255] });
        }
        self.frames[3] = heat;
        report["pixels"] = json!({"backend":"urx-cpu","source":"guest-offscreen","fallback":null,
            "presentation":"none","seq":self.events.len(),"frame_ids":ids,"format":"RGBA8",
            "fonts":self.case["fonts"],"dpr":self.dpr,"region":[0,0,self.width,self.height],
            "changed":count,"max_delta":max,"total":self.width*self.height});
        if report["hits"]["unresolved"] != 0 { return Err("unresolved hit probes".into()); }
        for (i,prev) in before.iter().enumerate() {
            if self.pair[i].observe() != *prev { return Err("probe or paint changed observations".into()); }
        }
        Ok(())
    }
}
