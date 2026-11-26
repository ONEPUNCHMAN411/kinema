//! LOUD: the loudness of the audio a comp actually plays.
//!
//! The measurement is the authored timeline, the one `kin video --audio raw` would render:
//! each audio layer is trimmed and faded exactly as the renderer does, placed at its start,
//! and summed by role. `kin video --audio mix` levels dialogue and beds itself, so a mixed
//! render passes the level checks by construction; this detector judges what the document
//! asks for, which is what a reviewer would hear without the mix.
//!
//! Thresholds, from the mix's own targets:
//! - dialogue within 1 LU of −14 LUFS (YouTube) or −16 LUFS (podcast);
//! - bed at least 6 LU under dialogue, to within 0.5 LU;
//! - beds duck at least 3 dB while dialogue is active (advisory: no remedy is a single op);
//! - the summed timeline's true peak at or under −1 dBTP (an error, not a warning).
//!
//! Remedies are `set-prop` on `audio.gain_db`, one layer per defect, so the fixpoint can
//! re-measure after each step. Only top-level audio layers are measured; audio inside a
//! nested comp is outside this detector's reach.

use crate::{set_prop, Defect};
use kinema_audio::mix::{track_true_peak_dbtp, Target, CEILING_DBTP};
use kinema_audio::timeline::{prepare_clip, sum_clips, ClipSpec};
use kinema_audio::{integrated_lufs, Wav};
use kinema_doc::{Asset, AudioRole, Doc, LayerKind};
use serde_json::json;

/// Turns an asset into decoded audio. The caller owns the file system; the detector only
/// asks for samples, so the checks crate stays free of I/O.
pub type Decoder<'a> = &'a dyn Fn(&Asset) -> Result<Wav, String>;

const DIALOGUE_TOLERANCE_LU: f64 = 1.0;
const BED_UNDER_LU: f64 = 6.0;
const BED_TOLERANCE_LU: f64 = 0.5;
const DUCK_MIN_DB: f64 = 3.0;
const DUCK_WINDOW_S: f64 = 0.1;
/// The mix's own duck threshold: dialogue above this counts as active.
const DUCK_ACTIVE_DBFS: f64 = -50.0;
/// A bed window quieter than this is silence, and says nothing about ducking.
const DUCK_SILENT_DBFS: f64 = -70.0;
const DUCK_MIN_WINDOWS: usize = 5;
/// Lowering the loudest layer by the overshoot alone can land exactly on the ceiling; a
/// tenth of a dB keeps the re-measured peak under it.
const TRUE_PEAK_MARGIN_DB: f64 = 0.1;

/// One audio layer after trimming and fading, placed on the comp timeline.
pub(crate) struct Placed {
    pub(crate) layer: String,
    pub(crate) role: AudioRole,
    pub(crate) gain_db: f64,
    pub(crate) start: f64,
    /// The layer's own true peak, which picks the layer to lower when the sum overshoots.
    pub(crate) tp: Option<f64>,
    pub(crate) wav: Wav,
}

pub(crate) fn place(doc: &Doc, comp: &str, decode: Decoder) -> Result<Vec<Placed>, String> {
    let Ok(c) = doc.comp(comp) else {
        return Err(format!("no comp named `{comp}`"));
    };
    let mut out = Vec::new();
    for layer in c.layers.iter().filter(|l| l.kind == LayerKind::Audio) {
        let (Some(clip), Some(src)) = (&layer.audio, &layer.source) else {
            continue;
        };
        let Some(asset) = doc.assets.get(src) else {
            continue;
        };
        let wav = decode(asset)?;
        let prepared = prepare_clip(
            &wav,
            &ClipSpec {
                offset: clip.offset,
                duration: layer.duration,
                gain_db: clip.gain_db,
                fade_in: clip.fade_in,
                fade_out: clip.fade_out,
            },
        )
        .map_err(|e| e.message)?;
        out.push(Placed {
            layer: layer.id.clone(),
            role: clip.role,
            gain_db: clip.gain_db,
            start: layer.start.max(0.0),
            tp: track_true_peak_dbtp(&prepared),
            wav: prepared,
        });
    }
    Ok(out)
}

/// The placed clips of one or more layers summed to a track the length of the comp.
/// `None` when there is nothing to sum.
pub(crate) fn bus(placed: &[&Placed], duration: f64) -> Result<Option<Wav>, String> {
    if placed.is_empty() {
        return Ok(None);
    }
    let clips: Vec<(Wav, f64)> = placed.iter().map(|p| (p.wav.clone(), p.start)).collect();
    sum_clips(&clips, duration)
        .map(|(w, _)| Some(w))
        .map_err(|e| e.message)
}

pub(crate) fn window_db(w: &Wav, start_frame: usize, len: usize) -> f64 {
    let ch = w.channels.max(1) as usize;
    let s = &w.samples[start_frame * ch..(start_frame + len) * ch];
    let ms = s.iter().map(|&x| f64::from(x) * f64::from(x)).sum::<f64>() / s.len() as f64;
    10.0 * (ms + 1e-30).log10()
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len() as f64
}

/// How many dB the bed drops while dialogue is active, measured in 100 ms windows: the mean
/// bed level in quiet windows minus the mean in active ones. `None` without enough of both.
fn duck_depth(dia: &Wav, bed: &Wav) -> Option<f64> {
    let win = ((f64::from(dia.sample_rate) * DUCK_WINDOW_S).round() as usize).max(1);
    let frames = dia.frames().min(bed.frames());
    let (mut active, mut quiet) = (Vec::new(), Vec::new());
    let mut start = 0;
    while start + win <= frames {
        let bed_db = window_db(bed, start, win);
        if bed_db > DUCK_SILENT_DBFS {
            if window_db(dia, start, win) > DUCK_ACTIVE_DBFS {
                active.push(bed_db);
            } else {
                quiet.push(bed_db);
            }
        }
        start += win;
    }
    if active.len() < DUCK_MIN_WINDOWS || quiet.len() < DUCK_MIN_WINDOWS {
        return None;
    }
    Some(mean(&quiet) - mean(&active))
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn finding(
    comp: &str,
    layer: Option<&str>,
    severity: &'static str,
    evidence: serde_json::Value,
    hint: String,
    fix_op: Option<serde_json::Value>,
) -> Defect {
    Defect {
        code: "LOUD",
        severity,
        comp: comp.into(),
        layer: layer.map(str::to_string),
        frame: None,
        evidence,
        hint,
        fix_op,
    }
}

/// Measure the comp's audio and report what is off. Silently does nothing when a file cannot
/// be decoded: the render reports that failure itself, and a loudness verdict on a partial
/// mix would be a guess.
pub(crate) fn loud(doc: &Doc, comp: &str, decode: Decoder, out: &mut Vec<Defect>) {
    let Ok(c) = doc.comp(comp) else { return };
    if c.duration <= 0.0 {
        return;
    }
    let Ok(placed) = place(doc, comp, decode) else {
        return;
    };
    if placed.is_empty() {
        return;
    }
    let dur = c.duration;
    let dialogue: Vec<&Placed> = placed
        .iter()
        .filter(|p| p.role == AudioRole::Dialogue)
        .collect();
    let bed: Vec<&Placed> = placed.iter().filter(|p| p.role == AudioRole::Bed).collect();
    let all: Vec<&Placed> = placed.iter().collect();
    let (Ok(dia_bus), Ok(bed_bus), Ok(all_bus)) =
        (bus(&dialogue, dur), bus(&bed, dur), bus(&all, dur))
    else {
        return;
    };
    let dia_lufs = dia_bus.as_ref().and_then(integrated_lufs);
    let bed_lufs = bed_bus.as_ref().and_then(integrated_lufs);

    if let (Some(d), Some(first)) = (dia_lufs, dialogue.first()) {
        let targets = [Target::Youtube.lufs(), Target::Podcast.lufs()];
        let target = targets
            .into_iter()
            .min_by(|a, b| (a - d).abs().total_cmp(&(b - d).abs()))
            .unwrap_or(targets[0]);
        let dev = d - target;
        if dev.abs() > DIALOGUE_TOLERANCE_LU {
            out.push(finding(
                comp,
                Some(&first.layer),
                "warn",
                json!({
                    "measure": "dialogue_lufs",
                    "value": round2(d),
                    "nearest_target_lufs": target,
                    "targets_lufs": targets,
                    "deviation_lu": round2(dev),
                    "tolerance_lu": DIALOGUE_TOLERANCE_LU,
                }),
                format!(
                    "dialogue measures {d:.1} LUFS; {target} LUFS is the target for this platform"
                ),
                Some(set_prop(
                    format!("comp:{comp}/layer:{}/audio.gain_db", first.layer),
                    json!(first.gain_db - dev),
                    &format!("bring dialogue to {target} LUFS"),
                )),
            ));
        }
    }

    if let (Some(d), Some(b), Some(first)) = (dia_lufs, bed_lufs, bed.first()) {
        let gap = d - b;
        if gap < BED_UNDER_LU - BED_TOLERANCE_LU {
            out.push(finding(
                comp,
                Some(&first.layer),
                "warn",
                json!({
                    "measure": "bed_under_dialogue_lu",
                    "value": round2(gap),
                    "required": BED_UNDER_LU,
                    "tolerance_lu": BED_TOLERANCE_LU,
                }),
                format!("the bed sits {gap:.1} LU under dialogue; it should sit {BED_UNDER_LU} LU under"),
                Some(set_prop(
                    format!("comp:{comp}/layer:{}/audio.gain_db", first.layer),
                    json!(first.gain_db + (gap - BED_UNDER_LU)),
                    "lower the bed to 6 LU under dialogue",
                )),
            ));
        }
    }

    if let (Some(dw), Some(bw)) = (dia_bus.as_ref(), bed_bus.as_ref()) {
        if let Some(depth) = duck_depth(dw, bw) {
            if depth < DUCK_MIN_DB {
                out.push(finding(
                    comp,
                    None,
                    "warn",
                    json!({
                        "measure": "duck_depth_db",
                        "value": round2(depth),
                        "required": DUCK_MIN_DB,
                        "reason": "ducking",
                    }),
                    format!("the bed drops {depth:.1} dB while dialogue plays; duck it by at least {DUCK_MIN_DB} dB"),
                    // A duck is an envelope, not a gain: the document has no single op that
                    // states one, so this stays advisory.
                    None,
                ));
            }
        }
    }

    if let Some(tp) = all_bus.as_ref().and_then(track_true_peak_dbtp) {
        if tp > CEILING_DBTP {
            let loudest = placed.iter().max_by(|a, b| {
                a.tp.unwrap_or(f64::MIN)
                    .total_cmp(&b.tp.unwrap_or(f64::MIN))
            });
            if let Some(loudest) = loudest {
                let over = tp - CEILING_DBTP + TRUE_PEAK_MARGIN_DB;
                out.push(finding(
                    comp,
                    Some(&loudest.layer),
                    "error",
                    json!({
                        "measure": "true_peak_dbtp",
                        "value": round2(tp),
                        "ceiling_dbtp": CEILING_DBTP,
                    }),
                    format!(
                        "the timeline peaks at {tp:.2} dBTP; the ceiling is {CEILING_DBTP} dBTP"
                    ),
                    Some(set_prop(
                        format!("comp:{comp}/layer:{}/audio.gain_db", loudest.layer),
                        json!(loudest.gain_db - over),
                        "lower the loudest audio layer under the true-peak ceiling",
                    )),
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testkit::{doc_with, sine, stub};
    use super::*;

    fn loud_of(doc: &Doc, decode: Decoder) -> Vec<Defect> {
        let mut out = Vec::new();
        loud(doc, "main", decode, &mut out);
        out
    }

    fn apply_fix(doc: &mut Doc, d: &Defect) {
        let op: kinema_doc::Op = serde_json::from_value(d.fix_op.clone().unwrap()).unwrap();
        doc.apply(&op).unwrap();
    }

    #[test]
    fn a_sine_measures_what_kinema_audio_measures_and_near_its_level() {
        // A 0.1 peak sine is about -20 LUFS. The detector must read the same number kinema-audio
        // does, and that number must sit where the K-weighted level of the sine puts it.
        let doc = doc_with(&[("vo", AudioRole::Dialogue, "vo", 0.0, 3.0)]);
        let decode = stub(vec![("vo", 0.1, 3.0)]);
        let d: Decoder = &decode;
        let found = loud_of(&doc, d);
        let dev = found
            .iter()
            .find(|f| f.evidence["measure"] == "dialogue_lufs")
            .expect("a -20 LUFS dialogue is off target");
        let value = dev.evidence["value"].as_f64().unwrap();
        let reference = integrated_lufs(&sine(0.1, 3.0)).unwrap();
        assert!((value - reference).abs() < 0.01, "{value} vs {reference}");
        assert!(value > -21.0 && value < -19.0, "{value}");
    }

    #[test]
    fn dialogue_off_target_is_caught_and_its_fix_lands_on_target() {
        let mut doc = doc_with(&[("vo", AudioRole::Dialogue, "vo", 0.0, 3.0)]);
        let decode = stub(vec![("vo", 0.1, 3.0)]);
        let d: Decoder = &decode;
        let found = loud_of(&doc, d);
        let fix = found
            .iter()
            .find(|f| f.evidence["measure"] == "dialogue_lufs")
            .expect("dialogue LOUD");
        assert_eq!(fix.layer.as_deref(), Some("vo"));
        apply_fix(&mut doc, fix);
        let gain = doc.comps["main"].layers[0].audio.as_ref().unwrap().gain_db;
        // About -20 LUFS, and -16 is the nearer target, so the lift is about 4 dB.
        assert!(
            gain > 3.0 && gain < 5.0,
            "gain {gain} should lift -20 toward -16"
        );
        assert!(
            !loud_of(&doc, d)
                .iter()
                .any(|f| f.evidence["measure"] == "dialogue_lufs"),
            "the corrected dialogue should sit on target"
        );
    }

    #[test]
    fn a_bed_too_close_to_dialogue_is_lowered_to_six_lu_under() {
        let mut doc = doc_with(&[
            ("vo", AudioRole::Dialogue, "vo", 0.0, 3.0),
            ("bg", AudioRole::Bed, "bg", 0.0, 3.0),
        ]);
        // Dialogue near -14 LUFS; the bed is 4 LU under it.
        let decode = stub(vec![
            ("vo", 0.2, 3.0),
            ("bg", 0.2 * 10f64.powf(-4.0 / 20.0), 3.0),
        ]);
        let d: Decoder = &decode;
        let found = loud_of(&doc, d);
        let bed = found
            .iter()
            .find(|f| f.evidence["measure"] == "bed_under_dialogue_lu")
            .expect("a bed 4 LU under dialogue is too close");
        assert_eq!(bed.layer.as_deref(), Some("bg"));
        assert!((bed.evidence["value"].as_f64().unwrap() - 4.0).abs() < 0.3);
        apply_fix(&mut doc, bed);
        assert!(!loud_of(&doc, d)
            .iter()
            .any(|f| f.evidence["measure"] == "bed_under_dialogue_lu"));
    }

    #[test]
    fn a_timeline_over_the_true_peak_ceiling_is_an_error_and_its_fix_clears_it() {
        let mut doc = doc_with(&[("boom", AudioRole::Sfx, "boom", 0.0, 3.0)]);
        // A 1.2 peak sine is about +1.6 dBTP: over the ceiling with no dialogue to judge.
        let decode = stub(vec![("boom", 1.2, 3.0)]);
        let d: Decoder = &decode;
        let found = loud_of(&doc, d);
        let tp = found
            .iter()
            .find(|f| f.evidence["measure"] == "true_peak_dbtp")
            .expect("true-peak LOUD");
        assert_eq!(tp.severity, "error");
        assert!(tp.evidence["value"].as_f64().unwrap() > -1.0);
        apply_fix(&mut doc, tp);
        assert!(!loud_of(&doc, d)
            .iter()
            .any(|f| f.evidence["measure"] == "true_peak_dbtp"));
    }

    #[test]
    fn a_bed_that_never_ducks_under_dialogue_is_advisory() {
        // Dialogue for 1.5 s, then silence; a steady bed underneath the whole time.
        let doc = doc_with(&[
            ("vo", AudioRole::Dialogue, "vo", 0.0, 1.5),
            ("bg", AudioRole::Bed, "bg", 0.0, 3.0),
        ]);
        let decode = stub(vec![("vo", 0.2, 1.5), ("bg", 0.05, 3.0)]);
        let d: Decoder = &decode;
        let found = loud_of(&doc, d);
        let duck = found
            .iter()
            .find(|f| f.evidence["reason"] == "ducking")
            .expect("a bed that does not duck is reported");
        assert!(duck.fix_op.is_none());
        assert!(duck.evidence["value"].as_f64().unwrap() < DUCK_MIN_DB);
    }

    #[test]
    fn a_comp_without_audio_is_not_policed_for_loudness() {
        let doc = Doc::starter();
        let decode = stub(vec![]);
        let d: Decoder = &decode;
        assert!(loud_of(&doc, d).is_empty());
    }
}

#[cfg(test)]
pub(crate) mod testkit {
    use super::*;
    use kinema_audio::SampleFormat;
    use kinema_doc::{AudioClip, Doc, Layer};

    /// A stereo 1 kHz sine at peak amplitude `amp`, `seconds` long.
    pub(crate) fn sine(amp: f64, seconds: f64) -> Wav {
        let rate = 48_000u32;
        let frames = (seconds * f64::from(rate)) as usize;
        let mut samples = Vec::with_capacity(frames * 2);
        for n in 0..frames {
            let t = n as f64 / f64::from(rate);
            let v = (amp * (std::f64::consts::TAU * 1000.0 * t).sin()) as f32;
            samples.push(v);
            samples.push(v);
        }
        Wav {
            sample_rate: rate,
            channels: 2,
            bits: 32,
            format: SampleFormat::Float,
            samples,
        }
    }

    /// Stub decoder: each asset id maps to (peak amplitude, seconds of audio).
    pub(crate) fn stub(
        table: Vec<(&'static str, f64, f64)>,
    ) -> impl Fn(&Asset) -> Result<Wav, String> {
        move |a: &Asset| {
            table
                .iter()
                .find(|t| t.0 == a.id)
                .map(|t| sine(t.1, t.2))
                .ok_or_else(|| format!("no stub for {}", a.id))
        }
    }

    /// A 3 s comp holding only the given audio layers: (layer id, role, asset, start, length).
    pub(crate) fn doc_with(layers: &[(&str, AudioRole, &str, f64, f64)]) -> Doc {
        let mut doc = Doc::starter();
        let base = doc.comps["main"].layers[0].clone();
        let mut out: Vec<Layer> = Vec::new();
        for (id, role, asset, start, duration) in layers {
            let mut l: Layer = base.clone();
            l.id = (*id).into();
            l.kind = LayerKind::Audio;
            l.solid = None;
            l.shape = None;
            l.text = None;
            l.source = Some((*asset).into());
            l.audio = Some(AudioClip {
                role: *role,
                ..AudioClip::default()
            });
            l.start = *start;
            l.duration = *duration;
            out.push(l);
            doc.assets.insert(
                (*asset).into(),
                Asset {
                    tier: None,
                    id: (*asset).into(),
                    kind: "audio".into(),
                    path: format!("{asset}.wav"),
                    digest: String::new(),
                    licence: None,
                    compose: None,
                    media: None,
                },
            );
        }
        let comp = doc.comps.get_mut("main").unwrap();
        comp.layers = out;
        comp.duration = 3.0;
        doc
    }
}
