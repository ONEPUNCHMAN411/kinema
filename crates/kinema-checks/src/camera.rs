//! CAMERA-FROZEN, CAMERA-LINEAR, CAMERA-ACCEL and CAMERA-ROLL: the motion inside a bake, measured
//! from what it drew rather than from what its source says.
//!
//! Two files, two jobs:
//!
//! - `manifest.json` lists every frame's sha256. A run of identical consecutive frames is a frozen
//!   picture, and a frozen run at the head of a bake is the pre-roll clamp every join then inherits:
//!   six joins in the v3 film each slid in 0.32 s of still image because of it.
//! - `motion-manifest.json` records the transform of every moving element on every third frame. From
//!   that, a track gives speed per step, the change in speed (acceleration) and the change in
//!   rotation (roll). A move whose speed never varies is a linear ease, whatever the source claims.
//!
//! Thresholds are the craft's, not this file's invention:
//!
//! - A freeze is three identical frames: at 60 fps that is 50 ms of stillness inside a move. For a
//!   track, identical means the transform *and* the opacity: an element fading in holds its matrix
//!   while it becomes visible, and counting that as a freeze reports every entrance as a stall.
//! - A constant-velocity move has a coefficient of variation of step speed below 5 per cent over at
//!   least eight steps; a bell-eased move sits far above it.
//! - A speed change over 2.5 times between steps is a visible pump, not an ease.
//! - Roll over 3 degrees per second reads as a camera falling over.
//! - CAMERA-JERK reads the 3D camera a canvas reports (`camera` in the motion manifest: eye and a
//!   look point 3 units ahead, per sampled frame). A spline through camera keys has continuous
//!   velocity but a step in acceleration at every key, which reads as the camera hitting each
//!   keyframe. The step is a jerk spike against its own neighbourhood: at least 5 times the median
//!   jerk of the surrounding second and at least 2 units/s^3. Calibrated on the v5 launch film: its
//!   raw key spline spiked 5.9-14.8 times at the keys the user called out as not smooth; the damped
//!   rig (`dampedTrack`) the user accepted peaks at 4.4 times, and only inside the deliberate lunge.
//!
//! Both detectors are advisory about *where* the fault is when the bake is a single comp layer: the
//! document names one layer, the manifest names a track, and the report says both.

use crate::Defect;
use kinema_doc::{Doc, LayerKind};
use serde_json::{json, Value};
use std::path::Path;

/// Identical consecutive frames that make a freeze.
pub const FREEZE_FRAMES: usize = 3;
/// Below this per-step movement (px and scale units) a step does not count as motion.
pub const STILL_STEP: f64 = 0.02;
/// Steps needed before a speed profile is judged.
pub const LINEAR_STEPS: usize = 8;
/// Coefficient of variation below which a speed profile is constant.
pub const LINEAR_CV: f64 = 0.05;
/// A step-to-step speed ratio above this is a pump.
pub const ACCEL_RATIO: f64 = 2.5;
/// Degrees per second of roll that read as a fall.
pub const ROLL_DEG_PER_S: f64 = 3.0;
/// A camera jerk this many times the median of its surrounding second is an acceleration step.
pub const JERK_RATIO: f64 = 5.0;
/// Below this jerk (world units per second cubed) a spike is too small to see.
pub const JERK_FLOOR: f64 = 2.0;

/// Every camera defect in `comp`, per compose layer whose bake directory is intact enough to read.
pub fn camera(doc: &Doc, comp: &str, project: &Path) -> Vec<Defect> {
    let mut out = Vec::new();
    let Ok(c) = doc.comp(comp) else {
        return out;
    };
    let fps = doc.fps.as_f64().max(1.0);
    let tiers: std::collections::BTreeMap<String, String> = doc
        .assets
        .iter()
        .filter_map(|(id, a)| a.tier.clone().map(|t| (id.clone(), t)))
        .collect();
    for l in &c.layers {
        if l.kind != LayerKind::Video {
            continue;
        }
        let Some(src) = l.source.as_deref() else {
            continue;
        };
        let Some(asset) = doc.assets.get(src) else {
            continue;
        };
        if asset.kind != "compose" {
            continue;
        }
        let Some(compose) = asset.compose.as_ref() else {
            continue;
        };
        let dir = project.join(&compose.bake_dir);
        let mut found = Vec::new();
        if let Ok(bytes) = std::fs::read(dir.join("manifest.json")) {
            if let Ok(manifest) = serde_json::from_slice::<Value>(&bytes) {
                frozen_runs(&manifest, &mut found);
            }
        }
        if let Ok(bytes) = std::fs::read(dir.join("motion-manifest.json")) {
            if let Ok(manifest) = serde_json::from_slice::<Value>(&bytes) {
                motion_defects(&manifest, fps, &mut found);
                camera3d_defects(&manifest, fps, &mut found);
                crate::type3d::ink3d_defects(&manifest, fps, &mut found);
                crate::cuts3d::hard_cut_defects(&manifest, fps, &mut found);
                crate::tier::tier_defects(&manifest, fps, &tiers, &mut found);
                crate::vfx::vfx_defects(&manifest, &mut found);
                crate::sim::sim_defects(&manifest, &mut found);
                crate::glitch::glitch_defects(&manifest, fps, &mut found);
                crate::figure::figure_defects(&manifest, fps, &mut found);
            }
        }
        for d in found.iter_mut() {
            d.comp = comp.into();
            d.layer = Some(l.id.clone());
        }
        out.extend(found);
    }
    out
}

/// CAMERA-FROZEN from identical consecutive frame hashes.
pub fn frozen_runs(manifest: &Value, out: &mut Vec<Defect>) {
    let Some(frames) = manifest.get("frames").and_then(Value::as_array) else {
        return;
    };
    let mut hashes: Vec<(&str, u32)> = Vec::new();
    for f in frames {
        let (Some(file), Some(hash)) = (
            f.get("file").and_then(Value::as_str),
            f.get("sha256").and_then(Value::as_str),
        ) else {
            continue;
        };
        let index = f.get("frame").and_then(Value::as_u64).unwrap_or(0) as u32;
        hashes.push((hash_of(hash, file), index));
    }
    let mut start = 0usize;
    while start < hashes.len() {
        let mut end = start + 1;
        while end < hashes.len() && hashes[end].0 == hashes[start].0 {
            end += 1;
        }
        let run = end - start;
        if run >= FREEZE_FRAMES {
            let first = hashes[start].1;
            let at_head = start == 0;
            out.push(Defect {
                code: "CAMERA-FROZEN",
                severity: "error",
                comp: String::new(),
                layer: None,
                frame: Some(first),
                evidence: json!({
                    "identical_frames": run,
                    "first_frame": first,
                    "at_head": at_head,
                    "seconds": ((run as f64) / 60.0 * 100.0).round() / 100.0,
                    "hash": hashes[start].0,
                }),
                hint: if at_head {
                    format!(
                        "the bake opens with {run} identical frames, so every join that uses its handles slides a still picture: let the camera extrapolate through the pre-roll instead of clamping at frame 0"
                    )
                } else {
                    format!(
                        "frames {first}..{} are identical; a moving shot that stops for {run} frames reads as a render that failed",
                        first as usize + run - 1
                    )
                },
                fix_op: None,
            });
        }
        start = end;
    }
}

/// The hash of a frame. The manifest stores sha256 per file; the file name is the fallback when a
/// manifest predates hashes, so an old bake can still be inspected by name.
fn hash_of<'a>(sha256: &'a str, file: &'a str) -> &'a str {
    if sha256.is_empty() {
        file
    } else {
        sha256
    }
}

/// CAMERA-LINEAR, CAMERA-ACCEL and CAMERA-ROLL from the motion manifest's tracks.
pub fn motion_defects(manifest: &Value, fps: f64, out: &mut Vec<Defect>) {
    let Some(tracks) = manifest.get("tracks").and_then(Value::as_array) else {
        return;
    };
    let stride = manifest
        .get("stride")
        .and_then(Value::as_u64)
        .unwrap_or(3)
        .max(1) as f64;
    for track in tracks {
        let Some(id) = track.get("id").and_then(Value::as_str) else {
            continue;
        };
        let frames: Vec<u32> = track
            .get("frames")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|v| v.as_u64()).map(|v| v as u32).collect())
            .unwrap_or_default();
        let matrices: Vec<[f64; 6]> = track
            .get("matrices")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(matrix_of).collect())
            .unwrap_or_default();
        if matrices.len() < 2 || matrices.len() != frames.len() {
            continue;
        }
        // Opacity per sample, when the bake recorded it. A manifest without opacities is judged on
        // transform alone, as it was before the field existed.
        let opacities: Vec<f64> = track
            .get("opacities")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|v| v.as_f64()).collect::<Vec<f64>>())
            .filter(|a| a.len() == frames.len())
            .unwrap_or_else(|| vec![1.0; frames.len()]);

        // Per-step movement: translation plus a scale change converted to pixels at the box size.
        let mut steps: Vec<(u32, f64)> = Vec::new();
        let mut roll: Vec<(u32, f64)> = Vec::new();
        for i in 1..matrices.len() {
            let a = matrices[i - 1];
            let b = matrices[i];
            let dt = (frames[i].saturating_sub(frames[i - 1])).max(1) as f64;
            let translate = ((b[4] - a[4]).powi(2) + (b[5] - a[5]).powi(2)).sqrt() / dt;
            let scale = ((b[0] - a[0]).abs() + (b[3] - a[3]).abs()) * 500.0 / dt;
            steps.push((frames[i], translate + scale));
            let angle = (b[1].atan2(b[0]) - a[1].atan2(a[0])).to_degrees() / (dt / fps);
            roll.push((frames[i], angle.abs()));
        }

        // Frozen: the same matrix for FREEZE_FRAMES samples in a row.
        let mut run = 1usize;
        for i in 1..matrices.len() {
            let held = same(&matrices[i], &matrices[i - 1])
                && (opacities[i] - opacities[i - 1]).abs() <= 1e-6;
            if held {
                run += 1;
                if run == FREEZE_FRAMES {
                    out.push(Defect {
                        code: "CAMERA-FROZEN",
                        severity: "error",
                        comp: String::new(),
                        layer: None,
                        frame: Some(frames[i + 1 - run]),
                        evidence: json!({
                            "track": id,
                            "identical_samples": run,
                            "stride": stride,
                            "matrix": matrices[i],
                            "opacity": opacities[i],
                        }),
                        hint: format!(
                            "`{id}` holds the same transform for {run} samples ({} frames); a plane that stops inside a move reads as a stall",
                            (run as f64 * stride) as u32
                        ),
                        fix_op: None,
                    });
                    run = 0;
                }
            } else {
                run = 1;
            }
        }

        // Linear: a speed profile that never varies, over enough steps to be a profile.
        let moving: Vec<f64> = steps
            .iter()
            .map(|(_, v)| *v)
            .filter(|v| *v > STILL_STEP)
            .collect();
        if moving.len() >= LINEAR_STEPS {
            let mean = moving.iter().sum::<f64>() / moving.len() as f64;
            let var = moving.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / moving.len() as f64;
            let cv = if mean > 0.0 { var.sqrt() / mean } else { 0.0 };
            if cv < LINEAR_CV {
                out.push(Defect {
                    code: "CAMERA-LINEAR",
                    severity: "error",
                    comp: String::new(),
                    layer: None,
                    frame: Some(steps.first().map(|(f, _)| *f).unwrap_or(0)),
                    evidence: json!({
                        "track": id,
                        "steps": moving.len(),
                        "coefficient_of_variation": (cv * 1000.0).round() / 1000.0,
                        "speed_px_per_frame": (mean * 100.0).round() / 100.0,
                    }),
                    hint: format!(
                        "`{id}` moves at a constant {:.1} px per frame for {} samples: that is a linear ease, and the eye reads it as a machine sliding a picture. Give it an ease from the motion-curves skill (a bell over 30-60 frames, or a glide for anything longer)",
                        mean,
                        moving.len()
                    ),
                    fix_op: None,
                });
            }
        }

        // Acceleration: one step more than ACCEL_RATIO times the step before it.
        for i in 1..steps.len() {
            let (fa, a) = steps[i - 1];
            let (fb, b) = steps[i];
            if a <= STILL_STEP || b <= STILL_STEP {
                continue;
            }
            let ratio = (b / a).max(a / b);
            if ratio > ACCEL_RATIO {
                out.push(Defect {
                    code: "CAMERA-ACCEL",
                    severity: "warn",
                    comp: String::new(),
                    layer: None,
                    frame: Some(fb),
                    evidence: json!({
                        "track": id,
                        "from_frame": fa,
                        "to_frame": fb,
                        "speed_before": (a * 100.0).round() / 100.0,
                        "speed_after": (b * 100.0).round() / 100.0,
                        "ratio": (ratio * 100.0).round() / 100.0,
                    }),
                    hint: format!(
                        "`{id}` changes speed {ratio:.1} times between frames {fa} and {fb} (limit {ACCEL_RATIO}); ease into the faster part instead of switching to it"
                    ),
                    fix_op: None,
                });
            }
        }

        // Roll.
        for (frame, degrees) in &roll {
            if *degrees > ROLL_DEG_PER_S {
                out.push(Defect {
                    code: "CAMERA-ROLL",
                    severity: "warn",
                    comp: String::new(),
                    layer: None,
                    frame: Some(*frame),
                    evidence: json!({ "track": id, "degrees_per_second": (degrees * 10.0).round() / 10.0, "limit": ROLL_DEG_PER_S }),
                    hint: format!(
                        "`{id}` rolls {degrees:.1} degrees per second (limit {ROLL_DEG_PER_S}); either roll the whole move or hold the horizon"
                    ),
                    fix_op: None,
                });
            }
        }
    }
}

/// Finite differences on a possibly uneven grid (the last sample is the last frame).
fn diff6(vals: &[[f64; 6]], times: &[f64]) -> (Vec<[f64; 6]>, Vec<f64>) {
    let mut d = Vec::with_capacity(vals.len().saturating_sub(1));
    let mut tm = Vec::with_capacity(vals.len().saturating_sub(1));
    for i in 1..vals.len() {
        let dt = (times[i] - times[i - 1]).max(1e-9);
        let mut v = [0.0; 6];
        for (k, slot) in v.iter_mut().enumerate() {
            *slot = (vals[i][k] - vals[i - 1][k]) / dt;
        }
        d.push(v);
        tm.push(0.5 * (times[i] + times[i - 1]));
    }
    (d, tm)
}

fn vec3s(cam: &Value, key: &str) -> Vec<[f64; 3]> {
    cam.get(key)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| {
                    let v = v.as_array()?;
                    Some([v.first()?.as_f64()?, v.get(1)?.as_f64()?, v.get(2)?.as_f64()?])
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The steps of an eye track that are cuts: index k for a jump from sample k to k + 1.
pub fn camera_cuts(eye: &[[f64; 3]]) -> Vec<usize> {
    let steps: Vec<f64> = eye
        .windows(2)
        .map(|w| ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2) + (w[1][2] - w[0][2]).powi(2)).sqrt())
        .collect();
    if steps.is_empty() {
        return Vec::new();
    }
    let mut sorted = steps.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = sorted[sorted.len() / 2].max(1e-6);
    steps
        .iter()
        .enumerate()
        .filter(|(_, d)| **d > 50.0 && **d > 25.0 * median)
        .map(|(k, _)| k)
        .collect()
}

/// CAMERA-JERK from the 3D camera track (`camera`: frames, eye, look), when a canvas reported one.
pub fn camera3d_defects(manifest: &Value, fps: f64, out: &mut Vec<Defect>) {
    let Some(cam) = manifest.get("camera") else {
        return;
    };
    let frames: Vec<f64> = cam
        .get("frames")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default();
    let eye = vec3s(cam, "eye");
    let look = vec3s(cam, "look");
    let n = frames.len();
    if n < 12 || eye.len() != n || look.len() != n {
        return;
    }
    let fps = fps.max(1.0);
    let t: Vec<f64> = frames.iter().map(|f| f / fps).collect();
    let p: Vec<[f64; 6]> = (0..n)
        .map(|i| [eye[i][0], eye[i][1], eye[i][2], look[i][0], look[i][1], look[i][2]])
        .collect();
    let (v, tv) = diff6(&p, &t);
    let (a, ta) = diff6(&v, &tv);
    let (j, tj) = diff6(&a, &ta);
    let mag: Vec<f64> = j.iter().map(|x| x.iter().map(|c| c * c).sum::<f64>().sqrt()).collect();
    let stride = manifest.get("stride").and_then(Value::as_f64).unwrap_or(3.0).max(1.0);
    let per_second = (fps / stride).round().max(1.0) as usize;
    // A cut is not a jerk. A step that moves the eye more than 50 m and more than 25 times the
    // track's median step is a camera that jumped to another shot (the v7 film cuts from Earth's
    // debris to the title, 6 km away): jerk is measured within each shot, never across the boundary.
    let cuts = camera_cuts(&eye);
    // j[i] reads p[i..=i+3], so it crosses the step k -> k+1 when i <= k <= i + 2.
    let crosses = |i: usize| cuts.iter().any(|&k| i <= k && k <= i + 2);
    let mut flagged: Vec<(usize, f64, f64)> = Vec::new();
    for i in 0..mag.len() {
        if crosses(i) {
            continue;
        }
        let lo = i.saturating_sub(per_second);
        let hi = (i + per_second).min(mag.len() - 1);
        let mut around: Vec<f64> = (lo..=hi).filter(|k| k.abs_diff(i) > 2 && !crosses(*k)).map(|k| mag[k]).collect();
        if around.is_empty() {
            continue;
        }
        around.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        let median = around[around.len() / 2].max(0.05);
        let ratio = mag[i] / median;
        if mag[i] >= JERK_FLOOR && ratio >= JERK_RATIO {
            flagged.push((i, mag[i], ratio));
        }
    }
    // One defect per spike: neighbouring flagged samples are the same key.
    let mut groups: Vec<(usize, f64, f64)> = Vec::new();
    for f in flagged {
        match groups.last_mut() {
            Some(g) if f.0 <= g.0 + 3 => {
                if f.1 > g.1 {
                    *g = f;
                }
            }
            _ => groups.push(f),
        }
    }
    for (i, jerk, ratio) in groups {
        let at = tj[i];
        out.push(Defect {
            code: "CAMERA-JERK",
            severity: "error",
            comp: String::new(),
            layer: None,
            frame: Some((at * fps).round() as u32),
            evidence: json!({
                "track": "camera",
                "seconds": (at * 100.0).round() / 100.0,
                "jerk": (jerk * 100.0).round() / 100.0,
                "ratio_to_neighbourhood": (ratio * 10.0).round() / 10.0,
                "ratio_limit": JERK_RATIO,
            }),
            hint: format!(
                "the 3D camera's acceleration steps at {at:.2} s ({ratio:.1} times the jerk around it): that is a key the path hits instead of flowing through. Damp the keyed path (compose `dampedTrack`, sigma 0.4-0.6 s) rather than adding keys; see the camera-language skill"
            ),
            fix_op: None,
        });
    }
}

fn matrix_of(value: &Value) -> Option<[f64; 6]> {
    let arr = value.as_array()?;
    if arr.len() < 6 {
        return None;
    }
    let mut m = [0.0f64; 6];
    for (i, slot) in m.iter_mut().enumerate() {
        *slot = arr[i].as_f64()?;
    }
    Some(m)
}

fn same(a: &[f64; 6], b: &[f64; 6]) -> bool {
    a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() <= 1e-6)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A camera manifest at 60 fps, stride 3, from a path function of seconds.
    fn camera_manifest(path: impl Fn(f64) -> f64, seconds: f64) -> Value {
        let mut frames = Vec::new();
        let mut eye = Vec::new();
        let mut look = Vec::new();
        let mut f = 0u32;
        while f as f64 / 60.0 <= seconds {
            let x = path(f as f64 / 60.0);
            frames.push(f);
            eye.push(json!([x, 1.5, 3.0]));
            look.push(json!([x, 1.5, 0.0]));
            f += 3;
        }
        json!({"stride": 3, "tracks": [], "camera": {"frames": frames, "eye": eye, "look": look, "fov": []}})
    }

    #[test]
    fn camera_jerk_flags_an_acceleration_step_at_a_key() {
        // Accelerate to 1 unit/s by t = 2, then cruise: the step a spline leaves at a key.
        let kinked = |t: f64| if t < 2.0 { 0.25 * t * t } else { 1.0 + (t - 2.0) };
        let mut out = Vec::new();
        camera3d_defects(&camera_manifest(kinked, 4.0), 60.0, &mut out);
        let d = out.iter().find(|d| d.code == "CAMERA-JERK").expect("jerk");
        let at = d.evidence["seconds"].as_f64().unwrap();
        assert!((at - 2.0).abs() < 0.15, "{d:#?}");
    }

    #[test]
    fn camera_jerk_passes_a_smooth_move() {
        let eased = |t: f64| {
            let x = (t / 4.0).clamp(0.0, 1.0);
            3.0 * x * x * (3.0 - 2.0 * x)
        };
        let mut out = Vec::new();
        camera3d_defects(&camera_manifest(eased, 4.0), 60.0, &mut out);
        assert!(!out.iter().any(|d| d.code == "CAMERA-JERK"), "{out:#?}");
    }

    #[test]
    fn camera_jerk_ignores_a_manifest_without_a_camera() {
        let mut out = Vec::new();
        camera3d_defects(&json!({"stride": 3, "tracks": []}), 60.0, &mut out);
        assert!(out.is_empty());
    }

    fn manifest_with(runs: &[(&str, usize)]) -> Value {
        let mut frames = Vec::new();
        let mut index = 0u32;
        for (hash, count) in runs {
            for _ in 0..*count {
                frames.push(json!({
                    "frame": index,
                    "file": format!("frame-{index:06}.png"),
                    "sha256": hash,
                }));
                index += 1;
            }
        }
        json!({ "frames": frames })
    }

    #[test]
    fn a_frozen_head_is_an_error_and_says_why() {
        let m = manifest_with(&[("aaa", 19), ("bbb", 10)]);
        let mut out = Vec::new();
        frozen_runs(&m, &mut out);
        let d = out.iter().find(|d| d.code == "CAMERA-FROZEN").expect("frozen");
        assert_eq!(d.severity, "error");
        assert_eq!(d.evidence["identical_frames"], 19);
        assert_eq!(d.evidence["at_head"], true);
        assert!(d.hint.contains("pre-roll"), "{}", d.hint);
    }

    #[test]
    fn two_identical_frames_are_not_a_freeze() {
        // A pair of identical frames is a slow beat, not a stall: the threshold is three.
        let m = manifest_with(&[("aaa", 2), ("bbb", 1), ("ccc", 1), ("ddd", 1)]);
        let mut out = Vec::new();
        frozen_runs(&m, &mut out);
        assert!(out.is_empty(), "{out:#?}");
    }

    fn motion(track_id: &str, speeds: &[f64]) -> Value {
        // Build matrices from cumulative translation at the given per-frame speeds.
        let mut matrices = vec![[1.0, 0.0, 0.0, 1.0, 0.0, 0.0]];
        let mut frames = vec![0u32];
        let mut x = 0.0;
        for (i, speed) in speeds.iter().enumerate() {
            x += speed * 3.0;
            let mut m = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
            m[4] = x;
            matrices.push(m);
            frames.push(((i + 1) * 3) as u32);
        }
        json!({
            "stride": 3,
            "tracks": [{
                "id": track_id,
                "frames": frames,
                "matrices": matrices,
                "opacities": vec![1.0; matrices.len()],
            }]
        })
    }

    #[test]
    fn a_constant_velocity_move_is_reported_as_linear() {
        let m = motion("push", &[30.0; 10]);
        let mut out = Vec::new();
        motion_defects(&m, 60.0, &mut out);
        let d = out.iter().find(|d| d.code == "CAMERA-LINEAR").expect("linear");
        assert_eq!(d.severity, "error");
        assert!(d.hint.contains("motion-curves"));
    }

    #[test]
    fn a_fade_in_that_holds_its_matrix_is_not_a_freeze() {
        // An element arriving by opacity keeps one transform while it becomes visible; the picture
        // changes every frame, so this is an entrance, not a stall.
        let matrices = vec![[1.0, 0.0, 0.0, 1.0, 40.0, 300.0]; 6];
        let m = json!({
            "stride": 3,
            "tracks": [{
                "id": "fade",
                "frames": [0, 3, 6, 9, 12, 15],
                "matrices": matrices,
                "opacities": [0.0, 0.2, 0.45, 0.7, 0.9, 1.0],
            }]
        });
        let mut out = Vec::new();
        motion_defects(&m, 60.0, &mut out);
        assert!(
            !out.iter().any(|d| d.code == "CAMERA-FROZEN"),
            "{out:#?}"
        );
    }

    #[test]
    fn a_track_that_truly_stalls_is_still_a_freeze() {
        let matrices = vec![[1.0, 0.0, 0.0, 1.0, 40.0, 300.0]; 5];
        let m = json!({
            "stride": 3,
            "tracks": [{
                "id": "stall",
                "frames": [0, 3, 6, 9, 12],
                "matrices": matrices,
                "opacities": [1.0, 1.0, 1.0, 1.0, 1.0],
            }]
        });
        let mut out = Vec::new();
        motion_defects(&m, 60.0, &mut out);
        assert!(out.iter().any(|d| d.code == "CAMERA-FROZEN"), "{out:#?}");
    }

    #[test]
    fn a_bell_eased_move_is_not_linear() {
        // A bell: slow, fast, slow.
        let speeds = [2.0, 6.0, 14.0, 24.0, 30.0, 30.0, 24.0, 14.0, 6.0, 2.0];
        let m = motion("push", &speeds);
        let mut out = Vec::new();
        motion_defects(&m, 60.0, &mut out);
        assert!(
            !out.iter().any(|d| d.code == "CAMERA-LINEAR"),
            "an eased move must not be called linear: {out:#?}"
        );
    }

    #[test]
    fn a_speed_step_over_the_limit_is_an_acceleration_warning() {
        let m = motion("whip", &[2.0, 2.0, 40.0, 40.0]);
        let mut out = Vec::new();
        motion_defects(&m, 60.0, &mut out);
        let d = out.iter().find(|d| d.code == "CAMERA-ACCEL").expect("accel");
        assert_eq!(d.severity, "warn");
        assert!(d.evidence["ratio"].as_f64().unwrap() > 2.5);
    }
}
