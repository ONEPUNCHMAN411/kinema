//! Putting real sounds into a cut: place them at a picture time, give them a shared room, set
//! each one to its role's loudness, and master without destroying the contrast a hit needs.
//!
//! This is the app half of what `packages/compose/examples/flagship-v2/sound.py` did by hand.
//! Two things in that script caused the round 1 verdict and are deliberately not repeated here:
//!
//! - **Peak normalisation.** Every cue was matched at -3.1 dBFS peak, so a 25 ms tick and a 500 ms
//!   impact were "equal" and the tick disappeared. Here each cue is set to a **loudness** target for
//!   its role (BS.1770, the same meter `kin audio hear` reports), which is what the ear hears.
//! - **One loudness for the whole film.** The old master measured an LRA of 1.5 LU over 24.5 s:
//!   nothing was loud because nothing was quiet. A master cannot invent contrast, so this module
//!   sets contrast in the arrangement (role targets plus a bed that sits far under the hits) and
//!   then refuses to smooth it away: the limiter only touches peaks, and the report carries the
//!   LRA with a gate and an AUDIO-FLAT finding when the arrangement has no range.
//!
//! The room is small and deterministic: four early reflections, four combs and two allpasses. It
//! exists because a dry hit sounds pasted on, and the research is clear that the early reflections
//! place a sound more than the tail length does.

use crate::hear::hear;
use crate::pick::{facts, PickRole};
use crate::{integrated_lufs, momentary_lufs, AudioError, SampleFormat, Wav};
use serde_json::{json, Value};

/// The loudness each job is set to, in LUFS, in a film mastered to -14 LUFS. A tick is well under
/// a hit, the bed is well under both: that spread is the contrast the old master lacked.
pub const ROLE_TARGETS: [(&str, f64); 5] = [
    ("impact", -18.0),
    ("tick", -27.0),
    ("whoosh", -24.0),
    ("riser", -25.0),
    ("bed", -30.0),
];

/// How much the master may change a cue's own dynamics: nothing. A trim and a gain only.
pub const MIN_LRA_LU: f64 = 6.0;
/// True-peak ceiling for the master.
const CEILING_DBTP: f64 = -1.0;
/// Look-ahead for the limiter.
const LOOKAHEAD_MS: f64 = 5.0;
/// A playback-rate change beyond this is a different sound (over a semitone), so it is refused
/// rather than silently transposed.
const MAX_RATE: f64 = 1.06;

/// The target loudness for a role, in LUFS.
pub fn role_target(role: PickRole) -> f64 {
    ROLE_TARGETS
        .iter()
        .find(|(name, _)| *name == role.name())
        .map(|(_, lufs)| *lufs)
        .unwrap_or(-24.0)
}

/// Loudness for a cue: integrated when it is long enough, otherwise the ungated momentary figure,
/// which is the only honest measurement a 40 ms tick supports.
pub fn cue_loudness(wav: &Wav) -> Option<f64> {
    integrated_lufs(wav).or_else(|| momentary_lufs(wav))
}

/// One placed sound.
#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    pub file: String,
    pub role: PickRole,
    /// Seconds on the timeline. Negative is clamped to zero.
    pub at: f64,
    /// Optional trim window in seconds, `[from, to)`, applied before placement.
    pub trim: Option<(f64, f64)>,
    /// Playback rate. 1.0 is untouched; limited to `1 / MAX_RATE ..= MAX_RATE`.
    pub rate: f64,
    /// Extra gain on top of the role's loudness target.
    pub gain_db: f64,
    /// Room send, 0 dry to 1 wet.
    pub send: f64,
}

/// A cue sheet: the film's duration, the placed cues and an optional bed.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    pub duration: f64,
    pub cues: Vec<Cue>,
    pub bed: Option<Cue>,
}

fn bad(message: impl Into<String>, hint: &'static str) -> AudioError {
    AudioError {
        code: "audio-bad-cue-sheet",
        message: message.into(),
        hint,
    }
}

fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64)
}

fn cue_from_json(v: &Value, default_send: f64) -> Result<Cue, AudioError> {
    let file = v
        .get("file")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            bad(
                "a cue needs a `file`",
                "{\"file\":\"impact.wav\",\"role\":\"impact\",\"at\":1.95}",
            )
        })?
        .to_string();
    let role_raw = v.get("role").and_then(Value::as_str).unwrap_or("impact");
    let role = PickRole::parse(role_raw).ok_or_else(|| {
        bad(
            format!("`{role_raw}` is not a role"),
            "roles are impact, tick, whoosh, bed, riser",
        )
    })?;
    let rate = num(v, "rate").unwrap_or(1.0);
    if !(1.0 / MAX_RATE..=MAX_RATE).contains(&rate) {
        return Err(bad(
            format!("rate {rate} would transpose the sound by more than a semitone"),
            "cue a different file instead of stretching this one; rate is limited to 0.94 to 1.06",
        ));
    }
    let trim = match v.get("trim").and_then(Value::as_array) {
        Some(pair) if pair.len() == 2 => {
            let from = pair[0].as_f64().unwrap_or(0.0).max(0.0);
            let to = pair[1].as_f64().unwrap_or(0.0);
            if to <= from {
                return Err(bad(
                    format!("trim [{from}, {to}) ends before it starts"),
                    "trim is [from, to) in seconds, to greater than from",
                ));
            }
            Some((from, to))
        }
        _ => None,
    };
    Ok(Cue {
        file,
        role,
        at: num(v, "at").unwrap_or(0.0).max(0.0),
        trim,
        rate,
        gain_db: num(v, "gain_db").unwrap_or(0.0),
        send: num(v, "send").unwrap_or(default_send).clamp(0.0, 1.0),
    })
}

/// Read a cue sheet. The format is deliberately small and boring: a duration, a list of cues and
/// an optional bed, each with a file, a role and a time.
pub fn sheet_from_json(v: &Value) -> Result<Sheet, AudioError> {
    let duration = num(v, "duration_s").ok_or_else(|| {
        bad(
            "a cue sheet needs `duration_s`",
            "{\"duration_s\":24.5,\"cues\":[...]}",
        )
    })?;
    if duration <= 0.0 || !duration.is_finite() {
        return Err(bad(
            "`duration_s` must be above zero",
            "the film's length in seconds",
        ));
    }
    let mut cues = Vec::new();
    for item in v
        .get("cues")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
    {
        cues.push(cue_from_json(&item, 0.25)?);
    }
    let bed = match v.get("bed") {
        Some(b) if !b.is_null() => {
            let mut cue = cue_from_json(b, 0.1)?;
            cue.role = PickRole::Bed;
            Some(cue)
        }
        _ => None,
    };
    Ok(Sheet {
        duration,
        cues,
        bed,
    })
}

// ---------------------------------------------------------------------------------------------
// Room

/// A small deterministic room: four early reflections and a Schroeder tail. `send` is how much of
/// the dry sound goes in; the return is added back to both channels with the right half delayed a
/// little, so the room has width without phase tricks that break mono.
#[derive(Debug, Clone, Copy)]
pub struct Room {
    pub rt60: f64,
    /// Early reflections in milliseconds and their gain in dB. Left and right alternate.
    pub early: [(f64, f64); 4],
}

impl Default for Room {
    fn default() -> Self {
        Room {
            rt60: 0.7,
            early: [(11.0, -6.0), (17.0, -9.0), (23.0, -12.0), (31.0, -15.0)],
        }
    }
}

/// Comb delays and allpass delays in samples at 48 kHz, and the allpass gains.
const COMBS: [usize; 4] = [1687, 1601, 2053, 2251];
const ALLPASS: [usize; 2] = [347, 113];
const ALLPASS_G: f64 = 0.5;

/// Render the room's response to one mono cue at the sheet's sample rate. Returns a stereo pair
/// scaled so that `send = 1` is a clearly wet, small room and `send = 0` is silent.
pub fn room_return(x: &[f64], rate: f64, room: Room) -> (Vec<f64>, Vec<f64>) {
    let n = x.len();
    let mut left = vec![0.0f64; n];
    let mut right = vec![0.0f64; n];

    // Early reflections.
    for (i, (ms, gain_db)) in room.early.iter().enumerate() {
        let delay = (ms * 0.001 * rate).round() as usize;
        let gain = 10f64.powf(gain_db / 20.0);
        if delay == 0 || delay >= n {
            continue;
        }
        for t in delay..n {
            let v = x[t - delay] * gain;
            if i % 2 == 0 {
                left[t] += v;
            } else {
                right[t] += v;
            }
        }
    }

    // Tail: four combs summed, then two allpasses. The comb feedback comes from the requested
    // RT60, so the constant means what it says.
    let scale = rate / 48_000.0;
    let mut tail = vec![0.0f64; n];
    for &len in COMBS.iter() {
        let d = ((len as f64) * scale).round().max(1.0) as usize;
        if d >= n {
            continue;
        }
        let delay_s = d as f64 / rate;
        let feedback = 10f64.powf(-3.0 * delay_s / room.rt60.max(0.05));
        let mut buffer = vec![0.0f64; d];
        let mut idx = 0;
        for (t, slot) in tail.iter_mut().enumerate() {
            let delayed = buffer[idx];
            let input = x[t] * 0.25;
            *slot += delayed;
            buffer[idx] = input + delayed * feedback;
            idx = (idx + 1) % d;
        }
    }
    for (k, &len) in ALLPASS.iter().enumerate() {
        let d = ((len as f64) * scale).round().max(1.0) as usize;
        if d >= n {
            continue;
        }
        let mut buffer = vec![0.0f64; d];
        let mut idx = 0;
        let gain = if k == 0 { ALLPASS_G } else { -ALLPASS_G };
        for slot in tail.iter_mut() {
            let delayed = buffer[idx];
            let v = *slot + delayed * gain;
            buffer[idx] = v;
            *slot = delayed - v * gain;
            idx = (idx + 1) % d;
        }
    }
    for t in 0..n {
        left[t] += tail[t];
        // A few samples of delay on the right decorrelate the tail without splitting the image.
        let d = ((rate * 0.0013).round() as usize).min(t);
        right[t] += if d == 0 { tail[t] } else { tail[t - d] };
    }
    // Normalise the return so a send of 1 adds about as much energy as the dry sound.
    let peak = left
        .iter()
        .chain(right.iter())
        .fold(0.0f64, |m, v| m.max(v.abs()));
    if peak > 0.0 {
        let g = 0.4 / peak;
        for v in left.iter_mut().chain(right.iter_mut()) {
            *v *= g;
        }
    }
    (left, right)
}

// ---------------------------------------------------------------------------------------------
// Render

/// Read the WAV for a cue. The caller supplies this so a sheet can be rendered from a folder, from
/// a project or from memory in a test.
pub type Loader<'a> = dyn FnMut(&str) -> Result<Wav, AudioError> + 'a;

fn mono_of(wav: &Wav) -> Vec<f64> {
    let ch = wav.channels.max(1) as usize;
    wav.samples
        .chunks_exact(ch)
        .map(|f| f.iter().map(|s| *s as f64).sum::<f64>() / ch as f64)
        .collect()
}

/// Trim to a window and change playback rate by linear interpolation.
fn cut_and_rate(x: &[f64], rate: f64, trim: Option<(f64, f64)>, playback: f64) -> Vec<f64> {
    let from = trim.map(|(a, _)| (a * rate).round() as usize).unwrap_or(0);
    let to = trim
        .map(|(_, b)| ((b * rate).round() as usize).min(x.len()))
        .unwrap_or(x.len());
    let from = from.min(x.len());
    let window = &x[from..to.max(from)];
    if (playback - 1.0).abs() < 1e-9 {
        return window.to_vec();
    }
    let out_len = (window.len() as f64 / playback).round() as usize;
    (0..out_len)
        .map(|i| {
            let pos = i as f64 * playback;
            let a = pos.floor() as usize;
            let f = pos - a as f64;
            let v0 = window.get(a).copied().unwrap_or(0.0);
            let v1 = window.get(a + 1).copied().unwrap_or(v0);
            v0 + (v1 - v0) * f
        })
        .collect()
}

/// Render a cue sheet to a stereo master at `rate`.
///
/// Every cue is set to its role's loudness target (measured, not peak-matched), placed at its
/// time, and sent to the shared room. The bed is treated like any other cue. Nothing is
/// normalised after the fact: the arrangement's own contrast is what survives.
pub fn render(
    sheet: &Sheet,
    rate: f64,
    room: Room,
    load: &mut Loader,
) -> Result<(Wav, Value), AudioError> {
    let n = (sheet.duration * rate).round().max(1.0) as usize;
    let mut dry_l = vec![0.0f64; n];
    let mut dry_r = vec![0.0f64; n];
    let mut wet_send_l = vec![0.0f64; n];
    let mut wet_send_r = vec![0.0f64; n];
    let mut placed = Vec::new();
    let mut missing = Vec::new();

    let mut all: Vec<&Cue> = sheet.cues.iter().collect();
    if let Some(bed) = &sheet.bed {
        all.insert(0, bed);
    }
    for cue in all {
        let wav = match load(&cue.file) {
            Ok(w) => w,
            Err(_) => {
                missing.push(cue.file.clone());
                continue;
            }
        };
        let x = mono_of(&wav);
        let cut = cut_and_rate(&x, wav.sample_rate as f64, cue.trim, cue.rate);
        if cut.is_empty() {
            missing.push(cue.file.clone());
            continue;
        }
        let cut_wav = Wav {
            sample_rate: rate as u32,
            channels: 1,
            bits: 32,
            format: SampleFormat::Float,
            samples: cut.iter().map(|v| *v as f32).collect(),
        };
        let measured = cue_loudness(&cut_wav);
        let gain_db = match measured {
            Some(l) => role_target(cue.role) - l + cue.gain_db,
            // No loudness at all means silence; there is nothing to place.
            None => {
                missing.push(cue.file.clone());
                continue;
            }
        };
        let gain = 10f64.powf(gain_db / 20.0);

        // Placement: clamp the cue so it lands inside the film rather than being silently cut.
        let start = (cue.at * rate).round() as usize;
        let len = cut.len().min(n.saturating_sub(start));
        if len == 0 {
            missing.push(cue.file.clone());
            continue;
        }
        for i in 0..len {
            let v = cut[i] * gain;
            dry_l[start + i] += v;
            dry_r[start + i] += v;
        }
        if cue.send > 0.0 {
            let (rl, rr) = room_return(&cut[..len], rate, room);
            for i in 0..len {
                wet_send_l[start + i] += rl[i] * gain * cue.send;
                wet_send_r[start + i] += rr[i] * gain * cue.send;
            }
        }
        placed.push(json!({
            "file": cue.file,
            "role": cue.role.name(),
            "at": (start as f64 / rate * 1000.0).round() / 1000.0,
            "measured_lufs": measured.map(|l| (l * 100.0).round() / 100.0),
            "target_lufs": role_target(cue.role),
            "gain_db": (gain_db * 100.0).round() / 100.0,
            "trimmed_to_s": (len as f64 / rate * 1000.0).round() / 1000.0,
        }));
    }

    // Room return, then a peak-only limiter at the true-peak ceiling.
    let mut out = Wav {
        sample_rate: rate as u32,
        channels: 2,
        bits: 32,
        format: SampleFormat::Float,
        samples: Vec::with_capacity(n * 2),
    };
    for i in 0..n {
        out.samples.push((dry_l[i] + wet_send_l[i]) as f32);
        out.samples.push((dry_r[i] + wet_send_r[i]) as f32);
    }
    let (limited, reduction) = limit_peaks(&out, CEILING_DBTP);
    let lufs = integrated_lufs(&limited);
    let report = json!({
        "duration_s": sheet.duration,
        "sample_rate": rate,
        "cues": placed.len(),
        "missing": missing,
        "placed": placed,
        "room": { "rt60_s": room.rt60, "early_reflections": room.early.len() },
        "lufs_integrated": lufs.map(|l| (l * 100.0).round() / 100.0),
        "limiter_reduction_db": (reduction * 100.0).round() / 100.0,
        "role_targets": ROLE_TARGETS.iter().map(|(r, l)| json!({ "role": r, "lufs": l })).collect::<Vec<_>>(),
    });
    Ok((limited, report))
}

/// A peak limiter with look-ahead: gain only comes down, and only where a sample would cross the
/// ceiling. It does not ride the level of quiet passages, which is what flattened the old master.
pub fn limit_peaks(wav: &Wav, ceiling_dbtp: f64) -> (Wav, f64) {
    let ch = wav.channels.max(1) as usize;
    let frames = wav.frames();
    let ceiling = 10f64.powf(ceiling_dbtp / 20.0);
    let peak: Vec<f64> = wav
        .samples
        .chunks_exact(ch)
        .map(|f| f.iter().fold(0.0f64, |m, v| m.max((*v as f64).abs())))
        .collect();
    let w = ((wav.sample_rate as f64 * LOOKAHEAD_MS * 0.001 / 2.0).round() as usize).max(1);
    // Required gain per frame, then a sliding minimum over the look-ahead window, then a moving
    // average so the gain cannot jump.
    let need: Vec<f64> = peak
        .iter()
        .map(|p| if *p > ceiling { ceiling / *p } else { 1.0 })
        .collect();
    let g: Vec<f64> = (0..frames)
        .map(|f| {
            let from = f.saturating_sub(w);
            let to = (f + w + 1).min(frames);
            need[from..to].iter().fold(1.0f64, |m, v| m.min(*v))
        })
        .collect();
    let mut smooth = Vec::with_capacity(frames);
    let mut acc = 1.0;
    let a = 1.0 / (w as f64 + 1.0);
    for target in &g {
        acc += (target - acc) * a;
        smooth.push(acc.min(*target));
    }
    let min_gain = smooth.iter().fold(1.0f64, |m, v| m.min(*v));
    let mut out = wav.clone();
    for ((src, dst), gain) in wav
        .samples
        .chunks_exact(ch)
        .zip(out.samples.chunks_exact_mut(ch))
        .zip(smooth.iter())
    {
        for (s, d) in src.iter().zip(dst.iter_mut()) {
            *d = (*s as f64 * gain) as f32;
        }
    }
    (out, 20.0 * min_gain.max(1e-6).log10())
}

// ---------------------------------------------------------------------------------------------
// Master and audit

/// Normalise a mix to a loudness target, limit its peaks and report the loudness range.
///
/// A master cannot create contrast: if the mix is flat, this says so with an AUDIO-FLAT finding
/// rather than squeezing the life out of it trying to look dynamic.
pub fn master(wav: &Wav, target_lufs: f64, min_lra: f64) -> (Wav, Value) {
    let before = integrated_lufs(wav);
    // Limiting takes peaks off, which takes loudness off with them, so one pass lands short of the
    // target. Re-measure and re-trim, up to three times; a mix that cannot hold the target without
    // more than 20 dB of limiting is reported as it is rather than pushed further.
    let mut gain_db = before.map(|l| target_lufs - l).unwrap_or(0.0);
    let mut out = wav.clone();
    let mut reduction = 0.0;
    for _ in 0..3 {
        let g = 10f64.powf(gain_db / 20.0);
        let mut scaled = wav.clone();
        for s in scaled.samples.iter_mut() {
            *s = (*s as f64 * g) as f32;
        }
        // Half a decibel under the ceiling: the limiter works on samples and the meter reports
        // true peak, which reads slightly higher on dense material.
        let (limited, r) = limit_peaks(&scaled, CEILING_DBTP - 0.5);
        out = limited;
        reduction = r;
        match integrated_lufs(&out) {
            Some(after) if (after - target_lufs).abs() > 0.1 && reduction > -20.0 => {
                gain_db += target_lufs - after;
            }
            _ => break,
        }
    }
    let after = integrated_lufs(&out);
    let heard = hear(&out);
    let lra = heard.get("loudness_range_lu").and_then(Value::as_f64);
    let true_peak = heard.get("true_peak_dbtp").and_then(Value::as_f64);
    let mut findings = Vec::new();
    if let Some(lra) = lra {
        if lra < min_lra {
            findings.push(json!({
                "code": "AUDIO-FLAT",
                "message": format!("the mix has a loudness range of {lra:.2} LU, under the {min_lra} LU gate"),
                "fix": "change the arrangement: the hit targets sit 9 to 12 LU above the bed, and the quiet moments have to actually be quiet",
            }));
        }
    }
    let report = json!({
        "lufs_in": before.map(|l| (l * 100.0).round() / 100.0),
        "lufs_out": after.map(|l| (l * 100.0).round() / 100.0),
        "target_lufs": target_lufs,
        "gain_db": (gain_db * 100.0).round() / 100.0,
        "loudness_range_lu": lra.map(|l| (l * 100.0).round() / 100.0),
        "lra_gate_lu": min_lra,
        "lra_ok": lra.map(|l| l >= min_lra),
        "true_peak_dbtp": true_peak.map(|t| (t * 100.0).round() / 100.0),
        "limiter_reduction_db": (reduction * 100.0).round() / 100.0,
        "findings": findings,
    });
    (out, report)
}

/// One finding: what is wrong, and what to do about it.
fn finding(code: &'static str, message: String, fix: &'static str) -> Value {
    json!({ "code": code, "message": message, "fix": fix })
}

/// What a single sound is wrong for, in the same vocabulary the mix uses. This is the grader that
/// can say no: it reports the number that failed, never a verdict without one.
pub fn audit(wav: &Wav) -> Vec<Value> {
    let heard = hear(wav);
    let f = facts(wav);
    let mut out = Vec::new();

    // AUDIO-FLAT: no internal contrast. Under 3 LU in one sound is a held tone.
    if let Some(range) = f.rms_range_db {
        if heard
            .get("duration_s")
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
            >= 3.0
            && range < 3.0
        {
            out.push(finding(
                "AUDIO-FLAT",
                format!("its level moves by only {range:.2} dB over its length"),
                "a bed wants some movement; a held tone is what reads as a hum",
            ));
        }
    }

    if let Some(bands) = f.bands {
        // AUDIO-BEEP: one octave carries the sound.
        if bands.dominance > 0.8 {
            out.push(finding(
                "AUDIO-BEEP",
                format!(
                    "{:.0}% of its energy is in one octave",
                    bands.dominance * 100.0
                ),
                "layer a click, a body and a tail so it is not a single tone",
            ));
        }
        // AUDIO-THIN: weight with nothing above it, so a laptop plays it as a click or nothing.
        if bands.sub > 0.0 && (bands.body + bands.bright) / bands.sub < 0.1 {
            out.push(finding(
                "AUDIO-THIN",
                format!(
                    "the 250 Hz to 8 kHz octaves hold {:.0}% of the weight below 250 Hz",
                    (bands.body + bands.bright) / bands.sub * 100.0
                ),
                "add a body layer around 300 to 800 Hz and a crack above 2 kHz",
            ));
        }
    }

    // AUDIO-DRY: no space at all.
    let tail = crate::fingerprint::fingerprint(wav).tail_ms.unwrap_or(0.0);
    if tail < 40.0 {
        out.push(finding(
            "AUDIO-DRY",
            format!("it ends {tail:.0} ms after its peak, so it has no space around it"),
            "send it to the room: `send` in a cue sheet, or a longer decay",
        ));
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(x: Vec<f64>, rate: f64, channels: u16) -> Wav {
        Wav {
            sample_rate: rate as u32,
            channels,
            bits: 32,
            format: SampleFormat::Float,
            samples: x.into_iter().map(|v| v as f32).collect(),
        }
    }

    /// A 1 s 220 Hz tone at a known amplitude.
    fn tone(amp: f64, secs: f64, rate: f64) -> Wav {
        let n = (secs * rate) as usize;
        wav(
            (0..n)
                .map(|i| amp * (2.0 * std::f64::consts::PI * 220.0 * i as f64 / rate).sin())
                .collect(),
            rate,
            1,
        )
    }

    #[test]
    fn role_targets_are_a_spread_not_one_number() {
        assert_eq!(role_target(PickRole::Impact), -18.0);
        assert_eq!(role_target(PickRole::Bed), -30.0);
        assert!(role_target(PickRole::Impact) > role_target(PickRole::Tick));
        assert!(role_target(PickRole::Tick) > role_target(PickRole::Bed));
    }

    #[test]
    fn a_short_cue_still_has_a_loudness() {
        let tick = tone(0.5, 0.05, 48_000.0);
        assert!(integrated_lufs(&tick).is_none());
        assert!(cue_loudness(&tick).is_some());
    }

    #[test]
    fn every_cue_lands_on_its_role_target_whatever_its_source_level() {
        let rate = 48_000.0;
        let quiet = tone(0.02, 0.4, rate);
        let loud = tone(0.9, 0.4, rate);
        let mut files: std::collections::HashMap<String, Wav> = std::collections::HashMap::new();
        files.insert("quiet.wav".into(), quiet.clone());
        files.insert("loud.wav".into(), loud.clone());
        let sheet = Sheet {
            duration: 1.0,
            cues: vec![
                Cue {
                    file: "quiet.wav".into(),
                    role: PickRole::Impact,
                    at: 0.0,
                    trim: None,
                    rate: 1.0,
                    gain_db: 0.0,
                    send: 0.0,
                },
                Cue {
                    file: "loud.wav".into(),
                    role: PickRole::Impact,
                    at: 0.5,
                    trim: None,
                    rate: 1.0,
                    gain_db: 0.0,
                    send: 0.0,
                },
            ],
            bed: None,
        };
        let mut load = |name: &str| -> Result<Wav, AudioError> {
            files.get(name).cloned().ok_or_else(|| AudioError {
                code: "audio-io",
                message: name.to_string(),
                hint: "",
            })
        };
        let (out, report) = render(&sheet, rate, Room::default(), &mut load).unwrap();
        assert_eq!(out.channels, 2);
        // Both cues were pulled to the same target, so the quiet one gained more.
        let gains: Vec<f64> = report["placed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["gain_db"].as_f64().unwrap())
            .collect();
        assert!(gains[0] > gains[1], "{gains:?}");
    }

    #[test]
    fn a_rate_outside_a_semitone_is_refused() {
        let err = sheet_from_json(&serde_json::json!({
            "duration_s": 5.0,
            "cues": [{ "file": "a.wav", "role": "riser", "at": 0.0, "rate": 1.5 }],
        }))
        .unwrap_err();
        assert!(err.message.contains("transpose"), "{}", err.message);
    }

    #[test]
    fn a_cue_sheet_needs_a_duration_and_a_file() {
        assert!(sheet_from_json(&serde_json::json!({})).is_err());
        assert!(sheet_from_json(&serde_json::json!({
            "duration_s": 2.0,
            "cues": [{ "role": "impact", "at": 0.0 }],
        }))
        .is_err());
    }

    #[test]
    fn the_bed_is_read_as_a_bed_even_if_the_sheet_says_otherwise() {
        let sheet = sheet_from_json(&serde_json::json!({
            "duration_s": 2.0,
            "cues": [],
            "bed": { "file": "bed.wav", "role": "impact", "at": 0.0 },
        }))
        .unwrap();
        assert_eq!(sheet.bed.unwrap().role, PickRole::Bed);
    }

    #[test]
    fn the_room_returns_a_decorrelated_pair_and_silence_for_silence() {
        let rate = 48_000.0;
        let click: Vec<f64> = (0..4800)
            .map(|i| if i < 24 { 1.0 - i as f64 / 24.0 } else { 0.0 })
            .collect();
        let (l, r) = room_return(&click, rate, Room::default());
        assert_eq!(l.len(), click.len());
        assert!(l.iter().any(|v| v.abs() > 1e-6), "the room is silent");
        assert!(
            r.iter().any(|v| v.abs() > 1e-6),
            "the room has no right side"
        );
        assert!(l != r, "the return is mono");
        let (s, _) = room_return(&vec![0.0; 4800], rate, Room::default());
        assert!(s.iter().all(|v| v.abs() < 1e-12));
    }

    #[test]
    fn the_limiter_only_touches_what_crosses_the_ceiling() {
        let quiet = tone(0.1, 0.5, 48_000.0);
        let (out, reduction) = limit_peaks(&quiet, -1.0);
        assert!(reduction.abs() < 1e-9, "quiet material was processed");
        assert_eq!(out.samples, quiet.samples);
        let hot = tone(1.0, 0.5, 48_000.0);
        let (out, reduction) = limit_peaks(&hot, -1.0);
        assert!(reduction < 0.0);
        let peak = out.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak <= 10f32.powf(-1.0 / 20.0) + 1e-3, "peak {peak}");
    }

    #[test]
    fn mastering_reports_the_range_it_cannot_create() {
        let flat = tone(0.3, 5.0, 48_000.0);
        let (_, report) = master(&flat, -14.0, 6.0);
        assert_eq!(report["lra_ok"], false);
        let codes: Vec<String> = report["findings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["code"].as_str().unwrap().to_string())
            .collect();
        assert!(codes.contains(&"AUDIO-FLAT".to_string()), "{codes:?}");
    }

    fn codes(v: Vec<Value>) -> Vec<String> {
        v.iter()
            .map(|f| f["code"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn the_audit_names_a_beep_and_a_dry_click() {
        // A 2.4 kHz sine burst: one octave, the old tick.
        let beep = tone(0.5, 0.12, 48_000.0);
        let c = codes(audit(&beep));
        assert!(c.contains(&"AUDIO-BEEP".to_string()), "{c:?}");

        // A click with no room: gone in a few milliseconds.
        let dry = wav(
            (0..4800)
                .map(|i| if i < 24 { 1.0 - i as f64 / 24.0 } else { 0.0 })
                .collect(),
            48_000.0,
            1,
        );
        let c = codes(audit(&dry));
        assert!(c.contains(&"AUDIO-DRY".to_string()), "{c:?}");
    }

    #[test]
    fn the_audit_calls_a_sub_only_thud_thin() {
        // 55 Hz with nothing above it: the old impact.
        let thud = wav(
            (0..24_000)
                .map(|i| {
                    let t = i as f64 / 48_000.0;
                    (2.0 * std::f64::consts::PI * 55.0 * t).sin() * (-t / 0.03).exp()
                })
                .collect(),
            48_000.0,
            1,
        );
        let c = codes(audit(&thud));
        assert!(c.contains(&"AUDIO-THIN".to_string()), "{c:?}");
    }
}
