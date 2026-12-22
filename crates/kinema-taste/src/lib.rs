//! Notes for the agent that makes a film: what the owner likes, and how Kinema's own tools are used.
//!
//! General craft (composition, colour, type, easing, story) is left out on purpose: the models that read
//! this know it. A note earns its place by saying something they cannot know.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::OnceLock;

/// Licences a skill pack may declare. Anything else is refused rather than assumed.
pub const LICENCES: &[&str] = &["MIT", "Apache-2.0", "CC0-1.0", "CC-BY-4.0", "OFL-1.1"];

/// Every detector this build can run. A skill may only claim one of these, because an
/// assert is a promise the engine can keep.
pub const DETECTORS: &[&str] = &[
    "SHUTTER",
    "TYPE-FAKE",
    "CHROMA",
    "BANDING",
    "READ",
    "TYPE-SCALE",
    "SAFE-AREA",
    "ASSET-TIER",
    "DAMAGE-CONTINUITY",
    "VFX-LAYERS",
    "VFX-NOLIGHT",
    "SIM-STRAIN",
    "SIM-POP",
    "SIM-SCALE",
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
    "CAMERA-JERK",
    "TYPE-INK-HIDDEN",
    "HARD-CUT",
    "AUDIO-JOIN",
    "SFX-MASKED",
    "SCREEN-DIRECTION",
    "FLIGHT-TOY",
    "RIG-STRETCH",
    "FOOT-CLIP",
    "CLOTH-INTERSECT",
    "MOTION-RANGE",
    "GLYPH-SHAPE",
    "LOUD",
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

const BUNDLED: [&str; 13] = [
    include_str!("../assets/skills/core.json"),
    include_str!("../assets/skills/film.json"),
    include_str!("../assets/skills/worlds.json"),
    include_str!("../assets/skills/real-footage.json"),
    include_str!("../assets/skills/editing.json"),
    include_str!("../assets/skills/people.json"),
    include_str!("../assets/skills/footage.json"),
    include_str!("../assets/skills/sound.json"),
    include_str!("../assets/skills/lighting.json"),
    include_str!("../assets/skills/motiondesign.json"),
    include_str!("../assets/skills/compositing.json"),
    include_str!("../assets/skills/finishing.json"),
    include_str!("../assets/skills/keyframes.json"),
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

/// The skills that explain a check, for the reader of its finding.
pub fn for_code(code: &str) -> Vec<String> {
    skills().iter().filter(|s| s.asserts.iter().any(|a| a.check == code)).map(|s| s.id.clone()).collect()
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
        if s.procedure.is_empty() {
            problems.push(at("procedure is empty"));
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

    /// Notes stay notes: general craft lessons grew this to 600 KB once.
    #[test]
    fn the_notes_stay_short() {
        let all: usize = skills().iter().map(|s| markdown(s).len()).sum();
        assert!(all < 200_000, "{all} bytes: leave out what a model already knows");
        for s in skills() { assert!(markdown(s).len() < 9_000, "{} is {} bytes", s.id, markdown(s).len()); }
        for id in ["owner-taste", "make-a-film"] { assert!(skill(id).is_some_and(|s| s.tags.iter().any(|t| t == "always")), "{id}"); }
        assert_eq!(for_code("CAMERA-JERK"), ["fly-the-camera"]);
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
    fn vet_catches_what_a_reader_would_have_to_take_on_trust() {
        let good = skill("asset-legal").expect("bundled").clone();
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
            "procedure is empty",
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
        let one = serde_json::to_vec(&skill("owner-taste").unwrap()).unwrap();
        assert_eq!(parse_pack(&one).unwrap().len(), 1);
        let arr = serde_json::to_vec(&skills()[..2]).unwrap();
        assert_eq!(parse_pack(&arr).unwrap().len(), 2);
        assert!(parse_pack(b"not json").is_err());
        assert!(parse_pack(b"42").is_err());
    }

}
