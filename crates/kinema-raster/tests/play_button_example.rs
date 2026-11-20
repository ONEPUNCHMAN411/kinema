//! The circle, ring and play-button example, built only from ops and rendered deterministically.

use kinema_doc::{Doc, Op};
use kinema_raster::render_frame;

const OPS: &str = include_str!("fixtures/play_button.ops.json");

/// Build the reel from the fixture ops and render three frames: mid-grow, mid-draw, and after the fade.
fn render_three() -> Vec<String> {
    let ops: Vec<Op> = serde_json::from_str(OPS).expect("fixture ops parse");
    let mut doc = Doc::starter();
    doc.apply_all(&ops).expect("fixture ops apply");
    // 30 fps: t = 0.5 s, 1.5 s and 2.8 s.
    [15u32, 45, 84]
        .iter()
        .map(|&f| {
            let out = render_frame(&doc, "reel", f, 1.0).expect("render");
            blake3::hash(&out.pixels).to_hex().to_string()
        })
        .collect()
}

#[test]
fn three_frames_render_to_stable_hashes_and_differ() {
    let first = render_three();
    let second = render_three();
    assert_eq!(first, second, "two runs give the same bytes");
    assert_ne!(
        first[0], first[1],
        "the ring is drawing on after the circle grew"
    );
    assert_ne!(first[1], first[2], "the play button has faded in");
    assert_ne!(first[0], first[2]);
}
