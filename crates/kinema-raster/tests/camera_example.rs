//! The 2.5D camera example: four planes at different depths and a dolly push, built only from
//! ops and rendered deterministically.

use kinema_doc::{Doc, Op};
use kinema_raster::render_frame;

const OPS: &str = include_str!("fixtures/camera_scene.ops.json");

/// Build the scene from the fixture ops and render three frames: the start of the push, the
/// middle, and near the end. The comp is 3 s at 30 fps.
fn render_three() -> Vec<(String, Vec<String>)> {
    let ops: Vec<Op> = serde_json::from_str(OPS).expect("fixture ops parse");
    let mut doc = Doc::starter();
    doc.apply_all(&ops).expect("fixture ops apply");
    [0u32, 45, 84]
        .iter()
        .map(|&f| {
            let out = render_frame(&doc, "scene", f, 1.0).expect("render");
            (
                blake3::hash(&out.pixels).to_hex().to_string(),
                out.skipped.clone(),
            )
        })
        .collect()
}

#[test]
fn three_frames_render_to_stable_hashes_and_differ() {
    let first = render_three();
    let second = render_three();
    let hashes = |v: &[(String, Vec<String>)]| v.iter().map(|(h, _)| h.clone()).collect::<Vec<_>>();
    assert_eq!(
        hashes(&first),
        hashes(&second),
        "two runs give the same bytes"
    );

    let h = hashes(&first);
    assert_ne!(
        h[0], h[1],
        "the push has moved the planes by the middle frame"
    );
    assert_ne!(h[1], h[2], "the planes keep moving toward the end");
    assert_ne!(h[0], h[2]);
}

#[test]
fn every_plane_is_drawn_on_every_frame() {
    for (_, skipped) in render_three() {
        assert!(skipped.is_empty(), "nothing is skipped: {skipped:?}");
    }
}
