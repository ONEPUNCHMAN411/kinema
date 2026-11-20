//! The 2.5D camera on the CPU tier: projection, parallax, behind-lens clipping and depth order.
//!
//! Every comp here is 400 x 400. The default focal length is 1.2 x width = 480, and the default
//! camera sits 480 in front of the comp plane, so a layer at z = 480 is 960 from the lens and
//! draws at half scale.

use kinema_doc::Doc;
use kinema_raster::{render_frame, RenderOutput};
use serde_json::{json, Value};

fn rect(id: &str, pos: [f64; 2], size: [f64; 2], z: f64, color: &str) -> Value {
    json!({
        "id": id, "kind": "shape", "start": 0.0, "duration": 2.0,
        "transform": {"position": pos, "z": z},
        "shape": {"kind": "rect", "size": size, "color": color}
    })
}

fn background() -> Value {
    json!({"id": "bg", "kind": "solid", "start": 0.0, "duration": 2.0, "solid": {"color": "#000000"}})
}

fn doc_with(camera: Option<Value>, layers: Vec<Value>) -> Doc {
    let mut comp = json!({"size": [400, 400], "duration": 2.0, "shutter": 0.0, "layers": layers});
    if let Some(cam) = camera {
        comp["camera"] = cam;
    }
    serde_json::from_value(json!({"comps": {"main": comp}})).expect("doc parses")
}

fn render(doc: &Doc) -> RenderOutput {
    render_frame(doc, "main", 0, 1.0).expect("render")
}

fn at(out: &RenderOutput, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * out.width + x) * 4) as usize;
    [
        out.pixels[i],
        out.pixels[i + 1],
        out.pixels[i + 2],
        out.pixels[i + 3],
    ]
}

fn is_red(p: [u8; 4]) -> bool {
    p[0] > 200 && p[1] < 60 && p[2] < 60
}

fn is_blue(p: [u8; 4]) -> bool {
    p[2] > 200 && p[0] < 60 && p[1] < 60
}

/// The mean x and y of the pixels that `pred` accepts, or None when there are none.
fn centroid(out: &RenderOutput, pred: fn([u8; 4]) -> bool) -> Option<(f64, f64)> {
    let (mut sx, mut sy, mut n) = (0.0, 0.0, 0.0);
    for y in 0..out.height {
        for x in 0..out.width {
            if pred(at(out, x, y)) {
                sx += x as f64 + 0.5;
                sy += y as f64 + 0.5;
                n += 1.0;
            }
        }
    }
    (n > 0.0).then(|| (sx / n, sy / n))
}

#[test]
fn a_camera_at_its_defaults_with_layers_on_the_plane_renders_like_no_camera() {
    let layers = vec![
        background(),
        rect("red", [200.0, 200.0], [100.0, 100.0], 0.0, "#ff0000"),
        rect("blue", [300.0, 120.0], [40.0, 40.0], 0.0, "#0000ff"),
    ];
    let without = render(&doc_with(None, layers.clone()));
    let with = render(&doc_with(Some(json!({})), layers));
    assert_eq!(
        with.pixels, without.pixels,
        "a flat comp at the default lens is unchanged"
    );
}

#[test]
fn a_layer_at_twice_the_lens_distance_draws_at_half_scale() {
    // z = 480 is 960 from the lens; 480 / 960 = 0.5, so the 100 px square becomes 50 px.
    let doc = doc_with(
        Some(json!({})),
        vec![rect(
            "red",
            [200.0, 200.0],
            [100.0, 100.0],
            480.0,
            "#ff0000",
        )],
    );
    let out = render(&doc);
    assert!(is_red(at(&out, 224, 200)), "inside the half-scale edge");
    assert!(!is_red(at(&out, 227, 200)), "outside the half-scale edge");
    assert!(
        !is_red(at(&out, 200, 150)),
        "a full-scale edge would have been red here"
    );
}

#[test]
fn moving_the_camera_sideways_shifts_near_layers_more_than_far_ones() {
    let layers = vec![
        rect("near", [120.0, 200.0], [40.0, 40.0], 0.0, "#ff0000"),
        rect("far", [280.0, 200.0], [40.0, 40.0], 480.0, "#0000ff"),
    ];
    let still = render(&doc_with(
        Some(json!({"position": [200.0, 200.0, -480.0]})),
        layers.clone(),
    ));
    let moved = render(&doc_with(
        Some(json!({"position": [240.0, 200.0, -480.0]})),
        layers,
    ));

    let (rx0, _) = centroid(&still, is_red).expect("near layer drawn");
    let (rx1, _) = centroid(&moved, is_red).expect("near layer drawn");
    let (bx0, _) = centroid(&still, is_blue).expect("far layer drawn");
    let (bx1, _) = centroid(&moved, is_blue).expect("far layer drawn");

    let near_shift = rx1 - rx0;
    let far_shift = bx1 - bx0;
    // The camera moves 40 px right. A plane at the comp plane moves 40 px, and a plane at half
    // scale moves 20 px: that is parallax.
    assert!(
        (near_shift + 40.0).abs() < 1.5,
        "near shift was {near_shift}"
    );
    assert!((far_shift + 20.0).abs() < 1.5, "far shift was {far_shift}");
    assert!(near_shift.abs() > far_shift.abs() * 1.5);
}

#[test]
fn a_layer_behind_the_lens_is_not_drawn_and_is_reported_skipped() {
    // z = -1000 is 520 behind the lens at z = -480: it is behind the camera.
    let doc = doc_with(
        Some(json!({})),
        vec![rect(
            "ghost",
            [200.0, 200.0],
            [100.0, 100.0],
            -1000.0,
            "#00ff00",
        )],
    );
    let out = render(&doc);
    let green = (0..out.height)
        .flat_map(|y| (0..out.width).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = at(&out, x, y);
            p[1] > 200 && p[0] < 60 && p[2] < 60
        })
        .count();
    assert_eq!(green, 0, "nothing of the layer is on the image plane");
    assert!(
        out.skipped.iter().any(|s| s == "ghost"),
        "skipped: {:?}",
        out.skipped
    );
}

#[test]
fn a_camera_paints_far_to_near_whatever_the_layer_order() {
    // The near red square is listed first. Layer order would paint the far blue one over it;
    // depth order paints the blue first, so the red one is on top.
    let layers = vec![
        rect("near", [200.0, 200.0], [100.0, 100.0], 0.0, "#ff0000"),
        rect("far", [200.0, 200.0], [100.0, 100.0], 480.0, "#0000ff"),
    ];
    let with = render(&doc_with(Some(json!({})), layers.clone()));
    assert!(is_red(at(&with, 200, 200)), "the nearer layer is on top");

    let without = render(&doc_with(None, layers));
    assert!(
        is_blue(at(&without, 200, 200)),
        "without a camera the layer order is kept"
    );
}

#[test]
fn equal_depth_layers_keep_their_layer_order() {
    let layers = vec![
        rect("first", [200.0, 200.0], [100.0, 100.0], 0.0, "#ff0000"),
        rect("second", [200.0, 200.0], [100.0, 100.0], 0.0, "#0000ff"),
    ];
    let out = render(&doc_with(Some(json!({})), layers));
    assert!(
        is_blue(at(&out, 200, 200)),
        "ties keep layer order, so the later one is on top"
    );
}

fn red_variance(out: &RenderOutput) -> f64 {
    let n = (out.width * out.height) as f64;
    let vals: Vec<f64> = (0..out.height)
        .flat_map(|y| (0..out.width).map(move |x| (x, y)))
        .map(|(x, y)| at(out, x, y)[0] as f64)
        .collect();
    let mean = vals.iter().sum::<f64>() / n;
    vals.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / n
}

#[test]
fn zero_aperture_is_the_same_frame_as_no_depth_of_field() {
    let layers = || {
        vec![
            background(),
            rect("far", [200.0, 200.0], [100.0, 100.0], 480.0, "#ff0000"),
        ]
    };
    let plain = render(&doc_with(Some(json!({})), layers()));
    let zero = render(&doc_with(
        Some(json!({"aperture": 0.0, "focus_z": -300.0})),
        layers(),
    ));
    assert_eq!(zero.pixels, plain.pixels);
}

#[test]
fn a_layer_on_the_focus_plane_is_sharp() {
    // Focus at z = 0 and the square at z = 0: every edge pixel is pure red or pure black.
    let doc = doc_with(
        Some(json!({"aperture": 40.0, "focus_z": 0.0})),
        vec![rect(
            "sharp",
            [200.0, 200.0],
            [100.0, 100.0],
            0.0,
            "#ff0000",
        )],
    );
    let out = render(&doc);
    let partial = (140..260)
        .map(|x| at(&out, x, 200)[0])
        .filter(|&r| r > 0 && r < 255)
        .count();
    assert_eq!(partial, 0, "no edge was softened");
}

#[test]
fn a_layer_off_the_focus_plane_is_blurrier_than_a_sharp_one() {
    // Both squares project to 50 px. The sharp one is on the focus plane; the other is at
    // z = 480, 960 from the lens, with the focus 480 away, so its circle of confusion is 20 px.
    let sharp = render(&doc_with(
        Some(json!({"aperture": 40.0, "focus_z": 0.0})),
        vec![rect("s", [200.0, 200.0], [50.0, 50.0], 0.0, "#ff0000")],
    ));
    let soft = render(&doc_with(
        Some(json!({"aperture": 40.0, "focus_z": 0.0})),
        vec![rect("f", [200.0, 200.0], [100.0, 100.0], 480.0, "#ff0000")],
    ));
    let (vs, vf) = (red_variance(&sharp), red_variance(&soft));
    assert!(vf > 0.0, "the far layer is drawn");
    assert!(
        vf < vs * 0.8,
        "far variance {vf} should be well below sharp {vs}"
    );
}

#[test]
fn text_glyphs_follow_the_projected_scale_under_a_camera() {
    // The same white text, once on the comp plane and once at twice the lens distance. Half the
    // scale is a quarter of the ink, so the ratio of white pixels is about one quarter.
    let text = |z: f64| {
        json!({
            "id": "t", "kind": "text", "start": 0.0, "duration": 2.0,
            "transform": {"position": [200.0, 200.0], "z": z},
            "text": {"string": "HH", "size": 120.0, "font": "Lato", "weight": 700,
                     "color": "#ffffff", "align": "center"}
        })
    };
    let ink = |out: &RenderOutput| {
        (0..out.height)
            .flat_map(|y| (0..out.width).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let p = at(out, x, y);
                p[0] > 200 && p[1] > 200 && p[2] > 200
            })
            .count() as f64
    };
    let near = ink(&render(&doc_with(Some(json!({})), vec![text(0.0)])));
    let far = ink(&render(&doc_with(Some(json!({})), vec![text(480.0)])));
    assert!(near > 0.0 && far > 0.0, "both are drawn");
    let ratio = far / near;
    assert!((0.15..0.35).contains(&ratio), "ink ratio was {ratio}");
}

/// A closed path that fills its whole 100 x 100 box, at z = 480: half scale under the default lens.
fn full_box_path(z: f64) -> Value {
    json!({
        "id": "path", "kind": "shape", "start": 0.0, "duration": 2.0,
        "transform": {"position": [200.0, 200.0], "z": z},
        "shape": {
            "kind": "path", "size": [100.0, 100.0], "color": "#ff0000",
            "points": [[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]], "closed": true
        }
    })
}

#[test]
fn a_projected_path_fills_its_projected_box_and_nothing_beyond_it() {
    // Half scale: the 100 x 100 box is 50 x 50 at the comp centre, so red spans 175..225.
    let doc = doc_with(Some(json!({})), vec![full_box_path(480.0)]);
    let out = render(&doc);
    let mut lo = [u32::MAX; 2];
    let mut hi = [0u32; 2];
    for y in 0..out.height {
        for x in 0..out.width {
            if is_red(at(&out, x, y)) {
                lo = [lo[0].min(x), lo[1].min(y)];
                hi = [hi[0].max(x), hi[1].max(y)];
            }
        }
    }
    assert!(
        lo[0] >= 174 && lo[1] >= 174,
        "red starts at {lo:?}, past the projected box"
    );
    assert!(
        hi[0] <= 226 && hi[1] <= 226,
        "red ends at {hi:?}, past the projected box"
    );
    assert!(
        is_red(at(&out, 200, 200)),
        "the centre of the box is painted"
    );
}

#[test]
fn a_defocused_projected_path_stays_inside_its_blur_box() {
    // The lens blur covers the layer's box grown by its radius and nothing else. A path drawn
    // outside its own box would keep a hard edge there, so its colour must not reach past the
    // box grown by the blur radius.
    let doc = doc_with(
        Some(json!({"aperture": 40.0, "focus_z": 0.0})),
        vec![full_box_path(480.0)],
    );
    let out = render(&doc);
    let far = 200.0 - 50.0 - 60.0;
    for y in 0..out.height {
        for x in 0..out.width {
            let inside = (x as f64) > far
                && (x as f64) < 400.0 - far
                && (y as f64) > far
                && (y as f64) < 400.0 - far;
            if !inside {
                assert!(
                    at(&out, x, y)[3] == 0 || !is_red(at(&out, x, y)),
                    "red outside at ({x}, {y})"
                );
            }
        }
    }
}

#[test]
fn a_defocused_path_curve_that_bulges_past_its_box_blurs_without_a_hard_edge() {
    // The top edge of this square bulges up past its box through its handles. The lens blur must
    // cover the bulge as well as the box, or the sharp bulge meets the blurred box in a hard step.
    let layer = json!({
        "id": "bulge", "kind": "shape", "start": 0.0, "duration": 2.0,
        "transform": {"position": [200.0, 200.0], "z": 480.0},
        "shape": {
            "kind": "path", "size": [100.0, 100.0], "color": "#ff0000",
            "points": [[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]],
            "handles": [[0.0, 0.0, -40.0, -300.0], [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0]],
            "closed": true
        }
    });
    let doc = doc_with(Some(json!({"aperture": 40.0, "focus_z": 0.0})), vec![layer]);
    let out = render(&doc);
    let column: Vec<u8> = (0..out.height).map(|y| at(&out, 200, y)[3]).collect();
    let step = column
        .windows(2)
        .map(|w| (w[1] as i32 - w[0] as i32).abs())
        .max()
        .unwrap_or(0);
    assert!(
        column.iter().any(|&a| a > 0 && a < 250),
        "the edge is soft, not solid"
    );
    assert!(step < 60, "a hard step of {step} along the column");
}
