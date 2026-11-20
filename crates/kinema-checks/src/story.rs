//! Story detectors: is each beat a claim with proof, and does the story hang together?
//!
//! These read the document's `story` block, not the frames. They run once, against the main
//! comp, because a story belongs to the film rather than to any one comp. Each finding names
//! the beat it is about in its evidence.

use crate::Defect;
use kinema_doc::story::{Beat, ProofKind, Role, Story};
use kinema_doc::Doc;
use serde_json::json;

/// Words that name no thing the viewer can see. A claim built from them proves nothing.
const VAGUE_WORDS: [&str; 6] = [
    "amazing",
    "powerful",
    "seamless",
    "next-generation",
    "revolutionary",
    "supercharge",
];

/// The comp the story is checked against: `main` when there is one, else the first comp.
pub fn main_comp(doc: &Doc) -> Option<&str> {
    if doc.comps.contains_key("main") {
        return Some("main");
    }
    doc.comps.keys().next().map(String::as_str)
}

/// Run the story detectors when `comp` is the main comp. Other comps are left alone, so a
/// story is reported once however many comps are checked.
pub(crate) fn story(doc: &Doc, comp: &str, out: &mut Vec<Defect>) {
    let Some(story) = doc.story.as_ref() else {
        return;
    };
    if main_comp(doc) != Some(comp) {
        return;
    }
    proof(story, comp, out);
    claims(story, comp, out);
    arc(story, comp, out);
    real(story, comp, out);
    timing(doc, story, comp, out);
}

/// The public entry for `kin story check`: the five detectors against the main comp.
pub fn check(doc: &Doc) -> Vec<Defect> {
    let mut out = Vec::new();
    if let Some(comp) = main_comp(doc) {
        story(doc, comp, &mut out);
    }
    out
}

fn beat_evidence(b: &Beat) -> serde_json::Value {
    json!({
        "beat": b.id,
        "role": b.role,
        "claim": b.claim,
        "proof_kind": b.proof.kind,
        "proof_what": b.proof.what,
    })
}

/// STORY-PROOF: a beat that proves nothing is decoration.
fn proof(story: &Story, comp: &str, out: &mut Vec<Defect>) {
    for b in &story.beats {
        let mut reasons = Vec::new();
        if b.proof.kind == ProofKind::None {
            reasons.push("proof kind is none");
        }
        if b.proof.what.trim().is_empty() {
            reasons.push("proof names nothing the viewer sees");
        }
        if b.claim.trim().is_empty() {
            reasons.push("the beat has no claim");
        }
        if reasons.is_empty() {
            continue;
        }
        let mut evidence = beat_evidence(b);
        evidence["reasons"] = json!(reasons);
        out.push(Defect {
            code: "STORY-PROOF",
            severity: "error",
            comp: comp.to_string(),
            layer: None,
            frame: None,
            evidence,
            hint: format!(
                "beat `{}` is decoration: name what the viewer sees that proves the claim, or cut the beat",
                b.id
            ),
            fix_op: None,
        });
    }
}

/// STORY-CLAIM: a claim is one sentence, short, and says something specific.
fn claims(story: &Story, comp: &str, out: &mut Vec<Defect>) {
    for b in &story.beats {
        let claim = b.claim.trim();
        if claim.is_empty() {
            continue;
        }
        let mut reasons = Vec::new();
        if claim.chars().count() > 120 {
            reasons.push("claim is over 120 characters".to_string());
        }
        if sentence_count(claim) > 1 {
            reasons.push("claim is more than one sentence".to_string());
        }
        for word in vague_words(claim) {
            reasons.push(format!("vague word `{word}`"));
        }
        if reasons.is_empty() {
            continue;
        }
        let mut evidence = beat_evidence(b);
        evidence["reasons"] = json!(reasons);
        out.push(Defect {
            code: "STORY-CLAIM",
            severity: "warn",
            comp: comp.to_string(),
            layer: None,
            frame: None,
            evidence,
            hint: format!(
                "beat `{}`: say one specific thing in one sentence under 120 characters, and drop the adjectives that prove nothing",
                b.id
            ),
            fix_op: None,
        });
    }
}

/// Count sentences: runs of text ended by `.`, `!` or `?`.
fn sentence_count(text: &str) -> usize {
    text.split(['.', '!', '?'])
        .filter(|s| !s.trim().is_empty())
        .count()
}

/// Vague words used in the claim, matched on whole words (a word may carry a suffix).
fn vague_words(text: &str) -> Vec<&'static str> {
    let lower = text.to_lowercase();
    let mut found = Vec::new();
    for token in lower.split(|c: char| !(c.is_alphanumeric() || c == '-')) {
        for word in VAGUE_WORDS {
            if token.starts_with(word) && !found.contains(&word) {
                found.push(word);
            }
        }
    }
    found
}

/// STORY-ARC: a hook opens, an action or proof carries the middle, a call to action closes.
fn arc(story: &Story, comp: &str, out: &mut Vec<Defect>) {
    if story.beats.is_empty() {
        return;
    }
    let roles: Vec<Role> = story.beats.iter().map(|b| b.role).collect();
    let mut problems = Vec::new();
    if roles[0] != Role::Hook {
        problems.push("the first beat is not a hook");
    }
    if !roles
        .iter()
        .any(|r| matches!(r, Role::Action | Role::Proof))
    {
        problems.push("no action or proof beat carries the middle");
    }
    if roles.last() != Some(&Role::Cta) {
        problems.push("the last beat is not a call to action");
    }
    if let Some(cta) = roles.iter().position(|r| *r == Role::Cta) {
        if roles[cta + 1..].iter().any(|r| *r != Role::Cta) {
            problems.push("a beat comes after the call to action");
        }
    }
    if roles.iter().skip(1).any(|r| *r == Role::Hook) {
        problems.push("a hook comes after the opening beat");
    }
    if problems.is_empty() {
        return;
    }
    out.push(Defect {
        code: "STORY-ARC",
        severity: "warn",
        comp: comp.to_string(),
        layer: None,
        frame: None,
        evidence: json!({ "roles": roles, "problems": problems }),
        hint: "order the beats hook, then problem and action, then proof, then one call to action"
            .to_string(),
        fix_op: None,
    });
}

/// STORY-REAL: the film has to show the product, not abstract shapes, for enough of its time.
fn real(story: &Story, comp: &str, out: &mut Vec<Defect>) {
    let total: f64 = story.beats.iter().map(|b| b.duration.max(0.0)).sum();
    if total <= 0.0 {
        return;
    }
    let real_secs: f64 = story
        .beats
        .iter()
        .filter(|b| b.proof.kind.is_real())
        .map(|b| b.duration.max(0.0))
        .sum();
    let share = real_secs / total;
    if share >= 0.4 {
        return;
    }
    out.push(Defect {
        code: "STORY-REAL",
        severity: "warn",
        comp: comp.to_string(),
        layer: None,
        frame: None,
        evidence: json!({
            "real_share": (share * 1000.0).round() / 1000.0,
            "real_seconds": real_secs,
            "total_seconds": total,
            "threshold": 0.4,
        }),
        hint: format!(
            "only {:.0}% of beat time shows real output (artifact, cause-effect or number); show the product running instead of abstract shapes",
            share * 100.0
        ),
        fix_op: None,
    });
}

/// STORY-TIME: beats agree with the comps they show, and follow each other without gaps.
fn timing(doc: &Doc, story: &Story, comp: &str, out: &mut Vec<Defect>) {
    for b in &story.beats {
        let Some(name) = b.comp.as_deref() else {
            continue;
        };
        match doc.comp(name) {
            Err(_) => out.push(timing_defect(
                comp,
                json!({ "beat": b.id, "comp": name, "problem": "the comp does not exist" }),
                format!("beat `{}` names comp `{name}`, which is not in the document", b.id),
            )),
            Ok(c) if (b.duration - c.duration).abs() > 0.2 => out.push(timing_defect(
                comp,
                json!({
                    "beat": b.id,
                    "comp": name,
                    "beat_seconds": b.duration,
                    "comp_seconds": c.duration,
                    "problem": "beat length differs from its comp by more than 0.2 s",
                }),
                format!(
                    "beat `{}` lasts {:.2} s but comp `{name}` lasts {:.2} s: set the beat's duration to the comp's",
                    b.id, b.duration, c.duration
                ),
            )),
            Ok(_) => {}
        }
    }
    for pair in story.beats.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let gap = b.start - (a.start + a.duration);
        if gap > 0.1 {
            out.push(timing_defect(
                comp,
                json!({ "beat": b.id, "after": a.id, "gap_seconds": gap, "problem": "gap before this beat" }),
                format!("a {gap:.2} s gap sits between `{}` and `{}`", a.id, b.id),
            ));
        } else if gap < -0.001 {
            out.push(timing_defect(
                comp,
                json!({ "beat": b.id, "after": a.id, "overlap_seconds": -gap, "problem": "overlaps the previous beat" }),
                format!("`{}` overlaps `{}` by {:.2} s", b.id, a.id, -gap),
            ));
        }
    }
}

fn timing_defect(comp: &str, evidence: serde_json::Value, hint: String) -> Defect {
    Defect {
        code: "STORY-TIME",
        severity: "warn",
        comp: comp.to_string(),
        layer: None,
        frame: None,
        evidence,
        hint,
        fix_op: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinema_doc::story::Proof;

    fn beat(
        id: &str,
        role: Role,
        claim: &str,
        kind: ProofKind,
        what: &str,
        start: f64,
        duration: f64,
    ) -> Beat {
        Beat {
            id: id.into(),
            role,
            claim: claim.into(),
            proof: Proof {
                kind,
                what: what.into(),
                reference: None,
            },
            start,
            duration,
            comp: None,
            metaphor: None,
            note: None,
        }
    }

    /// A well-formed story: hook, action, proof, cta, all real, back to back, 10 s total.
    fn good() -> Vec<Beat> {
        vec![
            beat(
                "hook",
                Role::Hook,
                "A committed line makes an object appear.",
                ProofKind::CauseEffect,
                "the line commits and the object appears",
                0.0,
                3.0,
            ),
            beat(
                "act",
                Role::Action,
                "The engine renders the scene from the file.",
                ProofKind::Artifact,
                "the rendered frame from kin render",
                3.0,
                3.0,
            ),
            beat(
                "proof",
                Role::Proof,
                "The render takes 2 seconds.",
                ProofKind::Number,
                "timer readout 2.0 s, source: run log",
                6.0,
                2.0,
            ),
            beat(
                "cta",
                Role::Cta,
                "Try the CLI today.",
                ProofKind::Artifact,
                "the install command on screen",
                8.0,
                2.0,
            ),
        ]
    }

    fn doc_with(beats: Vec<Beat>) -> Doc {
        let mut doc = Doc::starter();
        doc.story = Some(Story { beats });
        doc
    }

    fn codes(out: &[Defect], code: &str) -> usize {
        out.iter().filter(|d| d.code == code).count()
    }

    #[test]
    fn a_beat_with_no_proof_is_an_error() {
        let mut beats = good();
        beats[1].proof = Proof::default();
        let out = check(&doc_with(beats));
        assert_eq!(codes(&out, "STORY-PROOF"), 1);
        assert_eq!(
            out.iter()
                .find(|d| d.code == "STORY-PROOF")
                .unwrap()
                .severity,
            "error"
        );
    }

    #[test]
    fn a_beat_with_empty_proof_text_or_claim_is_an_error() {
        let mut beats = good();
        beats[0].proof.what = "  ".into();
        beats[2].claim = String::new();
        let out = check(&doc_with(beats));
        assert_eq!(codes(&out, "STORY-PROOF"), 2);
    }

    #[test]
    fn a_proven_story_has_no_proof_error() {
        assert_eq!(codes(&check(&doc_with(good())), "STORY-PROOF"), 0);
    }

    #[test]
    fn a_long_multi_sentence_or_vague_claim_is_a_warning() {
        let mut beats = good();
        beats[0].claim = "This is amazing. It is seamless and powerful.".into();
        let out = check(&doc_with(beats));
        assert_eq!(codes(&out, "STORY-CLAIM"), 1);
        let d = out.iter().find(|d| d.code == "STORY-CLAIM").unwrap();
        assert_eq!(d.severity, "warn");
        assert!(d.evidence["reasons"]
            .to_string()
            .contains("more than one sentence"));
        assert!(d.evidence["reasons"].to_string().contains("amazing"));
    }

    #[test]
    fn an_over_long_claim_is_a_warning() {
        let mut beats = good();
        beats[0].claim = "a ".repeat(70);
        assert_eq!(codes(&check(&doc_with(beats)), "STORY-CLAIM"), 1);
    }

    #[test]
    fn a_plain_claim_is_not_flagged() {
        assert_eq!(codes(&check(&doc_with(good())), "STORY-CLAIM"), 0);
    }

    #[test]
    fn a_story_without_a_hook_first_or_a_cta_last_is_an_arc_warning() {
        let mut beats = good();
        beats.remove(3);
        let out = check(&doc_with(beats));
        assert_eq!(codes(&out, "STORY-ARC"), 1, "no cta at the end");
        let mut beats = good();
        beats[0].role = Role::Problem;
        assert_eq!(
            codes(&check(&doc_with(beats)), "STORY-ARC"),
            1,
            "first beat is not a hook"
        );
    }

    #[test]
    fn a_hook_after_a_cta_is_out_of_order() {
        let mut beats = good();
        beats.push(beat(
            "late",
            Role::Hook,
            "Another opening.",
            ProofKind::Artifact,
            "frame",
            10.0,
            1.0,
        ));
        let out = check(&doc_with(beats));
        assert_eq!(codes(&out, "STORY-ARC"), 1);
        assert!(
            out.iter().find(|d| d.code == "STORY-ARC").unwrap().evidence["problems"]
                .to_string()
                .contains("after the call to action")
        );
    }

    #[test]
    fn a_well_ordered_arc_is_clean() {
        assert_eq!(codes(&check(&doc_with(good())), "STORY-ARC"), 0);
    }

    #[test]
    fn mostly_abstract_shapes_are_flagged_as_not_real() {
        let mut beats = good();
        // Only the 2 s proof beat is real: 2 of 10 s of beat time.
        beats[0].proof.kind = ProofKind::Comparison;
        beats[1].proof.kind = ProofKind::None;
        beats[1].proof.what = "a moving shape".into();
        beats[3].proof.kind = ProofKind::Comparison;
        let out = check(&doc_with(beats));
        assert_eq!(codes(&out, "STORY-REAL"), 1);
    }

    #[test]
    fn a_story_that_shows_the_product_is_not_flagged_as_not_real() {
        assert_eq!(codes(&check(&doc_with(good())), "STORY-REAL"), 0);
    }

    #[test]
    fn a_beat_that_disagrees_with_its_comp_is_a_timing_warning() {
        let mut beats = good();
        beats[1].comp = Some("main".into());
        beats[1].duration = 3.0;
        let mut doc = doc_with(beats.clone());
        doc.comps.get_mut("main").unwrap().duration = 3.1;
        assert_eq!(codes(&check(&doc), "STORY-TIME"), 0, "within 0.2 s");
        doc.comps.get_mut("main").unwrap().duration = 4.0;
        assert_eq!(codes(&check(&doc), "STORY-TIME"), 1, "a full second off");
    }

    #[test]
    fn a_beat_naming_a_missing_comp_is_a_timing_warning() {
        let mut beats = good();
        beats[0].comp = Some("nowhere".into());
        assert_eq!(codes(&check(&doc_with(beats)), "STORY-TIME"), 1);
    }

    #[test]
    fn overlaps_and_gaps_between_beats_are_timing_warnings() {
        let mut beats = good();
        beats[1].start = 2.5;
        beats[1].duration = 3.5;
        assert_eq!(codes(&check(&doc_with(beats)), "STORY-TIME"), 1, "overlap");
        let mut beats = good();
        beats[1].start = 3.5;
        beats[1].duration = 2.5;
        assert_eq!(
            codes(&check(&doc_with(beats)), "STORY-TIME"),
            1,
            "gap before the next beat"
        );
        assert_eq!(
            codes(&check(&doc_with(good())), "STORY-TIME"),
            0,
            "back to back is clean"
        );
    }

    #[test]
    fn a_document_without_a_story_has_no_story_findings() {
        assert!(check(&Doc::starter()).is_empty());
    }

    #[test]
    fn the_story_is_checked_once_against_the_main_comp() {
        let doc = doc_with(good());
        let mut out = Vec::new();
        story(&doc, "other", &mut out);
        assert!(out.is_empty());
    }
}
