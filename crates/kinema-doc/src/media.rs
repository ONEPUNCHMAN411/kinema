//! What a document says about media in, masks, and reusable instances.
//!
//! Image, video and audio layers name their asset in `Layer::source`, like a comp layer
//! names its comp. The types here carry the rest: how a picture sits in its box, which
//! stretch of a clip plays, what role a sound has in the mix, how a layer is cut by shapes,
//! and which template a group of layers came from.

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
}

impl Default for MediaOpts {
    fn default() -> Self {
        Self {
            offset: 0.0,
            fit: Fit::Contain,
            speed: 1.0,
            looping: false,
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
}

impl Default for AudioClip {
    fn default() -> Self {
        Self {
            role: AudioRole::Dialogue,
            gain_db: 0.0,
            fade_in: 0.0,
            fade_out: 0.0,
            offset: 0.0,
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
/// the origin at the box centre; `position` moves the shape within it. Masks are static in
/// this build: to animate a cut, animate the layer's transform or a matte layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mask {
    pub id: String,
    pub shape: MaskShape,
    #[serde(default)]
    pub mode: MaskMode,
    #[serde(default)]
    pub position: [f64; 2],
    /// 0 to 1: how strongly this mask applies.
    #[serde(default = "one")]
    pub opacity: f64,
    /// Soft edge width in pixels, centred on the shape's outline.
    #[serde(default)]
    pub feather: f64,
    /// Grow (positive) or shrink (negative) the shape by this many pixels.
    #[serde(default)]
    pub expansion: f64,
    /// Swap inside and outside.
    #[serde(default)]
    pub invert: bool,
}

impl Mask {
    /// A reason this mask cannot be drawn faithfully, if there is one.
    pub fn validate(&self) -> Option<String> {
        let finite = |v: &[f64]| v.iter().all(|x| x.is_finite());
        if !finite(&self.position) || !self.feather.is_finite() || !self.expansion.is_finite() {
            return Some("position, feather and expansion must be finite numbers".into());
        }
        if !(0.0..=1.0).contains(&self.opacity) {
            return Some(format!("opacity {} is outside 0 to 1", self.opacity));
        }
        if self.feather < 0.0 {
            return Some("feather cannot be negative".into());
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
