use super::*;

fn load(name: &str) -> Lab {
    let mut lab = Lab::default();
    let r = lab.command(json!({"version":1,"op":"load","case":builtin(name).unwrap()}));
    assert_eq!(r["missing"], json!([]));
    lab
}

#[test]
fn equal_replay_is_deterministic_including_deliveries_at_the_same_instant() {
    let mut lab = load("dialog_equal");
    let r = lab.command(json!({"version":1,"op":"run"}));
    assert_eq!(r["status"],"pass", "{}",r["first"]);
    assert_eq!(r["events"][1]["input"]["a"]["phase"],"down");
    assert_eq!(r["events"][2]["input"]["a"]["phase"],"up");
    assert_eq!(r["events"][1]["t_ms"],r["events"][2]["t_ms"]);
    assert_eq!(r,lab.command(json!({"version":1,"op":"replay"})));
}

#[test]
fn unlinked_edits_do_not_touch_the_other_guest() {
    let mut lab = load("dialog_equal");
    let start = lab.command(json!({"version":1,"op":"inspect"}));
    for step in &builtin("dialog_equal").unwrap()["steps"].as_array().unwrap()[..2] {
        let r = lab.command(json!({"version":1,"op":"input","side":"a","step":step}));
        assert_eq!(r["b"],start["b"]);
        assert_eq!(r["clocks"][1],0);
    }
    assert_eq!(lab.pair[0].observe()["state"]["draft"],"25");
    assert_eq!(start,lab.command(json!({"version":1,"op":"reset"})));
}

#[test]
fn state_and_duplicate_effect_fail_even_with_identical_pixels() {
    for (name,field,a,b) in [("dialog_value_diverges","state.value",20,25),
                             ("dialog_double_effect","effects.counts.save",1,2)] {
        let mut lab = load(name);
        let r = lab.command(json!({"version":1,"op":"run"}));
        assert_eq!(r["status"],"fail");
        assert_eq!(r["first"]["field"],field);
        assert_eq!(r["first"]["a"],a);
        assert_eq!(r["first"]["b"],b);
        assert_eq!(r["pixels"]["changed"],0);
        assert_eq!(lab.rgba("a"),lab.rgba("b"));
    }
}

#[test]
fn explicit_expectation_rejects_a_shared_defect_and_unverifiable_results() {
    let mut c = builtin("dialog_value_diverges").unwrap();
    c["b"]["defect"] = json!("clamp20");
    let mut lab = Lab::default();
    lab.load(c.clone()).unwrap();
    let r = lab.command(json!({"version":1,"op":"run"}));
    assert_eq!(r["first"]["expected"],25);
    assert_eq!(r["first"]["a"],r["first"]["b"]);
    assert_eq!(r["status"],"fail");
    c["steps"][0]["params"]["target"] = json!("absent");
    lab.load(c.clone()).unwrap();
    let r = lab.command(json!({"version":1,"op":"run"}));
    assert_eq!(r["status"],"incomplete");
    assert_eq!(r["position"],0);
    c["b"] = c["a"].clone();
    assert!(lab.load(c).unwrap_err().contains("identical"));
}

#[test]
fn probe_then_reset_and_real_edge_press_agree() {
    let mut lab = load("dialog_shifted_hit");
    let start = lab.command(json!({"version":1,"op":"inspect"}));
    let probe = lab.command(json!({"version":1,"op":"probe","points":[{"x":254,"y":260,"kind":"click"}]}));
    assert!(probe["hits"]["changed"].as_u64().unwrap() > 0);
    assert_eq!(start,lab.command(json!({"version":1,"op":"inspect"})));
    assert_eq!(start,lab.command(json!({"version":1,"op":"reset"})));
    let r = lab.command(json!({"version":1,"op":"run"}));
    for side in SIDES {
        assert_eq!(r["events"][1][side]["route"]["target"],probe["probes"][0][side]["target"]);
    }
    assert_eq!(r["first"]["field"],"route.target");
    assert_eq!(r["pixels"]["changed"],0);
    assert_eq!(r["a"]["effects"]["counts"]["save"],1);
    assert_eq!(r["b"]["effects"]["counts"]["save"],0);
}

#[test]
fn popup_blocks_click_and_wheel_and_attributes_an_injected_leak() {
    let mut lab = load("dialog_overlay_shield");
    let r = lab.command(json!({"version":1,"op":"run","until":"blocked_wheel"}));
    assert_eq!(r["a"]["route"]["blocker"],"popup");
    assert_eq!(r["b"]["route"]["layer"],"background");
    assert_eq!(r["a"]["state"]["background"],0);
    assert_eq!(r["a"]["state"]["background_scroll"],0);
    assert_eq!(r["b"]["state"]["background"],1);
    assert_eq!(r["b"]["state"]["background_scroll"],12);
    let r = lab.command(json!({"version":1,"op":"run"}));
    for side in SIDES { assert_eq!(r[side]["interaction"]["overlays"],json!([])); }
}

#[test]
fn blur_cancels_the_framework_grab_and_virtual_press() {
    let mut lab = load("dialog_capture_reset");
    let r = lab.command(json!({"version":1,"op":"run","until":"outside_again"}));
    assert_eq!(r["b"]["interaction"]["capture"],"drag");
    let r = lab.command(json!({"version":1,"op":"step"}));
    assert!(r["b"]["interaction"]["capture"].is_null());
    assert!(r["b"]["interaction"]["cursor"].is_null());
    let r = lab.command(json!({"version":1,"op":"run"}));
    assert_eq!(r["status"],"pass","{}",r["missing"]);
    assert_eq!(r["b"]["route"]["target"],"save");
}

#[test]
fn reload_changes_the_requested_frame_without_restarting() {
    let mut lab = load("dialog_reload");
    let old = lab.command(json!({"version":1,"op":"inspect"}));
    let new = lab.command(json!({"version":1,"op":"run"}));
    assert_eq!(new["status"],"pass");
    assert_ne!(old["pixels"]["frame_ids"],new["pixels"]["frame_ids"]);
    assert_eq!(new["pixels"]["backend"],"urx-cpu");
    assert_eq!(new["a"]["state"]["value"],42);
    assert_eq!(new["a"]["state"]["theme"],"dark");
}

#[test]
fn unlinked_b_uses_its_own_clock_and_does_not_echo_private_data() {
    let mut c = builtin("dialog_equal").unwrap();
    c["b"]["notes"] = json!("private-variant-data");
    let mut lab = Lab::default();
    lab.load(c).unwrap();
    let r = lab.command(json!({"version":1,"op":"input","side":"b",
        "step":{"id":"b-only","dt_ms":37,"method":"click","mode":"semantic","params":{"target":"value"}}}));
    assert_eq!(r["events"][0]["t_ms"],37);
    assert_eq!(r["clocks"],json!([0,37]));
    assert!(r["a"]["interaction"]["focus"].is_null());
    assert_eq!(r["b"]["interaction"]["focus"],"value");
    assert!(!r.to_string().contains("private-variant-data"));
}

#[test]
fn incomplete_recordings_and_unsupported_replay_do_not_pass() {
    let masked = json!([{"method":"type","params":{"masked":true,"text":"<masked>"}}]);
    assert!(recorded_steps(&masked,&json!({})).is_err());
    let mut lab = load("dialog_equal");
    let r = lab.command(json!({"version":1,"op":"probe","points":[{"x":0,"y":0,"kind":"touch"}]}));
    assert_eq!(r["probes"][0]["a"]["result"],"unresolved");
    assert_eq!(r["status"],"incomplete");
    assert_ne!(r["missing"],json!([]));
}

#[test]
fn inspection_requires_exact_permissions_and_preserves_a_live_drag() {
    let mut lab=Lab::default();
    let mut c=builtin("dialog_capture_reset").unwrap();
    c["inspection"]=json!({"version":1,"frames":false,"required":["routes","nodes","actions"]});
    let start=lab.command(json!({"version":1,"op":"load","case":c}));
    assert_eq!(start["missing"],json!([]));
    let denied=lab.command(json!({"version":1,"op":"action","selector":"save","method":"click","params":{"live":true}}));
    assert!(denied["missing"][0].as_str().unwrap().starts_with("denied"));
    assert_eq!(lab.command(json!({"version":1,"op":"inspect"})),start);
    let r=lab.command(json!({"version":1,"op":"run","until":"outside"}));
    assert_eq!(r["events"][1]["b"]["route"]["capture"],"drag");
    let probe=lab.command(json!({"version":1,"op":"probe","points":[{"kind":"click","x":60,"y":70}]}));
    assert_eq!(probe["probes"][0]["b"]["target"],"drag");
    assert_eq!(lab.command(json!({"version":1,"op":"inspect"})),r);
    let reset=lab.command(json!({"version":1,"op":"reset"}));
    assert_eq!(reset["a"]["nodes"],start["a"]["nodes"]);
    assert_ne!(reset["inspection"]["session_id"],start["inspection"]["session_id"]);
}

#[test]
fn inspection_records_transient_pixels_even_after_recovery() {
    let mut lab=Lab::default();
    let mut c=builtin("dialog_double_effect").unwrap();
    c["inspection"]=json!(true);
    c["b"]["defect"]=json!("miss_transition");
    c["fixture"]["motion"]=json!(true);
    c["steps"]=json!([
        {"id":"save","method":"click","mode":"semantic","params":{"target":"save"},"dt_ms":0},
        {"id":"settle","method":"advance","mode":"semantic","params":{"tick_ms":16},"dt_ms":48}
    ]);
    lab.command(json!({"version":1,"op":"load","case":c}));
    let r=lab.command(json!({"version":1,"op":"run"}));
    assert_eq!(r["status"],"fail");
    assert_eq!(r["first"]["seq"],4);
    assert_eq!(r["first"]["cause_seq"],3);
    assert_eq!(r["events"][2]["first_change"],json!({"a":4,"b":5}));
    assert_eq!(r["frames"][4]["changed"],json!({"a":true,"b":false}));
    assert_eq!(r["pixels"]["changed"],0);
    assert_eq!(lab.inspection_files().count(),14);
}
