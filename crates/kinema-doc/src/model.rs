//! The document itself: comps, layers, sources and assets.

use crate::ops::pointer_for;
use crate::prop::EvalError;
use crate::{DocError, Prop, Rgba};
use kinema_time::{Fps, TICKS_PER_SECOND};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub const SCHEMA_TAG: &str = "kinema/1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Doc {
    #[serde(default = "default_schema")]
    pub schema: String,
    /// Bumped by every applied op; used for `--expect-version` compare-and-swap.
    #[serde(default)]
    pub version: u64,
    #[serde(default = "default_fps")]
    pub fps: Fps,
    #[serde(default)]
    pub comps: BTreeMap<String, Comp>,
    #[serde(default)]
    pub assets: BTreeMap<String, Asset>,
    /// The project's own design system: one accent, one scale, one pairing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
    /// Which template each group of layers came from, so a library fix can find them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub instances: BTreeMap<String, crate::media::Instance>,
    /// The story: ordered beats, each with a claim and its proof. Absent means no story, and
    /// is not written, so documents from before the story layer are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub story: Option<crate::story::Story>,
}

/// A look is the small set of decisions that make a project read as one design.
///
/// It is deliberately narrow: an accent, which end of the ramp to build from, the type
/// scale, and the pairing id. Everything else is derived from those, so a document can
/// state its system once and the checks can hold it to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Look {
    /// The one accent hue. Every other chromatic colour must share it.
    pub accent: Rgba,
    #[serde(default)]
    pub scheme: Scheme,
    #[serde(default)]
    pub scale: Scale,
    /// Pairing id from `kinema-type`, e.g. `editorial`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pairing: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scheme {
    #[default]
    Dark,
    Light,
}

/// The modular scale the document commits to.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Scale {
    #[serde(default = "default_scale_base")]
    pub base: f64,
    #[serde(default = "default_scale_ratio")]
    pub ratio: f64,
    #[serde(default = "default_scale_steps")]
    pub steps: usize,
}

fn default_scale_base() -> f64 {
    16.0
}

fn default_scale_ratio() -> f64 {
    1.25
}

fn default_scale_steps() -> usize {
    10
}

impl Default for Scale {
    fn default() -> Self {
        Scale {
            base: default_scale_base(),
            ratio: default_scale_ratio(),
            steps: default_scale_steps(),
        }
    }
}

fn default_schema() -> String {
    SCHEMA_TAG.to_string()
}

fn default_fps() -> Fps {
    Fps::new(30, 1)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Comp {
    pub size: [u32; 2],
    /// Seconds.
    pub duration: f64,
    /// Shutter angle in degrees. 180 is the film default and 0 switches motion blur off,
    /// so a document that does not ask for it stays as sharp as it always was.
    #[serde(default)]
    pub shutter: f64,
    /// Subframe samples used when `shutter > 0`.
    #[serde(default = "default_samples")]
    pub samples: u32,
    #[serde(default)]
    pub layers: Vec<Layer>,
    /// A 2.5D camera. Absent means the comp renders exactly as it did before cameras existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<Camera>,
    /// A comp's own look, the same shape as the document look. Absent means the document look,
    /// so a comp with a landscape palette can be measured against that palette, not the accent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
}

fn default_samples() -> u32 {
    8
}

/// A camera looking down +z at the comp's flat planes.
///
/// Every field is a property, so a dolly, a focus pull or an aperture change is a keyframe.
/// Omitted fields take the defaults documented on [`Camera::resolve`]. This is a 2.5D camera:
/// layers are flat and face the lens, so it moves them in depth and parallax, not in 3D.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Camera {
    /// `[x, y, z]` in comp pixels. z is negative in front of the comp plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<Prop>,
    /// Zoom distance in pixels: the distance from the lens to the image plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focal: Option<Prop>,
    /// The depth (in comp z) that is sharp when `aperture` is above zero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus_z: Option<Prop>,
    /// Lens aperture factor for depth of field. Zero, the default, is a pinhole with no blur.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aperture: Option<Prop>,
}

/// A camera resolved at one instant, with every default filled in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraState {
    pub position: [f64; 3],
    pub focal: f64,
    pub focus_z: f64,
    pub aperture: f64,
}

/// The default zoom distance, as a multiple of the comp width. 1.2 gives a horizontal field
/// of view of about 45 degrees, which reads as a normal lens on a flat frame.
pub const CAMERA_FOCAL_PER_WIDTH: f64 = 1.2;

/// Planes at or closer than this to the lens are behind it and are not drawn.
pub const CAMERA_NEAR: f64 = 1e-6;

/// The largest blur depth of field can give a layer, in comp pixels.
pub const DOF_MAX_RADIUS: f64 = 48.0;

impl Camera {
    /// Resolve every property at `t`. Defaults: `focal` = comp width x 1.2; `position` =
    /// `[w/2, h/2, -focal]`, which looks straight at the comp plane from one focal length away
    /// so that a layer at z = 0 has scale 1; `focus_z` = 0; `aperture` = 0.
    pub fn resolve(
        &self,
        comp_size: [u32; 2],
        t: f64,
        doc: &Doc,
    ) -> Result<CameraState, EvalError> {
        let focal = match &self.focal {
            Some(p) => p.eval_f64(t, doc)?,
            None => comp_size[0] as f64 * CAMERA_FOCAL_PER_WIDTH,
        };
        let position = match &self.position {
            Some(p) => eval_vec3(p, t, doc)?,
            None => [comp_size[0] as f64 / 2.0, comp_size[1] as f64 / 2.0, -focal],
        };
        let focus_z = match &self.focus_z {
            Some(p) => p.eval_f64(t, doc)?,
            None => 0.0,
        };
        let aperture = match &self.aperture {
            Some(p) => p.eval_f64(t, doc)?.max(0.0),
            None => 0.0,
        };
        Ok(CameraState {
            position,
            focal,
            focus_z,
            aperture,
        })
    }
}

fn eval_vec3(p: &Prop, t: f64, doc: &Doc) -> Result<[f64; 3], EvalError> {
    let v = p.eval(t, doc, 0)?;
    let bad = EvalError::TypeMismatch {
        want: "triple of numbers",
    };
    let arr = v.as_array().ok_or(EvalError::TypeMismatch {
        want: "triple of numbers",
    })?;
    if arr.len() != 3 {
        return Err(bad);
    }
    let mut out = [0.0; 3];
    for (slot, x) in out.iter_mut().zip(arr) {
        *slot = x.as_f64().ok_or(EvalError::TypeMismatch {
            want: "triple of numbers",
        })?;
    }
    Ok(out)
}

impl Comp {
    pub fn duration_ticks(&self) -> i64 {
        kinema_time::seconds_to_ticks(self.duration)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayerKind {
    Solid,
    Text,
    Shape,
    Image,
    Video,
    Audio,
    Comp,
    Adjustment,
}

impl LayerKind {
    pub fn as_str(self) -> &'static str {
        match self {
            LayerKind::Solid => "solid",
            LayerKind::Text => "text",
            LayerKind::Shape => "shape",
            LayerKind::Image => "image",
            LayerKind::Video => "video",
            LayerKind::Audio => "audio",
            LayerKind::Comp => "comp",
            LayerKind::Adjustment => "adjustment",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Blend {
    #[default]
    Normal,
    Screen,
    Multiply,
    Overlay,
    Add,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Transform {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<Prop>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<Prop>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<Prop>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<[f64; 2]>,
    /// Depth in comp space, used only when the comp has a camera. Zero is the comp plane.
    /// Layers stay flat planes facing the camera: there is no per-layer rotation in depth.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z: Option<Prop>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Layer {
    pub id: String,
    pub kind: LayerKind,
    #[serde(default)]
    pub start: f64,
    #[serde(default = "default_layer_duration")]
    pub duration: f64,
    #[serde(default)]
    pub transform: Transform,
    #[serde(default = "default_opacity")]
    pub opacity: Prop,
    #[serde(default)]
    pub blend: Blend,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solid: Option<Solid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mattes: Option<Matte>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modifiers: Vec<Modifier>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Playback options for image and video layers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<crate::media::MediaOpts>,
    /// The audio of an audio layer: its role in the mix, trim, fades and file offset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<crate::media::AudioClip>,
    /// Shapes that cut this layer, combined in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub masks: Vec<crate::media::Mask>,
}

fn default_layer_duration() -> f64 {
    5.0
}

fn default_opacity() -> Prop {
    Prop::number(1.0)
}

#[derive(Debug, Clone, Serialize)]
pub struct Solid {
    pub color: Rgba,
    /// When present, it fills the layer instead of `color`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient: Option<Gradient>,
}

impl<'de> Deserialize<'de> for Solid {
    /// `color` is optional when a gradient is present: the first stop stands in for it, so a
    /// gradient-only solid reads as before. Neither a colour nor a gradient is an error.
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            #[serde(default)]
            color: Option<Rgba>,
            #[serde(default)]
            gradient: Option<Gradient>,
        }
        let raw = Raw::deserialize(d)?;
        let color = match (raw.color, raw.gradient.as_ref()) {
            (Some(c), _) => c,
            (None, Some(g)) => match g.stops.first() {
                Some(s) => s.color,
                None => {
                    return Err(serde::de::Error::custom(
                        "a solid's gradient needs at least one stop, or give the solid a color",
                    ))
                }
            },
            (None, None) => {
                return Err(serde::de::Error::custom(
                    "a solid needs a color, or a gradient to fill it",
                ))
            }
        };
        Ok(Solid {
            color,
            gradient: raw.gradient,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShapeKind {
    #[default]
    Rect,
    Ellipse,
    /// A polyline of straight segments through `points`, filled non-zero and stroked as an outline.
    /// Curves are not part of this kind: a path is points and straight edges only.
    Path,
}

/// A shape's geometry and paint, every number of it addressable.
///
/// `size`, `color` and `radius` are properties, not literals, so a circle can grow its radius
/// over time and a pill can recolour without a new layer. A literal is a constant property, so
/// a document that never animates a shape reads and writes exactly as it always did.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Shape {
    #[serde(default)]
    pub kind: ShapeKind,
    /// The layer's box, in pixels: a pair, or any property that produces one.
    pub size: Prop,
    /// The fill. Absent means the shape is not filled at all, which is how a stroke-only
    /// ring is written; `set-prop shape.color null` clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Prop>,
    /// A rect's corner radius, or a path's per-vertex rounding, in pixels.
    #[serde(default = "default_zero_prop")]
    pub radius: Prop,
    /// Painted over `color` across the shape's box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient: Option<Gradient>,
    /// An outline drawn over the fill. Absent means no outline, so a document that never
    /// strokes a shape is written exactly as before. `set-prop shape.stroke` with an object
    /// creates it; `shape.stroke.width` and its siblings are then addressable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<Stroke>,
    /// A path's vertices, `[x, y]` in pixels from the layer box's top-left, the same space as `size`.
    /// Read only by `kind: path`; a document with no path never writes it. Set it whole with
    /// `set-prop shape.points`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<[f64; 2]>,
    /// A path's curve handles, one per point or none: `[in_x, in_y, out_x, out_y]`, the tangent offsets
    /// of that point in pixels, relative to it. A segment is a cubic Bezier when either end has a
    /// handle on its side. Read only by `kind: path`; set it whole with `set-prop shape.handles`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub handles: Vec<[f64; 4]>,
    /// Whether a path's last vertex joins its first. A closed path is a ring; the fill needs it closed
    /// in spirit, but an open path that is filled is closed for the fill, as in SVG.
    #[serde(default, skip_serializing_if = "is_false")]
    pub closed: bool,
}

/// An outline centred on the shape's edge. A width of zero, the default, draws nothing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Stroke {
    /// Width in pixels, centred on the outline.
    #[serde(default = "default_zero_prop")]
    pub width: Prop,
    #[serde(default = "default_white_prop")]
    pub color: Prop,
    /// Where the drawn part of the outline starts, 0 to 1 of its length.
    #[serde(default = "default_zero_prop")]
    pub trim_start: Prop,
    /// Where the drawn part ends, 0 to 1 of its length. The outline runs clockwise from the
    /// top-left corner of a rect, or from the top of an ellipse.
    #[serde(default = "default_one_prop")]
    pub trim_end: Prop,
    /// How an open end of a trimmed outline finishes.
    #[serde(default)]
    pub cap: StrokeCap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StrokeCap {
    /// Cut square across the end of the outline.
    #[default]
    Butt,
    /// Finished with a half disc at each open end.
    Round,
}

impl Stroke {
    /// The outline width at `t`, in pixels, clamped at zero.
    pub fn width_at(&self, t: f64, doc: &Doc) -> Result<f64, EvalError> {
        Ok(self.width.eval_f64(t, doc)?.max(0.0))
    }

    /// The outline colour at `t`.
    pub fn color_at(&self, t: f64, doc: &Doc) -> Result<Rgba, EvalError> {
        self.color.eval_color(t, doc)
    }

    /// The `[start, end]` trim at `t`, each clamped to 0..=1.
    pub fn trim_at(&self, t: f64, doc: &Doc) -> Result<[f64; 2], EvalError> {
        let a = self.trim_start.eval_f64(t, doc)?.clamp(0.0, 1.0);
        let b = self.trim_end.eval_f64(t, doc)?.clamp(0.0, 1.0);
        Ok([a, b])
    }
}

fn default_zero_prop() -> Prop {
    Prop::number(0.0)
}

fn default_one_prop() -> Prop {
    Prop::number(1.0)
}

fn default_white_prop() -> Prop {
    Prop::constant(serde_json::json!("#ffffff"))
}

impl Shape {
    /// The box size at `t`, in pixels.
    pub fn size_at(&self, t: f64, doc: &Doc) -> Result<[f64; 2], EvalError> {
        self.size.eval_vec2(t, doc)
    }

    /// The fill colour at `t`, or `None` when the shape is not filled.
    pub fn fill_at(&self, t: f64, doc: &Doc) -> Result<Option<Rgba>, EvalError> {
        match &self.color {
            Some(c) => Ok(Some(c.eval_color(t, doc)?)),
            None => Ok(None),
        }
    }

    /// The corner radius, or path rounding, at `t`, clamped at zero.
    pub fn radius_at(&self, t: f64, doc: &Doc) -> Result<f64, EvalError> {
        Ok(self.radius.eval_f64(t, doc)?.max(0.0))
    }

    /// Checks a path's vertices. Only `kind: path` is checked; anything else passes.
    ///
    /// A path needs two vertices, every coordinate finite, and three when it is closed and
    /// filled, since a two-vertex closed fill encloses nothing.
    pub fn check_path(&self) -> Result<(), DocError> {
        if self.kind != ShapeKind::Path {
            return Ok(());
        }
        let n = self.points.len();
        if n < 2 {
            return Err(DocError::Invalid {
                code: "bad-path-points",
                message: format!("a path needs at least 2 points, has {n}"),
                hint: "give the path at least two [x, y] points, in pixels from the box's top-left"
                    .to_string(),
            });
        }
        if self
            .points
            .iter()
            .any(|p| !p[0].is_finite() || !p[1].is_finite())
        {
            return Err(DocError::Invalid {
                code: "bad-path-coords",
                message: "path points must be finite numbers".to_string(),
                hint: "replace the NaN or infinite coordinate with a finite pixel value"
                    .to_string(),
            });
        }
        if !self.handles.is_empty() {
            if self.handles.len() != n {
                return Err(DocError::Invalid {
                    code: "bad-path-handles",
                    message: format!("a path has {n} points but {} handles; handles must be one per point or none", self.handles.len()),
                    hint: "give every point four numbers [in_x, in_y, out_x, out_y], or clear them with set-prop shape.handles []".to_string(),
                });
            }
            if self
                .handles
                .iter()
                .any(|h| h.iter().any(|v| !v.is_finite()))
            {
                return Err(DocError::Invalid {
                    code: "bad-path-handles",
                    message: "path handle values must be finite numbers".to_string(),
                    hint: "replace the NaN or infinite handle value with a finite pixel offset"
                        .to_string(),
                });
            }
        }
        if self.closed && self.color.is_some() && n < 3 {
            return Err(DocError::Invalid {
                code: "bad-path-fill",
                message: format!("a closed filled path needs at least 3 points, has {n}"),
                hint: "add a third point, or clear the fill with set-prop shape.color null"
                    .to_string(),
            });
        }
        Ok(())
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GradientKind {
    #[default]
    Linear,
    Radial,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stop {
    /// Position along the gradient, 0 to 1.
    pub at: f64,
    pub color: Rgba,
}

/// A ramp. Stops are interpolated in linear light, and `dither` decides whether the
/// result is quantised to 8 bits with a fixed ordered pattern or left to band.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gradient {
    #[serde(default)]
    pub kind: GradientKind,
    /// Degrees for linear: 0 runs left to right, 90 runs bottom to top.
    #[serde(default)]
    pub angle: f64,
    pub stops: Vec<Stop>,
    #[serde(default)]
    pub dither: bool,
}

impl Gradient {
    /// Linear-light channels at position `t`, clamped at the ends.
    ///
    /// This is what a renderer wants: the caller quantises, so it can dither first.
    pub fn sample_linear(&self, t: f64) -> [f64; 3] {
        let t = t.clamp(0.0, 1.0);
        let Some(first) = self.stops.first() else {
            return [0.0; 3];
        };
        let mix_into = |a: Rgba, b: Rgba, u: f64| -> [f64; 3] {
            let ch = |x: u8, y: u8| {
                let x = Rgba::linear_channel(x);
                let y = Rgba::linear_channel(y);
                x + (y - x) * u
            };
            [ch(a.r, b.r), ch(a.g, b.g), ch(a.b, b.b)]
        };
        if t <= first.at {
            return to_linear(first.color);
        }
        let mut prev = first;
        for stop in self.stops.iter().skip(1) {
            if t <= stop.at {
                let span = (stop.at - prev.at).max(f64::EPSILON);
                return mix_into(prev.color, stop.color, (t - prev.at) / span);
            }
            prev = stop;
        }
        to_linear(prev.color)
    }

    /// The colour at position `t`, quantised to 8 bits and clamped at the ends.
    pub fn sample(&self, t: f64) -> Rgba {
        let lin = self.sample_linear(t);
        Rgba::from_linear(lin[0], lin[1], lin[2])
    }

    /// Where a pixel sits along the gradient, for a box in canvas pixels.
    pub fn project(&self, px: f64, py: f64, bx: f64, by: f64, bw: f64, bh: f64) -> f64 {
        self.projector(bx, by, bw, bh).at(px, py)
    }

    /// A projector precomputes the trigonometry once, so a per-pixel loop does not call
    /// `cos` two million times.
    pub fn projector(&self, bx: f64, by: f64, bw: f64, bh: f64) -> Projector {
        let a = self.angle.to_radians();
        Projector {
            cx: bx + bw / 2.0,
            cy: by + bh / 2.0,
            dx: a.cos(),
            dy: -a.sin(),
            span: (bw * a.cos()).abs() + (bh * a.sin()).abs(),
            radius: bw.min(bh) / 2.0,
            radial: matches!(self.kind, GradientKind::Radial),
        }
    }

    pub fn validate(&self) -> Option<String> {
        if self.stops.len() < 2 {
            return Some("a gradient needs at least two stops".into());
        }
        let mut last = f64::NEG_INFINITY;
        for s in &self.stops {
            if !(0.0..=1.0).contains(&s.at) {
                return Some("stop positions are between 0 and 1".into());
            }
            if s.at < last {
                return Some("stops must be ordered by position".into());
            }
            last = s.at;
        }
        None
    }
}

/// Precomputed geometry for sampling a gradient across a box.
#[derive(Debug, Clone, Copy)]
pub struct Projector {
    cx: f64,
    cy: f64,
    dx: f64,
    dy: f64,
    span: f64,
    radius: f64,
    radial: bool,
}

impl Projector {
    pub fn at(&self, px: f64, py: f64) -> f64 {
        if self.radial {
            if self.radius <= 0.0 {
                return 0.0;
            }
            return (((px - self.cx).powi(2) + (py - self.cy).powi(2)).sqrt() / self.radius)
                .clamp(0.0, 1.0);
        }
        if self.span <= f64::EPSILON {
            return 0.0;
        }
        (0.5 + ((px - self.cx) * self.dx + (py - self.cy) * self.dy) / self.span).clamp(0.0, 1.0)
    }
}

fn to_linear(c: Rgba) -> [f64; 3] {
    [
        Rgba::linear_channel(c.r),
        Rgba::linear_channel(c.g),
        Rgba::linear_channel(c.b),
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Text {
    /// Lines are separated by `\n`; there is no automatic wrapping yet.
    pub string: String,
    pub size: f64,
    #[serde(default = "default_font")]
    pub font: String,
    pub color: Rgba,
    #[serde(default = "default_weight")]
    pub weight: u16,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub tracking: f64,
    #[serde(default)]
    pub align: Align,
    /// Multiple of the type size between baselines. Ignored for a single line.
    #[serde(default = "default_line_height")]
    pub line_height: f64,
    /// Optional staggered entrance, applied per glyph.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anim: Option<TextAnim>,
}

/// What a staggered entrance does to each unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnimKind {
    /// Fade in place.
    Reveal,
    /// Fade while rising into place.
    Rise,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AnimUnit {
    #[default]
    Char,
    Word,
    Line,
}

/// A staggered entrance, evaluated per glyph against the layer's own clock.
///
/// `stagger` is the delay between units and `duration` the length of one unit's
/// entrance, both in seconds of local time, so the animation travels with the layer
/// rather than with the comp.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextAnim {
    #[serde(rename = "type")]
    pub kind: AnimKind,
    #[serde(default = "default_anim_stagger")]
    pub stagger: f64,
    #[serde(default = "default_anim_duration")]
    pub duration: f64,
    #[serde(default)]
    pub unit: AnimUnit,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ease: Option<String>,
    /// Pixels travelled by `rise`; ignored by `reveal`.
    #[serde(default = "default_rise_distance")]
    pub distance: f64,
}

fn default_anim_stagger() -> f64 {
    0.035
}

fn default_anim_duration() -> f64 {
    0.45
}

fn default_rise_distance() -> f64 {
    24.0
}

impl TextAnim {
    fn unit_index(&self, char_index: usize, word_index: usize, line_index: usize) -> usize {
        match self.unit {
            AnimUnit::Char => char_index,
            AnimUnit::Word => word_index,
            AnimUnit::Line => line_index,
        }
    }

    /// `(alpha multiplier, vertical offset in pixels)` for one unit at local time `t`.
    pub fn at(&self, t: f64, unit_index: usize) -> (f64, f64) {
        let start = unit_index as f64 * self.stagger.max(0.0);
        let u = if self.duration <= 0.0 {
            1.0
        } else {
            (t - start) / self.duration
        };
        let e = crate::prop::Ease::parse(self.ease.as_deref()).apply(u);
        match self.kind {
            AnimKind::Reveal => (e, 0.0),
            AnimKind::Rise => (e, -self.distance * (1.0 - e)),
        }
    }

    /// `(alpha, dy)` for a specific glyph.
    pub fn at_glyph(
        &self,
        t: f64,
        char_index: usize,
        word_index: usize,
        line_index: usize,
    ) -> (f64, f64) {
        self.at(t, self.unit_index(char_index, word_index, line_index))
    }

    /// How long the whole entrance takes for `units` units.
    pub fn total(&self, units: usize) -> f64 {
        units.saturating_sub(1) as f64 * self.stagger.max(0.0) + self.duration.max(0.0)
    }
}

fn default_line_height() -> f64 {
    1.2
}

fn default_font() -> String {
    kinema_text::DEFAULT_FAMILY.to_string()
}

fn default_weight() -> u16 {
    400
}

impl Text {
    pub fn lines(&self) -> Vec<&str> {
        self.string.split('\n').collect()
    }

    /// Advance width of one line in pixels, from the real face's glyph advances plus
    /// tracking.
    pub fn line_width(&self, line: &str) -> f64 {
        kinema_text::line_width(
            &self.font,
            self.weight,
            self.italic,
            line,
            self.size as f32,
            self.tracking as f32,
        ) as f64
    }

    /// `[width, height]` of the block. Height is the face's own ascent plus descent for one
    /// line, plus the leading between further lines — so a box is as tall as its ink, not as
    /// tall as the em square.
    pub fn metrics(&self) -> [f64; 2] {
        let (w, h) = kinema_text::measure(
            &self.string,
            &self.font,
            self.weight,
            self.italic,
            self.size as f32,
            self.tracking as f32,
            self.line_height as f32,
        );
        [w as f64, h as f64]
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Matte {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub luma: Option<String>,
}

/// A modifier is `{"type": "glow", ...}`: the type plus free parameters.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Modifier {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(flatten)]
    pub params: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Asset {
    pub id: String,
    pub kind: String,
    pub path: String,
    /// blake3 of the file, so a swapped asset cannot hide behind the same path.
    #[serde(default)]
    pub digest: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub licence: Option<Licence>,
    /// What the file is, read when the asset was recorded. Absent for an asset added by
    /// an older build or a kind this build cannot read, so nothing has to pretend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<MediaInfo>,
    /// Set when `kind` is `compose`: a composition baked to a PNG sequence under `path`
    /// (the bake directory). Absent for every other kind, so older docs are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compose: Option<ComposeAsset>,
    /// The asset's quality tier: `hero` (close-up, full detail), `mid`, or `background` (seen small
    /// or far). Budgets (triangles, texture size) and the ASSET-TIER frame-share check read it.
    /// Absent for an untiered asset, so older docs are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
}

/// The asset tiers, best first.
pub const ASSET_TIERS: [&str; 3] = ["hero", "mid", "background"];

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

/// A composition baked to a content-addressed PNG frame sequence with alpha. A layer
/// samples it like a video clip: frame = clamp(round(source_seconds * fps), 0, frames + 2 * handles - 1).
///
/// Digests make a bake checkable without rendering: `source_digest` and `props_digest` come
/// from `kc info`, and `manifest_digest` is the blake3 of the bake's `manifest.json`, so a
/// re-bake or a hand-edited frame set is detected before a frame is drawn from it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComposeAsset {
    /// The entry module, relative to the project folder.
    pub entry: String,
    /// The composition id inside the entry.
    pub comp: String,
    /// The props the composition was rendered with.
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub props: serde_json::Map<String, serde_json::Value>,
    pub fps: f64,
    pub frames: u32,
    /// Frames rendered before the first and after the last composition frame (`kc render --handles`).
    /// The file set holds `frames + 2 * handles` frames: file 0 is the composition frame -handles.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub handles: u32,
    pub width: u32,
    pub height: u32,
    /// The bake directory, relative to the project folder.
    pub bake_dir: String,
    #[serde(default)]
    pub source_digest: String,
    #[serde(default)]
    pub props_digest: String,
    #[serde(default)]
    pub manifest_digest: String,
    /// The blake3 of the bake's text-manifest.json: the type drawn on the sampled frames. Empty
    /// for a bake made before text was recorded, which `kin check` reads as "text unknown".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text_manifest_digest: String,
}

/// The facts about a media file that can be read without decoding it all.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MediaInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// Seconds. Present for audio and video, not for a still.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_s: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channels: Option<u16>,
}

/// Licence is data, never a guess. `unknown` blocks a release render.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Licence {
    pub spdx: String,
    pub source_url: String,
    pub author: String,
    pub retrieved_at: String,
    #[serde(default)]
    pub attribution_required: bool,
    #[serde(default)]
    pub commercial_ok: bool,
    #[serde(default)]
    pub derivatives_ok: bool,
    #[serde(default)]
    pub share_alike: bool,
    #[serde(default)]
    pub model_release: bool,
    /// The credit text the licence asks for, when it differs from the default line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit: Option<String>,
}

impl Licence {
    /// The exact line that must appear in credits, when one is required.
    pub fn credit_line(&self, asset: &Asset) -> Option<String> {
        if !self.attribution_required {
            return None;
        }
        if let Some(text) = self
            .credit
            .as_ref()
            .map(|c| c.trim())
            .filter(|c| !c.is_empty())
        {
            return Some(text.to_string());
        }
        Some(format!(
            "\"{}\" by {} — {} ({})",
            asset.id, self.author, self.spdx, self.source_url
        ))
    }

    pub fn is_known(&self) -> bool {
        !self.spdx.eq_ignore_ascii_case("unknown") && !self.spdx.trim().is_empty()
    }
}

/// A layer resolved at one instant.
#[derive(Debug, Clone, Serialize)]
pub struct EvaluatedLayer {
    pub id: String,
    pub kind: &'static str,
    pub visible: bool,
    pub opacity: f64,
    pub position: [f64; 2],
    pub scale: [f64; 2],
    pub rotation: f64,
    /// `[x, y, w, h]`, top-left origin.
    pub bbox: [f64; 4],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// Camera-relative depth `layer z - camera z`, present only when the comp has a camera.
    /// At or below [`CAMERA_NEAR`] the layer is behind the lens and is not drawn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera_depth: Option<f64>,
}

/// Position, scale and camera-relative depth of a projected layer.
type Projected = ([f64; 2], [f64; 2], Option<f64>);

/// Project a layer's position and scale through the comp's camera.
///
/// The image plane sits one focal length in front of the lens and is centred on the comp.
/// A point at depth `d` lands at `centre + (P - camera_xy) * focal / d`, and its scale is
/// multiplied by `focal / d`. A layer at the comp plane with the default camera has scale 1 and
/// does not move, so a comp with a camera at its defaults reads like one without.
fn project(
    doc: &Doc,
    c: &Comp,
    layer: &Layer,
    t: f64,
    position: [f64; 2],
    scale: [f64; 2],
) -> Result<Projected, EvalError> {
    let Some(cam) = &c.camera else {
        return Ok((position, scale, None));
    };
    let z = match &layer.transform.z {
        Some(p) => p.eval_f64(t, doc)?,
        None => 0.0,
    };
    let cs = cam.resolve(c.size, t, doc)?;
    let d = z - cs.position[2];
    let s = if d > CAMERA_NEAR { cs.focal / d } else { 0.0 };
    let centre = [c.size[0] as f64 / 2.0, c.size[1] as f64 / 2.0];
    let cam_xy = [cs.position[0], cs.position[1]];
    let projected = if s == 1.0 {
        // Same arithmetic as the general case with s = 1, written so that a layer at the
        // plane of an untouched camera keeps its exact position.
        [
            position[0] + (centre[0] - cam_xy[0]),
            position[1] + (centre[1] - cam_xy[1]),
        ]
    } else {
        [
            centre[0] + (position[0] - cam_xy[0]) * s,
            centre[1] + (position[1] - cam_xy[1]) * s,
        ]
    };
    Ok((projected, [scale[0] * s, scale[1] * s], Some(d)))
}

impl Doc {
    pub fn empty() -> Self {
        Doc {
            schema: SCHEMA_TAG.to_string(),
            version: 0,
            fps: Fps::new(30, 1),
            comps: BTreeMap::new(),
            assets: BTreeMap::new(),
            instances: BTreeMap::new(),
            story: None,
            look: Some(Look {
                accent: Rgba::opaque(0x4c, 0x8f, 0xff),
                scheme: Scheme::Dark,
                scale: Scale::default(),
                pairing: Some("editorial".into()),
            }),
        }
    }

    /// The project `kin new` writes: one comp, three layers, nothing exotic.
    pub fn starter() -> Self {
        let mut comps = BTreeMap::new();
        let layers = vec![
            Layer {
                id: "bg".into(),
                kind: LayerKind::Solid,
                start: 0.0,
                duration: 5.0,
                transform: Transform::default(),
                opacity: Prop::number(1.0),
                blend: Blend::Normal,
                solid: Some(Solid {
                    color: Rgba::opaque(0x0b, 0x0d, 0x12),
                    gradient: None,
                }),
                text: None,
                shape: None,
                mattes: None,
                modifiers: vec![],
                source: None,
                media: None,
                audio: None,
                masks: Vec::new(),
            },
            Layer {
                id: "accent".into(),
                kind: LayerKind::Shape,
                // Entrances are staggered by three frames so the eye can follow.
                start: 0.1,
                duration: 4.9,
                transform: Transform {
                    // The rule rides with the title, 8 px below its baseline.
                    position: Some(Prop::keyframed(
                        vec![
                            crate::Keyframe {
                                t: 0.0,
                                v: serde_json::json!([960.0, 760.0]),
                            },
                            crate::Keyframe {
                                t: 0.6,
                                v: serde_json::json!([960.0, 660.0]),
                            },
                        ],
                        Some("bezier(.2,.9,.1,1)".into()),
                    )),
                    scale: None,
                    rotation: None,
                    anchor: None,
                    z: None,
                },
                opacity: Prop::number(1.0),
                blend: Blend::Normal,
                solid: None,
                text: None,
                shape: Some(Shape {
                    kind: ShapeKind::Rect,
                    size: Prop::constant(serde_json::json!([420.0, 8.0])),
                    color: Some(Prop::constant(serde_json::json!(Rgba::opaque(
                        0x4c, 0x8f, 0xff
                    )
                    .to_hex()))),
                    radius: Prop::number(4.0),
                    gradient: None,
                    stroke: None,
                    points: Vec::new(),
                    handles: Vec::new(),
                    closed: false,
                }),
                mattes: None,
                modifiers: vec![],
                source: None,
                media: None,
                audio: None,
                masks: Vec::new(),
            },
            Layer {
                id: "title".into(),
                kind: LayerKind::Text,
                start: 0.2,
                duration: 4.8,
                transform: Transform {
                    position: Some(Prop::keyframed(
                        vec![
                            crate::Keyframe {
                                t: 0.0,
                                v: serde_json::json!([960.0, 700.0]),
                            },
                            crate::Keyframe {
                                t: 0.6,
                                v: serde_json::json!([960.0, 600.0]),
                            },
                        ],
                        Some("bezier(.2,.9,.1,1)".into()),
                    )),
                    scale: None,
                    rotation: None,
                    anchor: None,
                    z: None,
                },
                opacity: Prop::number(1.0),
                blend: Blend::Normal,
                solid: None,
                text: Some(Text {
                    string: "HELLO KINEMA".into(),
                    size: 96.0,
                    font: kinema_text::DEFAULT_FAMILY.into(),
                    color: Rgba::opaque(0xf4, 0xf6, 0xfa),
                    weight: 700,
                    italic: false,
                    tracking: 0.0,
                    align: Align::Center,
                    line_height: default_line_height(),
                    // The letters resolve left to right, which is the one entrance that
                    // never looks like a template.
                    anim: Some(TextAnim {
                        kind: AnimKind::Reveal,
                        stagger: 0.03,
                        duration: 0.4,
                        unit: AnimUnit::Char,
                        ease: Some("bezier(.2,.9,.1,1)".into()),
                        distance: 24.0,
                    }),
                }),
                shape: None,
                mattes: None,
                modifiers: vec![],
                source: None,
                media: None,
                audio: None,
                masks: Vec::new(),
            },
        ];
        comps.insert(
            "main".into(),
            Comp {
                size: [1920, 1080],
                duration: 5.0,
                // The title crosses 100 px in 18 frames, so it needs a shutter to not
                // strobe. 180 degrees is the film default.
                shutter: 180.0,
                samples: default_samples(),
                layers,
                camera: None,
                look: None,
            },
        );
        Doc {
            comps,
            ..Doc::empty()
        }
    }

    pub fn parse(src: &str) -> Result<Self, DocError> {
        Ok(serde_json::from_str(src)?)
    }

    pub fn to_pretty(&self) -> Result<String, DocError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn comp(&self, id: &str) -> Result<&Comp, DocError> {
        self.comps.get(id).ok_or_else(|| DocError::NotFound {
            path: format!("comp:{id}"),
            hint: format!(
                "known comps: {}",
                self.comps.keys().cloned().collect::<Vec<_>>().join(", ")
            ),
        })
    }

    pub fn layer(&self, comp: &str, id: &str) -> Result<&Layer, DocError> {
        self.comp(comp)?
            .layers
            .iter()
            .find(|l| l.id == id)
            .ok_or_else(|| DocError::NotFound {
                path: format!("comp:{comp}/layer:{id}"),
                hint: "run `kin probe` to list layer ids".to_string(),
            })
    }

    pub fn frame_count(&self, comp: &str) -> Result<u32, DocError> {
        Ok(self.fps.duration_frames(self.comp(comp)?.duration_ticks()))
    }

    /// Read any value by kinema path, used by `link` properties and by `probe`.
    pub fn value_at(&self, path: &str) -> Result<Value, DocError> {
        let ptr = pointer_for(self, path)?;
        let v = serde_json::to_value(self)?;
        v.pointer(&ptr).cloned().ok_or_else(|| DocError::NotFound {
            path: path.to_string(),
            hint: "check the path shape: comp:main/layer:title/transform.position".to_string(),
        })
    }

    /// Resolve one layer at a time in seconds.
    pub fn eval_layer(
        &self,
        comp: &str,
        layer: &Layer,
        t: f64,
    ) -> Result<EvaluatedLayer, EvalError> {
        let c = self.comp(comp).map_err(|_| EvalError::Empty)?;
        let start = layer.start;
        let end = layer.start + layer.duration;
        let visible = t >= start && t < end;
        let opacity = layer
            .opacity
            .eval_f64(t, self)
            .unwrap_or(1.0)
            .clamp(0.0, 1.0);
        let position = match &layer.transform.position {
            Some(p) => p.eval_vec2(t, self)?,
            None => [c.size[0] as f64 / 2.0, c.size[1] as f64 / 2.0],
        };
        let scale = match &layer.transform.scale {
            Some(p) => p.eval_vec2(t, self)?,
            None => [1.0, 1.0],
        };
        let rotation = match &layer.transform.rotation {
            Some(p) => p.eval_f64(t, self)?,
            None => 0.0,
        };
        let mut size = [0.0f64, 0.0f64];
        let mut text = None;
        let mut font = None;
        match layer.kind {
            LayerKind::Text => {
                if let Some(txt) = &layer.text {
                    size = txt.metrics();
                    text = Some(txt.string.clone());
                    font = Some(txt.font.clone());
                }
            }
            LayerKind::Shape => {
                if let Some(s) = &layer.shape {
                    // A shape's box is a property, so a circle that grows carries its bbox
                    // with it: masks, modifiers and mattes all read this size.
                    size = s.size_at(t, self)?;
                }
            }
            LayerKind::Solid | LayerKind::Adjustment | LayerKind::Image | LayerKind::Video => {
                // These cover the frame unless a transform says otherwise: an adjustment with
                // no size would grade nothing.
                size = [c.size[0] as f64, c.size[1] as f64];
            }
            LayerKind::Comp => {
                // A nested comp takes its own frame size, so its bbox is that size.
                let inner = layer
                    .source
                    .as_ref()
                    .and_then(|s| self.comps.get(s))
                    .unwrap_or(c);
                size = [inner.size[0] as f64, inner.size[1] as f64];
            }
            _ => {}
        }
        // With a camera, the layer's position and scale are the projected ones, so every
        // later step (bbox, masks, mattes, modifiers) sees the layer where the lens puts it.
        let (position, scale, camera_depth) = project(self, c, layer, t, position, scale)?;
        let w = size[0] * scale[0].abs();
        let h = size[1] * scale[1].abs();
        Ok(EvaluatedLayer {
            id: layer.id.clone(),
            kind: layer.kind.as_str(),
            visible,
            opacity,
            position,
            scale,
            rotation,
            bbox: [position[0] - w / 2.0, position[1] - h / 2.0, w, h],
            text,
            font,
            camera_depth,
        })
    }

    /// Every layer in paint order at `t`.
    pub fn eval_comp(&self, comp: &str, t: f64) -> Result<Vec<EvaluatedLayer>, DocError> {
        let c = self.comp(comp)?;
        let mut out = Vec::with_capacity(c.layers.len());
        for l in &c.layers {
            out.push(self.eval_layer(comp, l, t).map_err(DocError::Eval)?);
        }
        Ok(out)
    }

    /// The blur radius, in comp pixels, that depth of field gives one layer at `t`.
    ///
    /// The circle of confusion is `aperture x focal x |1/d_focus - 1/d|`, where `d` is the
    /// layer's camera-relative depth and `d_focus` the depth of the focus plane. A layer on the
    /// focus plane is sharp; the blur grows as it moves away from it, and is capped at
    /// [`DOF_MAX_RADIUS`]. Zero aperture, no camera, or a layer behind the lens gives zero. A
    /// focus plane at or behind the lens leaves every layer at the cap.
    pub fn depth_of_field_radius(
        &self,
        comp: &str,
        ev: &EvaluatedLayer,
        t: f64,
    ) -> Result<f64, EvalError> {
        let Some(d) = ev.camera_depth else {
            return Ok(0.0);
        };
        let c = self.comp(comp).map_err(|_| EvalError::Empty)?;
        let Some(cam) = &c.camera else {
            return Ok(0.0);
        };
        if d <= CAMERA_NEAR {
            return Ok(0.0);
        }
        let cs = cam.resolve(c.size, t, self)?;
        if cs.aperture <= 0.0 {
            return Ok(0.0);
        }
        let d_focus = cs.focus_z - cs.position[2];
        if d_focus <= CAMERA_NEAR {
            return Ok(DOF_MAX_RADIUS);
        }
        let coc = cs.aperture * cs.focal * (1.0 / d_focus - 1.0 / d).abs();
        Ok(coc.min(DOF_MAX_RADIUS))
    }

    /// The layers of a comp in the order they are painted at `t`.
    ///
    /// Without a camera this is the layer order, unchanged. With a camera it is far to near by
    /// camera-relative depth, and the sort is stable, so layers at equal depth keep their order.
    pub fn paint_order(&self, comp: &str, t: f64) -> Result<Vec<&Layer>, EvalError> {
        let c = self.comp(comp).map_err(|_| EvalError::Empty)?;
        let mut layers: Vec<&Layer> = c.layers.iter().collect();
        let Some(cam) = &c.camera else {
            return Ok(layers);
        };
        let cam_z = cam.resolve(c.size, t, self)?.position[2];
        let mut keyed = Vec::with_capacity(layers.len());
        for l in layers.drain(..) {
            let z = match &l.transform.z {
                Some(p) => p.eval_f64(t, self)?,
                None => 0.0,
            };
            keyed.push((z - cam_z, l));
        }
        keyed.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        Ok(keyed.into_iter().map(|(_, l)| l).collect())
    }

    pub fn frame_time(&self, frame: u32) -> f64 {
        kinema_time::ticks_to_seconds(self.fps.frame_to_ticks(frame))
    }

    /// Structural problems that would make a render lie about itself.
    pub fn validate(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (id, a) in &self.assets {
            if a.kind == "compose" {
                match &a.compose {
                    None => out.push(format!(
                        "compose asset `{id}` has no compose block (entry, comp, fps, frames)"
                    )),
                    Some(c)
                        if !(c.fps > 0.0 && c.fps.is_finite())
                            || c.frames == 0
                            || c.width == 0
                            || c.height == 0 =>
                    {
                        out.push(format!(
                            "compose asset `{id}` needs fps > 0, frames > 0 and a size"
                        ));
                    }
                    Some(_) => {}
                }
            } else if a.compose.is_some() {
                out.push(format!(
                    "asset `{id}` has a compose block but kind `{}`",
                    a.kind
                ));
            }
        }
        if self.fps.0.num <= 0 || self.fps.0.den <= 0 {
            out.push("fps must be positive".into());
        }
        if self.comps.is_empty() {
            out.push("document has no comps".into());
        }
        for (id, c) in &self.comps {
            if c.size[0] == 0 || c.size[1] == 0 {
                out.push(format!("comp `{id}` has a zero dimension"));
            }
            if c.duration <= 0.0 {
                out.push(format!("comp `{id}` has no duration"));
            }
            if let Some(look) = &self.look {
                if look.scale.base <= 0.0 {
                    out.push("look scale base must be positive".into());
                }
                if look.scale.ratio <= 1.0 {
                    out.push(
                        "look scale ratio must be above 1, or the scale runs backwards".into(),
                    );
                }
                if !(2..=16).contains(&look.scale.steps) {
                    out.push("look scale steps must be between 2 and 16".into());
                }
            }
            if let Some(look) = &c.look {
                if look.scale.base <= 0.0
                    || look.scale.ratio <= 1.0
                    || !(2..=16).contains(&look.scale.steps)
                {
                    out.push(format!("comp `{id}` has a look with an invalid type scale (base > 0, ratio > 1, steps 2 to 16)"));
                }
            }
            let mut seen = std::collections::BTreeSet::new();
            for l in &c.layers {
                if !seen.insert(l.id.clone()) {
                    out.push(format!("comp `{id}` has duplicate layer id `{}`", l.id));
                }
                // A transform value of the wrong shape would only fail at render: name it here.
                for (leaf, prop) in [
                    ("transform.position", &l.transform.position),
                    ("transform.scale", &l.transform.scale),
                    ("transform.rotation", &l.transform.rotation),
                    ("transform.z", &l.transform.z),
                ] {
                    let (Some(p), Some(shape)) = (prop, crate::prop::transform_shape(leaf)) else {
                        continue;
                    };
                    if let Some(bad) = p.shape_mismatch(shape) {
                        out.push(format!(
                            "comp `{id}` layer `{}`: `{leaf}` must be {}, got {bad}",
                            l.id,
                            shape.describe()
                        ));
                    }
                }
                if l.duration <= 0.0 {
                    out.push(format!("layer `{}` has no duration", l.id));
                }
                if l.kind == LayerKind::Text && l.text.is_none() {
                    out.push(format!("text layer `{}` has no text block", l.id));
                }
                if l.kind == LayerKind::Shape && l.shape.is_none() {
                    out.push(format!("shape layer `{}` has no shape block", l.id));
                }
                if let Some(s) = &l.shape {
                    if let Err(e) = s.check_path() {
                        out.push(format!("layer `{}` path: {e}", l.id));
                    }
                }
                if l.kind == LayerKind::Comp {
                    match &l.source {
                        None => out.push(format!("comp layer `{}` has no source comp", l.id)),
                        Some(src) if src == id => {
                            out.push(format!("comp layer `{}` contains its own comp", l.id))
                        }
                        Some(src) if !self.comps.contains_key(src) => out.push(format!(
                            "comp layer `{}` points at `{src}`, which is not a comp",
                            l.id
                        )),
                        Some(_) => {}
                    }
                }
                if matches!(
                    l.kind,
                    LayerKind::Image | LayerKind::Video | LayerKind::Audio
                ) {
                    let want = match l.kind {
                        LayerKind::Image => "image",
                        LayerKind::Video => "video",
                        _ => "audio",
                    };
                    match l.source.as_ref().map(|s| (s, self.assets.get(s))) {
                        None => out.push(format!("{want} layer `{}` has no source asset", l.id)),
                        Some((s, None)) => out.push(format!(
                            "{want} layer `{}` points at `{s}`, which is not an asset",
                            l.id
                        )),
                        Some((s, Some(a)))
                            if a.kind != want && !(want == "video" && a.kind == "compose") =>
                        {
                            out.push(format!(
                                "{want} layer `{}` points at `{s}`, which is a {} asset",
                                l.id, a.kind
                            ))
                        }
                        Some(_) => {}
                    }
                }
                if l.kind == LayerKind::Audio && l.audio.is_none() {
                    out.push(format!(
                        "audio layer `{}` has no audio block, so the mix does not know its role",
                        l.id
                    ));
                }
                if l.kind != LayerKind::Audio && l.audio.is_some() {
                    out.push(format!(
                        "layer `{}` has an audio block but is not an audio layer",
                        l.id
                    ));
                }
                if let Some(m) = &l.media {
                    if !matches!(l.kind, LayerKind::Image | LayerKind::Video) {
                        out.push(format!(
                            "layer `{}` has media options but is not an image or video layer",
                            l.id
                        ));
                    }
                    if !m.speed.is_finite() || m.speed <= 0.0 {
                        out.push(format!("layer `{}` media speed must be positive", l.id));
                    }
                }
                let mut mask_ids = std::collections::BTreeSet::new();
                for m in &l.masks {
                    if !mask_ids.insert(m.id.clone()) {
                        out.push(format!("layer `{}` has two masks named `{}`", l.id, m.id));
                    }
                    if let Some(why) = m.validate() {
                        out.push(format!("layer `{}` mask `{}`: {why}", l.id, m.id));
                    }
                }
                if let Some(g) = l.solid.as_ref().and_then(|s| s.gradient.as_ref()) {
                    if let Some(e) = g.validate() {
                        out.push(format!("layer `{}` solid gradient: {e}", l.id));
                    }
                }
                if let Some(g) = l.shape.as_ref().and_then(|s| s.gradient.as_ref()) {
                    if let Some(e) = g.validate() {
                        out.push(format!("layer `{}` shape gradient: {e}", l.id));
                    }
                }
                if let Some(m) = &l.mattes {
                    if m.alpha.is_some() && m.luma.is_some() {
                        out.push(format!(
                            "layer `{}` declares both an alpha and a luma matte",
                            l.id
                        ));
                    }
                    for src in [m.alpha.as_ref(), m.luma.as_ref()].into_iter().flatten() {
                        if src == &l.id {
                            out.push(format!("layer `{}` mattes itself", l.id));
                        } else if !c.layers.iter().any(|o| &o.id == src) {
                            out.push(format!(
                                "layer `{}` mattes `{src}`, which is not in comp `{id}`",
                                l.id
                            ));
                        }
                    }
                }
            }
        }
        for (iid, inst) in &self.instances {
            match self.comps.get(&inst.comp) {
                None => out.push(format!(
                    "instance `{iid}` names comp `{}`, which does not exist",
                    inst.comp
                )),
                Some(c) => {
                    for lid in &inst.layers {
                        if !c.layers.iter().any(|l| &l.id == lid) {
                            out.push(format!(
                                "instance `{iid}` says it made layer `{lid}`, which is no longer in comp `{}`",
                                inst.comp
                            ));
                        }
                    }
                }
            }
        }
        out
    }

    pub fn ticks_per_second(&self) -> i64 {
        TICKS_PER_SECOND
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_solid_with_a_gradient_needs_no_color_and_a_bare_solid_does_not_read() {
        let gradient_only: Solid = serde_json::from_value(json!({
            "gradient": {"kind": "linear", "angle": 90, "stops": [
                {"at": 0, "color": "#0a0e18"}, {"at": 1, "color": "#1b2a4a"}
            ]}
        }))
        .expect("a gradient fills the solid without a colour");
        assert_eq!(
            gradient_only.color,
            Rgba::parse("#0a0e18").unwrap(),
            "the first stop stands in"
        );
        assert!(gradient_only.gradient.is_some());

        // A solid that has a colour serializes exactly as before: colour first, gradient only when set.
        let plain: Solid = serde_json::from_value(json!({"color": "#ff0055"})).unwrap();
        assert_eq!(
            serde_json::to_value(&plain).unwrap(),
            json!({"color": "#ff0055"})
        );

        let neither = serde_json::from_value::<Solid>(json!({}))
            .unwrap_err()
            .to_string();
        assert!(neither.contains("needs a color"), "{neither}");
    }

    #[test]
    fn a_comp_layer_needs_a_real_source() {
        let mut doc = Doc::starter();
        let c = doc.comps.get_mut("main").unwrap();
        let mut l = c.layers[0].clone();
        l.id = "nested".into();
        l.kind = LayerKind::Comp;
        l.source = Some("nope".into());
        c.layers.push(l);
        let problems = doc.validate();
        assert!(
            problems.iter().any(|p| p.contains("nope")),
            "a comp layer pointing nowhere must be reported: {problems:?}"
        );
    }

    #[test]
    fn starter_round_trips() {
        let doc = Doc::starter();
        let json = doc.to_pretty().unwrap();
        let back = Doc::parse(&json).unwrap();
        assert_eq!(back.comps["main"].layers.len(), 3);
        assert!(back.validate().is_empty(), "{:?}", back.validate());
    }

    #[test]
    fn text_metrics_scale_with_size() {
        let mut t = Text {
            string: "HELLO".into(),
            size: 70.0,
            font: "Lato".into(),
            color: Rgba::WHITE,
            weight: 400,
            italic: false,
            tracking: 0.0,
            align: Align::Center,
            line_height: 1.2,
            anim: None,
        };
        let small = t.metrics();
        t.size = 140.0;
        let large = t.metrics();
        assert!((large[0] / small[0] - 2.0).abs() < 1e-3);
        assert!((large[1] / small[1] - 2.0).abs() < 1e-3);
    }

    #[test]
    fn multiline_metrics_stack_lines() {
        let mut t = Text {
            string: "ONE\nTWO TWO".into(),
            size: 50.0,
            font: "Lato".into(),
            color: Rgba::WHITE,
            weight: 400,
            italic: false,
            tracking: 0.0,
            align: Align::Left,
            line_height: 1.5,
            anim: None,
        };
        let two = t.metrics();
        assert_eq!(t.lines().len(), 2);
        // The widest line sets the block width.
        assert!((two[0] - t.line_width("TWO TWO")).abs() < 1e-3);
        // The second line sits one leading (50 x 1.5) below the first.
        t.string = "ONE".into();
        let one = t.metrics();
        assert!(
            (two[1] - one[1] - 75.0).abs() < 1e-3,
            "{} {}",
            two[1],
            one[1]
        );
        assert!(
            (one[1] - t.size * 1.2).abs() < t.size * 0.25,
            "a line is about its em box tall"
        );
    }

    fn bw_gradient() -> Gradient {
        Gradient {
            kind: GradientKind::Linear,
            angle: 0.0,
            stops: vec![
                Stop {
                    at: 0.0,
                    color: Rgba::BLACK,
                },
                Stop {
                    at: 1.0,
                    color: Rgba::WHITE,
                },
            ],
            dither: false,
        }
    }

    #[test]
    fn a_gradient_mixes_in_linear_light_and_clamps() {
        let g = bw_gradient();
        assert_eq!(g.sample(-1.0), Rgba::BLACK);
        assert_eq!(g.sample(2.0), Rgba::WHITE);
        let mid = g.sample(0.5);
        // Half way in linear light is sRGB ~188, not 128: mixing gamma-encoded values is the
        // mistake that makes black-to-white go grey.
        assert!(mid.r > 170 && mid.r < 200, "mid was {}", mid.r);
        let lin = g.sample_linear(0.5);
        assert!(
            (lin[0] - 0.5).abs() < 0.01,
            "linear mid is 0.5, got {}",
            lin[0]
        );
    }

    #[test]
    fn gradients_reject_stops_that_cannot_be_drawn() {
        let mut g = bw_gradient();
        g.stops.truncate(1);
        assert!(g.validate().is_some());
        let mut g = bw_gradient();
        g.stops[0].at = 0.6;
        g.stops[1].at = 0.2;
        assert!(g.validate().unwrap().contains("ordered"));
        let mut g = bw_gradient();
        g.stops[1].at = 1.4;
        assert!(g.validate().unwrap().contains("between 0 and 1"));
        assert!(bw_gradient().validate().is_none());
    }

    #[test]
    fn a_gradient_projects_across_its_box_in_the_stated_direction() {
        let g = bw_gradient();
        let left = g.project(0.0, 50.0, 0.0, 0.0, 100.0, 100.0);
        let right = g.project(100.0, 50.0, 0.0, 0.0, 100.0, 100.0);
        assert!(left < 0.05 && right > 0.95, "{left} {right}");
        // 90 degrees runs upwards, and y grows downwards, so the bottom is the start.
        let up = Gradient {
            angle: 90.0,
            ..g.clone()
        };
        assert!(up.project(50.0, 100.0, 0.0, 0.0, 100.0, 100.0) < 0.05);
        assert!(up.project(50.0, 0.0, 0.0, 0.0, 100.0, 100.0) > 0.95);
    }

    #[test]
    fn visibility_follows_the_window() {
        let doc = Doc::starter();
        let layer = doc.layer("main", "title").unwrap();
        // The starter staggers entrances, so the window is [start, start + duration).
        assert!(
            !doc.eval_layer("main", layer, layer.start - 0.01)
                .unwrap()
                .visible
        );
        assert!(doc.eval_layer("main", layer, layer.start).unwrap().visible);
        assert!(
            !doc.eval_layer("main", layer, layer.start + layer.duration)
                .unwrap()
                .visible
        );
    }

    #[test]
    fn keyframed_position_animates() {
        let doc = Doc::starter();
        let layer = doc.layer("main", "title").unwrap();
        let a = doc.eval_layer("main", layer, 0.0).unwrap().position[1];
        let b = doc.eval_layer("main", layer, 0.6).unwrap().position[1];
        assert!(b < a, "title should rise: {a} -> {b}");
    }

    #[test]
    fn duplicate_layer_ids_are_reported() {
        let mut doc = Doc::starter();
        let mut clone = doc.comps["main"].layers[2].clone();
        clone.id = "title".into();
        doc.comps.get_mut("main").unwrap().layers.push(clone);
        assert!(doc
            .validate()
            .iter()
            .any(|m| m.contains("duplicate layer id")));
    }

    #[test]
    fn licence_credit_lines() {
        let asset = Asset {
            tier: None,
            id: "whoosh".into(),
            kind: "sfx".into(),
            path: "assets/whoosh.wav".into(),
            digest: "00".into(),
            licence: None,
            compose: None,
            media: None,
        };
        let lic = Licence {
            spdx: "CC0-1.0".into(),
            source_url: "https://example.test/a".into(),
            author: "Someone".into(),
            retrieved_at: "2026-11-12".into(),
            attribution_required: false,
            commercial_ok: true,
            derivatives_ok: true,
            share_alike: false,
            model_release: false,
            credit: None,
        };
        assert!(lic.credit_line(&asset).is_none());
        assert!(lic.is_known());
        let unknown = Licence {
            spdx: "unknown".into(),
            ..lic
        };
        assert!(!unknown.is_known());
    }

    /// The starter's shape layer: the accent rule the pixel golden covers.
    fn accent_shape(doc: &mut Doc) -> &mut Shape {
        doc.comps
            .get_mut("main")
            .unwrap()
            .layers
            .iter_mut()
            .find(|l| l.kind == LayerKind::Shape)
            .unwrap()
            .shape
            .as_mut()
            .unwrap()
    }

    #[test]
    fn shape_properties_are_literals_until_they_are_animated() {
        // A document that animates nothing reads and writes exactly as it always did: the
        // three fields are bare values, not wrapped property objects.
        let doc = Doc::starter();
        let v = serde_json::to_value(&doc).unwrap();
        let shape = &v["comps"]["main"]["layers"][1]["shape"];
        assert_eq!(shape["size"], serde_json::json!([420.0, 8.0]));
        assert_eq!(shape["color"], serde_json::json!("#4c8fff"));
        assert_eq!(shape["radius"], serde_json::json!(4.0));
        // The new fields are omitted while they hold their defaults, so the wire format of
        // an older document is unchanged.
        assert!(shape.get("stroke_width").is_none(), "{shape}");
        assert!(shape.get("points").is_none(), "{shape}");
        assert_eq!(
            shape.as_object().unwrap().len(),
            4,
            "kind, size, color and radius: {shape}"
        );
    }

    #[test]
    fn a_shape_samples_its_properties_at_any_time() {
        let mut doc = Doc::starter();
        {
            let shape = accent_shape(&mut doc);
            shape.radius = Prop::keyframed(
                vec![
                    crate::Keyframe {
                        t: 0.0,
                        v: serde_json::json!(0.0),
                    },
                    crate::Keyframe {
                        t: 1.0,
                        v: serde_json::json!(120.0),
                    },
                ],
                Some("linear".into()),
            );
            shape.size = Prop::keyframed(
                vec![
                    crate::Keyframe {
                        t: 0.0,
                        v: serde_json::json!([100.0, 100.0]),
                    },
                    crate::Keyframe {
                        t: 2.0,
                        v: serde_json::json!([300.0, 200.0]),
                    },
                ],
                Some("linear".into()),
            );
            shape.color = Some(Prop::keyframed(
                vec![
                    crate::Keyframe {
                        t: 0.0,
                        v: serde_json::json!("#000000"),
                    },
                    crate::Keyframe {
                        t: 1.0,
                        v: serde_json::json!("#ffffff"),
                    },
                ],
                Some("linear".into()),
            ));
        }
        let shape = doc.comps["main"].layers[1].shape.as_ref().unwrap();
        // Radius at the ends and in the middle of the ramp.
        assert_eq!(shape.radius_at(0.0, &doc).unwrap(), 0.0);
        assert_eq!(shape.radius_at(0.5, &doc).unwrap(), 60.0);
        assert_eq!(shape.radius_at(1.0, &doc).unwrap(), 120.0);
        assert_eq!(
            shape.radius_at(9.0, &doc).unwrap(),
            120.0,
            "a property holds its last keyframe"
        );
        // Size interpolates as a pair.
        assert_eq!(shape.size_at(0.0, &doc).unwrap(), [100.0, 100.0]);
        assert_eq!(shape.size_at(1.0, &doc).unwrap(), [200.0, 150.0]);
        assert_eq!(shape.size_at(2.0, &doc).unwrap(), [300.0, 200.0]);
        // Colour interpolates through the ramp, not by switching at the ends.
        let mid = shape.fill_at(0.5, &doc).unwrap().unwrap();
        assert!(mid.r > 100 && mid.r < 160, "{mid}");
        assert_eq!(
            shape.fill_at(0.0, &doc).unwrap().unwrap(),
            Rgba::opaque(0, 0, 0)
        );
    }

    #[test]
    fn an_animated_size_carries_the_layer_box_and_its_bbox() {
        let mut doc = Doc::starter();
        {
            let shape = accent_shape(&mut doc);
            shape.size = Prop::keyframed(
                vec![
                    crate::Keyframe {
                        t: 0.0,
                        v: serde_json::json!([100.0, 100.0]),
                    },
                    crate::Keyframe {
                        t: 1.0,
                        v: serde_json::json!([400.0, 400.0]),
                    },
                ],
                Some("linear".into()),
            );
        }
        let layer = doc.comps["main"].layers[1].clone();
        let small = doc.eval_layer("main", &layer, 0.0).unwrap();
        let large = doc.eval_layer("main", &layer, 1.0).unwrap();
        assert_eq!(small.bbox[2], 100.0);
        assert_eq!(large.bbox[2], 400.0);
        // The box stays centred on the layer's position.
        assert_eq!(
            small.bbox[0] + small.bbox[2] / 2.0,
            large.bbox[0] + large.bbox[2] / 2.0
        );
    }

    #[test]
    fn an_ellipse_radius_animates_over_time() {
        // A circle that grows: the case the Apple-style insert needs, and the reason the
        // radius had to stop being a literal.
        let mut doc = Doc::starter();
        {
            let c = doc.comps.get_mut("main").unwrap();
            let mut layer = c.layers[1].clone();
            layer.id = "dot".into();
            layer.shape = Some(Shape {
                kind: ShapeKind::Ellipse,
                size: Prop::keyframed(
                    vec![
                        crate::Keyframe {
                            t: 0.0,
                            v: serde_json::json!([40.0, 40.0]),
                        },
                        crate::Keyframe {
                            t: 2.0,
                            v: serde_json::json!([400.0, 400.0]),
                        },
                    ],
                    Some("bezier(.2,.9,.1,1)".into()),
                ),
                color: Some(Prop::constant(serde_json::json!("#4c8fff"))),
                radius: Prop::keyframed(
                    vec![
                        crate::Keyframe {
                            t: 0.0,
                            v: serde_json::json!(0.0),
                        },
                        crate::Keyframe {
                            t: 2.0,
                            v: serde_json::json!(200.0),
                        },
                    ],
                    Some("linear".into()),
                ),
                gradient: None,
                stroke: None,
                points: Vec::new(),
                handles: Vec::new(),
                closed: false,
            });
            c.layers.push(layer);
        }
        let layer = doc.comps["main"].layers.last().unwrap().clone();
        let at = |t: f64| {
            let ev = doc.eval_layer("main", &layer, t).unwrap();
            let shape = layer.shape.as_ref().unwrap();
            (ev.bbox, shape.radius_at(t, &doc).unwrap())
        };
        let (bbox0, r0) = at(0.0);
        assert_eq!(r0, 0.0);
        assert_eq!([bbox0[2], bbox0[3]], [40.0, 40.0]);
        let (bbox1, r1) = at(1.0);
        assert_eq!(r1, 100.0);
        assert!(bbox1[2] > 40.0 && bbox1[2] < 400.0, "{bbox1:?}");
        let (bbox2, r2) = at(2.0);
        assert_eq!(r2, 200.0);
        assert_eq!([bbox2[2], bbox2[3]], [400.0, 400.0]);
        // Sampling is a pure function of the time: the same instant gives the same answer.
        assert_eq!(at(1.0), (bbox1, r1));
    }

    #[test]
    fn a_keyframed_shape_property_survives_the_wire() {
        let mut doc = Doc::starter();
        {
            let shape = accent_shape(&mut doc);
            shape.radius = Prop::keyframed(
                vec![
                    crate::Keyframe {
                        t: 0.0,
                        v: serde_json::json!(0.0),
                    },
                    crate::Keyframe {
                        t: 1.0,
                        v: serde_json::json!(50.0),
                    },
                ],
                None,
            );
        }
        let json = doc.to_pretty().unwrap();
        assert!(json.contains("\"radius\": {"), "{json}");
        let back = Doc::parse(&json).unwrap();
        let shape = back.comps["main"].layers[1].shape.as_ref().unwrap();
        assert_eq!(shape.radius_at(0.5, &back).unwrap(), 25.0);
        assert_eq!(json, back.to_pretty().unwrap());
    }
}
