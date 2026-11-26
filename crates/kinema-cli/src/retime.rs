//! `kin retime`: the set-prop ops that give a video layer a keyframed `media.time` ramp, a
//! reverse or a freeze. Each key is absolute and read from the layer as it is now, so the
//! ops describe the result whatever the layer already does. Nothing is written here;
//! `kin apply --ops` applies them.
//!
//! Times in `media.time` are layer-local seconds. A freeze inserts its duration into the
//! clip: the layer grows by that much and the rest of the clip plays after the hold.

use kinema_doc::{Doc, Ease, EvalError, Keyframe, LayerKind, MediaOpts, Op, Prop};
use serde_json::{json, Value};

/// What the retime does to the layer's source time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spec {
    /// Playback rate moves from `from` to `to` over the window (1 is real time).
    Ramp { from: f64, to: f64 },
    /// Hold the source frame at comp second `at` for `duration` seconds, then resume.
    Freeze { at: f64, duration: f64 },
    /// Play the window backwards.
    Reverse,
}

/// A request the document cannot take, with the code and the remedy.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub code: &'static str,
    pub message: String,
    pub hint: String,
}

fn refuse(code: &'static str, message: impl Into<String>, hint: impl Into<String>) -> Refusal {
    Refusal {
        code,
        message: message.into(),
        hint: hint.into(),
    }
}

/// The emitted ops and what they produce.
#[derive(Debug, Clone)]
pub struct Plan {
    pub ops: Vec<Value>,
    pub keys: usize,
    pub source_min: f64,
    pub source_max: f64,
    pub duration_after: f64,
    pub source_duration: Option<f64>,
}

impl Plan {
    pub fn to_json(&self) -> Value {
        json!({
            "keys": self.keys,
            "source_seconds": {"min": round(self.source_min), "max": round(self.source_max)},
            "source_duration_s": self.source_duration,
            "beyond_clip": self.source_duration.is_some_and(|d| self.source_max > d + 1e-6),
            "layer_duration_after": round(self.duration_after),
        })
    }
}

fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn source_at(opts: &MediaOpts, t: f64, doc: &Doc) -> Result<f64, Refusal> {
    opts.source_seconds(t, doc).map_err(eval_refusal)
}

fn eval_refusal(e: EvalError) -> Refusal {
    refuse(
        "retime-eval",
        format!("the current media mapping cannot be read: {e}"),
        "fix the media.time or media.speed property first",
    )
}

fn set_prop(path: String, value: Prop, reason: &str) -> Result<Value, Refusal> {
    serde_json::to_value(Op::SetProp {
        path,
        value,
        reason: reason.to_string(),
    })
    .map_err(|e| refuse("retime-encode", e.to_string(), "report this as a bug"))
}

/// Plan the ops for one retime. `at` and `duration` are comp seconds for a ramp or a
/// reverse (both default to the whole layer); `ease` shapes a ramp's speed change.
pub fn plan(
    doc: &Doc,
    comp: &str,
    layer_id: &str,
    spec: Spec,
    at: Option<f64>,
    duration: Option<f64>,
    ease: Option<&str>,
) -> Result<Plan, Refusal> {
    let c = doc.comp(comp).map_err(|e| {
        refuse(
            "retime-comp-unknown",
            format!("no comp `{comp}`: {e}"),
            "check the comp id against kin check",
        )
    })?;
    let layer = c.layers.iter().find(|l| l.id == layer_id).ok_or_else(|| {
        refuse(
            "retime-layer-unknown",
            format!("no layer `{layer_id}` in comp `{comp}`"),
            "check the layer id against kin check",
        )
    })?;
    if layer.kind != LayerKind::Video {
        return Err(refuse(
            "retime-not-video",
            format!("layer `{layer_id}` is not a video layer; only video picture is retimed"),
            "retime a video layer; an image has no time to remap",
        ));
    }
    if ease.is_some() && !matches!(spec, Spec::Ramp { .. }) {
        return Err(refuse(
            "retime-ease-unused",
            "--ease shapes a ramp's speed change and means nothing for a freeze or a reverse",
            "drop --ease, or use --ramp",
        ));
    }
    let src = layer.source.as_deref().ok_or_else(|| {
        refuse(
            "retime-no-source",
            format!("layer `{layer_id}` has no source asset"),
            "use set-media to name a video asset first",
        )
    })?;
    let asset = doc.assets.get(src).ok_or_else(|| {
        refuse(
            "retime-no-asset",
            format!("layer `{layer_id}` points at `{src}`, which is not an asset"),
            "record it with kin asset add",
        )
    })?;

    let len = layer.duration;
    let start = layer.start;
    let fps = doc.fps.as_f64();
    let opts = layer.media.clone().unwrap_or_default();
    let base = |t: f64| source_at(&opts, t, doc);

    // Window in layer-local seconds, and the end of the time the new keys cover.
    let (a, d, end) = match spec {
        Spec::Freeze {
            at: t,
            duration: dur,
        } => {
            if at.is_some() || duration.is_some() {
                return Err(refuse(
                    "retime-window-given-twice",
                    "--freeze carries its own at and duration; --at and --duration do not apply",
                    "write the freeze as --freeze <at>:<duration>",
                ));
            }
            if !dur.is_finite() || dur <= 0.0 {
                return Err(refuse(
                    "retime-duration",
                    "a freeze needs a positive duration",
                    "write --freeze <at>:<duration> with seconds",
                ));
            }
            let a = t - start;
            if !(0.0..=len).contains(&a) {
                return Err(refuse(
                    "retime-window",
                    format!("the freeze at {t} s is outside layer `{layer_id}`"),
                    format!("choose a time between {start} and {} s", start + len),
                ));
            }
            (a, dur, len + dur)
        }
        Spec::Ramp { .. } | Spec::Reverse => {
            let a = at.map(|t| t - start).unwrap_or(0.0);
            let d = duration.unwrap_or(len - a);
            if !d.is_finite() || d <= 0.0 || a < -1e-9 || a + d > len + 1e-9 {
                return Err(refuse(
                    "retime-window",
                    format!("the window does not fit inside layer `{layer_id}` ({len} s)"),
                    "pass --at and --duration inside the layer",
                ));
            }
            (a.max(0.0), d, len)
        }
    };

    if let Spec::Ramp { from, to } = spec {
        if !from.is_finite() || !to.is_finite() || from < 0.0 || to < 0.0 {
            return Err(refuse(
                "retime-speed",
                "ramp speeds must be finite and not negative",
                "use --reverse to play backwards",
            ));
        }
    }
    let ease_curve = Ease::parse(ease.or(Some("linear")));

    // Breakpoints: every frame of the output, plus the window edges, so the linear keys
    // between them land exactly on the frames and the window boundaries.
    let h = 1.0 / fps;
    let mut ts: Vec<f64> = Vec::new();
    let n = (end / h).ceil() as usize;
    for i in 0..=n {
        ts.push((i as f64 * h).min(end));
    }
    ts.push(a);
    ts.push(a + d);
    ts.push(end);
    ts.sort_by(f64::total_cmp);
    ts.dedup_by(|x, y| (*x - *y).abs() < 1e-9);

    let mut keys = Vec::with_capacity(ts.len());
    match spec {
        Spec::Freeze { .. } => {
            let held = base(a)?;
            for &t in &ts {
                let v = if t < a {
                    base(t)?
                } else if t <= a + d {
                    held
                } else {
                    base(t - d)?
                };
                keys.push((t, v));
            }
        }
        Spec::Reverse => {
            for &t in &ts {
                let v = if t >= a && t <= a + d {
                    base(a + (a + d) - t)?
                } else {
                    base(t)?
                };
                keys.push((t, v));
            }
        }
        Spec::Ramp { from, to } => {
            let speed_at = |t: f64| {
                let u = ((t - a) / d).clamp(0.0, 1.0);
                from + (to - from) * ease_curve.apply(u)
            };
            let base_end = base(a + d)?;
            let mut cur_t = a;
            let mut cur_s = base(a)?;
            for &t in &ts {
                let v = if t < a {
                    base(t)?
                } else if t <= a + d {
                    if t > cur_t {
                        cur_s += 0.5 * (speed_at(cur_t) + speed_at(t)) * (t - cur_t);
                        cur_t = t;
                    }
                    cur_s
                } else {
                    // After the ramp the clip carries on at its own rate from where it is.
                    cur_s + (base(t)? - base_end)
                };
                keys.push((t, v));
            }
        }
    }

    let source_min = keys.iter().map(|k| k.1).fold(f64::INFINITY, f64::min);
    let source_max = keys.iter().map(|k| k.1).fold(f64::NEG_INFINITY, f64::max);
    let key_count = keys.len();
    let prop = Prop::keyframed(
        keys.into_iter()
            .map(|(t, v)| Keyframe { t, v: json!(v) })
            .collect(),
        None,
    );

    let layer_path = format!("comp:{comp}/layer:{layer_id}");
    let label = match spec {
        Spec::Ramp { from, to } => format!("ramp {from}:{to}"),
        Spec::Freeze {
            at: t,
            duration: dur,
        } => format!("freeze {t}:{dur}"),
        Spec::Reverse => "reverse".to_string(),
    };
    let reason = format!("retime {label} on `{layer_id}`");
    let mut ops = Vec::new();
    if layer.media.is_none() {
        let default = serde_json::to_value(MediaOpts::default())
            .map_err(|e| refuse("retime-encode", e.to_string(), "report this as a bug"))?;
        ops.push(set_prop(
            format!("{layer_path}/media"),
            Prop::constant(default),
            &reason,
        )?);
    }
    ops.push(set_prop(format!("{layer_path}/media.time"), prop, &reason)?);
    let duration_after = end;
    if matches!(spec, Spec::Freeze { .. }) {
        ops.push(set_prop(
            format!("{layer_path}/duration"),
            Prop::number(duration_after),
            &reason,
        )?);
    }

    Ok(Plan {
        ops,
        keys: key_count,
        source_min,
        source_max,
        duration_after,
        source_duration: asset.media.as_ref().and_then(|m| m.duration_s),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinema_doc::{Asset, MediaInfo};

    fn video_doc(media: Option<MediaOpts>) -> Doc {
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
                    duration_s: Some(10.0),
                    ..MediaInfo::default()
                }),
            },
        );
        let mut l = Doc::starter().comps["main"].layers[0].clone();
        l.id = "clip".into();
        l.kind = LayerKind::Video;
        l.solid = None;
        l.source = Some("clip".into());
        l.start = 0.0;
        l.duration = 4.0;
        l.media = media;
        doc.comps.get_mut("main").unwrap().layers.push(l);
        doc
    }

    fn apply_all(doc: &mut Doc, ops: &[Value]) {
        for op in ops {
            let op: Op = serde_json::from_value(op.clone()).expect("op parses");
            doc.apply(&op).expect("op applies");
        }
    }

    fn sample(doc: &Doc, t: f64) -> f64 {
        let l = &doc.comps["main"]
            .layers
            .iter()
            .find(|l| l.id == "clip")
            .unwrap();
        l.media
            .clone()
            .unwrap_or_default()
            .source_seconds(t, doc)
            .unwrap()
    }

    #[test]
    fn a_ramp_from_real_time_to_half_speed_slows_the_source() {
        let mut doc = video_doc(None);
        let plan = plan(
            &doc,
            "main",
            "clip",
            Spec::Ramp { from: 1.0, to: 0.5 },
            None,
            None,
            None,
        )
        .unwrap();
        assert_eq!(plan.ops.len(), 2, "media default then media.time");
        apply_all(&mut doc, &plan.ops);
        assert!(sample(&doc, 0.0).abs() < 1e-6);
        // Mean speed 0.75 over the first 4 s: source reaches about 3 s.
        assert!(
            (sample(&doc, 4.0) - 3.0).abs() < 0.02,
            "{}",
            sample(&doc, 4.0)
        );
        // Speed is decreasing: the second half advances less than the first.
        assert!(sample(&doc, 2.0) > 1.0 && sample(&doc, 2.0) < 2.0);
    }

    #[test]
    fn a_reverse_plays_the_source_backwards_frame_by_frame() {
        let mut doc = video_doc(None);
        let plan = plan(&doc, "main", "clip", Spec::Reverse, None, None, None).unwrap();
        apply_all(&mut doc, &plan.ops);
        let fps = doc.fps.as_f64();
        let seq: Vec<f64> = (0..(2.0 * fps) as u32)
            .map(|f| sample(&doc, doc.frame_time(f)))
            .collect();
        assert!(seq.windows(2).all(|w| w[1] < w[0]), "{seq:?}");
        assert!((seq[0] - 4.0).abs() < 1e-6);
    }

    #[test]
    fn a_freeze_holds_one_source_instant_then_resumes_and_grows_the_layer() {
        let mut doc = video_doc(None);
        let plan = plan(
            &doc,
            "main",
            "clip",
            Spec::Freeze {
                at: 1.0,
                duration: 1.0,
            },
            None,
            None,
            None,
        )
        .unwrap();
        assert_eq!(plan.duration_after, 5.0);
        apply_all(&mut doc, &plan.ops);
        let fps = doc.fps.as_f64();
        let held: Vec<f64> = (0..(0.9 * fps) as u32)
            .map(|f| sample(&doc, 1.0 + 0.9 * f as f64 / fps))
            .collect();
        assert!(held.iter().all(|&s| (s - 1.0).abs() < 1e-6), "{held:?}");
        assert!(
            (sample(&doc, 2.5) - 1.5).abs() < 1e-6,
            "resumes after the hold"
        );
        assert_eq!(
            doc.comps["main"]
                .layers
                .iter()
                .find(|l| l.id == "clip")
                .unwrap()
                .duration,
            5.0
        );
    }

    #[test]
    fn an_absent_media_adds_default_media_first_and_an_existing_one_does_not() {
        let doc = video_doc(None);
        let p = plan(&doc, "main", "clip", Spec::Reverse, None, None, None).unwrap();
        assert_eq!(p.ops.len(), 2);
        let doc2 = video_doc(Some(MediaOpts {
            speed: 2.0,
            ..MediaOpts::default()
        }));
        let p2 = plan(&doc2, "main", "clip", Spec::Reverse, None, None, None).unwrap();
        assert_eq!(p2.ops.len(), 1);
    }

    #[test]
    fn a_non_video_layer_or_a_bad_window_is_refused_with_a_code() {
        let doc = video_doc(None);
        let e = plan(&doc, "main", "missing", Spec::Reverse, None, None, None).unwrap_err();
        assert_eq!(e.code, "retime-layer-unknown");
        let e = plan(
            &doc,
            "main",
            "clip",
            Spec::Ramp { from: 1.0, to: 0.5 },
            Some(3.0),
            Some(5.0),
            None,
        )
        .unwrap_err();
        assert_eq!(e.code, "retime-window");
        let e = plan(
            &doc,
            "main",
            "clip",
            Spec::Reverse,
            None,
            None,
            Some("bezier"),
        )
        .unwrap_err();
        assert_eq!(e.code, "retime-ease-unused");
    }

    #[test]
    fn the_emitted_ops_leave_a_checkable_document() {
        let mut doc = video_doc(None);
        let plan = plan(&doc, "main", "clip", Spec::Reverse, None, None, None).unwrap();
        apply_all(&mut doc, &plan.ops);
        // No audio on this clip, so no advisory fires and nothing is refused.
        let defects = kinema_checks::run(&doc, "main", None);
        assert!(!defects.iter().any(|d| d.code == "RETIME-AUDIO"));
        assert_eq!(plan.to_json()["keys"], json!(plan.keys));
    }
}
