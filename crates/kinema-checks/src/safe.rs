//! Safe areas for type inside a bake: SAFE-AREA.
//!
//! SMPTE ST 2046-1 puts title-safe at the centred 90% of the frame and action-safe at 93%.
//! A text sample's box must lie inside title-safe; the 93% rectangle is reported as context so a
//! fix can see how far it is from the looser action area, but title-safe is what is enforced.
//!
//! The boxes come from the bake's text manifest, the same file the TYPE-* detectors read. A bake
//! with no recorded text manifest is "text unknown": nothing here fires.

use crate::text::{self, Run};
use crate::Defect;
use kinema_doc::{Doc, LayerKind};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;

/// Title-safe is the centred 90% of width and height.
pub const TITLE_SAFE: f64 = 0.90;
/// Action-safe is the centred 93% of width and height.
pub const ACTION_SAFE: f64 = 0.93;

/// How far one box leaves a safe rectangle, in pixels.
struct Overflow {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
}

impl Overflow {
    fn of(run: &Run, width: f64, height: f64, share: f64) -> Self {
        let margin_x = width * (1.0 - share) / 2.0;
        let margin_y = height * (1.0 - share) / 2.0;
        let b = &run.bbox;
        Overflow {
            left: (margin_x - b.x).max(0.0),
            right: (b.right() - (width - margin_x)).max(0.0),
            top: (margin_y - b.y).max(0.0),
            bottom: (b.bottom() - (height - margin_y)).max(0.0),
        }
    }

    fn worst(&self) -> f64 {
        self.left.max(self.right).max(self.top).max(self.bottom)
    }

    fn outside(&self) -> bool {
        self.worst() > 1e-9
    }
}

/// SAFE-AREA for every compose video layer in `comp` whose text manifest is recorded and intact.
pub fn safe_area(doc: &Doc, comp: &str, project: &Path) -> Vec<Defect> {
    let mut out = Vec::new();
    let Ok(c) = doc.comp(comp) else {
        return out;
    };
    for layer in &c.layers {
        if layer.kind != LayerKind::Video {
            continue;
        }
        let Some(src) = layer.source.as_deref() else {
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
        let Some(runs) = text::read_runs(project, compose) else {
            continue;
        };
        let width = f64::from(compose.width);
        let height = f64::from(compose.height);
        if width <= 0.0 || height <= 0.0 {
            continue;
        }

        // One finding per block: a headline that moves may leave the safe area on several
        // sampled frames, but it is one block to fix, and the worst frame is the one to name.
        let mut blocks: BTreeMap<&str, (f64, &Run, Overflow)> = BTreeMap::new();
        for run in &runs {
            let overflow = Overflow::of(run, width, height, TITLE_SAFE);
            if !overflow.outside() {
                continue;
            }
            let worst = overflow.worst();
            match blocks.get(run.block.as_str()) {
                Some((seen, _, _)) if *seen >= worst => {}
                _ => {
                    blocks.insert(run.block.as_str(), (worst, run, overflow));
                }
            }
        }

        for (block, (worst, run, overflow)) in blocks {
            let action = Overflow::of(run, width, height, ACTION_SAFE);
            let pct_x = overflow.left.max(overflow.right) / width * 100.0;
            let pct_y = overflow.top.max(overflow.bottom) / height * 100.0;
            let pct = pct_x.max(pct_y);
            let text: String = run.text.chars().take(40).collect();
            out.push(Defect {
                code: "SAFE-AREA",
                severity: "error",
                comp: comp.to_string(),
                layer: Some(layer.id.clone()),
                frame: Some(run.first_frame),
                evidence: json!({
                    "block": block,
                    "text": text,
                    "bbox": { "x": run.bbox.x, "y": run.bbox.y, "w": run.bbox.w, "h": run.bbox.h },
                    "frame_size": [compose.width, compose.height],
                    "title_safe": { "share": TITLE_SAFE, "margin_px": [width * (1.0 - TITLE_SAFE) / 2.0, height * (1.0 - TITLE_SAFE) / 2.0] },
                    "action_safe": { "share": ACTION_SAFE, "overflow_px": action.worst() },
                    "overflow_px": {
                        "left": (overflow.left * 100.0).round() / 100.0,
                        "right": (overflow.right * 100.0).round() / 100.0,
                        "top": (overflow.top * 100.0).round() / 100.0,
                        "bottom": (overflow.bottom * 100.0).round() / 100.0,
                        "worst": (worst * 100.0).round() / 100.0
                    },
                    "overflow_pct": (pct * 100.0).round() / 100.0,
                }),
                hint: format!(
                    "`{text}` leaves title-safe by {worst:.0} px ({pct:.1}% of the frame) on frame {}: move or resize the block so its box stays inside the centred 90%",
                    run.first_frame
                ),
                fix_op: None,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinema_doc::{Asset, ComposeAsset, Layer, Op};
    use std::fs;

    fn compose_doc(bake_dir: &str, text_digest: &str, width: u32, height: u32) -> Doc {
        let mut doc = Doc::starter();
        doc.assets.insert(
            "shot".into(),
            Asset {
                tier: None,
                id: "shot".into(),
                kind: "compose".into(),
                path: bake_dir.into(),
                digest: String::new(),
                licence: None,
                compose: Some(ComposeAsset {
                    handles: 0,
                    entry: "beat.tsx".into(),
                    comp: "beat".into(),
                    props: Default::default(),
                    fps: 60.0,
                    frames: 1,
                    width,
                    height,
                    bake_dir: bake_dir.into(),
                    source_digest: "s".into(),
                    props_digest: "p".into(),
                    manifest_digest: "m".into(),
                    text_manifest_digest: text_digest.into(),
                }),
                media: None,
            },
        );
        let mut layer: Layer = doc.comps["main"].layers[0].clone();
        layer.id = "shot".into();
        layer.kind = LayerKind::Video;
        layer.solid = None;
        layer.start = 0.0;
        layer.duration = 1.0;
        layer.source = Some("shot".into());
        doc.apply(&Op::InsertLayer {
            comp: "main".into(),
            index: None,
            layer: Box::new(layer),
            reason: "test".into(),
        })
        .unwrap();
        doc
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("kin-safe-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn run(block: &str, text: &str, x: f64, y: f64, w: f64, h: f64) -> String {
        format!(
            r##"{{"block":"{block}","text":"{text}","family":"Kinema Lato","weight":400,"style":"normal","size":80,"colour":"#111214","bbox":{{"x":{x},"y":{y},"w":{w},"h":{h}}},"first_frame":12,"last_frame":30,"small":false}}"##
        )
    }

    fn project_with(name: &str, runs: &[String]) -> (std::path::PathBuf, Doc) {
        let project = scratch(name);
        let bake = "bake/shot";
        fs::create_dir_all(project.join(bake)).unwrap();
        let body = format!(
            r#"{{"schema":"kinema.compose.text/1","composition":"beat","width":1920,"height":1080,"runs":[{}]}}"#,
            runs.join(",")
        );
        fs::write(
            project.join(bake).join(text::TEXT_MANIFEST_FILE),
            body.as_bytes(),
        )
        .unwrap();
        let digest = blake3::hash(body.as_bytes()).to_hex().to_string();
        (project, compose_doc(bake, &digest, 1920, 1080))
    }

    #[test]
    fn a_box_inside_title_safe_passes() {
        let (project, doc) = project_with("inside", &[run("headline", "Inside", 200.0, 200.0, 600.0, 100.0)]);
        assert!(safe_area(&doc, "main", &project).is_empty());
        let _ = fs::remove_dir_all(&project);
    }

    #[test]
    fn a_box_crossing_the_five_percent_margin_is_an_error() {
        // Title-safe starts at x = 96 on a 1920 frame. x = 90 leaves it by 6 px.
        let (project, doc) = project_with(
            "cross",
            &[run("headline", "This headline is far too wide for the safe area", 90.0, 54.0, 400.0, 100.0)],
        );
        let found = safe_area(&doc, "main", &project);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].code, "SAFE-AREA");
        assert_eq!(found[0].severity, "error");
        assert_eq!(found[0].frame, Some(12));
        assert_eq!(found[0].evidence["overflow_px"]["left"], json!(6.0));
        assert_eq!(found[0].evidence["text"], json!("This headline is far too wide for the sa"));
        assert!(found[0].hint.contains("leaves title-safe"), "{}", found[0].hint);
        let _ = fs::remove_dir_all(&project);
    }

    #[test]
    fn a_box_exactly_on_the_margin_passes() {
        // 5% of 1920 is 96 and 5% of 1080 is 54.
        let (project, doc) = project_with("edge", &[run("headline", "Edge", 96.0, 54.0, 400.0, 100.0)]);
        assert!(safe_area(&doc, "main", &project).is_empty());
        let _ = fs::remove_dir_all(&project);
    }
}
