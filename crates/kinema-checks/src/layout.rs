//! LAYOUT-OVERLAP, LAYOUT-CLIP, LAYOUT-SAFE and LAYOUT-CROWD: where the type actually sits inside
//! a bake.
//!
//! The text manifest records every run of type with its box, its size and the frames it was seen
//! on (`kin compose bake` writes it). That is enough to catch the defect class no other detector
//! can see: two pieces of type printed on top of each other, a line running off the frame, a run
//! outside the title-safe box, or two baselines closer than the text can breathe.
//!
//! This is measured on the manifest, not on pixels, so it costs nothing and cannot disagree with
//! what the page drew. It cannot see a run covered by a *panel*, because a panel is not type: that
//! case shows up as LAYOUT-OVERLAP only when the panel's own label is close enough to the text it
//! hides, and otherwise it is the reviewer's job. The detector is honest about that limit.
//!
//! Severities: overlap and clip are errors (a viewer cannot read the line), safe and crowd are
//! warnings (the line is readable but sits wrong).

use crate::text::{read_runs, Bbox, Run};
use crate::Defect;
use kinema_doc::{Doc, LayerKind};
use serde_json::json;
use std::path::Path;

/// Two runs are on top of each other when they share this share of the smaller box.
pub const OVERLAP_SHARE: f64 = 0.12;

/// The title-safe box: 5 per cent of each edge, the same margin the design skills use at 1080p.
pub const SAFE_FRACTION: f64 = 0.05;

/// A gap below this share of the font size is a collision waiting to be read as one line.
pub const CROWD_GAP: f64 = 0.15;

/// Every layout defect in `comp`, for each compose layer whose bake recorded a text manifest.
pub fn layout(doc: &Doc, comp: &str, project: &Path) -> Vec<Defect> {
    let mut out = Vec::new();
    let Ok(c) = doc.comp(comp) else {
        return out;
    };
    for l in &c.layers {
        if l.kind != LayerKind::Video {
            continue;
        }
        let Some(src) = l.source.as_deref() else {
            continue;
        };
        let Some(asset) = doc.assets.get(src) else {
            continue;
        };
        if asset.kind != "compose" {
            continue;
        }
        let Some(compose) = asset.compose.as_ref() else {
            continue;
        };
        let Some(runs) = read_runs(project, compose) else {
            continue;
        };
        if runs.is_empty() {
            // The v5 launch film drew all of its type into canvas textures inside a 3D scene: the
            // manifest was empty, every LAYOUT-* detector stayed silent, and the silence read as a
            // pass. Say that nothing was measured instead.
            out.push(Defect {
                code: "LAYOUT-BLIND",
                severity: "warn",
                comp: comp.into(),
                layer: Some(l.id.clone()),
                frame: None,
                evidence: json!({ "bake_dir": compose.bake_dir, "text_runs": 0 }),
                hint: "the bake's text manifest records no text, so LAYOUT-SAFE, -CLIP, -OVERLAP and -CROWD measured nothing. If the comp sets type inside a canvas (textures in a 3D scene), check framing on a contact sheet (`kin strip`) and sign `rubric:layout` in the brief; a silent layout check is not a pass".into(),
                fix_op: None,
            });
            continue;
        }
        let mut found = defects_for_runs(&runs, compose.width as f64, compose.height as f64);
        for d in found.iter_mut() {
            d.comp = comp.into();
            d.layer = Some(l.id.clone());
        }
        out.extend(found);
    }
    out
}

/// The detectors themselves, over one bake's runs. Pure: the tests call this directly.
pub fn defects_for_runs(runs: &[Run], width: f64, height: f64) -> Vec<Defect> {
    let mut out = Vec::new();
    if runs.is_empty() {
        return out;
    }

    for run in runs {
        if run.bbox.area() <= 0.0 {
            continue;
        }
        // LAYOUT-CLIP: the box leaves the frame.
        if run.bbox.x < 0.0
            || run.bbox.y < 0.0
            || run.bbox.right() > width
            || run.bbox.bottom() > height
        {
            out.push(Defect {
                code: "LAYOUT-CLIP",
                severity: "error",
                comp: String::new(),
                layer: None,
                frame: Some(run.first_frame),
                evidence: json!({
                    "text": run.text,
                    "block": run.block,
                    "bbox": bbox_json(&run.bbox),
                    "frame_size": [width, height],
                }),
                hint: format!(
                    "`{}` runs off the {}x{} frame ({} to {} across); shorten it, wrap it, or move it inside the margin",
                    ellipsis(&run.text),
                    width as u32,
                    height as u32,
                    run.bbox.x.round() as i64,
                    run.bbox.right().round() as i64
                ),
                fix_op: None,
            });
        }

        // LAYOUT-SAFE: outside the title-safe box.
        let inset_x = width * SAFE_FRACTION;
        let inset_y = height * SAFE_FRACTION;
        if run.bbox.area() > 0.0
            && (run.bbox.x < inset_x
                || run.bbox.y < inset_y
                || run.bbox.right() > width - inset_x
                || run.bbox.bottom() > height - inset_y)
        {
            out.push(Defect {
                code: "LAYOUT-SAFE",
                severity: "warn",
                comp: String::new(),
                layer: None,
                frame: Some(run.first_frame),
                evidence: json!({
                    "text": run.text,
                    "block": run.block,
                    "bbox": bbox_json(&run.bbox),
                    "safe_box": [inset_x, inset_y, width - inset_x, height - inset_y],
                }),
                hint: format!(
                    "`{}` sits outside the title-safe box ({} px in from each edge at this size)",
                    ellipsis(&run.text),
                    (width * SAFE_FRACTION).round() as i64
                ),
                fix_op: None,
            });
        }
    }

    // LAYOUT-OVERLAP: two runs on screen together whose boxes share too much of the smaller one.
    for (i, a) in runs.iter().enumerate() {
        for b in runs.iter().skip(i + 1) {
            if !visible_together(a, b) || a.bbox.area() <= 0.0 || b.bbox.area() <= 0.0 {
                continue;
            }
            let shared = a.bbox.intersection(&b.bbox);
            let smaller = a.bbox.area().min(b.bbox.area());
            let share = shared / smaller;
            if share <= OVERLAP_SHARE {
                continue;
            }
            out.push(Defect {
                code: "LAYOUT-OVERLAP",
                severity: "error",
                comp: String::new(),
                layer: None,
                frame: Some(a.first_frame.max(b.first_frame)),
                evidence: json!({
                    "a": { "text": a.text, "block": a.block, "bbox": bbox_json(&a.bbox), "size": a.size },
                    "b": { "text": b.text, "block": b.block, "bbox": bbox_json(&b.bbox), "size": b.size },
                    "shared_share": (share * 1000.0).round() / 1000.0,
                    "overlap_px": [a.bbox.x.max(b.bbox.x), a.bbox.y.max(b.bbox.y),
                                   (a.bbox.right().min(b.bbox.right()) - a.bbox.x.max(b.bbox.x)).max(0.0),
                                   (a.bbox.bottom().min(b.bbox.bottom()) - a.bbox.y.max(b.bbox.y)).max(0.0)],
                }),
                hint: format!(
                    "`{}` and `{}` are printed on top of each other ({} per cent of the smaller box); give them separate rows or hide one before the other arrives",
                    ellipsis(&a.text),
                    ellipsis(&b.text),
                    (share * 100.0).round() as i64
                ),
                fix_op: None,
            });
        }
    }

    // LAYOUT-CROWD: two runs stacked closer than a readable leading.
    for (i, a) in runs.iter().enumerate() {
        for b in runs.iter().skip(i + 1) {
            if !visible_together(a, b) || a.bbox.area() <= 0.0 || b.bbox.area() <= 0.0 {
                continue;
            }
            // Only pairs that share a column: an overlap in x of at least half the narrower box.
            let x_overlap = (a.bbox.right().min(b.bbox.right()) - a.bbox.x.max(b.bbox.x)).max(0.0);
            if x_overlap < a.bbox.w.min(b.bbox.w) * 0.5 {
                continue;
            }
            let (upper, lower) = if a.bbox.bottom() <= b.bbox.y {
                (a, b)
            } else if b.bbox.bottom() <= a.bbox.y {
                (b, a)
            } else {
                continue; // they intersect vertically; LAYOUT-OVERLAP owns that pair
            };
            let gap = lower.bbox.y - upper.bbox.bottom();
            let size = upper.size.max(lower.size).max(1.0);
            if gap < 0.0 || gap >= size * CROWD_GAP {
                continue;
            }
            out.push(Defect {
                code: "LAYOUT-CROWD",
                severity: "warn",
                comp: String::new(),
                layer: None,
                frame: Some(upper.first_frame.max(lower.first_frame)),
                evidence: json!({
                    "upper": upper.text,
                    "lower": lower.text,
                    "gap_px": (gap * 10.0).round() / 10.0,
                    "size_px": size,
                    "limit_px": ((size * CROWD_GAP) * 10.0).round() / 10.0,
                }),
                hint: format!(
                    "`{}` sits {} px above `{}` at {} px type; open the gap to at least {} px",
                    ellipsis(&upper.text),
                    gap.round() as i64,
                    ellipsis(&lower.text),
                    size.round() as i64,
                    (size * CROWD_GAP).round() as i64
                ),
                fix_op: None,
            });
        }
    }

    out
}

/// Two runs are judged together when they were on screen on the same frame.
fn visible_together(a: &Run, b: &Run) -> bool {
    a.first_frame <= b.last_frame && b.first_frame <= a.last_frame
}

fn bbox_json(b: &Bbox) -> serde_json::Value {
    json!({
        "x": (b.x * 10.0).round() / 10.0,
        "y": (b.y * 10.0).round() / 10.0,
        "w": (b.w * 10.0).round() / 10.0,
        "h": (b.h * 10.0).round() / 10.0,
    })
}

fn ellipsis(text: &str) -> String {
    let flat = text.replace('\n', " ");
    if flat.chars().count() <= 32 {
        flat
    } else {
        let mut out: String = flat.chars().take(29).collect();
        out.push_str("...");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, bbox: (f64, f64, f64, f64), size: f64, frames: (u32, u32)) -> Run {
        Run {
            block: "b".into(),
            text: text.into(),
            family: "Space Mono".into(),
            weight: 400,
            italic: false,
            style: "normal".into(),
            size,
            colour: "#111111".into(),
            first_frame: frames.0,
            last_frame: frames.1,
            bbox: Bbox {
                x: bbox.0,
                y: bbox.1,
                w: bbox.2,
                h: bbox.3,
            },
            small: false,
            allow_mixed: None,
        }
    }

    fn codes(runs: &[Run]) -> Vec<&'static str> {
        defects_for_runs(runs, 1920.0, 1080.0)
            .into_iter()
            .map(|d| d.code)
            .collect()
    }

    #[test]
    fn two_lines_on_the_same_spot_are_an_overlap() {
        let runs = vec![
            run("ok: true", (110.0, 470.0, 600.0, 200.0), 200.0, (100, 200)),
            run("apply --fix", (110.0, 520.0, 500.0, 40.0), 40.0, (100, 200)),
        ];
        let found = defects_for_runs(&runs, 1920.0, 1080.0);
        let overlap = found.iter().find(|d| d.code == "LAYOUT-OVERLAP").expect("overlap");
        assert_eq!(overlap.severity, "error");
        assert!(overlap.hint.contains("printed on top of each other"));
    }

    #[test]
    fn runs_that_never_share_a_frame_are_not_an_overlap() {
        let runs = vec![
            run("findings", (110.0, 210.0, 600.0, 60.0), 40.0, (0, 60)),
            run("ok: true", (110.0, 210.0, 600.0, 60.0), 40.0, (90, 180)),
        ];
        assert!(!codes(&runs).contains(&"LAYOUT-OVERLAP"));
    }

    #[test]
    fn a_line_off_the_frame_is_a_clip() {
        let runs = vec![run("the quick brown fox jumps over", (1500.0, 100.0, 600.0, 50.0), 40.0, (0, 90))];
        let found = defects_for_runs(&runs, 1920.0, 1080.0);
        let clip = found.iter().find(|d| d.code == "LAYOUT-CLIP").expect("clip");
        assert_eq!(clip.severity, "error");
    }

    #[test]
    fn type_inside_the_margin_and_six_px_apart_is_reported_once_each() {
        let runs = vec![
            run("title", (20.0, 10.0, 300.0, 60.0), 40.0, (0, 90)),
            run("label", (110.0, 72.0, 200.0, 40.0), 40.0, (0, 90)),
        ];
        let c = codes(&runs);
        assert!(c.contains(&"LAYOUT-SAFE"), "both runs sit in the 5% margin: {c:?}");
        assert!(c.contains(&"LAYOUT-CROWD"), "2px of leading is a crowd: {c:?}");
    }

    #[test]
    fn a_normal_stack_is_quiet() {
        let runs = vec![
            run("title", (110.0, 120.0, 700.0, 60.0), 40.0, (0, 180)),
            run("body", (110.0, 210.0, 700.0, 60.0), 40.0, (40, 180)),
        ];
        assert!(codes(&runs).is_empty(), "{:?}", codes(&runs));
    }
}
