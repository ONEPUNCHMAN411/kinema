//! FOOT-SLIDE, ROOT-DOUBLE and JOINT-LIMIT (step 14; the teardown's character skills): figures that
//! read as fake. Compose's `Figure` records each figure on motion-sample frames (motion manifest
//! `coverage[].figures`: foot and hip positions, the clip's and the object's travel, folded joints):
//! - **FOOT-SLIDE** (warning): a foot on the ground (within 4 cm of its lowest point) moving sideways
//!   faster than 0.3 m/s between two samples: the skate that gives away bad retargeting.
//! - **ROOT-DOUBLE** (warning): the figure travels by its clip's root motion and by its own transform,
//!   the same way (more than 0.3 m each): the classic double walk.
//! - **JOINT-LIMIT** (warning): a knee or elbow folded past 165 degrees (bones mark extra arms and
//!   other non-human joints as exempt in compose).

use crate::Defect;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const PLANTED_M: f64 = 0.04;
pub const SLIDE_MPS: f64 = 0.3;
pub const DOUBLE_M: f64 = 0.3;
pub const FOLD_DEG: f64 = 165.0;

fn v3(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}

/// One foot's samples: (frame, world position).
type FootTrack = Vec<(u32, [f64; 3])>;

pub fn figure_defects(manifest: &Value, fps: f64, out: &mut Vec<Defect>) {
    let Some(entries) = manifest.get("coverage").and_then(Value::as_array) else {
        return;
    };
    let fps = if fps > 0.0 { fps } else { 30.0 };
    // name -> foot -> [(frame, pos)], plus the last record and worst fold.
    let mut feet: BTreeMap<(String, String), FootTrack> = BTreeMap::new();
    let mut scale: BTreeMap<String, f64> = BTreeMap::new();
    let mut last: BTreeMap<String, (u32, Value)> = BTreeMap::new();
    let mut folds: BTreeMap<(String, String), (f64, u32)> = BTreeMap::new();
    for e in entries {
        let frame = e.get("frame").and_then(Value::as_u64).unwrap_or(0) as u32;
        for f in e.get("figures").and_then(Value::as_array).into_iter().flatten() {
            let name = f.get("name").and_then(Value::as_str).unwrap_or("figure").to_string();
            scale.insert(name.clone(), f.get("metresPerUnit").and_then(Value::as_f64).unwrap_or(1.0));
            for ft in f.get("feet").and_then(Value::as_array).into_iter().flatten() {
                if let (Some(b), Some(p)) = (ft.get("bone").and_then(Value::as_str), ft.get("p").and_then(v3)) {
                    feet.entry((name.clone(), b.to_string())).or_default().push((frame, p));
                }
            }
            for j in f.get("folds").and_then(Value::as_array).into_iter().flatten() {
                let (Some(joint), Some(a)) = (j.get("joint").and_then(Value::as_str), j.get("angle").and_then(Value::as_f64)) else { continue };
                let k = (name.clone(), joint.to_string());
                if folds.get(&k).is_none_or(|w| a > w.0) {
                    folds.insert(k, (a, frame));
                }
            }
            last.insert(name, (frame, f.clone()));
        }
    }
    for ((name, bone), mut track) in feet {
        track.sort_by_key(|t| t.0);
        let mpu = scale.get(&name).copied().unwrap_or(1.0);
        let ground = track.iter().map(|t| t.1[1]).fold(f64::INFINITY, f64::min);
        let mut worst: Option<(f64, u32)> = None;
        for w in track.windows(2) {
            let ((f0, a), (f1, b)) = (w[0], w[1]);
            if f1 <= f0 {
                continue;
            }
            let planted = |p: &[f64; 3]| (p[1] - ground) * mpu < PLANTED_M;
            if !(planted(&a) && planted(&b)) {
                continue;
            }
            let dist = ((b[0] - a[0]).powi(2) + (b[2] - a[2]).powi(2)).sqrt() * mpu;
            let speed = dist / (f64::from(f1 - f0) / fps);
            if speed > SLIDE_MPS && worst.is_none_or(|x| speed > x.0) {
                worst = Some((speed, f1));
            }
        }
        if let Some((speed, frame)) = worst {
            out.push(defect("FOOT-SLIDE", frame, json!({ "figure": name, "foot": bone, "speed_mps": (speed * 100.0).round() / 100.0, "limit": SLIDE_MPS }),
                format!("`{name}`'s {bone} slides {speed:.2} m/s while planted: match the clip's root motion to the figure's travel (rootMotion 'keep' and no extra object move), or pin the foot with twoBoneIK")));
        }
    }
    for (name, (frame, rec)) in last {
        let keep = rec.get("rootMotion").and_then(Value::as_str).unwrap_or("keep") == "keep";
        let mpu = scale.get(&name).copied().unwrap_or(1.0);
        let (Some(c), Some(o)) = (rec.get("clipTravel").and_then(v3), rec.get("objectTravel").and_then(v3)) else { continue };
        let lc = (c[0] * c[0] + c[2] * c[2]).sqrt() * mpu;
        let lo = (o[0] * o[0] + o[2] * o[2]).sqrt() * mpu;
        if keep && lc > DOUBLE_M && lo > DOUBLE_M {
            let cos = (c[0] * o[0] + c[2] * o[2]) * mpu * mpu / (lc * lo);
            if cos > 0.7 {
                out.push(defect("ROOT-DOUBLE", frame, json!({ "figure": name, "clip_travel_m": (lc * 100.0).round() / 100.0, "object_travel_m": (lo * 100.0).round() / 100.0 }),
                    format!("`{name}` moves {lc:.2} m by its clip and {lo:.2} m by its transform: use rootMotion 'in-place' when you move the figure yourself, or stop moving it")));
            }
        }
    }
    for ((name, joint), (angle, frame)) in folds {
        if angle > FOLD_DEG {
            out.push(defect("JOINT-LIMIT", frame, json!({ "figure": name, "joint": joint, "fold_deg": angle, "limit": FOLD_DEG }),
                format!("`{name}`'s {joint} folds {angle:.0} degrees, past a human joint: ease the pose, or mark non-human joints exempt")));
        }
    }
}

fn defect(code: &'static str, frame: u32, evidence: Value, hint: String) -> Defect {
    Defect { code, severity: "warning", comp: String::new(), layer: None, frame: Some(frame), evidence, hint, fix_op: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(foot: [f64; 3], clip: [f64; 3], obj: [f64; 3], folds: Value) -> Value {
        json!({ "name": "dancer", "metresPerUnit": 1.0, "rootMotion": "keep", "feet": [{ "bone": "Foot.L", "p": foot }], "hips": [0, 1, 0], "clipTravel": clip, "objectTravel": obj, "folds": folds })
    }

    fn manifest(recs: &[(u32, Value)]) -> Value {
        json!({ "coverage": recs.iter().map(|(f, r)| json!({ "frame": f, "objects": [], "figures": [r] })).collect::<Vec<_>>() })
    }

    fn codes(m: &Value) -> Vec<&'static str> {
        let mut out = Vec::new();
        figure_defects(m, 30.0, &mut out);
        out.iter().map(|d| d.code).collect()
    }

    #[test]
    fn a_planted_foot_that_stays_put_passes_and_a_skating_one_fails() {
        let still = manifest(&[(0, rec([0.0, 0.0, 0.0], [0.0; 3], [0.0; 3], json!([]))), (3, rec([0.005, 0.0, 0.0], [0.0; 3], [0.0; 3], json!([])))]);
        assert!(codes(&still).is_empty());
        let skate = manifest(&[(0, rec([0.0, 0.0, 0.0], [0.0; 3], [0.0; 3], json!([]))), (3, rec([0.1, 0.01, 0.0], [0.0; 3], [0.0; 3], json!([])))]);
        assert_eq!(codes(&skate), vec!["FOOT-SLIDE"]);
        // A lifted foot may move fast.
        let step = manifest(&[(0, rec([0.0, 0.0, 0.0], [0.0; 3], [0.0; 3], json!([]))), (3, rec([0.3, 0.2, 0.0], [0.0; 3], [0.0; 3], json!([]))), (6, rec([0.6, 0.0, 0.0], [0.0; 3], [0.0; 3], json!([])))]);
        assert!(codes(&step).is_empty());
    }

    #[test]
    fn double_root_motion_and_folded_joints_are_flagged() {
        let double = manifest(&[(0, rec([0.0; 3], [0.0; 3], [0.0; 3], json!([]))), (90, rec([0.0, 0.3, 0.0], [1.2, 0.0, 0.0], [1.0, 0.0, 0.1], json!([])))]);
        assert_eq!(codes(&double), vec!["ROOT-DOUBLE"]);
        let fold = manifest(&[(0, rec([0.0, 0.3, 0.0], [0.0; 3], [0.0; 3], json!([{ "joint": "LowerLeg.L", "angle": 172.0 }])))]);
        assert_eq!(codes(&fold), vec!["JOINT-LIMIT"]);
    }
}
