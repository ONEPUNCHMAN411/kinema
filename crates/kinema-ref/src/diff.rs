//! `kin ref diff`: compare a render with a reference, metric by metric.
//!
//! Both sides are measurements in the `kinema-ref/1` shape, so the comparison is a pure
//! function of two documents. Matching is greedy over sorted distances, so the same inputs
//! always give the same scores and findings.
//!
//! Scores are 0..1 (1 is identical). The overall score is a fixed weighted mean:
//! cuts 0.25, shot durations 0.20, energy 0.20, palette 0.15, inserts 0.20.

use crate::color;
use crate::probe::{self, ProbeOptions};
use crate::{RefError, DOC, SCHEMA};
use kinema_doc::Rgba;
use serde_json::{json, Value};
use std::path::Path;

/// Cut times closer than this match.
pub const DEFAULT_TOLERANCE_S: f64 = 0.25;
/// Shot starts further apart than this do not pair.
const SHOT_PAIR_S: f64 = 1.0;
/// A shot whose duration ratio leaves this band is a finding.
const RATIO_BAND: (f64, f64) = (0.8, 1.25);
const PALETTE_FINDING: f64 = 0.08;
/// Mean share-weighted deltaE at which the palette score reaches zero.
const PALETTE_ZERO: f64 = 0.25;

/// Load a reference document. A `.json` file must be a `kinema-ref/1` document; any other
/// file is decoded and measured with the default probe settings.
pub fn load(path: &Path) -> Result<Value, RefError> {
    if !path.is_file() {
        return Err(RefError::new(
            "ref-missing-file",
            format!("no file at {}", path.display()),
            "pass a reference.json from `kin ref probe`, or a video file",
        ));
    }
    let is_json = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if !is_json {
        return Ok(probe::measure(path, &ProbeOptions::default(), false)?.doc);
    }
    let text = std::fs::read_to_string(path).map_err(|e| {
        RefError::new(
            "ref-missing-file",
            format!("cannot read {}: {e}", path.display()),
            "check the path and its permissions",
        )
    })?;
    let doc: Value = serde_json::from_str(&text).map_err(|e| {
        RefError::new(
            "ref-bad-document",
            format!("{} is not JSON: {e}", path.display()),
            "pass a reference.json written by `kin ref probe`",
        )
    })?;
    if doc["schema"] != SCHEMA {
        return Err(RefError::new(
            "ref-bad-document",
            format!("{} is not a {SCHEMA} document", path.display()),
            "pass a reference.json written by `kin ref probe`",
        ));
    }
    Ok(doc)
}

/// The parts of a document the comparison reads.
struct Side {
    fps: f64,
    duration_s: f64,
    cuts: Vec<f64>,
    shots: Vec<Shot>,
    inserts: Vec<(f64, f64)>,
    energy: Vec<f64>,
}

struct Shot {
    start_s: f64,
    end_s: f64,
    colors: Vec<(Rgba, f64)>,
}

fn f(v: &Value, key: &str, what: &str) -> Result<f64, RefError> {
    v.as_f64().ok_or_else(|| {
        RefError::new(
            "ref-bad-document",
            format!("{what} has no numeric `{key}`"),
            "pass a reference.json written by `kin ref probe`",
        )
    })
}

fn parse(doc: &Value) -> Result<Side, RefError> {
    let fps = f(&doc["sampling"]["fps_sample"], "fps_sample", "sampling")?;
    let frames = doc["analysis"]["frames"].as_u64().unwrap_or(0) as usize;
    let duration_s = f(&doc["analysis"]["duration_s"], "duration_s", "analysis")?;
    let mut cuts = Vec::new();
    for c in doc["analysis"]["cuts"].as_array().into_iter().flatten() {
        cuts.push(f(&c["t"], "t", "cut")?);
    }
    let mut shots = Vec::new();
    let mut inserts = Vec::new();
    let mut energy = vec![0.0; frames];
    for s in doc["analysis"]["segments"].as_array().into_iter().flatten() {
        let kind = s["type"].as_str().unwrap_or("");
        if kind == "cut" {
            continue;
        }
        let start_s = f(&s["start_s"], "start_s", "segment")?;
        let end_s = f(&s["end_s"], "end_s", "segment")?;
        if kind == "graphic-insert" {
            inserts.push((start_s, end_s));
        }
        let mut colors = Vec::new();
        for c in s["palette"]["colors"].as_array().into_iter().flatten() {
            if let (Some(hex), Some(share)) = (c["hex"].as_str(), c["share"].as_f64()) {
                if let Ok(rgba) = Rgba::parse(hex) {
                    colors.push((rgba, share));
                }
            }
        }
        let start_frame = s["start_frame"].as_u64().unwrap_or(0) as usize;
        for (k, v) in s["energy_curve"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            if let (Some(e), Some(slot)) = (v.as_f64(), energy.get_mut(start_frame + k)) {
                *slot = e;
            }
        }
        shots.push(Shot {
            start_s,
            end_s,
            colors,
        });
    }
    Ok(Side {
        fps,
        duration_s,
        cuts,
        shots,
        inserts,
        energy,
    })
}

#[derive(Debug, Clone, PartialEq)]
struct Scored {
    score: f64,
    detail: Value,
}

/// Compare a render document against a reference document.
pub fn compare(reference: &Value, render: &Value, tolerance_s: f64) -> Result<Value, RefError> {
    if !(tolerance_s.is_finite() && tolerance_s >= 0.0) {
        return Err(RefError::new(
            "ref-bad-option",
            "--tolerance must be a non-negative number of seconds",
            "try --tolerance 0.25",
        ));
    }
    let r = parse(reference)?;
    let m = parse(render)?;
    let mut findings = Vec::new();

    let cuts = cut_metric(&r, &m, tolerance_s, &mut findings);
    let (shots, pairs) = shot_metric(&r, &m, &mut findings);
    let energy = energy_metric(&r, &m, &mut findings);
    let palette = palette_metric(&r, &m, &pairs, &mut findings);
    let inserts = insert_metric(&r, &m, &mut findings);

    let overall = 0.25 * cuts.score
        + 0.20 * shots.score
        + 0.20 * energy.score
        + 0.15 * palette.score
        + 0.20 * inserts.score;
    Ok(json!({
        "ok": true,
        "schema": "kinema-ref-diff/1",
        "tolerance_s": tolerance_s,
        "overall": round4(overall),
        "scores": {
            "cut_alignment": round4(cuts.score),
            "shot_durations": round4(shots.score),
            "energy_correlation": round4(energy.score),
            "palette": round4(palette.score),
            "insert_vs_cut": round4(inserts.score),
        },
        "detail": {
            "cut_alignment": cuts.detail,
            "shot_durations": shots.detail,
            "energy_correlation": energy.detail,
            "palette": palette.detail,
            "insert_vs_cut": inserts.detail,
        },
        "findings": findings,
    }))
}

fn round4(x: f64) -> f64 {
    (x * 10000.0).round() / 10000.0
}

fn finding(code: &str, severity: &str, evidence: Value, hint: String) -> Value {
    json!({
        "code": code,
        "severity": severity,
        "comp": null,
        "layer": null,
        "frame": null,
        "evidence": evidence,
        "hint": hint,
        "fix_op": null,
        "doc": DOC,
    })
}

/// F1 of greedy nearest matching within `tolerance_s`.
fn cut_metric(r: &Side, m: &Side, tolerance_s: f64, findings: &mut Vec<Value>) -> Scored {
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (i, a) in r.cuts.iter().enumerate() {
        for (j, b) in m.cuts.iter().enumerate() {
            let d = (a - b).abs();
            if d <= tolerance_s {
                pairs.push((d, i, j));
            }
        }
    }
    pairs.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
    let mut used_r = vec![false; r.cuts.len()];
    let mut used_m = vec![false; m.cuts.len()];
    let mut errors = Vec::new();
    for (d, i, j) in pairs {
        if !used_r[i] && !used_m[j] {
            used_r[i] = true;
            used_m[j] = true;
            errors.push(d);
        }
    }
    for (i, a) in r.cuts.iter().enumerate() {
        if !used_r[i] {
            findings.push(finding(
                "ref-cut-missing",
                "warn",
                json!({ "ref_t": a }),
                format!("The reference cuts at {a:.2}s and the render has no cut within {tolerance_s}s. Add a hard cut there, or check the shot that should start at that time."),
            ));
        }
    }
    for (j, b) in m.cuts.iter().enumerate() {
        if !used_m[j] {
            findings.push(finding(
                "ref-cut-extra",
                "info",
                json!({ "render_t": b }),
                format!("The render cuts at {b:.2}s where the reference does not. Remove the cut, or move it into the shot the reference holds there."),
            ));
        }
    }
    let total = r.cuts.len() + m.cuts.len();
    let score = if total == 0 {
        1.0
    } else {
        2.0 * errors.len() as f64 / total as f64
    };
    let mean_error = if errors.is_empty() {
        Value::Null
    } else {
        json!(round4(errors.iter().sum::<f64>() / errors.len() as f64))
    };
    Scored {
        score,
        detail: json!({
            "ref_cuts": r.cuts.len(),
            "render_cuts": m.cuts.len(),
            "matched": errors.len(),
            "mean_abs_error_s": mean_error,
            "tolerance_s": tolerance_s,
        }),
    }
}

/// Pair shots by start time, then score each pair's duration ratio.
fn shot_metric(r: &Side, m: &Side, findings: &mut Vec<Value>) -> (Scored, Vec<(usize, usize)>) {
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (i, a) in r.shots.iter().enumerate() {
        for (j, b) in m.shots.iter().enumerate() {
            let d = (a.start_s - b.start_s).abs();
            if d <= SHOT_PAIR_S {
                pairs.push((d, i, j));
            }
        }
    }
    pairs.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
    let mut used_r = vec![false; r.shots.len()];
    let mut used_m = vec![false; m.shots.len()];
    let mut matched: Vec<(usize, usize)> = Vec::new();
    for (_, i, j) in pairs {
        if !used_r[i] && !used_m[j] {
            used_r[i] = true;
            used_m[j] = true;
            matched.push((i, j));
        }
    }
    matched.sort();
    let mut per_shot = Vec::new();
    for (i, a) in r.shots.iter().enumerate() {
        let ref_dur = a.end_s - a.start_s;
        match matched.iter().find(|(ri, _)| *ri == i) {
            None => {
                per_shot.push(0.0);
                findings.push(finding(
                    "ref-shot-missing",
                    "warn",
                    json!({ "ref_start_s": a.start_s, "ref_end_s": a.end_s }),
                    format!("The reference holds a shot from {:.2}s to {:.2}s that the render does not have. Build that shot, or merge it into its neighbour the way the reference does.", a.start_s, a.end_s),
                ));
            }
            Some(&(_, j)) => {
                let b = &m.shots[j];
                let render_dur = b.end_s - b.start_s;
                let ratio = if ref_dur > 0.0 {
                    render_dur / ref_dur
                } else {
                    0.0
                };
                per_shot.push((1.0 - ratio.max(1e-9).ln().abs()).max(0.0));
                if ratio < RATIO_BAND.0 || ratio > RATIO_BAND.1 {
                    findings.push(finding(
                        "ref-shot-duration",
                        "warn",
                        json!({ "ref_start_s": a.start_s, "ref_dur_s": round4(ref_dur), "render_dur_s": round4(render_dur), "ratio": round4(ratio) }),
                        format!("The shot at {:.2}s runs {ratio:.2}x the reference duration. Retime it toward {ref_dur:.2}s.", a.start_s),
                    ));
                }
            }
        }
    }
    let score = if per_shot.is_empty() {
        if m.shots.is_empty() {
            1.0
        } else {
            0.0
        }
    } else {
        per_shot.iter().sum::<f64>() / per_shot.len() as f64
    };
    (
        Scored {
            score,
            detail: json!({
                "ref_shots": r.shots.len(),
                "render_shots": m.shots.len(),
                "matched": matched.len(),
            }),
        },
        matched,
    )
}

/// Pearson correlation of the two motion-energy curves on the reference's time grid.
fn energy_metric(r: &Side, m: &Side, findings: &mut Vec<Value>) -> Scored {
    let steps = (r.duration_s.min(m.duration_s) * r.fps).floor().max(0.0) as usize;
    let a: Vec<f64> = r.energy.iter().take(steps).copied().collect();
    let b: Vec<f64> = (0..steps.min(r.energy.len()))
        .map(|k| {
            let idx = ((k as f64 / r.fps) * m.fps).round() as usize;
            m.energy.get(idx).copied().unwrap_or(0.0)
        })
        .collect();
    let corr = pearson(&a, &b);
    if corr < 0.5 {
        findings.push(finding(
            "ref-energy-mismatch",
            "warn",
            json!({ "pearson_r": round4(corr) }),
            "Motion energy over time does not follow the reference. Check where motion starts, peaks and stops against the reference shot ladder.".to_string(),
        ));
    }
    Scored {
        score: corr.max(0.0),
        detail: json!({ "pearson_r": round4(corr), "samples": a.len() }),
    }
}

fn pearson(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len().min(b.len());
    if n < 2 {
        return 0.0;
    }
    let (a, b) = (&a[..n], &b[..n]);
    let ma = a.iter().sum::<f64>() / n as f64;
    let mb = b.iter().sum::<f64>() / n as f64;
    let mut cov = 0.0;
    let mut va = 0.0;
    let mut vb = 0.0;
    for k in 0..n {
        let (da, db) = (a[k] - ma, b[k] - mb);
        cov += da * db;
        va += da * da;
        vb += db * db;
    }
    if va == 0.0 && vb == 0.0 {
        return 1.0;
    }
    if va == 0.0 || vb == 0.0 {
        return 0.0;
    }
    cov / (va * vb).sqrt()
}

/// Share-weighted mean deltaE from each reference colour to its nearest render colour,
/// averaged over the matched shots.
fn palette_metric(
    r: &Side,
    m: &Side,
    pairs: &[(usize, usize)],
    findings: &mut Vec<Value>,
) -> Scored {
    let mut dists = Vec::new();
    for &(i, j) in pairs {
        let (a, b) = (&r.shots[i].colors, &m.shots[j].colors);
        if a.is_empty() || b.is_empty() {
            continue;
        }
        let total: f64 = a.iter().map(|(_, s)| s).sum();
        if total <= 0.0 {
            continue;
        }
        let d: f64 = a
            .iter()
            .map(|(ca, sa)| {
                let nearest = b
                    .iter()
                    .map(|(cb, _)| color::delta_e(*ca, *cb))
                    .fold(f64::MAX, f64::min);
                nearest * sa / total
            })
            .sum();
        dists.push(d);
        if d > PALETTE_FINDING {
            findings.push(finding(
                "ref-palette-distance",
                "warn",
                json!({ "ref_start_s": r.shots[i].start_s, "delta_e": round4(d) }),
                format!("The colours at {:.2}s sit {d:.3} deltaE from the reference. Move the palette toward the reference's dominant colours.", r.shots[i].start_s),
            ));
        }
    }
    let mean = if dists.is_empty() {
        None
    } else {
        Some(dists.iter().sum::<f64>() / dists.len() as f64)
    };
    let score = mean.map_or(1.0, |d| (1.0 - d / PALETTE_ZERO).max(0.0));
    Scored {
        score,
        detail: json!({
            "compared_shots": dists.len(),
            "mean_delta_e": mean.map(round4),
        }),
    }
}

/// Graphic inserts must match inserts. A reference insert the render cuts through is the
/// failure the reference analysis warned about.
fn insert_metric(r: &Side, m: &Side, findings: &mut Vec<Value>) -> Scored {
    let mut matched = 0usize;
    for &(rs, re) in &r.inserts {
        let dur = (re - rs).max(0.0);
        let overlapped = m.inserts.iter().any(|&(ms, me)| {
            let ov = re.min(me) - rs.max(ms);
            ov >= 0.5 * dur && ov > 0.0
        });
        if overlapped {
            matched += 1;
            continue;
        }
        let cut_inside = m.cuts.iter().find(|&&c| c > rs && c < re);
        match cut_inside {
            Some(c) => findings.push(finding(
                "ref-insert-as-cut",
                "warn",
                json!({ "ref_start_s": rs, "ref_end_s": re, "render_cut_s": c }),
                format!("The render cuts at {c:.2}s inside the graphic insert from {rs:.2}s to {re:.2}s. An insert has no hard cut: hold one continuous shot and animate the objects inside it."),
            )),
            None => findings.push(finding(
                "ref-insert-missing",
                "warn",
                json!({ "ref_start_s": rs, "ref_end_s": re }),
                format!("The reference has a graphic insert from {rs:.2}s to {re:.2}s that the render does not reproduce."),
            )),
        }
    }
    for &(ms, me) in &m.inserts {
        let dur = (me - ms).max(0.0);
        let has_ref = r.inserts.iter().any(|&(rs, re)| {
            let ov = re.min(me) - rs.max(ms);
            ov >= 0.5 * dur && ov > 0.0
        });
        if !has_ref {
            findings.push(finding(
                "ref-insert-extra",
                "info",
                json!({ "render_start_s": ms, "render_end_s": me }),
                format!("The render has a graphic insert from {ms:.2}s to {me:.2}s where the reference has none."),
            ));
        }
    }
    let score = match (r.inserts.len(), m.inserts.len()) {
        (0, 0) => 1.0,
        (0, _) => 0.5,
        (n, _) => matched as f64 / n as f64,
    };
    Scored {
        score,
        detail: json!({
            "ref_inserts": r.inserts.len(),
            "render_inserts": m.inserts.len(),
            "matched": matched,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal `kinema-ref/1` document with the given cuts and shots.
    /// Each shot is (type, start_s, end_s, colour hex).
    fn doc(fps: f64, duration: f64, cuts: &[f64], shots: &[(&str, f64, f64, &str)]) -> Value {
        let frames = (duration * fps).round() as usize;
        let mut segments = Vec::new();
        for &c in cuts {
            segments.push(json!({"type": "cut", "start_frame": (c * fps).round() as usize, "end_frame": (c * fps).round() as usize, "start_s": c, "end_s": c, "energy_curve": [], "palette": null}));
        }
        for &(t, s, e, hex) in shots {
            let sf = (s * fps).round() as usize;
            let ef = (e * fps).round() as usize;
            segments.push(json!({
                "type": t, "start_frame": sf, "end_frame": ef, "start_s": s, "end_s": e,
                "energy_curve": vec![0.1; ef - sf],
                "palette": {"colors": [{"hex": hex, "share": 1.0}], "background": "white", "accent": null},
            }));
        }
        json!({
            "schema": SCHEMA,
            "sampling": {"fps_sample": fps},
            "analysis": {
                "frames": frames,
                "duration_s": duration,
                "cuts": cuts.iter().map(|c| json!({"frame": (c * fps).round() as usize, "t": c})).collect::<Vec<_>>(),
                "segments": segments,
            }
        })
    }

    fn reference() -> Value {
        doc(
            4.0,
            12.0,
            &[4.0],
            &[
                ("static", 0.0, 4.0, "#ffffff"),
                ("cut", 4.0, 4.0, "#000000"),
                ("graphic-insert", 4.0, 8.0, "#ffffff"),
                ("static", 8.0, 12.0, "#ffffff"),
            ],
        )
    }

    #[test]
    fn an_identical_render_scores_one_with_no_findings() {
        let r = reference();
        let out = compare(&r, &r, DEFAULT_TOLERANCE_S).unwrap();
        assert_eq!(out["overall"], 1.0, "{out}");
        assert!(out["findings"].as_array().unwrap().is_empty(), "{out}");
    }

    #[test]
    fn a_render_is_deterministic() {
        let r = reference();
        let mut m = reference();
        m["sampling"]["fps_sample"] = json!(4.0);
        assert_eq!(
            compare(&r, &m, 0.25).unwrap(),
            compare(&r, &m, 0.25).unwrap()
        );
    }

    #[test]
    fn a_cut_inside_a_graphic_insert_is_named_as_such() {
        let r = reference();
        let m = doc(
            4.0,
            12.0,
            &[4.0, 6.0],
            &[
                ("static", 0.0, 4.0, "#ffffff"),
                ("static", 4.0, 6.0, "#ffffff"),
                ("static", 6.0, 12.0, "#ffffff"),
            ],
        );
        let out = compare(&r, &m, 0.25).unwrap();
        let codes: Vec<&str> = out["findings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["code"].as_str().unwrap())
            .collect();
        assert!(codes.contains(&"ref-insert-as-cut"), "{codes:?}");
        assert!(out["scores"]["insert_vs_cut"].as_f64().unwrap() < 1.0);
    }

    #[test]
    fn a_cut_outside_tolerance_is_missing_and_extra() {
        let r = reference();
        let m = doc(
            4.0,
            12.0,
            &[5.0],
            &[
                ("static", 0.0, 5.0, "#ffffff"),
                ("static", 5.0, 12.0, "#ffffff"),
            ],
        );
        let out = compare(&r, &m, 0.25).unwrap();
        let codes: Vec<&str> = out["findings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["code"].as_str().unwrap())
            .collect();
        assert!(codes.contains(&"ref-cut-missing"), "{codes:?}");
        assert!(codes.contains(&"ref-cut-extra"), "{codes:?}");
        assert_eq!(out["scores"]["cut_alignment"], 0.0);
    }

    #[test]
    fn a_cut_within_tolerance_aligns() {
        let r = reference();
        let m = doc(
            4.0,
            12.0,
            &[4.1],
            &[
                ("static", 0.0, 4.1, "#ffffff"),
                ("static", 4.1, 12.0, "#ffffff"),
            ],
        );
        let out = compare(&r, &m, 0.25).unwrap();
        assert_eq!(out["scores"]["cut_alignment"], 1.0);
        assert_eq!(out["detail"]["cut_alignment"]["matched"], 1);
    }

    #[test]
    fn a_doubled_shot_is_a_duration_finding() {
        let r = reference();
        let m = doc(
            4.0,
            12.0,
            &[4.0],
            &[
                ("static", 0.0, 4.0, "#ffffff"),
                ("cut", 4.0, 4.0, "#000000"),
                ("graphic-insert", 4.0, 12.0, "#ffffff"),
            ],
        );
        let out = compare(&r, &m, 0.25).unwrap();
        let codes: Vec<&str> = out["findings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["code"].as_str().unwrap())
            .collect();
        assert!(codes.contains(&"ref-shot-duration"), "{codes:?}");
    }

    #[test]
    fn a_colour_far_from_the_reference_is_a_palette_finding() {
        let r = reference();
        let m = doc(
            4.0,
            12.0,
            &[4.0],
            &[
                ("static", 0.0, 4.0, "#ff0000"),
                ("cut", 4.0, 4.0, "#000000"),
                ("graphic-insert", 4.0, 8.0, "#ff0000"),
                ("static", 8.0, 12.0, "#ff0000"),
            ],
        );
        let out = compare(&r, &m, 0.25).unwrap();
        assert!(out["scores"]["palette"].as_f64().unwrap() < 1.0);
        let codes: Vec<&str> = out["findings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["code"].as_str().unwrap())
            .collect();
        assert!(codes.contains(&"ref-palette-distance"), "{codes:?}");
    }

    #[test]
    fn findings_carry_the_check_shape_and_a_hint() {
        let r = reference();
        let m = doc(4.0, 12.0, &[], &[("static", 0.0, 12.0, "#ffffff")]);
        let out = compare(&r, &m, 0.25).unwrap();
        for f in out["findings"].as_array().unwrap() {
            for key in ["code", "severity", "evidence", "hint", "fix_op", "doc"] {
                assert!(!f[key].is_null() || key == "fix_op", "{key} missing in {f}");
            }
            assert!(!f["hint"].as_str().unwrap().is_empty());
        }
    }

    #[test]
    fn a_negative_tolerance_is_refused() {
        let r = reference();
        assert_eq!(compare(&r, &r, -1.0).unwrap_err().code, "ref-bad-option");
    }

    #[test]
    fn a_json_that_is_not_a_reference_is_refused() {
        let dir = std::env::temp_dir().join("kinema-ref-diff-test");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("other.json");
        std::fs::write(&p, r#"{"schema":"something-else"}"#).unwrap();
        assert_eq!(load(&p).unwrap_err().code, "ref-bad-document");
    }

    #[test]
    fn pearson_handles_constant_curves() {
        assert_eq!(pearson(&[1.0, 1.0, 1.0], &[2.0, 2.0, 2.0]), 1.0);
        assert_eq!(pearson(&[1.0, 1.0, 1.0], &[1.0, 2.0, 3.0]), 0.0);
        assert!((pearson(&[1.0, 2.0, 3.0], &[2.0, 4.0, 6.0]) - 1.0).abs() < 1e-12);
    }
}
