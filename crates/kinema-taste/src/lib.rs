//! Taste: the craft layer as data, so an agent can read it instead of guessing.
//!
//! A skill is not prose alone. It carries a trigger (when to read it), a procedure, the
//! exact tables the decision needs, the anti-patterns that give the work away, a worked
//! example, the detectors that gate it, and the sources it was drawn from. The bundled
//! packs are embedded, so `kin skills show <id>` works offline and cannot drift from what
//! was reviewed.
//!
//! The corpus is the numeric half: durations, easing curves in Kinema's own `bezier(...)`
//! syntax, stagger budgets, contrast floors, type ladders, camera focal lengths and mix
//! levels. A skill says what to do; the corpus says how much.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::OnceLock;

/// Licences a skill pack may declare. Anything else is refused rather than assumed.
pub const LICENCES: &[&str] = &["MIT", "Apache-2.0", "CC0-1.0", "CC-BY-4.0", "OFL-1.1"];

/// Every detector this build can run. A skill may only claim one of these, because an
/// assert is a promise the engine can keep.
pub const DETECTORS: &[&str] = &[
    "STAGGER",
    "EASE-FLAT",
    "HOLD-NONE",
    "SHUTTER",
    "TYPE-FAKE",
    "PALETTE",
    "CHROMA",
    "BANDING",
    "READ",
    "TYPE-SCALE",
    "TYPE-MIXED-RUN",
    "TYPE-ITALIC-EMPHASIS",
    "SAFE-AREA",
    "ASSET-TIER",
    "DAMAGE-CONTINUITY",
    "VFX-LAYERS",
    "VFX-NOLIGHT",
    "SIM-STRAIN",
    "SIM-POP",
    "SIM-SCALE",
    "GLITCH-OVERUSE",
    "FOOT-SLIDE",
    "ROOT-DOUBLE",
    "JOINT-LIMIT",
    "LOOK-DRIFT",
    "MATTE-COVER",
    "EMPTY-COMP",
    "MODIFIER",
    "MOTION-KINK",
    "MOTION-ABRUPT",
    "TRANS-ONESIDED",
    "TRANS-VELMATCH",
    "TRANS-DEAD",
    "TRANS-STROBE",
    "STORY-PROOF",
    "STORY-CLAIM",
    "STORY-ARC",
    "STORY-REAL",
    "STORY-TIME",
    "CAMERA-JERK",
    "TYPE-INK-HIDDEN",
    "HARD-CUT",
    "AUDIO-JOIN",
    "SFX-MASKED",
    "COLOR-SCRIPT",
    "SCREEN-DIRECTION",
    "FLIGHT-TOY",
    "RIG-STRETCH",
    "FOOT-CLIP",
    "CLOTH-INTERSECT",
    "MOTION-RANGE",
    "GLYPH-SHAPE",
    "STYLE-COPY",
    "STYLE-COVERAGE",
    "SFX-LOUD",
    "SFX-HARSH",
    "SFX-CHOP",
    "SFX-PILEUP",
];

/// Prefixes for asserts that are a named check rather than a detector: a rubric line or a
/// manual review. They are honest placeholders, not measurements.
pub const CHECK_PREFIXES: &[&str] = &["rubric:", "manual:"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skill {
    pub id: String,
    pub title: String,
    #[serde(default = "default_version")]
    pub version: String,
    /// SPDX id from [`LICENCES`].
    pub licence: String,
    /// The plan phase this belongs to.
    pub phase: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// One sentence an agent can match against a brief.
    pub summary: String,
    /// When to read this skill, and when not to.
    pub trigger: String,
    #[serde(default)]
    pub procedure: Vec<String>,
    #[serde(default)]
    pub tables: Vec<Table>,
    #[serde(default)]
    pub anti_patterns: Vec<AntiPattern>,
    #[serde(default)]
    pub example: Option<Example>,
    #[serde(default)]
    pub asserts: Vec<Assertion>,
    #[serde(default)]
    pub sources: Vec<Source>,
    #[serde(default)]
    pub notes: Vec<String>,
}

fn default_version() -> String {
    "1.0.0".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    pub title: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AntiPattern {
    /// The thing you can see in the work.
    pub tell: String,
    /// Why it reads as amateur or as generated.
    pub why: String,
    /// What to do instead.
    pub instead: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Example {
    pub brief: String,
    #[serde(default)]
    pub ops: Vec<Value>,
    /// What the result should be, in one or two sentences.
    pub expected: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assertion {
    /// A detector code, or `rubric:<name>` / `manual:<name>` when nothing measures it yet.
    pub check: String,
    pub why: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub title: String,
    pub url: String,
}

const BUNDLED: [&str; 20] = [
    include_str!("../assets/skills/craft.json"),
    include_str!("../assets/skills/motion-curves.json"),
    include_str!("../assets/skills/design.json"),
    include_str!("../assets/skills/motion.json"),
    include_str!("../assets/skills/motion-direction.json"),
    include_str!("../assets/skills/transitions.json"),
    include_str!("../assets/skills/stage.json"),
    include_str!("../assets/skills/assets.json"),
    include_str!("../assets/skills/depth.json"),
    include_str!("../assets/skills/story-first.json"),
    include_str!("../assets/skills/finishing.json"),
    include_str!("../assets/skills/compositing.json"),
    include_str!("../assets/skills/worlds.json"),
    include_str!("../assets/skills/motiondesign.json"),
    include_str!("../assets/skills/film.json"),
    include_str!("../assets/skills/lighting.json"),
    include_str!("../assets/skills/keyframes.json"),
    include_str!("../assets/skills/video-teardown-1.json"),
    include_str!("../assets/skills/video-teardown-2.json"),
    include_str!("../assets/skills/video-teardown-3.json"),
];

fn bundled() -> &'static Vec<Skill> {
    static PACK: OnceLock<Vec<Skill>> = OnceLock::new();
    PACK.get_or_init(|| {
        let mut out = Vec::new();
        for src in BUNDLED {
            let pack: Vec<Skill> =
                serde_json::from_str(src).expect("a bundled skill pack is valid JSON");
            out.extend(pack);
        }
        out
    })
}

/// Every bundled skill, in pack order.
pub fn skills() -> &'static [Skill] {
    bundled()
}

pub fn skill(id: &str) -> Option<&'static Skill> {
    bundled().iter().find(|s| s.id == id)
}

pub fn by_tag(tag: &str) -> Vec<&'static Skill> {
    bundled()
        .iter()
        .filter(|s| s.tags.iter().any(|t| t == tag))
        .collect()
}

/// The numeric half of taste.
pub fn corpus() -> &'static Value {
    static CORPUS: OnceLock<Value> = OnceLock::new();
    CORPUS.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/corpus.json"))
            .expect("the bundled corpus is valid JSON")
    })
}

pub fn corpus_section(name: &str) -> Option<&'static Value> {
    corpus().get(name)
}

/// How a brief's words choose skills. Data, not code: `assets/selection.json` maps word
/// families to skill ids and corpus sections, and names the always-set and the film rule.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub schema: String,
    pub always: Vec<String>,
    pub film_always: Vec<String>,
    pub film_words: Vec<String>,
    pub film_min_seconds: u32,
    pub duration_units: Vec<String>,
    pub groups: Vec<SelectionGroup>,
}

/// One word family. Every word in `words` (matched after plural folding) points at `skills`
/// and, when set, at the corpus `section`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectionGroup {
    pub words: Vec<String>,
    pub skills: Vec<String>,
    #[serde(default)]
    pub section: Option<String>,
}

/// The bundled word-to-skill table.
pub fn selection() -> &'static Selection {
    static TABLE: OnceLock<Selection> = OnceLock::new();
    TABLE.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/selection.json"))
            .expect("the bundled selection table is valid JSON")
    })
}

/// Parse a skill pack: one skill object or an array of them.
pub fn parse_pack(bytes: &[u8]) -> Result<Vec<Skill>, String> {
    let value: Value = serde_json::from_slice(bytes).map_err(|e| format!("not JSON: {e}"))?;
    let skills: Vec<Skill> = match value {
        Value::Array(_) => serde_json::from_value(value),
        Value::Object(_) => serde_json::from_value::<Skill>(value).map(|s| vec![s]),
        _ => return Err("a pack is a skill object or an array of them".into()),
    }
    .map_err(|e| format!("not a skill: {e}"))?;
    Ok(skills)
}

/// Everything wrong with a pack, as sentences that name the skill and the field.
///
/// This is the gate `kin skills vet` and `kin skills add` use. It checks the things a
/// reader would otherwise have to take on trust: ids are usable and unique, the licence is
/// one we can honour, the tables are rectangular, every assert is a real detector, and
/// every source is a URL.
pub fn vet(pack: &[Skill]) -> Vec<String> {
    let mut problems = Vec::new();
    if pack.is_empty() {
        problems.push("the pack has no skills".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    for s in pack {
        let id = if s.id.is_empty() {
            "<missing id>".to_string()
        } else {
            s.id.clone()
        };
        let at = |field: &str| format!("skill `{id}`: {field}");
        if !kebab(&s.id) {
            problems.push(at(
                "id must be lowercase letters, digits and single hyphens",
            ));
        }
        if !seen.insert(s.id.clone()) {
            problems.push(at("id is used twice in this pack"));
        }
        if !semver(&s.version) {
            problems.push(at("version must be MAJOR.MINOR.PATCH"));
        }
        if !LICENCES.contains(&s.licence.as_str()) {
            problems.push(at(&format!(
                "licence `{}` is not one this build can honour (use one of {})",
                s.licence,
                LICENCES.join(", ")
            )));
        }
        if s.title.trim().is_empty() {
            problems.push(at("title is empty"));
        }
        if s.summary.trim().is_empty() {
            problems.push(at("summary is empty"));
        }
        if s.trigger.trim().is_empty() {
            problems.push(at("trigger is empty; say when to read it"));
        }
        if s.tags.is_empty() {
            problems.push(at("tags are empty"));
        }
        if s.procedure.len() < 2 {
            problems.push(at("procedure needs at least two steps"));
        }
        if s.anti_patterns.len() < 2 {
            problems.push(at("name at least two anti-patterns"));
        }
        for (i, t) in s.tables.iter().enumerate() {
            if t.columns.is_empty() {
                problems.push(at(&format!("table {i} has no columns")));
            }
            for (r, row) in t.rows.iter().enumerate() {
                if row.len() != t.columns.len() {
                    problems.push(at(&format!(
                        "table {i} row {r} has {} cells but there are {} columns",
                        row.len(),
                        t.columns.len()
                    )));
                }
            }
        }
        for a in &s.asserts {
            if !assert_known(&a.check) {
                problems.push(at(&format!(
                    "assert `{}` is neither a detector nor rubric:/manual:",
                    a.check
                )));
            }
        }
        if let Some(ex) = &s.example {
            for (i, op) in ex.ops.iter().enumerate() {
                if op.get("op").and_then(Value::as_str).is_none() {
                    problems.push(at(&format!("example op {i} has no `op`")));
                }
                if op.get("reason").and_then(Value::as_str).is_none() {
                    problems.push(at(&format!("example op {i} has no `reason`")));
                }
            }
        }
        if s.sources.is_empty() {
            problems.push(at("cite at least one source"));
        }
        for src in &s.sources {
            if !src.url.starts_with("https://") {
                problems.push(at(&format!("source `{}` is not an https URL", src.url)));
            }
        }
    }
    problems
}

/// Codes from standalone verbs (`kin qc`, `kin look-*`, `kin vfx check`, `kin asset check`, the
/// audio mixer): not part of `kin check`, but real measurements a skill may require.
pub const VERB_CODES: &[&str] = &[
    "FLASH-SAFETY",
    "QC-BLACK",
    "QC-FROZEN",
    "QC-GAP",
    "QC-LOUDNESS",
    "QC-TRUEPEAK",
    "QC-MONO",
    "QC-DURATION",
    "CVD-CONTRAST",
    "TIER-MATCH",
    "SFX-NO-CONTRAST",
    "ASSET-BUDGET",
    "VFX-EXPANSION",
    "DETAIL-DENSITY",
    "MESH-NONMANIFOLD",
    "MESH-FLIPPED",
    "MESH-INSIDE-OUT",
    "MESH-MIRROR-SEAM",
    "WEIGHT-DEAD",
];

fn assert_known(check: &str) -> bool {
    DETECTORS.contains(&check)
        || VERB_CODES.contains(&check)
        || CHECK_PREFIXES
            .iter()
            .any(|p| check.starts_with(p) && check.len() > p.len())
}

fn kebab(s: &str) -> bool {
    !s.is_empty()
        && s.split('-').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
        && !s.starts_with('-')
        && !s.ends_with('-')
}

fn semver(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// A skill as the Markdown an agent reads. Every section is present when it has content,
/// so a short skill does not pretend to have a table it does not have.
pub fn markdown(s: &Skill) -> String {
    let mut out = String::new();
    out.push_str(&format!("# {}\n\n", s.title));
    out.push_str(&format!(
        "`{}` · v{} · {} · {}\n\n",
        s.id, s.version, s.licence, s.phase
    ));
    out.push_str(&format!("{}\n\n", s.summary));
    if !s.tags.is_empty() {
        out.push_str(&format!("**Tags:** {}\n\n", s.tags.join(", ")));
    }
    out.push_str("## Trigger\n\n");
    out.push_str(&format!("{}\n\n", s.trigger));
    if !s.procedure.is_empty() {
        out.push_str("## Procedure\n\n");
        for (i, step) in s.procedure.iter().enumerate() {
            out.push_str(&format!("{}. {}\n", i + 1, step));
        }
        out.push('\n');
    }
    for t in &s.tables {
        out.push_str(&format!("## {}\n\n", t.title));
        out.push_str(&format!(
            "| {} |\n| {} |\n",
            t.columns.join(" | "),
            t.columns
                .iter()
                .map(|_| "---")
                .collect::<Vec<_>>()
                .join(" | ")
        ));
        for row in &t.rows {
            let cells: Vec<String> = row.iter().map(|c| c.replace('|', "\\|")).collect();
            out.push_str(&format!("| {} |\n", cells.join(" | ")));
        }
        out.push('\n');
    }
    if !s.anti_patterns.is_empty() {
        out.push_str("## Anti-patterns\n\n");
        for a in &s.anti_patterns {
            out.push_str(&format!(
                "- **{}** — {}. Instead: {}\n",
                a.tell, a.why, a.instead
            ));
        }
        out.push('\n');
    }
    if let Some(ex) = &s.example {
        out.push_str("## Example\n\n");
        out.push_str(&format!("**Brief:** {}\n\n", ex.brief));
        if !ex.ops.is_empty() {
            out.push_str("```json\n");
            out.push_str(&serde_json::to_string_pretty(&ex.ops).unwrap_or_default());
            out.push_str("\n```\n\n");
        }
        out.push_str(&format!("**Expected:** {}\n\n", ex.expected));
    }
    if !s.asserts.is_empty() {
        out.push_str("## Asserts\n\n");
        for a in &s.asserts {
            out.push_str(&format!("- `{}` — {}\n", a.check, a.why));
        }
        out.push('\n');
    }
    if !s.notes.is_empty() {
        out.push_str("## Honest limits\n\n");
        for n in &s.notes {
            out.push_str(&format!("- {n}\n"));
        }
        out.push('\n');
    }
    if !s.sources.is_empty() {
        out.push_str("## Sources\n\n");
        for src in &s.sources {
            out.push_str(&format!("- [{}]({})\n", src.title, src.url));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_skill_passes_vet() {
        let problems = vet(skills());
        assert!(problems.is_empty(), "{problems:#?}");
    }

    /// The story pack is bundled, passes vetting, and claims only the five story detectors.
    #[test]
    fn the_story_pack_is_bundled_and_claims_the_story_detectors() {
        let story = skill("story-first").expect("story-first is bundled");
        assert_eq!(story.licence, "MIT");
        let checks: Vec<&str> = story.asserts.iter().map(|a| a.check.as_str()).collect();
        assert_eq!(
            checks,
            [
                "STORY-PROOF",
                "STORY-CLAIM",
                "STORY-ARC",
                "STORY-REAL",
                "STORY-TIME"
            ]
        );
        assert!(checks.iter().all(|c| DETECTORS.contains(c)));
        assert!(story.sources.iter().any(|s| s.url.contains("moonb.io")));
        assert!(story.sources.iter().any(|s| s.url.contains("milanote.com")));
    }

    /// The curve skill is bundled, claims only real detectors, and carries numbers rather than a
    /// pack: no XML, no base64 blob, no preset data.
    #[test]
    fn the_motion_curves_skill_is_numbers_not_a_pack() {
        let skill = skill("motion-curves").expect("motion-curves is bundled");
        assert!(skill.tables.len() >= 3, "the tables are the point of the skill");
        let checks: Vec<&str> = skill.asserts.iter().map(|a| a.check.as_str()).collect();
        assert!(checks.contains(&"EASE-FLAT"), "it must claim the ease detector");
        assert!(checks.iter().all(|c| DETECTORS.contains(c)));
        let text = serde_json::to_string(skill).unwrap();
        assert!(!text.contains("<PremiereData"), "no pack XML is embedded");
        assert!(!text.contains("<Keyframes>"), "no pack keyframes are embedded");
        assert!(
            !text.contains(";\"") || !text.contains("254016000000"),
            "no raw keyframe ticks are embedded"
        );
        assert!(
            skill
                .notes
                .iter()
                .any(|n| n.to_lowercase().contains("no pack file")),
            "the provenance note says the packs are not redistributed"
        );
    }

    #[test]
    fn the_bundled_pack_covers_the_craft() {
        assert!(
            skills().len() >= 15,
            "the taste layer should cover motion, design, colour, type and stage, got {}",
            skills().len()
        );
        let tags: std::collections::BTreeSet<&str> = skills()
            .iter()
            .flat_map(|s| s.tags.iter().map(String::as_str))
            .collect();
        for want in [
            "motion",
            "design",
            "colour",
            "type",
            "3d",
            "sound",
            "accessibility",
            "assets",
            "camera",
            "legal",
        ] {
            assert!(tags.contains(want), "no skill is tagged {want}: {tags:?}");
        }
    }

    #[test]
    fn ids_are_unique_and_addressable() {
        let ids: std::collections::BTreeSet<&str> =
            skills().iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids.len(), skills().len());
        for s in skills() {
            assert_eq!(skill(&s.id).map(|x| x.id.as_str()), Some(s.id.as_str()));
        }
        assert!(skill("nope").is_none());
    }

    #[test]
    fn the_corpus_has_usable_values() {
        for section in ["motion", "colour", "type", "camera", "stage", "sound"] {
            assert!(
                corpus_section(section).is_some(),
                "missing corpus section {section}"
            );
        }
        // Easing strings are in the syntax the document actually accepts.
        let easing = &corpus()["motion"]["easing"];
        let mut curves = 0;
        for (_, v) in easing.as_object().expect("easing is an object") {
            let s = v.as_str().expect("an easing is a string");
            assert!(
                bezier_ok(s),
                "{s} is not linear, hold or bezier(x1,y1,x2,y2)"
            );
            curves += 1;
        }
        assert!(curves >= 6, "expected a full easing family, got {curves}");

        let contrast = &corpus()["colour"]["contrast"];
        assert_eq!(contrast["body_text"], 4.5);
        assert_eq!(contrast["large_text"], 3.0);
        let targets = &corpus()["sound"]["loudness"]["youtube_lufs"];
        assert_eq!(targets, -14.0);
    }

    #[test]
    fn markdown_carries_the_sections_an_agent_needs() {
        let md = markdown(skill("motion-principles").expect("bundled"));
        for heading in [
            "## Trigger",
            "## Procedure",
            "## Anti-patterns",
            "## Asserts",
            "## Sources",
        ] {
            assert!(md.contains(heading), "missing {heading} in\n{md}");
        }
        assert!(
            md.contains("| Curve |"),
            "the easing table should render: {md}"
        );
    }

    #[test]
    fn vet_catches_what_a_reader_would_have_to_take_on_trust() {
        let good = skill("colour-system").expect("bundled").clone();
        let mut bad = good.clone();
        bad.licence = "GPL-3.0".into();
        bad.procedure.clear();
        bad.tables[0].rows[0].pop();
        bad.asserts.push(Assertion {
            check: "FANCY".into(),
            why: "made up".into(),
        });
        bad.sources[0].url = "http://insecure.test".into();
        bad.id = "Bad Id".into();
        let problems = vet(&[bad]);
        for want in [
            "licence",
            "two steps",
            "columns",
            "FANCY",
            "https",
            "id must",
        ] {
            assert!(
                problems.iter().any(|p| p.contains(want)),
                "no problem mentions {want}: {problems:#?}"
            );
        }
    }

    #[test]
    fn a_pack_parses_as_one_object_or_an_array() {
        let one = serde_json::to_vec(&skill("craft-contract").unwrap()).unwrap();
        assert_eq!(parse_pack(&one).unwrap().len(), 1);
        let arr = serde_json::to_vec(&skills()[..2]).unwrap();
        assert_eq!(parse_pack(&arr).unwrap().len(), 2);
        assert!(parse_pack(b"not json").is_err());
        assert!(parse_pack(b"42").is_err());
    }

    fn bezier_ok(s: &str) -> bool {
        if s == "linear" || s == "hold" {
            return true;
        }
        let Some(rest) = s.strip_prefix("bezier(") else {
            return false;
        };
        let Some(nums) = rest.strip_suffix(')') else {
            return false;
        };
        let parts: Vec<&str> = nums.split(',').collect();
        parts.len() == 4 && parts.iter().all(|p| p.trim().parse::<f64>().is_ok())
    }
}
