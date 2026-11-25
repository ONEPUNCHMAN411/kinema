//! TYPE-INK-HIDDEN: a 3D letter that the set hides while the rest of its word shows.
//!
//! The compose ink probe (`packages/compose/src/three/inkProbe.ts`) records, on every motion-sample
//! frame of a bake, how many pixels each glyph of each 3D word would cover with nothing in front of
//! it (`expected`) and how many it still shows in the full scene (`visible`). Two rules:
//!
//! - **One letter hidden** (error): a glyph shows less than `GLYPH_MIN` of its ink while the other
//!   glyphs of the same word show at least `REST_MIN`, for at least `HOLD_S`. That is type sunk into
//!   or clipped by geometry: v7 rested "light" on a plinth with its baseline 1 cm under the top, so
//!   the g lost its descender and the word read "liaht".
//! - **Word buried** (warning): the word as a whole shows less than `WORD_MIN` of its ink for at
//!   least `WORD_HOLD_S`. A passing occluder is brief; a word half under the ground is not.
//!
//! Words too small to read (fewer than `MIN_WORD_PX` expected pixels at probe resolution) and glyphs
//! below `MIN_GLYPH_PX` are ignored.

use crate::Defect;
use serde_json::{json, Value};

/// A descender is only about a quarter of a g's ink, and losing it already turns g into a; so the
/// limit is tight, and the rest of the word must be nearly whole for the letter to be the outlier.
pub const GLYPH_MIN: f64 = 0.85;
pub const REST_MIN: f64 = 0.95;
pub const HOLD_S: f64 = 0.3;
pub const WORD_MIN: f64 = 0.75;
pub const WORD_HOLD_S: f64 = 1.0;
pub const MIN_WORD_PX: f64 = 300.0;
pub const MIN_GLYPH_PX: f64 = 25.0;

struct Hit {
    word: String,
    text: String,
    key: String,
    ch: String,
    index: u64,
    frame: u32,
    ratio: f64,
}

/// Runs of consecutive sampled frames (gap at most `max_gap` frames) as (first, last, worst ratio).
fn runs(mut frames: Vec<(u32, f64)>, max_gap: u32) -> Vec<(u32, u32, f64)> {
    frames.sort_by_key(|f| f.0);
    let mut out: Vec<(u32, u32, f64)> = Vec::new();
    for (f, r) in frames {
        match out.last_mut() {
            Some(last) if f.saturating_sub(last.1) <= max_gap => {
                last.1 = f;
                last.2 = last.2.min(r);
            }
            _ => out.push((f, f, r)),
        }
    }
    out
}

pub fn ink3d_defects(manifest: &Value, fps: f64, out: &mut Vec<Defect>) {
    let Some(entries) = manifest.get("ink3d").and_then(Value::as_array) else {
        return;
    };
    let stride = manifest.get("stride").and_then(Value::as_u64).unwrap_or(3) as u32;
    let mut glyph_hits: Vec<Hit> = Vec::new();
    let mut word_hits: Vec<Hit> = Vec::new();
    for e in entries {
        let frame = e.get("frame").and_then(Value::as_u64).unwrap_or(0) as u32;
        let Some(words) = e.get("words").and_then(Value::as_array) else {
            continue;
        };
        for w in words {
            let id = w.get("id").and_then(Value::as_str).unwrap_or("").to_string();
            let text = w.get("text").and_then(Value::as_str).unwrap_or("").to_string();
            let Some(glyphs) = w.get("glyphs").and_then(Value::as_array) else {
                continue;
            };
            let g: Vec<(String, u64, f64, f64)> = glyphs
                .iter()
                .map(|g| {
                    (
                        g.get("char").and_then(Value::as_str).unwrap_or("").to_string(),
                        g.get("index").and_then(Value::as_u64).unwrap_or(0),
                        g.get("expected").and_then(Value::as_f64).unwrap_or(0.0),
                        g.get("visible").and_then(Value::as_f64).unwrap_or(0.0),
                    )
                })
                .collect();
            let total: f64 = g.iter().map(|x| x.2).sum();
            if total < MIN_WORD_PX {
                continue;
            }
            let shown: f64 = g.iter().map(|x| x.3).sum();
            if shown / total < WORD_MIN {
                word_hits.push(Hit {
                    word: id.clone(),
                    text: text.clone(),
                    key: id.clone(),
                    ch: String::new(),
                    index: 0,
                    frame,
                    ratio: shown / total,
                });
            }
            for (i, (ch, index, exp, vis)) in g.iter().enumerate() {
                if *exp < MIN_GLYPH_PX {
                    continue;
                }
                let ratio = vis / exp;
                if ratio >= GLYPH_MIN {
                    continue;
                }
                let (rest_exp, rest_vis) = g
                    .iter()
                    .enumerate()
                    .filter(|(j, x)| *j != i && x.2 >= MIN_GLYPH_PX)
                    .fold((0.0, 0.0), |acc, (_, x)| (acc.0 + x.2, acc.1 + x.3));
                if rest_exp <= 0.0 || rest_vis / rest_exp < REST_MIN {
                    continue;
                }
                glyph_hits.push(Hit {
                    word: id.clone(),
                    text: text.clone(),
                    key: format!("{id}/{index}"),
                    ch: ch.clone(),
                    index: *index,
                    frame,
                    ratio,
                });
            }
        }
    }
    let gap = stride.max(1) * 2;
    emit(glyph_hits, fps, gap, HOLD_S, true, out);
    emit(word_hits, fps, gap, WORD_HOLD_S, false, out);
}

fn emit(hits: Vec<Hit>, fps: f64, gap: u32, hold: f64, glyph: bool, out: &mut Vec<Defect>) {
    let mut keys: Vec<String> = hits.iter().map(|h| h.key.clone()).collect();
    keys.sort();
    keys.dedup();
    for key in keys {
        let mine: Vec<&Hit> = hits.iter().filter(|h| h.key == key).collect();
        let first = mine[0];
        for (a, b, worst) in runs(mine.iter().map(|h| (h.frame, h.ratio)).collect(), gap) {
            let secs = (b - a) as f64 / fps;
            if secs + 1e-9 < hold {
                continue;
            }
            let from = (a as f64 / fps * 100.0).round() / 100.0;
            let to = (b as f64 / fps * 100.0).round() / 100.0;
            let shown = (worst * 100.0).round() / 100.0;
            out.push(if glyph {
                Defect {
                    code: "TYPE-INK-HIDDEN",
                    severity: "error",
                    comp: String::new(),
                    layer: None,
                    frame: Some(a),
                    evidence: json!({
                        "word": first.word, "text": first.text, "char": first.ch, "index": first.index,
                        "from_s": from, "to_s": to, "min_visible": shown,
                        "glyph_min": GLYPH_MIN, "rest_min": REST_MIN,
                    }),
                    hint: format!(
                        "the \"{}\" in \"{}\" shows only {:.0}% of its ink from {from:.2} s to {to:.2} s while the rest of the word shows: it is sunk into or clipped by geometry. Rest type on a surface with layout anchor 'ink-bottom' (descenders included), or move it clear; see the typography skill",
                        first.ch, first.text, shown * 100.0
                    ),
                    fix_op: None,
                }
            } else {
                Defect {
                    code: "TYPE-INK-HIDDEN",
                    severity: "warning",
                    comp: String::new(),
                    layer: None,
                    frame: Some(a),
                    evidence: json!({
                        "word": first.word, "text": first.text, "from_s": from, "to_s": to,
                        "min_visible": shown, "word_min": WORD_MIN,
                    }),
                    hint: format!(
                        "\"{}\" shows only {:.0}% of its ink for {secs:.1} s ({from:.2}-{to:.2} s): the set covers it for longer than a pass-by. Move the word or what is in front of it",
                        first.text, shown * 100.0
                    ),
                    fix_op: None,
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(frame: u32, glyphs: &[(&str, f64, f64)]) -> Value {
        json!({"frame": frame, "words": [{"id": "light#1", "text": "light", "glyphs":
            glyphs.iter().enumerate().map(|(i, (c, e, v))| json!({"char": c, "index": i, "expected": e, "visible": v})).collect::<Vec<_>>()
        }]})
    }

    fn manifest(entries: Vec<Value>) -> Value {
        json!({"stride": 3, "ink3d": entries})
    }

    #[test]
    fn a_sunk_descender_is_an_error_and_names_the_letter() {
        // v7: l, i, a, h, t in full; the g keeps only its bowl (55 %).
        let entries = (0..30)
            .map(|k| word(k * 3, &[("l", 120.0, 120.0), ("i", 90.0, 90.0), ("g", 200.0, 110.0), ("h", 130.0, 130.0), ("t", 100.0, 100.0)]))
            .collect();
        let mut out = Vec::new();
        ink3d_defects(&manifest(entries), 60.0, &mut out);
        assert_eq!(out.len(), 1, "{:?}", out.iter().map(|d| d.evidence.clone()).collect::<Vec<_>>());
        assert_eq!(out[0].code, "TYPE-INK-HIDDEN");
        assert_eq!(out[0].severity, "error");
        assert_eq!(out[0].evidence["char"], "g");
        assert!(out[0].hint.contains("ink-bottom"));
    }

    #[test]
    fn the_measured_v7_plinth_fires() {
        // Probe numbers from a v7 bake, 26-29 s: the g keeps 71-80 % of its ink, the rest 99-100 %.
        let measured = [
            (1560, [24.0, 17.0, 33.0, 34.0, 22.0], [24.0, 17.0, 41.0, 34.0, 22.0]),
            (1650, [58.0, 56.0, 100.0, 105.0, 64.0], [59.0, 56.0, 134.0, 106.0, 64.0]),
            (1740, [109.0, 106.0, 187.0, 223.0, 147.0], [109.0, 107.0, 251.0, 223.0, 147.0]),
        ];
        let chars = ["l", "i", "g", "h", "t"];
        let mut entries = Vec::new();
        for f in (1560..=1740).step_by(3) {
            // Interpolate between the measured samples so every stride frame has data.
            let (v, e) = if f < 1650 { (measured[0].1, measured[0].2) } else if f < 1740 { (measured[1].1, measured[1].2) } else { (measured[2].1, measured[2].2) };
            let g: Vec<(&str, f64, f64)> = (0..5).map(|i| (chars[i], e[i], v[i])).collect();
            entries.push(word(f, &g));
        }
        let mut out = Vec::new();
        ink3d_defects(&manifest(entries), 60.0, &mut out);
        assert_eq!(out.len(), 1, "{:?}", out.iter().map(|d| d.evidence.clone()).collect::<Vec<_>>());
        assert_eq!(out[0].evidence["char"], "g");
        assert_eq!(out[0].severity, "error");
    }

    #[test]
    fn a_brief_occluder_and_a_tiny_word_pass() {
        // The g is hidden for 3 samples (0.15 s at 60 fps, stride 3): a pass-by, not a defect.
        let mut entries: Vec<Value> = (0..3)
            .map(|k| word(k * 3, &[("l", 120.0, 120.0), ("g", 200.0, 40.0), ("t", 100.0, 100.0)]))
            .collect();
        // A word too small to read, hidden throughout.
        for k in 10..40 {
            entries.push(word(k * 3, &[("l", 20.0, 0.0), ("g", 30.0, 0.0), ("t", 20.0, 0.0)]));
        }
        let mut out = Vec::new();
        ink3d_defects(&manifest(entries), 60.0, &mut out);
        assert!(out.is_empty(), "{:?}", out.iter().map(|d| d.evidence.clone()).collect::<Vec<_>>());
    }

    #[test]
    fn a_word_half_under_the_ground_is_a_warning() {
        let entries = (0..40)
            .map(|k| word(k * 3, &[("l", 120.0, 60.0), ("i", 90.0, 45.0), ("g", 200.0, 90.0), ("h", 130.0, 65.0), ("t", 100.0, 50.0)]))
            .collect();
        let mut out = Vec::new();
        ink3d_defects(&manifest(entries), 60.0, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].severity, "warning");
    }

    #[test]
    fn no_probe_data_means_no_findings() {
        let mut out = Vec::new();
        ink3d_defects(&json!({"stride": 3, "tracks": []}), 60.0, &mut out);
        assert!(out.is_empty());
    }
}
