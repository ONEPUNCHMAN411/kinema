//! SIM-STRAIN, SIM-POP and SIM-SCALE (UPGRADE-PLAN L4): cloth, strands and inflated shapes that read
//! as CG. Compose's `drape` bakes record one entry per simulated object on motion-sample frames
//! (motion manifest `coverage[].sims`, see `packages/compose/src/three/drape.ts`):
//! - **SIM-STRAIN** (warning): the 98th-percentile edge stretch over the bake went past what fabric
//!   allows (6% for cloth and strands, 10% for inflated shapes); stretchy cloth reads as rubber.
//!   Fix: more iterations, or a stiffer fabric.
//! - **SIM-POP** (warning; error when the solver blew up): the fastest point's speed jumped more than
//!   6x from one frame to the next, a snap or explosion the eye catches.
//! - **SIM-SCALE** (warning): gravity is off Earth's by more than 25% in the scene's units without the
//!   shot declaring stylised time; scale changes timing, and wrong timing reads as floaty or toy-like.

use crate::Defect;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const STRAIN_CLOTH: f64 = 0.06;
pub const STRAIN_INFLATE: f64 = 0.10;
pub const POP_RATIO: f64 = 6.0;
pub const GRAVITY_TOLERANCE: f64 = 0.25;

#[derive(Default)]
struct Seen {
    kind: String,
    first: u32,
    strain: (f64, u32),
    pop: (f64, u32),
    failed: Option<u32>,
    gravity: f64,
    stylised: bool,
}

pub fn sim_defects(manifest: &Value, out: &mut Vec<Defect>) {
    let Some(entries) = manifest.get("coverage").and_then(Value::as_array) else {
        return;
    };
    let mut sims: BTreeMap<String, Seen> = BTreeMap::new();
    for e in entries {
        let frame = e.get("frame").and_then(Value::as_u64).unwrap_or(0) as u32;
        for s in e.get("sims").and_then(Value::as_array).into_iter().flatten() {
            let name = s.get("name").and_then(Value::as_str).unwrap_or("sim").to_string();
            let seen = sims.entry(name).or_insert_with(|| Seen { first: frame, gravity: 1.0, ..Default::default() });
            seen.kind = s.get("kind").and_then(Value::as_str).unwrap_or("cloth").to_string();
            let strain = s.get("maxStrain").and_then(Value::as_f64).unwrap_or(0.0);
            if strain > seen.strain.0 {
                seen.strain = (strain, frame);
            }
            let pop = s.get("popRatio").and_then(Value::as_f64).unwrap_or(1.0);
            if pop > seen.pop.0 {
                seen.pop = (pop, frame);
            }
            if let Some(f) = s.get("failedAt").and_then(Value::as_u64) {
                seen.failed.get_or_insert(f as u32);
            }
            seen.gravity = s.get("gravityRatio").and_then(Value::as_f64).unwrap_or(1.0);
            seen.stylised = s.get("stylisedTime").and_then(Value::as_bool).unwrap_or(false);
        }
    }
    for (name, s) in sims {
        let limit = if s.kind == "inflate" { STRAIN_INFLATE } else { STRAIN_CLOTH };
        if s.strain.0 > limit {
            out.push(defect(
                "SIM-STRAIN",
                "warning",
                s.strain.1,
                json!({ "sim": name, "kind": s.kind, "strain_p98": s.strain.0, "limit": limit }),
                format!("`{name}` stretches {:.1}% (98th percentile of its edges; limit {:.0}%): raise `iterations` (8 or 12) or use a stiffer fabric", s.strain.0 * 100.0, limit * 100.0),
            ));
        }
        if let Some(f) = s.failed {
            out.push(defect(
                "SIM-POP",
                "error",
                f,
                json!({ "sim": name, "failed_at_frame": f }),
                format!("`{name}` blew up at bake frame {f} and holds its last good pose after it: lower wind, pressure or gravity, add substeps, or check the mesh is closed and free of slivers"),
            ));
        } else if s.pop.0 > POP_RATIO {
            out.push(defect(
                "SIM-POP",
                "warning",
                s.pop.1,
                json!({ "sim": name, "speed_jump": s.pop.0, "limit": POP_RATIO }),
                format!("`{name}`'s fastest point sped up {:.1}x in one frame: a snap the eye catches; ease the collider or pin motion, or add substeps", s.pop.0),
            ));
        }
        if !s.stylised && (s.gravity - 1.0).abs() > GRAVITY_TOLERANCE {
            out.push(defect(
                "SIM-SCALE",
                "warning",
                s.first,
                json!({ "sim": name, "gravity_ratio": s.gravity }),
                format!("`{name}` falls at {:.2}x Earth gravity in the scene's units: set `metresPerUnit` to the real scale, or declare `stylisedTime` if the float is intended", s.gravity),
            ));
        }
    }
}

fn defect(code: &'static str, severity: &'static str, frame: u32, evidence: Value, hint: String) -> Defect {
    Defect { code, severity, comp: String::new(), layer: None, frame: Some(frame), evidence, hint, fix_op: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(sims: &[(u32, Value)]) -> Value {
        json!({ "coverage": sims.iter().map(|(f, s)| json!({ "frame": f, "objects": [], "sims": [s] })).collect::<Vec<_>>() })
    }

    fn codes(m: &Value) -> Vec<&'static str> {
        let mut out = Vec::new();
        sim_defects(m, &mut out);
        out.iter().map(|d| d.code).collect()
    }

    #[test]
    fn calm_physical_cloth_passes() {
        let s = json!({ "name": "sash", "kind": "cloth", "maxStrain": 0.03, "popRatio": 1.8, "gravityRatio": 1.0, "stylisedTime": false });
        assert!(codes(&manifest(&[(0, s.clone()), (3, s)])).is_empty());
    }

    #[test]
    fn rubbery_cloth_and_snaps_are_flagged_but_balloons_may_stretch_more() {
        let rubber = json!({ "name": "sash", "kind": "cloth", "maxStrain": 0.09, "popRatio": 9.0, "gravityRatio": 1.0 });
        assert_eq!(codes(&manifest(&[(6, rubber)])), vec!["SIM-STRAIN", "SIM-POP"]);
        let balloon = json!({ "name": "om", "kind": "inflate", "maxStrain": 0.08, "popRatio": 1.0, "gravityRatio": 0.0, "stylisedTime": true });
        assert!(codes(&manifest(&[(0, balloon)])).is_empty());
    }

    #[test]
    fn a_blow_up_is_an_error_and_wrong_gravity_needs_declared_stylised_time() {
        let blown = json!({ "name": "flag", "kind": "cloth", "maxStrain": 0.02, "popRatio": 1.0, "gravityRatio": 1.0, "failedAt": 41 });
        let mut out = Vec::new();
        sim_defects(&manifest(&[(42, blown)]), &mut out);
        assert_eq!(out[0].code, "SIM-POP");
        assert_eq!(out[0].severity, "error");
        let floaty = json!({ "name": "cape", "kind": "cloth", "maxStrain": 0.02, "popRatio": 1.0, "gravityRatio": 0.4 });
        assert_eq!(codes(&manifest(&[(0, floaty)])), vec!["SIM-SCALE"]);
        let dream = json!({ "name": "cape", "kind": "cloth", "maxStrain": 0.02, "popRatio": 1.0, "gravityRatio": 0.4, "stylisedTime": true });
        assert!(codes(&manifest(&[(0, dream)])).is_empty());
    }
}
