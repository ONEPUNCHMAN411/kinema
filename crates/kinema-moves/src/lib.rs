//! Named motion recipes, in the same spirit as a camera-preset library.
//!
//! A recipe is not a renderer or a generative model. It is a small, typed description of
//! a move — stages, easing, duration range, hold, shutter and a parallax hint — that turns
//! into ordinary `set-prop` ops on the layers the caller names. The result is deterministic,
//! editable and subject to every detector the document already has.
//!
//! The library is deliberately 2.5D: a recipe can move, scale and roll layers, and a caller
//! can give each plane a parallax factor. It cannot invent a true orbit or a bullet-time
//! simulation. Those wait for the Blender bridge, and the recipes say so.

use kinema_doc::Doc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fmt;
use std::sync::OnceLock;

const BUNDLED: &str = include_str!("../assets/moves.json");

pub mod curves;
pub mod transition;
pub use transition::{find_transition, transitions, vet_transitions, Transition};
pub use curves::{catalogue, catalogue_json, read_pack, Bezier, CurveFamily, Pack, Segment};

/// Where the recipes, their ranges and their honest limits are written down.
pub const MOVE_DOC: &str = "docs/PLAN.md#motion-moves";

/// One stage of a move. `at` is normalised 0..1 across the recipe's duration; `pos` is in
/// 1080p pixels before the comp's width scale, `scale` is a multiplier of the layer's
/// current scale, and `rotation` is degrees added to the layer's current rotation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stage {
    pub at: f64,
    #[serde(default)]
    pub pos: [f64; 2],
    #[serde(default = "one")]
    pub scale: f64,
    #[serde(default)]
    pub rotation: f64,
    /// Opacity multiplier, 1 is the layer as it is. Only transitions write opacity; a move
    /// that sets it is refused by `vet`, because `apply` does not write it.
    #[serde(default = "one")]
    pub opacity: f64,
}

fn one() -> f64 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Move {
    pub id: String,
    pub title: String,
    pub family: String,
    pub summary: String,
    pub when: String,
    /// Minimum and maximum duration in seconds. A caller may choose inside this range.
    pub duration: [f64; 2],
    pub default_duration: f64,
    pub ease: String,
    pub stages: Vec<Stage>,
    #[serde(default)]
    pub hold_s: f64,
    #[serde(default)]
    pub shutter: u32,
    #[serde(default)]
    pub sound: String,
    #[serde(default)]
    pub rig_hint: String,
    #[serde(default)]
    pub notes: Vec<String>,
}

#[derive(Debug, Clone)]
pub enum Error {
    UnknownMove(String),
    UnknownLayer(String),
    NoTargets,
    BadTarget(String),
    BadDuration {
        id: String,
        duration: f64,
        min: f64,
        max: f64,
    },
    BadIntensity(f64),
    BadComposition(String),
    Eval(String),
    BadTransitionWindow(String),
    SpeedMismatch(f64),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Error::UnknownMove(_) => "move-unknown",
            Error::UnknownLayer(_) => "move-layer-unknown",
            Error::NoTargets => "move-no-target",
            Error::BadTarget(_) => "move-bad-target",
            Error::BadDuration { .. } => "move-bad-duration",
            Error::BadIntensity(_) => "move-bad-intensity",
            Error::BadComposition(_) => "move-bad-comp",
            Error::Eval(_) => "move-eval",
            Error::BadTransitionWindow(_) => "transition-window",
            Error::SpeedMismatch(_) => "transition-speed-mismatch",
        }
    }

    /// The sentence an agent acts on. It names the range, the ids or the flag that fixes
    /// the call, so a failed move is one more attempt and not a guess.
    pub fn hint(&self) -> String {
        match self {
            Error::UnknownMove(_) => format!(
                "run `kin moves list`; the ids are {}",
                moves()
                    .iter()
                    .map(|m| m.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Error::UnknownLayer(id) => format!(
                "`{id}` is not a layer in that comp; `kin probe --at <seconds>` lists the layer ids, and a target is `<layer id>` or `<layer id>:<parallax>`"
            ),
            Error::NoTargets => {
                "--targets takes the layers to move, e.g. --targets hero or --targets bg:0.2,hero:1.0".into()
            }
            Error::BadTarget(_) => {
                "a target is `<layer id>` or `<layer id>:<parallax factor>`, e.g. bg:0.2; the factor must be a number, and a negative one moves against the camera".into()
            }
            Error::BadDuration { id, min, max, .. } => format!(
                "pass --duration between {min} and {max} s for `{id}`; `kin moves show {id}` prints the range and the default"
            ),
            Error::BadIntensity(_) => {
                "--intensity multiplies the move and must sit between 0.2 and 2.0; 1.0 is the recipe as written".into()
            }
            Error::BadComposition(_) => {
                "`--comp` names a comp in the document; `kin new` scaffolds one called `main`, and `kin probe --comp <id>` resolves one at a time".into()
            }
            Error::Eval(_) => {
                "the layer could not be evaluated at --at; check its keyframes, links and expressions with `kin probe --at <seconds>`".into()
            }
            Error::BadTransitionWindow(_) => {
                "both shots must be on screen for the whole window: the outgoing layer must run past --at plus --duration, and the incoming layer must start at or before --at; `kin probe --at <seconds>` lists the layers".into()
            }
            Error::SpeedMismatch(_) => {
                "the two sides of a transition leave and arrive at different speeds; this is a bug in the recipe, so run `kin transitions show <id>` and report it".into()
            }
        }
    }

    /// The `{code, message, hint, fix_op, doc}` envelope every verb prints.
    pub fn to_json(&self) -> Value {
        json!({
            "code": self.code(),
            "message": self.to_string(),
            "hint": self.hint(),
            "fix_op": Value::Null,
            "doc": MOVE_DOC,
        })
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::UnknownMove(id) => write!(f, "no move `{id}`"),
            Error::UnknownLayer(id) => write!(f, "no layer `{id}` in this comp"),
            Error::NoTargets => write!(f, "name at least one layer"),
            Error::BadTarget(s) => write!(f, "`{s}` is not layer:<id>[:parallax]"),
            Error::BadDuration {
                id,
                duration,
                min,
                max,
            } => write!(
                f,
                "`{id}` runs {min}-{max} s, so {duration} s is outside its range"
            ),
            Error::BadIntensity(v) => {
                write!(f, "intensity {v} is outside the allowed 0.2-2.0")
            }
            Error::BadComposition(id) => write!(f, "no comp `{id}`"),
            Error::Eval(s) => write!(f, "{s}"),
            Error::BadTransitionWindow(s) => write!(f, "transition window: {s}"),
            Error::SpeedMismatch(e) => {
                write!(f, "the two sides differ in speed by {:.4} of the peak", e)
            }
        }
    }
}

impl std::error::Error for Error {}

pub fn moves() -> &'static [Move] {
    static LIB: OnceLock<Vec<Move>> = OnceLock::new();
    LIB.get_or_init(|| {
        serde_json::from_str(BUNDLED).expect("the bundled move library is valid JSON")
    })
}

pub fn find(id: &str) -> Option<&'static Move> {
    moves().iter().find(|m| m.id == id)
}

pub fn by_family(family: &str) -> Vec<&'static Move> {
    moves().iter().filter(|m| m.family == family).collect()
}

pub fn families() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = moves().iter().map(|m| m.family.as_str()).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Everything wrong with the bundled library, or with a pack a caller loaded. A recipe with
/// a non-monotonic stage or an easing string the document cannot parse would otherwise turn
/// into a silently linear move.
pub fn vet(library: &[Move]) -> Vec<String> {
    let mut problems = Vec::new();
    if library.is_empty() {
        problems.push("the move library is empty".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    for m in library {
        let at = |field: &str| format!("move `{}`: {field}", m.id);
        if !kebab(&m.id) {
            problems.push(at(
                "id must be lowercase letters, digits and single hyphens",
            ));
        }
        if !seen.insert(m.id.as_str()) {
            problems.push(at("id is used twice"));
        }
        if !matches!(
            m.family.as_str(),
            "push" | "pull" | "zoom" | "lateral" | "arc" | "impact" | "transition" | "hold"
        ) {
            problems.push(at(&format!("unknown family `{}`", m.family)));
        }
        if m.duration[0] <= 0.0 || m.duration[1] < m.duration[0] {
            problems.push(at("duration must be a positive [min, max]"));
        } else if m.default_duration < m.duration[0] || m.default_duration > m.duration[1] {
            problems.push(at("default_duration is outside [min, max]"));
        }
        if !ease_ok(&m.ease) {
            problems.push(at(&format!(
                "ease `{}` is not linear, hold or bezier(x1,y1,x2,y2)",
                m.ease
            )));
        }
        if m.stages.len() < 2 {
            problems.push(at("a move needs at least two stages"));
        }
        let mut last = -1.0;
        for (i, s) in m.stages.iter().enumerate() {
            if !(0.0..=1.0).contains(&s.at) || s.at <= last {
                problems.push(at(&format!("stage {i} has a non-increasing `at`")));
            }
            last = s.at;
            if !s.scale.is_finite() || s.scale <= 0.0 {
                problems.push(at(&format!("stage {i} has a non-positive scale")));
            }
            if !s.pos.iter().all(|v| v.is_finite()) || !s.rotation.is_finite() || !s.at.is_finite()
            {
                problems.push(at(&format!("stage {i} has a non-finite value")));
            }
        }
        if let (Some(first), Some(last)) = (m.stages.first(), m.stages.last()) {
            if first.at != 0.0 || last.at != 1.0 {
                problems.push(at("stages must start at 0 and end at 1"));
            }
        }
        if m.stages.iter().any(|s| s.opacity != 1.0) {
            problems.push(at(
                "opacity is written only by transitions; a move must keep it at 1",
            ));
        }
        if m.hold_s < 0.0 || m.shutter > 360 {
            problems.push(at("hold_s must be >= 0 and shutter <= 360"));
        }
        if m.title.trim().is_empty() || m.summary.trim().is_empty() {
            problems.push(at("title and summary must not be empty"));
        }
    }
    problems
}

pub(crate) fn kebab(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && !s.ends_with('-')
        && s.split('-').all(|p| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

pub(crate) fn ease_ok(s: &str) -> bool {
    let s = s.trim();
    if matches!(s, "linear" | "hold" | "step") {
        return true;
    }
    let Some(inner) = s
        .strip_prefix("bezier(")
        .and_then(|rest| rest.strip_suffix(')'))
    else {
        return false;
    };
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    parts.len() == 4 && parts.iter().all(|p| p.parse::<f64>().is_ok())
}

/// Turn a move into `set-prop` ops for `targets`.
///
/// `targets` pairs a layer id with a parallax factor: 1.0 moves with the camera, 0.0 stays
/// locked, 0.2 is a distant plane, 1.3 is a foreground plate, and a negative factor moves
/// against the camera (the counter-zoom in `vertigo`). `at` is the layer-time second where
/// the move starts; `duration` must sit inside the recipe's range.
pub fn apply(
    m: &Move,
    doc: &Doc,
    comp: &str,
    targets: &[(String, f64)],
    at: f64,
    duration: f64,
    intensity: f64,
) -> Result<Vec<Value>, Error> {
    checked_duration(m, duration)?;
    if targets.is_empty() {
        return Err(Error::NoTargets);
    }
    if !(0.2..=2.0).contains(&intensity) {
        return Err(Error::BadIntensity(intensity));
    }
    let c = doc
        .comp(comp)
        .map_err(|_| Error::BadComposition(comp.to_string()))?;
    for (id, factor) in targets {
        if !factor.is_finite() {
            return Err(Error::BadTarget(id.clone()));
        }
    }
    let unit = c.size[0] as f64 / 1920.0;
    let mut ops = Vec::new();
    for (id, factor) in targets {
        let layer = doc
            .layer(comp, id)
            .map_err(|_| Error::UnknownLayer(id.clone()))?;
        let ev = doc
            .eval_layer(comp, layer, at)
            .map_err(|e| Error::Eval(format!("{e:?}")))?;
        let wants_pos = m.stages.iter().any(|s| s.pos != [0.0, 0.0]);
        let wants_scale = m.stages.iter().any(|s| s.scale != 1.0);
        let wants_rot = m.stages.iter().any(|s| s.rotation != 0.0);
        let reason = format!(
            "moves {}: {} on {} (parallax {factor:.2})",
            m.id, m.title, id
        );
        if wants_pos {
            let pairs: Vec<Value> = m
                .stages
                .iter()
                .map(|s| {
                    let x = ev.position[0] + s.pos[0] * unit * factor * intensity;
                    let y = ev.position[1] + s.pos[1] * unit * factor * intensity;
                    json!([round4(at + duration * s.at), [round3(x), round3(y)]])
                })
                .collect();
            ops.push(json!({
                "op": "set-prop",
                "path": format!("comp:{comp}/layer:{id}/transform.position"),
                "value": {"kf": pairs, "ease": m.ease},
                "reason": reason,
            }));
        }
        if wants_scale {
            let pairs: Vec<Value> = m
                .stages
                .iter()
                .map(|s| {
                    let f = 1.0 + (s.scale - 1.0) * factor * intensity;
                    json!([
                        round4(at + duration * s.at),
                        [round3(ev.scale[0] * f), round3(ev.scale[1] * f)]
                    ])
                })
                .collect();
            ops.push(json!({
                "op": "set-prop",
                "path": format!("comp:{comp}/layer:{id}/transform.scale"),
                "value": {"kf": pairs, "ease": m.ease},
                "reason": format!("{reason}, scale stage"),
            }));
        }
        if wants_rot {
            let pairs: Vec<Value> = m
                .stages
                .iter()
                .map(|s| {
                    json!([
                        round4(at + duration * s.at),
                        round3(ev.rotation + s.rotation * factor * intensity)
                    ])
                })
                .collect();
            ops.push(json!({
                "op": "set-prop",
                "path": format!("comp:{comp}/layer:{id}/transform.rotation"),
                "value": {"kf": pairs, "ease": m.ease},
                "reason": format!("{reason}, rotation stage"),
            }));
        }
    }
    Ok(ops)
}

/// Validate the range before generating ops, so an out-of-range duration fails with the
/// recipe's own bounds rather than a generic message.
pub fn checked_duration(m: &Move, duration: f64) -> Result<f64, Error> {
    if duration < m.duration[0] || duration > m.duration[1] {
        return Err(Error::BadDuration {
            id: m.id.clone(),
            duration,
            min: m.duration[0],
            max: m.duration[1],
        });
    }
    Ok(duration)
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first_layer(doc: &Doc) -> String {
        doc.comp("main").unwrap().layers[0].id.clone()
    }

    #[test]
    fn the_bundled_library_is_valid() {
        let problems = vet(moves());
        assert!(problems.is_empty(), "{problems:#?}");
        assert!(moves().len() >= 10, "got {} moves", moves().len());
        assert!(find("push-in").is_some());
        assert!(find("nope").is_none());
        assert!(families().contains(&"transition"));
    }

    #[test]
    fn a_push_emits_a_scale_track_that_ends_on_the_recipe_scale() {
        let doc = Doc::starter();
        let layer = first_layer(&doc);
        let base = doc
            .eval_layer("main", doc.layer("main", &layer).unwrap(), 0.0)
            .unwrap()
            .scale[0];
        let ops = apply(
            find("push-in").unwrap(),
            &doc,
            "main",
            &[(layer.clone(), 1.0)],
            0.0,
            1.2,
            1.0,
        )
        .unwrap();
        assert_eq!(ops.len(), 1, "push-in only changes scale: {ops:#?}");
        let op = &ops[0];
        assert_eq!(
            op["path"],
            format!("comp:main/layer:{layer}/transform.scale")
        );
        assert_eq!(op["value"]["kf"].as_array().unwrap().len(), 2, "two stages");
        let end = op["value"]["kf"][1][1][0].as_f64().unwrap();
        assert!(
            (end - base * 1.06).abs() < 0.001,
            "ended at {end}, base {base}"
        );
        assert_eq!(op["value"]["kf"][1][0].as_f64().unwrap(), 1.2);
    }

    #[test]
    fn parallax_scales_the_offset_and_negative_factors_reverse_it() {
        let doc = Doc::starter();
        let layer = first_layer(&doc);
        let base = doc
            .eval_layer("main", doc.layer("main", &layer).unwrap(), 0.0)
            .unwrap()
            .position[0];
        let half = apply(
            find("arc-left").unwrap(),
            &doc,
            "main",
            &[(layer.clone(), 0.5)],
            0.0,
            1.1,
            1.0,
        )
        .unwrap();
        let x = half[0]["value"]["kf"][1][1][0].as_f64().unwrap();
        assert!((x - (base - 60.0)).abs() < 0.01, "x {x}, base {base}");

        let doc = Doc::starter();
        let layer = first_layer(&doc);
        let base = doc
            .eval_layer("main", doc.layer("main", &layer).unwrap(), 0.0)
            .unwrap()
            .scale[0];
        let vertigo = apply(
            find("vertigo").unwrap(),
            &doc,
            "main",
            &[(layer, -0.6)],
            0.0,
            1.1,
            1.0,
        )
        .unwrap();
        let end = vertigo[0]["value"]["kf"][1][1][0].as_f64().unwrap();
        assert!(
            (end - base * 0.928).abs() < 0.001,
            "negative factor should reverse the scale: {end} vs {}",
            base * 0.928
        );
    }

    #[test]
    fn intensity_multiplies_the_move() {
        let doc = Doc::starter();
        let layer = first_layer(&doc);
        let base = doc
            .eval_layer("main", doc.layer("main", &layer).unwrap(), 0.0)
            .unwrap()
            .position[1];
        let rise = find("rise").unwrap();
        let one = apply(rise, &doc, "main", &[(layer.clone(), 1.0)], 0.0, 0.6, 1.0).unwrap();
        let two = apply(rise, &doc, "main", &[(layer, 1.0)], 0.0, 0.6, 2.0).unwrap();
        let a = one[0]["value"]["kf"][0][1][1].as_f64().unwrap();
        let b = two[0]["value"]["kf"][0][1][1].as_f64().unwrap();
        assert!((a - (base + 80.0)).abs() < 0.01, "a {a}, base {base}");
        assert!((b - (base + 160.0)).abs() < 0.01, "b {b}, base {base}");
    }

    #[test]
    fn duration_outside_the_range_is_reported_with_the_bounds() {
        let err = checked_duration(find("crash-in").unwrap(), 2.0).unwrap_err();
        assert_eq!(err.code(), "move-bad-duration");
        assert!(err.to_string().contains("0.2-0.4"));
    }

    #[test]
    fn an_unknown_layer_is_a_typed_error() {
        let doc = Doc::starter();
        let m = find("push-in").unwrap();
        let err = apply(m, &doc, "main", &[("nope".into(), 1.0)], 0.0, 1.2, 1.0).unwrap_err();
        assert_eq!(err.code(), "move-layer-unknown");
        let err = apply(m, &doc, "main", &[], 0.0, 1.2, 1.0).unwrap_err();
        assert_eq!(err.code(), "move-no-target");
    }

    #[test]
    fn a_bad_ease_or_a_backwards_stage_fails_vet() {
        let mut bad = moves()[0].clone();
        bad.ease = "ease-out".into();
        bad.stages[1].at = 0.5;
        let problems = vet(&[bad]);
        assert!(problems.iter().any(|p| p.contains("ease")));
        assert!(problems.iter().any(|p| p.contains("start at 0")));
    }

    #[test]
    fn every_error_carries_the_envelope_an_agent_reads() {
        let doc = Doc::starter();
        let cases = [
            (
                apply(find("push-in").unwrap(), &doc, "main", &[], 0.0, 1.2, 1.0).unwrap_err(),
                "move-no-target",
            ),
            (
                apply(
                    find("push-in").unwrap(),
                    &doc,
                    "main",
                    &[("nope".into(), 1.0)],
                    0.0,
                    1.2,
                    1.0,
                )
                .unwrap_err(),
                "move-layer-unknown",
            ),
            (
                apply(
                    find("push-in").unwrap(),
                    &doc,
                    "nope",
                    &[("bg".into(), 1.0)],
                    0.0,
                    1.2,
                    1.0,
                )
                .unwrap_err(),
                "move-bad-comp",
            ),
            (
                apply(
                    find("push-in").unwrap(),
                    &doc,
                    "main",
                    &[("bg".into(), f64::NAN)],
                    0.0,
                    1.2,
                    1.0,
                )
                .unwrap_err(),
                "move-bad-target",
            ),
            (
                apply(
                    find("push-in").unwrap(),
                    &doc,
                    "main",
                    &[("bg".into(), 1.0)],
                    0.0,
                    1.2,
                    9.0,
                )
                .unwrap_err(),
                "move-bad-intensity",
            ),
            (
                apply(
                    find("crash-in").unwrap(),
                    &doc,
                    "main",
                    &[("bg".into(), 1.0)],
                    0.0,
                    2.0,
                    1.0,
                )
                .unwrap_err(),
                "move-bad-duration",
            ),
            (Error::UnknownMove("nope".into()), "move-unknown"),
        ];
        for (err, code) in cases {
            let j = err.to_json();
            assert_eq!(j["code"], code, "{j}");
            assert_eq!(j["doc"], MOVE_DOC);
            assert!(j["fix_op"].is_null());
            assert!(j["message"].as_str().is_some_and(|m| !m.is_empty()), "{j}");
            let hint = j["hint"].as_str().unwrap_or_default();
            assert!(hint.len() > 20, "hint for {code} says nothing: {j}");
        }
        // The hint for an unknown move hands back the ids that do exist.
        let hint = Error::UnknownMove("nope".into()).hint();
        assert!(hint.contains("push-in"), "{hint}");
    }
}
