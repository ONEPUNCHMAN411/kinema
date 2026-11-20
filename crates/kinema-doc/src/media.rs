//! What a document says about media in, masks, and reusable instances.
//!
//! Image, video and audio layers name their asset in `Layer::source`, like a comp layer
//! names its comp. The types here carry the rest: how a picture sits in its box, which
//! stretch of a clip plays, what role a sound has in the mix, how a layer is cut by shapes,
//! and which template a group of layers came from.

use crate::model::Doc;
use crate::prop::{EvalError, Prop};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How a picture or video fits the box it is placed in (the comp frame, scaled by the
/// layer's transform).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    /// The whole picture is visible, letterboxed if the aspect ratios differ.
    #[default]
    Contain,
    /// The box is filled; whatever overflows is cropped.
    Cover,
    /// Stretched to the box, whatever that does to the aspect ratio.
    Fill,
    /// Native size, centred, neither scaled nor cropped to fit.
    None,
}

fn one() -> f64 {
    1.0
}

/// Playback options for an image or video layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaOpts {
    /// Seconds into the clip that the layer's first frame shows. Ignored for images.
    #[serde(default)]
    pub offset: f64,
    #[serde(default)]
    pub fit: Fit,
    /// Playback rate. 1 is real time; 0.5 is half speed. Ignored for images.
    #[serde(default = "one")]
    pub speed: f64,
    /// Wrap to the start of the clip when it runs out, instead of holding the last frame.
    #[serde(default, rename = "loop")]
    pub looping: bool,
    /// Source time in seconds as a function of layer-local time (a keyframable property).
    /// When present it replaces `offset` and `speed` for sampling: time wins over speed and
    /// offset. Descending keyframes play backwards, a `hold` ease freezes, linear or bezier
    /// keyframes ramp. Source times beyond the clip clamp or loop exactly as speed does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<Prop>,
}

impl MediaOpts {
    /// The source time in seconds shown at `local` seconds into the layer.
    pub fn source_seconds(&self, local: f64, doc: &Doc) -> Result<f64, EvalError> {
        match &self.time {
            Some(p) => p.eval_f64(local, doc),
            None => Ok(self.offset + local * self.speed),
        }
    }
}

impl Default for MediaOpts {
    fn default() -> Self {
        Self {
            offset: 0.0,
            fit: Fit::Contain,
            speed: 1.0,
            looping: false,
            time: None,
        }
    }
}

/// A sound's job in the mix. `kin audio mix` treats them differently: dialogue sets the
/// level, beds sit under it and duck, effects are left alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioRole {
    #[default]
    Dialogue,
    Bed,
    Sfx,
}

impl AudioRole {
    pub fn as_str(self) -> &'static str {
        match self {
            AudioRole::Dialogue => "dialogue",
            AudioRole::Bed => "bed",
            AudioRole::Sfx => "sfx",
        }
    }
}

/// The audio of an audio layer. The layer's `start` and `duration` place it on the
/// timeline; `offset` says where in the file it begins.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioClip {
    #[serde(default)]
    pub role: AudioRole,
    /// Trim in dB applied before the mix sets levels.
    #[serde(default)]
    pub gain_db: f64,
    /// Seconds of linear-in-amplitude fade at the head and tail of the layer.
    #[serde(default)]
    pub fade_in: f64,
    #[serde(default)]
    pub fade_out: f64,
    /// Seconds into the file at which the layer starts playing it.
    #[serde(default)]
    pub offset: f64,
    /// The role this cue was sourced for (`impact`, `tick`, `whoosh`, `bed`, `riser`), when it came
    /// from a cue sheet. `role` above is the mix bus; this says what the sound is, which is what
    /// the mix gate needs to know before it calls a 19 ms whoosh too dry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cue: Option<String>,
}

impl Default for AudioClip {
    fn default() -> Self {
        Self {
            role: AudioRole::Dialogue,
            gain_db: 0.0,
            fade_in: 0.0,
            fade_out: 0.0,
            offset: 0.0,
            cue: None,
        }
    }
}

/// How a mask combines with the masks before it, After Effects style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MaskMode {
    /// Union with what is already there.
    #[default]
    Add,
    /// Remove this shape from what is already there.
    Subtract,
    /// Keep only the overlap.
    Intersect,
    /// Keep what is in one or the other but not both.
    Difference,
}

/// One vertex of a path. `in` and `out` are bezier handles, as offsets from `p`; both
/// zero makes a sharp corner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathPoint {
    pub p: [f64; 2],
    #[serde(default, rename = "in")]
    pub handle_in: [f64; 2],
    #[serde(default, rename = "out")]
    pub handle_out: [f64; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum MaskShape {
    Rect {
        size: [f64; 2],
        #[serde(default)]
        radius: f64,
    },
    Ellipse {
        size: [f64; 2],
    },
    /// A bezier path. Closed paths enclose an area; an open path masks nothing and is
    /// refused by `validate`.
    Path {
        points: Vec<PathPoint>,
        #[serde(default = "yes")]
        closed: bool,
    },
}

fn yes() -> bool {
    true
}

/// A shape that cuts its layer. Coordinates are in the layer's own box, in pixels, with
/// the origin at the box centre; `position` moves the shape within it.
///
/// `position`, `opacity`, `feather` and `expansion` are properties, so a mask can move,
/// fade and bloom over time like anything else in the document. The shape itself is a
/// literal: a path's points do not morph in this build.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mask {
    pub id: String,
    pub shape: MaskShape,
    #[serde(default)]
    pub mode: MaskMode,
    #[serde(default = "still")]
    pub position: Prop,
    /// 0 to 1: how strongly this mask applies.
    #[serde(default = "full_opacity")]
    pub opacity: Prop,
    /// Soft edge width in pixels, centred on the shape's outline.
    #[serde(default = "none")]
    pub feather: Prop,
    /// Grow (positive) or shrink (negative) the shape by this many pixels.
    #[serde(default = "none")]
    pub expansion: Prop,
    /// Swap inside and outside.
    #[serde(default)]
    pub invert: bool,
}

fn still() -> Prop {
    Prop::constant(serde_json::json!([0.0, 0.0]))
}

fn full_opacity() -> Prop {
    Prop::number(1.0)
}

fn none() -> Prop {
    Prop::number(0.0)
}

/// The value of a property that is a plain constant, or `None` when it is keyframed,
/// expression-driven, linked or a graph, because then its value is not known yet.
fn constant_value(p: &Prop) -> Option<&Value> {
    let structured = p.kf.is_some() || p.expr.is_some() || p.link.is_some() || p.graph.is_some();
    if structured {
        None
    } else {
        p.value.as_ref()
    }
}

/// A mask with its properties evaluated at one instant. The renderer reads this, never
/// the document's [`Mask`], because a mask's numbers depend on the time.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedMask {
    pub id: String,
    pub shape: MaskShape,
    pub mode: MaskMode,
    pub position: [f64; 2],
    pub opacity: f64,
    pub feather: f64,
    pub expansion: f64,
    pub invert: bool,
}

impl Mask {
    /// The mask at one instant: properties resolved, opacity clamped to 0..1 and a
    /// negative feather treated as none, so a keyframe cannot ask for something the
    /// shape cannot draw.
    pub fn resolve(&self, t: f64, doc: &Doc) -> Result<ResolvedMask, EvalError> {
        Ok(ResolvedMask {
            id: self.id.clone(),
            shape: self.shape.clone(),
            mode: self.mode,
            position: self.position.eval_vec2(t, doc)?,
            opacity: self.opacity.eval_f64(t, doc)?.clamp(0.0, 1.0),
            feather: self.feather.eval_f64(t, doc)?.max(0.0),
            expansion: self.expansion.eval_f64(t, doc)?,
            invert: self.invert,
        })
    }

    /// A reason this mask cannot be drawn faithfully, if there is one.
    ///
    /// Only a constant can be checked before it is evaluated; a keyframed or linked
    /// property is checked by `resolve`, which clamps what it can and fails on a value of
    /// the wrong shape.
    pub fn validate(&self) -> Option<String> {
        let finite = |v: &[f64]| v.iter().all(|x| x.is_finite());
        if let Some(v) = constant_value(&self.position) {
            match serde_json::from_value::<[f64; 2]>(v.clone()) {
                Ok(p) if p.iter().all(|x| x.is_finite()) => {}
                _ => return Some("position must be a pair of finite numbers".into()),
            }
        }
        if let Some(v) = constant_value(&self.feather) {
            match v.as_f64() {
                Some(f) if f.is_finite() && f >= 0.0 => {}
                _ => return Some("feather must be a finite number and cannot be negative".into()),
            }
        }
        if let Some(v) = constant_value(&self.expansion) {
            match v.as_f64() {
                Some(f) if f.is_finite() => {}
                _ => return Some("expansion must be a finite number".into()),
            }
        }
        if let Some(v) = constant_value(&self.opacity) {
            match v.as_f64() {
                Some(o) if (0.0..=1.0).contains(&o) => {}
                Some(o) => return Some(format!("opacity {o} is outside 0 to 1")),
                None => return Some("opacity must be a number between 0 and 1".into()),
            }
        }
        match &self.shape {
            MaskShape::Rect { size, radius } => {
                if !finite(size) || size[0] <= 0.0 || size[1] <= 0.0 {
                    return Some("a rect mask needs a positive size".into());
                }
                if !radius.is_finite() || *radius < 0.0 {
                    return Some("a rect mask radius cannot be negative".into());
                }
            }
            MaskShape::Ellipse { size } => {
                if !finite(size) || size[0] <= 0.0 || size[1] <= 0.0 {
                    return Some("an ellipse mask needs a positive size".into());
                }
            }
            MaskShape::Path { points, closed } => {
                if !closed {
                    return Some(
                        "an open path encloses no area, so it would mask the whole layer away; close it".into(),
                    );
                }
                if points.len() < 3 {
                    return Some("a closed path needs at least 3 points".into());
                }
                if points
                    .iter()
                    .any(|p| !finite(&p.p) || !finite(&p.handle_in) || !finite(&p.handle_out))
                {
                    return Some("path points and handles must be finite numbers".into());
                }
            }
        }
        None
    }
}

/// A use of a template: which layers it made, and what it was told. This is what lets a
/// library fix find the layers that came from it instead of guessing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Instance {
    pub template: String,
    pub version: String,
    pub comp: String,
    /// Ids of the layers this instance inserted, in paint order.
    pub layers: Vec<String>,
    /// The parameter overrides it was instantiated with.
    #[serde(default)]
    pub overrides: Value,
}
