//! The manifest: what a reusable declares about itself.
//!
//! A template is a datablock: an id, a semver version, a licence, typed params the host
//! may override, named slots for inputs the document must connect, and a body of ordinary
//! document layers. A literal in the body is reached through a `binding`, which names a
//! param and a field path (`layer:<id>/<dotted field>`). `{{name}}` placeholders also work
//! inside any string value of the body, and `{{slot:<name>}}` expands to a slot's reference.

use kinema_doc::{Layer, Licence};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// What a reusable is for. Serialised kebab-case: `animation-preset`, `shot-recipe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TemplateKind {
    Comp,
    Component,
    Transition,
    Effect,
    AnimationPreset,
    Look,
    SoundLook,
    CaptureRecipe,
    ShotRecipe,
}

/// The type of a param. `colour` is a hex string, `time` is seconds, `point` is a pair of
/// numbers such as a position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParamType {
    Number,
    String,
    Colour,
    Bool,
    Time,
    Point,
}

/// One typed override point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Param {
    #[serde(rename = "type")]
    pub kind: ParamType,
    pub default: Value,
    /// Lower bound, for `number` and `time` params only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    /// Upper bound, for `number` and `time` params only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// What a slot takes: a piece of media, a text run, or a layer or comp from the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accepts {
    Text,
    Image,
    Audio,
    Video,
    Layer,
    Comp,
}

/// An input the host must connect when it instantiates the template.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub accepts: Accepts,
    #[serde(default)]
    pub required: bool,
}

/// What a template is designed for. Duration bounds are checked against its body; `size`
/// is the largest comp it was designed for and is only checked to be non-zero.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_duration_s: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_duration_s: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[u32; 2]>,
}

/// Extra media a transition needs around its cut.
///
/// `head_s` is media the incoming clip (`b`) must supply before the cut; `tail_s` is media
/// the outgoing clip (`a`) must supply after the cut.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Handles {
    pub head_s: f64,
    pub tail_s: f64,
}

/// A named set of overrides that should render correctly.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Example {
    pub name: String,
    #[serde(default)]
    pub overrides: Map<String, Value>,
}

/// Writes the value of one param into one field of the body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub param: String,
    /// `layer:<id>/<dotted field>`, e.g. `layer:title/text.string`.
    pub path: String,
}

/// A reusable. Parsed with unknown fields rejected, so a typo fails instead of vanishing.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Template {
    pub id: String,
    pub version: String,
    pub kind: TemplateKind,
    pub licence: Licence,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, Param>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub slots: BTreeMap<String, Slot>,
    /// Property paths the host surfaces for editing. Each must exist in the body.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expose: Vec<String>,
    /// `font:<name>`, `layer:<kind>` or `capability:<name>`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<String>,
    /// Named override sets, each checked against the params.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub presets: BTreeMap<String, Map<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<Bounds>,
    /// Detector codes that must be clean after instantiation. The host runs them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asserts: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub examples: Vec<Example>,
    /// Required for `transition`, rejected for every other kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handles: Option<Handles>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bindings: Vec<Binding>,
    /// The layers this template instantiates. Times are relative to the template's zero.
    #[serde(default)]
    pub body: Vec<Layer>,
}

impl Template {
    /// Seconds from the template's zero to the end of its last layer.
    pub fn span_s(&self) -> f64 {
        self.body
            .iter()
            .map(|l| l.start + l.duration)
            .fold(0.0, f64::max)
    }

    /// Whether a release render may use this template. `unknown` licences may not.
    pub fn releasable(&self) -> bool {
        self.licence.is_known()
    }
}
