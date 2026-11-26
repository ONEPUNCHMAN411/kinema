//! Shaping a placed sound so it sits in a mix instead of on top of it: equal-power fades, a
//! peaking EQ, the 2-5 kHz share that reads as harshness, a transient softener, the gain curve
//! that ducks music under hits, constant-power pan, and a tempo/beat/bar tracker for recorded cues.
//!
//! Written for the owner's v7 review (2026-11-24): effects "out of place", "louder than they need
//! to be", "harsh", and music joins that switch hard. Every function is deterministic and pure.

use crate::dsp::{fft, hann};

/// Equal-power fade in and out over the given seconds, in place. A fade longer than half the
/// sound is shortened so the two never overlap.
pub fn fade(x: &mut [f64], rate: f64, fade_in_s: f64, fade_out_s: f64) {
    let n = x.len();
    if n == 0 {
        return;
    }
    let half = n / 2;
    let fi = ((fade_in_s.max(0.0) * rate).round() as usize).min(half.max(1));
    let fo = ((fade_out_s.max(0.0) * rate).round() as usize).min(half.max(1));
    for (i, v) in x.iter_mut().take(fi).enumerate() {
        *v *= ((i as f64 + 0.5) / fi as f64 * std::f64::consts::FRAC_PI_2).sin();
    }
    for i in 0..fo {
        x[n - 1 - i] *= ((i as f64 + 0.5) / fo as f64 * std::f64::consts::FRAC_PI_2).sin();
    }
}

/// An RBJ peaking EQ at `f0` Hz, `gain_db` (negative cuts), quality `q`, applied in place.
pub fn peaking_eq(x: &mut [f64], rate: f64, f0: f64, gain_db: f64, q: f64) {
    if gain_db.abs() < 1e-6 || f0 <= 0.0 || f0 >= rate / 2.0 {
        return;
    }
    let a = 10f64.powf(gain_db / 40.0);
    let w0 = 2.0 * std::f64::consts::PI * f0 / rate;
    let alpha = w0.sin() / (2.0 * q.max(0.1));
    let cos = w0.cos();
    let (b0, b1, b2) = (1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a);
    let (a0, a1, a2) = (1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a);
    let (b0, b1, b2, a1, a2) = (b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0);
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
    for s in x.iter_mut() {
        let x0 = *s;
        let y0 = b0 * x0 + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        x2 = x1;
        x1 = x0;
        y2 = y1;
        y1 = y0;
        *s = y0;
    }
}

/// Share of spectral energy between `lo` and `hi` Hz over the whole sound (0..1), from 2048-point
/// Hann frames. Above about 0.35 in the 2-5 kHz band a short sound reads as harsh next to music.
pub fn band_share(x: &[f64], rate: f64, lo: f64, hi: f64) -> f64 {
    const N: usize = 2048;
    if x.len() < 64 {
        return 0.0;
    }
    let w = hann(N);
    let (mut band, mut total) = (0.0, 0.0);
    let mut start = 0;
    loop {
        let mut re = vec![0.0; N];
        let mut im = vec![0.0; N];
        for i in 0..N {
            re[i] = x.get(start + i).copied().unwrap_or(0.0) * w[i];
        }
        fft(&mut re, &mut im);
        for k in 1..N / 2 {
            let hz = k as f64 * rate / N as f64;
            if hz < 40.0 {
                continue;
            }
            let p = re[k] * re[k] + im[k] * im[k];
            total += p;
            if hz >= lo && hz < hi {
                band += p;
            }
        }
        start += N / 2;
        if start >= x.len() {
            break;
        }
    }
    if total <= 0.0 {
        0.0
    } else {
        band / total
    }
}

/// Lower the 2-5 kHz band until its share is at most `max_share`, in up to three 3 dB steps of a
/// broad peaking cut at 3.2 kHz. Returns the total cut in dB (0 when the sound was already fine).
pub fn de_harsh(x: &mut [f64], rate: f64, max_share: f64) -> f64 {
    let mut cut = 0.0;
    for _ in 0..3 {
        if band_share(x, rate, 2000.0, 5000.0) <= max_share {
            break;
        }
        peaking_eq(x, rate, 3200.0, -3.0, 0.8);
        cut -= 3.0;
    }
    cut
}

/// Cap the crest factor: where the instantaneous peak exceeds the local RMS (50 ms) by more than
/// `max_crest_db`, a smoothed gain (1 ms attack, 60 ms release) pulls it down. Returns the deepest
/// reduction in dB. Softens the click on top of a hit without flattening its body.
pub fn soften_transients(x: &mut [f64], rate: f64, max_crest_db: f64) -> f64 {
    let n = x.len();
    if n == 0 {
        return 0.0;
    }
    let win = ((0.05 * rate) as usize).max(1);
    let mut sq = vec![0.0; n + 1];
    for i in 0..n {
        sq[i + 1] = sq[i] + x[i] * x[i];
    }
    let limit = 10f64.powf(max_crest_db / 20.0);
    // The gain each sample wants on its own, then a 1 ms look-ahead minimum so the dip is already
    // down when a one-sample click arrives, then a 60 ms release back to unity.
    let want: Vec<f64> = (0..n)
        .map(|i| {
            let lo = i.saturating_sub(win / 2);
            let hi = (i + win / 2).min(n);
            let rms = ((sq[hi] - sq[lo]) / (hi - lo).max(1) as f64).sqrt().max(1e-9);
            if x[i].abs() > rms * limit { (rms * limit) / x[i].abs() } else { 1.0 }
        })
        .collect();
    let look = ((0.001 * rate) as usize).max(1);
    let rel = (-1.0 / (0.06 * rate)).exp();
    let mut g = 1.0f64;
    let mut deepest = 1.0f64;
    for (i, v) in x.iter_mut().enumerate() {
        let lo = i.saturating_sub(look);
        let hi = (i + look + 1).min(n);
        let target = want[lo..hi].iter().cloned().fold(1.0, f64::min);
        g = if target < g { target } else { rel * g + (1.0 - rel) * target };
        *v *= g;
        deepest = deepest.min(g);
    }
    20.0 * deepest.log10()
}

/// A gain curve (linear) of `n` samples that dips by `depth_db` during each `(start, end)` span in
/// seconds, with `attack_s` to get down before the span starts and `release_s` to come back after.
pub fn duck_curve(n: usize, rate: f64, spans: &[(f64, f64)], depth_db: f64, attack_s: f64, release_s: f64) -> Vec<f64> {
    let floor = 10f64.powf(-depth_db.abs() / 20.0);
    let mut g = vec![1.0f64; n];
    for &(a, b) in spans {
        let s0 = ((a - attack_s) * rate).floor().max(0.0) as usize;
        let s1 = (a * rate).round().max(0.0) as usize;
        let s2 = (b * rate).round().max(0.0) as usize;
        let s3 = ((b + release_s) * rate).ceil().max(0.0) as usize;
        for (i, gi) in g.iter_mut().enumerate().take(s3.min(n)).skip(s0.min(n)) {
            let k = if i < s1 {
                (i - s0) as f64 / (s1 - s0).max(1) as f64
            } else if i < s2 {
                1.0
            } else {
                1.0 - (i - s2) as f64 / (s3 - s2).max(1) as f64
            };
            // Equal-power shaped dip.
            let k = (k.clamp(0.0, 1.0) * std::f64::consts::FRAC_PI_2).sin();
            let v = 1.0 - k * (1.0 - floor);
            if v < *gi {
                *gi = v;
            }
        }
    }
    g
}

/// Add a 2-pole low-passed copy of `x` under it, for weight on an impact.
///
/// The copy is scaled so the low-band energy rises by `gain_db` (the combined signal is
/// `x + g * lowpass(x)` with `g = 10^(gain_db/20) - 1`). At 100 Hz the 2-pole slope leaves
/// everything above 1 kHz effectively untouched. A non-positive gain is a no-op rather than a
/// phase-inverted subtraction.
pub fn sub_layer(x: &mut [f64], rate: f64, cutoff_hz: f64, gain_db: f64) {
    if gain_db <= 0.0 || cutoff_hz <= 0.0 || cutoff_hz >= rate / 2.0 || x.is_empty() {
        return;
    }
    let g = 10f64.powf(gain_db / 20.0) - 1.0;
    if g <= 0.0 {
        return;
    }
    // RBJ low-pass, Butterworth Q.
    let q = std::f64::consts::FRAC_1_SQRT_2;
    let w0 = 2.0 * std::f64::consts::PI * cutoff_hz / rate;
    let cos = w0.cos();
    let alpha = w0.sin() / (2.0 * q);
    let b0 = (1.0 - cos) / 2.0;
    let b1 = 1.0 - cos;
    let b2 = (1.0 - cos) / 2.0;
    let a0 = 1.0 + alpha;
    let (b0, b1, b2, a1, a2) = (b0 / a0, b1 / a0, b2 / a0, -2.0 * cos / a0, (1.0 - alpha) / a0);
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
    for sample in x.iter_mut() {
        let x0 = *sample;
        let y0 = b0 * x0 + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        x2 = x1;
        x1 = x0;
        y2 = y1;
        y1 = y0;
        *sample = x0 + g * y0;
    }
}

/// Constant-power pan gains (left, right) for `pan` in -1 (left) .. 1 (right).
pub fn pan_gains(pan: f64) -> (f64, f64) {
    let p = (pan.clamp(-1.0, 1.0) + 1.0) * std::f64::consts::FRAC_PI_4;
    (p.cos() * std::f64::consts::SQRT_2, p.sin() * std::f64::consts::SQRT_2)
}

/// A recorded cue's pulse: tempo, beat times and the beats that start bars (4/4 assumed), in
/// seconds from the start of `x`. None when no steady pulse is found (a free-time pad or a riser).
#[derive(Debug, Clone, PartialEq)]
pub struct Pulse {
    pub bpm: f64,
    pub beats: Vec<f64>,
    pub downbeats: Vec<f64>,
    /// How much stronger the chosen tempo's autocorrelation is than the median lag (1 = no pulse).
    pub confidence: f64,
}

/// Spectral-flux onset envelope with a 512-sample hop (about 11.6 ms at 44.1 kHz), and the
/// low-band (<200 Hz) flux used to place downbeats.
fn onset_envelope(x: &[f64], rate: f64) -> (Vec<f64>, Vec<f64>, f64) {
    const N: usize = 1024;
    const HOP: usize = 512;
    let w = hann(N);
    let mut prev = vec![0.0; N / 2];
    let (mut full, mut low) = (Vec::new(), Vec::new());
    let mut start = 0;
    while start + N <= x.len() {
        let mut re: Vec<f64> = (0..N).map(|i| x[start + i] * w[i]).collect();
        let mut im = vec![0.0; N];
        fft(&mut re, &mut im);
        let (mut f, mut l) = (0.0, 0.0);
        for k in 1..N / 2 {
            let m = (re[k] * re[k] + im[k] * im[k]).sqrt().ln_1p();
            let d = (m - prev[k]).max(0.0);
            f += d;
            if (k as f64) * rate / (N as f64) < 200.0 {
                l += d;
            }
            prev[k] = m;
        }
        full.push(f);
        low.push(l);
        start += HOP;
    }
    let fr = rate / HOP as f64;
    // Every frame of a dense mix has some positive flux (the noise floor moving); only what rises
    // above the local average (0.25 s either side) is an attack.
    let k = ((0.25 * fr) as usize).max(1);
    let clean = |v: &[f64]| -> Vec<f64> {
        let mut acc = vec![0.0; v.len() + 1];
        for i in 0..v.len() {
            acc[i + 1] = acc[i] + v[i];
        }
        (0..v.len())
            .map(|i| {
                let lo = i.saturating_sub(k);
                let hi = (i + k + 1).min(v.len());
                (v[i] - (acc[hi] - acc[lo]) / (hi - lo) as f64).max(0.0)
            })
            .collect()
    };
    (clean(&full), clean(&low), fr)
}

pub fn pulse(x: &[f64], rate: f64) -> Option<Pulse> {
    let (env, low, fr) = onset_envelope(x, rate);
    if env.len() < (fr * 4.0) as usize {
        return None;
    }
    let mean = env.iter().sum::<f64>() / env.len() as f64;
    let e: Vec<f64> = env.iter().map(|v| v - mean).collect();
    // Autocorrelation over 60..190 BPM, weighted gently toward 120 BPM (a log-Gaussian prior).
    let lag_of = |bpm: f64| fr * 60.0 / bpm;
    let (lo, hi) = (lag_of(190.0).floor() as usize, lag_of(60.0).ceil() as usize);
    let mut scores = Vec::new();
    for lag in lo.max(1)..=hi.min(e.len() / 2) {
        let mut s = 0.0;
        for i in lag..e.len() {
            s += e[i] * e[i - lag];
        }
        let bpm = 60.0 * fr / lag as f64;
        let prior = (-0.5 * ((bpm / 120.0).log2() / 0.9).powi(2)).exp();
        scores.push((lag, s * prior));
    }
    if scores.is_empty() {
        return None;
    }
    let best = *scores.iter().max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))?;
    let mut sorted: Vec<f64> = scores.iter().map(|s| s.1.max(0.0)).collect();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = sorted[sorted.len() / 2].max(1e-9);
    let confidence = best.1 / median;
    if best.1 <= 0.0 || confidence < 1.6 {
        return None;
    }
    // Refine the period to a fraction of a hop with a parabola through the peak.
    let idx = scores.iter().position(|s| s.0 == best.0).unwrap_or(0);
    let mut period = best.0 as f64;
    if idx > 0 && idx + 1 < scores.len() {
        let (a, b, c) = (scores[idx - 1].1, scores[idx].1, scores[idx + 1].1);
        let d = a - 2.0 * b + c;
        if d.abs() > 1e-12 {
            period += 0.5 * (a - c) / d;
        }
    }
    // Phase: the offset whose grid collects the most onset energy.
    let steps = period.round().max(1.0) as usize;
    let mut best_phase = (0usize, f64::MIN);
    for ph in 0..steps {
        let mut s = 0.0;
        let mut t = ph as f64;
        while (t as usize) < env.len() {
            s += env[t as usize];
            t += period;
        }
        if s > best_phase.1 {
            best_phase = (ph, s);
        }
    }
    let mut beats = Vec::new();
    let mut t = best_phase.0 as f64;
    while (t as usize) < env.len() {
        beats.push(t / fr);
        t += period;
    }
    // Downbeats: which of the four beat positions carries the most low-band onset energy.
    let mut bar = (0usize, f64::MIN);
    for k in 0..4 {
        let s: f64 = beats
            .iter()
            .skip(k)
            .step_by(4)
            .map(|b| low.get((b * fr).round() as usize).copied().unwrap_or(0.0))
            .sum();
        if s > bar.1 {
            bar = (k, s);
        }
    }
    // A real pulse puts its onsets on the grid: the grid must collect clearly more onset energy per
    // beat than the envelope's average frame (a held tone or a pad has no such grid).
    // Medians, so one loud onset (the start of the file) cannot vote for the whole grid.
    let median_of = |mut v: Vec<f64>| {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        v[v.len() / 2]
    };
    let env_median = median_of(env.clone());
    let grid_median = median_of(beats.iter().map(|b| env.get((b * fr).round() as usize).copied().unwrap_or(0.0)).collect());
    let env_max = env.iter().cloned().fold(0.0, f64::max);
    if grid_median < 1.5 * env_median.max(1e-6 * env_max) || grid_median < 0.02 * env_max {
        return None;
    }
    let downbeats = beats.iter().skip(bar.0).step_by(4).copied().collect();
    Some(Pulse { bpm: 60.0 * fr / period, beats, downbeats, confidence })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 44100.0;

    fn sine(hz: f64, secs: f64, amp: f64) -> Vec<f64> {
        (0..(secs * RATE) as usize).map(|i| amp * (2.0 * std::f64::consts::PI * hz * i as f64 / RATE).sin()).collect()
    }

    /// A kick (low thump) on every beat at `bpm`, louder on beat one of each bar.
    fn drum_loop(bpm: f64, bars: usize) -> Vec<f64> {
        let beat = 60.0 / bpm;
        let n = (bars as f64 * 4.0 * beat * RATE) as usize;
        let mut x = vec![0.0; n];
        for b in 0..bars * 4 {
            let start = (b as f64 * beat * RATE) as usize;
            let amp = if b % 4 == 0 { 1.0 } else { 0.35 };
            for i in 0..(0.12 * RATE) as usize {
                if start + i >= n {
                    break;
                }
                let t = i as f64 / RATE;
                x[start + i] += amp * (-t * 30.0).exp() * (2.0 * std::f64::consts::PI * 60.0 * t).sin();
                // A small click so the full-band flux sees every beat.
                if i < 40 {
                    x[start + i] += 0.2 * amp * ((i as f64) * 1.3).sin();
                }
            }
        }
        x
    }

    #[test]
    fn fades_start_and_end_at_silence_and_keep_the_middle() {
        let mut x = vec![1.0; 44100];
        fade(&mut x, RATE, 0.01, 0.05);
        assert!(x[0] < 0.05 && x[x.len() - 1] < 0.05);
        assert!((x[22050] - 1.0).abs() < 1e-12);
    }

    #[test]
    fn de_harsh_lowers_a_bright_sound_and_leaves_a_dark_one() {
        let mut bright: Vec<f64> = sine(3200.0, 0.5, 0.5).iter().zip(sine(400.0, 0.5, 0.3)).map(|(a, b)| a + b).collect();
        let before = band_share(&bright, RATE, 2000.0, 5000.0);
        let cut = de_harsh(&mut bright, RATE, 0.35);
        assert!(before > 0.6, "{before}");
        assert!(cut < 0.0);
        assert!(band_share(&bright, RATE, 2000.0, 5000.0) < before);
        let mut dark = sine(300.0, 0.5, 0.5);
        assert_eq!(de_harsh(&mut dark, RATE, 0.35), 0.0);
    }

    #[test]
    fn a_click_is_softened_but_a_steady_tone_is_not() {
        let mut x = sine(200.0, 0.3, 0.1);
        x[6000] = 0.95;
        let reduced = soften_transients(&mut x, RATE, 12.0);
        assert!(reduced < -6.0, "{reduced}");
        assert!(x[6000] < 0.6);
        let mut tone = sine(200.0, 0.3, 0.5);
        assert!(soften_transients(&mut tone, RATE, 12.0) > -0.5);
    }

    #[test]
    fn the_duck_curve_dips_by_its_depth_and_recovers() {
        let g = duck_curve(44100 * 3, RATE, &[(1.0, 1.5)], 8.0, 0.15, 0.3);
        assert!((g[(0.5 * RATE) as usize] - 1.0).abs() < 1e-9);
        let floor = 10f64.powf(-8.0 / 20.0);
        assert!((g[(1.2 * RATE) as usize] - floor).abs() < 1e-6);
        assert!((g[(2.5 * RATE) as usize] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn pan_is_constant_power() {
        for p in [-1.0, -0.3, 0.0, 0.6, 1.0] {
            let (l, r) = pan_gains(p);
            assert!((l * l + r * r - 2.0).abs() < 1e-9);
        }
    }

    #[test]
    fn a_sub_layer_lifts_the_low_band_and_leaves_the_high_band() {
        fn amplitude_at(x: &[f64], rate: f64, f: f64) -> f64 {
            let start = (rate * 0.2) as usize;
            let n = x.len() - start;
            let (mut re, mut im) = (0.0, 0.0);
            for (i, s) in x[start..].iter().enumerate() {
                let phase = 2.0 * std::f64::consts::PI * f * (start + i) as f64 / rate;
                re += s * phase.cos();
                im += s * phase.sin();
            }
            2.0 * (re * re + im * im).sqrt() / n as f64
        }
        let n = (RATE * 1.0) as usize;
        let mut x: Vec<f64> = (0..n)
            .map(|i| {
                let t = i as f64 / RATE;
                0.35 * (2.0 * std::f64::consts::PI * 50.0 * t).sin()
                    + 0.25 * (2.0 * std::f64::consts::PI * 2000.0 * t).sin()
            })
            .collect();
        let low_before = amplitude_at(&x, RATE, 50.0);
        let high_before = amplitude_at(&x, RATE, 2000.0);
        sub_layer(&mut x, RATE, 100.0, 6.0);
        let low_db = 20.0 * (amplitude_at(&x, RATE, 50.0) / low_before).log10();
        let high_db = 20.0 * (amplitude_at(&x, RATE, 2000.0) / high_before).log10();
        // The added copy is a 2-pole filter, so its phase at 50 Hz costs a fraction of a dB
        // against the exact shelf gain. It is still a clear lift, and the high band is untouched.
        assert!(low_db > 5.0, "low band moved {low_db} dB");
        assert!(high_db.abs() < 0.5, "high band moved {high_db} dB");
    }

    #[test]
    fn the_pulse_of_a_drum_loop_is_found_with_its_bars() {
        let x = drum_loop(120.0, 8);
        let p = pulse(&x, RATE).expect("a steady loop has a pulse");
        assert!((p.bpm - 120.0).abs() < 2.0, "{}", p.bpm);
        // The first downbeat is the loud beat at 0 s (one hop of tolerance).
        assert!(p.downbeats[0] < 0.03 || (p.downbeats[0] - 2.0).abs() < 0.03, "{:?}", &p.downbeats[..2]);
        let tone = sine(220.0, 6.0, 0.5);
        assert!(pulse(&tone, RATE).is_none(), "a steady tone has no pulse");
    }
}
