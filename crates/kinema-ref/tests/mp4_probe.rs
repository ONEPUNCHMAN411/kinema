//! End to end: encode a two-shot MP4 with the repo's own Media Foundation encoder, probe it
//! through the real decode path, and check the hard cut. Skipped (with a note) where
//! Media Foundation encoding is unavailable.

use kinema_encode::{Backend, VideoSpec};
use kinema_ref::probe::{measure, ProbeOptions};

const W: u32 = 320;
const H: u32 = 180;
const FPS: u32 = 10;

fn frame(v: u8) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((W * H * 4) as usize);
    for _ in 0..W * H {
        rgba.extend_from_slice(&[v, v, v, 255]);
    }
    rgba
}

#[test]
fn a_two_shot_mp4_probes_to_one_hard_cut_at_the_join() {
    if let Err(why) = kinema_encode::mf::usable() {
        eprintln!("skipping mp4 probe test: Media Foundation encoding unavailable ({why})");
        return;
    }
    let dir = std::env::temp_dir().join("kinema-ref-e2e");
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join("two-shots.mp4");
    let spec = VideoSpec {
        width: W,
        height: H,
        fps: (FPS, 1),
        bitrate_kbps: 0, format: Default::default(),
    };
    let mut sink = match kinema_encode::open(&path, &spec, None, Backend::MediaFoundation) {
        Ok(s) => s,
        Err(e) => {
            eprintln!(
                "skipping mp4 probe test: cannot open an encoder ({})",
                e.message
            );
            return;
        }
    };
    // Two shots of 1.5 s each, joined at 1.5 s: dark grey, then white.
    for i in 0..30 {
        sink.video_frame(&frame(if i < 15 { 60 } else { 230 }))
            .expect("frame encodes");
    }
    sink.finish().expect("the file finalises");

    let opts = ProbeOptions {
        fps_sample: 10.0,
        ..ProbeOptions::default()
    };
    let m = measure(&path, &opts, false).expect("the render decodes and measures");
    let cuts = m.doc["analysis"]["cuts"].as_array().expect("cuts");
    assert_eq!(cuts.len(), 1, "{}", m.doc["analysis"]["cuts"]);
    let t = cuts[0]["t"].as_f64().expect("cut time");
    assert!((t - 1.5).abs() <= 0.25, "cut at {t}s, expected about 1.5s");
    assert!(m.doc["audio"].is_null() || m.doc["audio_reason"].is_null());
}
