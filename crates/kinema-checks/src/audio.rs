//! AUDIO-FLAT, AUDIO-THIN, AUDIO-BEEP, AUDIO-DRY and AUDIO-SAME: the sound itself, not the mix.
//!
//! `kin audio audit` grades one file and `kin audio master` reports a mastered mix. This puts the
//! same verdict into `kin check`, over the comp's own audio layers, so a film whose sounds fail the
//! graders fails the check that gates a release — the plan's Phase 6, wired rather than described.
//!
//! The per-sound codes come from `kinema_audio::master::audit`; AUDIO-SAME and the comp-level
//! AUDIO-FLAT are decided here, because they only mean anything across several cues.
//!
//! Severity is `error`: these are the numbers the mix exists to protect, and a warning that never
//! fails anything is a comment.

use crate::loud::{bus, place, Decoder};
use crate::Defect;
use kinema_audio::hear::hear;
use kinema_audio::master::{audit as audit_sound, MIN_LRA_LU};
use kinema_audio::Wav;
use kinema_doc::{AudioRole, Doc, LayerKind};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// One audio layer, decoded.
struct Sound {
    layer: String,
    role: AudioRole,
    /// The sourcing role the cue was picked for, when the document records one.
    cue: Option<String>,
    /// The asset's digest, which is what "the same sound twice" means.
    digest: String,
    asset: String,
    /// Where the layer sits and which part of the file it plays, so a bed cut in two around a
    /// hole can be told from a bed looped by accident.
    start: f64,
    offset: f64,
    duration: f64,
    wav: Wav,
}

/// Two layers are pieces of one performance when the second carries on further into the same file,
/// by the same amount it carries on further along the timeline.
fn contiguous(a: &Sound, b: &Sound) -> bool {
    // The second piece resumes later in the file by exactly as much as it resumes later on the
    // timeline. A bed looped from its own head moves forward in time but not in the file, so it
    // does not qualify and stays a repeat.
    let (x, y) = if b.start >= a.start { (a, b) } else { (b, a) };
    let dt = y.start - (x.start + x.duration);
    let df = y.offset - (x.offset + x.duration);
    df > 0.05 && (df - dt).abs() < 0.05
}

fn code_for(finding: &Value) -> &'static str {
    match finding.get("code").and_then(Value::as_str) {
        Some("AUDIO-FLAT") => "AUDIO-FLAT",
        Some("AUDIO-THIN") => "AUDIO-THIN",
        Some("AUDIO-BEEP") => "AUDIO-BEEP",
        Some("AUDIO-DRY") => "AUDIO-DRY",
        _ => "AUDIO",
    }
}

fn defect(
    comp: &str,
    layer: Option<&str>,
    code: &'static str,
    evidence: Value,
    hint: String,
) -> Defect {
    Defect {
        code,
        severity: "error",
        comp: comp.into(),
        layer: layer.map(str::to_string),
        frame: None,
        evidence,
        hint,
        // The remedy for a wrong sound is a different sound, which is not one op.
        fix_op: None,
    }
}

/// Decide everything from the decoded sounds and the comp's own loudness range.
fn judge(comp: &str, sounds: &[Sound], comp_lra: Option<f64>) -> Vec<Defect> {
    let mut out = Vec::new();
    for sound in sounds {
        for finding in audit_sound(&sound.wav) {
            let code = code_for(&finding);
            // AUDIO-DRY is about a sound with no room around it. A tick's spec is a decay under
            // 40 ms and a whoosh's is a transient head over a short body: the sourcing graders
            // require exactly the shape this gate would call dry, so the two would disagree on
            // every tick in the library. The room arrives in the mix (`send`), not in the file.
            if code == "AUDIO-DRY" && matches!(sound.cue.as_deref(), Some("tick" | "whoosh")) {
                continue;
            }
            let message = finding
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("the sound does not meet the mix's gate")
                .to_string();
            let fix = finding
                .get("fix")
                .and_then(Value::as_str)
                .unwrap_or("pick a different sound")
                .to_string();
            out.push(defect(
                comp,
                Some(&sound.layer),
                code,
                json!({
                    "asset": sound.asset,
                    "role": sound.role.as_str(),
                    "cue": sound.cue,
                    "measure": message,
                }),
                format!("{fix} (layer `{}`, asset `{}`)", sound.layer, sound.asset),
            ));
        }
    }

    // AUDIO-SAME: the same file doing the same job twice. Round 1's "same transition everywhere"
    // in audio form, and the thing round-robin cueing exists to prevent.
    let mut first_use: BTreeMap<(&'static str, &str), usize> = BTreeMap::new();
    for (at, sound) in sounds.iter().enumerate() {
        let key = (sound.role.as_str(), sound.digest.as_str());
        match first_use
            .get(&key)
            .filter(|i| !contiguous(&sounds[**i], sound))
        {
            Some(i) => {
                let first = &sounds[*i].layer;
                out.push(defect(
                comp,
                Some(&sound.layer),
                "AUDIO-SAME",
                json!({
                    "asset": sound.asset,
                    "role": sound.role.as_str(),
                    "digest": sound.digest,
                    "same_as": first,
                }),
                format!(
                    "layer `{}` plays the same sound as `{first}` in the same role; cue a different file for one of them",
                    sound.layer
                ),
            ));
            }
            None => {
                first_use.insert(key, at);
            }
        }
    }

    // AUDIO-FLAT over the whole comp: the arrangement has no contrast to master.
    if let Some(lra) = comp_lra {
        if lra < MIN_LRA_LU {
            out.push(defect(
                comp,
                None,
                "AUDIO-FLAT",
                json!({
                    "measure": "loudness_range_lu",
                    "value": (lra * 100.0).round() / 100.0,
                    "gate_lu": MIN_LRA_LU,
                }),
                format!(
                    "the comp's audio has a loudness range of {lra:.2} LU, under the {MIN_LRA_LU} LU gate; leave a hole for the hits and let the quiet parts be quiet"
                ),
            ));
        }
    }
    out
}

/// The comp's own timeline, summed and measured: what a listener without the mix would hear.
fn comp_lra(doc: &Doc, comp: &str, decode: Decoder) -> Option<f64> {
    let duration = doc.comp(comp).ok()?.duration;
    if duration <= 0.0 {
        return None;
    }
    let placed = place(doc, comp, decode).ok()?;
    if placed.len() < 2 {
        // One cue has no range to report; a floor on a single sound is `audit`'s job.
        return None;
    }
    let all: Vec<&_> = placed.iter().collect();
    let bus = bus(&all, duration).ok()??;
    let heard = hear(&bus);
    heard.get("loudness_range_lu").and_then(Value::as_f64)
}

pub(crate) fn audio(doc: &Doc, comp: &str, decode: Decoder, out: &mut Vec<Defect>) {
    let Ok(c) = doc.comp(comp) else { return };
    let mut sounds = Vec::new();
    for layer in c.layers.iter().filter(|l| l.kind == LayerKind::Audio) {
        let (Some(clip), Some(source)) = (&layer.audio, &layer.source) else {
            continue;
        };
        let Some(asset) = doc.assets.get(source) else {
            continue;
        };
        let Ok(wav) = decode(asset) else {
            // An unreadable file is the render's failure to report, not a verdict to guess at.
            continue;
        };
        sounds.push(Sound {
            layer: layer.id.clone(),
            role: clip.role,
            cue: clip.cue.clone(),
            digest: asset.digest.clone(),
            asset: asset.id.clone(),
            start: layer.start,
            offset: clip.offset,
            duration: layer.duration,
            wav,
        });
    }
    if sounds.is_empty() {
        return;
    }
    let lra = comp_lra(doc, comp, decode);
    out.extend(judge(comp, &sounds, lra));
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinema_audio::SampleFormat;

    fn wav(samples: Vec<f32>, rate: u32) -> Wav {
        Wav {
            sample_rate: rate,
            channels: 1,
            bits: 32,
            format: SampleFormat::Float,
            samples,
        }
    }

    /// A single tone in one octave: AUDIO-BEEP by the mix's own vocabulary.
    fn beep() -> Wav {
        let rate = 48_000u32;
        wav(
            (0..24_000)
                .map(|i| {
                    let t = i as f64 / rate as f64;
                    ((2.0 * std::f64::consts::PI * 2400.0 * t).sin() * (-t / 0.02).exp()) as f32
                })
                .collect(),
            rate,
        )
    }

    fn sound(layer: &str, role: AudioRole, digest: &str, w: Wav) -> Sound {
        Sound {
            layer: layer.into(),
            role,
            cue: None,
            digest: digest.into(),
            asset: format!("asset-{layer}"),
            start: 0.0,
            offset: 0.0,
            duration: w.duration(),
            wav: w,
        }
    }

    /// A click, gone 25 ms after its peak: what `AUDIO-DRY` means, and what a tick's spec asks for.
    fn click() -> Wav {
        let rate = 48_000u32;
        wav(
            (0..2_400)
                .map(|i| {
                    let t = i as f64 / rate as f64;
                    ((2.0 * std::f64::consts::PI * 1_800.0 * t).sin() * (-t / 0.006).exp()) as f32
                })
                .collect(),
            rate,
        )
    }

    /// The two graders that look at a cue agree: the same click is dry as an unnamed effect and
    /// is not dry as the tick it was sourced to be.
    #[test]
    fn a_tick_is_not_dry_but_an_unnamed_click_is() {
        let mut tick = sound("sfx-tick", AudioRole::Sfx, "click", click());
        tick.cue = Some("tick".into());
        let found = judge("main", &[tick], None);
        assert!(!found.iter().any(|d| d.code == "AUDIO-DRY"), "{found:?}");

        let plain = sound("sfx-plain", AudioRole::Sfx, "click", click());
        let found = judge("main", &[plain], None);
        assert!(
            found.iter().any(|d| d.code == "AUDIO-DRY"),
            "an sfx cue with no sourcing role is still dry: {found:?}"
        );
    }

    /// A bed cut in two around the hole the strongest hit lands in: one performance, two layers.
    #[test]
    fn a_bed_cut_around_a_hole_is_not_the_same_sound_twice() {
        let mut a = sound("bed1", AudioRole::Bed, "same", beep());
        a.start = 0.0;
        a.offset = 0.0;
        a.duration = 1.0;
        let mut b = sound("bed2", AudioRole::Bed, "same", beep());
        b.start = 1.2;
        b.offset = 1.2;
        b.duration = 1.0;
        let found = judge("main", &[a, b], None);
        assert!(!found.iter().any(|d| d.code == "AUDIO-SAME"), "{found:?}");
    }

    #[test]
    fn a_bed_that_opens_again_from_the_top_is_the_same_sound_twice() {
        let a = sound("bed1", AudioRole::Bed, "same", beep());
        let b = sound("bed2", AudioRole::Bed, "same", beep());
        let found = judge("main", &[a, b], None);
        assert!(found.iter().any(|d| d.code == "AUDIO-SAME"), "{found:?}");
    }

    #[test]
    fn one_octave_is_a_beep_and_it_fails_the_check() {
        let found = judge("main", &[sound("hit", AudioRole::Sfx, "aaa", beep())], None);
        assert!(found.iter().any(|d| d.code == "AUDIO-BEEP"), "{found:?}");
        assert!(found.iter().all(|d| d.severity == "error"), "{found:?}");
    }

    #[test]
    fn the_same_file_twice_in_one_role_is_same() {
        let a = sound("hit1", AudioRole::Sfx, "same", beep());
        let b = sound("hit2", AudioRole::Sfx, "same", beep());
        let found = judge("main", &[a, b], None);
        let same: Vec<&Defect> = found.iter().filter(|d| d.code == "AUDIO-SAME").collect();
        assert_eq!(same.len(), 1, "{found:?}");
        assert_eq!(same[0].layer.as_deref(), Some("hit2"));
        assert_eq!(same[0].evidence["same_as"], "hit1");
    }

    #[test]
    fn the_same_file_in_two_roles_is_not_same() {
        let a = sound("bed", AudioRole::Bed, "same", beep());
        let b = sound("hit", AudioRole::Sfx, "same", beep());
        let found = judge("main", &[a, b], None);
        assert!(!found.iter().any(|d| d.code == "AUDIO-SAME"), "{found:?}");
    }

    #[test]
    fn a_flat_comp_is_reported_at_the_comp_not_at_a_layer() {
        let found = judge(
            "main",
            &[sound("hit", AudioRole::Sfx, "a", beep())],
            Some(2.5),
        );
        let flat: Vec<&Defect> = found.iter().filter(|d| d.code == "AUDIO-FLAT").collect();
        assert_eq!(flat.len(), 1, "{found:?}");
        assert!(flat[0].layer.is_none());
        assert_eq!(flat[0].evidence["value"], 2.5);
    }

    #[test]
    fn a_comp_with_range_is_not_flat() {
        let found = judge(
            "main",
            &[sound("hit", AudioRole::Sfx, "a", beep())],
            Some(8.0),
        );
        assert!(!found.iter().any(|d| d.code == "AUDIO-FLAT"), "{found:?}");
    }
}
