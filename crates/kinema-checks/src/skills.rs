//! Skills as an artefact, not a suggestion.
//!
//! A brief is written into the project, so what the agent read is a file with a digest. The
//! required set is computed from the film's own content: a silent type-only comp is never
//! asked for the sound or 3D skill, and a film with two shots is always asked for the
//! transitions one. Nothing here measures taste — it measures whether the craft layer was
//! consulted, which is the part an engine can honestly keep.

use crate::Defect;
use kinema_doc::{Doc, LayerKind};
use kinema_taste::{skill, Skill};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Where the brief lives, relative to the project root.
pub const BRIEF_REL: &str = ".kinema/brief.json";
/// The brief's schema tag.
pub const SCHEMA: &str = "kinema.brief/1";

/// One skill the film needs, and the content that made it necessary.
#[derive(Debug, Clone, PartialEq)]
pub struct Requirement {
    pub skill: String,
    pub why: String,
}

impl Requirement {
    fn to_json(&self) -> Value {
        json!({ "skill": self.skill, "why": self.why })
    }
}

pub fn brief_path(project: &Path) -> PathBuf {
    project.join(BRIEF_REL)
}

/// A skill's bytes, hashed. Any edit to the pack changes this.
pub fn digest_of(s: &Skill) -> String {
    let bytes = serde_json::to_vec(s).expect("a skill serialises");
    blake3::hash(&bytes).to_hex().to_string()
}

/// The digest of a brief's body, with the digest field itself removed, so the file can be
/// checked for hand edits.
pub fn body_digest(v: &Value) -> String {
    let mut body = v.clone();
    if let Some(o) = body.as_object_mut() {
        o.remove("digest");
    }
    let text = serde_json::to_string(&body).expect("json serialises");
    blake3::hash(text.as_bytes()).to_hex().to_string()
}

fn require(out: &mut Vec<Requirement>, id: &str, why: impl Into<String>) {
    // A skill named here but missing from this build is not a requirement: asking for
    // something the engine cannot show an agent would be a false gate.
    if skill(id).is_none() || out.iter().any(|r| r.skill == id) {
        return;
    }
    out.push(Requirement {
        skill: id.to_string(),
        why: why.into(),
    });
}

/// What this film needs, computed from its content. Always the contract and the tells; the
/// rest only when the film contains the thing the skill is about.
pub fn required(doc: &Doc, project: &Path) -> Vec<Requirement> {
    let mut out = Vec::new();
    require(&mut out, "craft-contract", "every film: the bar and the order of work");
    require(&mut out, "agent-tells", "every film: the habits that read as generated");

    let mut audio = false;
    let mut text = false;
    let mut shots = 0usize;
    let mut moves = false;
    for comp in doc.comps.values() {
        let videos = comp
            .layers
            .iter()
            .filter(|l| l.kind == LayerKind::Video)
            .count();
        shots = shots.max(videos);
        if comp.layers.iter().any(|l| l.kind == LayerKind::Audio) {
            audio = true;
        }
        if comp.layers.iter().any(|l| l.kind == LayerKind::Text) {
            text = true;
        }
        if comp.layers.iter().any(|l| {
            matches!(l.kind, LayerKind::Video | LayerKind::Text | LayerKind::Image)
                && l.duration > 0.0
        }) {
            moves = true;
        }
    }
    // A compose shot can carry its type in the TSX manifest, so text is not only a layer kind.
    if doc.assets.values().any(|a| a.path.contains("text-manifest")) {
        text = true;
    }

    if audio {
        require(&mut out, "sound-design", "the comp has audio layers");
        require(&mut out, "beat-sync", "the comp has audio layers");
    }
    if shots >= 2 {
        require(
            &mut out,
            "transitions",
            format!("{shots} video layers cut against each other in one comp"),
        );
    }
    if text {
        require(&mut out, "typography", "the comp sets type");
        require(&mut out, "kinetic-type", "the comp sets type");
    }
    if moves {
        require(&mut out, "motion-curves", "layers move over time");
        require(&mut out, "motion-direction", "layers move over time");
    }
    let scenes = project.join("assets").join("scenes");
    let models = doc
        .assets
        .values()
        .any(|a| matches!(a.kind.as_str(), "model" | "hdri" | "scene" | "gltf"));
    if scenes.is_dir() || models {
        require(
            &mut out,
            "3d-asset-craft",
            "the project has a scene spec or 3D assets",
        );
    }
    if doc.assets.values().any(|a| a.licence.is_some()) {
        require(
            &mut out,
            "asset-legal",
            "assets carry licence datablocks that a release render relies on",
        );
    }
    out
}

/// One skill a brief recorded whose text has changed since: the version or the digest of the
/// bytes differs from what the build now holds. A skill the build no longer has is not stale;
/// it is reported as SKILL-DRIFT.
#[derive(Debug, Clone, PartialEq)]
pub struct Stale {
    pub id: String,
    pub stored_version: String,
    pub current_version: String,
    pub digest_match: bool,
}

/// The recorded skills whose version or bytes differ from the catalog (`skills`). The same rule
/// `kin check`, the release gate and `kin brief check` all read.
pub fn stale(brief: &Value, skills: &[kinema_taste::Skill]) -> Vec<Stale> {
    recorded(brief)
        .into_iter()
        .filter_map(|(id, version, digest)| {
            let s = skills.iter().find(|s| s.id == id)?;
            let digest_match = digest_of(s) == digest;
            (!digest_match || s.version != version).then(|| Stale {
                id,
                stored_version: version,
                current_version: s.version.clone(),
                digest_match,
            })
        })
        .collect()
}

/// The typed `brief-stale` error: one defect naming every changed skill with its stored and
/// current version.
pub fn brief_stale_defect(list: &[Stale]) -> Defect {
    let named: Vec<String> = list
        .iter()
        .map(|s| {
            format!(
                "`{}` stored v{}, now v{}{}",
                s.id,
                s.stored_version,
                s.current_version,
                if s.digest_match { "" } else { " (bytes changed)" }
            )
        })
        .collect();
    Defect {
        code: "brief-stale",
        severity: "error",
        comp: "all".to_string(),
        layer: None,
        frame: None,
        evidence: json!({
            "error": { "code": "brief-stale", "message": named.join("; ") },
            "stale": list.iter().map(|s| json!({
                "id": s.id,
                "stored_version": s.stored_version,
                "current_version": s.current_version,
                "digest_match": s.digest_match,
            })).collect::<Vec<_>>(),
        }),
        hint: "re-run kin brief and read the changed skills: kin brief --for \"<task>\" --project <dir> --save, then kin skills show <id>".to_string(),
        fix_op: None,
    }
}

/// Read the brief, insisting only that it parses and carries this schema.
pub fn read_brief(project: &Path) -> Result<Value, String> {
    let path = brief_path(project);
    let text = std::fs::read_to_string(&path)
        .map_err(|_| format!("no brief at {BRIEF_REL}; nothing records what was read"))?;
    let v: Value = serde_json::from_str(&text)
        .map_err(|e| format!("{BRIEF_REL} is not JSON: {e}"))?;
    if v["schema"] != SCHEMA {
        return Err(format!(
            "{BRIEF_REL} has schema {}, expected {SCHEMA}",
            v["schema"]
        ));
    }
    Ok(v)
}

/// The skills a brief records, as id, version, digest.
pub fn recorded(v: &Value) -> Vec<(String, String, String)> {
    v["skills"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| {
            (
                s["id"].as_str().unwrap_or("").to_string(),
                s["version"].as_str().unwrap_or("").to_string(),
                s["digest"].as_str().unwrap_or("").to_string(),
            )
        })
        .filter(|(id, _, _)| !id.is_empty())
        .collect()
}

fn defect(
    code: &'static str,
    severity: &'static str,
    message: String,
    hint: String,
) -> Defect {
    Defect {
        code,
        severity,
        comp: "all".to_string(),
        layer: None,
        frame: None,
        evidence: json!({ "message": message }),
        hint,
        fix_op: None,
    }
}

/// Whether an assert names a detector this build runs, as opposed to a rubric line or a
/// human review.
pub fn is_detector(check: &str) -> bool {
    kinema_taste::DETECTORS.contains(&check)
}

/// Gates added after the packs were written still owe an agent a reading. The prefix map
/// covers those, so a fired finding never points at nothing.
const GATE_SKILLS: &[(&str, &[&str])] = &[
    ("CAMERA-", &["camera-language", "motion-curves"]),
    ("LAYOUT-", &["shot-composition", "typography"]),
    ("CUE-", &["sound-design", "beat-sync"]),
    ("LIGHT-", &["colour-system"]),
    ("AUDIO-", &["sound-design"]),
    ("PALETTE", &["colour-system"]),
    ("SKILL-", &["craft-contract"]),
];

/// The skills whose asserts claim a detector, so a fired finding can point at the reading
/// that explains it. Computed from the packs where they claim it, then from the gate map for
/// the ones that arrived later.
pub fn skills_for_code(code: &str) -> Vec<String> {
    let mut out: Vec<String> = kinema_taste::skills()
        .iter()
        .filter(|s| s.asserts.iter().any(|a| a.check == code))
        .map(|s| s.id.clone())
        .collect();
    if out.is_empty() {
        for (prefix, ids) in GATE_SKILLS {
            if code.starts_with(prefix) {
                out.extend(ids.iter().filter(|id| skill(id).is_some()).map(|id| id.to_string()));
            }
        }
    }
    out
}

/// Write a brief that covers every skill this film needs, signed off by whoever ran it. This
/// is the fixture a test needs, and the shortcut a reviewer who has read all of them may take;
/// it is not a substitute for reading them.
pub fn scaffold_brief(doc: &Doc, project: &Path, task: &str) -> Result<PathBuf, String> {
    let reqs = required(doc, project);
    let mut signoff = serde_json::Map::new();
    let mut skills = Vec::new();
    for r in &reqs {
        let Some(s) = skill(&r.skill) else { continue };
        skills.push(json!({
            "id": s.id, "version": s.version, "digest": digest_of(s), "selected": "required"
        }));
        for a in &s.asserts {
            if !is_detector(&a.check) {
                signoff.insert(
                    a.check.clone(),
                    json!({ "by": "scaffold", "note": "covered by the required set", "unix": 0 }),
                );
            }
        }
    }
    let mut body = json!({
        "schema": SCHEMA,
        "for": task,
        "tags": [],
        "full": true,
        "skills": skills,
        "corpus_sections": [],
        "banned_unless_justified": [],
        "truncated": false,
        "signoff": signoff,
        "generated": { "unix": 0 },
    });
    body["digest"] = json!(body_digest(&body));
    let path = brief_path(project);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(
        &path,
        serde_json::to_string_pretty(&body).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(path)
}

/// Grace between a brief and a bake that counts as "at the same time" (seconds).
pub const LATE_GRACE_S: u64 = 60;

/// SKILL-LATE: every compose bake older than the brief. The brief exists to shape the work; one
/// written after the frames were rendered records skills nothing read in time. The v5 launch film
/// was baked first and briefed afterwards to clear SKILL-BRIEF, and the check could not tell.
/// Re-baking after the brief clears it.
pub fn late(doc: &Doc, project: &Path, brief: &Value) -> Vec<Defect> {
    let mut out = Vec::new();
    let Some(written) = brief["generated"]["unix"].as_u64() else {
        return out;
    };
    let mut ids: Vec<&String> = doc.assets.keys().collect();
    ids.sort();
    for id in ids {
        let asset = &doc.assets[id];
        let Some(compose) = asset.compose.as_ref() else {
            continue;
        };
        let manifest = project.join(&compose.bake_dir).join("manifest.json");
        let Some(baked) = std::fs::metadata(&manifest)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
        else {
            continue;
        };
        if written > baked + LATE_GRACE_S {
            out.push(defect(
                "SKILL-LATE",
                "error",
                format!(
                    "the brief was written {} s after `{id}` was baked: the skills it records could not have shaped those frames",
                    written - baked
                ),
                format!("read the brief's skills, then re-bake: `kin compose bake --project <dir> {id} --force`"),
            ));
        }
    }
    out
}

/// SKILL-BRIEF, SKILL-GAP, SKILL-DRIFT and the sign-off note. Project-wide, not per comp.
pub fn check(doc: &Doc, project: &Path) -> Vec<Defect> {
    let mut out = Vec::new();
    let reqs = required(doc, project);
    let brief = match read_brief(project) {
        Ok(v) => Some(v),
        Err(message) => {
            out.push(defect(
                "SKILL-BRIEF",
                "error",
                message,
                "write one with `kin brief --for \"<task>\" --project <dir> --save`".to_string(),
            ));
            None
        }
    };
    let Some(brief) = brief else {
        for r in &reqs {
            out.push(defect(
                "SKILL-GAP",
                "error",
                format!("the film needs `{}` ({}) and there is no brief", r.skill, r.why),
                "kin brief --for \"<task>\" --project <dir> --save".to_string(),
            ));
        }
        return out;
    };

    if body_digest(&brief) != brief["digest"].as_str().unwrap_or("") {
        out.push(defect(
            "SKILL-BRIEF",
            "error",
            format!("{BRIEF_REL} was edited after it was written: its digest does not match"),
            "rewrite it with `kin brief --for \"<task>\" --project <dir> --save`".to_string(),
        ));
    }

    out.extend(late(doc, project, &brief));

    let recorded = recorded(&brief);
    let stale_list = stale(&brief, kinema_taste::skills());
    if !stale_list.is_empty() {
        out.push(brief_stale_defect(&stale_list));
    }
    for (id, _, _) in &recorded {
        if skill(id).is_none() {
            out.push(defect(
                "SKILL-DRIFT",
                "warn",
                format!("`{id}` is in the brief but not in this build"),
                "`kin skills list` shows what this build bundles".to_string(),
            ));
        }
    }

    let have: BTreeSet<&str> = recorded.iter().map(|(id, _, _)| id.as_str()).collect();
    for r in &reqs {
        if !have.contains(r.skill.as_str()) {
            out.push(defect(
                "SKILL-GAP",
                "error",
                format!(
                    "the film needs `{}` and the brief does not include it: {}",
                    r.skill, r.why
                ),
                format!("kin brief --for \"{}\" --project <dir> --save", brief["for"].as_str().unwrap_or(""))),
            );
        }
    }

    // The asserts nothing measures are a human's call, so they need a name against them or a
    // visible note that they are still open.
    let signoff = brief["signoff"].as_object().cloned().unwrap_or_default();
    for r in &reqs {
        let Some(s) = skill(&r.skill) else { continue };
        let open: Vec<&str> = s
            .asserts
            .iter()
            .filter(|a| !is_detector(&a.check))
            .map(|a| a.check.as_str())
            .filter(|c| !signoff.contains_key(*c))
            .collect();
        if !open.is_empty() {
            out.push(defect(
                "SKILL-SIGNOFF",
                "warn",
                format!(
                    "`{}` asserts {} that no detector reads and nobody has signed off",
                    r.skill,
                    open.join(", ")
                ),
                format!("kin brief --project <dir> --sign {} --note \"<who looked>\"", open[0]),
            ));
        }
    }
    out
}

/// The requirement list as JSON, for `kin skills for` and the check summary.
pub fn requirements_json(doc: &Doc, project: &Path) -> Value {
    json!(required(doc, project)
        .iter()
        .map(Requirement::to_json)
        .collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinema_doc::Doc;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kin-skills-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn type_only() -> Doc {
        let mut doc = Doc::starter();
        doc.comps
            .get_mut("main")
            .expect("main")
            .layers
            .retain(|l| l.kind == LayerKind::Text);
        doc
    }

    /// A starter doc with one compose asset whose bake manifest exists under `dir`.
    fn with_bake(dir: &Path) -> Doc {
        let mut doc = Doc::starter();
        let bake = dir.join(".kinema/cache/compose/film/abc");
        std::fs::create_dir_all(&bake).expect("bake dir");
        std::fs::write(bake.join("manifest.json"), "{}").expect("manifest");
        let asset: kinema_doc::Asset = serde_json::from_value(json!({
            "id": "film", "kind": "compose", "path": ".kinema/cache/compose/film/abc",
            "compose": {
                "entry": "film.tsx", "comp": "film", "fps": 60.0, "frames": 60,
                "width": 1920, "height": 1080, "bake_dir": ".kinema/cache/compose/film/abc"
            }
        }))
        .expect("asset");
        doc.assets.insert("film".into(), asset);
        doc
    }

    fn now() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    #[test]
    fn a_brief_written_after_the_bake_is_late() {
        let dir = tmp("late");
        let doc = with_bake(&dir);
        // Written an hour after the frames: it could not have shaped them.
        let brief = json!({ "generated": { "unix": now() + 3600 } });
        let out = late(&doc, &dir, &brief);
        let d = out.iter().find(|d| d.code == "SKILL-LATE").expect("late");
        assert_eq!(d.severity, "error");
    }

    #[test]
    fn a_brief_written_before_the_bake_is_on_time() {
        let dir = tmp("ontime");
        let doc = with_bake(&dir);
        let brief = json!({ "generated": { "unix": now().saturating_sub(3600) } });
        assert!(late(&doc, &dir, &brief).is_empty());
    }

    #[test]
    fn always_skills_are_required_even_for_a_still() {
        let dir = tmp("still");
        let mut doc = Doc::starter();
        doc.comps
            .get_mut("main")
            .expect("main")
            .layers
            .retain(|l| l.kind == LayerKind::Solid);
        let reqs = required(&doc, &dir);
        let ids: Vec<&str> = reqs.iter().map(|r| r.skill.as_str()).collect();
        assert!(ids.contains(&"craft-contract"));
        assert!(ids.contains(&"agent-tells"));
        assert!(!ids.contains(&"sound-design"));
        assert!(!ids.contains(&"3d-asset-craft"));
    }

    #[test]
    fn a_silent_type_only_film_is_not_asked_for_sound_or_3d() {
        let dir = tmp("type");
        let reqs = required(&type_only(), &dir);
        let ids: Vec<&str> = reqs.iter().map(|r| r.skill.as_str()).collect();
        assert!(ids.contains(&"typography"), "{ids:?}");
        assert!(!ids.contains(&"sound-design"), "{ids:?}");
        assert!(!ids.contains(&"beat-sync"), "{ids:?}");
        assert!(!ids.contains(&"3d-asset-craft"), "{ids:?}");
        assert!(!ids.contains(&"transitions"), "{ids:?}");
    }

    #[test]
    fn every_requirement_names_the_content_that_caused_it() {
        let dir = tmp("why");
        let reqs = required(&Doc::starter(), &dir);
        for r in &reqs {
            assert!(!r.why.is_empty(), "{} has no reason", r.skill);
            assert!(skill(&r.skill).is_some(), "{} is not bundled", r.skill);
        }
    }

    #[test]
    fn a_missing_brief_is_an_error_and_every_requirement_is_a_gap() {
        let dir = tmp("missing");
        let doc = Doc::starter();
        let out = check(&doc, &dir);
        assert!(out.iter().any(|d| d.code == "SKILL-BRIEF" && d.severity == "error"));
        let gaps = out.iter().filter(|d| d.code == "SKILL-GAP").count();
        assert_eq!(gaps, required(&doc, &dir).len());
    }

    #[test]
    fn a_tampered_brief_is_caught_by_its_digest() {
        let dir = tmp("tamper");
        let doc = Doc::starter();
        let reqs = required(&doc, &dir);
        let mut brief = json!({
            "schema": SCHEMA,
            "for": "a test film",
            "skills": reqs.iter().map(|r| {
                let s = skill(&r.skill).expect("bundled");
                json!({ "id": s.id, "version": s.version, "digest": digest_of(s) })
            }).collect::<Vec<_>>(),
            "signoff": {},
        });
        brief["digest"] = json!(body_digest(&brief));
        assert!(check(&doc, &dir).iter().any(|d| d.code == "SKILL-BRIEF"));
        std::fs::create_dir_all(dir.join(".kinema")).expect("kinema dir");
        std::fs::write(brief_path(&dir), serde_json::to_string(&brief).expect("json"))
            .expect("write");
        // With every required skill recorded, the brief itself is clean.
        let out = check(&doc, &dir);
        assert!(!out.iter().any(|d| d.code == "SKILL-BRIEF"));
        assert!(!out.iter().any(|d| d.code == "SKILL-GAP"));
        // A hand edit to the body breaks the digest.
        brief["for"] = json!("edited by hand");
        std::fs::write(brief_path(&dir), serde_json::to_string(&brief).expect("json"))
            .expect("write");
        let out = check(&doc, &dir);
        assert!(
            out.iter().any(|d| d.code == "SKILL-BRIEF"),
            "a hand edit must not pass"
        );
    }

    #[test]
    fn dropping_a_required_skill_is_a_gap_that_names_it() {
        let dir = tmp("gap");
        let doc = type_only();
        let mut reqs = required(&doc, &dir);
        let removed = reqs.remove(0);
        let mut brief = json!({
            "schema": SCHEMA,
            "for": "a test film",
            "skills": reqs.iter().map(|r| {
                let s = skill(&r.skill).expect("bundled");
                json!({ "id": s.id, "version": s.version, "digest": digest_of(s) })
            }).collect::<Vec<_>>(),
            "signoff": {},
        });
        brief["digest"] = json!(body_digest(&brief));
        std::fs::create_dir_all(dir.join(".kinema")).expect("kinema dir");
        std::fs::write(brief_path(&dir), serde_json::to_string(&brief).expect("json"))
            .expect("write");
        let out = check(&doc, &dir);
        let gap = out
            .iter()
            .find(|d| d.code == "SKILL-GAP")
            .expect("the missing skill is a gap");
        assert!(gap.evidence["message"]
            .as_str()
            .unwrap_or("")
            .contains(&removed.skill));
    }

    #[test]
    fn a_skill_edited_after_the_brief_drifts() {
        let dir = tmp("drift");
        let doc = Doc::starter();
        let mut brief = json!({
            "schema": SCHEMA,
            "for": "a test film",
            "skills": [ { "id": "craft-contract", "version": "1.0.0", "digest": "not-the-real-bytes" } ],
            "signoff": {},
        });
        brief["digest"] = json!(body_digest(&brief));
        std::fs::create_dir_all(dir.join(".kinema")).expect("kinema dir");
        std::fs::write(brief_path(&dir), serde_json::to_string(&brief).expect("json"))
            .expect("write");
        let out = check(&doc, &dir);
        let stale = out
            .iter()
            .find(|d| d.code == "brief-stale")
            .expect("a changed skill is a typed brief-stale error");
        assert_eq!(stale.severity, "error");
        assert!(stale.hint.contains("re-run kin brief and read the changed skills"));
        assert_eq!(stale.evidence["stale"][0]["id"], "craft-contract");
    }

    #[test]
    fn a_fired_detector_points_at_the_skill_that_claims_it() {
        // Claimed by a pack, and by the gate map for the codes that arrived later.
        let ids = skills_for_code("CAMERA-LINEAR");
        assert!(ids.iter().any(|s| s == "motion-curves"), "{ids:?}");
        assert!(skills_for_code("TRANS-ONESIDED")
            .iter()
            .any(|s| s == "transitions"));
        assert!(skills_for_code("NOT-A-CODE").is_empty());
    }

    #[test]
    fn manual_asserts_show_as_open_until_signed_off() {
        let dir = tmp("signoff");
        let doc = Doc::starter();
        let reqs = required(&doc, &dir);
        let open = reqs
            .iter()
            .any(|r| skill(&r.skill).expect("bundled").asserts.iter().any(|a| !is_detector(&a.check)));
        let mut brief = json!({
            "schema": SCHEMA,
            "for": "a test film",
            "skills": reqs.iter().map(|r| {
                let s = skill(&r.skill).expect("bundled");
                json!({ "id": s.id, "version": s.version, "digest": digest_of(s) })
            }).collect::<Vec<_>>(),
            "signoff": {},
        });
        brief["digest"] = json!(body_digest(&brief));
        std::fs::create_dir_all(dir.join(".kinema")).expect("kinema dir");
        std::fs::write(brief_path(&dir), serde_json::to_string(&brief).expect("json"))
            .expect("write");
        let warnings = check(&doc, &dir)
            .into_iter()
            .filter(|d| d.code == "SKILL-SIGNOFF")
            .count();
        if open {
            assert!(warnings > 0, "manual asserts need a sign-off slot");
        }
    }
}
