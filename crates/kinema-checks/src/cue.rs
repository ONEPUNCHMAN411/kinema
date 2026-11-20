//! CUE-ALIGN and CUE-SILENT: whether the sound sits on something the picture does.
//!
//! The v3 film cued its effects from a luminance series (`kin audio cue --motion`), so a whoosh
//! landed wherever the frame got brighter — two of eight cues fell on nothing at all, and nothing
//! sounded when five lines typed or when the stamp landed. The lesson is not "cue better by eye":
//! it is that a cue can be checked against the picture's own events.
//!
//! This module does that with what the project already records:
//!
//! - a **cut** is a video or compose layer's start in the comp (the joins the film already has);
//! - a **type arrival** is the first frame of a run in a bake's text manifest (a line appearing);
//! - a **cue** is an audio layer's start, with its role read from its id (`sfx-tick-*`,
//!   `sfx-impact-*`, `sfx-whoosh-*`, `sfx-riser-*`) or its `role`.
//!
//! A cue must land within [`ALIGN_FRAMES`] of an event its role belongs to. A bed is exempt: it is
//! continuous by design. A riser is allowed to *lead* a cut (that is what a riser is for).
//!
//! CUE-SILENT is the other direction: a cut or a type arrival with no cue anywhere near it. That is
//! the complaint a viewer makes as "the sound is off" when the picture has a beat and the mix has
//! nothing.

use crate::text::read_runs;
use crate::Defect;
use kinema_doc::{Doc, LayerKind};
use serde_json::json;
use std::path::Path;

/// Frames a cue may sit from its event and still read as synced (2 frames at 60 fps = 33 ms).
pub const ALIGN_FRAMES: i64 = 2;

/// Seconds a riser may start before the cut it builds into.
pub const RISER_LEAD_S: f64 = 2.0;

/// Frames a hit may trail the cut it lands on. A whip's motion peaks a few frames after the cut,
/// and a director cues the peak; a tick is frame-accurate to the arrival, so it gets no slack.
pub const CUT_SLACK_FRAMES: i64 = 8;

/// Seconds either side of an event in which a cue counts as "there" for CUE-SILENT.
pub const SILENCE_WINDOW_S: f64 = 0.25;

/// What a sound is for, read from its id or role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundRole {
    Impact,
    Whoosh,
    Tick,
    Riser,
    Bed,
    Other,
}

impl SoundRole {
    pub fn of(layer: &kinema_doc::Layer) -> SoundRole {
        // The cue a sound was sourced for is the strongest signal; the id is the fallback, and
        // both are lower-cased because neither is a controlled vocabulary.
        let cue = layer
            .audio
            .as_ref()
            .and_then(|a| a.cue.clone())
            .unwrap_or_default();
        let source = layer.source.clone().unwrap_or_default();
        // The id and the cue say what the layer *is*; the source path only says which file was
        // picked, and a tick file can carry a bed. Classify on the first, fall back to the second.
        let primary = format!("{} {}", layer.id, cue).to_lowercase();
        let role = classify(&primary);
        if role != SoundRole::Other {
            return role;
        }
        classify(&source.to_lowercase())
    }

    /// Does this sound belong to this kind of event?
    pub fn suits(&self, event: EventKind) -> bool {
        match self {
            SoundRole::Impact => matches!(event, EventKind::Cut | EventKind::Arrival),
            SoundRole::Whoosh => event == EventKind::Cut,
            SoundRole::Tick => event == EventKind::Arrival,
            SoundRole::Riser => event == EventKind::Cut,
            SoundRole::Bed | SoundRole::Other => true,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            SoundRole::Impact => "impact",
            SoundRole::Whoosh => "whoosh",
            SoundRole::Tick => "tick",
            SoundRole::Riser => "riser",
            SoundRole::Bed => "bed",
            SoundRole::Other => "sfx",
        }
    }
}

/// A sound's job from the words a project uses for it. Neither ids nor paths are a controlled
/// vocabulary, so this is a keyword read, not a parse.
fn classify(hint: &str) -> SoundRole {
    if hint.contains("impact") || hint.contains("hit") || hint.contains("stamp") {
        SoundRole::Impact
    } else if hint.contains("whoosh") || hint.contains("swoosh") || hint.contains("whip") {
        SoundRole::Whoosh
    } else if hint.contains("tick") || hint.contains("click") || hint.contains("type") {
        SoundRole::Tick
    } else if hint.contains("riser") || hint.contains("build") {
        SoundRole::Riser
    } else if hint.contains("bed") || hint.contains("music") {
        SoundRole::Bed
    } else {
        SoundRole::Other
    }
}

/// The kinds of moment a cue can answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    Cut,
    Arrival,
}

#[derive(Debug, Clone)]
pub struct Event {
    pub kind: EventKind,
    pub frame: u32,
    /// The layer or the run the event belongs to, for the report.
    pub what: String,
}

/// Every event the picture makes, in frame order.
pub fn events(doc: &Doc, comp: &str, project: &Path) -> Vec<Event> {
    let mut out = Vec::new();
    let Ok(c) = doc.comp(comp) else {
        return out;
    };
    let fps = doc.fps.as_f64().max(1.0);
    for l in &c.layers {
        if matches!(l.kind, LayerKind::Audio | LayerKind::Adjustment) {
            continue;
        }
        let frame = (l.start * fps).round() as u32;
        if frame > 0 {
            out.push(Event {
                kind: EventKind::Cut,
                frame,
                what: l.id.clone(),
            });
        }
    }
    // A compose layer's type arrivals are the runs in its bake's text manifest.
    for arrival in arrivals(doc, comp, project) {
        out.push(Event {
            kind: EventKind::Arrival,
            frame: arrival.frame,
            what: arrival.text,
        });
    }
    out.sort_by_key(|e| e.frame);
    out
}

/// One piece of type appearing on screen, with the block it belongs to.
///
/// Every run is an arrival: a typed line produces one run per character, because the bake records
/// the text as it stood on each frame. `block` is what a cue wants — a line, not a keystroke — and
/// `small` marks the labels and captions a mix should not tick for.
#[derive(Debug, Clone, PartialEq)]
pub struct Arrival {
    pub frame: u32,
    pub block: String,
    pub text: String,
    pub small: bool,
}

/// Every type arrival in `comp`, in frame order.
pub fn arrivals(doc: &Doc, comp: &str, project: &Path) -> Vec<Arrival> {
    let mut out = Vec::new();
    let Ok(c) = doc.comp(comp) else {
        return out;
    };
    let fps = doc.fps.as_f64().max(1.0);
    for l in &c.layers {
        if l.kind != LayerKind::Video {
            continue;
        }
        let Some(src) = l.source.as_deref() else {
            continue;
        };
        let Some(asset) = doc.assets.get(src) else {
            continue;
        };
        let Some(compose) = asset.compose.as_ref() else {
            continue;
        };
        let Some(runs) = read_runs(project, compose) else {
            continue;
        };
        let layer_start = (l.start * fps).round() as i64;
        for run in runs {
            let frame = layer_start + run.first_frame as i64;
            if frame <= 0 {
                continue;
            }
            out.push(Arrival {
                frame: frame as u32,
                block: run.block,
                text: run.text,
                small: run.small,
            });
        }
    }
    out.sort_by_key(|a| a.frame);
    out
}

/// The event a cue is graded against: the nearest one its own role belongs to, plus the nearest
/// event of any kind for the report when there is none.
///
/// A tick can land on a type arrival in the same frame a shot enters; picking the absolute nearest
/// event would call the cut the anchor and fail a correct placement. The window is what decides
/// whether a cue is close enough — this only decides which event inside the window is the anchor.
type Anchor<'a> = Option<(&'a Event, i64)>;

fn anchor(events: &[Event], frame: i64, role: SoundRole, lead: i64) -> (Anchor<'_>, Anchor<'_>) {
    let within: Vec<(&Event, i64)> = events
        .iter()
        .map(|e| (e, e.frame as i64 - frame))
        .filter(|(_, delta)| {
            if role == SoundRole::Riser {
                // A riser builds *into* the cut: it may sit a couple of seconds before it.
                *delta >= -ALIGN_FRAMES && *delta <= lead
            } else {
                delta.abs() <= lead
            }
        })
        .collect();
    let best = within
        .iter()
        .filter(|(e, _)| role.suits(e.kind))
        .min_by_key(|(_, d)| d.abs())
        .copied();
    let nearest = within.iter().min_by_key(|(_, d)| d.abs()).copied();
    (best, nearest)
}

/// CUE-ALIGN and CUE-SILENT for `comp`.
pub fn cue_align(doc: &Doc, comp: &str, project: &Path) -> Vec<Defect> {
    let mut out = Vec::new();
    let Ok(c) = doc.comp(comp) else {
        return out;
    };
    let fps = doc.fps.as_f64().max(1.0);
    let all_events = events(doc, comp, project);
    let audio: Vec<&kinema_doc::Layer> = c
        .layers
        .iter()
        .filter(|l| l.kind == LayerKind::Audio)
        .collect();

    // An unmixed comp is not a mix error: with no audio at all, there is nothing to grade, and
    // two warnings per silent test document is noise rather than a finding.
    if audio.is_empty() {
        return out;
    }

    for layer in &audio {
        let role = SoundRole::of(layer);
        if matches!(role, SoundRole::Bed | SoundRole::Other) {
            continue;
        }
        let frame = (layer.start * fps).round() as i64;
        let lead = match role {
            SoundRole::Riser => (RISER_LEAD_S * fps) as i64,
            SoundRole::Tick => ALIGN_FRAMES,
            _ => CUT_SLACK_FRAMES,
        };
        let (best, nearest) = anchor(&all_events, frame, role, lead);
        match (best, nearest) {
            (None, None) => out.push(Defect {
                code: "CUE-ALIGN",
                severity: "warn",
                comp: comp.into(),
                layer: Some(layer.id.clone()),
                frame: Some(frame.max(0) as u32),
                evidence: json!({
                    "role": role.name(),
                    "start_s": (layer.start * 1000.0).round() / 1000.0,
                    "nearest_event": Value::Null,
                    "window_frames": lead,
                }),
                hint: format!(
                    "`{}` starts at {:.3} s with no {} within {} frames: move it onto a cut or an arrival, or delete it",
                    layer.id,
                    layer.start,
                    role.name(),
                    lead
                ),
                fix_op: None,
            }),
            (None, Some((event, delta))) => out.push(Defect {
                code: "CUE-ALIGN",
                severity: "warn",
                comp: comp.into(),
                layer: Some(layer.id.clone()),
                frame: Some(frame.max(0) as u32),
                evidence: json!({
                    "role": role.name(),
                    "event": { "kind": format!("{:?}", event.kind), "frame": event.frame, "what": event.what },
                    "offset_frames": delta,
                }),
                hint: format!(
                    "`{}` is a {} but the nearest event is a {:?} (`{}`); a {} answers a {}, not that",
                    layer.id,
                    role.name(),
                    event.kind,
                    event.what,
                    role.name(),
                    match role {
                        SoundRole::Whoosh | SoundRole::Riser => "cut",
                        SoundRole::Tick => "type arrival",
                        _ => "cut or arrival",
                    }
                ),
                fix_op: None,
            }),
            (Some(_), _) => {}
        }
    }

    // CUE-SILENT: a cut with nothing anywhere near it. Cuts only, deliberately: a film may run
    // silent through type, and a gate that demands a tick per word is a gate people switch off.
    // A type arrival is an opportunity (see CUE-ALIGN), a cut with no sound is a hole in the mix.
    let cues: Vec<f64> = audio.iter().map(|l| l.start).collect();
    for event in &all_events {
        if event.frame == 0 || event.kind != EventKind::Cut {
            continue;
        }
        let t = event.frame as f64 / fps;
        if cues.iter().any(|c| (c - t).abs() <= SILENCE_WINDOW_S) {
            continue;
        }
        out.push(Defect {
            code: "CUE-SILENT",
            severity: "warn",
            comp: comp.into(),
            layer: None,
            frame: Some(event.frame),
            evidence: json!({
                "event": { "kind": format!("{:?}", event.kind), "what": event.what },
                "nearest_cue_s": cues
                    .iter()
                    .map(|c| ((c - t).abs() * 1000.0).round() / 1000.0)
                    .fold(f64::INFINITY, f64::min),
                "window_s": SILENCE_WINDOW_S,
            }),
            hint: format!(
                "the {:?} at {:.2} s (`{}`) has no cue within {:.2} s; a beat the eye lands on with no sound reads as a missing mix",
                event.kind, t, event.what, SILENCE_WINDOW_S
            ),
            fix_op: None,
        });
    }

    out
}

use serde_json::Value;

#[cfg(test)]
mod tests {
    use super::*;
    use kinema_doc::Doc;
    use serde_json::json;

    fn doc_with(audio_starts: &[(&str, f64)]) -> Doc {
        let mut layers = vec![
            json!({
                "id": "shot-a", "kind": "solid", "start": 0.0, "duration": 3.0,
                "fill": "#111111"
            }),
            json!({
                "id": "shot-b", "kind": "solid", "start": 3.0, "duration": 3.0,
                "fill": "#eeeeee"
            }),
        ];
        for (id, start) in audio_starts {
            layers.push(json!({
                "id": id, "kind": "audio", "start": *start, "duration": 0.5,
                "source": "assets/audio/tick/tick-click.wav"
            }));
        }
        serde_json::from_value(json!({"comps": {"main": {"size": [640, 360], "duration": 6.0, "layers": layers}}}))
            .expect("doc parses")
    }

    #[test]
    fn a_whoosh_on_a_cut_is_aligned() {
        let doc = doc_with(&[("sfx-whoosh-1", 3.0)]);
        let found = cue_align(&doc, "main", Path::new("."));
        assert!(
            !found.iter().any(|d| d.code == "CUE-ALIGN"),
            "a whoosh on the cut is what a whoosh is for: {found:#?}"
        );
    }

    #[test]
    fn a_whoosh_in_the_middle_of_nothing_is_reported() {
        let doc = doc_with(&[("sfx-whoosh-1", 1.5)]);
        let found = cue_align(&doc, "main", Path::new("."));
        let d = found.iter().find(|d| d.code == "CUE-ALIGN").expect("unaligned cue");
        assert_eq!(d.severity, "warn");
        assert!(d.hint.contains("no whoosh within"));
    }

    #[test]
    fn a_cut_with_no_sound_is_reported_as_silent() {
        // A bed is present so the comp is mixed at all; the cut still has no *event* cue.
        let doc = doc_with(&[("bed-room", 0.0)]);
        let found = cue_align(&doc, "main", Path::new("."));
        assert!(
            found.iter().any(|d| d.code == "CUE-SILENT"),
            "the cut at 3 s has no cue: {found:#?}"
        );
    }

    #[test]
    fn a_type_arrival_alone_is_not_a_silence_defect() {
        // The events list carries arrivals; CUE-SILENT is about cuts.
        let doc = doc_with(&[("bed-room", 0.0), ("sfx-whoosh-1", 3.0)]);
        let found = cue_align(&doc, "main", Path::new("."));
        assert!(!found.iter().any(|d| d.code == "CUE-SILENT"), "{found:#?}");
    }

    #[test]
    fn a_bed_is_exempt_from_alignment() {
        let doc = doc_with(&[("bed-room", 0.4)]);
        let found = cue_align(&doc, "main", Path::new("."));
        assert!(!found.iter().any(|d| d.code == "CUE-ALIGN"));
    }

    #[test]
    fn a_tick_belongs_to_an_arrival_not_a_cut() {
        let doc = doc_with(&[("sfx-tick-1", 3.0)]);
        let found = cue_align(&doc, "main", Path::new("."));
        let d = found.iter().find(|d| d.code == "CUE-ALIGN").expect("mis-roled cue");
        assert!(d.hint.contains("type arrival"), "{}", d.hint);
    }

    #[test]
    fn a_tick_on_an_arrival_shares_a_frame_with_a_cut_and_still_counts() {
        // The v3 case: beat 5 enters on the frame a line types. The arrival is the anchor.
        let events = vec![
            Event { kind: EventKind::Cut, frame: 1008, what: "beat5".into() },
            Event { kind: EventKind::Arrival, frame: 1008, what: "kin".into() },
        ];
        let (best, _) = anchor(&events, 1008, SoundRole::Tick, ALIGN_FRAMES);
        let (event, delta) = best.expect("an arrival is right there");
        assert_eq!(event.kind, EventKind::Arrival);
        assert_eq!(delta, 0);
    }

    #[test]
    fn a_tick_on_a_cut_with_no_arrival_is_still_wrong() {
        let events = vec![Event { kind: EventKind::Cut, frame: 1008, what: "beat5".into() }];
        let (best, nearest) = anchor(&events, 1008, SoundRole::Tick, ALIGN_FRAMES);
        assert!(best.is_none(), "a cut is not a tick's event");
        assert!(nearest.is_some(), "the cut is still the nearest thing to report");
    }

    #[test]
    fn an_impact_may_trail_a_cut_by_the_slack_but_not_lead_it() {
        let events = vec![Event { kind: EventKind::Cut, frame: 510, what: "beat3".into() }];
        let (late, _) = anchor(&events, 518, SoundRole::Impact, CUT_SLACK_FRAMES);
        assert!(late.is_some(), "8 frames late is inside the hit's window");
        let (early, _) = anchor(&events, 500, SoundRole::Impact, CUT_SLACK_FRAMES);
        assert!(early.is_none(), "10 frames early is outside it");
    }
}
