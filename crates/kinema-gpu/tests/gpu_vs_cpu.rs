//! GPU tier against the CPU reference (`kinema-raster`, the strict tier).
//!
//! Every GPU test skips cleanly, with a printed reason, when no adapter is found. All GPU
//! work here is small (at most 512x288 per frame, a few dozen passes) because the test host
//! has crashed under sustained GPU load. Run with `--test-threads=1`.
//!
//! The measured max and mean channel differences are printed with `eprintln!`, so
//! `--nocapture` shows the table.

use kinema_doc::{Doc, Modifier, Rgba};
use kinema_gpu::{Gpu, GpuError};
use kinema_raster::{render_frame, Blend, Canvas};
use serde_json::json;
use std::sync::OnceLock;

/// One device for the whole test binary: creating devices repeatedly is slow and is part
/// of what the crash risk is about.
fn gpu() -> Option<&'static Gpu> {
    static GPU: OnceLock<Result<Gpu, GpuError>> = OnceLock::new();
    match GPU.get_or_init(Gpu::new) {
        Ok(g) => Some(g),
        Err(e) => {
            eprintln!("SKIPPED: no GPU adapter ({}): {}", e.code, e.message);
            None
        }
    }
}

macro_rules! require_gpu {
    () => {
        match gpu() {
            Some(g) => g,
            None => return,
        }
    };
}

/// Deterministic pseudo-random bytes from a fixed LCG.
fn lcg_canvas(w: u32, h: u32, seed: u64) -> Canvas {
    let mut state = seed;
    let mut c = Canvas::new(w, h);
    for b in c.data.iter_mut() {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        *b = (state >> 56) as u8;
    }
    c
}

fn gradient_canvas(w: u32, h: u32) -> Canvas {
    let mut c = Canvas::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            c.data[i] = (x * 255 / (w - 1).max(1)) as u8;
            c.data[i + 1] = (y * 255 / (h - 1).max(1)) as u8;
            c.data[i + 2] = 128;
            c.data[i + 3] = 255;
        }
    }
    c
}

/// An ellipse with a soft antialiased edge over transparent black.
fn soft_ellipse(w: u32, h: u32, x: f64, y: f64, ew: f64, eh: f64, color: Rgba) -> Canvas {
    let mut c = Canvas::new(w, h);
    c.fill_ellipse(x, y, ew, eh, color, 1.0, Blend::Normal);
    c
}

/// Max and mean absolute difference over every channel.
fn diff(a: &Canvas, b: &Canvas) -> (u8, f64) {
    assert_eq!((a.width, a.height), (b.width, b.height), "size mismatch");
    let mut max = 0u8;
    let mut sum = 0u64;
    for (x, y) in a.data.iter().zip(b.data.iter()) {
        let d = x.abs_diff(*y);
        max = max.max(d);
        sum += d as u64;
    }
    (max, sum as f64 / a.data.len() as f64)
}

/// Print one row of the difference table and enforce the tolerance from the brief.
fn check(name: &str, cpu: &Canvas, gpu_out: &Canvas) {
    let (max, mean) = diff(cpu, gpu_out);
    eprintln!("{name:<44} max {max:>3}  mean {mean:.4}");
    assert!(max <= 2, "{name}: max channel difference {max} > 2");
    assert!(mean <= 0.25, "{name}: mean difference {mean:.4} > 0.25");
}

const MODES: [Blend; 5] = [
    Blend::Normal,
    Blend::Screen,
    Blend::Multiply,
    Blend::Overlay,
    Blend::Add,
];

#[test]
fn unavailable_error_has_the_documented_shape() {
    let e = GpuError {
        code: "gpu-unavailable",
        message: "no adapter".into(),
        hint: "use the CPU tier",
    };
    let j = e.to_json();
    assert_eq!(j["code"], "gpu-unavailable");
    assert!(j["fix_op"].is_null());
    assert_eq!(j["doc"], "docs/PLAN.md#build");
}

#[test]
fn device_info_names_an_adapter() {
    let g = require_gpu!();
    let info = g.info();
    assert!(info["name"].as_str().is_some_and(|s| !s.is_empty()));
    eprintln!("adapter: {}", info);
}

#[test]
fn every_blend_mode_matches_cpu_at_two_alphas_with_fractional_offsets() {
    let g = require_gpu!();
    let (w, h) = (256, 144);
    let base = gradient_canvas(w, h);
    let layer = lcg_canvas(96, 64, 7);
    for mode in MODES {
        for alpha in [1.0, 0.5] {
            let (dx, dy) = (10.4, -3.6);
            let mut cpu = base.clone();
            cpu.composite_at(&layer, dx, dy, alpha, mode);

            let mut f = g.frame_from(&base).expect("frame");
            f.composite(&layer, dx, dy, alpha, mode).expect("composite");
            let got = f.read().expect("read");
            check(&format!("blend {mode:?} alpha {alpha}"), &cpu, &got);
        }
    }
}

#[test]
fn five_layer_stack_matches_cpu() {
    let g = require_gpu!();
    let (w, h) = (256, 144);
    let base = gradient_canvas(w, h);
    let layers = [
        (lcg_canvas(80, 50, 1), 3.5, 2.25, 1.0, Blend::Normal),
        (
            soft_ellipse(120, 90, 0.0, 0.0, 120.0, 90.0, Rgba::opaque(200, 60, 30)),
            60.6,
            30.2,
            0.8,
            Blend::Screen,
        ),
        (lcg_canvas(64, 64, 9), -10.7, 100.4, 0.5, Blend::Multiply),
        (
            soft_ellipse(100, 60, 0.0, 0.0, 100.0, 60.0, Rgba::opaque(20, 200, 220)),
            150.2,
            70.9,
            1.0,
            Blend::Overlay,
        ),
        (lcg_canvas(90, 40, 5), 120.0, 120.0, 0.6, Blend::Add),
    ];
    let mut cpu = base.clone();
    let mut f = g.frame_from(&base).expect("frame");
    for (layer, dx, dy, a, mode) in &layers {
        cpu.composite_at(layer, *dx, *dy, *a, *mode);
        f.composite(layer, *dx, *dy, *a, *mode).expect("composite");
    }
    let got = f.read().expect("read");
    check("five-layer stack", &cpu, &got);
}

#[test]
fn full_canvas_composite_matches_cpu() {
    let g = require_gpu!();
    let base = gradient_canvas(256, 144);
    let top = lcg_canvas(256, 144, 11);
    let mut cpu = base.clone();
    cpu.composite_from(&top, Blend::Screen);
    let mut f = g.frame_from(&base).expect("frame");
    f.composite_full(&top, Blend::Screen).expect("composite");
    check("composite_full screen", &cpu, &f.read().expect("read"));
}

#[test]
fn mask_by_alpha_and_luma_match_cpu() {
    let g = require_gpu!();
    let (w, h) = (256, 144);
    let base = gradient_canvas(w, h);
    let matte = soft_ellipse(w, h, 20.0, 10.0, 200.0, 120.0, Rgba::new(230, 90, 40, 180));
    for luma in [false, true] {
        let mut cpu = base.clone();
        cpu.mask_by(&matte, luma);
        let mut f = g.frame_from(&base).expect("frame");
        f.mask_by(&matte, luma).expect("mask");
        let got = f.read().expect("read");
        check(if luma { "mask luma" } else { "mask alpha" }, &cpu, &got);
    }
}

/// The CPU's accumulate and average are private to kinema-raster, so the premultiplied
/// formulas are copied here verbatim. The GPU side is checked against them.
fn cpu_accumulate(acc: &mut [f32], canvas: &Canvas) {
    for (i, px) in canvas.data.chunks(4).enumerate() {
        let a = px[3] as f32 / 255.0;
        let o = i * 4;
        acc[o] += px[0] as f32 * a;
        acc[o + 1] += px[1] as f32 * a;
        acc[o + 2] += px[2] as f32 * a;
        acc[o + 3] += px[3] as f32;
    }
}

fn cpu_average(acc: &[f32], width: u32, height: u32, samples: u32) -> Canvas {
    let k = samples.max(1) as f32;
    let mut canvas = Canvas::new(width, height);
    for i in 0..(width as usize * height as usize) {
        let o = i * 4;
        let alpha = acc[o + 3] / k;
        let a = alpha / 255.0;
        let channel = |v: f32| -> u8 {
            let straight = if a > 0.0 { (v / k) / a } else { 0.0 };
            straight.round().clamp(0.0, 255.0) as u8
        };
        canvas.data[o] = channel(acc[o]);
        canvas.data[o + 1] = channel(acc[o + 1]);
        canvas.data[o + 2] = channel(acc[o + 2]);
        canvas.data[o + 3] = alpha.round().clamp(0.0, 255.0) as u8;
    }
    canvas
}

#[test]
fn eight_sample_accumulate_and_average_match_cpu() {
    let g = require_gpu!();
    let (w, h) = (256, 144);
    let bg = Rgba::opaque(10, 30, 60);
    let layer = soft_ellipse(90, 60, 0.0, 0.0, 90.0, 60.0, Rgba::new(250, 220, 40, 200));
    let samples = 8u32;

    let mut acc = vec![0f32; (w as usize) * (h as usize) * 4];
    let mut f = g.frame(w, h).expect("frame");
    for i in 0..samples {
        let dx = 4.0 + i as f64 * 6.3;
        let dy = 20.0 + i as f64 * 1.7;
        let mut sub = Canvas::new(w, h);
        sub.fill(bg);
        sub.composite_at(&layer, dx, dy, 1.0, Blend::Normal);
        cpu_accumulate(&mut acc, &sub);

        f.fill(bg).expect("fill");
        f.composite(&layer, dx, dy, 1.0, Blend::Normal)
            .expect("composite");
        f.accumulate_subframe().expect("accumulate");
    }
    let cpu = cpu_average(&acc, w, h, samples);
    f.average(samples).expect("average");
    check(
        "accumulate 8 samples + average",
        &cpu,
        &f.read().expect("read"),
    );
}

/// The layer canvas a modifier sees: the layer drawn alone onto transparent black, as
/// `draw_layer` does onto its own canvas.
fn one_layer_doc(layers: Vec<kinema_doc::model::Layer>, size: [u32; 2]) -> Doc {
    let mut doc = Doc::starter();
    let c = doc.comps.get_mut("main").expect("starter comp");
    c.size = size;
    c.duration = 4.0;
    c.shutter = 0.0;
    c.layers = layers;
    doc
}

fn rect_layer(
    id: &str,
    size: [f64; 2],
    color: Rgba,
    modifiers: Vec<Modifier>,
) -> kinema_doc::model::Layer {
    let mut l = kinema_doc::model::Layer {
        id: id.into(),
        kind: kinema_doc::LayerKind::Shape,
        start: 0.0,
        duration: 4.0,
        transform: kinema_doc::Transform::default(),
        opacity: kinema_doc::Prop::number(1.0),
        blend: Blend::Normal,
        solid: None,
        text: None,
        shape: None,
        mattes: None,
        modifiers,
        source: None,
        media: None,
        audio: None,
        masks: Vec::new(),
    };
    l.shape = Some(kinema_doc::Shape {
        kind: kinema_doc::ShapeKind::Rect,
        size: kinema_doc::Prop::constant(json!(size)),
        color: Some(kinema_doc::Prop::constant(json!(color.to_hex()))),
        radius: kinema_doc::Prop::number(0.0),
        gradient: None,
        stroke: None,
        points: Vec::new(),
        handles: Vec::new(),
        closed: false,
    });
    l
}

fn modifier(kind: &str, params: serde_json::Value) -> Modifier {
    Modifier {
        kind: kind.into(),
        params: params.as_object().expect("object").clone(),
    }
}

/// The CPU frame for a comp, straight RGBA8.
fn cpu_pixels(doc: &Doc, w: u32, h: u32) -> Canvas {
    let out = render_frame(doc, "main", 0, 1.0).expect("cpu render");
    Canvas {
        width: w,
        height: h,
        data: out.pixels,
    }
}

/// The CPU reference for a modifier chain is `composite(modifiers(own))` over transparent,
/// because `render_frame` composites each modified layer. The GPU mirrors that: start from
/// the unmodified layer, run the op, then composite over transparent.
fn gpu_over_transparent(g: &Gpu, c: &Canvas) -> Canvas {
    let mut f = g.frame(c.width, c.height).expect("frame");
    f.composite_full(c, Blend::Normal).expect("composite");
    f.read().expect("read")
}

#[test]
fn blur_radii_match_cpu() {
    let g = require_gpu!();
    let (w, h) = (320u32, 180u32);
    let size = [120.0, 70.0];
    let color = Rgba::new(240, 180, 60, 255);

    let plain = one_layer_doc(vec![rect_layer("bar", size, color, vec![])], [w, h]);
    let own = cpu_pixels(&plain, w, h);

    for radius in [2.0, 6.0, 20.0] {
        let blurred_doc = one_layer_doc(
            vec![rect_layer(
                "bar",
                size,
                color,
                vec![modifier("blur", json!({ "radius": radius }))],
            )],
            [w, h],
        );
        let cpu = cpu_pixels(&blurred_doc, w, h);
        assert!(
            diff(&own, &cpu).0 > 50,
            "negative control: blur must visibly change the layer"
        );

        let mut f = g.frame_from(&own).expect("frame");
        f.blur(radius).expect("blur");
        let blurred = f.read().expect("read");
        let got = gpu_over_transparent(g, &blurred);
        check(&format!("blur radius {radius}"), &cpu, &got);
    }
}

#[test]
fn grade_matches_cpu() {
    let g = require_gpu!();
    let (w, h) = (320u32, 180u32);
    // Integer-aligned rectangles keep coverage at exactly 0 or 1, so the layer-over-transparent
    // step is the identity and the comparison is about the grade alone.
    let palette = [
        Rgba::new(12, 40, 200, 255),
        Rgba::new(230, 30, 90, 255),
        Rgba::new(70, 220, 110, 255),
        Rgba::new(250, 250, 240, 255),
        Rgba::new(8, 8, 8, 255),
        Rgba::new(128, 128, 128, 255),
    ];
    let stack = || {
        vec![
            modifier("exposure", json!({ "stops": 0.75 })),
            modifier("contrast", json!({ "amount": 1.3 })),
            modifier("saturate", json!({ "amount": 0.6 })),
        ]
    };
    // Six columns of colour, each a separate layer at its own position. The plain doc is
    // the grade's input; the graded doc, with the same geometry, is the CPU reference.
    let place = |id: String, i: usize, c: Rgba, modifiers: Vec<Modifier>| {
        let mut l = rect_layer(&id, [50.0, 180.0], c, modifiers);
        l.transform = kinema_doc::Transform {
            position: Some(kinema_doc::Prop::constant(json!([i as f64 * 50.0, 0.0]))),
            anchor: Some([0.0, 0.0]),
            ..Default::default()
        };
        l
    };
    let plain_layers: Vec<_> = palette
        .iter()
        .enumerate()
        .map(|(i, c)| place(format!("p{i}"), i, *c, vec![]))
        .collect();
    let graded_layers: Vec<_> = palette
        .iter()
        .enumerate()
        .map(|(i, c)| place(format!("g{i}"), i, *c, stack()))
        .collect();
    let plain = one_layer_doc(plain_layers, [w, h]);
    let graded = one_layer_doc(graded_layers, [w, h]);
    let input = cpu_pixels(&plain, w, h);
    assert!(
        input.data.chunks(4).all(|p| p[3] == 0 || p[3] == 255),
        "the input mosaic has soft edges; the grade test needs integer-aligned rectangles"
    );
    let cpu = cpu_pixels(&graded, w, h);
    assert!(
        diff(&input, &cpu).0 > 10,
        "negative control: the grade must visibly change the mosaic"
    );

    let mut f = g.frame_from(&input).expect("frame");
    f.grade(0.75, 1.3, 0.6).expect("grade");
    let got = f.read().expect("read");
    check("grade exposure+contrast+saturate", &cpu, &got);
}

/// SSIM on luma, 8x8 non-overlapping windows, with the standard constants for 8-bit data.
fn ssim(a: &Canvas, b: &Canvas) -> f64 {
    let luma = |c: &Canvas| -> Vec<f64> {
        c.data
            .chunks(4)
            .map(|p| 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64)
            .collect()
    };
    let (la, lb) = (luma(a), luma(b));
    let (w, h) = (a.width as usize, a.height as usize);
    let c1 = (0.01f64 * 255.0).powi(2);
    let c2 = (0.03f64 * 255.0).powi(2);
    let n = 64.0;
    let mut total = 0.0;
    let mut windows = 0.0;
    for wy in (0..h - h % 8).step_by(8) {
        for wx in (0..w - w % 8).step_by(8) {
            let (mut sa, mut sb, mut saa, mut sbb, mut sab) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for y in wy..wy + 8 {
                for x in wx..wx + 8 {
                    let (p, q) = (la[y * w + x], lb[y * w + x]);
                    sa += p;
                    sb += q;
                    saa += p * p;
                    sbb += q * q;
                    sab += p * q;
                }
            }
            let (ma, mb) = (sa / n, sb / n);
            let va = saa / n - ma * ma;
            let vb = sbb / n - mb * mb;
            let cov = sab / n - ma * mb;
            total += ((2.0 * ma * mb + c1) * (2.0 * cov + c2))
                / ((ma * ma + mb * mb + c1) * (va + vb + c2));
            windows += 1.0;
        }
    }
    total / windows
}

#[test]
fn composed_multi_layer_frame_ssim_is_at_least_0_999() {
    let g = require_gpu!();
    let (w, h) = (512u32, 288u32);
    let base = gradient_canvas(w, h);
    let matte = soft_ellipse(w, h, 40.0, 20.0, 420.0, 240.0, Rgba::opaque(255, 255, 255));
    let l1 = lcg_canvas(160, 110, 21);
    let l2 = soft_ellipse(
        200,
        120,
        0.0,
        0.0,
        200.0,
        120.0,
        Rgba::new(255, 120, 40, 230),
    );
    let l3 = lcg_canvas(128, 128, 33);
    let l4 = soft_ellipse(
        260,
        150,
        0.0,
        0.0,
        260.0,
        150.0,
        Rgba::new(40, 170, 255, 200),
    );
    let layers: [(&Canvas, f64, f64, f64, Blend); 4] = [
        (&l1, 30.25, 40.5, 0.9, Blend::Normal),
        (&l2, 200.6, 60.1, 0.7, Blend::Screen),
        (&l3, 350.4, 120.7, 0.6, Blend::Multiply),
        (&l4, 150.5, 150.2, 0.8, Blend::Overlay),
    ];

    let mut cpu = base.clone();
    let mut f = g.frame_from(&base).expect("frame");
    for (l, dx, dy, a, m) in layers {
        cpu.composite_at(l, dx, dy, a, m);
        f.composite(l, dx, dy, a, m).expect("composite");
    }
    cpu.mask_by(&matte, true);
    f.mask_by(&matte, true).expect("mask");
    let got = f.read().expect("read");

    check("composed 512x288 frame", &cpu, &got);
    let s = ssim(&cpu, &got);
    eprintln!("composed 512x288 frame                       SSIM {s:.6}");
    assert!(s >= 0.999, "SSIM {s:.6} < 0.999");
}

#[test]
fn frames_reuse_one_device_and_its_pipelines() {
    let g = require_gpu!();
    let base = gradient_canvas(128, 72);
    let layer = lcg_canvas(40, 30, 3);
    for i in 0..3 {
        let mut cpu = base.clone();
        cpu.composite_at(&layer, i as f64 * 5.0, 2.0, 1.0, Blend::Add);
        let mut f = g.frame_from(&base).expect("frame");
        f.composite(&layer, i as f64 * 5.0, 2.0, 1.0, Blend::Add)
            .expect("composite");
        check(
            &format!("reused pipelines, frame {i}"),
            &cpu,
            &f.read().expect("read"),
        );
    }
}

#[test]
fn oversized_canvas_is_refused_with_gpu_too_large() {
    let g = require_gpu!();
    let e = g.frame(u32::MAX, 1).err().expect("must refuse");
    assert_eq!(e.code, "gpu-too-large");
}

/// One-off timing, not part of the normal run. Run once in release:
/// `cargo test -p kinema-gpu --release --test gpu_vs_cpu timing -- --ignored --nocapture`
#[test]
#[ignore]
fn timing_1920x1080_eight_full_layers() {
    let g = require_gpu!();
    let (w, h) = (1920u32, 1080u32);
    let layers: Vec<Canvas> = (0..8).map(|i| lcg_canvas(w, h, 100 + i)).collect();
    let base = gradient_canvas(w, h);

    let t = std::time::Instant::now();
    let mut cpu = base.clone();
    for l in &layers {
        cpu.composite_at(l, 0.0, 0.0, 0.5, Blend::Screen);
    }
    let cpu_ms = t.elapsed().as_secs_f64() * 1000.0;

    let t = std::time::Instant::now();
    let mut f = g.frame_from(&base).expect("frame");
    for l in &layers {
        f.composite(l, 0.0, 0.0, 0.5, Blend::Screen)
            .expect("composite");
    }
    let got = f.read().expect("read");
    let gpu_ms = t.elapsed().as_secs_f64() * 1000.0;

    check("timing frame (full-canvas, 8 layers)", &cpu, &got);
    eprintln!("TIMING 1920x1080, 8 full-canvas composite layers:");
    eprintln!("  CPU composite_at x8 (this build's profile): {cpu_ms:.1} ms");
    eprintln!("  GPU upload + 8 composites + readback:       {gpu_ms:.1} ms");
}

/// A stroke-only ring with a trim, drawn on both tiers. The GPU tier draws a shape's own
/// pixels through the same CPU path as the CPU tier, so the outline must match exactly.
#[test]
fn stroked_shape_matches_cpu() {
    let g = require_gpu!();
    let mut l = rect_layer("ring", [120.0, 80.0], Rgba::opaque(0, 0, 0), vec![]);
    let shape = l.shape.as_mut().expect("shape");
    shape.kind = kinema_doc::ShapeKind::Ellipse;
    shape.color = None;
    shape.stroke = Some(kinema_doc::Stroke {
        width: kinema_doc::Prop::number(6.0),
        color: kinema_doc::Prop::constant(json!("#3cc8b4")),
        trim_start: kinema_doc::Prop::number(0.1),
        trim_end: kinema_doc::Prop::number(0.8),
        cap: kinema_doc::StrokeCap::Round,
    });
    let doc = one_layer_doc(vec![l], [256, 144]);
    let cpu = cpu_pixels(&doc, 256, 144);
    let got = kinema_gpu::render_pixels(g, &doc, "main", 0, 1.0).expect("gpu render");
    let got = Canvas {
        width: got.width,
        height: got.height,
        data: got.pixels,
    };
    check("stroked ellipse, round cap, trimmed", &cpu, &got);
}

#[test]
fn rounded_path_matches_cpu() {
    let g = require_gpu!();
    // A filled, rounded play button with a trimmed round-capped stroke over its outline.
    let mut l = rect_layer("play", [120.0, 80.0], Rgba::opaque(0, 0, 0), vec![]);
    let shape = l.shape.as_mut().expect("shape");
    shape.kind = kinema_doc::ShapeKind::Path;
    shape.color = Some(kinema_doc::Prop::constant(json!("#e0a020")));
    shape.radius = kinema_doc::Prop::number(10.0);
    shape.points = vec![[10.0, 8.0], [110.0, 40.0], [10.0, 72.0]];
    shape.closed = true;
    shape.stroke = Some(kinema_doc::Stroke {
        width: kinema_doc::Prop::number(4.0),
        color: kinema_doc::Prop::constant(json!("#3cc8b4")),
        trim_start: kinema_doc::Prop::number(0.0),
        trim_end: kinema_doc::Prop::number(0.7),
        cap: kinema_doc::StrokeCap::Round,
    });
    let doc = one_layer_doc(vec![l], [256, 144]);
    let cpu = cpu_pixels(&doc, 256, 144);
    let got = kinema_gpu::render_pixels(g, &doc, "main", 0, 1.0).expect("gpu render");
    let got = Canvas {
        width: got.width,
        height: got.height,
        data: got.pixels,
    };
    check("rounded path, filled and trimmed outline", &cpu, &got);
}

#[test]
fn curved_path_matches_cpu() {
    let g = require_gpu!();
    // A filled curved blob with a trimmed round-capped stroke over its outline: the curves are
    // flattened on the shared CPU draw path before either tier fills or strokes them.
    let mut l = rect_layer("blob", [120.0, 96.0], Rgba::opaque(0, 0, 0), vec![]);
    let shape = l.shape.as_mut().expect("shape");
    shape.kind = kinema_doc::ShapeKind::Path;
    shape.color = Some(kinema_doc::Prop::constant(json!("#e0a020")));
    shape.size = kinema_doc::Prop::constant(json!([120.0, 96.0]));
    shape.points = vec![[60.0, 4.0], [116.0, 48.0], [60.0, 92.0], [4.0, 48.0]];
    shape.handles = vec![
        [-30.0, 0.0, 30.0, 0.0],
        [0.0, -28.0, 0.0, 28.0],
        [30.0, 0.0, -30.0, 0.0],
        [0.0, 28.0, 0.0, -28.0],
    ];
    shape.closed = true;
    shape.stroke = Some(kinema_doc::Stroke {
        width: kinema_doc::Prop::number(4.0),
        color: kinema_doc::Prop::constant(json!("#3cc8b4")),
        trim_start: kinema_doc::Prop::number(0.0),
        trim_end: kinema_doc::Prop::number(0.7),
        cap: kinema_doc::StrokeCap::Round,
    });
    let doc = one_layer_doc(vec![l], [256, 144]);
    let cpu = cpu_pixels(&doc, 256, 144);
    let got = kinema_gpu::render_pixels(g, &doc, "main", 0, 1.0).expect("gpu render");
    let got = Canvas {
        width: got.width,
        height: got.height,
        data: got.pixels,
    };
    check("curved path, filled and trimmed outline", &cpu, &got);
}
