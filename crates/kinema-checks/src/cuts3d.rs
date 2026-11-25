//! HARD-CUT: a 3D camera that jumps to another shot inside one continuous render without the film
//! saying it means to.
//!
//! The owner's v7 review: "the cut is very sharp there at the end". The film flew through Earth's
//! debris and then switched cameras to the title, 6 km away, on one frame. Inside a single baked 3D
//! asset `kin transitions` cannot help (it joins two layers), so a jump inside the camera track is
//! either a deliberate cut, declared by the film with `declareCuts([{ t, reason }])`, or a defect.
//!
//! A shot change is a step between two motion samples that moves the eye more than 50 m and 25 times
//! the median step (the rule CAMERA-JERK already uses to split shots), or turns the view more than
//! `TURN_DEG` and `TURN_RATIO` times the median turn (a jump to another angle in the same place).

use crate::camera::camera_cuts;
use crate::Defect;
use serde_json::{json, Value};

/// Degrees the view direction may turn between two motion samples (3 frames at 60 fps = 50 ms)
/// before it counts as a jump: 60 degrees in 50 ms is 1200 deg/s, beyond any whip pan.
pub const TURN_DEG: f64 = 60.0;
pub const TURN_RATIO: f64 = 20.0;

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

fn angle_deg(a: [f64; 3], b: [f64; 3]) -> f64 {
    let la = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    let lb = (b[0] * b[0] + b[1] * b[1] + b[2] * b[2]).sqrt();
    if la < 1e-9 || lb < 1e-9 {
        return 0.0;
    }
    let c = ((a[0] * b[0] + a[1] * b[1] + a[2] * b[2]) / (la * lb)).clamp(-1.0, 1.0);
    c.acos().to_degrees()
}

/// Steps k (sample k to k + 1) where the camera changes shot, with the eye jump (m) and turn (deg).
pub fn shot_changes(eye: &[[f64; 3]], look: &[[f64; 3]]) -> Vec<(usize, f64, f64)> {
    let n = eye.len().min(look.len());
    if n < 2 {
        return Vec::new();
    }
    let dir: Vec<[f64; 3]> = (0..n).map(|i| [look[i][0] - eye[i][0], look[i][1] - eye[i][1], look[i][2] - eye[i][2]]).collect();
    let turns: Vec<f64> = dir.windows(2).map(|w| angle_deg(w[0], w[1])).collect();
    let jumps: Vec<f64> = eye
        .windows(2)
        .map(|w| ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2) + (w[1][2] - w[0][2]).powi(2)).sqrt())
        .collect();
    let mut sorted = turns.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median_turn = sorted[sorted.len() / 2].max(0.05);
    let moved = camera_cuts(&eye[..n]);
    let mut out = Vec::new();
    for k in 0..turns.len() {
        let turned = turns[k] > TURN_DEG && turns[k] > TURN_RATIO * median_turn;
        if moved.contains(&k) || turned {
            out.push((k, jumps[k], turns[k]));
        }
    }
    out
}

pub fn hard_cut_defects(manifest: &Value, fps: f64, out: &mut Vec<Defect>) {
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
    if frames.len() < 2 || eye.len() != frames.len() || look.len() != frames.len() {
        return;
    }
    let declared: Vec<(f64, String)> = manifest
        .get("declared_cuts")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|d| {
                    let f = d.get("frame")?.as_f64()?;
                    let r = d.get("reason")?.as_str()?.trim().to_string();
                    (!r.is_empty()).then_some((f, r))
                })
                .collect()
        })
        .unwrap_or_default();
    let fps = fps.max(1.0);
    for (k, jump, turn) in shot_changes(&eye, &look) {
        let (f0, f1) = (frames[k], frames[k + 1]);
        if declared.iter().any(|(f, _)| *f >= f0 - 1.0 && *f <= f1 + 1.0) {
            continue;
        }
        let at = f1 / fps;
        out.push(Defect {
            code: "HARD-CUT",
            severity: "error",
            comp: String::new(),
            layer: None,
            frame: Some(f1 as u32),
            evidence: json!({
                "between_frames": [f0, f1],
                "seconds": (at * 100.0).round() / 100.0,
                "eye_jump_m": (jump * 10.0).round() / 10.0,
                "turn_deg": (turn * 10.0).round() / 10.0,
            }),
            hint: format!(
                "the 3D camera jumps to another shot at {at:.2} s ({jump:.0} m, {turn:.0} deg in one sample) inside one continuous render. Join the two places with a motivated move (fly through an object, a shape match, a whip with motion blur, a push through haze; see the transitions skill), or if the cut is meant, declare it with declareCuts([{{ t: {at:.2}, reason: '...' }}]) so the score and the review know"
            ),
            fix_op: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A straight flight along -z, 0.4 m per sample, looking ahead.
    fn track(n: usize, jump_at: Option<(usize, [f64; 3])>, turn_at: Option<usize>) -> Value {
        let mut eye = Vec::new();
        let mut look = Vec::new();
        for i in 0..n {
            let mut e = [0.0, 2.0, -0.4 * i as f64];
            if let Some((k, off)) = jump_at {
                if i > k {
                    e = [e[0] + off[0], e[1] + off[1], e[2] + off[2]];
                }
            }
            let mut d = [0.0, 0.0, -3.0];
            if let Some(k) = turn_at {
                if i > k {
                    d = [3.0, 0.0, 0.0];
                }
            }
            eye.push(json!(e));
            look.push(json!([e[0] + d[0], e[1] + d[1], e[2] + d[2]]));
        }
        let frames: Vec<u32> = (0..n as u32).map(|i| i * 3).collect();
        json!({"stride": 3, "camera": {"frames": frames, "eye": eye, "look": look, "fov": []}})
    }

    #[test]
    fn an_undeclared_jump_is_a_hard_cut() {
        let m = track(60, Some((40, [0.0, 0.0, -6000.0])), None);
        let mut out = Vec::new();
        hard_cut_defects(&m, 60.0, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].code, "HARD-CUT");
        assert_eq!(out[0].frame, Some(123));
        assert!(out[0].hint.contains("declareCuts"));
    }

    #[test]
    fn a_declared_cut_passes() {
        let mut m = track(60, Some((40, [0.0, 0.0, -6000.0])), None);
        m["declared_cuts"] = json!([{"frame": 122, "reason": "the title lands on the downbeat"}]);
        let mut out = Vec::new();
        hard_cut_defects(&m, 60.0, &mut out);
        assert!(out.is_empty());
        // A declaration without a reason does not count.
        m["declared_cuts"] = json!([{"frame": 122, "reason": " "}]);
        hard_cut_defects(&m, 60.0, &mut out);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn a_jump_to_another_angle_in_place_is_a_cut_but_a_smooth_flight_is_not() {
        let mut out = Vec::new();
        hard_cut_defects(&track(60, None, Some(30)), 60.0, &mut out);
        assert_eq!(out.len(), 1, "a 90 degree turn in one sample is a cut");
        let mut none = Vec::new();
        hard_cut_defects(&track(60, None, None), 60.0, &mut none);
        assert!(none.is_empty());
    }
}
