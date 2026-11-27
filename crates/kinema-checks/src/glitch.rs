//! GLITCH-OVERUSE (UPGRADE-PLAN P22 taste rule): glitches are for tech moments, used sparingly; more
//! than one glitch moment per minute of a layer reads as a gimmick. Canvases record the finishing
//! stage's glitch amount on motion-sample frames (motion manifest `coverage[].finish.glitch`); a
//! moment is a run of glitching frames, and runs closer than one second count as one moment.

use crate::Defect;
use serde_json::{json, Value};

/// Moments allowed per minute, and the gap (seconds) that separates two moments.
pub const PER_MINUTE: f64 = 1.0;
pub const MERGE_GAP_S: f64 = 1.0;

pub fn glitch_defects(manifest: &Value, fps: f64, out: &mut Vec<Defect>) {
    let Some(entries) = manifest.get("coverage").and_then(Value::as_array) else {
        return;
    };
    let fps = if fps > 0.0 { fps } else { 30.0 };
    let mut frames: Vec<u32> = entries
        .iter()
        .filter(|e| e.get("finish").and_then(|f| f.get("glitch")).and_then(Value::as_f64).unwrap_or(0.0) > 0.02)
        .filter_map(|e| e.get("frame").and_then(Value::as_u64).map(|f| f as u32))
        .collect();
    frames.sort_unstable();
    let mut moments: Vec<u32> = Vec::new();
    let mut last: Option<u32> = None;
    for f in frames {
        if last.map_or(true, |l| f64::from(f - l) / fps > MERGE_GAP_S) {
            moments.push(f);
        }
        last = Some(f);
    }
    let all: Vec<u32> = entries.iter().filter_map(|e| e.get("frame").and_then(Value::as_u64).map(|f| f as u32)).collect();
    let span_s = all.iter().max().map_or(0.0, |m| f64::from(*m + 1) / fps);
    let allowed = (span_s / 60.0 * PER_MINUTE).ceil().max(1.0);
    if moments.len() as f64 > allowed {
        out.push(Defect {
            code: "GLITCH-OVERUSE",
            severity: "warning",
            comp: String::new(),
            layer: None,
            frame: moments.get(allowed as usize).copied(),
            evidence: json!({ "moments": moments.len(), "allowed": allowed, "seconds": (span_s * 10.0).round() / 10.0, "starts": moments }),
            hint: format!("{} glitch moments in {:.0} s (allowed {}): keep the one that lands on a tech beat and cut the rest", moments.len(), span_s, allowed),
            fix_op: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(glitching: &[u32], last: u32) -> Value {
        let cov: Vec<Value> = (0..=last)
            .step_by(3)
            .map(|f| if glitching.contains(&f) { json!({ "frame": f, "objects": [], "finish": { "glitch": 0.7 } }) } else { json!({ "frame": f, "objects": [] }) })
            .collect();
        json!({ "coverage": cov })
    }

    #[test]
    fn one_burst_a_minute_passes_and_frames_of_one_burst_count_once() {
        let mut out = Vec::new();
        glitch_defects(&manifest(&[300, 303, 306, 309], 1799), 30.0, &mut out);
        assert!(out.is_empty(), "{out:?}");
    }

    #[test]
    fn three_bursts_in_thirty_seconds_are_overuse() {
        let mut out = Vec::new();
        glitch_defects(&manifest(&[60, 63, 300, 303, 600], 899), 30.0, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].code, "GLITCH-OVERUSE");
        assert_eq!(out[0].evidence["moments"], json!(3));
    }
}
