//! ASSET-TIER: a background-tier asset that fills too much of the frame.
//!
//! Assets carry a quality tier (`hero`, `mid`, `background`): the tier sets their budgets, so a
//! background tower has a low-poly mesh and small textures. Seen large, it shows exactly that
//! (soft textures, faceted edges), which is the "game asset" look. The compose canvases record, on
//! every motion-sample frame of a bake, the screen share of each object tagged with a tier
//! (`setTier` in `packages/compose/src/three/tier.ts`; the share is the projected bounding box
//! clipped to the frame, an upper bound). A tier recorded on the document's asset of the same id
//! wins over the scene tag.
//!
//! Rule: a `background` asset covering more than `BACKGROUND_MAX` of the frame on consecutive
//! samples is one warning per run, with its peak share. `mid` assets over `MID_MAX` are reported as
//! info (a mid asset can carry a medium shot, but not a close-up).

use crate::Defect;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Largest frame share for a background-tier asset (UPGRADE-PLAN C1: 15%).
pub const BACKGROUND_MAX: f64 = 0.15;
/// Above this a mid-tier asset is close-up territory. [P] to calibrate.
pub const MID_MAX: f64 = 0.5;

struct Run {
    asset: String,
    tier: String,
    first: u32,
    last: u32,
    peak: f64,
    peak_frame: u32,
}

/// ASSET-TIER defects from a motion manifest's `coverage` entries. `tiers` maps document asset ids
/// to their recorded tier; it overrides the tier the scene tagged.
pub fn tier_defects(manifest: &Value, fps: f64, tiers: &BTreeMap<String, String>, out: &mut Vec<Defect>) {
    let Some(entries) = manifest.get("coverage").and_then(Value::as_array) else {
        return;
    };
    let stride = manifest.get("stride").and_then(Value::as_u64).unwrap_or(3) as u32;
    let mut samples: Vec<(String, String, u32, f64)> = Vec::new();
    for e in entries {
        let frame = e.get("frame").and_then(Value::as_u64).unwrap_or(0) as u32;
        let Some(objects) = e.get("objects").and_then(Value::as_array) else {
            continue;
        };
        for o in objects {
            let asset = o.get("asset").and_then(Value::as_str).unwrap_or("").to_string();
            let tagged = o.get("tier").and_then(Value::as_str).unwrap_or("").to_string();
            let tier = tiers.get(&asset).cloned().unwrap_or(tagged);
            let share = o.get("share").and_then(Value::as_f64).unwrap_or(0.0);
            let limit = match tier.as_str() {
                "background" => BACKGROUND_MAX,
                "mid" => MID_MAX,
                _ => continue,
            };
            if share > limit {
                samples.push((asset, tier, frame, share));
            }
        }
    }
    samples.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.cmp(&b.2)));
    let mut runs: Vec<Run> = Vec::new();
    for (asset, tier, frame, share) in samples {
        match runs.last_mut() {
            Some(r) if r.asset == asset && frame.saturating_sub(r.last) <= stride => {
                r.last = frame;
                if share > r.peak {
                    r.peak = share;
                    r.peak_frame = frame;
                }
            }
            _ => runs.push(Run { asset, tier, first: frame, last: frame, peak: share, peak_frame: frame }),
        }
    }
    for r in runs {
        let background = r.tier == "background";
        let limit = if background { BACKGROUND_MAX } else { MID_MAX };
        out.push(Defect {
            code: "ASSET-TIER",
            severity: if background { "warning" } else { "info" },
            comp: String::new(),
            layer: None,
            frame: Some(r.peak_frame),
            evidence: json!({
                "asset": r.asset,
                "tier": r.tier,
                "peak_share": (r.peak * 1000.0).round() / 1000.0,
                "limit": limit,
                "from_frame": r.first,
                "to_frame": r.last,
                "seconds": ((f64::from(r.last - r.first) / fps.max(1.0)) * 100.0).round() / 100.0,
                "measure": "projected bounding box clipped to the frame (an upper bound)",
            }),
            hint: if background {
                format!(
                    "`{}` is a background asset but fills {:.0}% of the frame: move it back, frame it smaller, or raise it to mid or hero with a better model (kin asset tier)",
                    r.asset,
                    r.peak * 100.0
                )
            } else {
                format!(
                    "`{}` is a mid asset at {:.0}% of the frame: check its detail holds in close-up, or use a hero model",
                    r.asset,
                    r.peak * 100.0
                )
            },
            fix_op: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(shares: &[(u32, &str, &str, f64)]) -> Value {
        let mut by: BTreeMap<u32, Vec<Value>> = BTreeMap::new();
        for (f, asset, tier, share) in shares {
            by.entry(*f).or_default().push(json!({ "asset": asset, "tier": tier, "share": share }));
        }
        json!({
            "stride": 3,
            "coverage": by.into_iter().map(|(f, o)| json!({ "frame": f, "objects": o })).collect::<Vec<_>>()
        })
    }

    #[test]
    fn a_large_background_asset_warns_once_per_run() {
        let m = manifest(&[(0, "tower", "background", 0.1), (3, "tower", "background", 0.2), (6, "tower", "background", 0.3), (9, "tower", "background", 0.1)]);
        let mut out = Vec::new();
        tier_defects(&m, 60.0, &BTreeMap::new(), &mut out);
        assert_eq!(out.len(), 1, "{:?}", out.iter().map(|d| d.to_json()).collect::<Vec<_>>());
        assert_eq!(out[0].severity, "warning");
        assert_eq!(out[0].evidence["peak_share"], json!(0.3));
        assert_eq!(out[0].frame, Some(6));
    }

    #[test]
    fn a_small_background_and_a_large_hero_pass() {
        let m = manifest(&[(0, "tower", "background", 0.15), (0, "ship", "hero", 0.9)]);
        let mut out = Vec::new();
        tier_defects(&m, 60.0, &BTreeMap::new(), &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn the_document_tier_wins_over_the_scene_tag() {
        let m = manifest(&[(0, "ship", "hero", 0.4)]);
        let mut tiers = BTreeMap::new();
        tiers.insert("ship".to_string(), "background".to_string());
        let mut out = Vec::new();
        tier_defects(&m, 60.0, &tiers, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].evidence["tier"], json!("background"));
    }

    #[test]
    fn a_large_mid_asset_is_info() {
        let m = manifest(&[(0, "rock", "mid", 0.7)]);
        let mut out = Vec::new();
        tier_defects(&m, 60.0, &BTreeMap::new(), &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].severity, "info");
    }
}
