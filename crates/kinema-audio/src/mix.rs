//! Mix: a dialogue-led loudness and true-peak pass that reports every change it makes.
//!
//! The mix is defined relative to dialogue. In order:
//!
//! 1. measure every track (BS.1770 integrated LUFS, at the output channel layout);
//! 2. high-pass dialogue at 100 Hz (2nd-order Butterworth biquad);
//! 3. gain the dialogue bus to the target loudness;
//! 4. gain the bed bus to 6 LU under the measured dialogue loudness;
//! 5. duck the beds while dialogue is active, and trim any sfx track that sits more than 3 LU
//!    above the dialogue (sfx are otherwise untouched);
//! 6. sum at each track's start offset;
//! 7. limit to -1 dBTP with a 5 ms lookahead gain reduction; true peak is a 4x oversampled
//!    windowed-sinc estimate, measured before and after.
//!
//! Nothing is resampled. Every constant the mix uses is returned in the report, and every
//! step that ran is logged in `changes`.

use crate::{integrated_lufs, AudioError, SampleFormat, Wav};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::f64::consts::{PI, SQRT_2, TAU};

/// The ceiling the limiter enforces, in dBTP.
pub const CEILING_DBTP: f64 = -1.0;
/// The limiter works to a ceiling this far under -1 dBTP. This build's true-peak meters are
/// not the BS.1770 Annex 2 filter: on real material `hear` read 0.11 dB above this module's
/// own meter, so the margin absorbs that disagreement as well as f32 rounding.
const LIMIT_MARGIN_DB: f64 = 0.3;
const LOOKAHEAD_MS: f64 = 5.0;
const LIMIT_PASSES: usize = 4;
const BED_UNDER_DIALOGUE_LU: f64 = 6.0;
const SFX_TRIM_OVER_LU: f64 = 3.0;
const HPF_HZ: f64 = 100.0;
/// Ducking envelope: a one-pole follower on the dialogue, attack and release time constants.
const DUCK_ATTACK_MS: f64 = 120.0;
const DUCK_RELEASE_MS: f64 = 400.0;
const DUCK_DEPTH_DB: f64 = 6.0;
/// Beds duck fully above `DUCK_THRESHOLD_DBFS + DUCK_KNEE_DB` and not at all below the threshold.
const DUCK_THRESHOLD_DBFS: f64 = -50.0;
const DUCK_KNEE_DB: f64 = 6.0;
/// A final mix within this many LU of the target counts as meeting it.
const TARGET_TOLERANCE_LU: f64 = 1.0;
/// Windowed-sinc taps on each side of an interpolation point (16 in total).
const TP_HALF: usize = 8;

/// A loudness target. Dialogue is set to this integrated loudness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Youtube,
    Podcast,
    Broadcast,
}

impl Target {
    /// Parse `youtube`, `podcast` or `broadcast`.
    pub fn parse(s: &str) -> Result<Self, AudioError> {
        match s {
            "youtube" => Ok(Self::Youtube),
            "podcast" => Ok(Self::Podcast),
            "broadcast" => Ok(Self::Broadcast),
            _ => Err(AudioError {
                code: "audio-unknown-target",
                message: format!("no mix target named '{s}'"),
                hint: "valid targets: youtube, podcast, broadcast",
            }),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Youtube => "youtube",
            Self::Podcast => "podcast",
            Self::Broadcast => "broadcast",
        }
    }

    /// Integrated loudness target in LUFS.
    pub fn lufs(self) -> f64 {
        match self {
            Self::Youtube => -14.0,
            Self::Podcast => -16.0,
            Self::Broadcast => -23.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackRole {
    Dialogue,
    Bed,
    Sfx,
}

/// One input to the mix. `start` is the offset in seconds at which the track begins.
#[derive(Debug, Clone)]
pub struct Track {
    pub name: String,
    pub role: TrackRole,
    pub wav: Wav,
    pub start: f64,
}

/// A track expanded to the output layout, with its start frame and first measurement.
struct Prepared {
    name: String,
    role: TrackRole,
    start: usize,
    data: Vec<f32>,
    lufs: Option<f64>,
}

/// Mix `tracks` to `target`. Returns the mixed 32-bit float WAV and a JSON report with the
/// measured figures, the constants used, `target_met`, every logged change, and `not_done`.
pub fn mix(tracks: &[Track], target: Target) -> Result<(Wav, Value), AudioError> {
    if !tracks.iter().any(|t| t.role == TrackRole::Dialogue) {
        return Err(AudioError {
            code: "audio-no-dialogue",
            message: "the mix has no dialogue track".to_string(),
            hint:
                "the mix is defined relative to dialogue: give at least one track the dialogue role",
        });
    }
    let rate = tracks[0].wav.sample_rate;
    for t in tracks {
        if t.wav.sample_rate != rate {
            return Err(AudioError {
                code: "audio-rate-mismatch",
                message: format!(
                    "track '{}' is {} Hz but '{}' is {rate} Hz",
                    t.name, t.wav.sample_rate, tracks[0].name
                ),
                hint: "resample every track to one rate first; mix never resamples silently",
            });
        }
        let c = usize::from(t.wav.channels);
        if c == 0 || !whole_frames(&t.wav.samples, c) {
            return Err(AudioError {
                code: "audio-corrupt",
                message: format!("track '{}' is not a whole number of frames", t.name),
                hint: "rebuild the track with a non-zero channel count and whole frames",
            });
        }
        if !(t.start.is_finite() && t.start >= 0.0) {
            return Err(AudioError {
                code: "audio-bad-start",
                message: format!("track '{}' starts at {}", t.name, t.start),
                hint: "a track's start is an offset in seconds, zero or later",
            });
        }
    }
    let channels = tracks
        .iter()
        .map(|t| usize::from(t.wav.channels))
        .max()
        .unwrap_or(1);
    for t in tracks {
        let c = usize::from(t.wav.channels);
        if c != channels && c != 1 {
            return Err(AudioError {
                code: "audio-channel-mismatch",
                message: format!(
                    "track '{}' has {c} channels but the mix is {channels}",
                    t.name
                ),
                hint: "mono tracks are copied to every channel; other layouts must match",
            });
        }
    }
    if rate == 0 {
        return Err(AudioError {
            code: "audio-corrupt",
            message: "a track has a zero sample rate".to_string(),
            hint: "rebuild the track at a non-zero rate",
        });
    }

    let rate_f = f64::from(rate);
    let target_lufs = target.lufs();
    let mut changes: Vec<Value> = Vec::new();
    let mut not_done: Vec<String> = vec![
        "no resampling: tracks must already share one rate".to_string(),
        "no loudness correction on the summed mix: the target is set on dialogue, so the final figure is reported, not forced".to_string(),
        "true peak is a 4x windowed-sinc estimate (16 taps), not the BS.1770 interpolator; the first and last 8 samples assume silence beyond the file edges".to_string(),
        "ducking is one shared envelope from the dialogue bus: no per-speaker or look-ahead ducking".to_string(),
        "sfx get a trim at most, never ducking, EQ or panning".to_string(),
        "the limiter has no make-up gain, so a limited mix sits below the target".to_string(),
        "no loudness range (LRA) control".to_string(),
    ];

    // Step 1: expand each track to the output layout and measure it.
    let mut prepared: Vec<Prepared> = Vec::with_capacity(tracks.len());
    for t in tracks {
        let mut data = expand(&t.wav, channels);
        let lufs = measure(rate, channels, &mut data);
        prepared.push(Prepared {
            name: t.name.clone(),
            role: t.role,
            start: (t.start * rate_f).round() as usize,
            data,
            lufs,
        });
    }
    for p in &prepared {
        changes.push(change(
            "measure",
            &p.name,
            None,
            p.lufs,
            format!(
                "{} track, integrated loudness {} at {channels} channel(s)",
                role_word(p.role),
                lufs_words(p.lufs)
            ),
        ));
    }
    let frames = prepared
        .iter()
        .map(|p| p.start + p.data.len() / channels)
        .max()
        .unwrap_or(0);

    // Step 2: 100 Hz high-pass on every dialogue track.
    for p in prepared
        .iter_mut()
        .filter(|p| p.role == TrackRole::Dialogue)
    {
        let before = p.lufs;
        highpass(&mut p.data, channels, rate_f, HPF_HZ);
        let after = measure(rate, channels, &mut p.data);
        changes.push(change(
            "highpass_100hz",
            &p.name,
            before,
            after,
            format!(
                "2nd-order Butterworth high-pass at {HPF_HZ} Hz; integrated loudness {} -> {}",
                lufs_words(before),
                lufs_words(after)
            ),
        ));
    }

    // Step 3: gain the dialogue bus to the target, measuring again after the filter.
    let mut dlg_bus = sum_role(&prepared, TrackRole::Dialogue, channels, frames);
    let dlg_before = measure(rate, channels, &mut dlg_bus);
    let mut dlg_after = None;
    match dlg_before {
        Some(l) => {
            let gain = target_lufs - l;
            scale(&mut dlg_bus, gain);
            dlg_after = measure(rate, channels, &mut dlg_bus);
            changes.push(change(
                "gain_dialogue",
                &names_of(&prepared, TrackRole::Dialogue),
                dlg_before,
                dlg_after,
                format!(
                    "gain {gain:+.2} dB so dialogue reads {:.2} LUFS against the {:.1} LUFS target",
                    dlg_after.unwrap_or(f64::NAN),
                    target_lufs
                ),
            ));
        }
        None => {
            not_done.push(
                "dialogue loudness is not measurable (under 400 ms or silent): no dialogue gain, so beds and sfx have no reference".to_string(),
            );
            changes.push(change(
                "gain_dialogue",
                &names_of(&prepared, TrackRole::Dialogue),
                None,
                None,
                "dialogue not measurable: no gain applied".to_string(),
            ));
        }
    }

    // Step 4: beds sit 6 LU under the measured dialogue loudness.
    let has_beds = prepared.iter().any(|p| p.role == TrackRole::Bed);
    let mut bed_bus = sum_role(&prepared, TrackRole::Bed, channels, frames);
    let mut bed_before_duck = None;
    if has_beds {
        let before = measure(rate, channels, &mut bed_bus);
        match (before, dlg_after) {
            (Some(l), Some(d)) => {
                let bed_target = d - BED_UNDER_DIALOGUE_LU;
                let gain = bed_target - l;
                scale(&mut bed_bus, gain);
                bed_before_duck = measure(rate, channels, &mut bed_bus);
                changes.push(change(
                    "gain_beds",
                    &names_of(&prepared, TrackRole::Bed),
                    before,
                    bed_before_duck,
                    format!(
                        "gain {gain:+.2} dB so beds sit {BED_UNDER_DIALOGUE_LU} LU under dialogue ({:.2} LUFS, before ducking)",
                        bed_target
                    ),
                ));
            }
            _ => {
                not_done.push(
                    "beds were not set against dialogue: dialogue or beds are not measurable"
                        .to_string(),
                );
                changes.push(change(
                    "gain_beds",
                    &names_of(&prepared, TrackRole::Bed),
                    before,
                    None,
                    "beds not measurable against dialogue: no gain applied".to_string(),
                ));
            }
        }
    }

    // Step 5a: duck the beds while dialogue is active.
    let duck = has_beds.then(|| duck_curve(&dlg_bus, channels, rate_f));
    match &duck {
        Some(curve) => {
            let deepest = curve.iter().fold(1.0f32, |m, &g| m.min(g));
            changes.push(change(
                "duck_beds",
                &names_of(&prepared, TrackRole::Bed),
                None,
                Some(20.0 * f64::from(deepest).log10()),
                format!(
                    "ducked up to {DUCK_DEPTH_DB} dB while dialogue is above {DUCK_THRESHOLD_DBFS} dBFS (attack {DUCK_ATTACK_MS} ms, release {DUCK_RELEASE_MS} ms, knee {DUCK_KNEE_DB} dB); value is the deepest duck applied"
                ),
            ));
        }
        None => changes.push(change(
            "duck_beds",
            "beds",
            None,
            None,
            "no bed tracks: nothing to duck".to_string(),
        )),
    }

    // Step 5b: sfx get a trim only when they sit more than 3 LU above dialogue.
    for p in prepared.iter_mut().filter(|p| p.role == TrackRole::Sfx) {
        match (p.lufs, dlg_after) {
            (Some(l), Some(d)) if l > d + SFX_TRIM_OVER_LU => {
                let gain = d - l;
                scale(&mut p.data, gain);
                let after = measure(rate, channels, &mut p.data);
                changes.push(change(
                    "sfx_trim",
                    &p.name,
                    Some(l),
                    after,
                    format!(
                        "sfx sat {:.2} LU above dialogue (more than {SFX_TRIM_OVER_LU} LU): trimmed {gain:+.2} dB to dialogue loudness",
                        l - d
                    ),
                ));
            }
            (Some(l), Some(_)) => changes.push(change(
                "sfx_check",
                &p.name,
                Some(l),
                Some(l),
                format!("within {SFX_TRIM_OVER_LU} LU of dialogue: left alone"),
            )),
            _ => changes.push(change(
                "sfx_check",
                &p.name,
                p.lufs,
                None,
                "not measurable against dialogue: left alone".to_string(),
            )),
        }
    }

    // Step 6: sum. The dialogue bus is the accumulator; beds are ducked as they are added.
    let mut out = dlg_bus;
    if let Some(curve) = &duck {
        for ((frame_out, frame_bed), g) in out
            .chunks_mut(channels)
            .zip(bed_bus.chunks(channels))
            .zip(curve)
        {
            for (o, b) in frame_out.iter_mut().zip(frame_bed) {
                *o += *b * *g;
            }
        }
    }
    for p in prepared.iter().filter(|p| p.role == TrackRole::Sfx) {
        add_at(&mut out, p.start * channels, &p.data);
    }
    changes.push(change(
        "sum",
        "mix",
        None,
        Some(frames as f64 / rate_f),
        format!(
            "summed {} track(s) at their start offsets into {frames} frames ({:.3} s)",
            prepared.len(),
            frames as f64 / rate_f
        ),
    ));

    // Step 7: true-peak limit to -1 dBTP.
    let tp_before = true_peak_dbtp(&out, channels);
    changes.push(change(
        "measure_true_peak",
        "mix",
        None,
        tp_before,
        format!("4x true peak {} before limiting", dbtp_words(tp_before)),
    ));
    let limit_run = if tp_before.is_some_and(|v| v > CEILING_DBTP) {
        Some(limit(&mut out, channels, rate_f))
    } else {
        None
    };
    let tp_after = true_peak_dbtp(&out, channels);
    let limit_words = match &limit_run {
        Some(l) => format!(
            "limited to {CEILING_DBTP} dBTP with a {LOOKAHEAD_MS} ms lookahead: {} pass(es), deepest gain reduction {:.2} dB, converged {}",
            l.passes, l.max_reduction_db, l.converged
        ),
        None => format!("true peak already at or under {CEILING_DBTP} dBTP: no limiting"),
    };
    changes.push(change("limit", "mix", tp_before, tp_after, limit_words));
    if limit_run.as_ref().is_some_and(|l| !l.converged) {
        not_done.push("the limiter did not reach the ceiling within its pass limit".to_string());
    }

    // Step 8: measure the result against the target.
    let final_lufs = measure(rate, channels, &mut out);
    let target_met = final_lufs.is_some_and(|l| (l - target_lufs).abs() <= TARGET_TOLERANCE_LU);
    changes.push(change(
        "measure_final",
        "mix",
        None,
        final_lufs,
        format!(
            "final integrated loudness {} against the {target_lufs:.1} LUFS target ({})",
            lufs_words(final_lufs),
            if target_met {
                "within 1 LU"
            } else {
                "outside 1 LU"
            }
        ),
    ));

    let report = json!({
        "target": target.name(),
        "target_lufs": target_lufs,
        "sample_rate": rate,
        "channels": channels,
        "frames": frames,
        "duration": round3(frames as f64 / rate_f),
        "dialogue_lufs_after_gain": dlg_after.map(round3),
        "bed_lufs_before_duck": bed_before_duck.map(round3),
        "true_peak_before_dbtp": tp_before.map(round3),
        "true_peak_after_dbtp": tp_after.map(round3),
        "final_lufs_integrated": final_lufs.map(round3),
        "target_met": target_met,
        "target_tolerance_lu": TARGET_TOLERANCE_LU,
        "constants": {
            "highpass_hz": HPF_HZ,
            "bed_under_dialogue_lu": BED_UNDER_DIALOGUE_LU,
            "sfx_trim_over_lu": SFX_TRIM_OVER_LU,
            "duck_attack_ms": DUCK_ATTACK_MS,
            "duck_release_ms": DUCK_RELEASE_MS,
            "duck_depth_db": DUCK_DEPTH_DB,
            "duck_threshold_dbfs": DUCK_THRESHOLD_DBFS,
            "duck_knee_db": DUCK_KNEE_DB,
            "ceiling_dbtp": CEILING_DBTP,
            "lookahead_ms": LOOKAHEAD_MS,
            "oversampling": 4,
        },
        "changes": changes,
        "not_done": not_done,
    });
    let wav = Wav {
        sample_rate: rate,
        channels: channels as u16,
        bits: 32,
        format: SampleFormat::Float,
        samples: out,
    };
    Ok((wav, report))
}

fn role_word(role: TrackRole) -> &'static str {
    match role {
        TrackRole::Dialogue => "dialogue",
        TrackRole::Bed => "bed",
        TrackRole::Sfx => "sfx",
    }
}

fn names_of(prepared: &[Prepared], role: TrackRole) -> String {
    let names: Vec<&str> = prepared
        .iter()
        .filter(|p| p.role == role)
        .map(|p| p.name.as_str())
        .collect();
    if names.is_empty() {
        "none".to_string()
    } else {
        names.join(", ")
    }
}

fn lufs_words(l: Option<f64>) -> String {
    match l {
        Some(v) => format!("{v:.2} LUFS"),
        None => "not measurable (under 400 ms or silent)".to_string(),
    }
}

fn dbtp_words(v: Option<f64>) -> String {
    match v {
        Some(x) => format!("{x:.2} dBTP"),
        None => "not measurable (silent)".to_string(),
    }
}

fn change(
    step: &str,
    track: &str,
    before: Option<f64>,
    after: Option<f64>,
    words: String,
) -> Value {
    json!({
        "step": step,
        "track": track,
        "before": before.map(round3),
        "after": after.map(round3),
        "words": words,
    })
}

fn round3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// True when `samples` divides into whole frames of `channels` (`channels` non-zero).
fn whole_frames(samples: &[f32], channels: usize) -> bool {
    samples.chunks_exact(channels).remainder().is_empty()
}

/// Copy a track to `channels`, duplicating a mono track into every channel.
fn expand(wav: &Wav, channels: usize) -> Vec<f32> {
    if usize::from(wav.channels) == channels {
        return wav.samples.clone();
    }
    let mut out = Vec::with_capacity(wav.samples.len() * channels);
    for &s in &wav.samples {
        for _ in 0..channels {
            out.push(s);
        }
    }
    out
}

/// Integrated loudness of interleaved samples. The buffer is moved into a WAV and back, so
/// nothing is copied.
fn measure(rate: u32, channels: usize, data: &mut Vec<f32>) -> Option<f64> {
    let wav = Wav {
        sample_rate: rate,
        channels: channels as u16,
        bits: 32,
        format: SampleFormat::Float,
        samples: std::mem::take(data),
    };
    let lufs = integrated_lufs(&wav);
    *data = wav.samples;
    lufs
}

fn scale(data: &mut [f32], db: f64) {
    let g = 10f64.powf(db / 20.0) as f32;
    for s in data {
        *s *= g;
    }
}

/// Sum every track of `role` onto a timeline of `frames` frames.
fn sum_role(prepared: &[Prepared], role: TrackRole, channels: usize, frames: usize) -> Vec<f32> {
    let mut bus = vec![0f32; frames * channels];
    for p in prepared.iter().filter(|p| p.role == role) {
        add_at(&mut bus, p.start * channels, &p.data);
    }
    bus
}

fn add_at(bus: &mut [f32], at: usize, src: &[f32]) {
    for (b, s) in bus[at..at + src.len()].iter_mut().zip(src) {
        *b += *s;
    }
}

/// Second-order Butterworth high-pass (RBJ cookbook, Q = 1/sqrt 2), run per channel in place.
fn highpass(data: &mut [f32], channels: usize, rate: f64, hz: f64) {
    let w0 = TAU * hz / rate;
    let (cw, alpha) = (w0.cos(), w0.sin() / SQRT_2);
    let a0 = 1.0 + alpha;
    let b0 = (1.0 + cw) / 2.0 / a0;
    let b1 = -(1.0 + cw) / a0;
    let a1 = -2.0 * cw / a0;
    let a2 = (1.0 - alpha) / a0;
    for c in 0..channels {
        let (mut z1, mut z2) = (0.0f64, 0.0f64);
        for i in (c..data.len()).step_by(channels) {
            let x = f64::from(data[i]);
            let y = b0 * x + z1;
            z1 = b1 * x - a1 * y + z2;
            z2 = b0 * x - a2 * y;
            data[i] = y as f32;
        }
    }
}

/// Per-frame bed gain. A one-pole follower on the mean absolute dialogue level (120 ms attack,
/// 400 ms release) sets how far beds duck: none below -50 dBFS, the full 6 dB above -44 dBFS.
fn duck_curve(bus: &[f32], channels: usize, rate: f64) -> Vec<f32> {
    let coef = |ms: f64| (-1.0 / (ms * 0.001 * rate)).exp();
    let (attack, release) = (coef(DUCK_ATTACK_MS), coef(DUCK_RELEASE_MS));
    let mut env = 0.0f64;
    bus.chunks(channels)
        .map(|frame| {
            let level = frame.iter().map(|s| f64::from(s.abs())).sum::<f64>() / channels as f64;
            let k = if level > env { attack } else { release };
            env = k * env + (1.0 - k) * level;
            let db = 20.0 * env.max(1e-12).log10();
            let active = ((db - DUCK_THRESHOLD_DBFS) / DUCK_KNEE_DB).clamp(0.0, 1.0);
            10f64.powf(-DUCK_DEPTH_DB * active / 20.0) as f32
        })
        .collect()
}

fn sinc(t: f64) -> f64 {
    if t == 0.0 {
        1.0
    } else {
        (PI * t).sin() / (PI * t)
    }
}

/// Windowed-sinc kernels for the 4x points between samples (phases 1/4, 1/2, 3/4). Each row
/// covers taps `-(TP_HALF-1)..=TP_HALF` around the sample to its left and sums to one.
fn interp_kernels() -> [[f64; 2 * TP_HALF]; 3] {
    let mut out = [[0.0f64; 2 * TP_HALF]; 3];
    for (p, row) in out.iter_mut().enumerate() {
        let frac = (p + 1) as f64 / 4.0;
        for (k, tap) in row.iter_mut().enumerate() {
            let j = k as f64 - (TP_HALF as f64 - 1.0);
            let t = j - frac;
            // Blackman-Harris (about -92 dB sidelobes): a Hann taper leaks about 1% at a
            // quarter of the sample rate, which read as a 0.1 dB overshoot on a unit sine.
            let u = t / TP_HALF as f64;
            let w = if u.abs() < 1.0 {
                0.35875
                    + 0.48829 * (PI * u).cos()
                    + 0.14128 * (2.0 * PI * u).cos()
                    + 0.01168 * (3.0 * PI * u).cos()
            } else {
                0.0
            };
            *tap = sinc(t) * w;
        }
        let sum: f64 = row.iter().sum();
        for tap in row.iter_mut() {
            *tap /= sum;
        }
    }
    out
}

/// The largest true-peak estimate of each frame, across channels. Each frame covers the
/// segment from its own sample to the next, and the sample itself.
fn frame_true_peaks(data: &[f32], channels: usize, kernels: &[[f64; 2 * TP_HALF]; 3]) -> Vec<f32> {
    let frames = data.len() / channels;
    let mut out = vec![0f32; frames];
    for (i, peak) in out.iter_mut().enumerate() {
        let mut best = 0.0f64;
        for c in 0..channels {
            let at = |j: isize| -> f64 {
                let k = i as isize + j;
                if k < 0 || k >= frames as isize {
                    0.0
                } else {
                    f64::from(data[k as usize * channels + c])
                }
            };
            best = best.max(at(0).abs());
            for kernel in kernels {
                let v: f64 = kernel
                    .iter()
                    .enumerate()
                    .map(|(t, w)| w * at(t as isize - (TP_HALF as isize - 1)))
                    .sum();
                best = best.max(v.abs());
            }
        }
        *peak = best as f32;
    }
    out
}

/// True peak in dBTP over the whole buffer, or `None` for silence.
fn true_peak_dbtp(data: &[f32], channels: usize) -> Option<f64> {
    let kernels = interp_kernels();
    let peak = frame_true_peaks(data, channels, &kernels)
        .iter()
        .fold(0.0f64, |m, &p| m.max(f64::from(p)));
    (peak > 0.0).then(|| 20.0 * peak.log10())
}

/// True peak in dBTP of a whole track, measured with the meter the limiter works to.
/// `None` for silence. Exposed so a checker can read a timeline's peak without a mix.
pub fn track_true_peak_dbtp(wav: &Wav) -> Option<f64> {
    true_peak_dbtp(&wav.samples, wav.channels as usize)
}

/// Minimum of `x` over a window of `radius` samples either side (clipped at the ends), in
/// O(n) with a monotonic deque.
fn sliding_min(x: &[f64], radius: usize) -> Vec<f64> {
    let n = x.len();
    let mut out = vec![1.0f64; n];
    let mut deque: VecDeque<usize> = VecDeque::new();
    let mut next = 0usize;
    for (i, slot) in out.iter_mut().enumerate() {
        let hi = (i + radius).min(n.saturating_sub(1));
        while next <= hi && next < n {
            while deque.back().is_some_and(|&b| x[b] >= x[next]) {
                deque.pop_back();
            }
            deque.push_back(next);
            next += 1;
        }
        let lo = i.saturating_sub(radius);
        while deque.front().is_some_and(|&f| f < lo) {
            deque.pop_front();
        }
        if let Some(&f) = deque.front() {
            *slot = x[f];
        }
    }
    out
}

/// Mean over a window of `radius` samples either side (clipped at the ends).
fn moving_average(x: &[f64], radius: usize) -> Vec<f64> {
    let n = x.len();
    let mut prefix = vec![0.0f64; n + 1];
    for (i, &v) in x.iter().enumerate() {
        prefix[i + 1] = prefix[i] + v;
    }
    (0..n)
        .map(|i| {
            let lo = i.saturating_sub(radius);
            let hi = (i + radius + 1).min(n);
            (prefix[hi] - prefix[lo]) / (hi - lo) as f64
        })
        .collect()
}

struct LimitRun {
    passes: usize,
    max_reduction_db: f64,
    converged: bool,
}

/// Lookahead limiter on the true peak. Each pass takes the gain each frame needs to sit under
/// the ceiling, takes the lowest gain across a window of the lookahead length, then averages
/// over the same window. Every frame's gain stays at or under its own requirement, so the
/// limited output cannot overshoot where it was measured. The true peak is re-measured after
/// each pass.
fn limit(data: &mut [f32], channels: usize, rate: f64) -> LimitRun {
    let kernels = interp_kernels();
    let ceiling = 10f64.powf((CEILING_DBTP - LIMIT_MARGIN_DB) / 20.0);
    let radius = ((LOOKAHEAD_MS * 0.001 * rate).round() as usize).max(1);
    let mut max_reduction_db = 0.0f64;
    for pass in 0..=LIMIT_PASSES {
        let tp = frame_true_peaks(data, channels, &kernels);
        let peak = tp.iter().fold(0.0f64, |m, &p| m.max(f64::from(p)));
        if peak <= ceiling {
            return LimitRun {
                passes: pass,
                max_reduction_db,
                converged: true,
            };
        }
        if pass == LIMIT_PASSES {
            break;
        }
        let required: Vec<f64> = tp
            .iter()
            .map(|&p| {
                let p = f64::from(p);
                if p > ceiling {
                    ceiling / p
                } else {
                    1.0
                }
            })
            .collect();
        let gain = moving_average(&sliding_min(&required, radius), radius);
        let lowest = gain.iter().fold(1.0f64, |m, &g| m.min(g));
        max_reduction_db = max_reduction_db.max(-20.0 * lowest.log10());
        for (frame, &g) in data.chunks_mut(channels).zip(&gain) {
            let g = g as f32;
            for s in frame {
                *s *= g;
            }
        }
    }
    LimitRun {
        passes: LIMIT_PASSES,
        max_reduction_db,
        converged: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn wav(rate: u32, samples: Vec<f32>) -> Wav {
        Wav {
            sample_rate: rate,
            channels: 1,
            bits: 32,
            format: SampleFormat::Float,
            samples,
        }
    }

    fn sine(rate: u32, hz: f64, amp: f64, secs: f64) -> Vec<f32> {
        (0..(f64::from(rate) * secs) as usize)
            .map(|i| (amp * (TAU * hz * i as f64 / f64::from(rate)).sin()) as f32)
            .collect()
    }

    /// 1 kHz tone bursts, 0.4 s on and 0.4 s off: a stand-in for speech.
    fn bursts(rate: u32, secs: f64) -> Vec<f32> {
        (0..(f64::from(rate) * secs) as usize)
            .map(|i| {
                let t = i as f64 / f64::from(rate);
                if t % 0.8 < 0.4 {
                    (0.5 * (TAU * 1000.0 * t).sin()) as f32
                } else {
                    0.0
                }
            })
            .collect()
    }

    /// Scale `samples` so their integrated loudness is exactly `lufs`.
    fn calibrated(rate: u32, samples: Vec<f32>, lufs: f64) -> Wav {
        let w = wav(rate, samples);
        let now = integrated_lufs(&w).expect("calibration signal is measurable");
        let g = 10f32.powf(((lufs - now) / 20.0) as f32);
        wav(rate, w.samples.iter().map(|s| s * g).collect())
    }

    fn track(name: &str, role: TrackRole, w: Wav, start: f64) -> Track {
        Track {
            name: name.to_string(),
            role,
            wav: w,
            start,
        }
    }

    fn dialogue_at_minus_thirty() -> Wav {
        calibrated(RATE, bursts(RATE, 10.0), -30.0)
    }

    /// Two loud, steady tones: a bed that is far hotter than dialogue.
    fn loud_pad() -> Wav {
        let a = sine(RATE, 220.0, 0.6, 10.0);
        let b = sine(RATE, 330.0, 0.6, 10.0);
        wav(RATE, a.iter().zip(&b).map(|(x, y)| x + y).collect())
    }

    fn num(rep: &Value, key: &str) -> f64 {
        rep[key]
            .as_f64()
            .unwrap_or_else(|| panic!("no number at {key}"))
    }

    fn find_change<'a>(rep: &'a Value, step: &str) -> &'a Value {
        rep["changes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["step"] == step)
            .unwrap_or_else(|| panic!("no change logged for step {step}"))
    }

    #[test]
    fn target_names_and_levels() {
        assert_eq!(Target::parse("youtube").unwrap().lufs(), -14.0);
        assert_eq!(Target::parse("podcast").unwrap().lufs(), -16.0);
        assert_eq!(Target::parse("broadcast").unwrap().lufs(), -23.0);
        assert_eq!(
            Target::parse("tv").unwrap_err().code,
            "audio-unknown-target"
        );
    }

    #[test]
    fn dialogue_lands_on_the_target() {
        let t = [track(
            "dialogue",
            TrackRole::Dialogue,
            dialogue_at_minus_thirty(),
            0.0,
        )];
        let (out, rep) = mix(&t, Target::Youtube).unwrap();
        assert_eq!(out.sample_rate, RATE);
        let dlg = num(&rep, "dialogue_lufs_after_gain");
        assert!((dlg + 14.0).abs() < 0.5, "dialogue at {dlg} LUFS");
        let fin = num(&rep, "final_lufs_integrated");
        assert!((fin + 14.0).abs() < 0.5, "final at {fin} LUFS");
        assert_eq!(rep["target_met"], json!(true));
    }

    #[test]
    fn the_bed_measures_six_lu_under_dialogue_before_ducking() {
        let t = [
            track(
                "dialogue",
                TrackRole::Dialogue,
                dialogue_at_minus_thirty(),
                0.0,
            ),
            track("pad", TrackRole::Bed, loud_pad(), 0.0),
        ];
        let (_, rep) = mix(&t, Target::Youtube).unwrap();
        let dlg = num(&rep, "dialogue_lufs_after_gain");
        let bed = num(&rep, "bed_lufs_before_duck");
        assert!(((dlg - bed) - 6.0).abs() < 0.1, "dialogue {dlg}, bed {bed}");
    }

    #[test]
    fn a_hot_input_is_held_under_minus_one_dbtp() {
        // Sparse full-scale clicks have a huge crest factor: pushed to -20 LUFS for the bed,
        // they must be limited.
        let mut clicks = vec![0.0f32; RATE as usize * 10];
        for i in (0..clicks.len()).step_by(4_800) {
            clicks[i] = 1.0;
            clicks[i + 1] = -1.0;
        }
        let t = [
            track(
                "dialogue",
                TrackRole::Dialogue,
                dialogue_at_minus_thirty(),
                0.0,
            ),
            track("clicks", TrackRole::Bed, wav(RATE, clicks), 0.0),
        ];
        let (out, rep) = mix(&t, Target::Youtube).unwrap();
        let before = num(&rep, "true_peak_before_dbtp");
        let after = num(&rep, "true_peak_after_dbtp");
        assert!(before > CEILING_DBTP, "input was not hot: {before} dBTP");
        assert!(after <= CEILING_DBTP, "output at {after} dBTP");
        // The report and an independent measurement of the written samples agree.
        let channels = 1;
        let recheck = true_peak_dbtp(&out.samples, channels).unwrap();
        assert!(recheck <= CEILING_DBTP, "recheck {recheck} dBTP");
        assert_eq!(rep["constants"]["oversampling"], json!(4));
    }

    #[test]
    fn the_changes_log_names_each_step() {
        let t = [
            track(
                "dialogue",
                TrackRole::Dialogue,
                dialogue_at_minus_thirty(),
                0.0,
            ),
            track("pad", TrackRole::Bed, loud_pad(), 0.0),
        ];
        let (_, rep) = mix(&t, Target::Youtube).unwrap();
        let changes = rep["changes"].as_array().unwrap();
        assert!(!changes.is_empty());
        for step in [
            "measure",
            "highpass_100hz",
            "gain_dialogue",
            "gain_beds",
            "duck_beds",
            "sum",
            "measure_true_peak",
            "limit",
            "measure_final",
        ] {
            find_change(&rep, step);
        }
        assert!(rep["not_done"].as_array().unwrap().len() >= 3);
    }

    #[test]
    fn a_hot_sfx_track_is_trimmed_to_dialogue_loudness() {
        let sfx = calibrated(RATE, sine(RATE, 1500.0, 0.5, 6.0), -4.0);
        let t = [
            track(
                "dialogue",
                TrackRole::Dialogue,
                dialogue_at_minus_thirty(),
                0.0,
            ),
            track("hit", TrackRole::Sfx, sfx, 1.0),
        ];
        let (_, rep) = mix(&t, Target::Youtube).unwrap();
        let trim = find_change(&rep, "sfx_trim");
        let after = trim["after"].as_f64().unwrap();
        assert!((after + 14.0).abs() < 0.2, "sfx after trim at {after}");
    }

    #[test]
    fn a_quiet_sfx_track_is_left_alone() {
        let sfx = calibrated(RATE, sine(RATE, 1500.0, 0.5, 6.0), -20.0);
        let t = [
            track(
                "dialogue",
                TrackRole::Dialogue,
                dialogue_at_minus_thirty(),
                0.0,
            ),
            track("tick", TrackRole::Sfx, sfx, 0.0),
        ];
        let (_, rep) = mix(&t, Target::Youtube).unwrap();
        assert!(rep["changes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["step"] != "sfx_trim"));
        assert!(find_change(&rep, "sfx_check")["words"]
            .as_str()
            .unwrap()
            .contains("left alone"));
    }

    #[test]
    fn a_rate_mismatch_is_refused() {
        let t = [
            track(
                "dialogue",
                TrackRole::Dialogue,
                dialogue_at_minus_thirty(),
                0.0,
            ),
            track(
                "bed",
                TrackRole::Bed,
                wav(44_100, sine(44_100, 220.0, 0.1, 2.0)),
                0.0,
            ),
        ];
        let err = mix(&t, Target::Youtube).unwrap_err();
        assert_eq!(err.code, "audio-rate-mismatch");
        assert!(err.hint.contains("resample"));
    }

    #[test]
    fn a_mix_without_dialogue_is_refused() {
        let t = [track("pad", TrackRole::Bed, loud_pad(), 0.0)];
        assert_eq!(
            mix(&t, Target::Youtube).unwrap_err().code,
            "audio-no-dialogue"
        );
        assert_eq!(
            mix(&[], Target::Youtube).unwrap_err().code,
            "audio-no-dialogue"
        );
    }

    #[test]
    fn a_start_offset_places_the_track_later() {
        let t = [track(
            "dialogue",
            TrackRole::Dialogue,
            dialogue_at_minus_thirty(),
            2.0,
        )];
        let (out, rep) = mix(&t, Target::Youtube).unwrap();
        assert!((num(&rep, "duration") - 12.0).abs() < 0.001);
        assert!(out.samples[..RATE as usize].iter().all(|&s| s == 0.0));
    }

    #[test]
    fn the_high_pass_takes_out_rumble() {
        let mut data = sine(RATE, 40.0, 0.5, 2.0);
        let before: f64 = data[RATE as usize..]
            .iter()
            .map(|&s| f64::from(s * s))
            .sum();
        highpass(&mut data, 1, f64::from(RATE), HPF_HZ);
        let after: f64 = data[RATE as usize..]
            .iter()
            .map(|&s| f64::from(s * s))
            .sum();
        // A 40 Hz tone is about 16 dB down through a 2nd-order 100 Hz high-pass.
        assert!(after < before * 0.1, "power ratio {}", after / before);
    }

    #[test]
    fn the_duck_is_full_while_speech_plays_and_gone_after_release() {
        let mut bus = sine(RATE, 1000.0, 0.3, 1.0);
        bus.extend(vec![0.0f32; RATE as usize * 6]);
        let curve = duck_curve(&bus, 1, f64::from(RATE));
        let during = f64::from(curve[RATE as usize / 2]);
        assert!(
            (20.0 * during.log10() + DUCK_DEPTH_DB).abs() < 0.3,
            "during {during}"
        );
        assert!((f64::from(curve[bus.len() - 1]) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn the_true_peak_sees_an_intersample_overshoot() {
        // A sine at a quarter of the sample rate with a 45 degree phase: every sample is
        // 0.707, but the waveform peaks at 1.0 between two samples. Only interior frames are
        // read: the interpolator assumes silence beyond the file edges, so a signal that starts
        // mid-cycle reads off at the first and last few samples.
        let n = 4_000;
        let samples: Vec<f32> = (0..n)
            .map(|i| (TAU * 0.25 * i as f64 + PI / 4.0).sin() as f32)
            .collect();
        let interior = 100..n - 100;
        let sample_peak = samples[interior.clone()]
            .iter()
            .fold(0.0f32, |m, s| m.max(s.abs()));
        let sample_db = 20.0 * f64::from(sample_peak).log10();
        assert!(sample_db < -2.9, "sample peak {sample_db}");
        let kernels = interp_kernels();
        let tp = frame_true_peaks(&samples, 1, &kernels)[interior]
            .iter()
            .fold(0.0f64, |m, &p| m.max(f64::from(p)));
        let tp_db = 20.0 * tp.log10();
        assert!(tp_db.abs() < 0.05, "true peak {tp_db} dBTP");
    }

    #[test]
    fn sliding_min_and_average_agree_with_brute_force() {
        let x: Vec<f64> = (0..50).map(|i| ((i * 37 % 11) as f64) / 10.0).collect();
        let r = 3usize;
        let fast_min = sliding_min(&x, r);
        let fast_avg = moving_average(&x, r);
        for i in 0..x.len() {
            let lo = i.saturating_sub(r);
            let hi = (i + r + 1).min(x.len());
            let w = &x[lo..hi];
            let m = w.iter().fold(f64::INFINITY, |a, &b| a.min(b));
            let a = w.iter().sum::<f64>() / w.len() as f64;
            assert!((fast_min[i] - m).abs() < 1e-12, "min at {i}");
            assert!((fast_avg[i] - a).abs() < 1e-12, "avg at {i}");
        }
    }
}
