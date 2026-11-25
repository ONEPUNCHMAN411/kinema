//! DEPTH-FLAT and CAMERA-INSIDE: the 2.5D camera's advisories.

use kinema_doc::Doc;
use serde_json::{json, Value};

fn shape(id: &str, z: Value) -> Value {
    json!({
        "id": id, "kind": "shape", "start": 0.0, "duration": 4.0,
        "transform": {"position": [200.0, 200.0], "z": z},
        "shape": {"kind": "rect", "size": [40.0, 40.0], "color": "#ff0000"}
    })
}

fn doc_with(camera: Option<Value>, layers: Vec<Value>) -> Doc {
    let mut comp = json!({"size": [400, 400], "duration": 4.0, "shutter": 0.0, "layers": layers});
    if let Some(cam) = camera {
        comp["camera"] = cam;
    }
    serde_json::from_value(json!({"comps": {"main": comp}})).expect("doc parses")
}

fn codes(doc: &Doc) -> Vec<(&'static str, Option<String>)> {
    kinema_checks::run(doc, "main", None)
        .into_iter()
        .map(|d| (d.code, d.layer))
        .collect()
}

fn has(doc: &Doc, code: &str) -> bool {
    codes(doc).iter().any(|(c, _)| *c == code)
}

#[test]
fn three_layers_on_one_depth_under_a_camera_are_flat() {
    let doc = doc_with(
        Some(json!({})),
        vec![
            shape("a", json!(0.0)),
            shape("b", json!(0.0)),
            shape("c", json!(0.0)),
        ],
    );
    assert!(has(&doc, "DEPTH-FLAT"));
}

#[test]
fn layers_spread_in_depth_are_not_flat() {
    let doc = doc_with(
        Some(json!({})),
        vec![
            shape("a", json!(-240.0)),
            shape("b", json!(0.0)),
            shape("c", json!(360.0)),
        ],
    );
    assert!(!has(&doc, "DEPTH-FLAT"));
}

#[test]
fn two_layers_are_too_few_to_call_flat() {
    let doc = doc_with(
        Some(json!({})),
        vec![shape("a", json!(0.0)), shape("b", json!(0.0))],
    );
    assert!(!has(&doc, "DEPTH-FLAT"));
}

#[test]
fn a_comp_without_a_camera_is_not_judged_for_depth() {
    let doc = doc_with(
        None,
        vec![
            shape("a", json!(0.0)),
            shape("b", json!(0.0)),
            shape("c", json!(0.0)),
        ],
    );
    assert!(!has(&doc, "DEPTH-FLAT"));
    assert!(!has(&doc, "CAMERA-INSIDE"));
}

#[test]
fn a_layer_on_the_lens_plane_is_caught_and_named() {
    // The default lens is 480 px in front of the comp plane, so z = -480 is on it.
    let doc = doc_with(Some(json!({})), vec![shape("lens", json!(-480.0))]);
    let found = codes(&doc);
    assert!(
        found
            .iter()
            .any(|(c, l)| *c == "CAMERA-INSIDE" && l.as_deref() == Some("lens")),
        "{found:?}"
    );
}

#[test]
fn a_layer_well_in_front_of_the_plane_is_not_caught() {
    let doc = doc_with(Some(json!({})), vec![shape("far", json!(0.0))]);
    assert!(!has(&doc, "CAMERA-INSIDE"));
}

#[test]
fn a_layer_that_moves_through_the_lens_plane_is_caught_at_its_keyframe() {
    // Starts 780 px from the lens (z = 300) and reaches the lens plane at 2 s (z = -480).
    let moving = json!({
        "id": "dolly", "kind": "shape", "start": 0.0, "duration": 4.0,
        "transform": {"position": [200.0, 200.0],
                      "z": {"kf": [[0.0, 300.0], [2.0, -480.0]]}},
        "shape": {"kind": "rect", "size": [40.0, 40.0], "color": "#ff0000"}
    });
    let doc = doc_with(Some(json!({})), vec![moving]);
    let found = kinema_checks::run(&doc, "main", None);
    let hit = found
        .iter()
        .find(|d| d.code == "CAMERA-INSIDE")
        .expect("CAMERA-INSIDE");
    assert_eq!(hit.evidence["at"], json!(2.0));
    assert!(hit.fix_op.is_none(), "advisory: the author picks the depth");
}

/// Calibration on the v5 launch film's real camera (tests/fixtures, written by
/// packages/compose/examples/flagship-v5/camfixture.ts at commit 69ea0ea; the drone track by dronecheck.ts): the raw key spline the user called "could be
/// more smooth" must be caught at its keys; the damped rig the user accepted must pass.
#[test]
fn camera_jerk_is_calibrated_on_the_v5_film() {
    let read = |name: &str| -> serde_json::Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
        serde_json::from_slice(&std::fs::read(path).expect("fixture")).expect("json")
    };
    let mut raw = Vec::new();
    kinema_checks::camera::camera3d_defects(&read("v5_camera_raw.json"), 60.0, &mut raw);
    let raw_jerks: Vec<f64> = raw
        .iter()
        .filter(|d| d.code == "CAMERA-JERK")
        .map(|d| d.evidence["seconds"].as_f64().unwrap())
        .collect();
    assert!(raw_jerks.len() >= 3, "raw spline keys should be caught: {raw:#?}");
    let mut damped = Vec::new();
    kinema_checks::camera::camera3d_defects(&read("v5_camera_damped.json"), 60.0, &mut damped);
    assert!(
        !damped.iter().any(|d| d.code == "CAMERA-JERK"),
        "the accepted damped rig should pass: {damped:#?}"
    );
    // The drone flight that replaced the keyed camera (examples/flagship-v5/dronecheck.ts).
    let mut drone = Vec::new();
    kinema_checks::camera::camera3d_defects(&read("v5_camera_drone.json"), 60.0, &mut drone);
    assert!(
        !drone.iter().any(|d| d.code == "CAMERA-JERK"),
        "the drone flight should pass: {drone:#?}"
    );
    // The v6 flight (60 s over the Moon, examples/flagship-v6/dronecheck.ts): a dive, a gap
    // threaded at 5 m/s, a canyon run and a hover, all through one damped rig.
    let mut v6 = Vec::new();
    kinema_checks::camera::camera3d_defects(&read("v6_camera_drone.json"), 60.0, &mut v6);
    assert!(
        !v6.iter().any(|d| d.code == "CAMERA-JERK"),
        "the v6 drone flight should pass: {v6:#?}"
    );
}

/// A cut (the camera jumps to another shot) is not a jerk; a jerk inside either shot still is.
#[test]
fn a_cut_between_two_smooth_shots_is_not_a_jerk() {
    let fps = 60.0;
    let mut frames = Vec::new();
    let mut eye = Vec::new();
    let mut look = Vec::new();
    for k in 0..240 {
        let f = (k * 3) as f64;
        let t = f / fps;
        // Shot one: a smooth glide; shot two (from 6 s): far away, a slow push.
        let e = if t < 6.0 { [t * 2.0, 1.0, -t * t * 0.3] } else { [6000.0, 0.0, 11.0 - (t - 6.0) * 0.2] };
        frames.push(json!(f));
        eye.push(json!(e));
        look.push(json!([e[0], e[1], e[2] - 3.0]));
    }
    let manifest = json!({ "stride": 3, "camera": { "frames": frames, "eye": eye, "look": look } });
    let mut out = Vec::new();
    kinema_checks::camera::camera3d_defects(&manifest, fps, &mut out);
    assert!(!out.iter().any(|d| d.code == "CAMERA-JERK"), "a cut must not read as a jerk: {out:#?}");
    assert_eq!(kinema_checks::camera::camera_cuts(&[[0.0, 0.0, 0.0], [0.1, 0.0, 0.0], [0.2, 0.0, 0.0], [6000.0, 0.0, 0.0], [6000.1, 0.0, 0.0]]), vec![2]);
}
