//! The 2.5D camera as document data: serde compatibility, keyframed props, ops and inverses.

use kinema_doc::{Doc, Op};
use serde_json::{json, Value};

fn op(v: Value) -> Op {
    serde_json::from_value(v).expect("op parses")
}

fn camera_state(doc: &Doc, t: f64) -> kinema_doc::model::CameraState {
    let c = doc.comp("main").unwrap();
    c.camera
        .as_ref()
        .expect("camera present")
        .resolve(c.size, t, doc)
        .expect("camera resolves")
}

#[test]
fn a_doc_without_a_camera_serializes_with_no_camera_or_z_keys() {
    let doc = Doc::starter();
    let text = serde_json::to_string(&doc).unwrap();
    assert!(!text.contains("\"camera\""), "camera leaked into {text}");
    assert!(!text.contains("\"z\""), "z leaked into {text}");

    // A round trip of a camera-less document is the same JSON value, so existing files are
    // read and written exactly as before.
    let before = serde_json::to_value(&doc).unwrap();
    let back: Doc = serde_json::from_value(before.clone()).unwrap();
    assert_eq!(serde_json::to_value(&back).unwrap(), before);
}

#[test]
fn camera_props_evaluate_at_several_times() {
    let mut doc = Doc::starter();
    doc.apply(&op(json!({
        "op": "set-camera", "comp": "main", "reason": "test",
        "camera": {
            "position": {"kf": [[0.0, [960.0, 540.0, -2304.0]], [2.0, [960.0, 540.0, -1104.0]]]},
            "focal": 2304.0,
            "focus_z": 300.0,
            "aperture": 4.0
        }
    })))
    .unwrap();

    let a = camera_state(&doc, 0.0);
    let b = camera_state(&doc, 1.0);
    let c = camera_state(&doc, 2.0);
    assert_eq!(a.position, [960.0, 540.0, -2304.0]);
    assert_eq!(c.position, [960.0, 540.0, -1104.0]);
    assert!(
        b.position[2] > a.position[2] && b.position[2] < c.position[2],
        "the dolly passes between its keys: {:?}",
        b.position
    );
    assert_eq!(a.focal, 2304.0);
    assert_eq!(a.focus_z, 300.0);
    assert_eq!(a.aperture, 4.0);
}

#[test]
fn omitted_camera_fields_take_documented_defaults() {
    let mut doc = Doc::starter();
    doc.apply(&op(json!({
        "op": "set-camera", "comp": "main", "camera": {}, "reason": "test"
    })))
    .unwrap();
    let s = camera_state(&doc, 0.0);
    let w = doc.comp("main").unwrap().size[0] as f64;
    let h = doc.comp("main").unwrap().size[1] as f64;
    assert_eq!(s.focal, w * 1.2);
    assert_eq!(s.position, [w / 2.0, h / 2.0, -w * 1.2]);
    assert_eq!(s.focus_z, 0.0);
    assert_eq!(s.aperture, 0.0, "pinhole by default");
}

#[test]
fn set_prop_reaches_camera_leaves_and_its_inverse_restores_them() {
    let mut doc = Doc::starter();
    doc.apply(&op(json!({
        "op": "set-camera", "comp": "main", "camera": {"focal": 1000.0}, "reason": "test"
    })))
    .unwrap();
    assert_eq!(camera_state(&doc, 0.0).focal, 1000.0);

    let applied = doc
        .apply(&op(json!({
            "op": "set-prop", "path": "comp:main/camera.focal", "value": 2000.0, "reason": "zoom"
        })))
        .unwrap();
    assert_eq!(camera_state(&doc, 0.0).focal, 2000.0);

    let inverse = applied.inverse.expect("set-prop has an inverse");
    doc.apply(&inverse).unwrap();
    assert_eq!(camera_state(&doc, 0.0).focal, 1000.0);
}

#[test]
fn set_camera_inverse_removes_a_camera_that_was_added_and_restores_one_that_was_replaced() {
    let mut doc = Doc::starter();
    let before = serde_json::to_value(&doc).unwrap();

    let added = doc
        .apply(&op(json!({
            "op": "set-camera", "comp": "main", "camera": {"focal": 900.0}, "reason": "add"
        })))
        .unwrap();
    assert!(doc.comp("main").unwrap().camera.is_some());
    doc.apply(added.inverse.as_ref().unwrap()).unwrap();
    // Every applied op bumps `version`, so compare everything else.
    let mut after = serde_json::to_value(&doc).unwrap();
    let mut before = before;
    after["version"] = json!(0);
    before["version"] = json!(0);
    assert_eq!(after, before, "removing restores the file");

    doc.apply(&op(json!({
        "op": "set-camera", "comp": "main", "camera": {"focal": 900.0}, "reason": "add"
    })))
    .unwrap();
    let replaced = doc
        .apply(&op(json!({
            "op": "set-camera", "comp": "main", "camera": {"focal": 700.0}, "reason": "replace"
        })))
        .unwrap();
    assert_eq!(camera_state(&doc, 0.0).focal, 700.0);
    doc.apply(replaced.inverse.as_ref().unwrap()).unwrap();
    assert_eq!(camera_state(&doc, 0.0).focal, 900.0);

    let null = doc
        .apply(&op(json!({
            "op": "set-camera", "comp": "main", "camera": null, "reason": "remove"
        })))
        .unwrap();
    assert!(doc.comp("main").unwrap().camera.is_none());
    doc.apply(null.inverse.as_ref().unwrap()).unwrap();
    assert_eq!(camera_state(&doc, 0.0).focal, 900.0);
}

#[test]
fn transform_z_is_settable_and_omitted_at_zero() {
    let mut doc = Doc::starter();
    let id = doc.comp("main").unwrap().layers[0].id.clone();
    let path = format!("comp:main/layer:{id}/transform.z");

    let applied = doc
        .apply(&op(
            json!({"op": "set-prop", "path": path, "value": 250.0, "reason": "push back"}),
        ))
        .unwrap();
    let v = serde_json::to_value(&doc).unwrap();
    assert_eq!(
        v["comps"]["main"]["layers"][0]["transform"]["z"],
        json!(250.0)
    );

    doc.apply(&applied.inverse.unwrap()).unwrap();
    let v = serde_json::to_value(&doc).unwrap();
    assert!(v["comps"]["main"]["layers"][0]["transform"]
        .get("z")
        .is_none());
}
