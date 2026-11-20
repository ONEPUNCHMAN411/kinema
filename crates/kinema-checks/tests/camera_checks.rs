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
