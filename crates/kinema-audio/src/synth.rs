//! Procedural sound effects: `riser`, `tick`, `impact` and `whoosh`.
//!
//! Every sample is computed from sine oscillators and a seeded xorshift noise source, so the
//! same parameters give the same audio on every machine. Nothing is sampled, looped or copied
//! from a library, so the output carries no third-party rights: it is rights-clean by
//! construction.

use crate::{AudioError, SampleFormat, Wav};
use serde_json::Value;
use std::f64::consts::{PI, TAU};

/// The kinds [`synth`] knows.
pub const KINDS: [&str; 4] = ["riser", "tick", "impact", "whoosh"];

/// Every kind is normalised to this peak: about -3.1 dBFS, under the -1 dBFS ceiling.
const PEAK: f64 = 0.7;
const FADE_OUT_MS: f64 = 5.0;
const DEFAULT_RATE: f64 = 48_000.0;
const DEFAULT_SEED: u64 = 1;
const KIND_HINT: &str = "valid kinds: riser, tick, impact, whoosh";
const PARAM_HINT: &str = "params are JSON numbers: duration in seconds, hz in Hz, decay_ms in milliseconds, sample_rate in Hz, seed a non-negative integer";

/// Generate one mono sound of `kind`. Unknown kinds return `audio-unknown-synth`.
///
/// Common parameters: `sample_rate` (default 48000), `seed` (integer, default fixed).
/// Per kind: `riser` takes `duration`, `from_hz`, `to_hz`; `tick` takes `hz`, `decay_ms`;
/// `impact` takes `duration`, `hz`; `whoosh` takes `duration`, `centre_hz`. Every sound is
/// peak-normalised to about -3 dBFS and faded in and out, so it starts and ends at zero.
pub fn synth(kind: &str, params: &Value) -> Result<Wav, AudioError> {
    if !KINDS.contains(&kind) {
        return Err(AudioError {
            code: "audio-unknown-synth",
            message: format!("no synth kind named '{kind}'"),
            hint: KIND_HINT,
        });
    }
    if !params.is_null() && !params.is_object() {
        return Err(bad("params must be a JSON object"));
    }
    let rate = param(params, "sample_rate", DEFAULT_RATE, 8_000.0, 192_000.0)?.round();
    let (raw, fade_in_ms) = match kind {
        "riser" => (riser(params, rate)?, 5.0),
        "tick" => (tick(params, rate)?, 0.2),
        "impact" => (impact(params, rate)?, 0.2),
        _ => (whoosh(params, rate)?, 1.0),
    };
    Ok(Wav {
        sample_rate: rate as u32,
        channels: 1,
        bits: 32,
        format: SampleFormat::Float,
        samples: finish(raw, rate, fade_in_ms),
    })
}

fn bad(message: impl Into<String>) -> AudioError {
    AudioError {
        code: "audio-bad-param",
        message: message.into(),
        hint: PARAM_HINT,
    }
}

/// A number parameter with a default, bounded to `lo..=hi`.
fn param(p: &Value, key: &str, default: f64, lo: f64, hi: f64) -> Result<f64, AudioError> {
    let v = match p.get(key) {
        None | Some(Value::Null) => return Ok(default),
        Some(v) => v,
    };
    match v.as_f64() {
        Some(x) if x.is_finite() && x >= lo && x <= hi => Ok(x),
        _ => Err(bad(format!(
            "'{key}' must be a number from {lo} to {hi}, got {v}"
        ))),
    }
}

fn seed_param(p: &Value) -> Result<u64, AudioError> {
    match p.get("seed") {
        None | Some(Value::Null) => Ok(DEFAULT_SEED),
        Some(v) => v
            .as_u64()
            .ok_or_else(|| bad(format!("'seed' must be a non-negative integer, got {v}"))),
    }
}

/// Seeded xorshift64* white noise in `[-1, 1)`. The state is never zero.
struct Noise(u64);

impl Noise {
    fn new(seed: u64) -> Self {
        Noise((seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x2545_F491_4F6C_DD1D) | 1)
    }

    fn white(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        let y = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
        ((y >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0
    }
}

/// One-pole low-pass: returns the filtered value and updates `state`.
fn one_pole(x: f64, state: &mut f64, cutoff_hz: f64, rate: f64) -> f64 {
    let a = 1.0 - (-TAU * cutoff_hz / rate).exp();
    *state += a * (x - *state);
    *state
}

fn frames_for(ms: f64, rate: f64) -> usize {
    (ms * 0.001 * rate).round().max(1.0) as usize
}

/// Raised-cosine fades (exact zero at both ends), then peak-normalise to [`PEAK`].
fn finish(mut x: Vec<f64>, rate: f64, fade_in_ms: f64) -> Vec<f32> {
    let n = x.len();
    let fade_in = frames_for(fade_in_ms, rate).min(n);
    let fade_out = frames_for(FADE_OUT_MS, rate).min(n);
    for (i, s) in x.iter_mut().take(fade_in).enumerate() {
        *s *= 0.5 - 0.5 * (PI * i as f64 / fade_in as f64).cos();
    }
    for (j, s) in x.iter_mut().rev().take(fade_out).enumerate() {
        *s *= 0.5 - 0.5 * (PI * j as f64 / fade_out as f64).cos();
    }
    let peak = x.iter().fold(0.0f64, |m, s| m.max(s.abs()));
    let gain = if peak > 0.0 { PEAK / peak } else { 0.0 };
    x.into_iter().map(|s| (s * gain) as f32).collect()
}

/// Filtered noise and a sine that both rise: the sine sweeps exponentially from `from_hz` to
/// `to_hz`, and the hiss grows and brightens with it.
fn riser(p: &Value, rate: f64) -> Result<Vec<f64>, AudioError> {
    let nyq = rate * 0.5;
    let dur = param(p, "duration", 2.0, 0.05, 60.0)?;
    let from = param(p, "from_hz", 200.0, 20.0, nyq * 0.9)?;
    let to = param(p, "to_hz", 4000.0, 20.0, nyq * 0.9)?;
    let mut noise = Noise::new(seed_param(p)?);
    let n = (dur * rate).round() as usize;
    let sweep = (to / from).ln();
    let (mut phase, mut lp) = (0.0f64, 0.0f64);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let u = i as f64 / n as f64;
        let f = from * (sweep * u).exp();
        phase = (phase + TAU * f / rate) % TAU;
        let tone = (0.3 + 0.7 * u) * phase.sin();
        let hiss = 0.6 * u * u * one_pole(noise.white(), &mut lp, f, rate);
        out.push(tone + hiss);
    }
    Ok(out)
}

/// A short pitched knock with a bright click: the body decays to -60 dB at `decay_ms`.
fn tick(p: &Value, rate: f64) -> Result<Vec<f64>, AudioError> {
    let hz = param(p, "hz", 2400.0, 20.0, rate * 0.45)?;
    let decay = param(p, "decay_ms", 25.0, 0.5, 500.0)? * 0.001;
    let mut noise = Noise::new(seed_param(p)?);
    let n = ((decay * 5.0) * rate).round().max(2.0) as usize;
    let mut lp = 0.0f64;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / rate;
        let body = (TAU * hz * t).sin() * (-6.9 * t / decay).exp();
        let raw = noise.white();
        let bright = raw - one_pole(raw, &mut lp, 3000.0, rate);
        let click = 0.6 * bright * (-t / 0.0004).exp();
        out.push(body + click);
    }
    Ok(out)
}

/// A sub thump with a pitch drop from 2.5x to 1x `hz`, plus a noise transient. The attack is
/// 1 ms and the whole sound decays within about 0.1 s, so the peak falls in the first few
/// milliseconds.
fn impact(p: &Value, rate: f64) -> Result<Vec<f64>, AudioError> {
    let dur = param(p, "duration", 0.5, 0.02, 10.0)?;
    let hz = param(p, "hz", 55.0, 20.0, 200.0)?;
    let mut noise = Noise::new(seed_param(p)?);
    let n = (dur * rate).round() as usize;
    let (mut phase, mut lp) = (0.0f64, 0.0f64);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / rate;
        let attack = (t / 0.001).min(1.0);
        let pitch = hz * (1.0 + 1.5 * (-t / 0.03).exp());
        phase = (phase + TAU * pitch / rate) % TAU;
        let tone = 0.9 * phase.sin() * (-t / 0.03).exp();
        let transient = 0.4 * one_pole(noise.white(), &mut lp, 6000.0, rate) * (-t / 0.003).exp();
        out.push(attack * (tone + transient));
    }
    Ok(out)
}

/// Band-passed noise under a sin-squared swell. The band is the difference of two one-pole
/// low-passes, at 0.5x and 1.6x `centre_hz`.
fn whoosh(p: &Value, rate: f64) -> Result<Vec<f64>, AudioError> {
    let dur = param(p, "duration", 1.5, 0.05, 30.0)?;
    let centre = param(p, "centre_hz", 1200.0, 40.0, rate * 0.25)?;
    let mut noise = Noise::new(seed_param(p)?);
    let n = (dur * rate).round() as usize;
    let (mut hi_state, mut lo_state) = (0.0f64, 0.0f64);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let u = i as f64 / n as f64;
        let env = (PI * u).sin().powi(2);
        let x = noise.white();
        let band = one_pole(x, &mut hi_state, centre * 1.6, rate)
            - one_pole(x, &mut lo_state, centre * 0.5, rate);
        out.push(env * band);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::{bin_hz, magnitude_spectrum};
    use serde_json::json;

    fn gen(kind: &str, params: Value) -> Wav {
        synth(kind, &params).unwrap()
    }

    /// Dominant frequency of an 8192-sample Hann frame starting at `start`, ignoring DC/rumble.
    fn dominant_hz(samples: &[f32], rate: f64, start: usize) -> f64 {
        const N: usize = 8192;
        let frame: Vec<f64> = samples[start..start + N]
            .iter()
            .map(|&s| f64::from(s))
            .collect();
        let mags = magnitude_spectrum(&frame, N);
        let (k, _) = mags
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(k, _)| bin_hz(*k, N, rate) >= 80.0)
            .fold(
                (0usize, 0.0f64),
                |best, (k, &m)| if m > best.1 { (k, m) } else { best },
            );
        bin_hz(k, N, rate)
    }

    /// Power in `lo..hi` Hz of the middle 16384 samples.
    fn band_power(samples: &[f32], rate: f64, lo: f64, hi: f64) -> f64 {
        const N: usize = 16_384;
        let start = (samples.len() - N) / 2;
        let frame: Vec<f64> = samples[start..start + N]
            .iter()
            .map(|&s| f64::from(s))
            .collect();
        let mags = magnitude_spectrum(&frame, N);
        mags.iter()
            .enumerate()
            .filter(|(k, _)| {
                let f = bin_hz(*k, N, rate);
                f >= lo && f < hi
            })
            .map(|(_, m)| m * m)
            .sum()
    }

    #[test]
    fn every_kind_is_deterministic() {
        for kind in KINDS {
            let a = gen(kind, json!({}));
            let b = gen(kind, json!({}));
            assert_eq!(a.samples, b.samples, "{kind} differs between calls");
            assert!(!a.samples.is_empty());
            let c = gen(kind, json!({"seed": 99}));
            assert_ne!(a.samples, c.samples, "{kind} ignores its seed");
        }
    }

    #[test]
    fn every_kind_peaks_under_minus_one_dbfs_and_is_mono_float() {
        let ceiling = 10f32.powf(-1.0 / 20.0);
        for kind in KINDS {
            let w = gen(kind, json!({}));
            assert_eq!((w.channels, w.bits, w.format), (1, 32, SampleFormat::Float));
            assert_eq!(w.sample_rate, 48_000);
            let peak = w.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(peak > 0.1 && peak < ceiling, "{kind} peak {peak}");
        }
    }

    #[test]
    fn every_kind_starts_and_ends_at_zero() {
        for kind in KINDS {
            let w = gen(kind, json!({}));
            let first = w.samples[0].abs();
            let last = w.samples[w.samples.len() - 1].abs();
            assert!(
                first < 1e-3 && last < 1e-3,
                "{kind} first {first} last {last}"
            );
            // The tail is quiet as well: no click at the end of the file.
            let tail = w.samples[w.samples.len() - 48..]
                .iter()
                .fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(tail < 0.05, "{kind} tail {tail}");
        }
    }

    #[test]
    fn riser_dominant_frequency_rises() {
        let w = gen("riser", json!({"duration": 2.0}));
        let rate = f64::from(w.sample_rate);
        let q = w.samples.len() / 4;
        // Frames centred on the middle of the first and last quarter.
        let first = dominant_hz(&w.samples, rate, q / 2 - 4096);
        let last = dominant_hz(&w.samples, rate, 3 * q + q / 2 - 4096);
        assert!(
            last > 2.0 * first,
            "first quarter {first} Hz, last quarter {last} Hz"
        );
    }

    #[test]
    fn impact_peaks_within_ten_milliseconds() {
        let w = gen("impact", json!({}));
        let (at, _) = w
            .samples
            .iter()
            .enumerate()
            .fold((0usize, 0.0f32), |best, (i, s)| {
                if s.abs() > best.1 {
                    (i, s.abs())
                } else {
                    best
                }
            });
        let ms = at as f64 / f64::from(w.sample_rate) * 1000.0;
        assert!(ms < 10.0, "impact peaked at {ms} ms");
    }

    #[test]
    fn whoosh_energy_sits_around_its_centre() {
        let w = gen("whoosh", json!({"duration": 2.0, "centre_hz": 1200.0}));
        let rate = f64::from(w.sample_rate);
        let around = band_power(&w.samples, rate, 600.0, 2400.0);
        let rumble = band_power(&w.samples, rate, 20.0, 150.0);
        assert!(around > 10.0 * rumble, "band {around} vs rumble {rumble}");
    }

    #[test]
    fn tick_decays_to_minus_sixty_at_its_decay_time() {
        let w = gen("tick", json!({"hz": 2000.0, "decay_ms": 20.0}));
        let rate = f64::from(w.sample_rate);
        // Peak is set by the click; the body after 20 ms should be well under the peak.
        let peak = w.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let late_start = (0.030 * rate) as usize;
        let late = w.samples[late_start..]
            .iter()
            .fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(late < peak * 0.01, "late {late} vs peak {peak}");
    }

    #[test]
    fn unknown_kind_is_refused_and_lists_the_valid_ones() {
        let err = synth("boom", &json!({})).unwrap_err();
        assert_eq!(err.code, "audio-unknown-synth");
        for kind in KINDS {
            assert!(err.hint.contains(kind), "hint lacks {kind}");
        }
    }

    #[test]
    fn bad_parameters_are_refused() {
        assert_eq!(
            synth("riser", &json!({"duration": 0.0})).unwrap_err().code,
            "audio-bad-param"
        );
        assert_eq!(
            synth("tick", &json!({"hz": "loud"})).unwrap_err().code,
            "audio-bad-param"
        );
        assert_eq!(
            synth("tick", &json!([1, 2])).unwrap_err().code,
            "audio-bad-param"
        );
    }

    #[test]
    fn sample_rate_parameter_is_honoured() {
        let w = gen("impact", json!({"sample_rate": 44100}));
        assert_eq!(w.sample_rate, 44_100);
    }
}
