//! Transitions: one recipe that moves two shots together.
//!
//! A transition is two stage lists over one window. `out` is the exit on the outgoing shot and
//! `in` is the entrance on the incoming shot. The stages are paired by index and share one easing,
//! so at every instant both shots move with the same edge speed: a push slides both shots as one
//! strip, and the seam between them never runs ahead of either side. A whip is the same strip with
//! a full shutter and a sharper ease. A scale-through and a cross-dolly change scale and opacity by
//! equal amounts on each side.
//!
//! The ops write whole tracks, the same as `kin moves apply`. Keys of an existing track that fall
//! outside the window are kept, so two transitions chained on one layer (its entrance, then its
//! exit) do not overwrite each other. The measured speeds come from the ops themselves, evaluated
//! with the document's own keyframe evaluator, so `continuity` describes what will render.

use crate::{ease_ok, kebab, Error, Stage};
use kinema_doc::{Doc, Ease, EvaluatedLayer, Layer, Prop};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::OnceLock;

const BUNDLED: &str = include_str!("../assets/transitions.json");

/// Where transitions are written down; the same page as the moves.
pub const TRANSITION_DOC: &str = crate::MOVE_DOC;

/// Speed match must sit under this fraction of the peak, or the apply is refused.
pub const MAX_SPEED_MISMATCH: f64 = 0.02;

/// Instants sampled across the window for the speed match.
const SAMPLES: usize = 200;

const EPS: f64 = 1e-9;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    pub id: String,
    pub title: String,
    pub family: String,
    pub summary: String,
    pub when: String,
    /// Minimum and maximum duration in seconds.
    pub duration: [f64; 2],
    pub default_duration: f64,
    /// Frames the two shots must both be on screen inside the window.
    pub overlap_frames: u32,
    /// Shutter angle for the comp while the transition runs. The shutter is comp-wide.
    pub shutter: u32,
    pub ease: String,
    /// `any`, or `in-above` when the incoming shot must sit above the outgoing one.
    pub stack: String,
    /// Exit stages for the outgoing shot.
    pub out: Vec<Stage>,
    /// Entrance stages for the incoming shot.
    #[serde(rename = "in")]
    pub inn: Vec<Stage>,
    #[serde(default)]
    pub sound: String,
    #[serde(default)]
    pub notes: Vec<String>,
}

/// The bundled transition library, parsed once.
pub fn transitions() -> &'static [Transition] {
    static LIB: OnceLock<Vec<Transition>> = OnceLock::new();
    LIB.get_or_init(|| {
        serde_json::from_str(BUNDLED).expect("the bundled transition library is valid JSON")
    })
}

pub fn find_transition(id: &str) -> Option<&'static Transition> {
    transitions().iter().find(|t| t.id == id)
}

/// Everything wrong with the transition library, or with a pack a caller loaded.
pub fn vet_transitions(library: &[Transition]) -> Vec<String> {
    let mut problems = Vec::new();
    if library.is_empty() {
        problems.push("the transition library is empty".into());
    }
    let mut seen = BTreeSet::new();
    for t in library {
        let at = |field: &str| format!("transition `{}`: {field}", t.id);
        if !kebab(&t.id) {
            problems.push(at(
                "id must be lowercase letters, digits and single hyphens",
            ));
        }
        if !seen.insert(t.id.as_str()) {
            problems.push(at("id is used twice"));
        }
        if t.family != "transition" {
            problems.push(at("family must be `transition`"));
        }
        if t.duration[0] <= 0.0 || t.duration[1] < t.duration[0] {
            problems.push(at("duration must be a positive [min, max]"));
        } else if t.default_duration < t.duration[0] || t.default_duration > t.duration[1] {
            problems.push(at("default_duration is outside [min, max]"));
        }
        if !ease_ok(&t.ease) {
            problems.push(at(&format!(
                "ease `{}` is not linear, hold or bezier(x1,y1,x2,y2)",
                t.ease
            )));
        }
        if !matches!(t.stack.as_str(), "any" | "in-above") {
            problems.push(at("stack must be `any` or `in-above`"));
        }
        if t.overlap_frames == 0 {
            problems.push(at("overlap_frames must be at least 1"));
        }
        if t.shutter > 360 {
            problems.push(at("shutter must be between 0 and 360"));
        }
        if t.title.trim().is_empty() || t.summary.trim().is_empty() {
            problems.push(at("title and summary must not be empty"));
        }
        if t.out.len() < 2 || t.inn.len() < 2 {
            problems.push(at("each side needs at least two stages"));
        }
        if t.out.len() != t.inn.len() || t.out.iter().zip(&t.inn).any(|(a, b)| a.at != b.at) {
            problems.push(at(
                "out and in must share the same `at` grid so they pair up",
            ));
        }
        for (side, stages) in [("out", &t.out), ("in", &t.inn)] {
            let mut last = -1.0;
            for (i, s) in stages.iter().enumerate() {
                if !(0.0..=1.0).contains(&s.at) || s.at <= last {
                    problems.push(at(&format!("{side} stage {i} has a non-increasing `at`")));
                }
                last = s.at;
                if !s.scale.is_finite() || s.scale <= 0.0 {
                    problems.push(at(&format!("{side} stage {i} has a non-positive scale")));
                }
                if !(0.0..=1.0).contains(&s.opacity) {
                    problems.push(at(&format!("{side} stage {i} has an opacity outside 0..1")));
                }
                if !s.pos.iter().all(|v| v.is_finite()) || !s.at.is_finite() {
                    problems.push(at(&format!("{side} stage {i} has a non-finite value")));
                }
                if s.rotation != 0.0 {
                    problems.push(at(&format!("{side} stage {i}: transitions do not rotate")));
                }
            }
            if let (Some(first), Some(last)) = (stages.first(), stages.last()) {
                if first.at != 0.0 || last.at != 1.0 {
                    problems.push(at(&format!("{side} stages must start at 0 and end at 1")));
                }
            }
        }
    }
    problems
}

/// What one shot is doing at one instant: a position offset in comp pixels, a scale multiplier
/// and an opacity multiplier.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    pub opacity: f64,
}

/// The stage list evaluated `t` seconds into a window `duration` long. Each segment eases on its
/// own, the same as a keyframed track in the document. `unit` scales the 1080p stage positions.
pub fn pose_at(stages: &[Stage], ease: &Ease, duration: f64, t: f64, unit: [f64; 2]) -> Pose {
    let s = (t / duration).clamp(0.0, 1.0);
    let lerp = |get: &dyn Fn(&Stage) -> f64| -> f64 {
        if s <= stages[0].at {
            return get(&stages[0]);
        }
        for w in stages.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if s >= a.at && s <= b.at {
                let span = (b.at - a.at).max(f64::EPSILON);
                let u = ease.apply((s - a.at) / span);
                return get(a) + (get(b) - get(a)) * u;
            }
        }
        get(stages.last().expect("a side has at least two stages"))
    };
    Pose {
        x: lerp(&|st| st.pos[0] * unit[0]),
        y: lerp(&|st| st.pos[1] * unit[1]),
        scale: lerp(&|st| st.scale),
        opacity: lerp(&|st| st.opacity),
    }
}

/// Edge speed (px/s) and opacity rate (1/s) at `n` evenly spaced instants across the window,
/// by central differences of `sample`, which takes seconds into the window. The edge speed is
/// the speed of the position plus the scale rate times half the comp width, so a zoom and a
/// slide are measured in the same unit.
pub fn rates(
    sample: &dyn Fn(f64) -> Result<Pose, Error>,
    duration: f64,
    half_width: f64,
    n: usize,
) -> Result<Vec<(f64, f64)>, Error> {
    let h = duration * 1e-3;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = duration * i as f64 / (n.max(2) - 1) as f64;
        let a = (t - h).max(0.0);
        let b = (t + h).min(duration);
        let (pa, pb) = (sample(a)?, sample(b)?);
        let dt = (b - a).max(EPS);
        let vx = (pb.x - pa.x) / dt;
        let vy = (pb.y - pa.y) / dt;
        let vs = (pb.scale - pa.scale) / dt;
        let vo = (pb.opacity - pa.opacity) / dt;
        out.push(((vx * vx + vy * vy).sqrt() + vs.abs() * half_width, vo.abs()));
    }
    Ok(out)
}

/// The worst difference between two sides, as a fraction of the larger peak: first the edge
/// speed, then the opacity rate.
pub fn match_errors(a: &[(f64, f64)], b: &[(f64, f64)]) -> (f64, f64) {
    let peak = |v: &[(f64, f64)], k: usize| {
        v.iter()
            .map(|x| if k == 0 { x.0 } else { x.1 })
            .fold(0.0_f64, f64::max)
    };
    let speed_scale = peak(a, 0).max(peak(b, 0)).max(EPS);
    let op_scale = peak(a, 1).max(peak(b, 1)).max(EPS);
    let speed = a
        .iter()
        .zip(b)
        .map(|(x, y)| (x.0 - y.0).abs())
        .fold(0.0_f64, f64::max)
        / speed_scale;
    let opacity = a
        .iter()
        .zip(b)
        .map(|(x, y)| (x.1 - y.1).abs())
        .fold(0.0_f64, f64::max)
        / op_scale;
    (speed, opacity)
}

/// Which side of the pair a stage list belongs to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Side {
    Out,
    In,
}

/// The recipe's own speeds for one side, in comp pixels for a comp `size` wide and high.
pub fn recipe_rates(
    t: &Transition,
    side: Side,
    size: [u32; 2],
    n: usize,
) -> Result<Vec<(f64, f64)>, Error> {
    let ease = Ease::parse(Some(&t.ease));
    let unit = [size[0] as f64 / 1920.0, size[1] as f64 / 1080.0];
    let stages = match side {
        Side::Out => &t.out,
        Side::In => &t.inn,
    };
    let d = t.default_duration;
    rates(
        &|s| Ok(pose_at(stages, &ease, d, s, unit)),
        d,
        size[0] as f64 / 2.0,
        n,
    )
}

/// The planned transition: the ops, the window and the measured continuity.
#[derive(Debug, Clone)]
pub struct Plan {
    pub ops: Vec<Value>,
    pub continuity: Continuity,
    pub shutter_before: f64,
    pub shutter_after: f64,
    pub incoming_above_outgoing: bool,
}

/// Speeds of one side, measured from its ops.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SideSpeed {
    pub peak_px_s: f64,
    pub at_start_px_s: f64,
    pub at_end_px_s: f64,
    pub peak_opacity_per_s: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Continuity {
    pub speed_match_error: f64,
    pub opacity_match_error: f64,
    pub limit: f64,
    pub out: SideSpeed,
    #[serde(rename = "in")]
    pub inn: SideSpeed,
}

fn side_speed(r: &[(f64, f64)]) -> SideSpeed {
    SideSpeed {
        peak_px_s: round1(r.iter().map(|x| x.0).fold(0.0, f64::max)),
        at_start_px_s: round1(r.first().map(|x| x.0).unwrap_or(0.0)),
        at_end_px_s: round1(r.last().map(|x| x.0).unwrap_or(0.0)),
        peak_opacity_per_s: round3(r.iter().map(|x| x.1).fold(0.0, f64::max)),
    }
}

/// Plan the pair. Refuses a window the shots cannot cover, a stack the recipe does not allow,
/// and any pair whose speeds differ by the limit or more.
pub fn plan(
    t: &Transition,
    doc: &Doc,
    comp: &str,
    out_id: &str,
    in_id: &str,
    at: f64,
    duration: f64,
) -> Result<Plan, Error> {
    if duration < t.duration[0] || duration > t.duration[1] {
        return Err(Error::BadDuration {
            id: t.id.clone(),
            duration,
            min: t.duration[0],
            max: t.duration[1],
        });
    }
    if out_id == in_id {
        return Err(Error::BadTransitionWindow(format!(
            "`{out_id}` is both shots; name two different layers"
        )));
    }
    let c = doc
        .comp(comp)
        .map_err(|_| Error::BadComposition(comp.to_string()))?;
    let a = doc
        .layer(comp, out_id)
        .map_err(|_| Error::UnknownLayer(out_id.to_string()))?;
    let b = doc
        .layer(comp, in_id)
        .map_err(|_| Error::UnknownLayer(in_id.to_string()))?;
    let end = at + duration;
    if a.start > at + EPS || a.start + a.duration < end - EPS {
        return Err(Error::BadTransitionWindow(format!(
            "`{out_id}` runs {} to {} s, but the outgoing shot must stay on screen from {at} to {end} s",
            a.start,
            a.start + a.duration
        )));
    }
    if b.start > at + EPS {
        return Err(Error::BadTransitionWindow(format!(
            "`{in_id}` starts at {} s, after the cut at {at} s; the incoming shot must be on screen at the cut",
            b.start
        )));
    }
    let frames = duration * doc.fps.as_f64();
    if frames + 1e-6 < f64::from(t.overlap_frames) {
        return Err(Error::BadTransitionWindow(format!(
            "a {duration} s window is {frames:.1} frames and `{}` needs {} frames with both shots on screen",
            t.id, t.overlap_frames
        )));
    }
    let ia = c.layers.iter().position(|l| l.id == out_id).unwrap_or(0);
    let ib = c.layers.iter().position(|l| l.id == in_id).unwrap_or(0);
    // A later layer in the list draws on top of an earlier one.
    let incoming_above = ib > ia;
    if t.stack == "in-above" && !incoming_above {
        return Err(Error::BadTransitionWindow(format!(
            "`{in_id}` must sit above `{out_id}` for {}, or it is hidden under the outgoing shot; move it up the layer stack",
            t.id
        )));
    }
    let size = c.size;
    let unit = [size[0] as f64 / 1920.0, size[1] as f64 / 1080.0];
    let ease = t.ease.clone();
    let mut ops = Vec::new();
    ops.extend(side_ops(
        doc, comp, a, &t.out, at, duration, unit, &ease, &t.id, "exit",
    )?);
    ops.extend(side_ops(
        doc, comp, b, &t.inn, at, duration, unit, &ease, &t.id, "entrance",
    )?);
    let shutter_before = c.shutter;
    if c.shutter < f64::from(t.shutter) {
        ops.push(json!({
            "op": "set-prop",
            "path": format!("comp:{comp}/shutter"),
            "value": f64::from(t.shutter),
            "reason": format!("transition {}: a {} degree shutter for the window; the shutter is comp-wide, so it rises to the recipe and never falls", t.id, t.shutter),
        }));
    }
    let shutter_after = shutter_before.max(f64::from(t.shutter));
    let half_w = size[0] as f64 / 2.0;
    let ra = measured(
        &ops,
        &format!("comp:{comp}/layer:{out_id}"),
        doc,
        at,
        duration,
        half_w,
    )?;
    let rb = measured(
        &ops,
        &format!("comp:{comp}/layer:{in_id}"),
        doc,
        at,
        duration,
        half_w,
    )?;
    let (speed_err, op_err) = match_errors(&ra, &rb);
    if speed_err >= MAX_SPEED_MISMATCH || op_err >= MAX_SPEED_MISMATCH {
        return Err(Error::SpeedMismatch(speed_err.max(op_err)));
    }
    let continuity = Continuity {
        speed_match_error: round4(speed_err),
        opacity_match_error: round4(op_err),
        limit: MAX_SPEED_MISMATCH,
        out: side_speed(&ra),
        inn: side_speed(&rb),
    };
    Ok(Plan {
        ops,
        continuity,
        shutter_before,
        shutter_after,
        incoming_above_outgoing: incoming_above,
    })
}

/// The set-prop ops for one side: position, scale and opacity, whichever the stages move.
#[allow(clippy::too_many_arguments)]
fn side_ops(
    doc: &Doc,
    comp: &str,
    layer: &Layer,
    stages: &[Stage],
    at: f64,
    duration: f64,
    unit: [f64; 2],
    ease: &str,
    id: &str,
    role: &str,
) -> Result<Vec<Value>, Error> {
    let ev: EvaluatedLayer = doc
        .eval_layer(comp, layer, at)
        .map_err(|e| Error::Eval(format!("{e:?}")))?;
    let end = at + duration;
    let mut ops = Vec::new();
    let reason = |leaf: &str| format!("transition {id}: {role} of {} ({leaf})", layer.id);
    if stages.iter().any(|s| s.pos != [0.0, 0.0]) {
        let new: Vec<(f64, Value)> = stages
            .iter()
            .map(|s| {
                (
                    round4(at + duration * s.at),
                    json!([
                        round3(ev.position[0] + s.pos[0] * unit[0]),
                        round3(ev.position[1] + s.pos[1] * unit[1])
                    ]),
                )
            })
            .collect();
        ops.push(track_op(
            comp,
            layer,
            "transform.position",
            layer.transform.position.as_ref(),
            new,
            ease,
            at,
            end,
            reason("position"),
        ));
    }
    if stages.iter().any(|s| s.scale != 1.0) {
        let new: Vec<(f64, Value)> = stages
            .iter()
            .map(|s| {
                (
                    round4(at + duration * s.at),
                    json!([round3(ev.scale[0] * s.scale), round3(ev.scale[1] * s.scale)]),
                )
            })
            .collect();
        ops.push(track_op(
            comp,
            layer,
            "transform.scale",
            layer.transform.scale.as_ref(),
            new,
            ease,
            at,
            end,
            reason("scale"),
        ));
    }
    if stages.iter().any(|s| s.opacity != 1.0) {
        let new: Vec<(f64, Value)> = stages
            .iter()
            .map(|s| {
                (
                    round4(at + duration * s.at),
                    json!(round3(ev.opacity * s.opacity)),
                )
            })
            .collect();
        ops.push(track_op(
            comp,
            layer,
            "opacity",
            Some(&layer.opacity),
            new,
            ease,
            at,
            end,
            reason("opacity"),
        ));
    }
    Ok(ops)
}

/// One whole track: the keys of the existing track outside the window, then the new keys.
#[allow(clippy::too_many_arguments)]
fn track_op(
    comp: &str,
    layer: &Layer,
    leaf: &str,
    current: Option<&Prop>,
    new: Vec<(f64, Value)>,
    ease: &str,
    at: f64,
    end: f64,
    reason: String,
) -> Value {
    let mut keys: Vec<(f64, Value)> = Vec::new();
    if let Some(kfs) = current.and_then(|p| p.kf.as_ref()) {
        for k in kfs {
            if k.t < at - EPS || k.t > end + EPS {
                keys.push((k.t, k.v.clone()));
            }
        }
    }
    keys.extend(new);
    keys.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let pairs: Vec<Value> = keys.into_iter().map(|(t, v)| json!([t, v])).collect();
    json!({
        "op": "set-prop",
        "path": format!("comp:{comp}/layer:{}/{leaf}", layer.id),
        "value": {"kf": pairs, "ease": ease},
        "reason": reason,
    })
}

/// Rates for one layer, read back from the ops that touch it, with the document's evaluator.
fn measured(
    ops: &[Value],
    prefix: &str,
    doc: &Doc,
    at: f64,
    duration: f64,
    half_width: f64,
) -> Result<Vec<(f64, f64)>, Error> {
    let find = |leaf: &str| -> Result<Option<Prop>, Error> {
        let path = format!("{prefix}/{leaf}");
        let Some(op) = ops.iter().find(|op| op["path"] == path) else {
            return Ok(None);
        };
        serde_json::from_value::<Prop>(op["value"].clone())
            .map(Some)
            .map_err(|e| Error::Eval(e.to_string()))
    };
    let pos = find("transform.position")?;
    let scale = find("transform.scale")?;
    let opacity = find("opacity")?;
    let ev_err = |e: kinema_doc::EvalError| Error::Eval(format!("{e:?}"));
    let sample = |local: f64| -> Result<Pose, Error> {
        let t = at + local;
        let p = match &pos {
            Some(p) => p.eval_vec2(t, doc).map_err(ev_err)?,
            None => [0.0, 0.0],
        };
        let s = match &scale {
            Some(p) => p.eval_vec2(t, doc).map_err(ev_err)?[0],
            None => 1.0,
        };
        let o = match &opacity {
            Some(p) => p.eval_f64(t, doc).map_err(ev_err)?,
            None => 1.0,
        };
        Ok(Pose {
            x: p[0],
            y: p[1],
            scale: s,
            opacity: o,
        })
    };
    rates(&sample, duration, half_width, SAMPLES)
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn round4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [[u32; 2]; 2] = [[1920, 1080], [1080, 1920]];

    /// Every transition's two sides move at the same speed at every sampled instant, and the
    /// opacity runs at the same rate, on a landscape and a portrait comp.
    #[test]
    fn every_transition_pairs_at_equal_speed() {
        for t in transitions() {
            for size in SIZES {
                let out = recipe_rates(t, Side::Out, size, SAMPLES).unwrap();
                let inn = recipe_rates(t, Side::In, size, SAMPLES).unwrap();
                let (speed, opacity) = match_errors(&out, &inn);
                assert!(
                    speed < 0.02,
                    "{} at {:?}: speed differs by {speed:.4} of the peak",
                    t.id,
                    size
                );
                assert!(
                    opacity < 0.02,
                    "{} at {:?}: opacity rate differs by {opacity:.4} of the peak",
                    t.id,
                    size
                );
            }
        }
    }

    /// The speed profile is bell-shaped: it starts and ends at rest, rises to one maximum and
    /// falls, and has no jump between neighbouring samples.
    #[test]
    fn every_side_is_a_bell_shaped_speed_profile() {
        for t in transitions() {
            for side in [Side::Out, Side::In] {
                let r: Vec<f64> = recipe_rates(t, side, [1920, 1080], SAMPLES)
                    .unwrap()
                    .iter()
                    .map(|x| x.0)
                    .collect();
                let peak = r.iter().copied().fold(0.0_f64, f64::max);
                assert!(peak > 0.0, "{} moves nothing", t.id);
                assert!(r[0] < 0.01 * peak, "{} starts moving at {}", t.id, r[0]);
                assert!(
                    r[r.len() - 1] < 0.01 * peak,
                    "{} ends moving at {}",
                    t.id,
                    r[r.len() - 1]
                );
                let top = r
                    .iter()
                    .enumerate()
                    .fold(0usize, |best, (i, v)| if *v > r[best] { i } else { best });
                for i in 1..=top {
                    assert!(
                        r[i] >= r[i - 1] - 1e-6 * peak,
                        "{} dips before its peak",
                        t.id
                    );
                }
                for i in top + 1..r.len() {
                    assert!(
                        r[i] <= r[i - 1] + 1e-6 * peak,
                        "{} rises after its peak",
                        t.id
                    );
                }
                for w in r.windows(3) {
                    let second = (w[2] - 2.0 * w[1] + w[0]).abs();
                    assert!(
                        second < peak,
                        "{} has a jump of {second} at peak {peak}",
                        t.id
                    );
                }
            }
        }
    }

    #[test]
    fn durations_and_defaults_are_in_range() {
        for t in transitions() {
            assert!(t.duration[0] >= 0.2 && t.duration[1] <= 0.6, "{}", t.id);
            assert!(
                t.default_duration >= t.duration[0] && t.default_duration <= t.duration[1],
                "{} default outside its range",
                t.id
            );
        }
        let push = find_transition("push-left").unwrap();
        assert_eq!(push.duration, [0.25, 0.5]);
        assert_eq!(push.default_duration, 0.4);
    }

    #[test]
    fn the_shipped_library_passes_vet() {
        let problems = vet_transitions(transitions());
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn vet_refuses_a_pair_that_cannot_match() {
        let mut bad = transitions().to_vec();
        bad[0].inn.pop();
        bad[1].stack = "sideways".into();
        bad[2].out[0].opacity = 2.0;
        bad[3].duration = [0.5, 0.25];
        let problems = vet_transitions(&bad).join("\n");
        assert!(problems.contains("out and in must share"), "{problems}");
        assert!(problems.contains("stack must be"), "{problems}");
        assert!(problems.contains("opacity outside"), "{problems}");
        assert!(problems.contains("duration must be"), "{problems}");
    }

    #[test]
    fn a_move_may_not_write_opacity() {
        let mut lib = crate::moves().to_vec();
        lib[0].stages[0].opacity = 0.5;
        let problems = crate::vet(&lib).join("\n");
        assert!(
            problems.contains("opacity is written only by transitions"),
            "{problems}"
        );
    }

    #[test]
    fn the_scale_through_and_cross_dolly_sides_change_by_equal_amounts() {
        for id in ["scale-through", "cross-dolly"] {
            let t = find_transition(id).unwrap();
            let d_out = t.out.last().unwrap().scale - t.out[0].scale;
            let d_in = t.inn.last().unwrap().scale - t.inn[0].scale;
            assert!(
                (d_out.abs() - d_in.abs()).abs() < 1e-9,
                "{id}: {d_out} vs {d_in}"
            );
        }
    }
}
