//! Spectral masking, dynamic unmasking, hit layering, match EQ and tonal pitch (Step 10: I3, I6, I10, I12, I14).
//!
//! - **I3 Masking analyser + dynamic unmask:** compares SFX and music across 24 log-spaced bands
//!   (50 Hz..16 kHz) and cuts only the clashing bands in the music via overlap-add STFT, avoiding
//!   full-band ducking pumps. Flags `SFX-MASKED` when music overwhelms an active SFX band.
//! - **I6 Attack / body / tail layering + I12 sub layer:** combines transient, body, tail and
//!   low-passed (<100 Hz) sub impact layers with aligned onset envelopes.
//! - **I10 Match EQ:** computes smoothed spectral ratio between source and reference and applies
//!   a bounded EQ curve via overlap-add FFT so disparate library recordings share one tonal balance.
//! - **I14 Key-aware tonal shift:** resamples a tonal effect by `2^(semitones/12)` to sit in key.

use crate::dsp::{fft, hann};
use std::f64::consts::TAU;

pub const BANDS: usize = 24;

/// 24 logarithmically spaced band edges from 50 Hz to 16 kHz.
pub fn band_edges() -> [f64; BANDS + 1] {
    let f_min = 50.0f64;
    let f_max = 16_000.0f64;
    let mut edges = [0.0f64; BANDS + 1];
    for (i, e) in edges.iter_mut().enumerate() {
        *e = f_min * (f_max / f_min).powf(i as f64 / BANDS as f64);
    }
    edges
}

/// Finding emitted when music masks an active SFX band (I3: `SFX-MASKED`).
#[derive(Debug, Clone, PartialEq)]
pub struct MaskingClash {
    pub band: usize,
    pub center_hz: f64,
    pub music_db: f64,
    pub sfx_db: f64,
    /// Positive when music exceeds SFX in this band.
    pub clash_db: f64,
}

/// Measure 24-band average spectral power (dB) of a mono signal.
pub fn band_profile_db(samples: &[f64], rate: f64) -> [f64; BANDS] {
    let n = 1024usize;
    let hop = 512usize;
    let win = hann(n);
    let edges = band_edges();
    let mut energy = [0.0f64; BANDS];
    let mut frames = 0usize;
    let mut pos = 0usize;
    while pos + n <= samples.len() {
        let mut re = vec![0.0; n];
        let mut im = vec![0.0; n];
        for i in 0..n {
            re[i] = samples[pos + i] * win[i];
        }
        fft(&mut re, &mut im);
        for k in 1..(n / 2) {
            let f = k as f64 * rate / n as f64;
            if f < edges[0] || f >= edges[BANDS] {
                continue;
            }
            let mag2 = (re[k] * re[k] + im[k] * im[k]) / (n as f64 * n as f64);
            let b = ((f / edges[0]).ln() / (edges[BANDS] / edges[0]).ln() * BANDS as f64)
                .floor()
                .clamp(0.0, (BANDS - 1) as f64) as usize;
            energy[b] += mag2;
        }
        frames += 1;
        pos += hop;
    }
    let mut db = [-120.0f64; BANDS];
    if frames == 0 {
        return db;
    }
    for b in 0..BANDS {
        let avg = energy[b] / frames as f64;
        db[b] = if avg > 1e-12 { 10.0 * avg.log10() } else { -120.0 };
    }
    db
}

/// Detect bands where music masks an active SFX (`sfx_db > -65 dB` and `music_db > sfx_db + margin_db`).
pub fn analyze_masking(music: &[f64], sfx: &[f64], rate: f64, margin_db: f64) -> Vec<MaskingClash> {
    let m_db = band_profile_db(music, rate);
    let s_db = band_profile_db(sfx, rate);
    let edges = band_edges();
    let mut clashes = Vec::new();
    for b in 0..BANDS {
        if s_db[b] > -65.0 && m_db[b] > s_db[b] + margin_db {
            clashes.push(MaskingClash {
                band: b,
                center_hz: (edges[b] * edges[b + 1]).sqrt(),
                music_db: m_db[b],
                sfx_db: s_db[b],
                clash_db: m_db[b] - s_db[b],
            });
        }
    }
    clashes
}

/// Inverse radix-2 FFT via conjugate trick.
fn ifft(re: &mut [f64], im: &mut [f64]) {
    for v in im.iter_mut() {
        *v = -*v;
    }
    fft(re, im);
    let inv = 1.0 / re.len() as f64;
    for i in 0..re.len() {
        re[i] *= inv;
        im[i] = -im[i] * inv;
    }
}

/// Dynamic spectral unmasking (I3): attenuates ONLY the frequency bands of `music` where `sfx` is
/// active, smoothed frame-to-frame with attack/release so the music stays full outside clashing bands.
pub fn dynamic_unmask(
    music: &[f64],
    sfx: &[f64],
    rate: f64,
    max_cut_db: f64,
    attack_s: f64,
    release_s: f64,
) -> Vec<f64> {
    let len = music.len();
    if len == 0 || rate <= 0.0 {
        return Vec::new();
    }
    let n = 1024usize;
    let hop = 256usize;
    let win = hann(n);
    let edges = band_edges();
    let hop_s = hop as f64 / rate;
    let atk = 1.0 - (-hop_s / attack_s.max(0.002)).exp();
    let rel = 1.0 - (-hop_s / release_s.max(0.01)).exp();
    let min_gain = 10.0f64.powf(-max_cut_db.abs() / 20.0);

    let mut out = vec![0.0f64; len + n];
    let mut norm = vec![0.0f64; len + n];
    let mut band_gain = [1.0f64; BANDS];

    let mut pos = 0usize;
    while pos < len {
        let mut mre = vec![0.0; n];
        let mut mim = vec![0.0; n];
        let mut sre = vec![0.0; n];
        let mut sim = vec![0.0; n];
        for i in 0..n {
            let idx = pos + i;
            let w = win[i];
            if idx < len {
                mre[i] = music[idx] * w;
            }
            if idx < sfx.len() {
                sre[i] = sfx[idx] * w;
            }
        }
        fft(&mut mre, &mut mim);
        fft(&mut sre, &mut sim);

        let mut m_e = [0.0f64; BANDS];
        let mut s_e = [0.0f64; BANDS];
        for k in 1..(n / 2) {
            let f = k as f64 * rate / n as f64;
            if f < edges[0] || f >= edges[BANDS] {
                continue;
            }
            let b = ((f / edges[0]).ln() / (edges[BANDS] / edges[0]).ln() * BANDS as f64)
                .floor()
                .clamp(0.0, (BANDS - 1) as f64) as usize;
            m_e[b] += mre[k] * mre[k] + mim[k] * mim[k];
            s_e[b] += sre[k] * sre[k] + sim[k] * sim[k];
        }

        for b in 0..BANDS {
            let s_avg = s_e[b] / (n as f64 * n as f64);
            let s_db = if s_avg > 1e-12 { 10.0 * s_avg.log10() } else { -120.0 };
            let target = if s_db > -55.0 && m_e[b] > 1e-10 {
                // Cut scales with SFX presence so music yields even when louder than SFX.
                let activity = ((s_db + 55.0) / 25.0).clamp(0.0, 1.0);
                1.0 - (1.0 - min_gain) * activity
            } else {
                1.0
            };
            let coeff = if target < band_gain[b] { atk } else { rel };
            band_gain[b] += coeff * (target - band_gain[b]);
        }

        for k in 1..(n / 2) {
            let f = k as f64 * rate / n as f64;
            if f >= edges[0] && f < edges[BANDS] {
                let b = ((f / edges[0]).ln() / (edges[BANDS] / edges[0]).ln() * BANDS as f64)
                    .floor()
                    .clamp(0.0, (BANDS - 1) as f64) as usize;
                let g = band_gain[b];
                mre[k] *= g;
                mim[k] *= g;
                mre[n - k] *= g;
                mim[n - k] *= g;
            }
        }

        ifft(&mut mre, &mut mim);
        for i in 0..n {
            let w = win[i];
            out[pos + i] += mre[i] * w;
            norm[pos + i] += w * w;
        }
        pos += hop;
    }

    (0..len)
        .map(|i| if norm[i] > 1e-8 { out[i] / norm[i] } else { music[i] })
        .collect()
}

/// Match EQ (I10): shapes `source` so its 24-band spectral balance moves toward `reference`,
/// clamped to `+/- max_boost_db` so noise floors are never blown up.
pub fn match_eq(source: &[f64], reference: &[f64], rate: f64, max_boost_db: f64) -> Vec<f64> {
    let len = source.len();
    if len == 0 || reference.is_empty() || rate <= 0.0 {
        return source.to_vec();
    }
    let src_db = band_profile_db(source, rate);
    let ref_db = band_profile_db(reference, rate);
    let cap = max_boost_db.abs();
    let mut gain = [1.0f64; BANDS];
    for b in 0..BANDS {
        let diff = if src_db[b] > -95.0 && ref_db[b] > -95.0 {
            (ref_db[b] - src_db[b]).clamp(-cap, cap)
        } else {
            0.0
        };
        gain[b] = 10.0f64.powf(diff / 20.0);
    }

    let n = 1024usize;
    let hop = 256usize;
    let win = hann(n);
    let edges = band_edges();
    let mut out = vec![0.0f64; len + n];
    let mut norm = vec![0.0f64; len + n];
    let mut pos = 0usize;
    while pos < len {
        let mut re = vec![0.0; n];
        let mut im = vec![0.0; n];
        for i in 0..n {
            if pos + i < len {
                re[i] = source[pos + i] * win[i];
            }
        }
        fft(&mut re, &mut im);
        for k in 1..(n / 2) {
            let f = k as f64 * rate / n as f64;
            if f >= edges[0] && f < edges[BANDS] {
                let b = ((f / edges[0]).ln() / (edges[BANDS] / edges[0]).ln() * BANDS as f64)
                    .floor()
                    .clamp(0.0, (BANDS - 1) as f64) as usize;
                re[k] *= gain[b];
                im[k] *= gain[b];
                re[n - k] *= gain[b];
                im[n - k] *= gain[b];
            }
        }
        ifft(&mut re, &mut im);
        for i in 0..n {
            let w = win[i];
            out[pos + i] += re[i] * w;
            norm[pos + i] += w * w;
        }
        pos += hop;
    }
    (0..len)
        .map(|i| if norm[i] > 1e-8 { out[i] / norm[i] } else { source[i] })
        .collect()
}

/// Low-pass sub-impact layer below `cutoff_hz` (default ~90 Hz) for hit weight (I12).
pub fn extract_sub_layer(samples: &[f64], rate: f64, cutoff_hz: f64, gain: f64) -> Vec<f64> {
    if samples.is_empty() || rate <= 0.0 {
        return Vec::new();
    }
    let fc = cutoff_hz.clamp(25.0, 140.0);
    let alpha = 1.0 - (-TAU * fc / rate).exp();
    let mut y1 = 0.0;
    let mut y2 = 0.0;
    samples
        .iter()
        .map(|&x| {
            y1 += alpha * (x - y1);
            y2 += alpha * (y1 - y2);
            y2 * gain
        })
        .collect()
}

/// Layer specification for attack / body / tail / sub hit construction (I6).
pub struct HitLayer<'a> {
    pub samples: &'a [f64],
    pub offset_s: f64,
    pub gain: f64,
}

/// Combine attack, body, tail and sub layers into one aligned impact (I6 + I12).
pub fn layer_hit(layers: &[HitLayer<'_>], rate: f64) -> Vec<f64> {
    if layers.is_empty() || rate <= 0.0 {
        return Vec::new();
    }
    let total = layers
        .iter()
        .map(|l| (l.offset_s.max(0.0) * rate).round() as usize + l.samples.len())
        .max()
        .unwrap_or(0);
    let mut out = vec![0.0f64; total];
    for l in layers {
        let start = (l.offset_s.max(0.0) * rate).round() as usize;
        for (i, &s) in l.samples.iter().enumerate() {
            out[start + i] += s * l.gain;
        }
    }
    out
}

/// Key-aware pitch shift by `semitones` via linear resampling (I14).
pub fn shift_semitones(samples: &[f64], semitones: f64) -> Vec<f64> {
    if samples.is_empty() {
        return Vec::new();
    }
    let ratio = 2.0f64.powf(semitones / 12.0);
    let out_len = ((samples.len() as f64) / ratio).round().max(1.0) as usize;
    let last = samples.len() - 1;
    (0..out_len)
        .map(|i| {
            let pos = i as f64 * ratio;
            let idx = (pos.floor() as usize).min(last);
            let frac = pos - idx as f64;
            let a = samples[idx];
            let b = samples[(idx + 1).min(last)];
            a + (b - a) * frac
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f64, rate: f64, secs: f64, amp: f64) -> Vec<f64> {
        let n = (rate * secs) as usize;
        (0..n).map(|i| (TAU * freq * i as f64 / rate).sin() * amp).collect()
    }

    #[test]
    fn dynamic_unmask_cuts_clashing_band_and_leaves_other_bands_intact() {
        let rate = 48_000.0;
        // Music has 200 Hz bass + 2000 Hz mid; SFX is 2000 Hz.
        let m200 = sine(200.0, rate, 0.4, 0.4);
        let m2k = sine(2000.0, rate, 0.4, 0.4);
        let music: Vec<f64> = m200.iter().zip(&m2k).map(|(a, b)| a + b).collect();
        let sfx = sine(2000.0, rate, 0.4, 0.2);

        let clashes = analyze_masking(&music, &sfx, rate, 2.0);
        assert!(!clashes.is_empty(), "expected 2 kHz clash");

        let unmasked = dynamic_unmask(&music, &sfx, rate, 9.0, 0.01, 0.05);
        let before = band_profile_db(&music, rate);
        let after = band_profile_db(&unmasked, rate);
        // Find the 200 Hz band and the 2000 Hz band.
        let edges = band_edges();
        let b200 = edges.windows(2).position(|w| 200.0 >= w[0] && 200.0 < w[1]).unwrap();
        let b2k = edges.windows(2).position(|w| 2000.0 >= w[0] && 2000.0 < w[1]).unwrap();
        assert!(after[b2k] < before[b2k] - 3.0, "2kHz should be cut: {} vs {}", after[b2k], before[b2k]);
        assert!((after[b200] - before[b200]).abs() < 1.0, "200Hz should stay intact: {} vs {}", after[b200], before[b200]);
    }

    #[test]
    fn match_eq_moves_spectral_balance_toward_reference() {
        let rate = 48_000.0;
        let src = sine(1000.0, rate, 0.25, 0.1);
        let reference = sine(1000.0, rate, 0.25, 0.4);
        let matched = match_eq(&src, &reference, rate, 12.0);
        let rms = |v: &[f64]| (v.iter().map(|x| x * x).sum::<f64>() / v.len() as f64).sqrt();
        assert!(rms(&matched) > rms(&src) * 2.5);
    }

    #[test]
    fn layer_hit_and_sub_layer_preserve_low_end() {
        let rate = 48_000.0;
        let low = sine(60.0, rate, 0.2, 0.5);
        let hi = sine(4000.0, rate, 0.2, 0.5);
        let sub_low = extract_sub_layer(&low, rate, 90.0, 1.0);
        let sub_hi = extract_sub_layer(&hi, rate, 90.0, 1.0);
        let rms = |v: &[f64]| (v.iter().map(|x| x * x).sum::<f64>() / v.len() as f64).sqrt();
        assert!(rms(&sub_low) > rms(&sub_hi) * 10.0);
        let hit = layer_hit(&[HitLayer { samples: &low, offset_s: 0.0, gain: 1.0 }, HitLayer { samples: &hi, offset_s: 0.02, gain: 0.5 }], rate);
        assert!(hit.len() > low.len());
    }

    #[test]
    fn shift_semitones_up_octave_halves_length() {
        let s = vec![0.5; 1000];
        let up = shift_semitones(&s, 12.0);
        assert_eq!(up.len(), 500);
    }
}
