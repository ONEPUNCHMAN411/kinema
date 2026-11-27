//! DAMAGE-CONTINUITY: an asset that looks less damaged later in the film than it did earlier.
//!
//! Damage carries over between shots (S18): a tower hit in shot 4 is still scorched in shot 5. The
//! compose canvases record each damage-tagged object's state on every motion-sample frame
//! (`applyDamage` in `packages/compose/src/three/damage.ts`). This check puts those samples on the
//! composition's timeline the way the renderer plays the bake: through the layer's trim (start and
//! duration), offset, speed or keyframed time curve, loop and handles, so a frame cut out of the
//! layer never counts and a retimed or reversed clip is read in the order it plays. It flags a drop
//! in state (destroyed to
//! damaged or intact, damaged to intact) unless the project's damage ledger (`damage.json`, written
//! by `kin asset damage`) records a repair between the two moments.

use crate::Defect;
use kinema_doc::{Doc, LayerKind};
use serde_json::{json, Value};
use std::path::Path;

fn rank(state: &str) -> Option<u8> {
    match state {
        "intact" => Some(0),
        "damaged" => Some(1),
        "destroyed" => Some(2),
        _ => None,
    }
}

/// One observation: (composition seconds, asset, state, layer id, frame in the bake).
pub type Seen = (f64, String, String, String, u32);

/// How a layer plays its bake: what `kinema-raster`'s `compose_frame_index` does, without the
/// renderer as a dependency.
pub struct Playback<'a> {
    /// Layer start and duration on the composition timeline, seconds.
    pub start: f64,
    pub duration: f64,
    /// Composition frame rate: the layer is sampled once per composition frame.
    pub comp_fps: f64,
    /// Bake frame rate, composition frame count and handles per side.
    pub bake_fps: f64,
    pub frames: u32,
    pub handles: u32,
    pub looping: bool,
    /// Source seconds shown at `local` seconds into the layer (offset and speed, or a time curve).
    pub source: &'a dyn Fn(f64) -> Option<f64>,
}

impl Playback<'_> {
    /// The bake's composition frame shown at `local` seconds into the layer.
    fn bake_frame(&self, local: f64) -> Option<u32> {
        let files = self.frames + 2 * self.handles;
        if files == 0 || self.bake_fps.is_nan() || self.bake_fps <= 0.0 {
            return None;
        }
        let mut t = (self.source)(local)?;
        if self.looping {
            t = t.rem_euclid(f64::from(files) / self.bake_fps);
        }
        let index = (t * self.bake_fps).round();
        if !index.is_finite() {
            return None;
        }
        let file = index.clamp(0.0, f64::from(files - 1)) as i64;
        Some((file - i64::from(self.handles)).clamp(0, i64::from(self.frames.max(1) - 1)) as u32)
    }
}

/// Damage observations from one bake's motion manifest, placed where the layer shows them: one
/// per composition frame whose nearest coverage sample changes (samples are every few frames).
pub fn observations(manifest: &Value, play: &Playback, layer: &str) -> Vec<Seen> {
    let mut samples: Vec<(u32, Vec<(String, String)>)> = Vec::new();
    for e in manifest.get("coverage").and_then(Value::as_array).into_iter().flatten() {
        let frame = e.get("frame").and_then(Value::as_u64).unwrap_or(0) as u32;
        let mut objs = Vec::new();
        for o in e.get("objects").and_then(Value::as_array).into_iter().flatten() {
            let Some(state) = o.get("damage").and_then(Value::as_str).filter(|s| rank(s).is_some()) else {
                continue;
            };
            objs.push((o.get("asset").and_then(Value::as_str).unwrap_or("").to_string(), state.to_string()));
        }
        samples.push((frame, objs));
    }
    samples.sort_by_key(|s| s.0);
    let mut out = Vec::new();
    if samples.iter().all(|s| s.1.is_empty()) || play.comp_fps.is_nan() || play.comp_fps <= 0.0 || play.duration.is_nan() || play.duration <= 0.0 {
        return out;
    }
    let steps = (play.duration * play.comp_fps).ceil() as u64;
    let mut last: Option<usize> = None;
    for i in 0..steps {
        let local = i as f64 / play.comp_fps;
        let Some(f) = play.bake_frame(local) else { continue };
        // The nearest coverage sample to the frame on screen.
        let k = samples.partition_point(|s| s.0 < f);
        let near = match (k.checked_sub(1), samples.get(k)) {
            (Some(a), Some(b)) => {
                if f - samples[a].0 <= b.0 - f {
                    a
                } else {
                    k
                }
            }
            (Some(a), None) => a,
            (None, _) => k,
        };
        if last == Some(near) {
            continue;
        }
        last = Some(near);
        let (frame, objs) = &samples[near];
        for (asset, state) in objs {
            out.push((play.start + local, asset.clone(), state.clone(), layer.to_string(), *frame));
        }
    }
    out
}

/// Defects for observations sorted by time. `repairs(asset)` lists the ledger's repair times.
pub fn continuity(mut seen: Vec<Seen>, repairs: &dyn Fn(&str) -> Vec<f64>, comp: &str) -> Vec<Defect> {
    seen.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut worst: std::collections::BTreeMap<String, (f64, String, String)> = std::collections::BTreeMap::new();
    let mut out = Vec::new();
    let mut reported: std::collections::BTreeSet<(String, String, String)> = std::collections::BTreeSet::new();
    for (t, asset, state, layer, frame) in seen {
        let r = rank(&state).unwrap_or(0);
        match worst.get(&asset) {
            Some((t0, s0, l0)) if r < rank(s0).unwrap_or(0) => {
                let repaired = repairs(&asset).iter().any(|rt| *rt > *t0 && *rt <= t + 1e-9);
                if repaired {
                    worst.insert(asset.clone(), (t, state.clone(), layer.clone()));
                    continue;
                }
                if reported.insert((asset.clone(), s0.clone(), state.clone())) {
                    out.push(Defect {
                        code: "DAMAGE-CONTINUITY",
                        severity: "error",
                        comp: comp.to_string(),
                        layer: Some(layer.clone()),
                        frame: Some(frame),
                        evidence: json!({
                            "asset": asset,
                            "earlier": { "state": s0, "at_s": (t0 * 100.0).round() / 100.0, "layer": l0 },
                            "later": { "state": state, "at_s": (t * 100.0).round() / 100.0, "layer": layer },
                        }),
                        hint: format!(
                            "`{asset}` is {s0} at {t0:.2} s but {state} at {t:.2} s: build each shot from the damage ledger (damageAt), or record a repair with kin asset damage {asset} {state} --at <s> --repair"
                        ),
                        fix_op: None,
                    });
                }
            }
            Some((_, s0, _)) if r == rank(s0).unwrap_or(0) => {}
            _ => {
                worst.insert(asset.clone(), (t, state.clone(), layer.clone()));
            }
        }
    }
    out
}

/// Every DAMAGE-CONTINUITY defect in `comp`.
pub fn damage_continuity(doc: &Doc, comp: &str, project: &Path) -> Vec<Defect> {
    let Ok(c) = doc.comp(comp) else {
        return Vec::new();
    };
    let mut seen = Vec::new();
    for l in &c.layers {
        if l.kind != LayerKind::Video {
            continue;
        }
        let Some(asset) = l.source.as_deref().and_then(|s| doc.assets.get(s)) else {
            continue;
        };
        let Some(compose) = asset.compose.as_ref() else {
            continue;
        };
        let path = project.join(&compose.bake_dir).join("motion-manifest.json");
        let Some(manifest) = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else {
            continue;
        };
        let media = l.media.clone().unwrap_or_default();
        let source = |local: f64| media.source_seconds(local, doc).ok().filter(|t| t.is_finite());
        let play = Playback {
            start: l.start,
            duration: l.duration,
            comp_fps: doc.fps.as_f64(),
            bake_fps: compose.fps,
            frames: compose.frames,
            handles: compose.handles,
            looping: media.looping,
            source: &source,
        };
        seen.extend(observations(&manifest, &play, &l.id));
    }
    if seen.is_empty() {
        return Vec::new();
    }
    let ledger: Value = std::fs::read(project.join("damage.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null);
    let repairs = |asset: &str| -> Vec<f64> {
        ledger["entries"]
            .as_array()
            .map(|a| a.iter().filter(|e| e["asset"] == asset && e["repair"] == true).filter_map(|e| e["at"].as_f64()).collect())
            .unwrap_or_default()
    };
    continuity(seen, &repairs, comp)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(t: f64, asset: &str, state: &str) -> Seen {
        (t, asset.into(), state.into(), "L".into(), 0)
    }

    #[test]
    fn damage_that_disappears_later_is_an_error() {
        let out = continuity(vec![s(1.0, "tower", "intact"), s(2.0, "tower", "destroyed"), s(4.0, "tower", "damaged"), s(5.0, "tower", "damaged")], &|_| vec![], "main");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].evidence["earlier"]["state"], json!("destroyed"));
        assert_eq!(out[0].evidence["later"]["at_s"], json!(4.0));
    }

    #[test]
    fn rising_damage_passes_and_a_ledger_repair_allows_a_drop() {
        assert!(continuity(vec![s(1.0, "a", "intact"), s(2.0, "a", "damaged"), s(3.0, "a", "destroyed")], &|_| vec![], "main").is_empty());
        let repaired = continuity(vec![s(1.0, "a", "destroyed"), s(5.0, "a", "intact")], &|_| vec![3.0], "main");
        assert!(repaired.is_empty());
        let too_early = continuity(vec![s(1.0, "a", "destroyed"), s(5.0, "a", "intact")], &|_| vec![0.5], "main");
        assert_eq!(too_early.len(), 1);
    }

    fn play<'a>(start: f64, duration: f64, source: &'a dyn Fn(f64) -> Option<f64>) -> Playback<'a> {
        Playback { start, duration, comp_fps: 30.0, bake_fps: 30.0, frames: 90, handles: 0, looping: false, source }
    }

    /// A 3 s bake: intact before frame 60, destroyed from frame 60, sampled every 3 frames.
    fn tower_bake() -> Value {
        let cov: Vec<Value> = (0..90)
            .step_by(3)
            .map(|f| json!({ "frame": f, "objects": [ { "asset": "t", "share": 0.1, "damage": if f < 60 { "intact" } else { "destroyed" } }, { "asset": "u", "share": 0.1 } ] }))
            .collect();
        json!({ "coverage": cov })
    }

    #[test]
    fn observations_are_placed_on_the_timeline() {
        let m = json!({ "coverage": [ { "frame": 30, "objects": [ { "asset": "t", "share": 0.1, "damage": "damaged" }, { "asset": "u", "share": 0.1 } ] } ] });
        let id = |t: f64| Some(t);
        let o = observations(&m, &play(10.0, 3.0, &id), "shot2");
        assert_eq!(o.len(), 1);
        assert!((o[0].0 - 10.0).abs() < 1e-9, "the only sample is the nearest from the first frame");
        assert_eq!(o[0].2, "damaged");
    }

    #[test]
    fn frames_trimmed_out_of_the_layer_do_not_count() {
        // The layer shows only the first second: the destruction at 2 s is cut.
        let id = |t: f64| Some(t);
        let o = observations(&tower_bake(), &play(0.0, 1.0, &id), "L");
        assert!(!o.is_empty() && o.iter().all(|x| x.2 == "intact"), "{o:?}");
        // An offset into the clip shows the destroyed end only.
        let late = |t: f64| Some(t + 2.2);
        let o = observations(&tower_bake(), &play(5.0, 0.5, &late), "L");
        assert!(!o.is_empty() && o.iter().all(|x| x.2 == "destroyed"), "{o:?}");
    }

    #[test]
    fn a_reversed_clip_is_read_in_playing_order() {
        // Played backwards the tower goes from destroyed to intact on screen: a continuity error
        // that reading the bake in file order would hide.
        let back = |t: f64| Some(3.0 - t);
        let o = observations(&tower_bake(), &play(0.0, 3.0, &back), "L");
        assert_eq!(o.first().map(|x| x.2.as_str()), Some("destroyed"));
        assert_eq!(continuity(o, &|_| vec![], "main").len(), 1);
        let id = |t: f64| Some(t);
        assert!(continuity(observations(&tower_bake(), &play(0.0, 3.0, &id), "L"), &|_| vec![], "main").is_empty());
    }

    #[test]
    fn handles_shift_the_file_index_and_speed_stretches_time() {
        // With 6 handles, source second 0 is file 0 = composition frame -6, clamped to frame 0.
        let id = |t: f64| Some(t);
        let mut p = play(0.0, 3.0, &id);
        p.handles = 6;
        assert_eq!(p.bake_frame(0.0), Some(0));
        assert_eq!(p.bake_frame(1.0), Some(24));
        // Half speed: the destruction at bake second 2 shows about 4 s into the layer.
        let half = |t: f64| Some(0.5 * t);
        let o = observations(&tower_bake(), &play(0.0, 6.0, &half), "L");
        let first_destroyed = o.iter().find(|x| x.2 == "destroyed").map(|x| x.0).unwrap();
        assert!((first_destroyed - 3.9).abs() < 0.11, "{first_destroyed}");
    }
}
