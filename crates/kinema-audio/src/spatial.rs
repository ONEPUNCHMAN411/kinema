//! Spatial audio primitives (UPGRADE-PLAN Step 10: I4, I5, I8).
//!
//! - **I4 Per-object distance model:** inverse-distance attenuation (-6 dB per doubling),
//!   one-pole air-absorption low-pass whose cutoff drops with distance, and distance-scaled
//!   reverb send + pre-delay.
//! - **I5 Doppler:** time-varying resampling along a source velocity curve
//!   (`f' = f0 * 343 / (343 - v_radial)`), peaking on the pass-by frame.
//! - **I8 Shared room reverb:** deterministic 4-channel Hadamard Feedback Delay Network (FDN)
//!   with frequency-dependent damping so every sound in a scene shares one acoustic space.

use std::f64::consts::TAU;

/// Speed of sound in dry air at 20 C (m/s).
pub const SPEED_OF_SOUND: f64 = 343.0;

/// Distance-model parameters computed for a source at `distance_m` from the listener.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DistanceParams {
    /// Linear dry gain (1.0 at `ref_dist_m`, halves per distance doubling = -6 dB).
    pub dry_gain: f64,
    /// Air-absorption low-pass cutoff in Hz (drops with distance).
    pub air_cutoff_hz: f64,
    /// Wet send level (0..1) into the shared room reverb (grows with distance).
    pub reverb_send: f64,
    /// Propagation pre-delay in seconds (`distance_m / 343`).
    pub pre_delay_s: f64,
}

/// Compute physical distance cues (I4).
/// `ref_dist_m` is the reference distance (typically 1.0 m) where `dry_gain = 1.0`.
pub fn distance_params(distance_m: f64, ref_dist_m: f64) -> DistanceParams {
    let d = distance_m.max(0.05);
    let r = ref_dist_m.max(0.05);
    let dry_gain = (r / d).min(1.0);
    // Air absorbs highs first: ~20 kHz near listener, rolling down to ~1.5 kHz at 100+ m.
    let air_cutoff_hz = (20_000.0 / (1.0 + 0.08 * (d - r).max(0.0))).clamp(1_200.0, 20_000.0);
    // Direct-to-reverberant ratio drops with distance: wet send rises smoothly.
    let reverb_send = (1.0 - (-0.06 * (d - r).max(0.0)).exp()).clamp(0.05, 0.85);
    let pre_delay_s = d / SPEED_OF_SOUND;
    DistanceParams {
        dry_gain,
        air_cutoff_hz,
        reverb_send,
        pre_delay_s,
    }
}

/// Apply one-pole low-pass air absorption + dry gain to a mono buffer in place (I4).
pub fn apply_distance_filter(samples: &mut [f64], rate: f64, params: DistanceParams) {
    if samples.is_empty() || rate <= 0.0 {
        return;
    }
    let fc = params.air_cutoff_hz.clamp(20.0, rate * 0.48);
    let alpha = 1.0 - (-TAU * fc / rate).exp();
    let mut y = 0.0;
    for s in samples.iter_mut() {
        y += alpha * (*s - y);
        *s = y * params.dry_gain;
    }
}

/// Instantaneous Doppler frequency ratio `f' / f0 = c / (c - v_toward)` (I5).
/// Positive `v_toward_mps` means the source is approaching the listener (pitch up).
pub fn doppler_ratio(v_toward_mps: f64) -> f64 {
    let v = v_toward_mps.clamp(-SPEED_OF_SOUND * 0.85, SPEED_OF_SOUND * 0.85);
    SPEED_OF_SOUND / (SPEED_OF_SOUND - v)
}

/// Resample a mono buffer through a time-varying Doppler curve (I5).
/// `v_toward_fn(t_seconds)` returns the radial velocity toward the listener in m/s.
/// Uses linear interpolation over a monotonic phase accumulator; deterministic and pure.
pub fn apply_doppler<F>(samples: &[f64], rate: f64, v_toward_fn: F) -> Vec<f64>
where
    F: Fn(f64) -> f64,
{
    if samples.is_empty() || rate <= 0.0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(samples.len());
    let mut pos = 0.0f64;
    let last = (samples.len() - 1) as f64;
    for i in 0..samples.len() {
        let t = i as f64 / rate;
        let ratio = doppler_ratio(v_toward_fn(t));
        if pos >= last {
            out.push(0.0);
        } else {
            let idx = pos.floor() as usize;
            let frac = pos - idx as f64;
            let a = samples[idx];
            let b = samples[(idx + 1).min(samples.len() - 1)];
            out.push(a + (b - a) * frac);
        }
        pos += ratio;
    }
    out
}

/// Room parameters for the shared Hadamard FDN reverb (I8).
#[derive(Debug, Clone, Copy)]
pub struct RoomSpec {
    /// RT60 decay time in seconds (e.g. 0.4 small room, 1.4 hall, 3.0 cavern).
    pub rt60_s: f64,
    /// High-frequency damping 0..0.9 (higher = warmer/darker tail).
    pub damping: f64,
    /// Wet mix 0..1 when used as an insert; set 1.0 when used as an aux send bus.
    pub wet: f64,
}

impl Default for RoomSpec {
    fn default() -> Self {
        Self {
            rt60_s: 1.2,
            damping: 0.35,
            wet: 0.3,
        }
    }
}

/// Deterministic 4-channel Hadamard Feedback Delay Network (FDN) reverb (I8).
/// Returns stereo `(left, right)` with an extra tail of `tail_s` seconds.
pub fn render_room_reverb(mono: &[f64], rate: f64, spec: RoomSpec, tail_s: f64) -> (Vec<f64>, Vec<f64>) {
    if mono.is_empty() || rate <= 0.0 {
        return (Vec::new(), Vec::new());
    }
    let extra = (tail_s.max(0.0) * rate).round() as usize;
    let total = mono.len() + extra;
    // Mutually prime delay lengths in ms scaled to sample rate (~29, 37, 43, 53 ms).
    let base_ms = [29.3, 37.1, 43.7, 53.3];
    let lens: [usize; 4] = base_ms.map(|ms| ((ms * 0.001 * rate).round() as usize).max(16));
    let rt60 = spec.rt60_s.max(0.08);
    // Per-line feedback gain so energy decays by -60 dB in rt60 seconds.
    let gains: [f64; 4] = lens.map(|l| 10.0f64.powf(-3.0 * (l as f64 / rate) / rt60));
    let damp = spec.damping.clamp(0.0, 0.9);

    let mut bufs: [Vec<f64>; 4] = lens.map(|l| vec![0.0; l]);
    let mut ptrs = [0usize; 4];
    let mut lp = [0.0f64; 4];
    let mut left = vec![0.0f64; total];
    let mut right = vec![0.0f64; total];
    let wet = spec.wet.clamp(0.0, 1.0);
    let dry = 1.0 - wet;

    for n in 0..total {
        let x = if n < mono.len() { mono[n] } else { 0.0 };
        let mut d = [0.0f64; 4];
        for c in 0..4 {
            let raw = bufs[c][ptrs[c]];
            lp[c] = raw * (1.0 - damp) + lp[c] * damp;
            d[c] = lp[c] * gains[c];
        }
        // Normalised 4x4 Hadamard matrix (unitary: preserves energy, maximally diffuses).
        let h0 = 0.5 * (d[0] + d[1] + d[2] + d[3]);
        let h1 = 0.5 * (d[0] - d[1] + d[2] - d[3]);
        let h2 = 0.5 * (d[0] + d[1] - d[2] - d[3]);
        let h3 = 0.5 * (d[0] - d[1] - d[2] + d[3]);
        let fb = [h0, h1, h2, h3];

        for c in 0..4 {
            bufs[c][ptrs[c]] = x * 0.5 + fb[c];
            ptrs[c] = (ptrs[c] + 1) % lens[c];
        }
        let wl = 0.5 * (d[0] + d[2]);
        let wr = 0.5 * (d[1] + d[3]);
        left[n] = x * dry + wl * wet;
        right[n] = x * dry + wr * wet;
    }
    (left, right)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_halves_gain_per_doubling_and_drops_cutoff() {
        let near = distance_params(2.0, 1.0);
        let far = distance_params(4.0, 1.0);
        assert!((near.dry_gain / far.dry_gain - 2.0).abs() < 1e-9);
        assert!(far.air_cutoff_hz < near.air_cutoff_hz);
        assert!(far.reverb_send > near.reverb_send);
        assert!((far.pre_delay_s - 4.0 / SPEED_OF_SOUND).abs() < 1e-9);
    }

    #[test]
    fn doppler_raises_pitch_approaching_and_lowers_receding() {
        let r_app = doppler_ratio(30.0);
        let r_rec = doppler_ratio(-30.0);
        // 30 m/s -> ~+1.58 semitones approaching, ~-1.45 receding
        let st_app = 12.0 * r_app.log2();
        let st_rec = 12.0 * r_rec.log2();
        assert!((st_app - 1.58).abs() < 0.08, "st_app={st_app}");
        assert!((st_rec + 1.45).abs() < 0.08, "st_rec={st_rec}");
        // Resampling a 440 Hz tone at constant +30 m/s raises its zero-crossing rate.
        let rate = 48_000.0;
        let tone: Vec<f64> = (0..4800).map(|i| (TAU * 440.0 * i as f64 / rate).sin()).collect();
        let shifted = apply_doppler(&tone, rate, |_| 30.0);
        let zc = |buf: &[f64]| buf.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        assert!(zc(&shifted[..3000]) > zc(&tone[..3000]));
    }

    #[test]
    fn room_reverb_decays_smoothly_and_is_deterministic() {
        let rate = 48_000.0;
        let mut imp = vec![0.0; 4800];
        imp[0] = 1.0;
        let (l1, r1) = render_room_reverb(&imp, rate, RoomSpec { rt60_s: 0.6, damping: 0.3, wet: 1.0 }, 0.8);
        let (l2, r2) = render_room_reverb(&imp, rate, RoomSpec { rt60_s: 0.6, damping: 0.3, wet: 1.0 }, 0.8);
        assert_eq!(l1, l2);
        assert_eq!(r1, r2);
        let early_rms = (l1[1000..6000].iter().map(|v| v * v).sum::<f64>() / 5000.0).sqrt();
        let late_rms = (l1[30000..35000].iter().map(|v| v * v).sum::<f64>() / 5000.0).sqrt();
        assert!(early_rms > 0.001, "early_rms={early_rms}");
        assert!(late_rms < early_rms * 0.25);
    }
}
