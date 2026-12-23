use super::*;

fn options(extra: &[&str]) -> Result<Options> {
    let v: Vec<_> = ["run","--case","s.json","--guest","g.exe","--out","new"]
        .into_iter().chain(extra.iter().copied()).map(str::to_owned).collect();
    Options::parse(&v)
}

fn case() -> Value {
    json!({"version":1,"id":"test","viewport":{"width":400,"height":320,"dpr":1},
        "locale":"en","theme":"light","steps":[{"id":"test"}]})
}

#[test]
fn variant_ids_are_stable_across_order_and_dpi_units() {
    let o = options(&["--viewport","400x320,320x480","--dpi","96,120","--theme","light,dark","--locale","en,fr"]).unwrap();
    let rows = o.variants(&case()).unwrap();
    assert_eq!(rows.len(),16);
    assert_eq!(rows[0].1,case());
    let last = &rows[15];
    assert_eq!(last.0,"320x480-d1.25_fr_dark");
    assert_eq!(options::dimensions(&last.1).unwrap(),(400,600,1.25));
    let single = options(&["--locale","fr","--theme","dark","--viewport","320x480","--dpr","1.25"]).unwrap();
    assert_eq!(single.variants(&case()).unwrap()[0],*last);
}

#[test]
fn unsafe_or_ambiguous_matrix_parameters_are_rejected() {
    for flags in [["--locale","../escape"],["--viewport","4097x32"],["--theme","a,A"],
        ["--dpr","1,1.0"],["--dpr","NaN"],["--dpi","0"]] {
        assert!(options(&flags).unwrap().variants(&case()).is_err());
    }
    assert!(options(&["--dpr","1","--dpi","96"]).is_err());
    assert!(options(&["--stdio","foo"]).is_err());
    let mut recipe = case();
    recipe["device"]["input_source"] = json!("desktop");
    assert!(options(&[]).unwrap().variants(&recipe).is_err());
    assert!(local_file(Path::new("."),"../Cargo.toml").is_err());
}

#[test]
fn performance_distinguishes_units_scopes_and_zero_denominators() {
    let a = perf::collect(&json!({"metrics":{"frame_time_ms":8,"redraws":0,"cpu_pct":30,
        "gpu_pct":42,"textures":{"count":7,"bytes":4096}},"a":{"metrics":{"frame_ms":3}}}));
    let b = perf::collect(&json!({"performance":{"frame_ms":10,"redraw_count":2,"cpu_percent":25,
        "gpu_percent":52,"texture_count":6,"texture_bytes":6144},"a":{"render_info":{"frame_ms":4}}}));
    let mut gaps = vec![];
    let d = perf::compare(&a,&b,&BTreeMap::from([("frame_ms".into(),1.)]),&mut gaps);
    let g = &d["paired"]["guest"];
    assert_eq!(g["frame_ms"]["change_pct"],25.);
    assert_eq!(g["redraws"]["delta"],2.);
    assert!(g["redraws"]["change_pct"].is_null());
    assert_eq!(g["cpu_pct"]["delta"],-5.);
    assert_eq!(g["gpu_pct"]["delta"],10.);
    assert_eq!(g["texture_count"]["delta"],-1.);
    assert_eq!(g["texture_bytes"]["delta"],2048.);
    assert_eq!(d["paired"]["a"]["frame_ms"]["delta"],1.);
    assert_eq!(d["exceeded"].as_array().unwrap().len(),1);
    assert!(gaps.is_empty());
}

#[test]
fn no_guest_performance_from_case_ticks_or_wall_time() {
    let r = perf::collect(&json!({"clocks":[40,40],"matrix":{"wall_ms":948},"t_ms":40}));
    assert_eq!(r,json!({}));
    let mut gaps = vec![];
    let d = perf::compare(&r,&r,&BTreeMap::from([("gpu_ms".into(),1.)]),&mut gaps);
    assert_eq!(d["paired"],json!({}));
    assert_eq!(gaps.len(),1);
}

#[test]
fn load_finding_precedes_failed_assertion_and_alpha_is_a_channel() {
    let mut first = json!({"seq":3,"step_id":"save","field":"route.target","phase":"event"});
    let at = json!({"position":0,"seq":0,"step_id":"load","t_ms":0});
    evidence::earlier(&mut first,evidence::finding(&at,"pair","hits",&json!("save"),&Value::Null));
    assert_eq!(first["phase"],"load");
    let d = pixels::delta(&[0,0,0,0,11,12,13,0],&[0,0,0,0,11,12,13,255],2);
    assert_eq!(d["changed"],1);
    assert_eq!(d["max_delta"],255);
    assert_eq!(d["first"]["x"],1);
}

#[test]
fn stable_target_and_effects_outweigh_local_handles() {
    let a = json!({"route":{"target":"save","widget":123},"effects":{"counts":{"save":1}},
        "interaction":{"bounds":[{"name":"save","widget":"legacy"}]}});
    let mut b = a.clone();
    b["route"]["widget"] = json!(456);
    b["interaction"]["bounds"][0]["widget"] = json!("current");
    let event = json!({"seq":7,"step_id":"test","input":{}});
    assert!(evidence::observation(&event,&a,&b,"pair").is_null());
    b["effects"]["counts"]["save"] = json!(2);
    let first = evidence::observation(&event,&a,&b,"pair");
    assert_eq!(first["field"],"effects.counts.save");
    assert_eq!(first["seq"],7);
}

#[test]
fn clipping_is_visible_even_without_a_pair_difference() {
    let node = json!({"name":"save","bounds":[252,248,112,34],"clipped":[252,248,68,34]});
    let sides = json!({"interaction":{"bounds":[node]}});
    let frame = json!({"position":0,"seq":0,"observed":{"a":sides,"b":sides},"b":"0000-b.png"});
    let rows = evidence::layout(&[frame.clone(),frame]);
    assert_eq!(rows["a"]["measured"],2);
    assert_eq!(rows["b"]["clipped_targets"],1);
    assert_eq!(rows["b"]["examples"][0]["clipped"][2],68.0);
    assert_eq!(rows["b"]["examples"][0]["image"],"0000-b.png");
}

#[test]
fn an_intermediate_event_links_real_surrounding_frames() {
    let b = Bundle {dir:".".into(),case:case(),
        report:json!({"frames":[{"seq":0},{"seq":3},{"seq":7},{"seq":9}]})};
    let link = nearby(&b,&json!({"seq":8}));
    assert_eq!(link["before"]["seq"],7);
    assert_eq!(link["at_or_after"]["seq"],9);
    assert!(nearby(&b,&json!({"seq":0}))["before"].is_null());
}
