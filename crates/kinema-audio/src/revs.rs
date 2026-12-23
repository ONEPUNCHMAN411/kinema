//! An engine out of one recording: any clip in which a motor revs up or down holds every speed in between.
//! The beat of its cylinders is followed through the clip; then, for the speed the picture asks for, short
//! pieces that ran at that speed are laid over each other, each moved so its beats fall on the beats before.

use crate::chain::Biquad;

pub struct Engine { x: Vec<f64>, rate: f64, /** Beats a second at each step of `hop` samples, 0 where none is heard. */ pub beat: Vec<f64>, hop: usize, level: Vec<f64> }

const LOW: f64 = 18.0;
const HIGH: f64 = 420.0;

impl Engine {
    pub fn new(x: &[f64], rate: f64) -> Engine {
        // The beat sits in the low end; hiss and whine would only mislead.
        let every = ((rate / 3000.0) as usize).max(1);
        let mut low = x.to_vec();
        for _ in 0..2 { Biquad::low_pass(rate, 900.0, 0.7).run(&mut low); }
        let s: Vec<f64> = low.iter().step_by(every).copied().collect();
        let r = rate / every as f64;
        let hop_s = 0.02;
        let n = (0.16 * r) as usize;
        let (a, b) = ((r / HIGH) as usize, (r / LOW) as usize);
        let frames = ((s.len() as f64 / r - 0.16 - 1.0 / LOW).max(0.0) / hop_s) as usize;
        let lags = b - a + 1;
        let score: Vec<Vec<f64>> = kinema_sim::par::map(frames, |f| {
            let at = (f as f64 * hop_s * r) as usize;
            let w = &s[at..];
            let e0: f64 = w[..n].iter().map(|v| v * v).sum();
            (a..=b).map(|l| { if at + l + n > s.len() { return 0.0; } let (mut c, mut e) = (0.0, 0.0); for i in 0..n { c += w[i] * w[i + l]; e += w[i + l] * w[i + l]; } c / (e0 * e).sqrt().max(1e-9) }).collect()
        });
        // The likeliest path through all moments: a motor cannot jump. Of a beat and its half the faster one wins.
        let pitch = |k: usize| (r / (a + k) as f64).ln();
        let mut best: Vec<Vec<f64>> = Vec::with_capacity(frames);
        let mut from: Vec<Vec<u32>> = Vec::with_capacity(frames);
        for f in 0..frames {
            let own = |k: usize| score[f][k] + 0.06 * (pitch(k) - pitch(lags - 1)) / (pitch(0) - pitch(lags - 1));
            if f == 0 { best.push((0..lags).map(own).collect()); from.push(vec![0; lags]); continue; }
            let last = &best[f - 1];
            let row: Vec<(f64, u32)> = (0..lags).map(|k| {
                let reach = ((a + k) as f64 * 0.12) as usize + 1;
                let mut m = (f64::MIN, 0u32);
                for j in k.saturating_sub(reach)..(k + reach + 1).min(lags) { let v = last[j] - 14.0 * (pitch(k) - pitch(j)).abs(); if v > m.0 { m = (v, j as u32); } }
                (m.0 + own(k), m.1)
            }).collect();
            best.push(row.iter().map(|v| v.0).collect());
            from.push(row.iter().map(|v| v.1).collect());
        }
        let mut beat = vec![0.0; frames];
        if frames > 0 { let mut k = (0..lags).max_by(|p, q| best[frames - 1][*p].total_cmp(&best[frames - 1][*q])).expect("lags"); for f in (0..frames).rev() { if score[f][k] > 0.35 { beat[f] = r / (a + k) as f64; } k = from[f][k] as usize; } }
        let hop = (hop_s * rate) as usize;
        let level = (0..frames).map(|f| { let c = &x[f * hop..((f + 6) * hop).min(x.len())]; (c.iter().map(|v| v * v).sum::<f64>() / c.len().max(1) as f64).sqrt() }).collect();
        Engine { x: x.to_vec(), rate, beat, hop, level }
    }
    /// Slowest and fastest beat found, away from strays.
    pub fn span(&self) -> Option<(f64, f64)> { let mut b: Vec<f64> = self.beat.iter().copied().filter(|v| *v > 0.0).collect(); if b.len() < 10 { return None; } b.sort_by(f64::total_cmp); Some((b[b.len() / 50], b[b.len() * 49 / 50])) }

    /// Sound of the motor beating `want(t)` times a second, `rate` as the recording.
    pub fn run(&self, n: usize, want: &dyn Fn(f64) -> f64) -> Vec<f64> {
        let mut out = vec![0.0; n + self.rate as usize];
        let step = (0.045 * self.rate) as usize;
        let long = step * 2;
        let usual: f64 = { let mut l: Vec<f64> = self.level.iter().zip(&self.beat).filter(|(_, b)| **b > 0.0).map(|(l, _)| *l).collect(); l.sort_by(f64::total_cmp); l.get(l.len() / 2).copied().unwrap_or(1.0) };
        let read = |p: f64| -> f64 { let i = p.floor(); if i < 1.0 || i as usize + 2 >= self.x.len() { return 0.0; } let f = p - i; let i = i as usize; let (a, b, c, d) = (self.x[i - 1], self.x[i], self.x[i + 1], self.x[i + 2]); b + 0.5 * f * (c - a + f * (2.0 * a - 5.0 * b + 4.0 * c - d + f * (3.0 * (b - c) + d - a))) };
        let mut last = usize::MAX;
        let mut k = 0;
        while k * step < n {
            let at = k * step;
            let w = want((at + step) as f64 / self.rate).clamp(LOW, HIGH);
            // A piece at this speed; if several, the one after the last piece, else not the same again.
            let miss = |f: usize| { let b = self.beat[f]; if b <= 0.0 { return 9.0; } let away = (b / w).ln().abs(); let d = if last == usize::MAX { 0.0 } else if f > last && f <= last + 4 { -0.01 } else if f.abs_diff(last) < 12 { 0.03 } else { 0.0 }; let chance = (crate::containers::splitmix64((k * 7919 + f) as u64) >> 44) as f64 / 1_048_576.0; away + d + 0.025 * chance };
            let Some(f) = (0..self.beat.len()).min_by(|a, b| miss(*a).total_cmp(&miss(*b))) else { break };
            if self.beat[f] <= 0.0 { break; }
            last = f;
            let speed = (w / self.beat[f]).clamp(0.5, 2.0);
            let from = (f * self.hop) as f64;
            // Slide by up to one beat to where it fits what is already there.
            let period = self.rate / self.beat[f];
            let mut best = (f64::MIN, 0.0);
            if k > 0 { let m = step.min(3000); let mut s = 0.0; while s < period { let mut c = 0.0; let mut i = 0; while i < m { c += out[at + i] * read(from + s + i as f64 * speed); i += 7; } if c > best.0 { best = (c, s); } s += 8.0; } }
            let g = (usual / self.level[f].max(usual * 0.05)).powf(0.65);
            for i in 0..long { let e = ((i as f64 + 0.5) / long as f64 * std::f64::consts::PI).sin().powi(2); if let Some(o) = out.get_mut(at + i) { *o += read(from + best.1 + i as f64 * speed) * e * g; } }
            k += 1;
        }
        out.truncate(n);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const R: f64 = 48000.0;
    /// A motor: uneven thumps with noise, sweeping from 30 to 160 beats a second and back.
    fn sweep() -> Vec<f64> {
        let mut ph = 0.0;
        let mut s = 9u32;
        (0..(12.0 * R) as usize).map(|i| { let t = i as f64 / R; let f = 30.0 + 130.0 * (std::f64::consts::PI * t / 12.0).sin().powi(2); ph += f / R; s = s.wrapping_mul(1664525).wrapping_add(1013904223); let p = ph.fract(); let thump = (-p * 9.0).exp() * (p * 40.0).sin() * (1.0 + 0.25 * f64::from((ph as u32).is_multiple_of(4))); 0.4 * thump + 0.03 * (f64::from(s) / f64::from(u32::MAX) - 0.5) }).collect()
    }
    #[test]
    fn follows_and_plays_any_speed() {
        let e = Engine::new(&sweep(), R);
        let (a, b) = e.span().unwrap();
        assert!((a - 30.0).abs() < 3.0 && (b - 160.0).abs() < 5.0, "{a} {b}");
        let off = e.beat.iter().enumerate().filter(|(i, b)| { let t = (*i as f64 * 0.02) + 0.1; let f = 30.0 + 130.0 * (std::f64::consts::PI * t / 12.0).sin().powi(2); (**b / f - 1.0).abs() > 0.06 }).count();
        assert!(off < e.beat.len() / 20, "{off} of {}", e.beat.len());
        // Ask for a speed curve of our own and measure what comes out.
        let y = e.run((6.0 * R) as usize, &|t| 50.0 + 15.0 * t);
        let g = Engine::new(&y, R);
        for t in [1.0, 2.5, 4.0, 5.0] { let b = g.beat[(t / 0.02) as usize]; let w = 50.0 + 15.0 * (t + 0.09); assert!((b / w - 1.0).abs() < 0.05, "at {t}: {b} wanted {w}"); }
        // No holes.
        let p: Vec<f64> = y[4800..y.len() - 9600].chunks(2400).map(|c| c.iter().map(|v| v * v).sum::<f64>()).collect();
        let (lo, hi) = (p.iter().copied().fold(f64::MAX, f64::min), p.iter().copied().fold(0.0, f64::max));
        assert!(hi / lo < 12.0, "{}", hi / lo);
    }
}
