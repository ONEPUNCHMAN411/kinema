//! `kin events`: what the picture does, as data an agent can read.
//!
//! `kin audio cue` needs a motion series and `kin strip` needs a moment; nothing in between
//! existed, so the motion series was written by hand from a bake. This verb is that bridge: it
//! walks the document at the comp's frame rate and reports
//!
//! - every layer's entry and exit, with the frame it lands on;
//! - every cut, where one shot's exit meets another shot's entry inside a third of a second;
//! - one energy value per frame, the summed travel of the visible layers' positions as a share of
//!   the frame diagonal, so 1.0 means the whole picture crossed itself in a single frame.
//!
//! With `--video <file>` it measures the rendered picture instead: the mean absolute luma change
//! between samples. A beat baked to a video has no animated transform left in the document, so a
//! film's real motion can only be measured from pixels.
//!
//! The output is also a valid `--motion` file for `kin audio cue` (top-level `fps` and `energy`),
//! which is the point: cue placement reads the picture instead of a hand-made JSON.
//!
//! Honest limits: position is what moves pixels most, so scale and rotation are not in the energy
//! (they are reported as events, not as motion); a layer whose pixels change without its
//! transform (a baked video, a text reveal) reads as still. `kin strip` and `kin ref motion`
//! measure those from rendered pixels.

use kinema_doc::{Doc, Layer, LayerKind};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

use super::{doc_err, get, io_err, usage, Project, R};

/// Samples per second when the energy is measured from a rendered video rather than the document.
const VIDEO_SAMPLE_HZ: f64 = 15.0;

/// A cut is one shot leaving within this many seconds of another arriving.
/// How far apart a shot's exit and the next shot's entry may be and still be one cut. A film
/// assembled with handles has them overlapping: 18 handles at 60 fps is 0.3 s, and a 0.4 s
/// transition window makes the exit sit up to 0.5 s after the entry, so the window is wider than
/// a hard cut would need.
const CUT_WINDOW_S: f64 = 0.6;
/// A layer has to be at least this share of the duration to be a shot rather than a decoration.
const SHOT_SHARE: f64 = 0.10;

/// One measured frame's worth of the picture, rounded so the file is stable.
fn round4(x: f64) -> f64 {
    (x * 10_000.0).round() / 10_000.0
}

fn round3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

fn kind_name(layer: &Layer) -> String {
    format!("{:?}", layer.kind).to_lowercase()
}

fn is_shot(layer: &Layer, duration: f64) -> bool {
    // A cut changes the picture. An audio layer spans the film by design (the bed is one performance
    // from head to tail), so counting it as a shot would call every cue a cut.
    duration > 0.0 && layer.kind != LayerKind::Audio && layer.duration >= duration * SHOT_SHARE
}

/// Motion measured from pixels: the mean absolute luma change between consecutive samples, as a
/// share of full scale. This is the series a baked film needs, because a beat baked to a video has
/// no animated transform in the document to measure.
fn from_video(path: &Path, sample_hz: f64) -> R {
    if sample_hz <= 0.0 {
        return Err(usage("--fps-sample has to be above zero"));
    }
    let mut reader = kinema_media::video::VideoReader::open(path).map_err(|e| {
        json!({"ok": false, "error": {"code": e.code, "message": e.message, "hint": e.hint, "fix_op": null, "doc": "docs/PLAN.md#contract"}})
    })?;
    let info = reader.info().clone();
    if info.duration_s <= 0.0 {
        return Err(usage("this video reports no duration"));
    }
    let n = (info.duration_s * sample_hz).round().max(2.0) as usize;
    let mut samples = Vec::with_capacity(n);
    let mut prev: Option<Vec<u8>> = None;
    for i in 0..n {
        let t = i as f64 / sample_hz;
        let img = reader.frame_at(t).map_err(|e| {
            json!({"ok": false, "error": {"code": e.code, "message": e.message, "hint": e.hint, "fix_op": null, "doc": "docs/PLAN.md#contract"}})
        })?;
        // Luma at a tenth of the resolution: the same shape, a tenth of the work.
        let step = 10usize.max(img.width as usize / 96);
        let mut luma = Vec::with_capacity((img.width as usize / step + 1) * (img.height as usize / step + 1));
        for y in (0..img.height as usize).step_by(step) {
            for x in (0..img.width as usize).step_by(step) {
                let i = (y * img.width as usize + x) * 4;
                luma.push(((img.rgba[i] as u32 * 21 + img.rgba[i + 1] as u32 * 72 + img.rgba[i + 2] as u32 * 7) / 100) as u8);
            }
        }
        let energy = match &prev {
            Some(before) if before.len() == luma.len() && !luma.is_empty() => {
                let sum: u64 = before
                    .iter()
                    .zip(&luma)
                    .map(|(a, b)| (*a as i32 - *b as i32).unsigned_abs() as u64)
                    .sum();
                sum as f64 / (luma.len() as f64 * 255.0)
            }
            _ => 0.0,
        };
        prev = Some(luma);
        samples.push(json!({"t": round3(t), "energy": round4(energy)}));
    }
    let peak = samples
        .iter()
        .filter_map(|s| s["energy"].as_f64())
        .fold(0.0f64, f64::max);
    let energies: Vec<f64> = samples
        .iter()
        .filter_map(|s| s["energy"].as_f64())
        .collect();
    Ok(json!({
        "ok": true,
        "video": path.display().to_string(),
        "fps": sample_hz,
        "duration": round3(info.duration_s),
        "frames": n,
        "samples": samples,
        "peak_energy": round4(peak),
        // Both shapes, so this file is a --motion input whichever the cue step picks.
        "energy": energies,
        "how": "mean absolute luma change between samples at the requested rate; scale and rotation of a baked video show here, which the document cannot see",
    }))
}

pub fn cmd(argv: &[String]) -> R {
    if let Some(video) = get(argv, "--video") {
        let hz = match get(argv, "--fps-sample") {
            Some(v) => v
                .parse::<f64>()
                .map_err(|_| usage("--fps-sample expects samples per second"))?,
            None => VIDEO_SAMPLE_HZ,
        };
        let path = PathBuf::from(video);
        let out = from_video(&path, hz)?;
        return match get(argv, "--out") {
            Some(target) => {
                let target = PathBuf::from(target);
                let text = serde_json::to_string_pretty(&out).map_err(|e| {
                    json!({"ok": false, "error": {"code": "io", "message": e.to_string(), "hint": "", "fix_op": null, "doc": "docs/PLAN.md#contract"}})
                })?;
                fs::write(&target, format!("{text}
")).map_err(|e| io_err(&target, &e))?;
                Ok(json!({"ok": true, "file": target.display().to_string(), "frames": out["frames"], "peak_energy": out["peak_energy"]}))
            }
            None => Ok(out),
        };
    }
    let project = Project::open(argv)?;
    let doc: Doc = project.load()?;
    let comp = get(argv, "--comp").unwrap_or("main").to_string();
    let c = doc.comp(&comp).map_err(|e| doc_err(&e))?;
    let fps = doc.fps.as_f64();
    if fps <= 0.0 {
        return Err(usage("the document's frame rate has to be above zero"));
    }
    let duration = c.duration;
    if duration <= 0.0 {
        return Err(usage(&format!(
            "comp `{comp}` has no duration to measure; set it with set-prop comp:{comp}/duration"
        )));
    }
    let frames = (duration * fps).round().max(1.0) as u32;
    let diagonal = ((c.size[0] as f64).powi(2) + (c.size[1] as f64).powi(2)).sqrt();

    // One energy value per frame: how far the visible layers' positions travel in that frame, as a
    // share of the frame diagonal.
    let step = 1.0 / fps;
    let mut energy = Vec::with_capacity(frames as usize);
    for f in 0..frames {
        let t = f as f64 / fps;
        let u = (t + step).min(duration);
        let mut sum = 0.0;
        for layer in c.layers.iter().filter(|l| l.kind != LayerKind::Audio) {
            let (Ok(a), Ok(b)) = (
                doc.eval_layer(&comp, layer, t),
                doc.eval_layer(&comp, layer, u),
            ) else {
                continue;
            };
            if !a.visible || a.opacity <= 0.01 {
                continue;
            }
            let dx = b.position[0] - a.position[0];
            let dy = b.position[1] - a.position[1];
            sum += (dx * dx + dy * dy).sqrt();
        }
        energy.push(round4(sum / diagonal));
    }

    let frame_at = |t: f64| doc.fps.ticks_to_frame(kinema_time::seconds_to_ticks(t));

    let mut events: Vec<Value> = Vec::new();
    for layer in &c.layers {
        let end = layer.start + layer.duration;
        events.push(json!({
            "t": round3(layer.start),
            "frame": frame_at(layer.start),
            "kind": "enter",
            "layer": layer.id,
            "detail": kind_name(layer),
            "shot": is_shot(layer, duration),
        }));
        events.push(json!({
            "t": round3(end),
            "frame": frame_at(end),
            "kind": "exit",
            "layer": layer.id,
            "detail": kind_name(layer),
            "shot": is_shot(layer, duration),
        }));
    }

    // Cuts: an exit and an entry inside the window, between two different shots.
    let mut cuts: Vec<Value> = Vec::new();
    for a in &c.layers {
        let a_end = a.start + a.duration;
        for b in &c.layers {
            if a.id == b.id || (a_end - b.start).abs() > CUT_WINDOW_S {
                continue;
            }
            if !is_shot(a, duration) || !is_shot(b, duration) {
                continue;
            }
            // `t` is the join's midpoint, where a transition is half done. `entry_t` is the
            // frame the incoming shot is first on screen, which is what a hit lands on and what
            // CUE-ALIGN grades against: cue placement uses the entry, not the midpoint.
            cuts.push(json!({
                "t": round3((a_end + b.start) / 2.0),
                "frame": frame_at((a_end + b.start) / 2.0),
                "entry_t": round3(b.start),
                "entry_frame": frame_at(b.start),
                "exit_t": round3(a_end),
                "kind": "cut",
                "from": a.id,
                "to": b.id,
                "gap_s": round3(b.start - a_end),
            }));
        }
    }
    cuts.sort_by(|a, b| {
        a["t"]
            .as_f64()
            .unwrap_or(0.0)
            .total_cmp(&b["t"].as_f64().unwrap_or(0.0))
    });
    events.sort_by(|a, b| {
        a["t"]
            .as_f64()
            .unwrap_or(0.0)
            .total_cmp(&b["t"].as_f64().unwrap_or(0.0))
    });

    let peak = energy.iter().copied().fold(0.0f64, f64::max);
    let still = energy.iter().filter(|e| **e <= 1e-6).count();
    // Type arrivals, from the same reader the CUE-ALIGN gate uses: one cue per line, not per
    // keystroke, needs the block a run belongs to.
    let arrivals: Vec<Value> = kinema_checks::cue::arrivals(&doc, &comp, &project.dir)
        .into_iter()
        .map(|a| {
            json!({
                "t": round3(a.frame as f64 / fps),
                "frame": a.frame,
                "block": a.block,
                "text": a.text,
                "small": a.small,
            })
        })
        .collect();

    let out = json!({
        "ok": true,
        "comp": comp,
        "fps": fps,
        "duration": round3(duration),
        "frames": frames,
        "events": events,
        "cuts": cuts,
        "arrivals": arrivals,
        "peak_energy": round4(peak),
        "still_frames": still,
        // The cue step reads these two keys directly: this file is its --motion input.
        "energy": energy,
        "how": "positions are measured from the document at the comp's own frame rate; scale, rotation and pixel content are not in the energy (kin strip and kin ref motion measure pixels)",
    });

    match get(argv, "--out") {
        Some(path) => {
            let path = PathBuf::from(path);
            let text = serde_json::to_string_pretty(&out).map_err(|e| {
                json!({"ok": false, "error": {"code": "io", "message": e.to_string(), "hint": "", "fix_op": null, "doc": "docs/PLAN.md#contract"}})
            })?;
            fs::write(&path, format!("{text}\n")).map_err(|e| io_err(&path, &e))?;
            Ok(json!({
                "ok": true,
                "file": path.display().to_string(),
                "frames": frames,
                "cuts": out["cuts"].as_array().map(|a| a.len()).unwrap_or(0),
                "events": out["events"].as_array().map(|a| a.len()).unwrap_or(0),
                "arrivals": out["arrivals"].as_array().map(|a| a.len()).unwrap_or(0),
            }))
        }
        None => Ok(out),
    }
}
