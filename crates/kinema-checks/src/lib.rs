//! The craft detectors.
//!
//! Each one is a measurement with a threshold and a remedy. The remedy is a real `Op`,
//! so an agent can apply it without translating prose into an edit.

use kinema_doc::{Doc, LayerKind, Rgba};
use serde_json::{json, Value};

pub mod audio;
pub mod camera;
pub mod compose;
pub mod cue;
pub mod layout;
pub mod light;
pub mod safe;
mod cut;
mod jump;
pub mod loud;
mod motion;
pub mod text;
pub mod type3d;
pub mod tier;
pub mod damage;
pub mod vfx;
pub mod sim;
pub mod figure;
pub mod cuts3d;

#[derive(Debug, Clone)]
pub struct Defect {
    pub code: &'static str,
    pub severity: &'static str,
    pub comp: String,
    pub layer: Option<String>,
    pub frame: Option<u32>,
    pub evidence: Value,
    pub hint: String,
    pub fix_op: Option<Value>,
}

impl Defect {
    pub fn to_json(&self) -> Value {
        json!({
            "code": self.code,
            "severity": self.severity,
            "at": { "comp": self.comp, "frame": self.frame },
            "layer": self.layer,
            "evidence": self.evidence,
            "hint": self.hint,
            "fix_op": self.fix_op,
        })
    }
}

/// Families shipped in this build, taken from the text crate so the two cannot drift.
/// Anything else is a machine fallback, which is a tell.
pub fn bundled_fonts() -> Vec<&'static str> {
    kinema_text::families()
}

/// Weights a family actually ships. Anything between them would be synthesised.
pub fn bundled_weights(family: &str) -> Vec<u16> {
    kinema_text::weights(family)
}

fn set_prop(path: String, value: Value, reason: &str) -> Value {
    json!({ "op": "set-prop", "path": path, "value": value, "reason": reason })
}

/// Run every check over one comp. Audio is not measured: LOUD and the AUDIO-* graders need the
/// decoded files, so callers that have them use [`run_with`].
pub fn run(doc: &Doc, comp: &str, frame: Option<u32>) -> Vec<Defect> {
    run_with(doc, comp, frame, None)
}

/// Run every check over one comp, measuring the comp's audio when a decoder is given.
pub fn run_with(
    doc: &Doc,
    comp: &str,
    _frame: Option<u32>,
    decode: Option<loud::Decoder>,
) -> Vec<Defect> {
    let mut out = Vec::new();
    let Ok(c) = doc.comp(comp) else {
        return out;
    };

    type_fake(doc, comp, &mut out);
    read(doc, comp, &mut out);
    chroma(doc, comp, &mut out);
    look_drift(doc, comp, &mut out);
    banding(doc, comp, &mut out);
    shutter(doc, comp, &mut out);
    retime_audio(doc, comp, &mut out);
    matte_cover(doc, comp, &mut out);
    empty_comp(doc, comp, &mut out);
    camera_inside(doc, comp, &mut out);
    modifier(doc, comp, &mut out);
    jump::jump_cut(doc, comp, &mut out);
    motion::motion(doc, comp, &mut out);
    if let Some(decode) = decode {
        loud::loud(doc, comp, decode, &mut out);
        cut::cut_timing(doc, comp, decode, &mut out);
        // The sounds themselves: AUDIO-FLAT, AUDIO-THIN, AUDIO-BEEP, AUDIO-DRY, AUDIO-SAME.
        audio::audio(doc, comp, decode, &mut out);
    }
    let _ = c;
    out
}

/// Modifiers the renderer knows. Kept next to the detector rather than the raster so a
/// check can name the problem before a render has to fail on it.
const MODIFIERS: [&str; 6] = [
    "glow",
    "blur",
    "drop-shadow",
    "exposure",
    "contrast",
    "saturate",
];

/// An unknown modifier is caught here, with the fix that removes just it: the renderer
/// refuses the frame, but a check should say so before a render is spent.
fn modifier(doc: &Doc, comp: &str, out: &mut Vec<Defect>) {
    let Ok(c) = doc.comp(comp) else { return };
    for layer in &c.layers {
        let unknown: Vec<_> = layer
            .modifiers
            .iter()
            .filter(|m| !MODIFIERS.contains(&m.kind.as_str()))
            .map(|m| m.kind.clone())
            .collect();
        if unknown.is_empty() {
            continue;
        }
        let kept: Vec<_> = layer
            .modifiers
            .iter()
            .filter(|m| MODIFIERS.contains(&m.kind.as_str()))
            .cloned()
            .collect();
        out.push(Defect {
            code: "MODIFIER",
            severity: "error",
            comp: comp.to_string(),
            layer: Some(layer.id.clone()),
            frame: None,
            evidence: json!({"unknown": unknown, "known": MODIFIERS}),
            hint: format!(
                "layer `{}` asks for {}; this build applies {}",
                layer.id,
                unknown.join(", "),
                MODIFIERS.join(", ")
            ),
            fix_op: Some(json!({
                "op": "set-modifier",
                "comp": comp,
                "layer": layer.id,
                "modifiers": kept,
                "reason": "drop a modifier this build cannot draw"
            })),
        });
    }
}

fn overlap(a: [f64; 4], b: [f64; 4]) -> f64 {
    let w = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
    let h = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
    if w <= 0.0 || h <= 0.0 {
        0.0
    } else {
        w * h
    }
}

/// A layer cut by a matte that never touches it is a layer you cannot see, and nothing in
/// the render says so. This is advisory: where the matte should sit is a directing call.
fn matte_cover(doc: &Doc, comp: &str, out: &mut Vec<Defect>) {
    let Ok(c) = doc.comp(comp) else { return };
    for layer in &c.layers {
        let Some(m) = &layer.mattes else { continue };
        let Some(source_id) = m.alpha.as_ref().or(m.luma.as_ref()) else {
            continue;
        };
        let Some(src) = c.layers.iter().find(|l| &l.id == source_id) else {
            continue;
        };
        let start = layer.start.max(src.start);
        let end = (layer.start + layer.duration).min(src.start + src.duration);
        if end <= start {
            continue;
        }
        let mut best = 0.0f64;
        let mut checked = Vec::new();
        let mut boxes = Vec::new();
        for i in 0..5 {
            let t = start + (i as f64 + 0.5) / 5.0 * (end - start);
            let (Ok(a), Ok(b)) = (doc.eval_layer(comp, layer, t), doc.eval_layer(comp, src, t))
            else {
                continue;
            };
            let area = overlap(a.bbox, b.bbox);
            best = best.max(area);
            checked.push(kinema_time::timecode(
                kinema_time::seconds_to_ticks(t),
                doc.fps,
            ));
            boxes.push(json!({"layer": a.bbox, "matte": b.bbox}));
        }
        if best > 0.0 {
            continue;
        }
        // The remedy moves the matte onto the layer. That is exact only for a static matte:
        // a keyframed one would lose its motion, so it stays advisory. Translating a layer
        // moves its box by the same amount, so centring the matte on the layer's box at the
        // middle sample gives the overlap that was missing.
        let mid = start + 0.5 * (end - start);
        let fix_op = (|| {
            let p = src.transform.position.as_ref();
            if p.is_some_and(|p| p.kf.is_some() || p.expr.is_some()) {
                return None;
            }
            let a = doc.eval_layer(comp, layer, mid).ok()?;
            let b = doc.eval_layer(comp, src, mid).ok()?;
            let centre = |bb: [f64; 4]| [bb[0] + bb[2] / 2.0, bb[1] + bb[3] / 2.0];
            let (ca, cb) = (centre(a.bbox), centre(b.bbox));
            let target = [
                b.position[0] + (ca[0] - cb[0]),
                b.position[1] + (ca[1] - cb[1]),
            ];
            let value = serde_json::to_value(kinema_doc::Prop::constant(json!(target))).ok()?;
            Some(set_prop(
                format!("comp:{comp}/layer:{}/transform.position", src.id),
                value,
                "move the matte onto the layer it cuts",
            ))
        })();
        out.push(Defect {
            code: "MATTE-COVER",
            severity: "warn",
            comp: comp.to_string(),
            layer: Some(layer.id.clone()),
            frame: None,
            evidence: json!({
                "source": source_id,
                "overlap_area": best,
                "checked": checked,
                "bboxes": boxes,
                "reason": "a matte that never reaches the layer hides it",
            }),
            hint: format!(
                "`{}` is cut by `{source_id}` and the two never overlap; move the matte or drop it",
                layer.id
            ),
            fix_op,
        });
    }
}

/// A nested comp with nothing visible in the window its layer covers renders as nothing.
fn empty_comp(doc: &Doc, comp: &str, out: &mut Vec<Defect>) {
    let Ok(c) = doc.comp(comp) else { return };
    for layer in &c.layers {
        if layer.kind != LayerKind::Comp {
            continue;
        }
        let Some(source) = &layer.source else {
            continue;
        };
        let Some(nested) = doc.comps.get(source) else {
            continue;
        };
        let start = layer.start.max(0.0);
        let end = layer.start + layer.duration;
        if end <= start {
            continue;
        }
        let mut live_layers = 0;
        for i in 0..5 {
            let t = layer.start + (i as f64 + 0.5) / 5.0 * layer.duration;
            let inner = t - layer.start;
            if inner >= nested.duration {
                continue;
            }
            let live = nested
                .layers
                .iter()
                .filter(|l| inner >= l.start && inner < l.start + l.duration)
                .count();
            live_layers = live_layers.max(live);
        }
        if live_layers > 0 {
            continue;
        }
        // Removing the layer changes no frame, because it draws nothing. It is skipped when
        // another layer uses it as a matte, since that reference would dangle. The comp
        // itself is kept: deleting it is a library decision, and it needs a second op.
        let used_as_matte = c.layers.iter().any(|o| {
            o.mattes.as_ref().is_some_and(|m| {
                m.alpha.as_deref() == Some(layer.id.as_str())
                    || m.luma.as_deref() == Some(layer.id.as_str())
            })
        });
        let fix_op = (!used_as_matte).then(|| {
            json!({
                "op": "delete-layer",
                "comp": comp,
                "layer": layer.id,
                "reason": "remove a layer that draws an empty comp",
            })
        });
        out.push(Defect {
            code: "EMPTY-COMP",
            severity: "warn",
            comp: comp.to_string(),
            layer: Some(layer.id.clone()),
            frame: None,
            evidence: json!({
                "source": source,
                "nested_layers": nested.layers.len(),
                "nested_duration": nested.duration,
                "layer_duration": layer.duration,
            }),
            hint: format!(
                "layer `{}` draws comp `{source}`, which has nothing live while it shows",
                layer.id
            ),
            fix_op,
        });
    }
}

/// A layer's depth at `t`, or None when its depth cannot be evaluated.
fn layer_z(layer: &kinema_doc::Layer, t: f64, doc: &Doc) -> Option<f64> {
    match &layer.transform.z {
        Some(p) => p.eval_f64(t, doc).ok(),
        None => Some(0.0),
    }
}

/// The times a keyframed property changes at, or none for a constant one.
fn keyframe_times(p: &kinema_doc::Prop) -> Vec<f64> {
    p.kf.as_ref()
        .map(|kfs| kfs.iter().map(|k| k.t).collect())
        .unwrap_or_default()
}

/// A layer within 1% of the focal length of the lens plane fills the frame or vanishes as the
/// camera crosses it. Checked at every keyframe of the camera or of a layer's depth, and at each
/// layer's start. Advisory: the author chooses where the plane should go.
fn camera_inside(doc: &Doc, comp: &str, out: &mut Vec<Defect>) {
    let Ok(c) = doc.comp(comp) else { return };
    let Some(cam) = &c.camera else { return };
    let mut times = vec![0.0];
    for p in [&cam.position, &cam.focal, &cam.focus_z, &cam.aperture]
        .into_iter()
        .flatten()
    {
        times.extend(keyframe_times(p));
    }
    for l in &c.layers {
        times.push(l.start);
        if let Some(p) = &l.transform.z {
            times.extend(keyframe_times(p));
        }
    }
    times.retain(|t| t.is_finite() && *t >= 0.0 && *t <= c.duration);
    times.sort_by(|a, b| a.total_cmp(b));
    times.dedup();

    for l in &c.layers {
        if l.kind == LayerKind::Audio {
            continue;
        }
        for &t in &times {
            if !(t >= l.start && t < l.start + l.duration) {
                continue;
            }
            let (Ok(state), Some(z)) = (cam.resolve(c.size, t, doc), layer_z(l, t, doc)) else {
                continue;
            };
            let d = z - state.position[2];
            if d.abs() >= 0.01 * state.focal {
                continue;
            }
            out.push(Defect {
                code: "CAMERA-INSIDE",
                severity: "warn",
                comp: comp.to_string(),
                layer: Some(l.id.clone()),
                frame: None,
                evidence: json!({
                    "at": t,
                    "depth": d,
                    "focal": state.focal,
                    "limit": 0.01 * state.focal,
                }),
                hint: format!(
                    "layer `{}` is {:.1} px from the lens plane at {t:.2} s, inside 1% of the focal length; move it in z so the camera does not pass through it",
                    l.id,
                    d.abs()
                ),
                fix_op: None,
            });
            break;
        }
    }
}

/// Properties a detector can reason about, with the path segment that addresses them.
fn animated(layer: &kinema_doc::Layer) -> Vec<(&'static str, &kinema_doc::Prop)> {
    let mut v: Vec<(&'static str, &kinema_doc::Prop)> = Vec::new();
    if let Some(p) = &layer.transform.position {
        v.push(("transform.position", p));
    }
    if let Some(p) = &layer.transform.scale {
        v.push(("transform.scale", p));
    }
    if let Some(p) = &layer.transform.rotation {
        v.push(("transform.rotation", p));
    }
    v.push(("opacity", &layer.opacity));
    v.retain(|(_, p)| p.kf.as_ref().map(|k| k.len() >= 2).unwrap_or(false));
    v
}

/// How far a property travels between two keyframe values, in its own units.
fn travel(field: &str, a: &Value, b: &Value) -> f64 {
    let pair = |v: &Value| -> Option<[f64; 2]> {
        let arr = v.as_array()?;
        Some([arr.first()?.as_f64()?, arr.get(1)?.as_f64()?])
    };
    match (pair(a), pair(b)) {
        (Some(x), Some(y)) if field == "transform.position" => {
            ((y[0] - x[0]).powi(2) + (y[1] - x[1]).powi(2)).sqrt()
        }
        (Some(x), Some(y)) => (y[0] - x[0]).abs().max((y[1] - x[1]).abs()),
        _ => match (a.as_f64(), b.as_f64()) {
            (Some(x), Some(y)) => (y - x).abs(),
            _ => 0.0,
        },
    }
}

/// A keyframed `media.time` retimes a video picture, but no audio is retimed with it: the
/// mixer plays a file at its own rate and has no playback-rate control. So a ramp, reverse
/// or freeze on a clip whose sound is also in the document leaves that sound running at real
/// speed. Advisory, because the fix (mute, or detach the sound and cut it by hand) is a
/// directing call.
fn retime_audio(doc: &Doc, comp: &str, out: &mut Vec<Defect>) {
    let Ok(c) = doc.comp(comp) else { return };
    for l in &c.layers {
        if l.kind != kinema_doc::LayerKind::Video {
            continue;
        }
        let Some(p) = l.media.as_ref().and_then(|m| m.time.as_ref()) else {
            continue;
        };
        if p.kf.is_none() {
            continue;
        }
        let Some(src) = &l.source else { continue };
        let asset_has_audio = doc
            .assets
            .get(src)
            .and_then(|a| a.media.as_ref())
            .and_then(|m| m.channels)
            .is_some_and(|ch| ch > 0);
        let audio_layers: Vec<String> = c
            .layers
            .iter()
            .filter(|o| {
                o.kind == kinema_doc::LayerKind::Audio && o.source.as_deref() == Some(src.as_str())
            })
            .map(|o| o.id.clone())
            .collect();
        if !asset_has_audio && audio_layers.is_empty() {
            continue;
        }
        out.push(Defect {
            code: "RETIME-AUDIO",
            severity: "warn",
            comp: comp.into(),
            layer: Some(l.id.clone()),
            frame: None,
            evidence: json!({
                "asset": src,
                "asset_has_audio": asset_has_audio,
                "audio_layers": audio_layers,
            }),
            hint: "the sound does not follow media.time: it plays at real speed while the picture ramps, reverses or freezes. Mute the video layer or detach its sound to an audio layer and cut that by hand to match".into(),
            fix_op: None,
        });
    }
}

/// Above 1.5 px per frame a move strobes unless the shutter integrates it. The fix is the
/// film default, and it is a number the renderer actually reads.
fn shutter(doc: &Doc, comp: &str, out: &mut Vec<Defect>) {
    let Ok(c) = doc.comp(comp) else { return };
    if c.shutter > 0.0 {
        return;
    }
    let fps = doc.fps.as_f64().max(1.0);
    for layer in &c.layers {
        let Some(pos) = &layer.transform.position else {
            continue;
        };
        let Some(kfs) = pos.kf.as_ref() else { continue };
        let mut worst = 0.0f64;
        let mut at = 0.0f64;
        for pair in kfs.windows(2) {
            let dt = (pair[1].t - pair[0].t).max(1e-9);
            let speed = travel("transform.position", &pair[0].v, &pair[1].v) / (dt * fps);
            if speed > worst {
                worst = speed;
                at = pair[0].t;
            }
        }
        if worst <= 1.5 {
            continue;
        }
        out.push(Defect {
            code: "SHUTTER",
            severity: "warn",
            comp: comp.into(),
            layer: Some(layer.id.clone()),
            frame: Some(doc.fps.ticks_to_frame(kinema_time::seconds_to_ticks(at))),
            evidence: json!({
                "pixels_per_frame": (worst * 100.0).round() / 100.0,
                "threshold": 1.5,
                "shutter_deg": c.shutter,
                "fps": fps,
            }),
            hint: "moves above 1.5 px per frame strobe without motion blur; a 180 degree shutter is the film default".into(),
            fix_op: Some(set_prop(
                format!("comp:{comp}/shutter"),
                json!(180.0),
                "integrate the exposure with a 180 degree shutter",
            )),
        });
    }
}

/// Saturated small text on a saturated ground is the first thing 4:2:0 destroys.
fn chroma(doc: &Doc, comp: &str, out: &mut Vec<Defect>) {
    let Ok(c) = doc.comp(comp) else { return };
    for (i, layer) in c.layers.iter().enumerate() {
        let Some(text) = &layer.text else { continue };
        if text.size >= 32.0 || !text.color.is_accent() {
            continue;
        }
        let Ok(ev) = doc.eval_layer(comp, layer, layer.start) else {
            continue;
        };
        let ground = ground_for(doc, comp, i, [ev.position[0], ev.position[1]]);
        if !ground.is_accent() {
            continue;
        }
        let fixed = ground.ideal_text();
        out.push(Defect {
            code: "CHROMA",
            severity: "warn",
            comp: comp.into(),
            layer: Some(layer.id.clone()),
            frame: None,
            evidence: json!({
                "text_size_px": text.size,
                "text": text.color.to_hex(),
                "ground": ground.to_hex(),
                "text_chroma": (text.color.oklab_chroma() * 1000.0).round() / 1000.0,
                "ground_chroma": (ground.oklab_chroma() * 1000.0).round() / 1000.0,
            }),
            hint: "saturated text under 32 px on a saturated ground loses its edges to 4:2:0 chroma subsampling; go neutral or go bigger".into(),
            fix_op: Some(set_prop(
                format!("comp:{comp}/layer:{}/text.color", layer.id),
                json!(fixed.to_hex()),
                "drop the text to a neutral so chroma subsampling cannot smear it",
            )),
        });
    }
}

/// A ramp quantised to 8 bits per channel shows its steps. Measure the longest run of one
/// colour across the gradient: that run is the band, and dithering is the remedy.
fn banding(doc: &Doc, comp: &str, out: &mut Vec<Defect>) {
    let Ok(c) = doc.comp(comp) else { return };
    let (w, h) = (c.size[0] as f64, c.size[1] as f64);
    for layer in &c.layers {
        let (field, g) = if let Some(g) = layer.solid.as_ref().and_then(|s| s.gradient.as_ref()) {
            ("solid.gradient", g)
        } else if let Some(g) = layer.shape.as_ref().and_then(|s| s.gradient.as_ref()) {
            ("shape.gradient", g)
        } else {
            continue;
        };
        if g.dither {
            continue;
        }
        // The spec measures only a gradient that covers more than 2% of the frame.
        let area = match layer.kind {
            LayerKind::Shape => doc
                .eval_layer(comp, layer, layer.start)
                .map(|e| e.bbox[2] * e.bbox[3])
                .unwrap_or(0.0),
            _ => w * h,
        };
        let fraction = area / (w * h);
        if fraction <= 0.02 {
            continue;
        }
        let y = h / 2.0;
        let row: Vec<Rgba> = (0..w as usize)
            .map(|x| g.sample(g.project(x as f64 + 0.5, y, 0.0, 0.0, w, h)))
            .collect();
        let mut longest = 1usize;
        let mut run = 1usize;
        for pair in row.windows(2) {
            run = if pair[0] == pair[1] { run + 1 } else { 1 };
            longest = longest.max(run);
        }
        // Codes of the widest channel swing across the row, per 100 px. Under two codes per
        // 100 px the steps are wider than a hundred pixels apart and read as bands.
        let channel = |c: &Rgba, k: usize| [c.r, c.g, c.b][k] as i32;
        let spread = (0..3)
            .map(|k| {
                let hi = row.iter().map(|c| channel(c, k)).max().unwrap_or(0);
                let lo = row.iter().map(|c| channel(c, k)).min().unwrap_or(0);
                hi - lo
            })
            .max()
            .unwrap_or(0);
        let codes_per_100 = f64::from(spread) / (w / 100.0);
        let flat = longest > 16;
        let sparse = codes_per_100 < 2.0;
        if !flat && !sparse {
            continue;
        }
        let reason = if flat {
            "flat run in a ramp"
        } else {
            "too few codes per 100 px"
        };
        out.push(Defect {
            code: "BANDING",
            severity: "warn",
            comp: comp.into(),
            layer: Some(layer.id.clone()),
            frame: None,
            evidence: json!({
                "reason": reason,
                "longest_run_px": longest,
                "span_px": w,
                "codes_per_100px": (codes_per_100 * 100.0).round() / 100.0,
                "area_fraction": (fraction * 1000.0).round() / 1000.0,
                "stops": g.stops.len(),
                "dither": g.dither,
            }),
            hint: if flat {
                format!(
                    "the ramp holds {} px of a single colour ({:.1}% of the width), which reads as a band on a good display",
                    longest,
                    longest as f64 / w * 100.0
                )
            } else {
                format!(
                    "the ramp moves {} codes across {} px ({:.2} per 100 px), under the 2 that keeps each step invisible",
                    spread,
                    w,
                    codes_per_100
                )
            },
            fix_op: Some(set_prop(
                format!("comp:{comp}/layer:{}/{field}.dither", layer.id),
                json!(true),
                "dither the ramp so 8-bit steps dissolve into noise",
            )),
        });
    }
}

/// A look commits to one accent hue. A chromatic colour that is not near it is a second
/// idea, and second ideas are what make a frame look assembled rather than designed.
fn look_drift(doc: &Doc, comp: &str, out: &mut Vec<Defect>) {
    let Ok(c) = doc.comp(comp) else { return };
    // A comp with its own look is measured against it; otherwise the document look applies.
    let Some(look) = c.look.as_ref().or(doc.look.as_ref()) else {
        return;
    };
    let accent_hue = look.accent.oklab_hue();
    for layer in &c.layers {
        let mut colours: Vec<(&'static str, kinema_doc::Rgba)> = Vec::new();
        if let Some(s) = &layer.solid {
            colours.push(("solid.color", s.color));
        }
        if let Some(s) = &layer.shape {
            // A fill is a property now, so the check reads it where the layer starts rather
            // than at one literal. A shape with no fill has no colour to drift.
            if let Ok(Some(c)) = s.fill_at(layer.start, doc) {
                colours.push(("shape.color", c));
            }
        }
        if let Some(t) = &layer.text {
            colours.push(("text.color", t.color));
        }
        for (field, colour) in colours {
            if colour.a < 8 || colour.oklab_chroma() <= 0.03 {
                continue; // transparent or neutral: a neutral is not a second idea
            }
            let hue = colour.oklab_hue();
            let mut distance = (hue - accent_hue).abs();
            if distance > 180.0 {
                distance = 360.0 - distance;
            }
            if distance <= 25.0 {
                continue;
            }
            out.push(Defect {
                code: "LOOK-DRIFT",
                severity: "warn",
                comp: comp.into(),
                layer: Some(layer.id.clone()),
                frame: None,
                evidence: json!({
                    "reason": "second hue",
                    "field": field,
                    "colour": colour.to_hex(),
                    "hue": (hue * 10.0).round() / 10.0,
                    "accent_hue": (accent_hue * 10.0).round() / 10.0,
                    "distance_deg": (distance * 10.0).round() / 10.0,
                }),
                hint: format!(
                    "the look is built on one accent hue ({accent_hue:.0}°); {} sits {distance:.0}° away, which reads as a second idea",
                    colour.to_hex()
                ),
                fix_op: Some(set_prop(
                    format!("comp:{comp}/layer:{}/{field}", layer.id),
                    json!(look.accent.to_hex()),
                    "bring the colour back onto the look's accent hue",
                )),
            });
        }
    }
}

fn join_weights(w: &[u16]) -> String {
    w.iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

fn type_fake(doc: &Doc, comp: &str, out: &mut Vec<Defect>) {
    let Ok(c) = doc.comp(comp) else { return };
    for layer in &c.layers {
        let Some(text) = &layer.text else { continue };
        let bundled = kinema_text::find(&text.font, text.weight, text.italic).is_some();
        // A real italic is a separate face, not a slant. Only complain when the family
        // genuinely has none.
        if text.italic && bundled && !kinema_text::has_italic(&text.font) {
            out.push(Defect {
                code: "TYPE-FAKE",
                severity: "error",
                comp: comp.into(),
                layer: Some(layer.id.clone()),
                frame: None,
                evidence: json!({ "reason": "synthetic oblique", "font": text.font }),
                hint: format!(
                    "{} ships no italic, so italic would render as a slanted copy; use weight or size for emphasis",
                    text.font
                ),
                fix_op: Some(set_prop(
                    format!("comp:{comp}/layer:{}/text.italic", layer.id),
                    json!(false),
                    "remove synthesised italic; emphasise with weight instead",
                )),
            });
        }
        let available = kinema_text::weights(&text.font);
        if bundled && !available.is_empty() && !available.contains(&text.weight) {
            let nearest = available
                .iter()
                .min_by_key(|w| (**w as i64 - text.weight as i64).abs())
                .copied()
                .unwrap_or(400);
            out.push(Defect {
                code: "TYPE-FAKE",
                severity: "warn",
                comp: comp.into(),
                layer: Some(layer.id.clone()),
                frame: None,
                evidence: json!({ "reason": "weight not available", "weight": text.weight, "available": available }),
                hint: format!("{} ships {}; asking for {} makes the renderer interpolate a fake cut", text.font, join_weights(&available), text.weight),
                fix_op: Some(set_prop(
                    format!("comp:{comp}/layer:{}/text.weight", layer.id),
                    json!(nearest),
                    "snap to a real bundled weight",
                )),
            });
        }
        if !bundled {
            out.push(Defect {
                code: "TYPE-FAKE",
                severity: "warn",
                comp: comp.into(),
                layer: Some(layer.id.clone()),
                frame: None,
                evidence: json!({ "reason": "font not bundled", "font": text.font, "bundled": bundled_fonts() }),
                hint: "unbundled families fall back to whatever the machine has, so the render stops being reproducible".into(),
                fix_op: Some(set_prop(
                    format!("comp:{comp}/layer:{}/text.font", layer.id),
                    json!(kinema_text::DEFAULT_FAMILY),
                    "use a bundled family so the render is reproducible",
                )),
            });
        }
    }
}

/// The ground a text layer sits on: the nearest opaque layer beneath its centre.
fn ground_for(doc: &Doc, comp: &str, index: usize, center: [f64; 2]) -> Rgba {
    let Ok(c) = doc.comp(comp) else {
        return Rgba::BLACK;
    };
    for layer in c.layers[..index].iter().rev() {
        match layer.kind {
            LayerKind::Solid => {
                if let Some(s) = &layer.solid {
                    return s.color;
                }
            }
            LayerKind::Shape => {
                if let Some(s) = &layer.shape {
                    if let Ok(ev) = doc.eval_layer(comp, layer, layer.start) {
                        let [x, y, w, h] = ev.bbox;
                        if center[0] >= x
                            && center[0] <= x + w
                            && center[1] >= y
                            && center[1] <= y + h
                        {
                            // An unfilled shape is not a ground: the text sits on whatever
                            // is under it, so keep looking.
                            if let Ok(Some(c)) = s.fill_at(layer.start, doc) {
                                return c;
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    Rgba::BLACK
}

/// Text outside the title-safe box (the middle 90% of the frame) is clipped by players and
/// by broadcast overscan. The remedy shifts the box inside, which is an exact translation when
/// the position is static; a box wider or taller than the safe area cannot fit, and is only
/// reported.
fn title_safe(
    doc: &Doc,
    comp: &str,
    layer: &kinema_doc::Layer,
    ev: &kinema_doc::EvaluatedLayer,
    out: &mut Vec<Defect>,
) {
    let Ok(c) = doc.comp(comp) else { return };
    let (w, h) = (c.size[0] as f64, c.size[1] as f64);
    let (sx, sy, sw, sh) = (0.05 * w, 0.05 * h, 0.9 * w, 0.9 * h);
    let [x, y, bw, bh] = ev.bbox;
    if x >= sx && y >= sy && x + bw <= sx + sw && y + bh <= sy + sh {
        return;
    }
    let inside = |lo: f64, len: f64, safe_lo: f64, safe_len: f64| {
        if lo < safe_lo {
            safe_lo - lo
        } else if lo + len > safe_lo + safe_len {
            (safe_lo + safe_len) - (lo + len)
        } else {
            0.0
        }
    };
    let (dx, dy) = (inside(x, bw, sx, sw), inside(y, bh, sy, sh));
    let fits = bw <= sw && bh <= sh;
    let static_pos = layer
        .transform
        .position
        .as_ref()
        .is_none_or(|p| p.kf.is_none() && p.expr.is_none());
    let fix_op = (fits && static_pos).then(|| {
        set_prop(
            format!("comp:{comp}/layer:{}/transform.position", layer.id),
            serde_json::to_value(kinema_doc::Prop::constant(json!([
                ev.position[0] + dx,
                ev.position[1] + dy
            ])))
            .unwrap_or(Value::Null),
            "move the text inside the title-safe area",
        )
    });
    out.push(Defect {
        code: "READ",
        severity: "warn",
        comp: comp.into(),
        layer: Some(layer.id.clone()),
        frame: None,
        evidence: json!({
            "check": "title-safe",
            "box": [x, y, bw, bh],
            "safe_area": [sx, sy, sw, sh],
            "fits_safe_area": fits,
        }),
        hint: if fits {
            format!(
                "`{}` sits outside the title-safe area (the middle 90%); shift it inside",
                layer.id
            )
        } else {
            format!(
                "`{}` is larger than the title-safe area and cannot fit; shorten or split it",
                layer.id
            )
        },
        fix_op,
    });
}

/// Text over picture with nothing between them is over a busy, unprotected area. The checks
/// crate does not read pixels, so busy is assumed for any image or video under the text with
/// no solid or shape scrim between them. This is an approximation, and it is advisory.
fn over_busy_media(
    doc: &Doc,
    comp: &str,
    index: usize,
    layer: &kinema_doc::Layer,
    ev: &kinema_doc::EvaluatedLayer,
    out: &mut Vec<Defect>,
) {
    let Ok(c) = doc.comp(comp) else { return };
    let centre = [ev.bbox[0] + ev.bbox[2] / 2.0, ev.bbox[1] + ev.bbox[3] / 2.0];
    for below in c.layers[..index].iter().rev() {
        let covers = || {
            doc.eval_layer(comp, below, layer.start)
                .ok()
                .is_some_and(|e| {
                    let [x, y, w, h] = e.bbox;
                    centre[0] >= x && centre[0] <= x + w && centre[1] >= y && centre[1] <= y + h
                })
        };
        match below.kind {
            LayerKind::Solid => return,
            LayerKind::Shape if covers() => return,
            LayerKind::Image | LayerKind::Video if covers() => {
                out.push(Defect {
                    code: "READ",
                    severity: "warn",
                    comp: comp.into(),
                    layer: Some(layer.id.clone()),
                    frame: None,
                    evidence: json!({
                        "check": "busy-media",
                        "media_layer": below.id,
                        "scrim": false,
                        "pixels_read": false,
                    }),
                    hint: format!(
                        "`{}` sits over the picture in `{}` with no scrim or panel between them; add a plain panel behind the text",
                        layer.id, below.id
                    ),
                    fix_op: None,
                });
                return;
            }
            _ => {}
        }
    }
}

fn read(doc: &Doc, comp: &str, out: &mut Vec<Defect>) {
    let Ok(c) = doc.comp(comp) else { return };
    for (i, layer) in c.layers.iter().enumerate() {
        let Some(text) = &layer.text else { continue };
        let Ok(ev) = doc.eval_layer(comp, layer, layer.start) else {
            continue;
        };
        let center = [ev.position[0], ev.position[1]];
        let ground = ground_for(doc, comp, i, center);
        let ratio = text.color.contrast_ratio(ground);
        let target = if text.size >= 32.0 { 3.0 } else { 4.5 };
        if ratio < target {
            let fixed = text.color.readable_on(ground, target);
            out.push(Defect {
                code: "READ",
                severity: "error",
                comp: comp.into(),
                layer: Some(layer.id.clone()),
                frame: None,
                evidence: json!({
                    "contrast": (ratio * 100.0).round() / 100.0,
                    "target": target,
                    "text": text.color.to_hex(),
                    "ground": ground.to_hex(),
                }),
                hint: format!(
                    "text at {:.2}:1 against its ground needs {:.1}:1; {} would pass",
                    ratio, target, fixed
                ),
                fix_op: Some(set_prop(
                    format!("comp:{comp}/layer:{}/text.color", layer.id),
                    json!(fixed.to_hex()),
                    "raise text contrast against its ground",
                )),
            });
        }
        title_safe(doc, comp, layer, &ev, out);
        over_busy_media(doc, comp, i, layer, &ev, out);
    }
}

pub struct FixStep {
    pub code: &'static str,
    pub layer: Option<String>,
    pub op: kinema_doc::Op,
    pub version: u64,
}

pub struct FixReport {
    pub doc: Doc,
    pub steps: Vec<FixStep>,
    /// Set when two remedies disagree and the document starts cycling.
    pub conflict: Option<String>,
    pub remaining: Vec<Defect>,
}

/// Apply remedies until nothing fixable is left.
///
/// Fix ops are computed against one snapshot, so CHROMA's remedy and READ's remedy can
/// contradict each other. Applying them as a batch is therefore wrong: the document has
/// to be re-measured after each step, which is exactly what this loop does. One step per
/// defect keeps the trail auditable, and a state that repeats means two remedies fight.
pub fn fixpoint(
    doc: &Doc,
    comp: &str,
    frame: Option<u32>,
    max: usize,
) -> Result<FixReport, kinema_doc::DocError> {
    fixpoint_with(doc, comp, frame, max, None)
}

/// [`fixpoint`] that also measures audio, re-measuring the mix after every step.
pub fn fixpoint_with(
    doc: &Doc,
    comp: &str,
    frame: Option<u32>,
    max: usize,
    decode: Option<loud::Decoder>,
) -> Result<FixReport, kinema_doc::DocError> {
    let mut cur = doc.clone();
    let mut steps = Vec::new();
    let mut conflict = None;
    let mut seen = vec![state_key(&cur)];
    for _ in 0..max {
        let found = run_with(&cur, comp, frame, decode);
        let Some(defect) = found.iter().find(|d| d.fix_op.is_some()) else {
            break;
        };
        let Some(fix) = defect.fix_op.clone() else {
            break;
        };
        let op: kinema_doc::Op = match serde_json::from_value(fix) {
            Ok(op) => op,
            Err(e) => {
                conflict = Some(format!("fix_op for {} does not parse: {e}", defect.code));
                break;
            }
        };
        cur.apply(&op)?;
        steps.push(FixStep {
            code: defect.code,
            layer: defect.layer.clone(),
            op,
            version: cur.version,
        });
        let key = state_key(&cur);
        if seen.contains(&key) {
            conflict = Some(format!(
                "the document returned to an earlier state while fixing {}: two remedies disagree",
                defect.code
            ));
            break;
        }
        seen.push(key);
    }
    Ok(FixReport {
        remaining: run_with(&cur, comp, frame, decode),
        doc: cur,
        steps,
        conflict,
    })
}

fn state_key(doc: &Doc) -> String {
    serde_json::to_string(doc).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinema_doc::{Prop, Rgba};

    fn defects(doc: &Doc) -> Vec<Defect> {
        run(doc, "main", None)
    }

    #[test]
    fn starter_passes_every_check() {
        let found = defects(&Doc::starter());
        assert!(
            found.is_empty(),
            "starter should be clean, got {:?}",
            found.iter().map(|d| d.code).collect::<Vec<_>>()
        );
    }

    #[test]
    fn an_unknown_modifier_is_caught_before_a_render() {
        let mut doc = Doc::starter();
        let layer: kinema_doc::Layer = serde_json::from_value(json!({
            "id": "bloomed", "kind": "solid", "start": 0.0, "duration": 4.0,
            "modifiers": [{"type": "bloom"}]
        }))
        .unwrap();
        doc.apply(&kinema_doc::Op::InsertLayer {
            comp: "main".into(),
            index: None,
            layer: Box::new(layer),
            reason: "test".into(),
        })
        .unwrap();
        let found = defects(&doc);
        let d = found
            .iter()
            .find(|d| d.code == "MODIFIER")
            .expect("MODIFIER");
        let fix: kinema_doc::Op = serde_json::from_value(d.fix_op.clone().unwrap()).unwrap();
        doc.apply(&fix).unwrap();
        assert!(
            !defects(&doc).iter().any(|d| d.code == "MODIFIER"),
            "the fix clears the modifier the build cannot draw"
        );
    }

    #[test]
    fn a_matte_that_never_reaches_its_layer_is_reported() {
        let mut doc = Doc::starter();
        let ops: Vec<kinema_doc::Op> = serde_json::from_value(json!([
            {"op": "set-mattes", "comp": "main", "layer": "title",
             "mattes": {"alpha": "accent"}, "reason": "test"},
            {"op": "set-prop", "path": "comp:main/layer:accent/transform.position",
             "value": [120.0, 120.0], "reason": "test"}
        ]))
        .unwrap();
        for op in &ops {
            doc.apply(op).unwrap();
        }
        let codes: Vec<_> = defects(&doc).iter().map(|d| d.code).collect();
        assert!(codes.contains(&"MATTE-COVER"), "{codes:?}");
    }

    #[test]
    fn a_matte_that_misses_its_layer_is_moved_onto_it_by_its_fix() {
        let mut doc = Doc::starter();
        let ops: Vec<kinema_doc::Op> = serde_json::from_value(json!([
            {"op": "set-mattes", "comp": "main", "layer": "title",
             "mattes": {"alpha": "accent"}, "reason": "test"},
            {"op": "set-prop", "path": "comp:main/layer:accent/transform.position",
             "value": [120.0, 120.0], "reason": "test"}
        ]))
        .unwrap();
        for op in &ops {
            doc.apply(op).unwrap();
        }
        let found = defects(&doc);
        let cover = found
            .iter()
            .find(|d| d.code == "MATTE-COVER")
            .expect("MATTE-COVER");
        let fix: kinema_doc::Op = serde_json::from_value(cover.fix_op.clone().unwrap()).unwrap();
        doc.apply(&fix).unwrap();
        assert!(
            !defects(&doc).iter().any(|d| d.code == "MATTE-COVER"),
            "the moved matte should overlap its layer"
        );
    }

    #[test]
    fn an_empty_nested_comp_is_removed_by_its_fix() {
        let mut doc = Doc::starter();
        doc.comps.insert(
            "empty".into(),
            kinema_doc::Comp {
                size: [320, 180],
                duration: 4.0,
                shutter: 0.0,
                samples: 8,
                layers: vec![],
                camera: None,
                look: None,
            },
        );
        let layer: kinema_doc::Layer = serde_json::from_value(json!({
            "id": "nested", "kind": "comp", "start": 0.0, "duration": 4.0,
            "source": "empty"
        }))
        .unwrap();
        doc.apply(&kinema_doc::Op::InsertLayer {
            comp: "main".into(),
            index: None,
            layer: Box::new(layer),
            reason: "test".into(),
        })
        .unwrap();
        let found = defects(&doc);
        let empty = found
            .iter()
            .find(|d| d.code == "EMPTY-COMP")
            .expect("EMPTY-COMP");
        let fix: kinema_doc::Op = serde_json::from_value(empty.fix_op.clone().unwrap()).unwrap();
        doc.apply(&fix).unwrap();
        assert!(!defects(&doc).iter().any(|d| d.code == "EMPTY-COMP"));
        assert!(doc.comps.contains_key("empty"), "the comp itself is kept");
    }

    #[test]
    fn a_matte_that_does_overlap_is_left_alone() {
        let mut doc = Doc::starter();
        let op: kinema_doc::Op = serde_json::from_value(json!({
            "op": "set-mattes", "comp": "main", "layer": "title",
            "mattes": {"alpha": "accent"}, "reason": "test"
        }))
        .unwrap();
        doc.apply(&op).unwrap();
        let codes: Vec<_> = defects(&doc).iter().map(|d| d.code).collect();
        assert!(!codes.contains(&"MATTE-COVER"), "{codes:?}");
    }

    #[test]
    fn a_nested_comp_with_nothing_in_it_is_reported() {
        let mut doc = Doc::starter();
        doc.comps.insert(
            "empty".into(),
            kinema_doc::Comp {
                size: [320, 180],
                duration: 4.0,
                shutter: 0.0,
                samples: 8,
                layers: vec![],
                camera: None,
                look: None,
            },
        );
        let layer: kinema_doc::Layer = serde_json::from_value(json!({
            "id": "nested", "kind": "comp", "start": 0.0, "duration": 4.0,
            "source": "empty"
        }))
        .unwrap();
        doc.apply(&kinema_doc::Op::InsertLayer {
            comp: "main".into(),
            index: None,
            layer: Box::new(layer),
            reason: "test".into(),
        })
        .unwrap();
        let codes: Vec<_> = defects(&doc).iter().map(|d| d.code).collect();
        assert!(codes.contains(&"EMPTY-COMP"), "{codes:?}");
    }

    #[test]
    fn low_contrast_is_caught_with_a_working_fix() {
        let mut doc = Doc::starter();
        doc.comps.get_mut("main").unwrap().layers[2]
            .text
            .as_mut()
            .unwrap()
            .color = Rgba::opaque(0x11, 0x11, 0x14);
        let found = defects(&doc);
        let read = found
            .iter()
            .find(|d| d.code == "READ")
            .expect("READ defect");
        let fix = read.fix_op.clone().unwrap();
        let op: kinema_doc::Op = serde_json::from_value(fix).unwrap();
        let mut doc2 = doc.clone();
        doc2.apply(&op).unwrap();
        assert!(
            !defects(&doc2).iter().any(|d| d.code == "READ"),
            "fix should clear the defect"
        );
    }

    #[test]
    fn fast_moves_without_a_shutter_are_caught() {
        let mut doc = Doc::starter();
        doc.comps.get_mut("main").unwrap().shutter = 0.0;
        let found = defects(&doc);
        let d = found.iter().find(|d| d.code == "SHUTTER").expect("SHUTTER");
        assert!(d.evidence["pixels_per_frame"].as_f64().unwrap() > 1.5);
        let op: kinema_doc::Op = serde_json::from_value(d.fix_op.clone().unwrap()).unwrap();
        doc.apply(&op).unwrap();
        assert_eq!(doc.comps["main"].shutter, 180.0);
        assert!(!defects(&doc).iter().any(|d| d.code == "SHUTTER"));
    }

    #[test]
    fn saturated_small_text_on_saturated_ground_is_caught() {
        let mut doc = Doc::starter();
        let layers = &mut doc.comps.get_mut("main").unwrap().layers;
        layers[0].solid = Some(kinema_doc::Solid {
            color: Rgba::opaque(0x40, 0x10, 0xa0),
            gradient: None,
        });
        let text = layers[2].text.as_mut().unwrap();
        text.size = 24.0;
        text.color = Rgba::opaque(0xff, 0x00, 0x60);
        let found = defects(&doc);
        assert!(found.iter().any(|d| d.code == "CHROMA"), "{found:?}");
    }

    #[test]
    fn fixpoint_converges_on_a_document_full_of_tells() {
        let mut doc = Doc::starter();
        let layers = &mut doc.comps.get_mut("main").unwrap().layers;
        layers[0].solid = Some(kinema_doc::Solid {
            color: Rgba::opaque(0x40, 0x10, 0xa0),
            gradient: None,
        });
        layers[2].transform.position.as_mut().unwrap().ease = Some("linear".into());
        let text = layers[2].text.as_mut().unwrap();
        text.size = 24.0;
        text.color = Rgba::opaque(0xff, 0x00, 0x60);
        assert!(!defects(&doc).is_empty());

        let report = fixpoint(&doc, "main", None, 20).unwrap();
        assert!(report.conflict.is_none(), "{:?}", report.conflict);
        assert!(
            report.steps.len() >= 3,
            "expected several steps, got {}",
            report.steps.len()
        );
        assert!(
            report.remaining.iter().all(|d| d.fix_op.is_none()),
            "left fixable: {:?}",
            report.remaining.iter().map(|d| d.code).collect::<Vec<_>>()
        );
        assert!(
            !report.remaining.iter().any(|d| d.severity == "error"),
            "errors remain: {:?}",
            report.remaining.iter().map(|d| d.code).collect::<Vec<_>>()
        );
    }

    #[test]
    fn fixpoint_leaves_a_clean_document_alone() {
        let doc = Doc::starter();
        let report = fixpoint(&doc, "main", None, 20).unwrap();
        assert!(report.steps.is_empty());
        assert!(report.remaining.is_empty());
    }

    #[test]
    fn fake_italic_is_caught_only_for_a_family_with_no_italic() {
        let mut doc = Doc::starter();
        doc.comps.get_mut("main").unwrap().layers[2]
            .text
            .as_mut()
            .unwrap()
            .italic = true;
        assert!(
            !defects(&doc).iter().any(|d| d.code == "TYPE-FAKE"),
            "Lato has a real italic, so italic is not a fake"
        );

        doc.comps.get_mut("main").unwrap().layers[2]
            .text
            .as_mut()
            .unwrap()
            .font = "Space Mono".into();
        let found = defects(&doc);
        assert!(
            found
                .iter()
                .any(|d| d.code == "TYPE-FAKE" && d.evidence["reason"] == "synthetic oblique"),
            "the mono has no italic, so asking for one is a synthetic oblique: {found:?}"
        );
    }

    #[test]
    fn a_missing_weight_is_caught_and_snapped_to_a_real_one() {
        let mut doc = Doc::starter();
        doc.comps.get_mut("main").unwrap().layers[2]
            .text
            .as_mut()
            .unwrap()
            .weight = 300;
        let found = defects(&doc);
        let d = found
            .iter()
            .find(|d| d.code == "TYPE-FAKE" && d.evidence["reason"] == "weight not available")
            .expect("weight defect");
        assert_eq!(d.evidence["available"], serde_json::json!([400, 700]));
        let op: kinema_doc::Op = serde_json::from_value(d.fix_op.clone().unwrap()).unwrap();
        doc.apply(&op).unwrap();
        assert_eq!(
            doc.comps["main"].layers[2].text.as_ref().unwrap().weight,
            400
        );
        assert!(!defects(&doc).iter().any(|d| d.code == "TYPE-FAKE"));
    }

    #[test]
    fn a_second_hue_is_caught_and_snapped_to_the_accent() {
        let mut doc = Doc::starter();
        assert!(
            !defects(&doc).iter().any(|d| d.code == "LOOK-DRIFT"),
            "the starter is built on its look"
        );
        doc.comps.get_mut("main").unwrap().layers[1]
            .shape
            .as_mut()
            .unwrap()
            .color = Some(kinema_doc::Prop::constant(serde_json::json!("#ff0055")));
        let found = defects(&doc);
        let d = found
            .iter()
            .find(|d| d.code == "LOOK-DRIFT")
            .expect("LOOK-DRIFT");
        assert_eq!(d.evidence["field"], "shape.color");
        assert!(d.evidence["distance_deg"].as_f64().unwrap() > 100.0);
        let op: kinema_doc::Op = serde_json::from_value(d.fix_op.clone().unwrap()).unwrap();
        doc.apply(&op).unwrap();
        assert!(!defects(&doc).iter().any(|d| d.code == "LOOK-DRIFT"));
    }

    #[test]
    fn a_comp_with_its_own_look_is_measured_against_it() {
        // A landscape comp: its greens are the palette, not a second idea against the accent.
        let mut doc = Doc::starter();
        doc.comps.get_mut("main").unwrap().layers[1]
            .shape
            .as_mut()
            .unwrap()
            .color = Some(kinema_doc::Prop::constant(serde_json::json!("#2e8b57")));
        assert!(
            defects(&doc).iter().any(|d| d.code == "LOOK-DRIFT"),
            "without a comp look, a green drifts from the document accent"
        );

        let mut landscape = doc.look.clone().expect("the starter has a look");
        landscape.accent = kinema_doc::Rgba::parse("#2e8b57").unwrap();
        doc.comps.get_mut("main").unwrap().look = Some(landscape);
        assert!(
            !defects(&doc).iter().any(|d| d.code == "LOOK-DRIFT"),
            "with its own look the comp passes"
        );

        // The comp look round-trips through the document, and an absent one is left out.
        let json = serde_json::to_value(&doc).unwrap();
        assert!(json["comps"]["main"]["look"].is_object());
        let back: Doc = serde_json::from_value(json).unwrap();
        assert!(back.comps["main"].look.is_some());
    }

    fn bg_gradient() -> kinema_doc::Gradient {
        kinema_doc::Gradient {
            kind: kinema_doc::GradientKind::Linear,
            angle: 0.0,
            stops: vec![
                kinema_doc::Stop {
                    at: 0.0,
                    color: kinema_doc::Rgba::opaque(0x10, 0x12, 0x18),
                },
                kinema_doc::Stop {
                    at: 1.0,
                    color: kinema_doc::Rgba::opaque(0x16, 0x18, 0x20),
                },
            ],
            dither: false,
        }
    }

    #[test]
    fn a_flat_ramp_is_caught_and_dithered() {
        let mut doc = Doc::starter();
        doc.comps.get_mut("main").unwrap().layers[0]
            .solid
            .as_mut()
            .unwrap()
            .gradient = Some(bg_gradient());
        let found = defects(&doc);
        let d = found.iter().find(|d| d.code == "BANDING").expect("BANDING");
        assert!(d.evidence["longest_run_px"].as_u64().unwrap() > 16);
        let op: kinema_doc::Op = serde_json::from_value(d.fix_op.clone().unwrap()).unwrap();
        doc.apply(&op).unwrap();
        assert!(
            doc.comps["main"].layers[0]
                .solid
                .as_ref()
                .unwrap()
                .gradient
                .as_ref()
                .unwrap()
                .dither,
            "the remedy turns dithering on"
        );
        assert!(!defects(&doc).iter().any(|d| d.code == "BANDING"));
    }

    #[test]
    fn a_dithered_ramp_is_left_alone() {
        let mut doc = Doc::starter();
        let mut g = bg_gradient();
        g.dither = true;
        doc.comps.get_mut("main").unwrap().layers[0]
            .solid
            .as_mut()
            .unwrap()
            .gradient = Some(g);
        assert!(!defects(&doc).iter().any(|d| d.code == "BANDING"));
    }

    #[test]
    fn a_ramp_reports_how_many_codes_it_moves_per_hundred_pixels() {
        let mut doc = Doc::starter();
        doc.comps.get_mut("main").unwrap().layers[0]
            .solid
            .as_mut()
            .unwrap()
            .gradient = Some(bg_gradient());
        let found = defects(&doc);
        let d = found.iter().find(|d| d.code == "BANDING").expect("BANDING");
        let per_100 = d.evidence["codes_per_100px"].as_f64().unwrap();
        // Six codes across the frame is well under two per hundred pixels.
        assert!(per_100 < 2.0, "{per_100}");
    }

    #[test]
    fn text_outside_the_title_safe_area_is_caught_and_moved_inside_by_its_fix() {
        let mut doc = Doc::starter();
        doc.comps.get_mut("main").unwrap().layers[2]
            .transform
            .position = Some(Prop::constant(json!([2.0, 2.0])));
        let found = defects(&doc);
        let safe = found
            .iter()
            .find(|d| d.code == "READ" && d.evidence["check"] == "title-safe")
            .expect("text in the corner is outside the title-safe area");
        let op: kinema_doc::Op = serde_json::from_value(safe.fix_op.clone().unwrap()).unwrap();
        doc.apply(&op).unwrap();
        assert!(!defects(&doc)
            .iter()
            .any(|d| d.evidence["check"] == "title-safe"));
    }

    #[test]
    fn text_over_picture_with_no_scrim_is_reported_as_busy_media() {
        let mut doc = Doc::starter();
        let base = doc.comps["main"].layers[1].clone();
        let mut photo = base.clone();
        photo.id = "photo".into();
        photo.kind = LayerKind::Image;
        photo.source = Some("photo".into());
        photo.solid = None;
        photo.shape = None;
        photo.text = None;
        photo.start = 0.0;
        photo.duration = 4.0;
        // Beneath the title, and no solid or shape between them.
        doc.comps.get_mut("main").unwrap().layers.insert(2, photo);
        let found = defects(&doc);
        assert!(
            found
                .iter()
                .any(|d| d.code == "READ" && d.evidence["check"] == "busy-media"),
            "{:?}",
            found.iter().map(|d| d.code).collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_document_without_a_look_is_not_policed() {
        let mut doc = Doc::starter();
        doc.look = None;
        doc.comps.get_mut("main").unwrap().layers[1]
            .shape
            .as_mut()
            .unwrap()
            .color = Some(kinema_doc::Prop::constant(serde_json::json!("#ff0055")));
        let found = defects(&doc);
        assert!(
            !found.iter().any(|d| d.code == "LOOK-DRIFT"),
            "without a stated look there is nothing to drift from"
        );
    }

    #[test]
    fn unbundled_font_is_caught() {
        let mut doc = Doc::starter();
        doc.comps.get_mut("main").unwrap().layers[2]
            .text
            .as_mut()
            .unwrap()
            .font = "Helvetica".into();
        let found = defects(&doc);
        assert!(found
            .iter()
            .any(|d| d.code == "TYPE-FAKE" && d.evidence["reason"] == "font not bundled"));
    }

    #[test]
    fn opacity_change_does_not_break_checks() {
        let mut doc = Doc::starter();
        doc.comps.get_mut("main").unwrap().layers[2].opacity = Prop::number(0.4);
        let _ = defects(&doc);
    }

    fn retimed_clip(keyframed: bool, with_audio: bool, audio_layer: bool) -> Doc {
        use kinema_doc::{Asset, Keyframe, LayerKind, MediaInfo, MediaOpts};
        let mut doc = Doc::starter();
        doc.assets.insert(
            "clip".into(),
            Asset {
                tier: None,
                id: "clip".into(),
                kind: "video".into(),
                path: "assets/clip.mp4".into(),
                digest: "aaaa".into(),
                licence: None,
                compose: None,
                media: Some(MediaInfo {
                    channels: with_audio.then_some(2),
                    ..MediaInfo::default()
                }),
            },
        );
        let base = Doc::starter().comps["main"].layers[0].clone();
        let mut v = base.clone();
        v.id = "clip".into();
        v.kind = LayerKind::Video;
        v.solid = None;
        v.source = Some("clip".into());
        v.duration = 5.0;
        v.media = Some(MediaOpts {
            time: Some(if keyframed {
                Prop::keyframed(
                    vec![
                        Keyframe {
                            t: 0.0,
                            v: json!(0.0),
                        },
                        Keyframe {
                            t: 5.0,
                            v: json!(2.0),
                        },
                    ],
                    None,
                )
            } else {
                Prop::number(1.0)
            }),
            ..MediaOpts::default()
        });
        let c = doc.comps.get_mut("main").unwrap();
        c.layers.push(v);
        if audio_layer {
            let mut a = base;
            a.id = "sound".into();
            a.kind = LayerKind::Audio;
            a.solid = None;
            a.source = Some("clip".into());
            a.duration = 5.0;
            a.audio = Some(kinema_doc::AudioClip::default());
            c.layers.push(a);
        }
        doc
    }

    #[test]
    fn a_ramped_clip_with_sound_raises_retime_audio_and_nothing_else_does() {
        let hit = |d: &Doc| defects(d).into_iter().any(|x| x.code == "RETIME-AUDIO");
        assert!(
            hit(&retimed_clip(true, true, false)),
            "channels on the asset"
        );
        assert!(
            hit(&retimed_clip(true, false, true)),
            "an audio layer on the same asset"
        );
        assert!(
            !hit(&retimed_clip(false, true, true)),
            "a constant time is not a ramp"
        );
        assert!(
            !hit(&retimed_clip(true, false, false)),
            "no sound, nothing to disagree"
        );
    }
}
