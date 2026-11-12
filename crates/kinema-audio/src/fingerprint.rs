//! Sound fingerprints, role fitness, comparison and spectrogram images.
//!
//! A fingerprint is a set of numbers measured from one sound. A role spec then decides
//! whether those numbers suit a job in a cut. `compare` puts two sounds side by side,
//! loudness-matched and onset-aligned, and says which fits better and why. Everything is
//! deterministic: the same samples give the same numbers and the same PNG bytes.

use crate::dsp::{bin_hz, magnitude_spectrum};
use crate::{integrated_lufs, Wav};
use serde_json::{json, Value};

/// STFT frame length and hop, in samples. Each frame is Hann-windowed by `magnitude_spectrum`.
const N: usize = 2048;
const HOP: usize = 512;
/// Frames whose RMS is below this (-100 dBFS) count as silence.
const SILENT_RMS: f64 = 1e-5;
/// Power is floored here before any logarithm, so empty bins never give -inf.
const POWER_FLOOR: f64 = 1e-20;
/// Mean spectral flatness of white noise, exp(-gamma), about 0.5615.
const WHITE_NOISE_FLATNESS: f64 = 0.5615;
/// A frame counts as tonal for glide tracking when its flatness is below this.
const TONAL_FRAME_FLATNESS: f64 = 0.2;
/// Lowest frequency used for peak tracking and the slope fit.
const MIN_HZ: f64 = 40.0;
/// Reads one fingerprint axis.
type AxisGetter = fn(&Fingerprint) -> Option<f64>;

/// Relative difference under which two axis values count as the same (5%).
const SAME_WITHIN: f64 = 0.05;
/// Beat length used by `fitness` and `compare` when none is given.
const DEFAULT_BEAT_MS: f64 = 500.0;
/// Spectrogram frequency range and level range. A unit sine reads 0 dB.
const SPEC_FMIN_HZ: f64 = 20.0;
const SPEC_FMAX_HZ: f64 = 20_000.0;
const SPEC_DB_MIN: f64 = -100.0;
const SPEC_DB_MAX: f64 = 0.0;

/// Numbers measured from one sound. A field is `None` when the sound cannot support it
/// (silence, too short, not tonal, mono). Nothing is filled in with a made-up default.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Fingerprint {
    /// Length in seconds.
    pub duration: f64,
    /// Time in ms from the 10% point to the 90% point of the envelope's first peak. The
    /// envelope is a 1 ms RMS. The "first peak" is the first frame at the envelope maximum.
    pub attack_ms: Option<f64>,
    /// Time in ms from the start until the envelope first reaches 10% of its peak: the
    /// silence (or near silence) before the sound begins.
    pub lead_in_ms: Option<f64>,
    /// Time in ms from the 10% point to the envelope peak: how long the sound builds.
    pub build_ms: Option<f64>,
    /// Time in ms from the envelope peak until it first falls 30 dB below the peak. If it
    /// never does, this is the time to the end of the sound, which is a lower bound.
    pub tail_ms: Option<f64>,
    /// Frame-energy-weighted mean of each frame's spectral centroid, in Hz.
    pub centroid_hz: Option<f64>,
    /// Least-squares slope of the average power spectrum, in dB per octave. The spectrum is
    /// sampled in 1/6-octave bands from 40 Hz up to 20 kHz or Nyquist.
    pub slope_db_per_oct: Option<f64>,
    /// Share of total energy below 250 Hz.
    pub low_energy_frac: Option<f64>,
    /// Share of total energy from 1 kHz up to, not including, 4 kHz.
    pub mid_energy_frac: Option<f64>,
    /// Share of total energy at or above 4 kHz.
    pub high_energy_frac: Option<f64>,
    /// 1 = a pure tone, 0 = white noise, in 0..1. It is `1 - F / 0.5615`, clamped, where F
    /// is the spectral flatness (geometric mean over arithmetic mean of the power spectrum)
    /// averaged over frames. 0.5615 is the flatness of white noise, so noise reads near 0.
    pub tonal_vs_noise: Option<f64>,
    /// Slope of the dominant frequency over time, in Hz per second. Positive means the pitch
    /// rises. `None` when the sound is not tonal (`tonal_vs_noise` under 0.5) or fewer than
    /// three tonal frames can be tracked.
    pub glide_hz_per_s: Option<f64>,
    /// Reverberation time in seconds, from a Schroeder backward integral of the envelope
    /// fitted between -5 and -25 dB, extrapolated to -60 dB. `None` unless the envelope
    /// falls at least 20 dB after its peak.
    pub rt60_s: Option<f64>,
    /// Stereo width from the left/right correlation r: `(1 - r) / 2`. 0 is mono-identical,
    /// 0.5 is uncorrelated, 1 is anti-phase. Uses the first two channels. `None` for mono.
    pub width: Option<f64>,
    /// BS.1770-4 integrated loudness in LUFS. `None` under 400 ms or when gated out.
    pub lufs: Option<f64>,
    /// 0..1 score for how well the sound loops. It is the mean of two scores over the first
    /// and last 50 ms (capped at 2048 samples). The level score is 1 when the two RMS levels
    /// match and 0 at 6 dB apart or more. The spectral score is the cosine similarity of the
    /// two magnitude spectra. `None` for sounds shorter than 100 ms or silent at both ends.
    pub loopability: Option<f64>,
}

impl Fingerprint {
    pub fn to_json(&self) -> Value {
        json!({
            "duration": round(self.duration, 4),
            "attack_ms": num(self.attack_ms),
            "lead_in_ms": num(self.lead_in_ms),
            "build_ms": num(self.build_ms),
            "tail_ms": num(self.tail_ms),
            "centroid_hz": num(self.centroid_hz),
            "slope_db_per_oct": num(self.slope_db_per_oct),
            "low_energy_frac": num(self.low_energy_frac),
            "mid_energy_frac": num(self.mid_energy_frac),
            "high_energy_frac": num(self.high_energy_frac),
            "tonal_vs_noise": num(self.tonal_vs_noise),
            "glide_hz_per_s": num(self.glide_hz_per_s),
            "rt60_s": num(self.rt60_s),
            "width": num(self.width),
            "lufs": num(self.lufs),
            "loopability": num(self.loopability),
        })
    }
}

/// Measure every fingerprint axis of a sound.
pub fn fingerprint(wav: &Wav) -> Fingerprint {
    let rate = wav.sample_rate as f64;
    let x = mono(wav);
    let mut fp = Fingerprint {
        duration: wav.duration(),
        lufs: integrated_lufs(wav),
        width: stereo_width(wav),
        ..Fingerprint::default()
    };
    time_domain(&x, rate, &mut fp);
    spectral(&x, rate, &mut fp);
    fp.loopability = loopability(&x, rate);
    fp
}

/// A job a sound has to do in a cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Riser,
    Impact,
    Transition,
    Bed,
}

impl Role {
    pub fn parse(s: &str) -> Option<Role> {
        match s.trim().to_ascii_lowercase().as_str() {
            "riser" => Some(Role::Riser),
            "impact" => Some(Role::Impact),
            "transition" => Some(Role::Transition),
            "bed" => Some(Role::Bed),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Role::Riser => "riser",
            Role::Impact => "impact",
            Role::Transition => "transition",
            Role::Bed => "bed",
        }
    }
}

/// Fitness of a fingerprint for a role, using a 500 ms beat.
pub fn fitness(fp: &Fingerprint, role: Role) -> Value {
    fitness_with_beat(fp, role, DEFAULT_BEAT_MS)
}

/// Fitness of a fingerprint for a role. `beat_ms` sets the "tail inside a beat" limit for
/// impacts.
///
/// Riser: upward glide (`glide_hz_per_s > 0`), and `tail_ms <= build_ms`. The tail is how
/// long the sound rings after its peak, and the build is how long it takes to rise from
/// 10% of its peak to the peak. A riser should not ring out for longer than it built.
/// Impact: `attack_ms < 10`, and `tail_ms <= beat_ms`.
/// Transition: `tonal_vs_noise < 0.4` (noise-dominant), and centroid from 500 to 4000 Hz.
/// Bed: `loopability >= 0.7`, and the 1 to 4 kHz share of energy under 0.35, because that
/// band sits under dialogue.
pub fn fitness_with_beat(fp: &Fingerprint, role: Role, beat_ms: f64) -> Value {
    let reqs = requirements(fp, role, beat_ms);
    let pass = reqs.iter().all(|r| r.pass);
    json!({
        "role": role.name(),
        "pass": pass,
        "requirements": reqs.iter().map(req_json).collect::<Vec<_>>(),
    })
}

/// Put two sounds side by side. `a` is the reference, and `b` is loudness-matched to it
/// (its gain is reported) and onset-aligned. With a role, the sound that fits it better
/// wins. Without one, the result is a tie, with the largest differing axes as the reason.
pub fn compare(a: &Wav, b: &Wav, role: Option<Role>) -> Value {
    let (la, lb) = (integrated_lufs(a), integrated_lufs(b));
    let gain_db = match (la, lb) {
        (Some(x), Some(y)) => Some(x - y),
        _ => None,
    };
    let b_m = match gain_db {
        Some(g) => scaled(b, 10f64.powf(g / 20.0)),
        None => b.clone(),
    };

    // Onset alignment: trim each sound to its own onset and compare the trimmed fingerprints.
    let rate_a = a.sample_rate as f64;
    let rate_b = b.sample_rate as f64;
    let oa = onset_frame(&mono(a), rate_a);
    let ob = onset_frame(&mono(&b_m), rate_b);
    let onset_a_ms = oa.map(|f| f as f64 * 1000.0 / rate_a);
    let onset_b_ms = ob.map(|f| f as f64 * 1000.0 / rate_b);

    let fp_a = fingerprint(a);
    let fp_b = fingerprint(&b_m);
    let aa = fingerprint(&trim_to(a, oa.unwrap_or(0)));
    let ab = fingerprint(&trim_to(&b_m, ob.unwrap_or(0)));

    let axes: [(&str, AxisGetter); 12] = [
        ("attack_ms", |f| f.attack_ms),
        ("tail_ms", |f| f.tail_ms),
        ("centroid_hz", |f| f.centroid_hz),
        ("slope_db_per_oct", |f| f.slope_db_per_oct),
        ("low_energy_frac", |f| f.low_energy_frac),
        ("mid_energy_frac", |f| f.mid_energy_frac),
        ("high_energy_frac", |f| f.high_energy_frac),
        ("tonal_vs_noise", |f| f.tonal_vs_noise),
        ("glide_hz_per_s", |f| f.glide_hz_per_s),
        ("rt60_s", |f| f.rt60_s),
        ("width", |f| f.width),
        ("loopability", |f| f.loopability),
    ];
    let mut entries: Vec<(f64, Value)> = axes
        .iter()
        .filter_map(|(name, get)| axis_entry(name, get(&aa), get(&ab)))
        .collect();
    // Near-duplicate: every aligned, loudness-matched axis is within tolerance.
    let near_dup = entries.is_empty();
    if let Some(e) = axis_entry("lufs", la, lb) {
        entries.push(e);
    }
    entries.sort_by(|p, q| q.0.total_cmp(&p.0));

    let mut traps = Vec::new();
    if let Some(g) = gain_db.filter(|g| g.abs() > 1.0) {
        traps.push(json!({
            "trap": "louder-reads-better",
            "words": format!(
                "the inputs differed by {:.1} LU before matching; both were loudness-matched, so level cannot decide the winner",
                g.abs()
            ),
        }));
    }
    if near_dup {
        traps.push(json!({
            "trap": "near-duplicate",
            "words": "every fingerprint axis is within 5% after loudness matching and onset alignment; these sound alike on every measured axis",
        }));
    }

    let (winner, why, fitness_json) = match role {
        None => (
            "tie",
            format!(
                "no role was given, so no winner is named; the largest differences are {}",
                top_names(&entries)
            ),
            None,
        ),
        Some(r) => {
            let ra = requirements(&fp_a, r, DEFAULT_BEAT_MS);
            let rb = requirements(&fp_b, r, DEFAULT_BEAT_MS);
            let (ma, mb, n) = (met(&ra), met(&rb), ra.len());
            let name = r.name();
            let (winner, why) = match (ma == n, mb == n) {
                (true, false) => (
                    "a",
                    format!(
                        "{name}: a passes every requirement; b fails {}",
                        failing(&rb)
                    ),
                ),
                (false, true) => (
                    "b",
                    format!(
                        "{name}: b passes every requirement; a fails {}",
                        failing(&ra)
                    ),
                ),
                (true, true) => ("tie", format!("{name}: both pass every requirement")),
                (false, false) => {
                    let verdict = match ma.cmp(&mb) {
                        std::cmp::Ordering::Greater => "a",
                        std::cmp::Ordering::Less => "b",
                        std::cmp::Ordering::Equal => "tie",
                    };
                    (
                        verdict,
                        format!(
                            "{name}: neither passes; a meets {ma} of {n} (fails {}), b meets {mb} of {n} (fails {})",
                            failing(&ra),
                            failing(&rb)
                        ),
                    )
                }
            };
            (
                winner,
                why,
                Some(json!({
                    "a": fitness_with_beat(&fp_a, r, DEFAULT_BEAT_MS),
                    "b": fitness_with_beat(&fp_b, r, DEFAULT_BEAT_MS),
                })),
            )
        }
    };

    let note = if a.sample_rate != b.sample_rate {
        "the sample rates differ; frequency axes are compared as measured, without resampling"
    } else {
        ""
    };
    json!({
        "winner": winner,
        "why": why,
        "role": role.map(Role::name),
        "loudness": {
            "a_lufs": num(la),
            "b_lufs": num(lb),
            "b_gain_db": num(gain_db),
            "matched": gain_db.is_some(),
            "note": "b is raised or lowered to a's integrated loudness before any axis is compared; lufs above is the raw value",
        },
        "alignment": {
            "onset_a_ms": num(onset_a_ms),
            "onset_b_ms": num(onset_b_ms),
            "offset_ms": num(onset_a_ms.zip(onset_b_ms).map(|(x, y)| y - x)),
            "note": "each sound is trimmed to its onset; the axes compare the trimmed sounds, while fitness uses the untrimmed lead-in and tail",
        },
        "differences": entries.into_iter().map(|(_, v)| v).collect::<Vec<_>>(),
        "traps": traps,
        "fitness": fitness_json,
        "fingerprints": { "a": fp_a.to_json(), "b": fp_b.to_json() },
        "note": note,
    })
}

/// A PNG of a log-frequency spectrogram: time runs left to right, frequency from 20 Hz at
/// the bottom to 20 kHz (or Nyquist) at the top, with viridis-like colour over -100..0 dB.
/// Ticks are 1 px wide: one per octave on the left edge, one per second on the bottom edge.
/// The output is deterministic. `spectrogram_legend` gives the mapping from pixels to units.
pub fn spectrogram_png(wav: &Wav, width: u32, height: u32) -> Vec<u8> {
    let g = Grid::new(wav, width, height);
    let px = g.render(wav);
    encode_png(&px, g.w, g.h)
}

/// The pixel-to-unit mapping for `spectrogram_png` with the same arguments, and the dB range.
pub fn spectrogram_legend(wav: &Wav, width: u32, height: u32) -> Value {
    let g = Grid::new(wav, width, height);
    let octaves: Vec<Value> = g
        .octave_marks()
        .into_iter()
        .map(|hz| json!({ "hz": hz, "y": g.row_px(hz) }))
        .collect();
    let seconds: Vec<Value> = g
        .second_marks()
        .into_iter()
        .map(|s| json!({ "s": s, "x": g.col_px(s) }))
        .collect();
    json!({
        "width_px": g.w,
        "height_px": g.h,
        "time": {
            "seconds": g.seconds,
            "seconds_per_px": g.seconds / g.w as f64,
            "column_to_seconds": "t = (x + 0.5) / width_px * seconds",
            "seconds_to_column": "x = floor(t / seconds * width_px)",
        },
        "frequency": {
            "scale": "log2, top is high",
            "top_y": 0,
            "bottom_y": g.h - 1,
            "fmin_hz": SPEC_FMIN_HZ,
            "fmax_hz": g.fmax,
            "row_to_hz": "f = fmin * (fmax / fmin) ^ (1 - y / (height_px - 1))",
        },
        "db": {
            "min": SPEC_DB_MIN,
            "max": SPEC_DB_MAX,
            "reference": "a unit-amplitude sine reads 0 dB; Hann window; 2048-sample frames",
            "colour_map": "viridis-like, five stops from dark purple (min) to yellow (max)",
        },
        "ticks": {
            "octaves": octaves,
            "seconds": seconds,
            "style": "1 px wide, 6 px long: octaves on the left edge, seconds on the bottom edge",
        },
    })
}

// ---------------------------------------------------------------------------------------
// Measurement
// ---------------------------------------------------------------------------------------

fn mono(wav: &Wav) -> Vec<f64> {
    let ch = wav.channels.max(1) as usize;
    wav.samples
        .chunks_exact(ch)
        .map(|f| f.iter().map(|&s| s as f64).sum::<f64>() / ch as f64)
        .collect()
}

fn stereo_width(wav: &Wav) -> Option<f64> {
    if wav.channels < 2 {
        return None;
    }
    let ch = wav.channels as usize;
    let (mut lr, mut ll, mut rr) = (0.0f64, 0.0f64, 0.0f64);
    for f in wav.samples.chunks_exact(ch) {
        let (l, r) = (f[0] as f64, f[1] as f64);
        lr += l * r;
        ll += l * l;
        rr += r * r;
    }
    if ll <= 0.0 || rr <= 0.0 {
        return None;
    }
    let r = (lr / (ll * rr).sqrt()).clamp(-1.0, 1.0);
    Some((1.0 - r) / 2.0)
}

/// 1 ms RMS envelope and its block length in samples.
fn envelope(x: &[f64], rate: f64) -> (Vec<f64>, usize) {
    let block = ((rate * 0.001).round() as usize).max(1);
    let env = x
        .chunks(block)
        .map(|c| (c.iter().map(|v| v * v).sum::<f64>() / c.len() as f64).sqrt())
        .collect();
    (env, block)
}

/// Index and value of the first maximum.
fn argmax(v: &[f64]) -> Option<(usize, f64)> {
    let mut best: Option<(usize, f64)> = None;
    for (i, &x) in v.iter().enumerate() {
        let better = match best {
            None => true,
            Some((_, b)) => x > b,
        };
        if better {
            best = Some((i, x));
        }
    }
    best
}

fn time_domain(x: &[f64], rate: f64, fp: &mut Fingerprint) {
    let (env, block) = envelope(x, rate);
    let Some((p, peak)) = argmax(&env) else {
        return;
    };
    if peak <= 0.0 {
        return;
    }
    let ms = block as f64 * 1000.0 / rate;
    let first_at = |frac: f64| env.iter().position(|&e| e >= frac * peak);
    if let (Some(i10), Some(i90)) = (first_at(0.1), first_at(0.9)) {
        fp.attack_ms = Some((i90 - i10) as f64 * ms);
        fp.lead_in_ms = Some(i10 as f64 * ms);
        fp.build_ms = Some(p.saturating_sub(i10) as f64 * ms);
    }
    let floor = peak * 10f64.powf(-30.0 / 20.0);
    let end = (p..env.len())
        .find(|&j| env[j] <= floor)
        .unwrap_or(env.len() - 1);
    fp.tail_ms = Some((end - p) as f64 * ms);
    fp.rt60_s = rt60(&env, p, peak, ms);
}

fn rt60(env: &[f64], p: usize, peak: f64, ms: f64) -> Option<f64> {
    let tail = &env[p..];
    // A sound that never falls 20 dB after its peak has no decay to measure.
    if !tail.iter().any(|&e| e <= peak * 0.1) {
        return None;
    }
    // Schroeder backward integral of the squared envelope.
    let mut edc = vec![0.0f64; tail.len()];
    let mut acc = 0.0f64;
    for (slot, &e) in edc.iter_mut().zip(tail.iter()).rev() {
        acc += e * e;
        *slot = acc;
    }
    let total = edc[0];
    if total <= 0.0 {
        return None;
    }
    let db: Vec<f64> = edc
        .iter()
        .map(|e| 10.0 * (e / total).max(1e-30).log10())
        .collect();
    let i5 = db.iter().position(|&d| d <= -5.0)?;
    let i25 = db.iter().position(|&d| d <= -25.0)?;
    let pts: Vec<(f64, f64)> = (i5..=i25)
        .map(|i| (i as f64 * ms / 1000.0, db[i]))
        .collect();
    let slope = fit_slope(&pts)?;
    if slope >= 0.0 {
        return None;
    }
    Some(-60.0 / slope)
}

/// Least-squares slope of y on x.
fn fit_slope(pts: &[(f64, f64)]) -> Option<f64> {
    if pts.len() < 2 {
        return None;
    }
    let n = pts.len() as f64;
    let sx: f64 = pts.iter().map(|p| p.0).sum();
    let sy: f64 = pts.iter().map(|p| p.1).sum();
    let sxx: f64 = pts.iter().map(|p| p.0 * p.0).sum();
    let sxy: f64 = pts.iter().map(|p| p.0 * p.1).sum();
    let den = n * sxx - sx * sx;
    if den.abs() < 1e-12 {
        return None;
    }
    Some((n * sxy - sx * sy) / den)
}

struct Frame {
    /// Centre time in seconds.
    t: f64,
    energy: f64,
    flatness: f64,
    peak_hz: f64,
}

fn spectral(x: &[f64], rate: f64, fp: &mut Fingerprint) {
    let starts: Vec<usize> = if x.len() <= N {
        vec![0]
    } else {
        (0..=x.len() - N).step_by(HOP).collect()
    };
    let bins = N / 2 + 1;
    let mut frames: Vec<Frame> = Vec::new();
    let mut avg_pow = vec![0.0f64; bins];
    let (mut low, mut mid, mut high, mut total) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let (mut cen_sum, mut energy_sum) = (0.0f64, 0.0f64);

    for &s in &starts {
        let seg = &x[s..(s + N).min(x.len())];
        let rms = (seg.iter().map(|v| v * v).sum::<f64>() / N as f64).sqrt();
        if rms < SILENT_RMS {
            continue;
        }
        let mags = magnitude_spectrum(seg, N);
        let energy: f64 = mags.iter().skip(1).map(|m| m * m).sum();
        if energy <= 0.0 {
            continue;
        }

        let (mut num, mut den) = (0.0f64, 0.0f64);
        for (k, &m) in mags.iter().enumerate().skip(1) {
            let p = m * m;
            let f = bin_hz(k, N, rate);
            num += f * m;
            den += m;
            if f < 250.0 {
                low += p;
            } else if f >= 4000.0 {
                high += p;
            } else if f >= 1000.0 {
                mid += p;
            }
        }
        total += energy;
        let centroid = if den > 0.0 { num / den } else { 0.0 };
        cen_sum += energy * centroid;
        energy_sum += energy;

        for (a, &m) in avg_pow.iter_mut().zip(&mags) {
            *a += m * m;
        }
        let log_mean = mags
            .iter()
            .skip(1)
            .map(|m| (m * m).max(POWER_FLOOR).ln())
            .sum::<f64>()
            / (bins - 1) as f64;
        let arith = energy / (bins - 1) as f64;
        frames.push(Frame {
            t: (s + N / 2) as f64 / rate,
            energy,
            flatness: log_mean.exp() / arith,
            peak_hz: peak_hz(&mags, rate),
        });
    }
    if frames.is_empty() {
        return;
    }

    let active = frames.len() as f64;
    let mean_flat = frames.iter().map(|f| f.flatness).sum::<f64>() / active;
    let tonal = (1.0 - mean_flat / WHITE_NOISE_FLATNESS).clamp(0.0, 1.0);
    let avg: Vec<f64> = avg_pow.iter().map(|p| p / active).collect();

    fp.tonal_vs_noise = finite(tonal);
    fp.centroid_hz = (energy_sum > 0.0).then(|| cen_sum / energy_sum);
    if total > 0.0 {
        fp.low_energy_frac = Some(low / total);
        fp.mid_energy_frac = Some(mid / total);
        fp.high_energy_frac = Some(high / total);
    }
    fp.slope_db_per_oct = spectral_slope(&avg, rate);
    fp.glide_hz_per_s = glide(&frames, tonal);
}

/// Frequency of the strongest bin at or above `MIN_HZ`, refined by parabolic interpolation.
fn peak_hz(mags: &[f64], rate: f64) -> f64 {
    let top = mags.len() - 1;
    let kmin = (MIN_HZ / bin_hz(1, N, rate)).ceil().max(1.0) as usize;
    if kmin + 1 >= top {
        return 0.0;
    }
    let k = (kmin..top).fold(kmin, |best, j| if mags[j] > mags[best] { j } else { best });
    let a = mags[k - 1].max(1e-12).ln();
    let b = mags[k].max(1e-12).ln();
    let c = mags[k + 1].max(1e-12).ln();
    let denom = a - 2.0 * b + c;
    let delta = if denom.abs() > 1e-12 {
        (0.5 * (a - c) / denom).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    (k as f64 + delta) * rate / N as f64
}

fn spectral_slope(avg: &[f64], rate: f64) -> Option<f64> {
    let top = (rate / 2.0).min(SPEC_FMAX_HZ);
    let step = 2f64.powf(1.0 / 6.0);
    let mut pts = Vec::new();
    let mut lo = MIN_HZ;
    while lo * step <= top {
        let hi = lo * step;
        let (mut sum, mut n) = (0.0f64, 0usize);
        for (k, &p) in avg.iter().enumerate().skip(1) {
            let f = bin_hz(k, N, rate);
            if f >= lo && f < hi {
                sum += p;
                n += 1;
            }
        }
        if n > 0 {
            let db = 10.0 * (sum / n as f64).max(POWER_FLOOR).log10();
            pts.push(((lo * hi).sqrt().log2(), db));
        }
        lo = hi;
    }
    if pts.len() < 3 {
        return None;
    }
    fit_slope(&pts)
}

fn glide(frames: &[Frame], tonal: f64) -> Option<f64> {
    if tonal < 0.5 {
        return None;
    }
    // Only tonal frames within 40 dB of the loudest frame are tracked.
    let loudest = frames.iter().map(|f| f.energy).fold(0.0f64, f64::max);
    let pts: Vec<(f64, f64)> = frames
        .iter()
        .filter(|f| {
            f.flatness < TONAL_FRAME_FLATNESS && f.energy >= loudest * 1e-4 && f.peak_hz > 0.0
        })
        .map(|f| (f.t, f.peak_hz))
        .collect();
    if pts.len() < 3 {
        return None;
    }
    fit_slope(&pts)
}

fn loopability(x: &[f64], rate: f64) -> Option<f64> {
    let w = ((0.05 * rate).round() as usize).clamp(1, N);
    if x.len() < 2 * w {
        return None;
    }
    let head = &x[..w];
    let tail = &x[x.len() - w..];
    let rms = |s: &[f64]| (s.iter().map(|v| v * v).sum::<f64>() / s.len() as f64).sqrt();
    let (rh, rt) = (rms(head), rms(tail));
    if rh <= 0.0 && rt <= 0.0 {
        return None;
    }
    let level = if rh <= 0.0 || rt <= 0.0 {
        0.0
    } else {
        (1.0 - (20.0 * (rh / rt).log10()).abs() / 6.0).clamp(0.0, 1.0)
    };
    let mh = magnitude_spectrum(head, N);
    let mt = magnitude_spectrum(tail, N);
    let dot: f64 = mh.iter().zip(&mt).skip(1).map(|(a, b)| a * b).sum();
    let na: f64 = mh.iter().skip(1).map(|a| a * a).sum::<f64>().sqrt();
    let nb: f64 = mt.iter().skip(1).map(|b| b * b).sum::<f64>().sqrt();
    let spectral = if na > 0.0 && nb > 0.0 {
        (dot / (na * nb)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Some(0.5 * level + 0.5 * spectral)
}

// ---------------------------------------------------------------------------------------
// Role fitness
// ---------------------------------------------------------------------------------------

struct Req {
    name: &'static str,
    pass: bool,
    measured: Option<f64>,
    needed: String,
    words: String,
}

fn requirements(fp: &Fingerprint, role: Role, beat_ms: f64) -> Vec<Req> {
    match role {
        Role::Riser => {
            let (glide, tail, lead) = (fp.glide_hz_per_s, fp.tail_ms, fp.build_ms);
            vec![
                Req {
                    name: "upward glide",
                    pass: glide.is_some_and(|g| g > 0.0),
                    measured: glide,
                    needed: "glide_hz_per_s > 0".into(),
                    words: match glide {
                        None => "no tonal pitch track, so no glide can be measured".into(),
                        Some(g) if g > 0.0 => "the pitch rises over time".into(),
                        Some(_) => "the pitch falls or holds; a riser into a cut must rise".into(),
                    },
                },
                Req {
                    name: "tail no longer than build-up",
                    pass: matches!((tail, lead), (Some(t), Some(l)) if t <= l),
                    measured: tail,
                    needed: format!("tail_ms <= build_ms (build-up {})", opt_ms(lead)),
                    words: match (tail, lead) {
                        (Some(t), Some(l)) if t <= l => format!(
                            "it rings for {t:.0} ms after its peak, no longer than its {l:.0} ms build-up"
                        ),
                        (Some(t), Some(l)) => format!(
                            "it rings for {t:.0} ms after its peak, longer than its {l:.0} ms build-up"
                        ),
                        _ => "the tail or the build-up cannot be measured".into(),
                    },
                },
            ]
        }
        Role::Impact => {
            let (attack, tail) = (fp.attack_ms, fp.tail_ms);
            vec![
                Req {
                    name: "attack under 10 ms",
                    pass: attack.is_some_and(|a| a < 10.0),
                    measured: attack,
                    needed: "attack_ms < 10".into(),
                    words: match attack {
                        None => "the attack cannot be measured".into(),
                        Some(a) => format!("the attack takes {a:.1} ms from 10% to 90%"),
                    },
                },
                Req {
                    name: "tail within one beat",
                    pass: tail.is_some_and(|t| t <= beat_ms),
                    measured: tail,
                    needed: format!("tail_ms <= {beat_ms:.0} ms (one beat)"),
                    words: match tail {
                        None => "the tail cannot be measured".into(),
                        Some(t) => format!("it is {t:.0} ms from its peak to 30 dB down"),
                    },
                },
            ]
        }
        Role::Transition => {
            let (tonal, centroid) = (fp.tonal_vs_noise, fp.centroid_hz);
            vec![
                Req {
                    name: "noise-dominant",
                    pass: tonal.is_some_and(|t| t < 0.4),
                    measured: tonal,
                    needed: "tonal_vs_noise < 0.4".into(),
                    words: match tonal {
                        None => "the tonal measure cannot be computed".into(),
                        Some(t) => {
                            format!("tonal_vs_noise is {t:.2}; noise-dominant means under 0.4")
                        }
                    },
                },
                Req {
                    name: "centroid in the mids",
                    pass: centroid.is_some_and(|c| (500.0..=4000.0).contains(&c)),
                    measured: centroid,
                    needed: "500 to 4000 Hz".into(),
                    words: match centroid {
                        None => "the centroid cannot be measured".into(),
                        Some(c) => format!("the centroid is {c:.0} Hz"),
                    },
                },
            ]
        }
        Role::Bed => {
            let (loopa, mid) = (fp.loopability, fp.mid_energy_frac);
            vec![
                Req {
                    name: "loopable",
                    pass: loopa.is_some_and(|l| l >= 0.7),
                    measured: loopa,
                    needed: "loopability >= 0.7".into(),
                    words: match loopa {
                        None => "the loop ends cannot be compared".into(),
                        Some(l) => format!("the ends match with a score of {l:.2}"),
                    },
                },
                Req {
                    name: "no 1-4 kHz concentration",
                    pass: mid.is_some_and(|m| m < 0.35),
                    measured: mid,
                    needed: "mid_energy_frac < 0.35".into(),
                    words: match mid {
                        None => "the band share cannot be measured".into(),
                        Some(m) => format!(
                            "{:.0}% of the energy is at 1-4 kHz, where it would sit under dialogue",
                            m * 100.0
                        ),
                    },
                },
            ]
        }
    }
}

fn req_json(r: &Req) -> Value {
    json!({
        "name": r.name,
        "pass": r.pass,
        "measured": num(r.measured),
        "needed": r.needed,
        "words": r.words,
    })
}

fn met(reqs: &[Req]) -> usize {
    reqs.iter().filter(|r| r.pass).count()
}

fn failing(reqs: &[Req]) -> String {
    let names: Vec<&str> = reqs.iter().filter(|r| !r.pass).map(|r| r.name).collect();
    if names.is_empty() {
        "nothing".into()
    } else {
        names.join(", ")
    }
}

fn opt_ms(v: Option<f64>) -> String {
    match v {
        Some(x) => format!("{x:.0} ms"),
        None => String::from("not measurable"),
    }
}

// ---------------------------------------------------------------------------------------
// Comparison helpers
// ---------------------------------------------------------------------------------------

/// First frame at which the envelope reaches 10% of its peak, in samples.
fn onset_frame(x: &[f64], rate: f64) -> Option<usize> {
    let (env, block) = envelope(x, rate);
    let (_, peak) = argmax(&env)?;
    if peak <= 0.0 {
        return None;
    }
    env.iter().position(|&e| e >= 0.1 * peak).map(|i| i * block)
}

/// One differing axis, as (relative difference, entry). `None` when the two agree within
/// `SAME_WITHIN`. A value measured on only one side always counts as a difference.
fn axis_entry(axis: &str, a: Option<f64>, b: Option<f64>) -> Option<(f64, Value)> {
    match (a, b) {
        (None, None) => None,
        (Some(x), Some(y)) => {
            let scale = x.abs().max(y.abs());
            if scale < 1e-12 {
                return None;
            }
            let rel = (x - y).abs() / scale;
            if rel <= SAME_WITHIN {
                return None;
            }
            let words = format!(
                "b is {} than a by {:.0}%",
                if y > x { "higher" } else { "lower" },
                rel * 100.0
            );
            Some((
                rel,
                json!({
                    "axis": axis,
                    "a": num(a),
                    "b": num(b),
                    "delta": num(Some(y - x)),
                    "words": format!("{axis}: {words}"),
                }),
            ))
        }
        _ => Some((
            1.0,
            json!({
                "axis": axis,
                "a": num(a),
                "b": num(b),
                "delta": null,
                "words": format!("{axis}: measured on one side only"),
            }),
        )),
    }
}

fn top_names(entries: &[(f64, Value)]) -> String {
    let names: Vec<&str> = entries
        .iter()
        .take(3)
        .filter_map(|(_, v)| v["axis"].as_str())
        .collect();
    if names.is_empty() {
        "none; every axis is within 5%".into()
    } else {
        names.join(", ")
    }
}

fn scaled(wav: &Wav, gain: f64) -> Wav {
    Wav {
        sample_rate: wav.sample_rate,
        channels: wav.channels,
        bits: wav.bits,
        format: wav.format,
        samples: wav
            .samples
            .iter()
            .map(|&s| (s as f64 * gain) as f32)
            .collect(),
    }
}

fn trim_to(wav: &Wav, frame: usize) -> Wav {
    let ch = wav.channels.max(1) as usize;
    let from = (frame * ch).min(wav.samples.len());
    Wav {
        sample_rate: wav.sample_rate,
        channels: wav.channels,
        bits: wav.bits,
        format: wav.format,
        samples: wav.samples[from..].to_vec(),
    }
}

// ---------------------------------------------------------------------------------------
// Spectrogram
// ---------------------------------------------------------------------------------------

struct Grid {
    w: usize,
    h: usize,
    rate: f64,
    seconds: f64,
    fmax: f64,
}

const WHITE: [u8; 3] = [255, 255, 255];

impl Grid {
    fn new(wav: &Wav, width: u32, height: u32) -> Grid {
        let rate = wav.sample_rate as f64;
        Grid {
            w: width.clamp(1, 4096) as usize,
            h: height.clamp(1, 4096) as usize,
            rate,
            seconds: wav.duration(),
            fmax: (rate / 2.0).clamp(SPEC_FMIN_HZ * 2.0, SPEC_FMAX_HZ),
        }
    }

    /// Frequency shown on row `y`. Row 0 is the top, at `fmax`.
    fn hz_at_row(&self, y: usize) -> f64 {
        let span = (self.h.max(2) - 1) as f64;
        SPEC_FMIN_HZ * (self.fmax / SPEC_FMIN_HZ).powf(1.0 - y as f64 / span)
    }

    /// Row nearest to a frequency, clamped to the image.
    fn row_px(&self, hz: f64) -> usize {
        let span = (self.h.max(2) - 1) as f64;
        let y = span * (1.0 - (hz / SPEC_FMIN_HZ).ln() / (self.fmax / SPEC_FMIN_HZ).ln());
        y.round().clamp(0.0, (self.h - 1) as f64) as usize
    }

    /// Column that contains time `t`, clamped to the image.
    fn col_px(&self, t: f64) -> usize {
        if self.seconds <= 0.0 {
            return 0;
        }
        let x = (t / self.seconds * self.w as f64).floor();
        x.clamp(0.0, (self.w - 1) as f64) as usize
    }

    fn octave_marks(&self) -> Vec<f64> {
        let mut out = Vec::new();
        let mut f = SPEC_FMIN_HZ;
        while f <= self.fmax {
            out.push(f);
            f *= 2.0;
        }
        out
    }

    fn second_marks(&self) -> Vec<f64> {
        let mut out = Vec::new();
        let mut s = 1.0f64;
        while s < self.seconds {
            out.push(s);
            s += 1.0;
        }
        out
    }

    fn render(&self, wav: &Wav) -> Vec<u8> {
        let x = mono(wav);
        let mut px = vec![0u8; self.w * self.h * 3];
        for col in 0..self.w {
            let t = (col as f64 + 0.5) / self.w as f64 * self.seconds;
            let centre = (t * self.rate).max(0.0) as usize;
            let start = centre.saturating_sub(N / 2).min(x.len().saturating_sub(N));
            let end = (start + N).min(x.len());
            let mags = magnitude_spectrum(&x[start..end], N);
            for row in 0..self.h {
                let k =
                    ((self.hz_at_row(row) * N as f64 / self.rate).round() as usize).clamp(1, N / 2);
                let db = 20.0 * mags[k].max(1e-5).log10();
                let v = (db - SPEC_DB_MIN) / (SPEC_DB_MAX - SPEC_DB_MIN);
                set(&mut px, self.w, col, row, viridis(v));
            }
        }
        for hz in self.octave_marks() {
            let y = self.row_px(hz);
            for x in 0..6.min(self.w) {
                set(&mut px, self.w, x, y, WHITE);
            }
        }
        for s in self.second_marks() {
            let x = self.col_px(s);
            for y in self.h.saturating_sub(6)..self.h {
                set(&mut px, self.w, x, y, WHITE);
            }
        }
        px
    }
}

fn set(px: &mut [u8], w: usize, x: usize, y: usize, rgb: [u8; 3]) {
    let at = (y * w + x) * 3;
    px[at..at + 3].copy_from_slice(&rgb);
}

/// Five-stop viridis-like ramp, `v` in 0..1.
fn viridis(v: f64) -> [u8; 3] {
    const STOPS: [[f64; 3]; 5] = [
        [68.0, 1.0, 84.0],
        [59.0, 82.0, 139.0],
        [33.0, 145.0, 140.0],
        [94.0, 201.0, 98.0],
        [253.0, 231.0, 37.0],
    ];
    let pos = v.clamp(0.0, 1.0) * 4.0;
    let i = (pos.floor() as usize).min(3);
    let t = pos - i as f64;
    let mut c = [0u8; 3];
    for (ch, out) in c.iter_mut().enumerate() {
        *out = (STOPS[i][ch] + (STOPS[i + 1][ch] - STOPS[i][ch]) * t).round() as u8;
    }
    c
}

fn encode_png(rgb: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        if let Ok(mut writer) = enc.write_header() {
            // Writing to a Vec cannot fail, and the buffer is exactly w * h * 3 bytes.
            let _ = writer.write_image_data(rgb);
        }
    }
    out
}

// ---------------------------------------------------------------------------------------
// JSON helpers
// ---------------------------------------------------------------------------------------

fn finite(x: f64) -> Option<f64> {
    x.is_finite().then_some(x)
}

fn round(x: f64, places: i32) -> f64 {
    let k = 10f64.powi(places);
    (x * k).round() / k
}

fn num(x: Option<f64>) -> Value {
    match x.and_then(finite) {
        Some(v) => json!(round(v, 4)),
        None => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SampleFormat;
    use std::f64::consts::TAU;

    const RATE: u32 = 48_000;

    fn mono_wav(samples: Vec<f64>) -> Wav {
        Wav {
            sample_rate: RATE,
            channels: 1,
            bits: 32,
            format: SampleFormat::Float,
            samples: samples.into_iter().map(|v| v as f32).collect(),
        }
    }

    fn sine(hz: f64, secs: f64, amp: f64) -> Vec<f64> {
        (0..(RATE as f64 * secs) as usize)
            .map(|i| amp * (TAU * hz * i as f64 / RATE as f64).sin())
            .collect()
    }

    /// Linear chirp from `from` to `to` Hz over `secs`, with a linear fade-in.
    fn sweep(from: f64, to: f64, secs: f64) -> Vec<f64> {
        let k = (to - from) / secs;
        let mut phase = 0.0f64;
        (0..(RATE as f64 * secs) as usize)
            .map(|i| {
                let t = i as f64 / RATE as f64;
                phase += TAU * (from + k * t) / RATE as f64;
                (t / secs) * phase.sin()
            })
            .collect()
    }

    /// Fixed-seed uniform white noise in [-1, 1).
    fn noise(n: usize, seed: u64) -> Vec<f64> {
        let mut s = seed;
        (0..n)
            .map(|_| {
                s = s
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                ((s >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0
            })
            .collect()
    }

    fn has_trap(v: &Value, name: &str) -> bool {
        v["traps"]
            .as_array()
            .map(|ts| ts.iter().any(|t| t["trap"] == name))
            .unwrap_or(false)
    }

    #[test]
    fn a_click_has_a_sub_two_millisecond_attack() {
        let mut x = vec![0.0f64; RATE as usize / 5];
        x[4_800] = 1.0;
        let fp = fingerprint(&mono_wav(x));
        let attack = fp.attack_ms.expect("a click has an envelope");
        assert!(attack < 2.0, "attack {attack} ms");
    }

    #[test]
    fn a_rising_sweep_glides_up_and_passes_the_riser_spec() {
        let fp = fingerprint(&mono_wav(sweep(200.0, 2000.0, 1.0)));
        let glide = fp.glide_hz_per_s.expect("a sweep is tonal");
        assert!(glide > 1000.0 && glide < 2600.0, "glide {glide} Hz/s");
        let fit = fitness(&fp, Role::Riser);
        assert_eq!(fit["pass"].as_bool(), Some(true), "{fit}");
        assert_eq!(fit["requirements"].as_array().map(|r| r.len()), Some(2));
    }

    /// Regression: a riser that swells for 1.5 s and stops should pass; the same pitch track
    /// with a short swell and a long ring-out is a decaying hit, not a riser into a cut.
    #[test]
    fn a_riser_builds_longer_than_it_rings() {
        let rate = RATE as f64;
        let carrier = sweep(200.0, 3000.0, 2.0);
        let shaped = |env: &dyn Fn(f64) -> f64| -> Vec<f64> {
            carrier
                .iter()
                .enumerate()
                .map(|(i, v)| v * env(i as f64 / rate))
                .collect()
        };
        // 1.5 s linear swell, then it stops.
        let swell = shaped(&|t| if t < 1.5 { t / 1.5 } else { 0.0 });
        let good = fingerprint(&mono_wav(swell));
        let fit = fitness(&good, Role::Riser);
        assert_eq!(fit["pass"].as_bool(), Some(true), "{fit}");
        assert!(good.build_ms.unwrap() > good.tail_ms.unwrap());

        // 0.2 s swell, then 1.8 s ring-out at 20 dB per second.
        let hit = shaped(&|t| {
            if t < 0.2 {
                t / 0.2
            } else {
                10f64.powf(-20.0 * (t - 0.2) / 20.0)
            }
        });
        let bad = fingerprint(&mono_wav(hit));
        let fit = fitness(&bad, Role::Riser);
        assert_eq!(
            fit["requirements"][1]["pass"].as_bool(),
            Some(false),
            "{fit}"
        );
    }

    #[test]
    fn a_falling_sweep_fails_the_riser_spec_on_glide() {
        let fp = fingerprint(&mono_wav(sweep(2000.0, 200.0, 1.0)));
        assert!(fp.glide_hz_per_s.expect("tonal") < 0.0);
        let fit = fitness(&fp, Role::Riser);
        assert_eq!(fit["pass"].as_bool(), Some(false));
        assert_eq!(fit["requirements"][0]["pass"].as_bool(), Some(false));
    }

    #[test]
    fn a_fast_noise_burst_passes_impact_and_a_slow_pad_fails() {
        let n = RATE as usize / 2;
        let burst: Vec<f64> = noise(n, 7)
            .iter()
            .enumerate()
            .map(|(i, v)| v * (-(i as f64) / RATE as f64 / 0.005).exp())
            .collect();
        let fp = fingerprint(&mono_wav(burst));
        assert_eq!(fitness(&fp, Role::Impact)["pass"].as_bool(), Some(true));

        let pad: Vec<f64> = sine(220.0, 0.5, 1.0)
            .iter()
            .enumerate()
            .map(|(i, v)| v * (i as f64 / RATE as f64 / 0.3).min(1.0))
            .collect();
        let fp = fingerprint(&mono_wav(pad));
        let attack = fp.attack_ms.expect("pad has an envelope");
        assert!(attack > 100.0, "pad attack {attack} ms");
        assert_eq!(fitness(&fp, Role::Impact)["pass"].as_bool(), Some(false));
    }

    #[test]
    fn tonal_versus_noise_separates_a_tone_from_white_noise() {
        // Orientation follows the name: 1 is a tone, 0 is noise.
        let tone = fingerprint(&mono_wav(sine(1000.0, 1.0, 0.5)))
            .tonal_vs_noise
            .expect("tone");
        let hiss = fingerprint(&mono_wav(noise(RATE as usize, 3)))
            .tonal_vs_noise
            .expect("noise");
        assert!(tone > 0.7, "tone reads {tone}");
        assert!(hiss < 0.3, "noise reads {hiss}");
    }

    #[test]
    fn a_steady_tone_loops_better_than_a_decaying_one() {
        let steady = fingerprint(&mono_wav(sine(440.0, 2.0, 0.5)))
            .loopability
            .expect("steady loops");
        let decaying: Vec<f64> = sine(440.0, 2.0, 0.5)
            .iter()
            .enumerate()
            .map(|(i, v)| v * (-(i as f64) / RATE as f64 / 0.4).exp())
            .collect();
        let decaying = fingerprint(&mono_wav(decaying))
            .loopability
            .expect("decay loops");
        assert!(steady > 0.9, "steady {steady}");
        assert!(
            steady > decaying + 0.2,
            "steady {steady} vs decaying {decaying}"
        );
    }

    #[test]
    fn the_same_sound_at_two_volumes_is_flagged_and_tied() {
        let base = sweep(200.0, 2000.0, 1.0);
        let loud = mono_wav(base.iter().map(|v| v * 0.5).collect());
        let quiet = mono_wav(base.iter().map(|v| v * 0.125).collect());
        let v = compare(&loud, &quiet, Some(Role::Riser));
        assert_eq!(v["winner"], "tie", "{v}");
        assert!(has_trap(&v, "louder-reads-better"), "{v}");
        assert!(has_trap(&v, "near-duplicate"), "{v}");
        let gain = v["loudness"]["b_gain_db"].as_f64().expect("gain");
        assert!((gain - 12.04).abs() < 0.1, "gain {gain}");
    }

    #[test]
    fn compare_with_a_riser_role_picks_the_sweep_that_rises() {
        let falling = mono_wav(sweep(2000.0, 200.0, 1.0));
        let rising = mono_wav(sweep(200.0, 2000.0, 1.0));
        let v = compare(&falling, &rising, Some(Role::Riser));
        assert_eq!(v["winner"], "b", "{v}");
        assert!(v["why"].as_str().unwrap_or("").contains("b passes"), "{v}");
        // The two sweeps measure about 1.4 LU apart, so the level trap is correctly raised.
        assert!(has_trap(&v, "louder-reads-better"), "{v}");
    }

    #[test]
    fn stereo_width_is_zero_for_identical_channels_and_absent_for_mono() {
        let s = sine(300.0, 0.5, 0.3);
        let stereo = Wav {
            sample_rate: RATE,
            channels: 2,
            bits: 32,
            format: SampleFormat::Float,
            samples: s.iter().flat_map(|&v| [v as f32, v as f32]).collect(),
        };
        let w = fingerprint(&stereo).width.expect("stereo has a width");
        assert!(w.abs() < 1e-6, "width {w}");
        assert!(fingerprint(&mono_wav(s)).width.is_none());
    }

    #[test]
    fn spectrogram_png_has_the_signature_and_is_deterministic() {
        let wav = mono_wav(sweep(200.0, 2000.0, 1.0));
        let png = spectrogram_png(&wav, 320, 160);
        assert_eq!(&png[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        assert_eq!(png, spectrogram_png(&wav, 320, 160));
        let legend = spectrogram_legend(&wav, 320, 160);
        assert_eq!(legend["frequency"]["fmax_hz"].as_f64(), Some(20_000.0));
        assert_eq!(legend["width_px"], 320);
    }
}
