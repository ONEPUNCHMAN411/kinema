//! Motion and transition detectors.
//!
//! The first two read one keyframed track at a time: a velocity kink, where the speed jumps
//! without a stop, and a move that starts or ends at full speed with no easing. The rest read
//! a join between two shots: whether both shots are on screen, whether both move, whether
//! their speeds match at the cut, and whether any frame is empty. The pixel side (a flash
//! frame, a blank render) is `kin strip`, not here.

use std::collections::HashSet;

use kinema_doc::{Doc, EvaluatedLayer, Layer, Prop};
use serde_json::json;

use super::{animated, travel, Defect};

/// A speed under this fraction of the track's peak counts as stopped.
const STILL: f64 = 0.02;
/// A stop must hold this many frames to be deliberate.
const STOP_FRAMES: usize = 3;
/// A frame-to-frame speed jump above this fraction of the peak is a kink.
const KINK_JUMP: f64 = 0.35;
/// A move whose end speed is above this fraction of the peak has no ease there.
const EDGE_SPEED: f64 = 0.10;
/// Moves shorter than this are too brief to read as an abrupt start.
const ABRUPT_MIN_S: f64 = 0.2;
/// Constant speed: the middle of the move never drops below this fraction of the peak.
const CONSTANT_SPEED: f64 = 0.85;
/// Tracks sampled in fewer frames than this are not measured.
const MIN_FRAMES: usize = 6;
/// A rotation track that travels more than this in total is a spinner, and loops on purpose.
const SPIN_DEG: f64 = 360.0;
/// Two shots whose out and in times are this close form a join.
const JOIN_GAP_S: f64 = 0.5;
/// The join window runs this far before the outgoing end and after the incoming start.
const JOIN_PAD_S: f64 = 0.4;
/// A layer covering this fraction of the comp is a shot.
const SHOT_COVER: f64 = 0.6;
/// A layer covering this fraction of the comp, and not part of the join, is a background.
const BACKGROUND_COVER: f64 = 0.9;
/// Speeds at the cut may differ by this fraction of the larger one.
const VEL_MATCH: f64 = 0.15;
/// The picture's summed speed may change by this fraction of its mean across a boundary before
/// the join reads as a stutter. Measured: a library push join changes it by 0.48 and is fine, so
/// the gate sits well above that; it fires when the motion collapses (or doubles), not when it
/// steps.
const JERK_STEP: f64 = 0.75;
/// Below this summed speed (px per frame) a join is a hold, and a hold is not a jerk.
const JERK_FLOOR: f64 = 4.0;
/// A move faster than this many pixels per frame at 1080p strobes without motion blur.
const STROBE_PX_1080: f64 = 60.0;
/// Shutter angles below this do not integrate a fast move.
const STROBE_SHUTTER: f64 = 90.0;
/// Below this opacity a layer does not count as on screen.
const ON_SCREEN_OPACITY: f64 = 0.01;

/// Run every motion and transition detector over one comp.
pub(super) fn motion(doc: &Doc, comp: &str, out: &mut Vec<Defect>) {
    let Ok(c) = doc.comp(comp) else { return };
    // EASE-FLAT already names a track whose easing is linear or symmetric on a long move. A
    // constant-speed track it reports is not reported again as an abrupt start.
    let mut flat = Vec::new();
    super::ease_flat(doc, comp, &mut flat);
    let flat_tracks: HashSet<(String, String)> = flat
        .iter()
        .filter_map(|d| {
            Some((
                d.layer.clone()?,
                d.evidence["property"].as_str()?.to_string(),
            ))
        })
        .collect();
    for layer in &c.layers {
        for (field, prop) in animated(layer) {
            if field == "opacity" {
                continue;
            }
            track_checks(doc, comp, layer, field, prop, &flat_tracks, out);
        }
    }
    join_checks(doc, comp, out);
    strobe(doc, comp, out);
}

fn track_checks(
    doc: &Doc,
    comp: &str,
    layer: &Layer,
    field: &'static str,
    prop: &Prop,
    flat: &HashSet<(String, String)>,
    out: &mut Vec<Defect>,
) {
    let Some(kfs) = prop.kf.as_ref() else { return };
    let fps = doc.fps.as_f64();
    let t0 = kfs.iter().map(|k| k.t).fold(f64::INFINITY, f64::min);
    let t1 = kfs.iter().map(|k| k.t).fold(f64::NEG_INFINITY, f64::max);
    if t1 <= t0 {
        return;
    }
    let times = frame_times(t0, t1, fps);
    if times.len() < MIN_FRAMES {
        return;
    }
    let Some(v) = speeds_at(doc, comp, layer, field, &times, fps) else {
        return;
    };
    let peak = v.iter().copied().fold(0.0, f64::max);
    if peak <= 1e-9 {
        return;
    }
    let kf_times: Vec<f64> = kfs.iter().map(|k| k.t).collect();
    kink(doc, comp, layer, field, &kf_times, &times, &v, peak, out);
    if flat.contains(&(layer.id.clone(), field.to_string())) {
        return;
    }
    if field == "transform.rotation" && spins(field, kfs) {
        return;
    }
    abrupt(doc, comp, layer, field, &times, &v, peak, out);
}

/// Velocity kinks: a speed jump across a keyframe above a third of the peak, that is not the start
/// or end of a stop held for three frames or more.
///
/// The comparison is made at the keyframes, not between every pair of frames. Within one segment a
/// track follows one ease from one pose to the next, so its sampled speed can only change as fast as
/// that ease curves; there is no break to find. Measured: a cubic-bezier ease over 18 frames at
/// 60 fps changes speed by about a third of its peak between two frames — `bezier(0.7,0,0.25,1)`
/// exits a push at 220 then 351 px per frame — and a steep ease stays steep at any length, so no
/// frame-by-frame threshold can separate that curve from a break. Comparing across keyframes is
/// also the only reading that does not depend on unrelated moves: the old frame-by-frame limit was
/// scaled by the number of moving frames in the whole track, so adding a second, unrelated move to
/// a layer made its already-smooth exit report a kink.
#[allow(clippy::too_many_arguments)]
fn kink(
    doc: &Doc,
    comp: &str,
    layer: &Layer,
    field: &str,
    kf_times: &[f64],
    times: &[f64],
    v: &[f64],
    peak: f64,
    out: &mut Vec<Defect>,
) {
    let still = |x: f64| x < STILL * peak;
    let run_fwd = |j: usize| (j..v.len()).take_while(|&k| still(v[k])).count();
    let run_back = |i: usize| (0..=i).rev().take_while(|&k| still(v[k])).count();
    let mut worst: Option<(usize, f64)> = None;
    let mut count = 0usize;
    for k in kf_times.iter().skip(1).take(kf_times.len().saturating_sub(2)) {
        // The first sample at or after the keyframe: the speed arriving is the pair before it, the
        // speed leaving is the pair that starts there.
        let split = times.partition_point(|t| *t < *k);
        if split == 0 || split >= v.len() {
            continue;
        }
        let (i, jump) = (split - 1, (v[split] - v[split - 1]).abs());
        if jump <= KINK_JUMP * peak {
            continue;
        }
        if run_fwd(split) >= STOP_FRAMES || run_back(i) >= STOP_FRAMES {
            continue;
        }
        count += 1;
        if worst.is_none_or(|(_, w)| jump > w) {
            worst = Some((i, jump));
        }
    }
    let Some((i, jump)) = worst else { return };
    let frame = frame_at(doc, times[i + 1]);
    out.push(Defect {
        code: "MOTION-KINK",
        severity: "warn",
        comp: comp.into(),
        layer: Some(layer.id.clone()),
        frame: Some(frame),
        evidence: json!({
            "property": field,
            "frame": frame,
            "speed_before": round4(v[i]),
            "speed_after": round4(v[i + 1]),
            "peak_speed": round4(peak),
            "jump_of_peak": round4(jump / peak),
            "kinks": count,
            "unit": unit(field),
        }),
        hint: "the speed jumps between two frames with no stop between them: a velocity discontinuity reads as a bump. Join the segments with a shared speed at each keyframe, or use one bell-shaped curve".into(),
        fix_op: None,
    });
}

/// A constant-speed move that starts or ends at full speed: the slide with no ease at either
/// end. A move that decelerates is eased, and is not reported.
#[allow(clippy::too_many_arguments)]
fn abrupt(
    doc: &Doc,
    comp: &str,
    layer: &Layer,
    field: &str,
    times: &[f64],
    v: &[f64],
    peak: f64,
    out: &mut Vec<Defect>,
) {
    let span = times[times.len() - 1] - times[0];
    if span <= ABRUPT_MIN_S {
        return;
    }
    let n = v.len();
    let edge = v[0].max(v[n - 1]);
    if edge <= EDGE_SPEED * peak {
        return;
    }
    // The middle of the move, ignoring the first and last tenth, must hold its speed.
    let lo = n / 10;
    let hi = n - n / 10;
    let middle = v[lo..hi].iter().copied().fold(f64::INFINITY, f64::min);
    if middle < CONSTANT_SPEED * peak {
        return;
    }
    let frame = frame_at(doc, times[0]);
    out.push(Defect {
        code: "MOTION-ABRUPT",
        severity: "warn",
        comp: comp.into(),
        layer: Some(layer.id.clone()),
        frame: Some(frame),
        evidence: json!({
            "property": field,
            "frame": frame,
            "speed_start": round4(v[0]),
            "speed_end": round4(v[n - 1]),
            "peak_speed": round4(peak),
            "duration_s": round3(span),
            "unit": unit(field),
        }),
        hint: "a constant-speed move with no ease at its start or end: the object is already at full speed on the first frame and still at full speed on the last. Ease in or out, or hold the start and end".into(),
        fix_op: None,
    });
}

/// Whether a rotation track travels more than a full turn in total.
fn spins(field: &str, kfs: &[kinema_doc::Keyframe]) -> bool {
    let total: f64 = kfs
        .windows(2)
        .map(|w| travel(field, &w[0].v, &w[1].v))
        .sum();
    total > SPIN_DEG
}

/// Two shots meeting at a cut: the outgoing layer's end and the incoming layer's start within
/// half a second, both covering most of the comp.
fn join_checks(doc: &Doc, comp: &str, out: &mut Vec<Defect>) {
    let Ok(c) = doc.comp(comp) else { return };
    let fps = doc.fps.as_f64();
    let area = c.size[0] as f64 * c.size[1] as f64;
    let size = c.size;
    for a in &c.layers {
        let a_end = a.start + a.duration;
        for b in &c.layers {
            if a.id == b.id || a.start >= b.start || (a_end - b.start).abs() > JOIN_GAP_S {
                continue;
            }
            let tb = (a_end + b.start) / 2.0;
            let (Some(ea), Some(eb)) = (sample_at(doc, comp, a, tb), sample_at(doc, comp, b, tb))
            else {
                continue;
            };
            if coverage(&ea, area) < SHOT_COVER || coverage(&eb, area) < SHOT_COVER {
                continue;
            }
            let ws = a_end - JOIN_PAD_S;
            let we = b.start + JOIN_PAD_S;
            let moves_a = moves_in(a, ws, we);
            let moves_b = moves_in(b, ws, we);
            if moves_a != moves_b {
                let (moving, still) = if moves_a {
                    (&a.id, &b.id)
                } else {
                    (&b.id, &a.id)
                };
                out.push(Defect {
                    code: "TRANS-ONESIDED",
                    severity: "error",
                    comp: comp.into(),
                    layer: Some(moving.clone()),
                    frame: Some(frame_at(doc, tb)),
                    evidence: json!({
                        "exit": a.id,
                        "entrance": b.id,
                        "moving": moving,
                        "still": still,
                        "window_s": [round3(ws), round3(we)],
                        "boundary_s": round3(tb),
                    }),
                    hint: "only one shot moves through the join: a whip that leaves a still shot, or a slide onto nothing. Give both shots a move in the same window at one speed, as transitions apply does".into(),
                    fix_op: None,
                });
            }
            if moves_a && moves_b {
                let sa = position_speed(doc, comp, a, tb, fps);
                let sb = position_speed(doc, comp, b, tb, fps);
                let larger = sa.max(sb);
                if larger > 1e-6 && (sa - sb).abs() > VEL_MATCH * larger {
                    out.push(Defect {
                        code: "TRANS-VELMATCH",
                        severity: "warn",
                        comp: comp.into(),
                        layer: Some(a.id.clone()),
                        frame: Some(frame_at(doc, tb)),
                        evidence: json!({
                            "exit": a.id,
                            "entrance": b.id,
                            "exit_speed": round4(sa),
                            "entrance_speed": round4(sb),
                            "unit": "px per frame",
                            "mismatch_of_larger": round4((sa - sb).abs() / larger),
                        }),
                        hint: "the two shots leave the cut at different speeds, so the seam jumps. Match them: the same speed profile on both sides, with the boundary at its midpoint".into(),
                        fix_op: None,
                    });
                }
            }
            // TRANS-JERK: what the eye tracks across a join is the picture's *total* motion, not
            // one shot's. A pair whose summed speed collapses or doubles in a single frame stutters
            // even when the two shots' own speeds match, which is what VELMATCH measures.
            let total_speed = |t: f64| -> f64 {
                c.layers
                    .iter()
                    .filter(|l| sample_at(doc, comp, l, t).is_some_and(|e| on_screen(&e, size)))
                    .map(|l| position_speed(doc, comp, l, t, fps))
                    .sum()
            };
            let before = total_speed(tb - 1.0 / fps);
            let after = total_speed(tb + 1.0 / fps);
            let mean = (before + after) / 2.0;
            if mean > JERK_FLOOR && (after - before).abs() > JERK_STEP * mean {
                out.push(Defect {
                    code: "TRANS-JERK",
                    severity: "warn",
                    comp: comp.into(),
                    layer: Some(a.id.clone()),
                    frame: Some(frame_at(doc, tb)),
                    evidence: json!({
                        "exit": a.id,
                        "entrance": b.id,
                        "boundary_s": round3(tb),
                        "motion_before": round2(before),
                        "motion_after": round2(after),
                        "change_of_mean": round2((after - before).abs() / mean),
                        "unit": "px per frame summed over the visible layers",
                    }),
                    hint: "the whole frame's motion stops or doubles in one frame at the cut, so the join reads as a stutter even if each shot's speed looks matched. Give the outgoing shot a longer deceleration and the incoming one a matching acceleration, as transitions apply does".into(),
                    fix_op: None,
                });
            }
            let dead: Vec<f64> = window_times(ws, we, fps)
                .into_iter()
                .filter(|&t| {
                    let shot = [a, b]
                        .iter()
                        .any(|l| sample_at(doc, comp, l, t).is_some_and(|e| on_screen(&e, size)));
                    if shot {
                        return false;
                    }
                    let background = c.layers.iter().any(|l| {
                        l.id != a.id
                            && l.id != b.id
                            && sample_at(doc, comp, l, t).is_some_and(|e| {
                                on_screen(&e, size) && coverage(&e, area) >= BACKGROUND_COVER
                            })
                    });
                    !background
                })
                .collect();
            if let Some(&first) = dead.first() {
                out.push(Defect {
                    code: "TRANS-DEAD",
                    severity: "error",
                    comp: comp.into(),
                    layer: Some(a.id.clone()),
                    frame: Some(frame_at(doc, first)),
                    evidence: json!({
                        "exit": a.id,
                        "entrance": b.id,
                        "dead_frames": dead.len(),
                        "first_dead_s": round3(first),
                        "window_s": [round3(ws), round3(we)],
                    }),
                    hint: "a frame at the join shows no shot and no full-frame background: the exit has left before the entrance arrives. Overlap the two shots so the entrance starts before the exit ends".into(),
                    fix_op: None,
                });
            }
        }
    }
}

/// A shot-level strobe: a layer moving faster than the 1080p limit, in a comp whose shutter is
/// too short to blur it.
fn strobe(doc: &Doc, comp: &str, out: &mut Vec<Defect>) {
    let Ok(c) = doc.comp(comp) else { return };
    if c.shutter >= STROBE_SHUTTER {
        return;
    }
    let fps = doc.fps.as_f64();
    let limit = STROBE_PX_1080 * c.size[1] as f64 / 1080.0;
    for layer in &c.layers {
        let Some(prop) = layer.transform.position.as_ref() else {
            continue;
        };
        let Some(kfs) = prop.kf.as_ref() else {
            continue;
        };
        let t0 = kfs.iter().map(|k| k.t).fold(f64::INFINITY, f64::min);
        let t1 = kfs.iter().map(|k| k.t).fold(f64::NEG_INFINITY, f64::max);
        if t1 <= t0 {
            continue;
        }
        let times = frame_times(t0, t1, fps);
        let Some(v) = speeds_at(doc, comp, layer, "transform.position", &times, fps) else {
            continue;
        };
        let Some((at, peak)) = v
            .iter()
            .copied()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1))
        else {
            continue;
        };
        if peak <= limit {
            continue;
        }
        out.push(Defect {
            code: "TRANS-STROBE",
            severity: "warn",
            comp: comp.into(),
            layer: Some(layer.id.clone()),
            frame: Some(frame_at(doc, times[at])),
            evidence: json!({
                "pixels_per_frame": round2(peak),
                "threshold_1080p": STROBE_PX_1080,
                "threshold": round2(limit),
                "shutter_deg": c.shutter,
                "fps": fps,
            }),
            hint: "this move is faster than the frame can hold without blur, and the shutter is too short to integrate it: it strobes at delivery. Set the comp shutter to 180 degrees, or 360 for a whip".into(),
            fix_op: Some(json!({
                "op": "set-prop",
                "path": format!("comp:{comp}/shutter"),
                "value": 180.0,
                "reason": "integrate the exposure with a 180 degree shutter",
            })),
        });
    }
}

/// Whether a layer has a keyframed position or scale that changes inside the window.
fn moves_in(layer: &Layer, ws: f64, we: f64) -> bool {
    animated(layer)
        .into_iter()
        .filter(|(field, _)| *field != "opacity")
        .any(|(field, prop)| {
            prop.kf.as_ref().is_some_and(|kfs| {
                kfs.windows(2).any(|w| {
                    let (lo, hi) = (w[0].t.min(w[1].t), w[0].t.max(w[1].t));
                    hi > ws && lo < we && travel(field, &w[0].v, &w[1].v) > 0.0
                })
            })
        })
}

/// Speed of a layer's position at a time, in pixels per frame, by a central difference.
fn position_speed(doc: &Doc, comp: &str, layer: &Layer, t: f64, fps: f64) -> f64 {
    let h = 1.0 / fps;
    let (Some(before), Some(after)) = (
        sample_at(doc, comp, layer, t - h),
        sample_at(doc, comp, layer, t + h),
    ) else {
        return 0.0;
    };
    let dx = after.position[0] - before.position[0];
    let dy = after.position[1] - before.position[1];
    (dx * dx + dy * dy).sqrt() / 2.0
}

/// Instantaneous speed at each sample time, per frame, from a forward difference over an
/// eighth of a frame. A bell sampled at only a dozen frames then reads as its curve, not as
/// the steps between its frames; a kink in the curve still shows at the sample it falls on.
fn speeds_at(
    doc: &Doc,
    comp: &str,
    layer: &Layer,
    field: &str,
    times: &[f64],
    fps: f64,
) -> Option<Vec<f64>> {
    let h = 1.0 / (8.0 * fps);
    times
        .iter()
        .map(|&t| {
            let a = components(doc, comp, layer, field, t)?;
            let b = components(doc, comp, layer, field, t + h)?;
            let d = a
                .iter()
                .zip(&b)
                .map(|(x, y)| (y - x).powi(2))
                .sum::<f64>()
                .sqrt();
            Some(d / h / fps)
        })
        .collect()
}

/// The components of one spatial property at a time.
fn components(doc: &Doc, comp: &str, layer: &Layer, field: &str, t: f64) -> Option<Vec<f64>> {
    sample_at(doc, comp, layer, t).map(|ev| match field {
        "transform.position" => ev.position.to_vec(),
        "transform.scale" => ev.scale.to_vec(),
        _ => vec![ev.rotation],
    })
}

/// Sample times from `a` to `b` at the comp frame rate, ending on `b`.
fn frame_times(a: f64, b: f64, fps: f64) -> Vec<f64> {
    let n = ((b - a) * fps).round().max(0.0) as usize;
    (0..=n).map(|k| (a + k as f64 / fps).min(b)).collect()
}

/// Times from `a` up to but not including `b`, one per frame.
fn window_times(a: f64, b: f64, fps: f64) -> Vec<f64> {
    let n = ((b - a) * fps - 1e-6).ceil().max(0.0) as usize;
    (0..n).map(|k| a + k as f64 / fps).collect()
}

fn sample_at(doc: &Doc, comp: &str, layer: &Layer, t: f64) -> Option<EvaluatedLayer> {
    doc.eval_layer(comp, layer, t).ok()
}

/// Fraction of the comp area the layer's box covers at its evaluated size.
fn coverage(ev: &EvaluatedLayer, area: f64) -> f64 {
    if area <= 0.0 {
        return 0.0;
    }
    ev.bbox[2] * ev.bbox[3] / area
}

/// Visible, opaque enough, and with a box that overlaps the comp frame.
fn on_screen(ev: &EvaluatedLayer, size: [u32; 2]) -> bool {
    let [x, y, w, h] = ev.bbox;
    let (cw, ch) = (size[0] as f64, size[1] as f64);
    ev.visible
        && ev.opacity > ON_SCREEN_OPACITY
        && x < cw
        && y < ch
        && x + w > 0.0
        && y + h > 0.0
        && w > 0.0
        && h > 0.0
}

fn frame_at(doc: &Doc, t: f64) -> u32 {
    doc.fps.ticks_to_frame(kinema_time::seconds_to_ticks(t))
}

fn unit(field: &str) -> &'static str {
    match field {
        "transform.position" => "px per frame",
        "transform.scale" => "scale per frame",
        _ => "deg per frame",
    }
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn round3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

fn round4(x: f64) -> f64 {
    (x * 10000.0).round() / 10000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinema_moves::{find_transition, transition::plan};
    use serde_json::Value;

    fn defects(doc: &Doc) -> Vec<Defect> {
        let mut out = Vec::new();
        motion(doc, "main", &mut out);
        out
    }

    fn has(found: &[Defect], code: &str) -> bool {
        found.iter().any(|d| d.code == code)
    }

    /// A starter doc whose `main` comp holds only the layers given, in order.
    fn doc_with(layers: Vec<Value>) -> Doc {
        let mut doc = Doc::starter();
        let comp = doc.comps.get_mut("main").unwrap();
        comp.layers.clear();
        for l in layers {
            comp.layers.push(serde_json::from_value(l).unwrap());
        }
        doc
    }

    fn solid(id: &str, start: f64, duration: f64) -> Value {
        json!({"id": id, "kind": "solid", "start": start, "duration": duration, "solid": {"color": "#202020"}})
    }

    /// Two full-frame shots meeting at 1.4 s (out) and 1.0 s (in), as the transition library
    /// sees them: shot A runs 0 to 1.4 s and shot B runs 1.0 to 3.0 s.
    fn two_shots() -> Doc {
        doc_with(vec![solid("shot-a", 0.0, 1.4), solid("shot-b", 1.0, 2.0)])
    }

    fn apply_ops(doc: &mut Doc, ops: &[Value]) {
        for op in ops {
            let op: kinema_doc::Op = serde_json::from_value(op.clone()).unwrap();
            doc.apply(&op).unwrap();
        }
    }

    #[test]
    fn a_push_join_from_the_library_passes_the_transition_checks() {
        let mut doc = two_shots();
        let push = find_transition("push-left").unwrap();
        let p = plan(push, &doc, "main", "shot-a", "shot-b", 1.0, 0.4).unwrap();
        apply_ops(&mut doc, &p.ops);
        let found = defects(&doc);
        for code in [
            "MOTION-KINK",
            "TRANS-ONESIDED",
            "TRANS-VELMATCH",
            "TRANS-DEAD",
            "TRANS-STROBE",
            "TRANS-JERK",
        ] {
            assert!(!has(&found, code), "{code} fired on a good join: {found:?}");
        }
    }

    #[test]
    fn an_exit_only_whip_fails_one_sided() {
        let mut doc = two_shots();
        let push = find_transition("push-left").unwrap();
        let p = plan(push, &doc, "main", "shot-a", "shot-b", 1.0, 0.4).unwrap();
        let exit: Vec<Value> = p
            .ops
            .iter()
            .filter(|o| o["path"].as_str().unwrap().contains("layer:shot-a"))
            .cloned()
            .collect();
        apply_ops(&mut doc, &exit);
        let found = defects(&doc);
        let d = found
            .iter()
            .find(|d| d.code == "TRANS-ONESIDED")
            .expect("TRANS-ONESIDED");
        assert_eq!(d.severity, "error");
        assert_eq!(d.evidence["moving"], "shot-a");
        assert_eq!(d.evidence["still"], "shot-b");
    }

    #[test]
    fn a_gap_between_shots_fails_dead() {
        let doc = doc_with(vec![solid("shot-a", 0.0, 1.0), solid("shot-b", 1.3, 2.0)]);
        let found = defects(&doc);
        let d = found
            .iter()
            .find(|d| d.code == "TRANS-DEAD")
            .expect("TRANS-DEAD");
        assert_eq!(d.severity, "error");
        let first = d.evidence["first_dead_s"].as_f64().unwrap();
        assert!((first - 1.0).abs() < 0.05, "first dead frame at {first}");
    }

    #[test]
    fn a_hard_cut_between_static_shots_is_clean() {
        let doc = doc_with(vec![solid("shot-a", 0.0, 1.0), solid("shot-b", 1.0, 2.0)]);
        let found = defects(&doc);
        for code in ["TRANS-ONESIDED", "TRANS-DEAD", "TRANS-VELMATCH"] {
            assert!(!has(&found, code), "{code} fired on a hard cut");
        }
    }

    #[test]
    fn a_fast_move_without_a_shutter_fails_strobe() {
        let mut doc = doc_with(vec![solid("runner", 0.0, 1.0)]);
        doc.comps.get_mut("main").unwrap().shutter = 0.0;
        let layer = &mut doc.comps.get_mut("main").unwrap().layers[0];
        layer.transform.position = Some(
            serde_json::from_value(
                json!({"kf": [[0.0, [0.0, 540.0]], [0.5, [2000.0, 540.0]]], "ease": "linear"}),
            )
            .unwrap(),
        );
        let found = defects(&doc);
        let d = found
            .iter()
            .find(|d| d.code == "TRANS-STROBE")
            .expect("TRANS-STROBE");
        assert!(d.evidence["pixels_per_frame"].as_f64().unwrap() > 60.0);
        let op: kinema_doc::Op = serde_json::from_value(d.fix_op.clone().unwrap()).unwrap();
        doc.apply(&op).unwrap();
        assert!(!has(&defects(&doc), "TRANS-STROBE"));
    }

    #[test]
    fn a_constant_speed_slide_built_from_short_segments_fails_abrupt() {
        // Four 0.15 s linear segments of 15 px: EASE-FLAT sees no long segment, but the move
        // is 0.6 s of constant speed, at full speed on its first and last frame.
        let mut doc = doc_with(vec![solid("slider", 0.0, 2.0)]);
        let layer = &mut doc.comps.get_mut("main").unwrap().layers[0];
        layer.transform.position = Some(
            serde_json::from_value(json!({"kf": [
                [0.0, [100.0, 540.0]], [0.15, [115.0, 540.0]], [0.3, [130.0, 540.0]],
                [0.45, [145.0, 540.0]], [0.6, [160.0, 540.0]]
            ], "ease": "linear"}))
            .unwrap(),
        );
        let found = defects(&doc);
        assert!(has(&found, "MOTION-ABRUPT"), "{found:?}");
        assert!(!has(&found, "EASE-FLAT"));
    }

    #[test]
    fn a_one_second_linear_slide_is_reported_once_by_ease_flat() {
        let mut doc = doc_with(vec![solid("slider", 0.0, 2.0)]);
        let layer = &mut doc.comps.get_mut("main").unwrap().layers[0];
        layer.transform.position = Some(
            serde_json::from_value(
                json!({"kf": [[0.0, [0.0, 540.0]], [1.0, [600.0, 540.0]]], "ease": "linear"}),
            )
            .unwrap(),
        );
        let mut all = Vec::new();
        super::super::ease_flat(&doc, "main", &mut all);
        assert!(has(&all, "EASE-FLAT"));
        assert!(
            !has(&defects(&doc), "MOTION-ABRUPT"),
            "EASE-FLAT already reports it"
        );
    }

    #[test]
    fn an_eased_move_passes_kink() {
        let mut doc = doc_with(vec![solid("slider", 0.0, 2.0)]);
        let layer = &mut doc.comps.get_mut("main").unwrap().layers[0];
        layer.transform.position = Some(
            serde_json::from_value(json!({"kf": [[0.0, [0.0, 540.0]], [1.0, [600.0, 540.0]]], "ease": "bezier(0.65,0,0.35,1)"}))
                .unwrap(),
        );
        let found = defects(&doc);
        assert!(!has(&found, "MOTION-KINK"), "{found:?}");
        assert!(!has(&found, "MOTION-ABRUPT"), "{found:?}");
    }

    #[test]
    fn a_kink_between_two_segments_is_caught() {
        // Speed 0 -> 100 px/s, then a jump to 400 px/s at the keyframe with no stop.
        let mut doc = doc_with(vec![solid("slider", 0.0, 3.0)]);
        let layer = &mut doc.comps.get_mut("main").unwrap().layers[0];
        layer.transform.position = Some(
            serde_json::from_value(json!({"kf": [
                [0.0, [0.0, 540.0]], [1.0, [100.0, 540.0]], [2.0, [500.0, 540.0]]
            ], "ease": "linear"}))
            .unwrap(),
        );
        let found = defects(&doc);
        assert!(has(&found, "MOTION-KINK"), "{found:?}");
    }

    /// The film's push exit: 1920 px in 18 frames at 60 fps on `bezier(0.7,0,0.25,1)`, sampled at
    /// 220 then 351 px per frame. That is one ease curving hard, not a break, and the verdict must
    /// not change because the same track also carries an unrelated move in its first 24 frames.
    #[test]
    fn a_steep_ease_is_not_a_kink_and_another_move_does_not_change_that() {
        let with_two = json!({
            "kf": [
                [0.0, [2880.0, 540.0]],
                [0.4, [960.0, 540.0]],
                [2.0, [960.0, 540.0]],
                [2.3, [-960.0, 540.0]]
            ],
            "ease": "bezier(0.7,0,0.25,1)"
        });
        let mut doc = doc_with(vec![solid("shot", 0.0, 3.0)]);
        let layer = &mut doc.comps.get_mut("main").unwrap().layers[0];
        layer.transform.position = Some(serde_json::from_value(with_two.clone()).unwrap());
        let found = defects(&doc);
        assert!(!has(&found, "MOTION-KINK"), "a steep ease on a two-move track: {found:?}");

        // The exit alone, over the same window: the old frame-by-frame limit scaled with the whole
        // track's moving frames, so it reported the exit here and not there.
        let mut doc = doc_with(vec![solid("shot", 2.0, 1.0)]);
        let layer = &mut doc.comps.get_mut("main").unwrap().layers[0];
        layer.transform.position = Some(
            serde_json::from_value(json!({
                "kf": [[2.0, [960.0, 540.0]], [2.3, [-960.0, 540.0]]],
                "ease": "bezier(0.7,0,0.25,1)"
            }))
            .unwrap(),
        );
        let found = defects(&doc);
        assert!(!has(&found, "MOTION-KINK"), "the exit on its own: {found:?}");
    }

    #[test]
    fn mismatched_speeds_at_the_cut_fail_velmatch() {
        let doc = doc_with(vec![
            json!({"id": "shot-a", "kind": "solid", "start": 0.0, "duration": 1.4, "solid": {"color": "#202020"},
                   "transform": {"position": {"kf": [[1.0, [960.0, 540.0]], [1.4, [-960.0, 540.0]]], "ease": "linear"}}}),
            json!({"id": "shot-b", "kind": "solid", "start": 1.0, "duration": 2.0, "solid": {"color": "#404040"},
                   "transform": {"position": {"kf": [[1.0, [2880.0, 540.0]], [1.4, [1920.0, 540.0]]], "ease": "linear"}}}),
        ]);
        let found = defects(&doc);
        let d = found
            .iter()
            .find(|d| d.code == "TRANS-VELMATCH")
            .expect("TRANS-VELMATCH");
        assert_eq!(d.severity, "warn");
    }
    #[test]
    fn a_join_that_stops_the_picture_dead_fails_jerk() {
        // A keeps sliding through its exit while B is still parked, so the frame's total motion
        // drops to nothing in one frame at the boundary.
        let doc = doc_with(vec![
            json!({"id": "shot-a", "kind": "solid", "start": 0.0, "duration": 1.2, "solid": {"color": "#202020"},
                   "transform": {"position": {"kf": [[0.2, [960.0, 540.0]], [1.2, [-400.0, 540.0]]], "ease": "linear"}}}),
            json!({"id": "shot-b", "kind": "solid", "start": 1.2, "duration": 1.5, "solid": {"color": "#404040"},
                   "transform": {"position": {"kf": [[1.2, [960.0, 540.0]], [1.5, [960.0, 540.0]], [2.4, [1600.0, 540.0]]], "ease": "linear"}}}),
        ]);
        let found = defects(&doc);
        let d = found
            .iter()
            .find(|d| d.code == "TRANS-JERK")
            .expect("TRANS-JERK");
        assert_eq!(d.severity, "warn");
        assert!(d.evidence["motion_before"].as_f64().unwrap() > 1.0);
        assert!(d.evidence["motion_after"].as_f64().unwrap() < 1.0);
        assert!(d.evidence["change_of_mean"].as_f64().unwrap() > 0.75);
    }

    #[test]
    fn a_pair_whose_motion_carries_across_the_cut_is_not_a_jerk() {
        // A decelerates into the boundary while B accelerates out of it: the sum holds.
        let doc = doc_with(vec![
            json!({"id": "shot-a", "kind": "solid", "start": 0.0, "duration": 1.4, "solid": {"color": "#202020"},
                   "transform": {"position": {"kf": [[0.6, [960.0, 540.0]], [1.4, [200.0, 540.0]]], "ease": "bezier(0.65,0,0.35,1)"}}}),
            json!({"id": "shot-b", "kind": "solid", "start": 1.0, "duration": 2.0, "solid": {"color": "#404040"},
                   "transform": {"position": {"kf": [[1.0, [960.0, 540.0]], [1.8, [1720.0, 540.0]]], "ease": "bezier(0.65,0,0.35,1)"}}}),
        ]);
        assert!(!has(&defects(&doc), "TRANS-JERK"));
    }
}

