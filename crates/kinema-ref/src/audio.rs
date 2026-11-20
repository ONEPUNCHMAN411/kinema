//! Audio measurements for a reference: integrated loudness and onsets.
//!
//! An onset here is a measurement: a point where the short-term energy rises sharply.
//! It says nothing about what made the sound.

use kinema_audio::Wav;
use serde_json::{json, Value};

/// Envelope hop, seconds.
pub const HOP_S: f64 = 0.01;
/// Two onsets closer than this are one event.
const REFRACTORY_S: f64 = 0.08;
/// Onset times kept in the document, so a long file stays readable.
const MAX_ONSETS: usize = 500;

/// Loudness and onsets of the first `limit_s` seconds (all of it when `None`).
pub fn measure(wav: &Wav, limit_s: Option<f64>) -> Value {
    let ch = (wav.channels as usize).max(1);
    let rate = wav.sample_rate as f64;
    let mut frames = wav.frames();
    if let Some(s) = limit_s {
        frames = frames.min((s * rate).floor() as usize);
    }
    let mut clipped = wav.clone();
    clipped.samples.truncate(frames * ch);

    let hop = ((rate * HOP_S).round() as usize).max(1);
    let mut env = Vec::new();
    let mut i = 0;
    while i < frames {
        let end = (i + hop).min(frames);
        let mut acc = 0.0f64;
        for f in i..end {
            for c in 0..ch {
                let s = clipped.samples[f * ch + c] as f64;
                acc += s * s;
            }
        }
        env.push((acc / ((end - i) * ch) as f64).sqrt());
        i = end;
    }

    let flux: Vec<f64> = env.windows(2).map(|w| (w[1] - w[0]).max(0.0)).collect();
    let (median, mad) = median_and_mad(&flux);
    let threshold = (median + 4.0 * 1.4826 * mad).max(1e-4);
    let refractory = (REFRACTORY_S / HOP_S).round() as usize;
    let mut onsets: Vec<f64> = Vec::new();
    let mut last: Option<usize> = None;
    for k in 0..flux.len() {
        let v = flux[k];
        let peak = v > threshold
            && (k == 0 || v >= flux[k - 1])
            && (k + 1 == flux.len() || v > flux[k + 1]);
        if peak && last.is_none_or(|l| k - l >= refractory) {
            onsets.push((k + 1) as f64 * HOP_S);
            last = Some(k);
        }
    }

    json!({
        "lufs": kinema_audio::integrated_lufs(&clipped).map(|v| (v * 100.0).round() / 100.0),
        "onset_count": onsets.len(),
        "onsets_s": onsets
            .iter()
            .take(MAX_ONSETS)
            .map(|t| (t * 1000.0).round() / 1000.0)
            .collect::<Vec<_>>(),
        "hop_s": HOP_S,
        "method": "rise of the 10 ms RMS envelope; peaks above median + 4 robust sigmas, 80 ms apart",
    })
}

fn median_and_mad(xs: &[f64]) -> (f64, f64) {
    fn median(mut v: Vec<f64>) -> f64 {
        if v.is_empty() {
            return 0.0;
        }
        v.sort_by(f64::total_cmp);
        let m = v.len() / 2;
        if v.len() % 2 == 1 {
            v[m]
        } else {
            (v[m - 1] + v[m]) / 2.0
        }
    }
    if xs.is_empty() {
        return (0.0, 0.0);
    }
    let med = median(xs.to_vec());
    let mad = median(xs.iter().map(|x| (x - med).abs()).collect());
    (med, mad)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinema_audio::SampleFormat;

    fn clicks(rate: u32, seconds: f64, every: f64) -> Wav {
        let n = (rate as f64 * seconds) as usize;
        let mut samples = vec![0.0f32; n];
        let mut t = 0.5;
        while t < seconds - 0.1 {
            let start = (t * rate as f64) as usize;
            for s in samples
                .iter_mut()
                .skip(start)
                .take((rate as f64 * 0.005) as usize)
            {
                *s = 0.8;
            }
            t += every;
        }
        Wav {
            sample_rate: rate,
            channels: 1,
            bits: 32,
            format: SampleFormat::Float,
            samples,
        }
    }

    #[test]
    fn a_click_train_gives_one_onset_per_click() {
        // Clicks every 0.5 s from 0.5 s to 4.5 s: nine of them.
        let v = measure(&clicks(8000, 5.0, 0.5), None);
        assert_eq!(v["onset_count"], 9, "{v}");
    }

    #[test]
    fn a_limit_cuts_the_measurement_short() {
        let v = measure(&clicks(8000, 5.0, 0.5), Some(1.2));
        // Clicks at 0.5 s and 1.0 s fall inside the window; the one at 1.5 s does not.
        assert_eq!(v["onset_count"], 2, "{v}");
    }

    #[test]
    fn silence_has_no_onsets_and_no_loudness() {
        let wav = Wav {
            sample_rate: 8000,
            channels: 1,
            bits: 32,
            format: SampleFormat::Float,
            samples: vec![0.0; 8000],
        };
        let v = measure(&wav, None);
        assert_eq!(v["onset_count"], 0);
        assert!(v["lufs"].is_null());
    }
}
