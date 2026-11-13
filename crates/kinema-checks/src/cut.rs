//! CUT-TIMING: a cut that lands late after dialogue ends.
//!
//! The spec's rule: a cut on dialogue should land within six frames after the last speech.
//! Editors who cut on the word land within a frame of it (Ford: 35% within one), and a cut
//! that trails the voice by more reads as slack.
//!
//! Definitions, both measured on the comp as authored:
//! - speech: the dialogue bus (the same mix-of-roles LOUD measures) above -50 dBFS in 20 ms
//!   windows. A speech run ends when the audio stays under that for 0.3 s; its end is the
//!   last active window.
//! - cut: a time at which one visual layer ends and another starts, within half a frame.
//!   The incoming layer is the one named.
//!
//! A finding is a speech end followed by its next cut more than six frames later, and within
//! one second. A cut that lands before the speech ends is a different fault and is not
//! reported here.
//!
//! No fix_op. Moving a cut means moving two boundaries, the outgoing layer's end and the
//! incoming layer's start, and the document takes one op at a time, so an op that moved only
//! one would open a gap or an overlap. The hint names both layers and the target time.

use crate::{loud, Defect};
use kinema_audio::Wav;
use kinema_doc::{AudioRole, Doc, LayerKind};
use serde_json::json;

const SPEECH_ACTIVE_DBFS: f64 = -50.0;
const SPEECH_WINDOW_S: f64 = 0.02;
const SPEECH_END_HOLD_S: f64 = 0.3;
const LATE_FRAMES: f64 = 6.0;
const LOOK_AHEAD_S: f64 = 1.0;

/// Seconds at which each speech run ends, measured on a dialogue bus.
fn speech_ends(bus: &Wav) -> Vec<f64> {
    let rate = f64::from(bus.sample_rate);
    let win = ((rate * SPEECH_WINDOW_S).round() as usize).max(1);
    let hold = ((SPEECH_END_HOLD_S / SPEECH_WINDOW_S).round() as usize).max(1);
    let frames = bus.frames();
    let mut ends = Vec::new();
    let (mut in_run, mut quiet, mut last_end) = (false, 0usize, 0.0f64);
    let mut start = 0;
    while start + win <= frames {
        if loud::window_db(bus, start, win) > SPEECH_ACTIVE_DBFS {
            in_run = true;
            quiet = 0;
            last_end = (start + win) as f64 / rate;
        } else if in_run {
            quiet += 1;
            if quiet >= hold {
                ends.push(last_end);
                in_run = false;
                quiet = 0;
            }
        }
        start += win;
    }
    if in_run {
        ends.push(last_end);
    }
    ends
}

/// A place where one visual layer ends and another starts.
#[derive(Debug, Clone)]
pub(crate) struct Cut {
    pub(crate) at: f64,
    pub(crate) from: String,
    pub(crate) to: String,
}

/// Every cut in the comp, sorted by time. Shared with JUMPCUT.
pub(crate) fn cuts(doc: &Doc, comp: &str, tol: f64) -> Vec<Cut> {
    let Ok(c) = doc.comp(comp) else {
        return Vec::new();
    };
    let visual: Vec<_> = c
        .layers
        .iter()
        .filter(|l| l.kind != LayerKind::Audio)
        .collect();
    let mut out: Vec<Cut> = Vec::new();
    for a in &visual {
        let t = a.start + a.duration;
        if let Some(b) = visual
            .iter()
            .find(|b| b.id != a.id && (b.start - t).abs() <= tol)
        {
            out.push(Cut {
                at: t,
                from: a.id.clone(),
                to: b.id.clone(),
            });
        }
    }
    out.sort_by(|x, y| x.at.total_cmp(&y.at));
    out.dedup_by(|x, y| (x.at - y.at).abs() <= tol);
    out
}

/// Report each dialogue run whose next cut lands late. Needs decoded audio: without it there
/// is no speech to time against, so nothing is reported.
pub(crate) fn cut_timing(doc: &Doc, comp: &str, decode: loud::Decoder, out: &mut Vec<Defect>) {
    let Ok(c) = doc.comp(comp) else { return };
    if c.duration <= 0.0 {
        return;
    }
    let Ok(placed) = loud::place(doc, comp, decode) else {
        return;
    };
    let dialogue: Vec<&loud::Placed> = placed
        .iter()
        .filter(|p| p.role == AudioRole::Dialogue)
        .collect();
    let Ok(Some(bus)) = loud::bus(&dialogue, c.duration) else {
        return;
    };
    let fps = doc.fps.as_f64().max(1.0);
    let frame = 1.0 / fps;
    let tol = 0.5 * frame;
    let cuts = cuts(doc, comp, tol);
    for end in speech_ends(&bus) {
        let Some(cut) = cuts.iter().find(|c| c.at >= end - tol) else {
            continue;
        };
        let (at, incoming) = (&cut.at, &cut.to);
        let late = at - end;
        if late <= LATE_FRAMES * frame || late > LOOK_AHEAD_S {
            continue;
        }
        out.push(Defect {
            code: "CUT-TIMING",
            severity: "warn",
            comp: comp.into(),
            layer: Some(incoming.clone()),
            frame: Some(
                doc.fps
                    .ticks_to_frame(kinema_time::seconds_to_ticks(*at)),
            ),
            evidence: json!({
                "speech_end_s": (end * 1000.0).round() / 1000.0,
                "cut_s": (at * 1000.0).round() / 1000.0,
                "late_frames": (late * fps * 10.0).round() / 10.0,
                "threshold_frames": LATE_FRAMES,
                "fps": fps,
            }),
            hint: format!(
                "the cut lands {:.1} frames after the last dialogue word; cut within {} frames of it, by moving the outgoing layer's end and `{incoming}`'s start together",
                late * fps,
                LATE_FRAMES as u32
            ),
            fix_op: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::loud::testkit::{doc_with, sine, stub};
    use super::*;
    use kinema_doc::{AudioRole, Layer};

    /// A visual layer that is not audio, spanning `start..start+duration`.
    fn visual(doc: &Doc, id: &str, start: f64, duration: f64) -> Layer {
        let mut l = doc.comps["main"].layers[0].clone();
        l.id = id.into();
        l.kind = LayerKind::Solid;
        l.start = start;
        l.duration = duration;
        l
    }

    /// Two-second dialogue at the start of a 3 s comp, with cut `a`->`b` at `cut_at`.
    fn scene(cut_at: f64) -> Doc {
        let mut doc = doc_with(&[("vo", AudioRole::Dialogue, "vo", 0.0, 2.0)]);
        let a = visual(&doc, "a", 0.0, cut_at);
        let b = visual(&doc, "b", cut_at, 3.0 - cut_at);
        doc.comps.get_mut("main").unwrap().layers.extend([a, b]);
        doc
    }

    fn run(doc: &Doc) -> Vec<Defect> {
        let decode = stub(vec![("vo", 0.2, 2.0)]);
        let d: loud::Decoder = &decode;
        let mut out = Vec::new();
        cut_timing(doc, "main", d, &mut out);
        out
    }

    #[test]
    fn a_cut_half_a_second_after_the_last_word_is_late() {
        let doc = scene(2.5);
        let found = run(&doc);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].code, "CUT-TIMING");
        assert_eq!(found[0].layer.as_deref(), Some("b"));
        assert!(found[0].fix_op.is_none(), "a cut is two edits, advisory");
        let late = found[0].evidence["late_frames"].as_f64().unwrap();
        let fps = doc.fps.as_f64();
        assert!(late > 6.0 && late < 1.0 * fps + 1.0, "{late}");
    }

    #[test]
    fn a_cut_within_six_frames_of_the_last_word_is_left_alone() {
        let fps = Doc::starter().fps.as_f64();
        // The speech ends at 2.0 s; a cut two frames later is on time.
        let doc = scene(2.0 + 2.0 / fps);
        assert!(run(&doc).is_empty(), "{:?}", run(&doc));
    }

    #[test]
    fn a_comp_without_dialogue_has_no_speech_to_time() {
        let doc = doc_with(&[("bed", AudioRole::Bed, "bed", 0.0, 3.0)]);
        assert!(run(&doc).is_empty());
    }

    #[test]
    fn speech_ends_are_found_where_the_sound_stops() {
        let bus = sine(0.2, 1.0);
        // A run that stops at 1.0 s with nothing after it should close there.
        let ends = speech_ends(&bus);
        assert_eq!(ends.len(), 1);
        assert!((ends[0] - 1.0).abs() < 0.03, "{ends:?}");
    }
}
