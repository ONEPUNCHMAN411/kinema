//! Transitions: verify that the media around a cut covers the handles, and land a cut on a
//! beat. Pure arithmetic; no clocks, no randomness.

use crate::manifest::Template;
use serde::Serialize;

/// Tolerance for "the media is exactly enough", so `0.3 + 0.2 >= 0.5` holds.
const EPS: f64 = 1e-9;

/// What covers a missing handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Fallback {
    /// Hold the last frame of the outgoing clip for the missing time.
    Freeze,
    /// Play the incoming clip slower so its available media covers the head.
    Stretch,
}

/// One side of the cut.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HandleSide {
    pub needed_s: f64,
    pub available_s: f64,
    pub satisfied: bool,
    /// `None` when the handle is satisfied, or when there is no media to fall back on.
    pub fallback: Option<Fallback>,
    /// Seconds to hold the last outgoing frame, for a freeze.
    pub freeze_s: Option<f64>,
    /// How many times longer the incoming head plays, for a stretch: `needed / available`.
    pub stretch_factor: Option<f64>,
    pub words: String,
}

/// The verdict for both sides of one cut.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HandleReport {
    /// The outgoing clip (`a`) and its tail.
    pub outgoing_tail: HandleSide,
    /// The incoming clip (`b`) and its head.
    pub incoming_head: HandleSide,
    pub ok: bool,
    pub words: String,
}

fn clean(x: f64) -> f64 {
    if x.is_finite() && x > 0.0 {
        x
    } else {
        0.0
    }
}

fn side(needed: f64, available: f64, outgoing: bool) -> HandleSide {
    let needed = clean(needed);
    let available = clean(available);
    let satisfied = available + EPS >= needed;
    if satisfied {
        let words = if needed <= EPS {
            "no handle needed".to_string()
        } else {
            format!("{needed:.3}s handle covered by {available:.3}s of media")
        };
        return HandleSide {
            needed_s: needed,
            available_s: available,
            satisfied,
            fallback: None,
            freeze_s: None,
            stretch_factor: None,
            words,
        };
    }
    let missing = needed - available;
    if outgoing {
        if available <= EPS {
            return HandleSide {
                needed_s: needed,
                available_s: available,
                satisfied,
                fallback: None,
                freeze_s: None,
                stretch_factor: None,
                words: format!(
                    "outgoing clip has no media past the cut, so there is no frame to freeze; \
                     shorten the transition by {needed:.3}s"
                ),
            };
        }
        HandleSide {
            needed_s: needed,
            available_s: available,
            satisfied,
            fallback: Some(Fallback::Freeze),
            freeze_s: Some(missing),
            stretch_factor: None,
            words: format!(
                "outgoing clip is {missing:.3}s short; freeze its last frame for {missing:.3}s"
            ),
        }
    } else {
        if available <= EPS {
            return HandleSide {
                needed_s: needed,
                available_s: available,
                satisfied,
                fallback: None,
                freeze_s: None,
                stretch_factor: None,
                words: format!(
                    "incoming clip has no media before the cut, so it cannot be stretched; \
                     start the transition at the cut or shorten it by {needed:.3}s"
                ),
            };
        }
        let factor = needed / available;
        HandleSide {
            needed_s: needed,
            available_s: available,
            satisfied,
            fallback: Some(Fallback::Stretch),
            freeze_s: None,
            stretch_factor: Some(factor),
            words: format!(
                "incoming clip is {missing:.3}s short; stretch its head by {factor:.3}x"
            ),
        }
    }
}

/// Check the media around a cut against a transition's handles.
///
/// `a_available_tail_s` is the media the outgoing clip has past the cut;
/// `b_available_head_s` is the media the incoming clip has before it. A template with no
/// handles needs nothing, so both sides are satisfied.
pub fn verify_handles(
    t: &Template,
    a_available_tail_s: f64,
    b_available_head_s: f64,
) -> HandleReport {
    let (head, tail) = match &t.handles {
        Some(h) => (h.head_s, h.tail_s),
        None => (0.0, 0.0),
    };
    let outgoing_tail = side(tail, a_available_tail_s, true);
    let incoming_head = side(head, b_available_head_s, false);
    let ok = outgoing_tail.satisfied && incoming_head.satisfied;
    let words = if ok {
        "both handles covered".to_string()
    } else {
        [outgoing_tail.words.as_str(), incoming_head.words.as_str()]
            .into_iter()
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join("; ")
    };
    HandleReport {
        outgoing_tail,
        incoming_head,
        ok,
        words,
    }
}

/// A cut snapped to a beat.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct BeatSnap {
    /// The beat the cut landed on, in seconds.
    pub at: f64,
    /// `at - cut_time`: how far the cut moved. Negative means earlier.
    pub shift_s: f64,
}

/// Snap `cut_time` to the nearest beat within `tolerance_s`, returning the beat's time.
///
/// The shift is the returned time minus `cut_time`; [`land_on_beat_report`] returns it
/// directly. Ties go to the earlier beat in `beats`. Beats that are not finite are
/// ignored. `None` when no beat is within tolerance, or the inputs are not finite.
pub fn land_on_beat(cut_time: f64, beats: &[f64], tolerance_s: f64) -> Option<f64> {
    land_on_beat_report(cut_time, beats, tolerance_s).map(|s| s.at)
}

/// [`land_on_beat`] with the shift reported alongside the beat.
pub fn land_on_beat_report(cut_time: f64, beats: &[f64], tolerance_s: f64) -> Option<BeatSnap> {
    if !cut_time.is_finite() || !tolerance_s.is_finite() || tolerance_s < 0.0 {
        return None;
    }
    let mut best: Option<(f64, f64)> = None;
    for &b in beats {
        if !b.is_finite() {
            continue;
        }
        let d = (b - cut_time).abs();
        if d > tolerance_s {
            continue;
        }
        let closer = match best {
            None => true,
            Some((bd, _)) => d < bd,
        };
        if closer {
            best = Some((d, b));
        }
    }
    best.map(|(_, at)| BeatSnap {
        at,
        shift_s: at - cut_time,
    })
}
