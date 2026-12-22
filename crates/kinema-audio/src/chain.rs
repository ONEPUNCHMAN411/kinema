//! The mixing chain: what an engineer puts on a channel strip, as a list of steps in JSON.
//!
//!   [{"op": "low_cut", "hz": 80}, {"op": "de_ess"}, {"op": "compress", "above": -22, "ratio": 3},
//!    {"op": "bell", "hz": 3000, "db": 2}, {"op": "saturate", "drive": 4}, {"op": "limit", "peak": -1}]
//!
//! Sound is kept channel by channel in f64. Every step says what it did in numbers, because an agent
//! cannot hear whether a compressor is working.

use crate::{AudioError, SampleFormat, Wav};
use serde::Deserialize;
use serde_json::{json, Value};
use std::f64::consts::{FRAC_1_SQRT_2, PI};

pub type Planes = Vec<Vec<f64>>;

pub fn planes(w: &Wav) -> Planes { let c = w.channels.max(1) as usize; (0..c).map(|k| w.samples.iter().skip(k).step_by(c).map(|v| f64::from(*v)).collect()).collect() }
pub fn wav(p: &Planes, rate: f64) -> Wav {
    let n = p.iter().map(Vec::len).min().unwrap_or(0);
    let mut samples = Vec::with_capacity(n * p.len());
    for i in 0..n { for c in p { samples.push(c[i] as f32); } }
    Wav { sample_rate: rate as u32, channels: p.len() as u16, bits: 32, format: SampleFormat::Float, samples }
}
pub fn db(v: f64) -> f64 { 20.0 * v.max(1e-12).log10() }
pub fn gain(d: f64) -> f64 { 10f64.powf(d / 20.0) }
fn r2(v: f64) -> f64 { (v * 100.0).round() / 100.0 }

/// A second-order filter (the audio EQ cookbook), direct form 2 transposed.
#[derive(Clone, Copy, Debug)]
pub struct Biquad { b: [f64; 3], a: [f64; 2], z: [f64; 2] }
impl Biquad {
    fn of(b: [f64; 3], a: [f64; 3]) -> Self { Biquad { b: b.map(|v| v / a[0]), a: [a[1] / a[0], a[2] / a[0]], z: [0.0; 2] } }
    fn at(rate: f64, hz: f64, q: f64) -> (f64, f64) { let w = 2.0 * PI * hz.clamp(1.0, rate * 0.499) / rate; (w.cos(), w.sin() / (2.0 * q.max(0.05))) }
    pub fn low_pass(rate: f64, hz: f64, q: f64) -> Self { let (c, a) = Self::at(rate, hz, q); Self::of([(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0], [1.0 + a, -2.0 * c, 1.0 - a]) }
    pub fn high_pass(rate: f64, hz: f64, q: f64) -> Self { let (c, a) = Self::at(rate, hz, q); Self::of([(1.0 + c) / 2.0, -1.0 - c, (1.0 + c) / 2.0], [1.0 + a, -2.0 * c, 1.0 - a]) }
    pub fn band_pass(rate: f64, hz: f64, q: f64) -> Self { let (c, a) = Self::at(rate, hz, q); Self::of([a, 0.0, -a], [1.0 + a, -2.0 * c, 1.0 - a]) }
    pub fn notch(rate: f64, hz: f64, q: f64) -> Self { let (c, a) = Self::at(rate, hz, q); Self::of([1.0, -2.0 * c, 1.0], [1.0 + a, -2.0 * c, 1.0 - a]) }
    pub fn all_pass(rate: f64, hz: f64, q: f64) -> Self { let (c, a) = Self::at(rate, hz, q); Self::of([1.0 - a, -2.0 * c, 1.0 + a], [1.0 + a, -2.0 * c, 1.0 - a]) }
    pub fn bell(rate: f64, hz: f64, d: f64, q: f64) -> Self { let (c, a) = Self::at(rate, hz, q); let g = 10f64.powf(d / 40.0); Self::of([1.0 + a * g, -2.0 * c, 1.0 - a * g], [1.0 + a / g, -2.0 * c, 1.0 - a / g]) }
    pub fn shelf(rate: f64, hz: f64, d: f64, q: f64, high: bool) -> Self {
        let (c, a) = Self::at(rate, hz, q);
        let g = 10f64.powf(d / 40.0);
        let (s, k) = (if high { -1.0 } else { 1.0 }, 2.0 * g.sqrt() * a);
        Self::of([g * ((g + 1.0) - s * (g - 1.0) * c + k), s * 2.0 * g * ((g - 1.0) - s * (g + 1.0) * c), g * ((g + 1.0) - s * (g - 1.0) * c - k)], [(g + 1.0) + s * (g - 1.0) * c + k, -s * 2.0 * ((g - 1.0) + s * (g + 1.0) * c), (g + 1.0) + s * (g - 1.0) * c - k])
    }
    #[inline(always)]
    pub fn next(&mut self, x: f64) -> f64 { let y = self.b[0] * x + self.z[0]; self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1]; self.z[1] = self.b[2] * x - self.a[1] * y; y }
    pub fn run(mut self, x: &mut [f64]) { for v in x { *v = self.next(*v); } }
    /// Gain in dB at a frequency, worked out from the filter itself.
    pub fn response(&self, rate: f64, hz: f64) -> f64 {
        let w = 2.0 * PI * hz / rate;
        let e = |k: &[f64]| { let (r, i) = k.iter().enumerate().fold((0.0, 0.0), |(r, i), (n, v)| (r + v * (n as f64 * w).cos(), i - v * (n as f64 * w).sin())); r.hypot(i) };
        db(e(&self.b) / e(&[1.0, self.a[0], self.a[1]]))
    }
}
/// Butterworth stages for a slope of 12 dB an octave each two orders.
fn cut(x: &mut [f64], rate: f64, hz: f64, slope: u32, low: bool) {
    let n = (slope / 6).max(2) as usize;
    let n = n + n % 2;
    for k in 0..n / 2 { let q = 1.0 / (2.0 * ((2 * k + 1) as f64 * PI / (2 * n) as f64).cos()); if low { Biquad::high_pass(rate, hz, q) } else { Biquad::low_pass(rate, hz, q) }.run(x); }
}
/// Split at a frequency so that the two parts add up to the whole again (Linkwitz-Riley, 24 dB an octave).
pub fn split(x: &[f64], rate: f64, hz: f64) -> (Vec<f64>, Vec<f64>) {
    let (mut l, mut h) = (x.to_vec(), x.to_vec());
    for _ in 0..2 { Biquad::low_pass(rate, hz, FRAC_1_SQRT_2).run(&mut l); Biquad::high_pass(rate, hz, FRAC_1_SQRT_2).run(&mut h); }
    (l, h)
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Compress {
    /// Level in dB where it starts to work.
    #[serde(default = "m20")] pub above: f64,
    /// How many dB in for one dB out.
    #[serde(default = "three")] pub ratio: f64,
    /// Milliseconds to clamp down and to let go.
    #[serde(default = "ten")] pub attack: f64, #[serde(default = "hundred")] pub release: f64,
    /// Width of the soft corner, dB.
    #[serde(default = "six")] pub knee: f64,
    /// dB added after. Left out: as much as it takes away on average while it works.
    #[serde(default)] pub makeup: Option<f64>,
    /// The detector does not hear below this, so a kick does not pump the voice.
    #[serde(default)] pub deaf_below: f64,
    /// 1 all squeezed, 0.5 half the dry sound stays (parallel compression).
    #[serde(default = "one")] pub mix: f64,
}
fn m20() -> f64 { -20.0 } fn three() -> f64 { 3.0 } fn ten() -> f64 { 10.0 } fn hundred() -> f64 { 100.0 } fn six() -> f64 { 6.0 } fn one() -> f64 { 1.0 }
impl Default for Compress { fn default() -> Self { serde_json::from_str("{}").expect("defaults") } }

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// Remove rumble below / fizz above. `slope` in dB an octave.
    LowCut { hz: f64, #[serde(default = "s12")] slope: u32 },
    HighCut { hz: f64, #[serde(default = "s12")] slope: u32 },
    LowShelf { hz: f64, db: f64, #[serde(default = "flat")] q: f64 },
    HighShelf { hz: f64, db: f64, #[serde(default = "flat")] q: f64 },
    Bell { hz: f64, db: f64, #[serde(default = "one")] q: f64 },
    Notch { hz: f64, #[serde(default = "thirty")] q: f64 },
    Compress(Compress),
    /// Bands from low to high, `at`: the frequencies between them.
    Multiband { at: Vec<f64>, bands: Vec<Compress> },
    /// Turns down s and sh sounds only while they stick out. `hz` left out: found from the recording.
    DeEss { #[serde(default)] hz: Option<f64>, #[serde(default = "six")] most: f64 },
    /// Warmth: `drive` in dB; `even` adds the softer even harmonics of a tube, 0 gives those of tape.
    Saturate { #[serde(default = "six")] drive: f64, #[serde(default = "fifth")] even: f64, #[serde(default = "one")] mix: f64 },
    /// Below `below` dB it closes by up to `most` dB.
    Gate { below: f64, #[serde(default = "twelve")] most: f64, #[serde(default = "hundred")] release: f64 },
    /// 0 mono, 1 as it is, up to 2 wider. Below `mono_below` it stays in the middle.
    Width { amount: f64, #[serde(default = "onetwenty")] mono_below: f64 },
    Gain { db: f64 },
    /// Bring the whole to a loudness.
    Loudness { lufs: f64 },
    Limit { #[serde(default = "mone")] peak: f64 },
    /// Convolution with a recorded or computed room: see `room` and `convolve`.
    Reverb { ir: String, #[serde(default = "fifth")] wet: f64, #[serde(default)] before: f64 },
    /// Steady hiss and hum out. `amount` is the most it takes away, dB.
    Denoise { #[serde(default = "twelve")] amount: f64 },
    Dehum { #[serde(default)] hz: Option<f64> },
    Declick {},
    /// A named chain: voice, radio, telephone, next_room, underwater, bus, impact.
    Preset { name: String },
}
fn s12() -> u32 { 12 } fn flat() -> f64 { FRAC_1_SQRT_2 } fn thirty() -> f64 { 30.0 } fn fifth() -> f64 { 0.2 } fn twelve() -> f64 { 12.0 } fn onetwenty() -> f64 { 120.0 } fn mone() -> f64 { -1.0 }

/// Ready-made chains, open to reading and changing: `kin audio chain --show <name>`.
pub fn preset(name: &str) -> Option<Value> {
    Some(match name {
        "voice" => json!([{"op": "low_cut", "hz": 80}, {"op": "bell", "hz": 300, "db": -2, "q": 1}, {"op": "de_ess"}, {"op": "compress", "above": -24, "ratio": 3, "attack": 8, "release": 120, "deaf_below": 120}, {"op": "bell", "hz": 3500, "db": 1.5, "q": 0.8}, {"op": "high_shelf", "hz": 10000, "db": 1.5}]),
        "radio" => json!([{"op": "low_cut", "hz": 180, "slope": 24}, {"op": "high_cut", "hz": 5000, "slope": 24}, {"op": "compress", "above": -30, "ratio": 6, "attack": 2, "release": 60}, {"op": "saturate", "drive": 8, "even": 0.3}, {"op": "bell", "hz": 1800, "db": 3, "q": 0.8}]),
        "telephone" => json!([{"op": "low_cut", "hz": 300, "slope": 36}, {"op": "high_cut", "hz": 3400, "slope": 48}, {"op": "compress", "above": -28, "ratio": 5, "attack": 2, "release": 80}, {"op": "saturate", "drive": 10, "even": 0.1}]),
        "next_room" => json!([{"op": "high_cut", "hz": 420, "slope": 12}, {"op": "bell", "hz": 140, "db": 3, "q": 0.9}, {"op": "width", "amount": 0.3}]),
        "underwater" => json!([{"op": "high_cut", "hz": 480, "slope": 24}, {"op": "bell", "hz": 250, "db": 5, "q": 2}, {"op": "bell", "hz": 90, "db": 3, "q": 1}]),
        "bus" => json!([{"op": "compress", "above": -18, "ratio": 2, "attack": 30, "release": 200, "deaf_below": 90, "knee": 10}, {"op": "saturate", "drive": 2, "even": 0.2, "mix": 0.5}]),
        "impact" => json!([{"op": "low_shelf", "hz": 90, "db": 4}, {"op": "bell", "hz": 350, "db": -3, "q": 0.9}, {"op": "compress", "above": -16, "ratio": 4, "attack": 25, "release": 90}, {"op": "saturate", "drive": 5, "even": 0.3, "mix": 0.6}]),
        _ => return None,
    })
}
pub const PRESETS: [&str; 7] = ["voice", "radio", "telephone", "next_room", "underwater", "bus", "impact"];

pub fn steps(v: &Value) -> Result<Vec<Step>, AudioError> {
    let bad = |m: String| AudioError::new("audio-bad-chain", m, "a chain is a list of steps: [{\"op\": \"low_cut\", \"hz\": 80}, {\"op\": \"compress\", \"above\": -20, \"ratio\": 3}]");
    if let Some(n) = v.as_str() { return steps(&preset(n).ok_or_else(|| bad(format!("there is no chain called \"{n}\": {}", PRESETS.join(", "))))?); }
    let list = v.as_array().ok_or_else(|| bad("the chain is not a list".into()))?;
    let mut out = Vec::new();
    for (i, s) in list.iter().enumerate() {
        match serde_json::from_value::<Step>(s.clone()).map_err(|e| bad(format!("step {}: {e}", i + 1)))? {
            Step::Preset { name } => out.extend(steps(&Value::String(name))?),
            s => out.push(s),
        }
    }
    Ok(out)
}

/// Level over time in dB: jumps up with `attack`, sinks with `release`.
fn squeeze(x: &mut Planes, rate: f64, c: &Compress, key: Option<&[f64]>) -> (f64, f64) {
    let n = x.iter().map(Vec::len).min().unwrap_or(0);
    if n == 0 { return (0.0, 0.0); }
    // All channels turn down together, or the picture of the sound would wander.
    let mut ear: Planes = match key { Some(k) => vec![k.to_vec()], None => x.clone() };
    if c.deaf_below > 0.0 { for e in &mut ear { Biquad::high_pass(rate, c.deaf_below, FRAC_1_SQRT_2).run(e); } }
    let k = |ms: f64| (-1.0 / (ms.max(0.02) * 0.001 * rate)).exp();
    let (up, down, avg) = (k(c.attack), k(c.release), k(5.0));
    let (mut power, mut g) = (0.0f64, 0.0f64);
    let slope = 1.0 - 1.0 / c.ratio.max(1.0);
    let mut cuts = vec![0.0; n];
    for (i, o) in cuts.iter_mut().enumerate() {
        let now = ear.iter().map(|e| e.get(i).map_or(0.0, |v| v * v)).fold(0.0, f64::max);
        power = now + avg * (power - now);
        // Peaks count when they are far above the average, or fast hits would slip through.
        let level = (10.0 * (2.0 * power).max(1e-14).log10()).max(10.0 * now.max(1e-14).log10() - 3.0);
        let over = level - c.above;
        let want = if over <= -c.knee / 2.0 { 0.0 } else if over < c.knee / 2.0 { slope * (over + c.knee / 2.0).powi(2) / (2.0 * c.knee.max(1e-9)) } else { slope * over };
        g = if want > g { want + up * (g - want) } else { want + down * (g - want) };
        *o = g;
    }
    let busy: Vec<f64> = cuts.iter().copied().filter(|v| *v > 0.5).collect();
    let mean = if busy.is_empty() { 0.0 } else { busy.iter().sum::<f64>() / busy.len() as f64 };
    let most = cuts.iter().copied().fold(0.0, f64::max);
    let make = c.makeup.unwrap_or(mean);
    for p in x.iter_mut() { for (v, g) in p.iter_mut().zip(&cuts) { *v = *v * (1.0 - c.mix) + *v * gain(make - g) * c.mix; } }
    (most, mean)
}

/// Loudest place between 4 and 11 kHz in the frames where hiss beats body: where this voice's s sits.
fn find_ess(x: &[f64], rate: f64) -> Option<f64> {
    const N: usize = 2048;
    let w = crate::dsp::hann(N);
    let mut sum = vec![0.0; N / 2];
    let mut all: Vec<(f64, Vec<f64>)> = Vec::new();
    for s in (0..x.len().saturating_sub(N)).step_by(N / 2) {
        let mut re: Vec<f64> = (0..N).map(|i| x[s + i] * w[i]).collect();
        let mut im = vec![0.0; N];
        crate::dsp::fft(&mut re, &mut im);
        let p: Vec<f64> = (0..N / 2).map(|k| re[k] * re[k] + im[k] * im[k]).collect();
        let band = |a: f64, b: f64| p.iter().enumerate().filter(|(k, _)| { let hz = *k as f64 * rate / N as f64; hz >= a && hz < b }).map(|(_, v)| v).sum::<f64>();
        let (hi, lo) = (band(4000.0, 12000.0), band(150.0, 3000.0));
        if hi > 1e-6 * N as f64 && hi > lo { all.push((hi, p)); }
    }
    if all.len() < 2 { return None; }
    for (hi, p) in &all { for (s, v) in sum.iter_mut().zip(p) { *s += v / hi; } }
    let smooth = |k: usize| sum[k.saturating_sub(6)..(k + 7).min(sum.len())].iter().sum::<f64>();
    let (a, b) = ((4000.0 * N as f64 / rate) as usize, ((11000.0 * N as f64 / rate) as usize).min(N / 2 - 1));
    (a..b).max_by(|p, q| smooth(*p).total_cmp(&smooth(*q))).map(|k| k as f64 * rate / N as f64)
}

/// 4 times the samples and back, so new harmonics above hearing do not fold down into it.
struct Over { taps: Vec<f64> }
impl Over {
    const K: usize = 4;
    fn new() -> Self {
        let n = 32 * Self::K;
        let mut taps: Vec<f64> = (0..=n).map(|i| { let t = i as f64 - n as f64 / 2.0; let x = 2.0 * 0.115 * t; let s = if x == 0.0 { 1.0 } else { (PI * x).sin() / (PI * x) }; let p = i as f64 / n as f64; s * (0.42 - 0.5 * (2.0 * PI * p).cos() + 0.08 * (4.0 * PI * p).cos()) }).collect();
        let s: f64 = taps.iter().sum();
        for t in &mut taps { *t /= s; }
        Over { taps }
    }
    fn shape(&self, x: &[f64], f: impl Fn(f64) -> f64) -> Vec<f64> {
        let (k, n) = (Self::K, self.taps.len());
        let mid = n / 2;
        let mut up = vec![0.0; x.len() * k];
        for (i, o) in up.iter_mut().enumerate() {
            // Only every fourth value of the stretched sound is not zero.
            let mut s = 0.0;
            let first = (i + mid) % k;
            let mut t = first;
            while t < n { let j = i + mid; if j >= t { let q = (j - t) / k; if q < x.len() { s += self.taps[t] * x[q]; } } t += k; }
            *o = f(s * k as f64);
        }
        (0..x.len()).map(|i| { let c = i * k + mid; let mut s = 0.0; for (t, h) in self.taps.iter().enumerate() { if c >= t { if let Some(v) = up.get(c - t) { s += h * v; } } } s }).collect()
    }
}

fn rms(x: &Planes) -> f64 { let n: usize = x.iter().map(Vec::len).sum(); (x.iter().flatten().map(|v| v * v).sum::<f64>() / n.max(1) as f64).sqrt() }

pub type Load<'a> = dyn FnMut(&str) -> Result<Wav, AudioError> + 'a;

/// Put a sound through the steps. Gives the sound and what each step did.
pub fn run(mut x: Planes, rate: f64, chain: &[Step], load: &mut Load) -> Result<(Planes, Vec<Value>), AudioError> {
    let mut notes = Vec::new();
    for s in chain {
        let each = |x: &mut Planes, f: Biquad| for c in x { f.run(c); };
        notes.push(match s {
            Step::LowCut { hz, slope } => { for c in &mut x { cut(c, rate, *hz, *slope, true); } json!({"op": "low_cut", "hz": hz}) }
            Step::HighCut { hz, slope } => { for c in &mut x { cut(c, rate, *hz, *slope, false); } json!({"op": "high_cut", "hz": hz}) }
            Step::LowShelf { hz, db, q } => { each(&mut x, Biquad::shelf(rate, *hz, *db, *q, false)); json!({"op": "low_shelf", "hz": hz, "db": db}) }
            Step::HighShelf { hz, db, q } => { each(&mut x, Biquad::shelf(rate, *hz, *db, *q, true)); json!({"op": "high_shelf", "hz": hz, "db": db}) }
            Step::Bell { hz, db, q } => { each(&mut x, Biquad::bell(rate, *hz, *db, *q)); json!({"op": "bell", "hz": hz, "db": db}) }
            Step::Notch { hz, q } => { each(&mut x, Biquad::notch(rate, *hz, *q)); json!({"op": "notch", "hz": hz}) }
            Step::Compress(c) => { let (most, mean) = squeeze(&mut x, rate, c, None); json!({"op": "compress", "most_db": r2(most), "usual_db": r2(mean), "note": if most < 0.5 { Some("never reached: lower `above`") } else if mean > 12.0 { Some("works very hard: raise `above` or lower `ratio`") } else { None }}) }
            Step::Multiband { at, bands } => {
                if bands.len() != at.len() + 1 || at.windows(2).any(|w| w[1] <= w[0]) { return Err(AudioError::new("audio-bad-chain", format!("multiband has {} frequencies and {} bands", at.len(), bands.len()), "one band more than frequencies, frequencies from low to high")); }
                let mut parts: Vec<Planes> = Vec::new();
                let mut rest = x.clone();
                for (i, hz) in at.iter().enumerate() {
                    let (l, h): (Planes, Planes) = rest.iter().map(|c| split(c, rate, *hz)).unzip();
                    // Lower bands take the same turn of phase as the later splits, or the sum would have holes.
                    let mut l = l;
                    for later in &at[i + 1..] { for c in &mut l { Biquad::all_pass(rate, *later, FRAC_1_SQRT_2).run(c); } }
                    parts.push(l);
                    rest = h;
                }
                parts.push(rest);
                let done: Vec<Value> = parts.iter_mut().zip(bands).map(|(p, b)| { let (most, mean) = squeeze(p, rate, b, None); json!({"most_db": r2(most), "usual_db": r2(mean)}) }).collect();
                for (c, o) in x.iter_mut().enumerate() { for (i, v) in o.iter_mut().enumerate() { *v = parts.iter().map(|p| p[c][i]).sum(); } }
                json!({"op": "multiband", "at": at, "bands": done})
            }
            Step::DeEss { hz, most } => {
                let mid: Vec<f64> = (0..x[0].len()).map(|i| x.iter().map(|c| c[i]).sum::<f64>() / x.len() as f64).collect();
                match hz.or_else(|| find_ess(&mid, rate)) {
                    None => json!({"op": "de_ess", "note": "no s sounds stick out, so nothing was done"}),
                    Some(hz) => {
                        let from = (hz * 0.72).clamp(2500.0, rate * 0.4);
                        let (_, h) = split(&mid, rate, from);
                        let k = |ms: f64| (-1.0 / (ms * 0.001 * rate)).exp();
                        let (fast, slow, long) = (k(1.0), k(40.0), k(300.0));
                        // Hiss against the usual level of the voice, not against the hiss itself.
                        let (mut eh, mut body, mut g, mut deepest) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
                        let start = rms(&vec![mid.clone()]).powi(2);
                        body += start;
                        let cuts: Vec<f64> = (0..mid.len()).map(|i| {
                            let (a, b) = (h[i] * h[i], mid[i] * mid[i]);
                            eh = if a > eh { a + fast * (eh - a) } else { a + slow * (eh - a) };
                            body = b + long * (body - b);
                            let over = 10.0 * (eh.max(1e-14) / body.max(start * 0.05).max(1e-14)).log10() + 7.0;
                            let want = (over * 0.8).clamp(0.0, *most);
                            g = if want > g { want + fast * (g - want) } else { want + slow * (g - want) };
                            deepest = deepest.max(g);
                            g
                        }).collect();
                        for c in &mut x { let (l, h) = split(c, rate, from); for (i, v) in c.iter_mut().enumerate() { *v = l[i] + h[i] * gain(-cuts[i]); } }
                        json!({"op": "de_ess", "hz": hz.round(), "most_db": r2(deepest)})
                    }
                }
            }
            Step::Saturate { drive, even, mix } => {
                let before = rms(&x);
                let (d, bias) = (gain(*drive), even * 0.5);
                let o = Over::new();
                let zero = bias.tanh();
                for c in &mut x { let y = o.shape(c, |v| ((v * d + bias).tanh() - zero) / d); for (v, w) in c.iter_mut().zip(y) { *v = *v * (1.0 - mix) + w * mix; } }
                // An uneven shape shifts the middle line; and it gets quieter: both put right, so only the colour changes.
                for c in &mut x { Biquad::high_pass(rate, 5.0, FRAC_1_SQRT_2).run(c); }
                let g = before / rms(&x).max(1e-12);
                for v in x.iter_mut().flatten() { *v *= g; }
                json!({"op": "saturate", "drive_db": drive, "level_back_db": r2(db(g))})
            }
            Step::Gate { below, most, release } => {
                let k = |ms: f64| (-1.0 / (ms.max(0.02) * 0.001 * rate)).exp();
                let (up, down) = (k(2.0), k(*release));
                let (mut e, mut g) = (0.0f64, *most);
                let mut shut = 0usize;
                let n = x[0].len();
                for i in 0..n {
                    let now = x.iter().map(|c| c[i] * c[i]).fold(0.0, f64::max);
                    e = if now > e { now + up * (e - now) } else { now + k(30.0) * (e - now) };
                    let want = ((below - 10.0 * (2.0 * e).max(1e-14).log10()) * 1.5).clamp(0.0, *most);
                    g = if want < g { want + up * (g - want) } else { want + down * (g - want) };
                    if g > most * 0.5 { shut += 1; }
                    for c in &mut x { c[i] *= gain(-g); }
                }
                json!({"op": "gate", "closed_share": r2(shut as f64 / n.max(1) as f64)})
            }
            Step::Width { amount, mono_below } => {
                if x.len() != 2 { json!({"op": "width", "note": "only for stereo: nothing was done"}) } else {
                    let (mid, mut side): (Vec<f64>, Vec<f64>) = x[0].iter().zip(&x[1]).map(|(l, r)| ((l + r) / 2.0, (l - r) / 2.0 * amount)).unzip();
                    if *mono_below > 0.0 { cut(&mut side, rate, *mono_below, 12, true); }
                    x = vec![mid.iter().zip(&side).map(|(m, s)| m + s).collect(), mid.iter().zip(&side).map(|(m, s)| m - s).collect()];
                    json!({"op": "width", "amount": amount})
                }
            }
            Step::Gain { db } => { let g = gain(*db); for v in x.iter_mut().flatten() { *v *= g; } json!({"op": "gain", "db": db}) }
            Step::Loudness { lufs } => { let w = wav(&x, rate); match crate::integrated_lufs(&w).or_else(|| crate::momentary_lufs(&w)) { Some(now) => { let g = gain(lufs - now); for v in x.iter_mut().flatten() { *v *= g; } json!({"op": "loudness", "was": r2(now), "lufs": lufs}) } None => json!({"op": "loudness", "note": "silent"}) } }
            Step::Limit { peak } => { let (w, d) = crate::master::limit_peaks(&wav(&x, rate), *peak); x = planes(&w); json!({"op": "limit", "most_db": r2(d.abs())}) }
            Step::Reverb { ir, wet, before } => {
                let r = crate::import::to_rate(&load(ir)?, rate as u32);
                let r = planes(&r);
                let shift = (before * 0.001 * rate) as usize;
                let back = crate::convolve::through(&x, &r);
                let n = back[0].len() + shift;
                let mut out: Planes = (0..back.len()).map(|c| { let d = &x[c.min(x.len() - 1)]; (0..n).map(|i| d.get(i).copied().unwrap_or(0.0)).collect() }).collect();
                for (o, b) in out.iter_mut().zip(&back) { for (i, v) in b.iter().enumerate() { o[i + shift] += v * wet; } }
                x = out;
                json!({"op": "reverb", "ir": ir, "wet": wet, "tail_s": r2(r[0].len() as f64 / rate)})
            }
            Step::Denoise { amount } => { let (y, n) = crate::clean::denoise(&x, rate, *amount); x = y; n }
            Step::Dehum { hz } => { let (y, n) = crate::clean::dehum(&x, rate, *hz); x = y; n }
            Step::Declick {} => { let (y, n) = crate::clean::declick(&x, rate); x = y; n }
            Step::Preset { .. } => Value::Null,
        });
    }
    Ok((x, notes))
}

#[cfg(test)]
mod tests {
    use super::*;
    const R: f64 = 48000.0;
    fn tone(hz: f64, level: f64, s: f64) -> Vec<f64> { (0..(s * R) as usize).map(|i| level * (2.0 * PI * hz * i as f64 / R).sin()).collect() }
    fn level(x: &[f64]) -> f64 { let t = &x[x.len() / 2..]; db((t.iter().map(|v| v * v).sum::<f64>() / t.len() as f64).sqrt() * 2f64.sqrt()) }
    fn go(x: Planes, c: Value) -> (Planes, Vec<Value>) { run(x, R, &steps(&c).unwrap(), &mut |_| unreachable!()).unwrap() }
    /// How strong one frequency is, dB.
    fn at(x: &[f64], hz: f64) -> f64 { let t = &x[x.len() / 2..x.len() / 2 + 19200]; let (mut a, mut b) = (0.0, 0.0); for (i, v) in t.iter().enumerate() { let p = 2.0 * PI * hz * i as f64 / R; a += v * p.cos(); b += v * p.sin(); } db(a.hypot(b) * 2.0 / t.len() as f64) }

    #[test]
    fn filters_do_what_they_say_at_their_frequency() {
        for (s, hz, want) in [(json!({"op": "bell", "hz": 1000, "db": 6}), 1000.0, 6.0), (json!({"op": "low_shelf", "hz": 200, "db": -8}), 20.0, -8.0), (json!({"op": "high_shelf", "hz": 4000, "db": 5}), 19000.0, 5.0), (json!({"op": "low_cut", "hz": 100, "slope": 24}), 50.0, -24.1), (json!({"op": "high_cut", "hz": 1000, "slope": 12}), 1000.0, -3.0), (json!({"op": "low_shelf", "hz": 200, "db": -8}), 5000.0, 0.0)] {
            let (y, _) = go(vec![tone(hz, 0.1, 1.0)], json!([s]));
            let got = level(&y[0]) + 20.0;
            assert!((got - want).abs() < 0.25, "{s}: {got:.2} dB, wanted {want}");
        }
        let b = Biquad::bell(R, 1000.0, 6.0, 1.0);
        assert!((b.response(R, 1000.0) - 6.0).abs() < 1e-9 && b.response(R, 30.0).abs() < 0.05);
    }
    #[test]
    fn a_compressor_follows_its_ratio() {
        // 10 dB over the corner at 4 to 1 leaves 2.5: 7.5 dB less.
        let c = json!([{"op": "compress", "above": -20, "ratio": 4, "makeup": 0, "knee": 0}]);
        let (y, n) = go(vec![tone(1000.0, gain(-10.0), 1.0)], c.clone());
        assert!((level(&y[0]) + 17.5).abs() < 0.4, "{}", level(&y[0]));
        assert!((n[0]["most_db"].as_f64().unwrap() - 7.5).abs() < 0.6, "{n:?}");
        let (y, n) = go(vec![tone(1000.0, gain(-30.0), 1.0)], c);
        assert!((level(&y[0]) + 30.0).abs() < 0.01 && n[0]["note"].is_string());
    }
    #[test]
    fn bands_add_up_to_the_whole() {
        let c = json!([{"op": "multiband", "at": [150, 1200, 6000], "bands": [{"above": 0}, {"above": 0}, {"above": 0}, {"above": 0}]}]);
        for hz in [60.0, 150.0, 400.0, 1200.0, 3000.0, 6000.0, 12000.0] { let (y, _) = go(vec![tone(hz, 0.1, 1.0)], c.clone()); assert!((level(&y[0]) + 20.0).abs() < 0.1, "{hz}: {}", level(&y[0]) + 20.0); }
        // Only the loud band is turned down.
        let both: Vec<f64> = tone(60.0, 0.5, 1.0).iter().zip(tone(3000.0, 0.05, 1.0)).map(|(a, b)| a + b).collect();
        let (y, _) = go(vec![both], json!([{"op": "multiband", "at": [400], "bands": [{"above": -26, "ratio": 10, "makeup": 0, "knee": 0}, {"above": 0}]}]));
        assert!(at(&y[0], 60.0) < -20.0 && (at(&y[0], 3000.0) + 26.0).abs() < 0.3, "{} {}", at(&y[0], 60.0), at(&y[0], 3000.0));
    }
    #[test]
    fn warmth_adds_harmonics_and_no_false_notes() {
        let (y, _) = go(vec![tone(7000.0, 0.5, 1.0)], json!([{"op": "saturate", "drive": 9, "even": 0}]));
        assert!(at(&y[0], 21000.0) > -45.0, "third harmonic {}", at(&y[0], 21000.0));
        // The fifth, 35 kHz, would fold down to 13 kHz.
        assert!(at(&y[0], 13000.0) < -75.0, "folded {}", at(&y[0], 13000.0));
        let (y, _) = go(vec![tone(1000.0, 0.5, 1.0)], json!([{"op": "saturate", "drive": 9, "even": 0.6}]));
        assert!(at(&y[0], 2000.0) > -40.0 && (rms(&y) - rms(&vec![tone(1000.0, 0.5, 1.0)])).abs() < 0.01);
    }
    #[test]
    fn the_de_esser_only_touches_s() {
        let mut seed = 1u32;
        let mut noise = || { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); f64::from(seed) / f64::from(u32::MAX) * 2.0 - 1.0 };
        let mut hiss: Vec<f64> = (0..R as usize * 2).map(|_| noise()).collect();
        Biquad::band_pass(R, 7000.0, 1.5).run(&mut hiss);
        let voice = tone(220.0, 0.2, 2.0);
        // An s in every second quarter second.
        let on = |i: usize| (i / 12000) % 2 == 1;
        let x: Vec<f64> = voice.iter().zip(&hiss).enumerate().map(|(i, (v, h))| if on(i) { h * 0.6 } else { *v }).collect();
        let (y, n) = go(vec![x.clone()], json!([{"op": "de_ess"}]));
        assert!((n[0]["hz"].as_f64().unwrap() - 7000.0).abs() < 1500.0, "{n:?}");
        let part = |s: &[f64], want: bool| db((s.iter().enumerate().filter(|(i, _)| on(*i) == want && i % 12000 > 3000).map(|(_, v)| v * v).sum::<f64>() / 36000.0).sqrt());
        assert!(part(&x, true) - part(&y[0], true) > 3.0, "{} {}", part(&x, true), part(&y[0], true));
        assert!((part(&x, false) - part(&y[0], false)).abs() < 0.3);
    }
    #[test]
    fn unknown_steps_are_named() { let e = steps(&json!([{"op": "low_cut", "hz": 80}, {"op": "compres"}])).unwrap_err(); assert!(e.message.contains("step 2"), "{}", e.message); assert!(steps(&json!("voice")).unwrap().len() > 4); for p in PRESETS { steps(&json!(p)).unwrap(); } }
}
