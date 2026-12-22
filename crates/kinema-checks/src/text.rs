//! Type inside a bake: TYPE-FAKE and TYPE-SCALE, measured
//! on the text manifest that `kin compose bake` writes next to the bake's manifest.json.
//!
//! A baked composition is a video layer, so the document holds no text and the type rules could
//! not see a headline drawn inside it (gap G-07). The manifest records each piece of text the
//! page drew, with the family, weight, slant, size and colour Chrome computed for it, grouped by
//! block: the unit a headline is judged in. This module reads that file. It does not run Chrome.
//!
//! A bake with no recorded text manifest is "text unknown": nothing here fires and nothing is an
//! error. The digest the asset records is what makes a changed or missing file visible
//! (COMPOSE-STALE reports it).

use crate::Defect;
use kinema_doc::{ComposeAsset, Doc, LayerKind};
use serde_json::{json, Value};
use std::path::Path;

/// The sidecar the bake writes next to manifest.json.
pub const TEXT_MANIFEST_FILE: &str = "text-manifest.json";

/// A block whose weights differ by no more than this is emphasis, not a different face: one
/// step from Regular (400) to Bold (700) in the bundled Lato. Wider is a second cut.
pub const WEIGHT_STEP_MAX_SPREAD: u16 = 300;

/// The house minimum for any on-screen text at 1080p. Matches the film's TYPE.min.
pub const MIN_SIZE_1080P: f64 = 40.0;

/// The box a run occupied on the frame it was first seen, in composition pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bbox {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Bbox {
    pub fn right(&self) -> f64 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }
    pub fn area(&self) -> f64 {
        (self.w.max(0.0)) * (self.h.max(0.0))
    }
    /// The area both boxes cover.
    pub fn intersection(&self, other: &Bbox) -> f64 {
        let w = (self.right().min(other.right()) - self.x.max(other.x)).max(0.0);
        let h = (self.bottom().min(other.bottom()) - self.y.max(other.y)).max(0.0);
        w * h
    }
}

/// One run of type as the bake recorded it.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub block: String,
    pub text: String,
    pub family: String,
    pub weight: u16,
    pub italic: bool,
    pub style: String,
    pub size: f64,
    pub colour: String,
    pub first_frame: u32,
    pub last_frame: u32,
    pub bbox: Bbox,
    pub small: bool,
    pub allow_mixed: Option<String>,
}

/// TYPE-FAKE and TYPE-SCALE for every compose video layer
/// in `comp` whose bake recorded a text manifest that still hashes to the recorded digest.
pub fn text_defects(doc: &Doc, comp: &str, project: &Path) -> Vec<Defect> {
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
        let mut found = Vec::new();
        for run in &runs {
            fake_face(run, &mut found);
            small_text(run, compose.width, &mut found);
        }
        for mut d in found {
            d.comp = comp.into();
            d.layer = Some(l.id.clone());
            out.push(d);
        }
    }
    out
}

/// The runs of a bake's text manifest, when it is recorded and still intact. None otherwise.
pub fn read_runs(project: &Path, compose: &ComposeAsset) -> Option<Vec<Run>> {
    if compose.text_manifest_digest.is_empty() {
        return None;
    }
    let bytes = std::fs::read(project.join(&compose.bake_dir).join(TEXT_MANIFEST_FILE)).ok()?;
    if blake3::hash(&bytes).to_hex().as_str() != compose.text_manifest_digest {
        return None;
    }
    parse_runs(&serde_json::from_slice::<Value>(&bytes).ok()?)
}

/// One number out of a nested object in a manifest, zero when it is missing.
fn f64_of(value: &Value, object: &str, key: &str) -> f64 {
    value
        .get(object)
        .and_then(|o| o.get(key))
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
}

/// Parse the `runs` array of a text manifest. Unknown or malformed runs are skipped, never guessed.
pub fn parse_runs(manifest: &Value) -> Option<Vec<Run>> {
    let arr = manifest.get("runs")?.as_array()?;
    let mut out = Vec::new();
    for r in arr {
        let style = r
            .get("style")
            .and_then(Value::as_str)
            .unwrap_or("normal")
            .to_string();
        let (Some(block), Some(text), Some(family)) = (
            r.get("block").and_then(Value::as_str),
            r.get("text").and_then(Value::as_str),
            r.get("family").and_then(Value::as_str),
        ) else {
            continue;
        };
        out.push(Run {
            block: block.into(),
            text: text.into(),
            family: normalise_family(family),
            weight: r.get("weight").and_then(Value::as_u64).unwrap_or(400) as u16,
            italic: style != "normal",
            style,
            size: r.get("size").and_then(Value::as_f64).unwrap_or(0.0),
            colour: r.get("colour").and_then(Value::as_str).unwrap_or("").into(),
            first_frame: r.get("first_frame").and_then(Value::as_u64).unwrap_or(0) as u32,
            last_frame: r
                .get("last_frame")
                .and_then(Value::as_u64)
                .unwrap_or(u32::MAX as u64) as u32,
            bbox: Bbox {
                x: f64_of(r, "bbox", "x"),
                y: f64_of(r, "bbox", "y"),
                w: f64_of(r, "bbox", "w"),
                h: f64_of(r, "bbox", "h"),
            },
            small: r.get("small").and_then(Value::as_bool).unwrap_or(false),
            allow_mixed: r
                .get("allow_mixed")
                .and_then(Value::as_str)
                .map(str::to_string),
        });
    }
    Some(out)
}

/// The bundled name for a family as the page reports it: quotes off, and the `Kinema ` brand
/// alias (which keeps a failed load from reaching a system copy) dropped.
pub fn normalise_family(raw: &str) -> String {
    let unquoted = raw.trim().trim_matches(|c| c == '"' || c == '\'').trim();
    unquoted
        .strip_prefix("Kinema ")
        .unwrap_or(unquoted)
        .trim()
        .to_string()
}

/// TYPE-FAKE on a run: a family the bundle does not ship, a slant it has no face for, or a weight
/// no face of that family and slant ships. Each is what Chrome would have substituted silently.
fn fake_face(run: &Run, out: &mut Vec<Defect>) {
    let bundled = kinema_text::families()
        .iter()
        .any(|f| f.eq_ignore_ascii_case(&run.family));
    if !bundled {
        out.push(fake(
            "error",
            "font not bundled",
            json!({ "font": run.family, "text": run.text, "bundled": kinema_text::families() }),
            "unbundled families fall back to whatever the machine has, so the render stops being reproducible".into(),
            run.first_frame,
        ));
        return;
    }
    if run.italic && !kinema_text::has_italic(&run.family) {
        out.push(fake(
            "error",
            "synthetic oblique",
            json!({ "font": run.family, "text": run.text }),
            format!("{} ships no italic, so the slant would be a drawn copy; use weight or a bar for emphasis", run.family),
            run.first_frame,
        ));
        return;
    }
    let shipped = kinema_text::find(&run.family, run.weight, run.italic)
        .is_some_and(|f| f.info.weight == run.weight && f.info.italic == run.italic);
    if !shipped {
        out.push(fake(
            "error",
            "weight not available",
            json!({ "font": run.family, "text": run.text, "weight": run.weight, "available": kinema_text::weights(&run.family) }),
            format!("{} does not ship weight {} in this slant; the browser would pick a nearby face", run.family, run.weight),
            run.first_frame,
        ));
    }
}

fn fake(
    severity: &'static str,
    reason: &str,
    mut evidence: Value,
    hint: String,
    frame: u32,
) -> Defect {
    evidence["reason"] = json!(reason);
    Defect {
        code: "TYPE-FAKE",
        severity,
        comp: String::new(),
        layer: None,
        frame: Some(frame),
        evidence,
        hint,
        fix_op: None,
    }
}

/// TYPE-SCALE on a run: below 40 px once the composition is scaled to 1080p wide, unless the
/// author marked it data-small.
fn small_text(run: &Run, width: u32, out: &mut Vec<Defect>) {
    if run.small || width == 0 {
        return;
    }
    let at_1080 = run.size * 1920.0 / f64::from(width);
    if at_1080 < MIN_SIZE_1080P {
        out.push(Defect {
            code: "TYPE-SCALE",
            severity: "warn",
            comp: String::new(),
            layer: None,
            frame: Some(run.first_frame),
            evidence: json!({ "reason": "under 40 px at 1080p", "text": run.text, "size": run.size, "size_1080p": (at_1080 * 10.0).round() / 10.0, "width": width }),
            hint: "the floor is 40 px at 1080p; mark the run data-small only if the reader is meant to strain".into(),
            fix_op: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinema_doc::{Asset, Layer, Op};

    fn compose_doc(bake_dir: &str, text_digest: &str, width: u32) -> Doc {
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
                    height: width * 9 / 16,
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
            reason: "t".into(),
        })
        .unwrap();
        doc
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("kin-text-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn run(
        block: &str,
        text: &str,
        family: &str,
        weight: u16,
        style: &str,
        colour: &str,
        size: f64,
    ) -> String {
        format!(
            r##"{{"block":"{block}","text":"{text}","family":"{family}","weight":{weight},"style":"{style}","size":{size},"colour":"{colour}","bbox":{{"x":0,"y":0,"w":1,"h":1}},"first_frame":0,"last_frame":0,"small":false}}"##
        )
    }

    /// Write a text manifest into a fresh project and return the doc that points at it.
    fn project_with(name: &str, runs: &[String], width: u32) -> (std::path::PathBuf, Doc) {
        let project = scratch(name);
        let bake = "bake/shot";
        std::fs::create_dir_all(project.join(bake)).unwrap();
        let body = format!(
            r#"{{"schema":"kinema.compose.text/1","composition":"beat","width":{width},"height":{},"runs":[{}]}}"#,
            width * 9 / 16,
            runs.join(",")
        );
        std::fs::write(project.join(bake).join(TEXT_MANIFEST_FILE), body.as_bytes()).unwrap();
        let digest = blake3::hash(body.as_bytes()).to_hex().to_string();
        (project, compose_doc(bake, &digest, width))
    }

    #[test]
    fn a_single_style_block_passes_and_one_step_of_weight_is_emphasis() {
        let runs = [
            run(
                "headline",
                "Motion,",
                "Kinema Lato",
                400,
                "normal",
                "#111214",
                200.0,
            ),
            run(
                "headline",
                "written.",
                "Kinema Lato",
                700,
                "normal",
                "#111214",
                200.0,
            ),
            run(
                "kicker",
                "Plain line",
                "Kinema Lato",
                400,
                "normal",
                "#111214",
                56.0,
            ),
        ];
        let (project, doc) = project_with("one-style", &runs, 1920);
        let found = text_defects(&doc, "main", &project);
        assert!(found.is_empty(), "{found:?}");
        let _ = std::fs::remove_dir_all(&project);
    }

    #[test]
    fn a_face_the_bundle_does_not_ship_is_a_fake_error() {
        let runs = [
            run(
                "b",
                "Oops",
                "Times New Roman",
                400,
                "normal",
                "#111214",
                200.0,
            ),
            run(
                "c",
                "Slant",
                "Kinema Space Mono",
                400,
                "italic",
                "#111214",
                200.0,
            ),
            run("d", "Thin", "Kinema Lato", 300, "normal", "#111214", 200.0),
        ];
        let (project, doc) = project_with("fake", &runs, 1920);
        let found = text_defects(&doc, "main", &project);
        let fakes: Vec<&Defect> = found.iter().filter(|d| d.code == "TYPE-FAKE").collect();
        assert_eq!(fakes.len(), 3, "{found:?}");
        assert!(fakes.iter().all(|d| d.severity == "error"));
        let reasons: Vec<&str> = fakes
            .iter()
            .map(|d| d.evidence["reason"].as_str().unwrap())
            .collect();
        assert_eq!(
            reasons,
            [
                "font not bundled",
                "synthetic oblique",
                "weight not available"
            ]
        );
        let _ = std::fs::remove_dir_all(&project);
    }

    #[test]
    fn text_under_40_px_at_1080p_is_small_unless_marked() {
        let runs = [
            run("n", "tiny", "Kinema Lato", 400, "normal", "#111214", 30.0),
            run("n", "marked", "Kinema Lato", 400, "normal", "#111214", 30.0)
                .replace("\"small\":false", "\"small\":true"),
        ];
        let (project, doc) = project_with("scale", &runs, 1920);
        let found = text_defects(&doc, "main", &project);
        let scale: Vec<&Defect> = found.iter().filter(|d| d.code == "TYPE-SCALE").collect();
        assert_eq!(scale.len(), 1, "{found:?}");
        assert_eq!(scale[0].evidence["text"], "tiny");
        // The same 30 px is 60 px at 1080p on a 960-wide composition, so it passes there.
        let (project2, doc2) = project_with("scale-half", &runs[..1], 960);
        assert!(text_defects(&doc2, "main", &project2).is_empty());
        let _ = std::fs::remove_dir_all(&project);
        let _ = std::fs::remove_dir_all(&project2);
    }

    #[test]
    fn a_missing_or_unrecorded_text_manifest_is_not_an_error() {
        let project = scratch("missing");
        let doc = compose_doc("bake/shot", "", 1920);
        assert!(text_defects(&doc, "main", &project).is_empty());
        // Recorded digest but no file: still quiet here, COMPOSE-STALE names it.
        let doc = compose_doc("bake/shot", "abc", 1920);
        assert!(text_defects(&doc, "main", &project).is_empty());
        let _ = std::fs::remove_dir_all(&project);
    }
}
