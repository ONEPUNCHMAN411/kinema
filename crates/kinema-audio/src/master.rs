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
    /// Fades in seconds; None takes the role's default (see `role_fades`). 0 means none.
    pub fade_in: Option<f64>,
    pub fade_out: Option<f64>,
    /// Constant-power pan, -1 left .. 1 right; follow the object on screen.
    pub pan: f64,
    /// Shape the sound for the mix (de-harsh, transient softening). On by default for effects.
    pub shape: bool,
    /// This cue is the accent the others step back for. Off by default, so existing sheets sound
    /// exactly as they did.
    pub accent: bool,
}

/// Default fades per role, in seconds (in, out): every sound starts and ends without a click, and
/// a hit's tail is let down rather than cut. Music cues default to (0.5, 1.0).
pub fn role_fades(role: PickRole) -> (f64, f64) {
    match role.name() {
        "impact" => (0.002, 0.35),
        "whoosh" => (0.03, 0.15),
        "riser" => (0.2, 0.05),
        "tick" => (0.002, 0.03),
        _ => (1.0, 1.5),
    }
}

/// How far each role ducks the music and bed under it, in dB. A hit pushes the score down so it
/// reads without being louder; a riser does not (it builds with the music).
pub fn role_duck_db(role: PickRole) -> f64 {
    match role.name() {
        "impact" => 6.0,
        "whoosh" => 3.0,
        _ => 0.0,
    }
}

/// The gain curve that makes an accent read without raising it: the non-accent content dips by
/// `depth_db` over the `before_s` leading into each accent, then releases over `release_s`.
/// The ramp is linear in decibels; with no accents it is all ones. Accent cues themselves are not
/// passed through this curve.
pub fn accent_curve(
    n: usize,
    rate: f64,
    accents: &[f64],
    depth_db: f64,
    before_s: f64,
    release_s: f64,
) -> Vec<f64> {
    let mut gain = vec![1.0f64; n];
    if accents.is_empty() {
        return gain;
    }
    for (i, g) in gain.iter_mut().enumerate() {
        let t = i as f64 / rate;
        let mut dip = 0.0f64;
        for &a in accents {
            let d = if t < a - before_s {
                0.0
            } else if t < a {
                if before_s > 0.0 {
                    (t - (a - before_s)) / before_s
                } else {
                    1.0
                }
            } else if t < a + release_s {
                if release_s > 0.0 {
                    1.0 - (t - a) / release_s
                } else {
                    0.0
                }
            } else {
                0.0
            };
            dip = dip.max(d);
        }
        *g = 10f64.powf(-depth_db * dip / 20.0);
    }
    gain
}

/// The loudest `window_s` of a mono sound, momentary LUFS, in 100 ms steps (whole sound when it is
/// shorter than the window). None for silence.
pub fn loudest_window_lufs(x: &[f64], rate: f64, window_s: f64) -> Option<f64> {
    let w = ((window_s * rate) as usize).max(1);
    let hop = ((0.1 * rate) as usize).max(1);
    let as_wav = |s: &[f64]| Wav {
        sample_rate: rate as u32,
        channels: 1,
        bits: 32,
        format: SampleFormat::Float,
        samples: s.iter().map(|v| *v as f32).collect(),
    };
    if x.len() <= w {
        return momentary_lufs(&as_wav(x));
    }
    let mut best: Option<f64> = None;
    let mut i = 0;
    while i + w <= x.len() {
        if let Some(l) = momentary_lufs(&as_wav(&x[i..i + w])) {
            best = Some(best.map_or(l, |b: f64| b.max(l)));
        }
        i += hop;
    }
    best
}

/// How far above the score under it an effect is set (LU): trailer practice puts hits 3-6 dB over
/// the bed's peaks; a whoosh sits just over, a tick level with it. The role's own target still caps it.
pub fn role_over_music(role: PickRole) -> f64 {
    match role.name() {
        "impact" => 6.0,
        "whoosh" => 2.0,
        "riser" => 3.0,
        _ => 0.0,
    }
}

/// The most an effect may stand above the music under it (LU, momentary), before SFX-LOUD.
pub fn role_excess_cap(role: PickRole) -> f64 {
    match role.name() {
        "impact" => 10.0,
        "whoosh" => 6.0,
        "riser" => 6.0,
        _ => 4.0,
    }
}

/// Music loudness in a scored film mastered to -14 LUFS: the score carries the film, effects sit
/// on it. Override per sheet with `music_lufs`.
pub const MUSIC_LUFS: f64 = -20.0;
/// 2-5 kHz share above which an effect is cut (de_harsh) and, after shaping, flagged (SFX-HARSH).
pub const HARSH_SHARE: f64 = 0.35;
pub const HARSH_FLAG: f64 = 0.45;

/// A cue sheet: the film's duration, the placed cues, an optional bed, and the music cues (in
/// order; two that overlap crossfade with their own fades, equal-power).
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    pub duration: f64,
    pub cues: Vec<Cue>,
    pub bed: Option<Cue>,
    pub music: Vec<Cue>,
    pub music_lufs: f64,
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
        fade_in: num(v, "fade_in").map(|f| f.max(0.0)),
        fade_out: num(v, "fade_out").map(|f| f.max(0.0)),
        pan: num(v, "pan").unwrap_or(0.0).clamp(-1.0, 1.0),
        shape: v.get("shape").and_then(Value::as_bool).unwrap_or(true),
        accent: v.get("accent").and_then(Value::as_bool).unwrap_or(false),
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
    let mut music = Vec::new();
    for item in v.get("music").and_then(Value::as_array).cloned().unwrap_or_default() {
        let mut cue = cue_from_json(&item, 0.0)?;
        cue.role = PickRole::Bed;
        music.push(cue);
    }
    music.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));
    Ok(Sheet {
        duration,
        cues,
        bed,
        music,
        music_lufs: num(v, "music_lufs").unwrap_or(MUSIC_LUFS),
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
    let (wav, report, _, _) = render_buses(sheet, rate, room, load)?;
    Ok((wav, report))
}

/// The buses before the master limiter. The four stems are these buses: music, ambience, and the
/// effects bus (which contains both the dry effects and the room return). Dialogue has no cue
/// role in the sheet, so its stem is silence.
struct Buses {
    n: usize,
    music_l: Vec<f64>,
    music_r: Vec<f64>,
    ambience_l: Vec<f64>,
    ambience_r: Vec<f64>,
    effects_l: Vec<f64>,
    effects_r: Vec<f64>,
}

fn render_buses(
    sheet: &Sheet,
    rate: f64,
    room: Room,
    load: &mut Loader,
) -> Result<(Wav, Value, Buses, Vec<f64>), AudioError> {
    use crate::shape;
    let n = (sheet.duration * rate).round().max(1.0) as usize;
    let mut fx_l = vec![0.0f64; n];
    let mut fx_r = vec![0.0f64; n];
    let mut wet_send_l = vec![0.0f64; n];
    let mut wet_send_r = vec![0.0f64; n];
    // Music and the bed have their own buses: together they are the content that ducks under
    // hits, but the stems need them apart. Accents are a third effects path so the dip before an
    // accent never touches the accent itself.
    let mut music_l = vec![0.0f64; n];
    let mut music_r = vec![0.0f64; n];
    let mut amb_l = vec![0.0f64; n];
    let mut amb_r = vec![0.0f64; n];
    let mut accent_l = vec![0.0f64; n];
    let mut accent_r = vec![0.0f64; n];
    // Music plus bed, kept as the reference the effects are levelled against.
    let mut under_l = vec![0.0f64; n];
    let mut under_r = vec![0.0f64; n];
    let mut accent_times: Vec<f64> = Vec::new();
    let mut impact_levels: Vec<(f64, bool, String)> = Vec::new();
    let mut placed = Vec::new();
    let mut missing = Vec::new();
    let mut findings: Vec<Value> = Vec::new();
    // (start s, loud end s, role, file) of every effect, for ducking and the checks.
    let mut spans: Vec<(f64, f64, PickRole, String)> = Vec::new();
    let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
    let r2 = |v: f64| (v * 100.0).round() / 100.0;

    let slice_lufs = |l: &[f64], r: &[f64], a: f64, b: f64| -> Option<f64> {
        let (i0, i1) = (((a * rate) as usize).min(n), ((b * rate) as usize).min(n));
        if i1 <= i0 {
            return None;
        }
        momentary_lufs(&Wav {
            sample_rate: rate as u32,
            channels: 2,
            bits: 32,
            format: SampleFormat::Float,
            samples: (i0..i1).flat_map(|i| [l[i] as f32, r[i] as f32]).collect(),
        })
    };

    // ---- music: stereo, levelled to the sheet's music loudness, crossfading with its own fades
    let mut music_out = Vec::new();
    let mut music_spans: Vec<(f64, f64, String)> = Vec::new();
    for cue in &sheet.music {
        let wav = match load(&cue.file) {
            Ok(w) => w,
            Err(_) => {
                missing.push(cue.file.clone());
                continue;
            }
        };
        let ch = wav.channels.max(1) as usize;
        let chan = |c: usize| -> Vec<f64> {
            wav.samples.chunks_exact(ch).map(|f| f[c.min(ch - 1)] as f64).collect()
        };
        let mut l = cut_and_rate(&chan(0), wav.sample_rate as f64, cue.trim, cue.rate);
        let mut r = cut_and_rate(&chan(1), wav.sample_rate as f64, cue.trim, cue.rate);
        if l.is_empty() {
            missing.push(cue.file.clone());
            continue;
        }
        let (fi, fo) = (cue.fade_in.unwrap_or(0.5), cue.fade_out.unwrap_or(1.0));
        shape::fade(&mut l, rate, fi, fo);
        shape::fade(&mut r, rate, fi, fo);
        let st = Wav {
            sample_rate: rate as u32,
            channels: 2,
            bits: 32,
            format: SampleFormat::Float,
            samples: l.iter().zip(&r).flat_map(|(a, b)| [*a as f32, *b as f32]).collect(),
        };
        let Some(measured) = integrated_lufs(&st).or_else(|| momentary_lufs(&st)) else {
            missing.push(cue.file.clone());
            continue;
        };
        let gain_db = sheet.music_lufs - measured + cue.gain_db;
        let g = 10f64.powf(gain_db / 20.0);
        let start = (cue.at * rate).round() as usize;
        let len = l.len().min(n.saturating_sub(start));
        for i in 0..len {
            music_l[start + i] += l[i] * g;
            music_r[start + i] += r[i] * g;
            under_l[start + i] += l[i] * g;
            under_r[start + i] += r[i] * g;
        }
        let (a0, a1) = (start as f64 / rate, (start + len) as f64 / rate);
        music_spans.push((a0, a1, cue.file.clone()));
        music_out.push(json!({"file": cue.file, "at": r3(a0), "ends": r3(a1), "measured_lufs": r2(measured),
            "target_lufs": sheet.music_lufs, "gain_db": r2(gain_db), "fades_s": [fi, fo]}));
    }

    // ---- effects, and the bed (which goes to the ducked bus)
    let all: Vec<&Cue> = sheet.bed.iter().chain(sheet.cues.iter()).collect();
    for cue in all {
        let wav = match load(&cue.file) {
            Ok(w) => w,
            Err(_) => {
                missing.push(cue.file.clone());
                continue;
            }
        };
        let x = mono_of(&wav);
        let mut cut = cut_and_rate(&x, wav.sample_rate as f64, cue.trim, cue.rate);
        if cut.is_empty() {
            missing.push(cue.file.clone());
            continue;
        }
        let is_bed = cue.role == PickRole::Bed;
        // Shape before levelling, so the loudness target is met by the sound that is heard.
        let (mut harsh_cut, mut softened) = (0.0, 0.0);
        if cue.shape && !is_bed {
            harsh_cut = shape::de_harsh(&mut cut, rate, HARSH_SHARE);
            if cue.role.name() == "impact" {
                softened = shape::soften_transients(&mut cut, rate, 18.0);
            }
        }
        let (dfi, dfo) = role_fades(cue.role);
        let (fi, fo) = (cue.fade_in.unwrap_or(dfi), cue.fade_out.unwrap_or(dfo));
        let edge_in = cut.first().map_or(0.0, |v| v.abs());
        let edge_out = cut.last().map_or(0.0, |v| v.abs());
        shape::fade(&mut cut, rate, fi, fo);
        let cut_wav = Wav {
            sample_rate: rate as u32,
            channels: 1,
            bits: 32,
            format: SampleFormat::Float,
            samples: cut.iter().map(|v| *v as f32).collect(),
        };
        // Effects are levelled by their loudest 400 ms (what the ear takes as "how loud a hit is"),
        // not by an average that a long quiet tail drags down; the bed by its whole length.
        let measured = if is_bed { cue_loudness(&cut_wav) } else { loudest_window_lufs(&cut, rate, 0.4) };
        // An effect is levelled against the score under it (before ducking): never more than its
        // role's offset above the music there, and never above the role's own target.
        let music_here = if is_bed { None } else { slice_lufs(&under_l, &under_r, (cue.at - 0.2).max(0.0), cue.at + 0.6) };
        let target = match music_here {
            Some(m) => role_target(cue.role).min(m + role_over_music(cue.role)),
            None => role_target(cue.role),
        };
        let gain_db = match measured {
            Some(l) => target - l + cue.gain_db,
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
        let (pl, pr) = shape::pan_gains(cue.pan);
        {
            let (dl, dr) = if is_bed {
                (&mut amb_l, &mut amb_r)
            } else if cue.accent {
                (&mut accent_l, &mut accent_r)
            } else {
                (&mut fx_l, &mut fx_r)
            };
            for i in 0..len {
                let v = cut[i] * gain;
                dl[start + i] += v * pl;
                dr[start + i] += v * pr;
                if is_bed {
                    under_l[start + i] += v * pl;
                    under_r[start + i] += v * pr;
                }
            }
        }
        if cue.send > 0.0 {
            let (rl, rr) = room_return(&cut[..len], rate, room);
            for i in 0..len {
                wet_send_l[start + i] += rl[i] * gain * cue.send;
                wet_send_r[start + i] += rr[i] * gain * cue.send;
            }
        }
        let at = start as f64 / rate;
        if cue.accent {
            accent_times.push(at);
        }
        if cue.role.name() == "impact" {
            if let Some(l) = measured {
                impact_levels.push((l + gain_db, cue.accent, cue.file.clone()));
            }
        }
        let share = if is_bed { 0.0 } else { shape::band_share(&cut[..len], rate, 2000.0, 5000.0) };
        if !is_bed {
            // The loud part of an effect, for ducking: its first 1.2 s at most.
            let loud_end = at + (len as f64 / rate).min(1.2);
            spans.push((at, loud_end, cue.role, cue.file.clone()));
            // The effect's own loudest 400 ms against the score under it (not the effects bus, where
            // another sound's tail would be blamed on this one).
            if let (Some(m), Some(own)) = (music_here, measured.map(|l| l + gain_db)) {
                let excess = own - m;
                if excess > role_excess_cap(cue.role) {
                    findings.push(json!({"code": "SFX-LOUD", "severity": "warning", "at": r3(at), "file": cue.file,
                        "role": cue.role.name(), "excess_lu": r2(excess), "cap_lu": role_excess_cap(cue.role),
                        "hint": "it stands this far above the score under it: lower gain_db, or let the duck do the work"}));
                }
            }
            if share > HARSH_FLAG {
                findings.push(json!({"code": "SFX-HARSH", "severity": "warning", "at": r3(at), "file": cue.file,
                    "band_2_5k_share": r2(share), "limit": HARSH_FLAG,
                    "hint": "still bright after shaping: pick a darker take (kin audio pick) or lower it under the music"}));
            }
            let chop_in = fi == 0.0 && edge_in > 0.01;
            let chop_out = fo == 0.0 && edge_out > 0.01;
            if chop_in || chop_out {
                findings.push(json!({"code": "SFX-CHOP", "severity": "warning", "at": r3(at), "file": cue.file,
                    "edge": if chop_in { "start" } else { "end" },
                    "hint": "the sound starts or ends mid-wave with its fade set to 0: drop fade_in/fade_out to use the role default"}));
            }
        }
        placed.push(json!({
            "file": cue.file,
            "role": cue.role.name(),
            "at": r3(at),
            "measured_lufs": measured.map(r2),
            "target_lufs": r2(target),
            "music_under_lufs": music_here.map(r2),
            "gain_db": r2(gain_db),
            "trimmed_to_s": r3(len as f64 / rate),
            "fades_s": [fi, fo],
            "pan": cue.pan,
            "de_harsh_db": harsh_cut,
            "transients_db": r2(softened),
            "band_2_5k_share": r2(share),
        }));
    }

    // ---- checks, against the score before it ducks
    let mut edges: Vec<(f64, i32)> = spans.iter().flat_map(|s| [(s.0, 1), (s.1, -1)]).collect();
    edges.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal).then(x.1.cmp(&y.1)));
    let mut live = 0;
    let mut flagged_at = -10.0;
    for (t, d) in edges {
        live += d;
        if live > 3 && t - flagged_at > 1.0 {
            flagged_at = t;
            findings.push(json!({"code": "SFX-PILEUP", "severity": "warning", "at": r3(t), "overlapping": live,
                "hint": "more than three effects at full level at once: keep the one the picture motivates, thin or delay the rest"}));
        }
    }
    for w in music_spans.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        let join = b.0;
        let overlap = a.1 - b.0;
        let gap = b.0 - a.1;
        if gap < 0.25 && overlap < 0.5 {
            findings.push(json!({"code": "AUDIO-JOIN", "severity": "warning", "at": r3(join), "from": a.2, "to": b.2,
                "overlap_s": r2(overlap.max(0.0)),
                "hint": "the cues switch with under 0.5 s of crossfade: overlap them by at least a bar (2-4 s) with their fades, or let a riser or a reverb tail bridge into a hit"}));
        }
        let before = slice_lufs(&under_l, &under_r, (join - 1.0).max(0.0), join);
        let after = slice_lufs(&under_l, &under_r, join, join + 1.0);
        if let (Some(x), Some(y)) = (before, after) {
            if (y - x).abs() > 4.0 {
                findings.push(json!({"code": "AUDIO-JOIN", "severity": "warning", "at": r3(join), "from": a.2, "to": b.2,
                    "jump_lu": r2(y - x),
                    "hint": "the music's loudness jumps this much across the join: match the cues' levels (gain_db) or land the change on a hit"}));
            }
        }
    }

    // ---- duck the music and bed under hits (the deepest dip wins where they overlap)
    let mut duck = vec![1.0f64; n];
    for depth in [6.0f64, 3.0] {
        let these: Vec<(f64, f64)> = spans
            .iter()
            .filter(|s| (role_duck_db(s.2) - depth).abs() < 1e-9)
            .map(|s| (s.0, s.1))
            .collect();
        if these.is_empty() {
            continue;
        }
        let curve = shape::duck_curve(n, rate, &these, depth, 0.15, 0.3);
        for i in 0..n {
            duck[i] = duck[i].min(curve[i]);
        }
    }
    // The accent dip only touches the content the accent is meant to stand against. The accent
    // bus itself and the room return of the accent stay at level.
    let accent_gain = accent_curve(n, rate, &accent_times, 4.0, 0.6, 0.25);
    for i in 0..n {
        fx_l[i] *= accent_gain[i];
        fx_r[i] *= accent_gain[i];
        wet_send_l[i] *= accent_gain[i];
        wet_send_r[i] *= accent_gain[i];
        music_l[i] *= accent_gain[i] * duck[i];
        music_r[i] *= accent_gain[i] * duck[i];
        amb_l[i] *= accent_gain[i] * duck[i];
        amb_r[i] *= accent_gain[i] * duck[i];
    }

    // Contrast checks for accents: a dip into silence is not contrast, and the biggest impact
    // should be the one the sheet marks as the accent.
    for &t in &accent_times {
        let pre = slice_lufs(&under_l, &under_r, (t - 0.6).max(0.0), t);
        if pre.is_none_or(|l| l < -60.0) {
            findings.push(json!({"code": "SFX-NO-CONTRAST", "severity": "warning", "at": r3(t),
                "hint": "the 0.6 s before this accent is already silent, so dipping it buys no contrast: put the accent over music, a bed or other effects"}));
        }
    }
    if let Some((_, false, file)) = impact_levels
        .iter()
        .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
    {
        findings.push(json!({"code": "SFX-NO-CONTRAST", "severity": "warning", "at": 0.0, "file": file,
            "hint": "the loudest impact is not marked accent, so nothing steps back for it: add \"accent\": true to the hit that should land"}));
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
        out.samples.push((fx_l[i] + accent_l[i] + music_l[i] + amb_l[i] + wet_send_l[i]) as f32);
        out.samples.push((fx_r[i] + accent_r[i] + music_r[i] + amb_r[i] + wet_send_r[i]) as f32);
    }
    let (gain, reduction) = limiter_gain(&out, CEILING_DBTP);
    let limited = apply_gain(&out, &gain);
    let lufs = integrated_lufs(&limited);
    let report = json!({
        "duration_s": sheet.duration,
        "sample_rate": rate,
        "cues": placed.len(),
        "missing": missing,
        "placed": placed,
        "music": music_out,
        "findings": findings,
        "room": { "rt60_s": room.rt60, "early_reflections": room.early.len() },
        "lufs_integrated": lufs.map(r2),
        "limiter_reduction_db": r2(reduction),
        "role_targets": ROLE_TARGETS.iter().map(|(r, l)| json!({ "role": r, "lufs": l })).collect::<Vec<_>>(),
        "music_lufs": sheet.music_lufs,
        "ducking_db": { "impact": role_duck_db(PickRole::Impact), "whoosh": role_duck_db(PickRole::Whoosh) },
        "stems": ["dialogue", "music", "effects", "ambience"],
        "dialogue_note": "the cue sheet has no dialogue role; the dialogue stem is silence",
    });
    let buses = Buses {
        n,
        music_l: music_l.clone(),
        music_r: music_r.clone(),
        ambience_l: amb_l.clone(),
        ambience_r: amb_r.clone(),
        effects_l: (0..n).map(|i| fx_l[i] + accent_l[i] + wet_send_l[i]).collect(),
        effects_r: (0..n).map(|i| fx_r[i] + accent_r[i] + wet_send_r[i]).collect(),
    };
    Ok((limited, report, buses, gain))
}

/// Render the same arrangement as four stems at the master's limiter gain, so their sum is the
/// limited mix. Writes `stems/<role>.wav` (32-bit float) under `out_dir`. The dialogue stem is
/// silence because the cue sheet has no dialogue role; that is reported, not hidden.
pub fn render_stems(
    sheet: &Sheet,
    rate: f64,
    room: Room,
    load: &mut Loader,
    out_dir: &std::path::Path,
) -> Result<(Vec<(String, Wav)>, Value), AudioError> {
    let (_mix, report, buses, gain) = render_buses(sheet, rate, room, load)?;
    let n = buses.n;
    let mut roles: Vec<(&str, Vec<f64>, Vec<f64>)> = vec![
        ("dialogue", vec![0.0; n], vec![0.0; n]),
        ("music", buses.music_l, buses.music_r),
        ("effects", buses.effects_l, buses.effects_r),
        ("ambience", buses.ambience_l, buses.ambience_r),
    ];
    let dir = out_dir.join("stems");
    std::fs::create_dir_all(&dir).map_err(|e| AudioError {
        code: "audio-io",
        message: format!("cannot create {}: {e}", dir.display()),
        hint: "choose a writable output directory",
    })?;
    let mut stems = Vec::new();
    let mut written = Vec::new();
    for (role, l, r) in roles.drain(..) {
        let wav = Wav {
            sample_rate: rate as u32,
            channels: 2,
            bits: 32,
            format: SampleFormat::Float,
            samples: (0..n)
                .flat_map(|i| [(l[i] * gain[i]) as f32, (r[i] * gain[i]) as f32])
                .collect(),
        };
        let path = dir.join(format!("{role}.wav"));
        let bytes = crate::wavwrite::write_wav(&wav, 32)?;
        std::fs::write(&path, bytes).map_err(|e| AudioError {
            code: "audio-io",
            message: format!("cannot write {}: {e}", path.display()),
            hint: "choose a writable output directory",
        })?;
        written.push(json!({ "role": role, "path": path.display().to_string(), "bits": 32 }));
        stems.push((role.to_string(), wav));
    }
    let mut report = report;
    if let Some(obj) = report.as_object_mut() {
        obj.insert("stem_files".into(), json!(written));
    }
    Ok((stems, report))
}

/// A peak limiter with look-ahead: gain only comes down, and only where a sample would cross the
/// ceiling. It does not ride the level of quiet passages, which is what flattened the old master.
pub fn limit_peaks(wav: &Wav, ceiling_dbtp: f64) -> (Wav, f64) {
    let (gain, reduction) = limiter_gain(wav, ceiling_dbtp);
    (apply_gain(wav, &gain), reduction)
}

/// The limiter's per-frame gain and the deepest reduction in dB. Shared with the stems, which
/// must use the same gain so that they sum to the limited mix.
fn limiter_gain(wav: &Wav, ceiling_dbtp: f64) -> (Vec<f64>, f64) {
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
    (smooth, 20.0 * min_gain.max(1e-6).log10())
}

fn apply_gain(wav: &Wav, gain: &[f64]) -> Wav {
    let ch = wav.channels.max(1) as usize;
    let mut out = wav.clone();
    for ((src, dst), g) in wav
        .samples
        .chunks_exact(ch)
        .zip(out.samples.chunks_exact_mut(ch))
        .zip(gain.iter())
    {
        for (s, d) in src.iter().zip(dst.iter_mut()) {
            *d = (*s as f64 * g) as f32;
        }
    }
    out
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
                    fade_in: None,
                    fade_out: None,
                    pan: 0.0,
                    shape: true,
                    accent: false,
                },
                Cue {
                    file: "loud.wav".into(),
                    role: PickRole::Impact,
                    at: 0.5,
                    trim: None,
                    rate: 1.0,
                    gain_db: 0.0,
                    send: 0.0,
                    fade_in: None,
                    fade_out: None,
                    pan: 0.0,
                    shape: true,
                    accent: false,
                },
            ],
            bed: None,
            music: vec![],
            music_lufs: MUSIC_LUFS,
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

    /// A loader over in-memory files for the mix tests.
    fn loader(files: std::collections::HashMap<String, Wav>) -> impl FnMut(&str) -> Result<Wav, AudioError> {
        move |name: &str| {
            files.get(name).cloned().ok_or_else(|| AudioError { code: "audio-io", message: name.to_string(), hint: "" })
        }
    }

    fn music_bed(secs: f64, amp: f32, rate: f64) -> Wav {
        // A steady two-tone pad, stereo.
        let n = (secs * rate) as usize;
        let mut samples = Vec::with_capacity(n * 2);
        for i in 0..n {
            let t = i as f64 / rate;
            let v = amp * ((2.0 * std::f64::consts::PI * 220.0 * t).sin() * 0.6 + (2.0 * std::f64::consts::PI * 330.0 * t).sin() * 0.4) as f32;
            samples.push(v);
            samples.push(v);
        }
        Wav { sample_rate: rate as u32, channels: 2, bits: 32, format: SampleFormat::Float, samples }
    }

    #[test]
    fn music_ducks_under_a_hit_and_a_hard_switch_between_cues_is_flagged() {
        let rate = 48_000.0;
        let mut files = std::collections::HashMap::new();
        files.insert("a.wav".to_string(), music_bed(4.0, 0.3, rate));
        files.insert("b.wav".to_string(), music_bed(4.0, 0.3, rate));
        files.insert("hit.wav".to_string(), tone(0.9, 0.4, rate));
        let sheet = sheet_from_json(&serde_json::json!({
            "duration_s": 8.0,
            "cues": [{ "file": "hit.wav", "role": "impact", "at": 2.0, "send": 0.0 }],
            // b starts exactly where a ends, with no fades: a hard switch.
            "music": [
                { "file": "a.wav", "at": 0.0, "fade_in": 0.0, "fade_out": 0.0 },
                { "file": "b.wav", "at": 4.0, "fade_in": 0.0, "fade_out": 0.0 }
            ]
        }))
        .unwrap();
        let mut load = loader(files);
        let (out, report) = render(&sheet, rate, Room::default(), &mut load).unwrap();
        let codes: Vec<&str> = report["findings"].as_array().unwrap().iter().map(|f| f["code"].as_str().unwrap()).collect();
        assert!(codes.contains(&"AUDIO-JOIN"), "{codes:?}");
        // The music under the hit is lower than the music a second earlier: the duck worked.
        let lvl = |a: f64, b: f64| {
            let (i0, i1) = ((a * rate) as usize, (b * rate) as usize);
            let s: f64 = (i0..i1).map(|i| (out.samples[2 * i] as f64).powi(2)).sum();
            (s / (i1 - i0) as f64).sqrt()
        };
        // Just after the 0.4 s hit has ended, the duck (0.3 s release) still holds the music down.
        assert!(lvl(2.41, 2.45) < 0.75 * lvl(0.8, 1.0), "{} vs {}", lvl(2.41, 2.45), lvl(0.8, 1.0));
        assert_eq!(report["music"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn effects_follow_the_score_and_a_forced_hit_is_flagged() {
        let rate = 48_000.0;
        let mut files = std::collections::HashMap::new();
        files.insert("quiet.wav".to_string(), music_bed(6.0, 0.02, rate));
        files.insert("hit.wav".to_string(), tone(0.9, 0.4, rate));
        let sheet = sheet_from_json(&serde_json::json!({
            "duration_s": 6.0,
            "music": [{ "file": "quiet.wav", "at": 0.0, "fade_in": 0.0 }],
            "music_lufs": -36.0,
            "cues": [
                { "file": "hit.wav", "role": "impact", "at": 1.0, "send": 0.0 },
                { "file": "hit.wav", "role": "impact", "at": 3.0, "send": 0.0, "gain_db": 12.0 }
            ]
        }))
        .unwrap();
        let mut load = loader(files);
        let (_, report) = render(&sheet, rate, Room::default(), &mut load).unwrap();
        let placed = report["placed"].as_array().unwrap();
        // Over quiet music the hit is set 6 LU above it, far under the -18 LUFS role target.
        assert!(placed[0]["target_lufs"].as_f64().unwrap() < -25.0, "{}", placed[0]);
        let loud: Vec<&Value> = report["findings"].as_array().unwrap().iter().filter(|f| f["code"] == "SFX-LOUD").collect();
        assert_eq!(loud.len(), 1, "{}", report["findings"]);
        assert_eq!(loud[0]["at"].as_f64().unwrap(), 3.0);
    }

    #[test]
    fn overlapping_music_with_fades_is_a_crossfade_not_a_finding() {
        let rate = 48_000.0;
        let mut files = std::collections::HashMap::new();
        files.insert("a.wav".to_string(), music_bed(6.0, 0.3, rate));
        files.insert("b.wav".to_string(), music_bed(6.0, 0.3, rate));
        let sheet = sheet_from_json(&serde_json::json!({
            "duration_s": 10.0,
            "music": [
                { "file": "a.wav", "at": 0.0, "fade_out": 3.0 },
                { "file": "b.wav", "at": 3.0, "fade_in": 3.0 }
            ]
        }))
        .unwrap();
        let mut load = loader(files);
        let (_, report) = render(&sheet, rate, Room::default(), &mut load).unwrap();
        assert!(report["findings"].as_array().unwrap().is_empty(), "{}", report["findings"]);
    }

    #[test]
    fn effects_get_role_fades_and_a_zero_fade_on_a_cut_wave_is_flagged() {
        let rate = 48_000.0;
        let mut files = std::collections::HashMap::new();
        files.insert("t.wav".to_string(), tone(0.5, 0.3, rate));
        let sheet = sheet_from_json(&serde_json::json!({
            "duration_s": 2.0,
            "cues": [
                { "file": "t.wav", "role": "whoosh", "at": 0.2 },
                { "file": "t.wav", "role": "whoosh", "at": 1.0, "fade_in": 0.0, "fade_out": 0.0, "pan": -0.8 }
            ]
        }))
        .unwrap();
        let mut load = loader(files);
        let (_, report) = render(&sheet, rate, Room::default(), &mut load).unwrap();
        let placed = report["placed"].as_array().unwrap();
        assert_eq!(placed[0]["fades_s"][0].as_f64().unwrap(), 0.03);
        assert_eq!(placed[1]["pan"].as_f64().unwrap(), -0.8);
        let codes: Vec<&str> = report["findings"].as_array().unwrap().iter().map(|f| f["code"].as_str().unwrap()).collect();
        assert!(codes.contains(&"SFX-CHOP"), "{codes:?}");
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

    #[test]
    fn the_accent_curve_dips_before_and_releases_after() {
        let rate = 48_000.0;
        let n = (rate * 2.0) as usize;
        let g = accent_curve(n, rate, &[1.0], 4.0, 0.6, 0.25);
        let db = |t: f64| 20.0 * g[(t * rate) as usize].log10();
        assert!(db(0.4).abs() < 1e-6, "{}", db(0.4));
        assert!((db(0.7) + 2.0).abs() < 0.05, "{}", db(0.7));
        assert!((db(1.0) + 4.0).abs() < 0.05, "{}", db(1.0));
        assert!((db(1.125) + 2.0).abs() < 0.05, "{}", db(1.125));
        assert!(db(1.25).abs() < 1e-6, "{}", db(1.25));
        assert!(accent_curve(n, rate, &[], 4.0, 0.6, 0.25).iter().all(|v| *v == 1.0));
    }

    #[test]
    fn stems_sum_to_the_limited_mix_and_dialogue_is_silence() {
        let rate = 48_000.0;
        let n = (rate * 2.0) as usize;
        let mono_tone = |amp: f64| {
            wav(
                (0..n)
                    .map(|i| amp * (2.0 * std::f64::consts::PI * 220.0 * i as f64 / rate).sin())
                    .collect(),
                rate,
                1,
            )
        };
        let stereo_tone = |amp: f64| {
            wav(
                (0..n)
                    .flat_map(|i| {
                        let v = amp * (2.0 * std::f64::consts::PI * 220.0 * i as f64 / rate).sin();
                        [v, v]
                    })
                    .collect(),
                rate,
                2,
            )
        };
        let mut files = std::collections::HashMap::new();
        files.insert("bed.wav".to_string(), mono_tone(0.05));
        files.insert("music.wav".to_string(), stereo_tone(0.08));
        files.insert("hit.wav".to_string(), mono_tone(0.4));
        let cue = |file: &str, role, at: f64, accent: bool| Cue {
            file: file.to_string(),
            role,
            at,
            trim: None,
            rate: 1.0,
            gain_db: 0.0,
            send: 0.0,
            fade_in: None,
            fade_out: None,
            pan: 0.0,
            shape: false,
            accent,
        };
        let sheet = Sheet {
            duration: 2.0,
            cues: vec![cue("hit.wav", PickRole::Impact, 1.0, true)],
            bed: Some(cue("bed.wav", PickRole::Bed, 0.0, false)),
            music: vec![cue("music.wav", PickRole::Bed, 0.0, false)],
            music_lufs: MUSIC_LUFS,
        };
        let dir = std::env::temp_dir().join(format!("kin-stems-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (stems, report) = render_stems(&sheet, rate, Room::default(), &mut loader(files), &dir).unwrap();
        assert_eq!(stems.len(), 4);
        assert_eq!(report["stem_files"].as_array().unwrap().len(), 4);
        let (reference, _) = render(&sheet, rate, Room::default(), &mut loader({
            let mut m = std::collections::HashMap::new();
            m.insert("bed.wav".to_string(), mono_tone(0.05));
            m.insert("music.wav".to_string(), stereo_tone(0.08));
            m.insert("hit.wav".to_string(), mono_tone(0.4));
            m
        }))
        .unwrap();
        let mut worst = 0.0f64;
        for i in 0..reference.samples.len() {
            let sum: f64 = stems.iter().map(|(_, w)| w.samples[i] as f64).sum();
            worst = worst.max((sum - reference.samples[i] as f64).abs());
        }
        assert!(worst < 1e-6, "stems differ from the mix by {worst}");
        assert!(stems[0].1.samples.iter().all(|v| *v == 0.0), "dialogue is not silence");
        for (role, _) in &stems {
            assert!(dir.join("stems").join(format!("{role}.wav")).exists(), "{role} was not written");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
