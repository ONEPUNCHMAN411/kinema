//! Cleaning a recording: steady noise, mains hum and clicks.

use crate::chain::{db, gain, Biquad, Planes};
use crate::dsp::{fft, hann};
use serde_json::{json, Value};
use std::f64::consts::PI;

const N: usize = 2048;
const HOP: usize = N / 4;

/// Power of the noise at every frequency, followed over time as the lowest level of the last second and
/// a half (Martin's minimum statistics): speech has gaps at every pitch, noise has none.
fn floor_of(p: &[Vec<f64>], frames: usize) -> Vec<Vec<f64>> {
    let bins = p[0].len();
    let mut soft = p.to_vec();
    for t in 1..p.len() { for k in 0..bins { soft[t][k] = 0.85 * soft[t - 1][k] + 0.15 * p[t][k]; } }
    let half = frames / 2;
    let mut out = vec![vec![0.0; bins]; p.len()];
    for k in 0..bins {
        // Sliding minimum with a queue of rising values.
        let mut q: std::collections::VecDeque<usize> = Default::default();
        let mut ahead = 0;
        for t in 0..p.len() {
            while ahead < p.len() && ahead <= t + half { while q.back().is_some_and(|b| soft[*b][k] >= soft[ahead][k]) { q.pop_back(); } q.push_back(ahead); ahead += 1; }
            while q.front().is_some_and(|f| f + half < t) { q.pop_front(); }
            // The lowest of many looks is below the average; 1.7 puts that right for this smoothing.
            out[t][k] = soft[q[0]][k] * 1.7;
        }
    }
    out
}

/// Take out steady noise: hiss, air conditioning, room tone. `amount`: the most to take away, dB.
pub fn denoise(x: &Planes, rate: f64, amount: f64) -> (Planes, Value) {
    let win: Vec<f64> = hann(N).iter().map(|v| v.sqrt()).collect();
    let least = gain(-amount.abs());
    let mut took = Vec::new();
    let out = x.iter().map(|c| {
        let pad = N;
        let frames = (c.len() + 2 * pad - N) / HOP + 1;
        let spec: Vec<(Vec<f64>, Vec<f64>)> = kinema_sim::par::map(frames, |t| {
            let mut re: Vec<f64> = (0..N).map(|i| { let j = (t * HOP + i) as isize - pad as isize; if j >= 0 { c.get(j as usize).map_or(0.0, |v| v * win[i]) } else { 0.0 } }).collect();
            let mut im = vec![0.0; N];
            fft(&mut re, &mut im);
            (re, im)
        });
        // Frames before and after the sound are silence, not a sign of a quiet room.
        let first = pad / HOP;
        let last = (first + c.len().saturating_sub(N) / HOP).clamp(first + 1, frames);
        let power: Vec<Vec<f64>> = spec[first..last].iter().map(|(r, i)| (0..=N / 2).map(|k| r[k] * r[k] + i[k] * i[k]).collect()).collect();
        let noise = floor_of(&power, ((1.5 * rate / HOP as f64) as usize).max(8));
        let mut y = vec![0.0; c.len() + 2 * pad];
        let mut before = vec![1.0f64; N / 2 + 1];
        let (mut n0, mut n1) = (0.0, 0.0);
        for (t, (re, im)) in spec.into_iter().enumerate() {
            let (mut re, mut im) = (re, im);
            let nz = &noise[t.clamp(first, last - 1) - first];
            let mut g = vec![1.0f64; N / 2 + 1];
            for k in 0..=N / 2 {
                let p = re[k] * re[k] + im[k] * im[k];
                let post = p / nz[k].max(1e-20);
                // Decision-directed (Ephraim and Malah): trust what the last frame found, so no musical notes ring.
                let prior = 0.96 * before[k] + 0.04 * (post - 1.0).max(0.0);
                let w = prior / (1.0 + prior);
                let v = w * post;
                // Log-spectral gain; the integral is read from a close fit.
                let e = if v < 0.1 { -2.31 * v.max(1e-9).log10() - 0.6 } else if v <= 1.0 { -1.544 * v.log10() + 0.166 } else { 10f64.powf(-0.52 * v - 0.26) };
                g[k] = (w * (0.5 * e).exp()).clamp(least, 1.0);
                before[k] = (g[k] * g[k] * post).min(1e4);
            }
            // Neighbouring pitches move together.
            let s: Vec<f64> = (0..=N / 2).map(|k| { let (a, b) = (k.saturating_sub(1), (k + 1).min(N / 2)); 0.25 * g[a] + 0.5 * g[k] + 0.25 * g[b] }).collect();
            for k in 0..=N / 2 { let p = re[k] * re[k] + im[k] * im[k]; n0 += p; n1 += p * s[k] * s[k]; re[k] *= s[k]; im[k] *= s[k]; if k > 0 && k < N / 2 { re[N - k] *= s[k]; im[N - k] *= s[k]; } }
            fft(&mut im, &mut re);
            for i in 0..N { if let Some(o) = y.get_mut(t * HOP + i) { *o += re[i] / N as f64 * win[i] / 2.0; } }
        }
        let level = |v: &[Vec<f64>]| 10.0 * (v.iter().map(|f| f.iter().sum::<f64>()).sum::<f64>() / v.len() as f64 / (N * N) as f64 * 2.0 * 2.0).max(1e-14).log10();
        took.push(json!({"noise_db": level(&noise).round(), "taken_db": ((10.0 * (n0 / n1.max(1e-20)).log10()) * 10.0).round() / 10.0}));
        y[pad..pad + c.len()].to_vec()
    }).collect();
    (out, json!({"op": "denoise", "at_most_db": amount, "channels": took}))
}

/// Mains hum and its overtones, taken out by following each tone and subtracting it, which leaves the
/// voice next to it alone. `hz`: 50 or 60; left out, whichever is there.
pub fn dehum(x: &Planes, rate: f64, hz: Option<f64>) -> (Planes, Value) {
    let mid: Vec<f64> = (0..x[0].len()).map(|i| x.iter().map(|c| c[i]).sum::<f64>()).collect();
    // How much a tone stands out over what is right beside it, in the part of the recording where it does
    // so least: hum never stops, a voice does.
    let part = (mid.len() / 4).min((rate * 6.0) as usize);
    let strength = |f: f64| -> f64 {
        if part < (rate * 0.7) as usize { return 0.0; }
        let w = hann(part);
        let side = (3.0 * rate / part as f64).max(3.0);
        (0..4).map(|q| {
            let from = q * (mid.len() - part) / 3;
            let p = |f: f64| { let (mut a, mut b) = (0.0, 0.0); let s = 2.0 * PI * f / rate; for i in 0..part { let v = mid[from + i] * w[i]; let (q, p) = (s * i as f64).sin_cos(); a += v * p; b += v * q; } a * a + b * b };
            p(f) / ((p(f - side) + p(f + side) + p(f - side * 1.6) + p(f + side * 1.6)) / 4.0).max(1e-18)
        }).fold(f64::MAX, f64::min)
    };
    let all = |f: f64| [1.0, 2.0, 3.0, 4.0, 5.0].iter().map(|k| (strength(f * k) + 1.0).ln()).sum::<f64>();
    let base = match hz { Some(h) => h, None => { let (a, b) = (all(50.0), all(60.0)); if a.max(b) < 8.0 { return (x.clone(), json!({"op": "dehum", "note": "no mains hum found"})); } if a > b { 50.0 } else { 60.0 } } };
    // Mains wander by a few hundredths. The overtones together, over everything there is, tell it best.
    let whole = |f: f64| { let n = mid.len().min((rate * 20.0) as usize); let w = hann(n); [1.0, 2.0, 3.0, 5.0].iter().map(|k| { let (mut a, mut b) = (0.0, 0.0); let s = 2.0 * PI * f * k / rate; for i in 0..n { let v = mid[i] * w[i]; let (q, p) = (s * i as f64).sin_cos(); a += v * p; b += v * q; } a * a + b * b }).sum::<f64>() };
    let fine = (-20..=20).map(|k| base + f64::from(k) * 0.01).max_by(|a, b| whole(*a).total_cmp(&whole(*b))).unwrap_or(base);
    let mut found = Vec::new();
    let tones: Vec<f64> = (1..=24).map(|k| fine * f64::from(k)).filter(|f| *f < rate * 0.45 && strength(*f) > 4.0).inspect(|f| found.push(f.round())).collect();
    let out = x.iter().map(|c| {
        let mut y = c.clone();
        for f in &tones {
            // Bring the tone to zero frequency, keep what is slow, and take it away.
            let k = (-2.0 * PI * 0.35 / rate).exp();
            let s = 2.0 * PI * f / rate;
            let look = |y: &[f64], rev: bool| -> Vec<(f64, f64)> { let n = y.len(); let (mut a, mut b) = ((0.0, 0.0), (0.0, 0.0)); let mut o = vec![(0.0, 0.0); n]; let go: Box<dyn Iterator<Item = usize>> = if rev { Box::new((0..n).rev()) } else { Box::new(0..n) }; let mut j = 0f64; for i in go { let (q, p) = (s * i as f64).sin_cos(); a = (a.0 * k + (1.0 - k) * y[i] * p, a.1 * k + (1.0 - k) * y[i] * q); b = (b.0 * k + (1.0 - k) * a.0, b.1 * k + (1.0 - k) * a.1); j += 1.0; let warm = 1.0 - k.powf(j) * (1.0 + j * (1.0 - k)); o[i] = (b.0 / warm.max(0.05), b.1 / warm.max(0.05)); } o };
            let (l, r) = (look(&y, false), look(&y, true));
            for i in 0..y.len() { let (q, p) = (s * i as f64).sin_cos(); y[i] -= (l[i].0 + r[i].0) * p + (l[i].1 + r[i].1) * q; }
        }
        y
    }).collect();
    (out, json!({"op": "dehum", "mains_hz": (fine * 100.0).round() / 100.0, "tones": found}))
}

/// Clicks and crackle: single jumps no loudspeaker or voice makes, replaced by what the sound around promises.
pub fn declick(x: &Planes, rate: f64) -> (Planes, Value) {
    let mut fixed = 0usize;
    let out = x.iter().map(|c| {
        let mut y = c.clone();
        let mut h = c.clone();
        // What is left after taking away the predictable part: clicks stand out by far.
        Biquad::high_pass(rate, 4000.0f64.min(rate * 0.3), 0.7).run(&mut h);
        let w = (0.02 * rate) as usize;
        let mut sq = vec![0.0; h.len() + 1];
        for i in 0..h.len() { sq[i + 1] = sq[i] + h[i] * h[i]; }
        let near = |i: usize| { let (a, b) = (i.saturating_sub(w), (i + w).min(h.len())); let gap = (i.saturating_sub(24), (i + 24).min(h.len())); ((sq[b] - sq[a] - (sq[gap.1] - sq[gap.0])).max(0.0) / (b - a) as f64).sqrt() };
        let mut i = 0;
        while i < h.len() {
            if h[i].abs() > 9.0 * near(i) + 1e-4 {
                let (a, b) = (i.saturating_sub(6), (i + 30).min(h.len() - 1));
                let end = (a..=b).rev().find(|j| h[*j].abs() > 4.0 * near(i) + 1e-4).unwrap_or(i) + 5;
                let end = end.min(y.len() - 1);
                fill(&mut y, a, end);
                fixed += 1;
                i = end + 1;
            } else { i += 1; }
        }
        y
    }).collect();
    (out, json!({"op": "declick", "clicks": fixed}))
}
/// Fill a gap from both sides with what linear prediction expects.
fn fill(y: &mut [f64], a: usize, b: usize) {
    const P: usize = 24;
    let len = 1200usize;
    let run = |s: &[f64], n: usize| -> Vec<f64> {
        let r: Vec<f64> = (0..=P).map(|k| (k..s.len()).map(|i| s[i] * s[i - k]).sum::<f64>()).collect();
        let mut c = vec![0.0; P + 1];
        let mut e = r[0] * 1.0001 + 1e-12;
        for i in 1..=P { let k = (r[i] - (1..i).map(|j| c[j] * r[i - j]).sum::<f64>()) / e; let old = c.clone(); c[i] = k; for j in 1..i { c[j] = old[j] - k * old[i - j]; } e *= 1.0 - k * k; }
        let mut t = s.to_vec();
        for _ in 0..n { let v = (1..=P).map(|j| c[j] * t[t.len() - j]).sum(); t.push(v); }
        t[s.len()..].to_vec()
    };
    let n = b - a + 1;
    if a < P * 2 || y.len() - b <= P * 2 { let (p, q) = (y[a.saturating_sub(1)], y[(b + 1).min(y.len() - 1)]); for i in 0..n { y[a + i] = p + (q - p) * (i + 1) as f64 / (n + 1) as f64; } return; }
    let l = run(&y[a.saturating_sub(len)..a], n);
    let rs: Vec<f64> = y[b + 1..(b + 1 + len).min(y.len())].iter().rev().copied().collect();
    let r = run(&rs, n);
    for i in 0..n { let w = 0.5 - 0.5 * (PI * (i + 1) as f64 / (n + 1) as f64).cos(); y[a + i] = l[i] * (1.0 - w) + r[n - 1 - i] * w; }
}

/// Signal to noise of a cleaned sound against the clean one, dB.
pub fn likeness(clean: &[f64], other: &[f64]) -> f64 { let e: f64 = clean.iter().zip(other).map(|(a, b)| (a - b) * (a - b)).sum(); let s: f64 = clean.iter().map(|a| a * a).sum(); 0.5 * db(s / e.max(1e-20)) }

#[cfg(test)]
mod tests {
    use super::*;
    const R: f64 = 48000.0;
    /// Something like speech: gliding harmonics in syllables with gaps.
    fn talk(s: f64) -> Vec<f64> { let mut ph = 0.0; (0..(s * R) as usize).map(|i| { let t = i as f64 / R; let f = 130.0 + 30.0 * (t * 2.1).sin(); ph += 2.0 * PI * f / R; let e = (PI * 3.0 * t).sin().max(0.0).powf(0.6) * if (t * 0.7).fract() < 0.8 { 1.0 } else { 0.0 }; (1..=20).map(|k| (ph * f64::from(k)).sin() / f64::from(k) * (1.0 + (t * 5.0 + f64::from(k)).sin())).sum::<f64>() * 0.08 * e }).collect() }
    fn noise(n: usize) -> Vec<f64> { let mut s = 7u32; let mut r = || { s = s.wrapping_mul(1664525).wrapping_add(1013904223); f64::from(s) / f64::from(u32::MAX) * 2.0 - 1.0 }; (0..n).map(|_| (r() + r() + r()) * 0.012).collect() }
    #[test]
    fn hiss_goes_and_speech_stays() {
        let c = talk(6.0);
        let n = noise(c.len());
        let x: Vec<f64> = c.iter().zip(&n).map(|(a, b)| a + b).collect();
        let (y, note) = denoise(&vec![x.clone()], R, 18.0);
        let (a, b) = (likeness(&c, &x), likeness(&c, &y[0]));
        assert!(b > a + 5.0, "{a:.1} -> {b:.1} dB {note}");
        // In the gaps, where only noise is, it is far quieter.
        let quiet = |s: &[f64]| { let v: Vec<f64> = (0..s.len()).filter(|i| { let f = (*i as f64 / R * 0.7).fract(); f > 0.86 && f < 0.97 }).map(|i| s[i] * s[i]).collect(); 0.5 * db(v.iter().sum::<f64>() / v.len() as f64) };
        assert!(quiet(&x) - quiet(&y[0]) > 12.0, "{} {}", quiet(&x), quiet(&y[0]));
        // Without noise nothing is lost.
        let (y, _) = denoise(&vec![c.clone()], R, 18.0);
        assert!(likeness(&c, &y[0]) > 20.0, "{}", likeness(&c, &y[0]));
    }
    #[test]
    fn hum_goes_even_when_mains_drift() {
        let c = talk(6.0);
        let x: Vec<f64> = c.iter().enumerate().map(|(i, v)| { let p = 2.0 * PI * 50.03 * i as f64 / R; v + 0.05 * p.sin() + 0.03 * (3.0 * p + 1.0).sin() + 0.015 * (5.0 * p).sin() }).collect();
        let (y, note) = dehum(&vec![x.clone()], R, None);
        assert!((note["mains_hz"].as_f64().unwrap() - 50.03).abs() < 0.021, "{note}");
        assert!(likeness(&c, &y[0]) > likeness(&c, &x) + 12.0, "{} {} {note}", likeness(&c, &x), likeness(&c, &y[0]));
        let (_, note) = dehum(&vec![c], R, None);
        assert!(note["note"].is_string(), "false hum {note}");
    }
    #[test]
    fn clicks_are_filled_in() {
        let c = talk(3.0);
        let mut x = c.clone();
        for k in 1..12 { let i = k * 11003; for (j, a) in [0.7, -0.6, 0.3, -0.1].iter().enumerate() { x[i + j] += a; } }
        let (y, note) = declick(&vec![x.clone()], R);
        assert!(note["clicks"].as_u64().unwrap() >= 11 && note["clicks"].as_u64().unwrap() < 16, "{note}");
        assert!(likeness(&c, &y[0]) > likeness(&c, &x) + 15.0, "{} {}", likeness(&c, &x), likeness(&c, &y[0]));
    }
}
