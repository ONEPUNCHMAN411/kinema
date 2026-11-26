//! DAMAGE-CONTINUITY: an asset that looks less damaged later in the film than it did earlier.
//!
//! Damage carries over between shots (S18): a tower hit in shot 4 is still scorched in shot 5. The
//! compose canvases record each damage-tagged object's state on every motion-sample frame
//! (`applyDamage` in `packages/compose/src/three/damage.ts`). This check puts those samples on the
//! composition's timeline (layer start + frame / bake fps) and flags a drop in state (destroyed to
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

/// Damage observations from one bake's motion manifest, offset to the layer's start.
pub fn observations(manifest: &Value, start_s: f64, fps: f64, layer: &str) -> Vec<Seen> {
    let mut out = Vec::new();
    for e in manifest.get("coverage").and_then(Value::as_array).into_iter().flatten() {
        let frame = e.get("frame").and_then(Value::as_u64).unwrap_or(0) as u32;
        for o in e.get("objects").and_then(Value::as_array).into_iter().flatten() {
            let Some(state) = o.get("damage").and_then(Value::as_str).filter(|s| rank(s).is_some()) else {
                continue;
            };
            let asset = o.get("asset").and_then(Value::as_str).unwrap_or("").to_string();
            out.push((start_s + f64::from(frame) / fps.max(1.0), asset, state.to_string(), layer.to_string(), frame));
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
        seen.extend(observations(&manifest, l.start, compose.fps, &l.id));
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

    #[test]
    fn observations_are_placed_on_the_timeline() {
        let m = json!({ "coverage": [ { "frame": 30, "objects": [ { "asset": "t", "share": 0.1, "damage": "damaged" }, { "asset": "u", "share": 0.1 } ] } ] });
        let o = observations(&m, 10.0, 30.0, "shot2");
        assert_eq!(o.len(), 1);
        assert!((o[0].0 - 11.0).abs() < 1e-9);
        assert_eq!(o[0].2, "damaged");
    }
}
