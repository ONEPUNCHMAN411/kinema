//! The motion gate: a measurement of whether a video has dead stretches. It reuses the
//! analysis core, so the energy is the same per-frame value the probe reports. It makes no
//! creative decision; a film builder reads the verdict and decides what to change.
//!
//! Definitions (all on the 160x90 thumbnails the analysis samples):
//! - Motion energy of a frame: mean absolute luma change against the previous frame,
//!   divided by 255, so 0 is identical and 1 is a full black-to-white flip.
//! - A frame is still when its energy is below [`STILL_ENERGY`].
//! - A static span is a run of still frames lasting at least [`SPAN_MIN_S`].
//! - A trailing span that runs to the end of the video is a final hold. Up to
//!   `tolerate_end_hold_s` of it is allowed; only the excess counts as dead time.
//! - Moving-layer proxy: mean number of connected changed-tile regions per sampled frame.
//!
//! Verdict: `dead_stretch` passes when the longest counted static span is at most
//! `max_static_s`; `mean_energy` passes when the mean energy is at least `min_energy`.

use crate::analyze::{Analysis, Kind};
use crate::probe::{self, ProbeOptions};
use crate::RefError;
use serde_json::{json, Value};
use std::path::Path;

/// A frame whose energy is below this is still (0..1 scale; about 0.25 of a grey level
/// on average across the thumbnail).
pub const STILL_ENERGY: f64 = 0.001;
/// A still run counts as a static span only when it lasts at least this long.
pub const SPAN_MIN_S: f64 = 0.3;
pub const DEFAULT_MAX_STATIC_S: f64 = 0.5;
/// Mean energy below this fails. Calibrated on two clips: the v1 flagship mean is 0.0047,
/// ref1's first 60 s is 0.0174; their geometric mean is 0.0090.
pub const DEFAULT_MIN_ENERGY: f64 = 0.009;
pub const DEFAULT_TOLERATE_END_HOLD_S: f64 = 1.5;
pub const DEFAULT_FPS_SAMPLE: f64 = 15.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GateOptions {
    /// Analyse only the first seconds; `None` for all of the video.
    pub max_seconds: Option<f64>,
    pub fps_sample: f64,
    pub max_static_s: f64,
    pub min_energy: f64,
    pub tolerate_end_hold_s: f64,
}

impl Default for GateOptions {
    fn default() -> Self {
        GateOptions {
            max_seconds: None,
            fps_sample: DEFAULT_FPS_SAMPLE,
            max_static_s: DEFAULT_MAX_STATIC_S,
            min_energy: DEFAULT_MIN_ENERGY,
            tolerate_end_hold_s: DEFAULT_TOLERATE_END_HOLD_S,
        }
    }
}

fn bad_option(message: &str) -> RefError {
    RefError::new(
        "ref-bad-option",
        message.to_string(),
        "try kin ref motion <video> --max-static 0.5 --min-energy 0.009 --tolerate-end-hold 1.5",
    )
}

fn check(opts: &GateOptions) -> Result<(), RefError> {
    if !(opts.fps_sample.is_finite() && opts.fps_sample > 0.0) {
        return Err(bad_option("--fps-sample must be a positive number"));
    }
    if !(opts.max_static_s.is_finite() && opts.max_static_s >= 0.0) {
        return Err(bad_option(
            "--max-static must be a number of seconds, zero or more",
        ));
    }
    if !(opts.min_energy.is_finite() && opts.min_energy >= 0.0) {
        return Err(bad_option("--min-energy must be a number, zero or more"));
    }
    if !(opts.tolerate_end_hold_s.is_finite() && opts.tolerate_end_hold_s >= 0.0) {
        return Err(bad_option(
            "--tolerate-end-hold must be a number of seconds, zero or more",
        ));
    }
    Ok(())
}

/// Decode `video` through the probe and gate its motion. Returns the JSON document.
pub fn measure(video: &Path, opts: &GateOptions) -> Result<Value, RefError> {
    check(opts)?;
    let popts = ProbeOptions {
        max_seconds: opts.max_seconds,
        fps_sample: opts.fps_sample,
        ..ProbeOptions::default()
    };
    let m = probe::measure(video, &popts, false)?;
    Ok(summarise(&m.analysis, &video.display().to_string(), opts))
}

fn round(x: f64, places: i32) -> f64 {
    let k = 10f64.powi(places);
    (x * k).round() / k
}

/// Gate an analysis. Pure, so it is tested on synthetic frames.
pub fn summarise(a: &Analysis, source: &str, opts: &GateOptions) -> Value {
    let fps = a.opts.fps;
    // Every frame sits in exactly one non-cut segment, so concatenating their curves gives
    // the per-frame energy in time order.
    let energies: Vec<f64> = a
        .segments
        .iter()
        .filter(|s| s.kind != Kind::Cut)
        .flat_map(|s| s.energy_curve.iter().copied())
        .collect();
    let n = energies.len();
    let duration_s = n as f64 / fps;
    let mean_energy = if n == 0 {
        0.0
    } else {
        energies.iter().sum::<f64>() / n as f64
    };

    let seconds = duration_s.ceil() as usize;
    let per_second: Vec<f64> = (0..seconds)
        .map(|k| {
            let lo = ((k as f64 * fps).floor() as usize).min(n);
            let hi = (((k + 1) as f64 * fps).floor() as usize).min(n).max(lo);
            if hi == lo {
                0.0
            } else {
                energies[lo..hi].iter().sum::<f64>() / (hi - lo) as f64
            }
        })
        .map(|v| round(v, 5))
        .collect();

    // Still runs, as frame ranges.
    let min_frames = ((SPAN_MIN_S * fps) - 1e-9).ceil().max(1.0) as usize;
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < n {
        if energies[i] < STILL_ENERGY {
            let start = i;
            while i < n && energies[i] < STILL_ENERGY {
                i += 1;
            }
            if i - start >= min_frames {
                spans.push((start, i));
            }
        } else {
            i += 1;
        }
    }

    let mut longest_raw = 0.0f64;
    let mut longest_counted = 0.0f64;
    let mut final_hold_s = 0.0f64;
    let mut span_json = Vec::new();
    for &(start, end) in &spans {
        let len_s = (end - start) as f64 / fps;
        let is_final = end == n;
        if is_final {
            final_hold_s = len_s;
        }
        let counted = if is_final {
            (len_s - opts.tolerate_end_hold_s).max(0.0)
        } else {
            len_s
        };
        longest_raw = longest_raw.max(len_s);
        longest_counted = longest_counted.max(counted);
        span_json.push(json!({
            "start_s": round(start as f64 / fps, 3),
            "end_s": round(end as f64 / fps, 3),
            "length_s": round(len_s, 3),
            "final_hold": is_final,
        }));
    }

    let regions_mean = if a.regions_per_frame.is_empty() {
        0.0
    } else {
        a.regions_per_frame.iter().sum::<usize>() as f64 / a.regions_per_frame.len() as f64
    };

    let dead_pass = longest_counted <= opts.max_static_s;
    let energy_pass = mean_energy >= opts.min_energy;
    let pass = dead_pass && energy_pass && n > 0;
    let verdict_word = if pass { "PASS" } else { "FAIL" };
    let summary = format!(
        "{verdict_word}: longest dead stretch {:.2} s (limit {:.2} s), mean energy {:.4} (min {:.4}), {} static span(s) of {:.1} s or more, final hold {:.2} s.",
        longest_counted,
        opts.max_static_s,
        mean_energy,
        opts.min_energy,
        spans.len(),
        SPAN_MIN_S,
        final_hold_s
    );

    json!({
        "ok": true,
        "schema": "kinema-ref-motion/1",
        "measurement": "Motion gate: energy, still spans and a verdict for the analysed window. A measurement, not an edit.",
        "source": source,
        "duration_s": round(duration_s, 3),
        "frames": n,
        "fps_sample": fps,
        "energy": {
            "definition": "mean absolute luma change against the previous frame, divided by 255 (0 identical, 1 full flip)",
            "mean": round(mean_energy, 5),
            "per_second": per_second,
        },
        "still_threshold": STILL_ENERGY,
        "static_spans": span_json,
        "longest_static_s": round(longest_counted, 3),
        "longest_static_raw_s": round(longest_raw, 3),
        "final_hold_s": round(final_hold_s, 3),
        "moving_layers": {
            "definition": "mean number of connected changed-tile regions per sampled frame (16x9 tile grid)",
            "proxy": round(regions_mean, 3),
        },
        "params": {
            "max_static_s": opts.max_static_s,
            "min_energy": opts.min_energy,
            "tolerate_end_hold_s": opts.tolerate_end_hold_s,
            "span_min_s": SPAN_MIN_S,
        },
        "verdict": {
            "pass": pass,
            "criteria": {
                "dead_stretch": {
                    "pass": dead_pass,
                    "value_s": round(longest_counted, 3),
                    "limit_s": opts.max_static_s,
                },
                "mean_energy": {
                    "pass": energy_pass,
                    "value": round(mean_energy, 5),
                    "min": opts.min_energy,
                },
            },
        },
        "summary": summary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyze::{analyze, Options};
    use crate::fixtures::{paint, solid};
    use kinema_media::Image;

    fn gate(frames: &[Image]) -> Value {
        let a = analyze(
            frames,
            Options {
                fps: 10.0,
                ..Options::default()
            },
        )
        .expect("synthetic frames are valid");
        summarise(&a, "synthetic", &GateOptions::default())
    }

    /// A frame with a square at `x`, so moving it changes the thumbnail.
    fn moving(x: i32) -> Image {
        let mut f = solid(160, 90, [255, 255, 255]);
        paint(&mut f, x, 30, 40, 30, [0, 0, 0]);
        f
    }

    #[test]
    fn a_constant_frame_is_one_final_hold_that_the_tolerance_forgives() {
        // 3 s of identical frames: the only span is the final hold, 3 s minus 1.5 s tolerated.
        let frames = vec![solid(160, 90, [40, 40, 40]); 30];
        let v = gate(&frames);
        assert_eq!(v["static_spans"].as_array().unwrap().len(), 1);
        assert_eq!(v["static_spans"][0]["final_hold"], true);
        assert!(
            (v["final_hold_s"].as_f64().unwrap() - 3.0).abs() < 0.01,
            "{v}"
        );
        assert!(
            (v["longest_static_s"].as_f64().unwrap() - 1.5).abs() < 0.01,
            "{v}"
        );
        assert_eq!(
            v["verdict"]["pass"], false,
            "a 1.4 s counted hold exceeds the 0.5 s limit"
        );
    }

    #[test]
    fn a_moving_square_passes_the_dead_stretch_criterion() {
        // The square moves 4 px a frame, so the energy never drops to still.
        let frames: Vec<Image> = (0..30).map(|i| moving(i * 4)).collect();
        let v = gate(&frames);
        assert!(v["static_spans"].as_array().unwrap().is_empty(), "{v}");
        assert_eq!(v["verdict"]["criteria"]["dead_stretch"]["pass"], true);
        assert!(v["energy"]["mean"].as_f64().unwrap() > 0.009, "{v}");
        assert_eq!(v["verdict"]["pass"], true, "{v}");
        assert!(v["moving_layers"]["proxy"].as_f64().unwrap() >= 1.0);
    }

    #[test]
    fn a_still_stretch_in_the_middle_counts_as_a_span() {
        let mut frames: Vec<Image> = (0..10).map(|i| moving(i * 4)).collect();
        frames.extend(vec![moving(40); 12]);
        frames.extend((0..10).map(|i| moving(40 + i * 4)));
        let v = gate(&frames);
        let spans = v["static_spans"].as_array().unwrap();
        assert_eq!(spans.len(), 1, "{v}");
        assert_eq!(spans[0]["final_hold"], false);
        assert!(spans[0]["length_s"].as_f64().unwrap() >= 1.1, "{v}");
        assert_eq!(v["verdict"]["criteria"]["dead_stretch"]["pass"], false);
    }

    #[test]
    fn a_short_still_below_the_span_minimum_is_not_a_span() {
        // 0.2 s of hold between two moving stretches is below SPAN_MIN_S.
        let mut frames: Vec<Image> = (0..10).map(|i| moving(i * 4)).collect();
        frames.extend(vec![moving(36); 2]);
        frames.extend((0..10).map(|i| moving(40 + i * 4)));
        let v = gate(&frames);
        assert!(v["static_spans"].as_array().unwrap().is_empty(), "{v}");
    }

    #[test]
    fn a_low_mean_energy_fails_the_energy_criterion() {
        let frames: Vec<Image> = (0..30).map(moving).collect();
        let a = analyze(
            &frames,
            Options {
                fps: 10.0,
                ..Options::default()
            },
        )
        .unwrap();
        let strict = GateOptions {
            min_energy: 0.9,
            ..GateOptions::default()
        };
        let v = summarise(&a, "synthetic", &strict);
        assert_eq!(v["verdict"]["criteria"]["mean_energy"]["pass"], false);
        assert_eq!(v["verdict"]["pass"], false);
    }

    #[test]
    fn options_are_validated() {
        let bad = GateOptions {
            max_static_s: -1.0,
            ..GateOptions::default()
        };
        assert_eq!(check(&bad).unwrap_err().code, "ref-bad-option");
        let bad = GateOptions {
            fps_sample: 0.0,
            ..GateOptions::default()
        };
        assert_eq!(check(&bad).unwrap_err().code, "ref-bad-option");
        assert!(check(&GateOptions::default()).is_ok());
    }

    #[test]
    fn an_empty_window_fails_rather_than_passing() {
        let a = analyze(&[], Options::default()).unwrap();
        let v = summarise(&a, "none", &GateOptions::default());
        assert_eq!(v["verdict"]["pass"], false);
    }
}
