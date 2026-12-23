//! `kin audio hear`: one bounded JSON bundle of what a WAV file measures.
//!
//! Every number is measured from the samples. When something cannot be measured (the file
//! is too short or silent, a stereo metric on mono audio, or a quantity this module does not
//! attempt) the value is `null` and the matching `*_reason` key says why. Nothing is
//! estimated from a model and nothing is filled in to look complete.
//!
//! Methods, briefly (each output also carries a `*_method` string where it applies):
//! - `true_peak_dbtp`: 4x oversampling by windowed-sinc interpolation in the style of
//!   ITU-R BS.1770 Annex 2. The taps are designed here, not the normative coefficients.
//! - loudness: BS.1770 K-weighting over 100 ms power buckets. Momentary is four buckets,
//!   short-term (for LRA) is thirty, gated as in EBU Tech 3342.
//! - `bands`, `hum`, `onsets`: the shared FFT in `dsp`.

use crate::dsp::{bin_hz, magnitude_spectrum};
use crate::{analyze, Wav};
use serde_json::{json, Value};
use std::f64::consts::{PI, SQRT_2};

/// Per-second arrays longer than this are decimated to fit.
const PER_SECOND_CAP: usize = 600;
/// At most this many onset times are returned.
const ONSET_CAP: usize = 200;
/// Octave band centres, Hz.
const BAND_CENTRES: [f64; 9] = [
    63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
/// Named by the spec for `audio hear` but not implemented here. Absent, not estimated.
const NOT_MEASURED: [&str; 6] = [
    "vad",
    "diarisation",
    "word_timings",
    "key",
    "sections",
    "reverb",
];

const TRUE_PEAK_METHOD: &str = "4x oversampled by windowed-sinc interpolation (16 taps per phase, \
     Blackman window, cutoff at the original Nyquist), in the style of ITU-R BS.1770 Annex 2; \
     the taps are designed here, not the normative coefficients. Each phase is normalised to unit \
     DC gain. sample_peak_dbfs is the largest sample, for comparison";
const LUFS_METHOD: &str = "momentary loudness (BS.1770 K-weighting, 400 ms) ending at each whole \
     second; null before 400 ms of audio and below -70 LUFS";
const LRA_METHOD: &str = "EBU Tech 3342 style: 3 s short-term blocks every 100 ms, -70 LUFS \
     absolute gate, -20 LU relative gate, 10th to 95th percentile by linear interpolation";
const BANDS_METHOD: &str =
    "RMS dBFS of each octave band (edges at centre/sqrt2 and centre*sqrt2), \
     from 2048-point Hann frames at 50% overlap, averaged over the file and channels; \
     Hann bandwidth corrected so a full-scale sine reads about -3 dB";
const NOISE_METHOD: &str = "10th percentile, nearest-rank, of 50 ms RMS frame levels in dBFS; \
     non-overlapping full frames, channels pooled";
const HUM_METHOD: &str = "8192-point Hann spectrum averaged over the file. A candidate is the \
     higher of its bin and the bins either side, compared with the mean of bins 4 to 8 either \
     side of it. Mains is reported at 50 or 60 Hz when that ratio is 6 dB or more; the \
     harmonics are reported as evidence and do not decide";
const ONSET_METHOD: &str = "spectral flux of the channel mean: 512-sample Hann frames every 2.5 ms, \
     log-compressed ln(1+100|X|), half-wave rectified. An onset is a local maximum within 50 ms \
     that exceeds 1.5 x the median flux over 1 s plus 0.05 x the mean flux. Time is the frame centre";
const CLIP_DEFINITION: &str =
    "as kin audio info: a sample at |x| >= 0.9999 counts, and a run is 3 \
     or more consecutive frames with a clipped sample in any channel";

/// The bundle described in the module docs. Pure: the same WAV always gives the same bundle.
pub fn hear(wav: &Wav) -> Value {
    let rate_u = wav.sample_rate as usize;
    let rate = f64::from(wav.sample_rate);
    let n = wav.frames();
    let chans = deinterleave(wav);
    let analysis = analyze(wav);

    let (tp_linear, tp_seconds) = true_peak(&chans, rate_u);
    let means = k_power_buckets(&chans, wav.sample_rate);
    let momentary = momentary_per_second(&means, n, rate_u);

    // Both per-second series have the same length, so they share one stride.
    let stride = stride_for(momentary.len());
    let lufs_out = decimate(momentary.iter().map(|v| num(*v, 2)).collect(), stride);
    let tp_out = decimate(
        tp_seconds.iter().map(|&p| num(db20(p), 2)).collect(),
        stride,
    );

    let (lra, lra_reason) = split(loudness_range(&means, n, rate_u), 2);
    let (band_db, bands_note) = bands(&chans, rate);
    let (noise, noise_reason) = split(noise_floor(&chans, rate), 2);
    let (hum_value, hum_reason) = hum(&chans, rate);
    let (width, mono) = stereo(&chans);
    let pulse_out = pulse_of(&chans, rate);
    let stereo_note = if width.is_null() {
        json!("width and mono_compat are measured on 2-channel audio only, so they are null here")
    } else {
        Value::Null
    };

    let (onset_times, onset_reason) = match onsets(wav) {
        Ok(t) => (t, Value::Null),
        Err(why) => (Vec::new(), json!(why)),
    };
    let onset_total = onset_times.len();
    let onset_out: Vec<Value> = onset_times
        .iter()
        .take(ONSET_CAP)
        .map(|t| json!(round(*t, 3)))
        .collect();

    let band_values: Vec<Value> = BAND_CENTRES
        .iter()
        .zip(&band_db)
        .map(|(c, d)| json!({ "centre_hz": c, "db": num(*d, 2) }))
        .collect();

    let mut decimated: Vec<&str> = Vec::new();
    if stride > 1 {
        decimated.extend(["lufs_per_second", "true_peak_per_second_dbtp"]);
    }
    let truncated = json!({
        "applied": stride > 1 || onset_total > ONSET_CAP,
        "per_second_cap": PER_SECOND_CAP,
        "per_second_stride_s": stride,
        "decimated_fields": decimated,
        "onsets_cap": ONSET_CAP,
        "onsets_found": onset_total,
        "onsets_returned": onset_out.len(),
        "note": "a per-second array longer than the cap keeps every stride-th second, and the stride is given; onsets keep the earliest ones in time order",
    });

    json!({
        "sample_rate": wav.sample_rate,
        "channels": wav.channels,
        "frames": n,
        "duration_s": round(wav.duration(), 3),
        "true_peak_dbtp": num(db20(tp_linear), 2),
        "true_peak_method": TRUE_PEAK_METHOD,
        "sample_peak_dbfs": analysis["sample_peak_dbfs"].clone(),
        "true_peak_per_second_dbtp": tp_out,
        "lufs_per_second": lufs_out,
        "lufs_per_second_stride_s": stride,
        "lufs_per_second_method": LUFS_METHOD,
        "loudness_range_lu": lra,
        "loudness_range_reason": lra_reason,
        "loudness_range_method": LRA_METHOD,
        "bands": band_values,
        "bands_method": BANDS_METHOD,
        "bands_note": bands_note,
        "noise_floor_dbfs": noise,
        "noise_floor_reason": noise_reason,
        "noise_floor_method": NOISE_METHOD,
        "hum": hum_value,
        "hum_reason": hum_reason,
        "hum_method": HUM_METHOD,
        "width": width,
        "mono_compat": mono,
        "stereo_note": stereo_note,
        "onsets": onset_out,
        "onsets_reason": onset_reason,
        "onsets_method": ONSET_METHOD,
        "clipping": {
            "clipped_samples": analysis["clipped_samples"].clone(),
            "clip_runs": analysis["clip_runs"].clone(),
            "definition": CLIP_DEFINITION,
        },
        "pulse": pulse_out,
        "truncated": truncated,
        "not_measured": NOT_MEASURED,
        "not_measured_note": "named by the audio spec but not implemented in this module; absent rather than estimated",
    })
}

// ---------------------------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------------------------

fn round(x: f64, places: i32) -> f64 {
    let k = 10f64.powi(places);
    (x * k).round() / k
}

/// A rounded finite number, or null.
fn num(x: Option<f64>, places: i32) -> Value {
    match x {
        Some(v) if v.is_finite() => json!(round(v, places)),
        _ => Value::Null,
    }
}

/// A power ratio in dB, `None` for zero or non-finite input.
fn db10(p: f64) -> Option<f64> {
    (p > 0.0 && p.is_finite()).then(|| 10.0 * p.log10())
}

/// An amplitude ratio in dB (dBFS for a linear peak), `None` for zero or non-finite input.
fn db20(a: f64) -> Option<f64> {
    (a > 0.0 && a.is_finite()).then(|| 20.0 * a.log10())
}

/// Split a computed result into (value, reason): the reason is null when measured.
fn split(r: Result<f64, String>, places: i32) -> (Value, Value) {
    match r {
        Ok(v) => (num(Some(v), places), Value::Null),
        Err(why) => (Value::Null, json!(why)),
    }
}

/// Stride that brings `len` entries to at most the per-second cap.
fn stride_for(len: usize) -> usize {
    len.div_ceil(PER_SECOND_CAP).max(1)
}

fn decimate(values: Vec<Value>, stride: usize) -> Vec<Value> {
    values.into_iter().step_by(stride).collect()
}

/// Each channel as f64, `frames()` long.
fn deinterleave(wav: &Wav) -> Vec<Vec<f64>> {
    let ch = usize::from(wav.channels.max(1));
    let n = wav.frames();
    (0..ch)
        .map(|c| {
            wav.samples
                .iter()
                .skip(c)
                .step_by(ch)
                .take(n)
                .map(|&s| f64::from(s))
                .collect()
        })
        .collect()
}

/// Nearest-neighbour-free percentile with linear interpolation on a sorted, non-empty slice.
fn percentile(sorted: &[f64], q: f64) -> f64 {
    let pos = q * (sorted.len() - 1) as f64;
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    sorted[lo] + (sorted[hi] - sorted[lo]) * (pos - lo as f64)
}

// ---------------------------------------------------------------------------------------------
// True peak
// ---------------------------------------------------------------------------------------------

/// Polyphase kernels for the 1/4, 1/2 and 3/4 sample positions after each input sample.
/// Taps sit at integer offsets -7..=8 from that sample. The window is Blackman over
/// distance 8, and each phase is normalised to unit DC gain.
fn true_peak_kernels() -> [[f64; 16]; 3] {
    let mut out = [[0.0f64; 16]; 3];
    for (p, phase) in out.iter_mut().enumerate() {
        let frac = (p + 1) as f64 / 4.0;
        for (j, tap) in phase.iter_mut().enumerate() {
            let d = frac - (j as f64 - 7.0);
            let window = 0.42 + 0.5 * (PI * d / 8.0).cos() + 0.08 * (2.0 * PI * d / 8.0).cos();
            *tap = sinc(d) * window;
        }
        let sum: f64 = phase.iter().sum();
        for tap in phase.iter_mut() {
            *tap /= sum;
        }
    }
    out
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

/// The true peak of a whole file in dBTP, by the same 4x oversampling the report uses.
/// `None` for silence, where a logarithmic peak has no finite value.
pub fn true_peak_dbtp(wav: &Wav) -> Option<f64> {
    let chans = deinterleave(wav);
    let (peak, _) = true_peak(&chans, wav.sample_rate as usize);
    if peak > 0.0 {
        db20(peak)
    } else {
        None
    }
}

/// Largest magnitude after 4x oversampling over all channels, and the largest per second.
/// Returns (linear peak, per-second linear peaks).
fn true_peak(chans: &[Vec<f64>], rate: usize) -> (f64, Vec<f64>) {
    let kernels = true_peak_kernels();
    let n = chans.first().map_or(0, Vec::len);
    let mut per_second = vec![0.0f64; n / rate + 1];
    let mut peak = 0.0f64;
    for x in chans {
        // Eight zeros either side so every tap reads a sample; taps past the file are silence.
        let mut padded = vec![0.0f64; n + 16];
        padded[8..8 + n].copy_from_slice(x);
        for (i, &s) in x.iter().enumerate() {
            let a = s.abs();
            peak = peak.max(a);
            per_second[i / rate] = per_second[i / rate].max(a);
            // Sample i sits at padded[i + 8]; its taps are padded[i + 1 ..= i + 16].
            let seg = &padded[i + 1..i + 17];
            for (p, kernel) in kernels.iter().enumerate() {
                let v = seg
                    .iter()
                    .zip(kernel)
                    .map(|(a, b)| a * b)
                    .sum::<f64>()
                    .abs();
                peak = peak.max(v);
                let sec = (4 * i + p + 1) / (4 * rate);
                per_second[sec] = per_second[sec].max(v);
            }
        }
    }
    (peak, per_second)
}

// ---------------------------------------------------------------------------------------------
// Loudness
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
}

/// One sample through a direct-form II transposed biquad.
fn biquad_step(bq: &Biquad, z: &mut [f64; 2], x: f64) -> f64 {
    let y = bq.b[0] * x + z[0];
    z[0] = bq.b[1] * x - bq.a[0] * y + z[1];
    z[1] = bq.b[2] * x - bq.a[1] * y;
    y
}

/// BS.1770 stage 1 (head-related shelf) and stage 2 (RLB high-pass), for any sample rate.
/// Same derivation as `integrated_lufs` in lib.rs, which is private to that module.
fn k_weighting(rate: f64) -> (Biquad, Biquad) {
    let (f0, gain_db, q) = (1681.974450955533, 3.999843853973347, 0.7071752369554196);
    let k = (PI * f0 / rate).tan();
    let vh = 10f64.powf(gain_db / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    let shelf = Biquad {
        b: [
            (vh + vb * k / q + k * k) / a0,
            2.0 * (k * k - vh) / a0,
            (vh - vb * k / q + k * k) / a0,
        ],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
    };
    let (f0, q) = (38.13547087602444, 0.5003270373238773);
    let k = (PI * f0 / rate).tan();
    let a0 = 1.0 + k / q + k * k;
    let high_pass = Biquad {
        b: [1.0, -2.0, 1.0],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
    };
    (shelf, high_pass)
}

/// BS.1770 channel weights for a WAV channel order: 6 channels read as L R C LFE Ls Rs with
/// the LFE excluded and surrounds at +1.5 dB; anything else is weighted flat.
fn channel_weights(channels: usize) -> Vec<f64> {
    match channels {
        6 => vec![1.0, 1.0, 1.0, 0.0, 1.41, 1.41],
        n => vec![1.0; n],
    }
}

/// Mean K-weighted power in consecutive 100 ms buckets, channels summed with BS.1770
/// weights. Sample `i` falls in bucket `i * 10 / rate`, so a 400 ms block is four buckets
/// and a 3 s block is thirty.
fn k_power_buckets(chans: &[Vec<f64>], rate: u32) -> Vec<f64> {
    let n = chans.first().map_or(0, Vec::len);
    if n == 0 {
        return Vec::new();
    }
    let r = u64::from(rate);
    let bucket = |i: usize| (i as u64 * 10 / r) as usize;
    let nb = bucket(n - 1) + 1;
    let (shelf, high_pass) = k_weighting(f64::from(rate));
    let weights = channel_weights(chans.len());

    let mut sums = vec![0.0f64; nb];
    let mut counts = vec![0usize; nb];
    for b in (0..n).map(bucket) {
        counts[b] += 1;
    }
    for (c, x) in chans.iter().enumerate() {
        let w = weights.get(c).copied().unwrap_or(1.0);
        if w == 0.0 {
            continue;
        }
        let (mut z1, mut z2) = ([0.0f64; 2], [0.0f64; 2]);
        for (i, &s) in x.iter().enumerate() {
            let y = biquad_step(&high_pass, &mut z2, biquad_step(&shelf, &mut z1, s));
            sums[bucket(i)] += w * y * y;
        }
    }
    sums.iter()
        .zip(&counts)
        .map(|(&s, &c)| if c == 0 { 0.0 } else { s / c as f64 })
        .collect()
}

/// LUFS of a mean-square K-weighted power.
fn lufs(power: f64) -> Option<f64> {
    db10(power).map(|d| d - 0.691)
}

/// Momentary loudness at each whole second, `k` seconds in, covering the 400 ms before it.
/// Entry 0 is always `None` because no full 400 ms precedes it.
fn momentary_per_second(means: &[f64], n: usize, rate: usize) -> Vec<Option<f64>> {
    (0..=n / rate)
        .map(|k| {
            if k == 0 || 10 * k > means.len() {
                return None;
            }
            let power = means[10 * k - 4..10 * k].iter().sum::<f64>() / 4.0;
            lufs(power).filter(|&l| l >= -70.0)
        })
        .collect()
}

/// EBU Tech 3342 loudness range, in LU.
fn loudness_range(means: &[f64], n: usize, rate: usize) -> Result<f64, String> {
    const BLOCK: usize = 30; // 3 s of 100 ms buckets
    if n < 3 * rate || means.len() < BLOCK {
        return Err("shorter than 3 s".into());
    }
    // Short-term block every 100 ms: (mean power, LUFS), absolute gate applied.
    let blocks: Vec<(f64, f64)> = (BLOCK..=means.len())
        .filter_map(|end| {
            let power = means[end - BLOCK..end].iter().sum::<f64>() / BLOCK as f64;
            lufs(power).filter(|&l| l > -70.0).map(|l| (power, l))
        })
        .collect();
    if blocks.len() < 10 {
        return Err("fewer than 10 short-term blocks pass the -70 LUFS absolute gate".into());
    }
    let mean_power = blocks.iter().map(|b| b.0).sum::<f64>() / blocks.len() as f64;
    let Some(mean_lufs) = lufs(mean_power) else {
        return Err("no measurable power after gating".into());
    };
    let relative = mean_lufs - 20.0;
    let mut kept: Vec<f64> = blocks
        .iter()
        .map(|b| b.1)
        .filter(|&l| l > relative)
        .collect();
    if kept.len() < 10 {
        return Err("fewer than 10 blocks pass the -20 LU relative gate".into());
    }
    kept.sort_by(|a, b| a.total_cmp(b));
    Ok(percentile(&kept, 0.95) - percentile(&kept, 0.10))
}

// ---------------------------------------------------------------------------------------------
// Spectral measures
// ---------------------------------------------------------------------------------------------

/// Octave band RMS levels in dBFS, from 2048-point Hann frames. The Hann window's
/// equivalent noise bandwidth is 1.5 bins, so bin power is divided by 3 (2 x 1.5) to give
/// the mean square of the band. Returns one entry per centre, `None` where it cannot be
/// measured, and a note when a band is cut by Nyquist or lies beyond it.
fn bands(chans: &[Vec<f64>], rate: f64) -> (Vec<Option<f64>>, Value) {
    const N: usize = 2048;
    const HOP: usize = 1024;
    let none = vec![None; BAND_CENTRES.len()];
    let n = chans.first().map_or(0, Vec::len);
    if n < N {
        return (none, json!("shorter than one 2048-sample frame"));
    }
    let nyquist = rate / 2.0;
    let edges: Vec<(f64, f64)> = BAND_CENTRES
        .iter()
        .map(|c| (c / SQRT_2, c * SQRT_2))
        .collect();
    let band_of_bin: Vec<Option<usize>> = (0..=N / 2)
        .map(|k| {
            let f = bin_hz(k, N, rate);
            edges.iter().position(|&(lo, hi)| f >= lo && f < hi)
        })
        .collect();

    let mut acc = vec![0.0f64; BAND_CENTRES.len()];
    let mut frames = 0usize;
    for x in chans {
        for start in (0..=n - N).step_by(HOP) {
            let mags = magnitude_spectrum(&x[start..start + N], N);
            for (k, m) in mags.iter().enumerate() {
                if let Some(b) = band_of_bin[k] {
                    acc[b] += m * m / 3.0;
                }
            }
            frames += 1;
        }
    }

    let values: Vec<Option<f64>> = edges
        .iter()
        .zip(&acc)
        .map(|(&(lo, _), &a)| {
            if lo >= nyquist {
                None
            } else {
                db10(a / frames as f64)
            }
        })
        .collect();
    let absent = edges.iter().any(|&(lo, _)| lo >= nyquist);
    let cut = edges.iter().any(|&(lo, hi)| lo < nyquist && hi > nyquist);
    let note = match (absent, cut) {
        (false, false) => Value::Null,
        (true, _) => json!(
            "bands at or above Nyquist are null; a band straddling Nyquist is measured only up to it"
        ),
        (false, true) => json!("the top band straddles Nyquist and is measured only up to it"),
    };
    (values, note)
}

/// 10th percentile (nearest rank) of 50 ms RMS levels in dBFS.
fn noise_floor(chans: &[Vec<f64>], rate: f64) -> Result<f64, String> {
    let n = chans.first().map_or(0, Vec::len);
    let len = ((0.05 * rate).round() as usize).max(1);
    if n < len {
        return Err("shorter than one 50 ms frame".into());
    }
    let pooled = chans.len() as f64 * len as f64;
    let mut levels: Vec<f64> = (0..=n - len)
        .step_by(len)
        .map(|start| {
            let sq: f64 = chans
                .iter()
                .map(|x| x[start..start + len].iter().map(|v| v * v).sum::<f64>())
                .sum();
            db10(sq / pooled).unwrap_or(f64::NEG_INFINITY)
        })
        .collect();
    levels.sort_by(|a, b| a.total_cmp(b));
    let rank = ((0.10 * levels.len() as f64).ceil() as usize).max(1) - 1;
    let v = levels[rank];
    if v.is_finite() {
        Ok(v)
    } else {
        Err(
            "more than 10% of the 50 ms frames are digital silence, so the 10th percentile is -inf"
                .into(),
        )
    }
}

const HUM_N: usize = 8192;
const HUM_HOP: usize = 4096;
const HUM_MIN_DB: f64 = 6.0;

/// Mean power spectrum over the file, channels pooled, with 8192-point frames.
fn hum_power(chans: &[Vec<f64>]) -> Option<Vec<f64>> {
    let n = chans.first().map_or(0, Vec::len);
    if n < HUM_N {
        return None;
    }
    let mut acc = vec![0.0f64; HUM_N / 2 + 1];
    let mut frames = 0usize;
    for x in chans {
        for start in (0..=n - HUM_N).step_by(HUM_HOP) {
            for (a, m) in acc
                .iter_mut()
                .zip(magnitude_spectrum(&x[start..start + HUM_N], HUM_N))
            {
                *a += m * m;
            }
            frames += 1;
        }
    }
    Some(acc.into_iter().map(|a| a / frames as f64).collect())
}

/// Level of the peak bin nearest `f` over the mean of bins 4 to 8 either side, in dB.
/// `None` when the bin is too close to DC or Nyquist to compare.
fn ratio_db(p: &[f64], f: f64, rate: f64) -> Option<f64> {
    let k = (f * HUM_N as f64 / rate).round() as usize;
    if k < 8 || k + 8 > HUM_N / 2 {
        return None;
    }
    let peak = p[k - 1..=k + 1].iter().copied().fold(0.0, f64::max);
    let around: Vec<f64> = p[k - 8..=k - 4]
        .iter()
        .chain(&p[k + 4..=k + 8])
        .copied()
        .collect();
    let base = around.iter().sum::<f64>() / around.len() as f64;
    (peak > 0.0 && base > 0.0).then(|| 10.0 * (peak / base).log10())
}

/// Mains hum at 50 or 60 Hz, and the harmonics checked as evidence.
fn hum(chans: &[Vec<f64>], rate: f64) -> (Value, Value) {
    // Hum is a steady-state property. A short sound with a low note in it (a 55 Hz thump)
    // leaks into the 60 Hz bin and reads as hum, so under two seconds nothing is claimed.
    if (chans.first().map_or(0, Vec::len) as f64) < 2.0 * rate {
        return (
            json!({
                "hz": null,
                "level_db_over_neighbours": null,
                "checked_fundamental_hz": null,
                "harmonics_db_over_neighbours": null,
            }),
            json!("shorter than 2 s; hum is steady-state and a low note would be mistaken for it"),
        );
    }
    let Some(p) = hum_power(chans) else {
        return (
            json!({
                "hz": null,
                "level_db_over_neighbours": null,
                "checked_fundamental_hz": null,
                "harmonics_db_over_neighbours": null,
            }),
            json!("shorter than one 8192-sample frame"),
        );
    };
    let candidates = [50.0f64, 60.0];
    let scored: Vec<(f64, f64)> = candidates
        .iter()
        .filter_map(|&f| ratio_db(&p, f, rate).map(|l| (f, l)))
        .collect();
    let strongest = scored.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1));
    let detected = scored
        .iter()
        .copied()
        .filter(|&(_, l)| l >= HUM_MIN_DB)
        .max_by(|a, b| a.1.total_cmp(&b.1));
    let (hz, level) = match detected {
        Some((f, l)) => (Some(f), Some(l)),
        None => (None, strongest.map(|s| s.1)),
    };
    let checked = detected.or(strongest).map(|s| s.0);
    let harmonic = |h: f64| checked.and_then(|f| ratio_db(&p, h * f, rate));
    (
        json!({
            "hz": hz,
            "level_db_over_neighbours": num(level, 2),
            "checked_fundamental_hz": checked,
            "harmonics_db_over_neighbours": {
                "2nd": num(harmonic(2.0), 2),
                "3rd": num(harmonic(3.0), 2),
            },
        }),
        Value::Null,
    )
}

/// Spectral-flux onsets on the channel mean. Returns onset times in seconds.
fn onsets(wav: &Wav) -> Result<Vec<f64>, String> {
    const FRAME: usize = 512;
    let rate = f64::from(wav.sample_rate);
    let ch = usize::from(wav.channels.max(1));
    let n = wav.frames();
    if n < FRAME {
        return Err("shorter than one 512-sample frame".into());
    }
    let hop = ((rate * 0.0025).round() as usize).max(1);
    let count = (n - FRAME) / hop + 1;

    let mut flux = Vec::with_capacity(count);
    let mut frame = vec![0.0f64; FRAME];
    let mut prev = vec![0.0f64; FRAME / 2 + 1];
    for t in 0..count {
        let start = t * hop;
        for (j, slot) in frame.iter_mut().enumerate() {
            let base = (start + j) * ch;
            *slot = wav.samples[base..base + ch]
                .iter()
                .map(|&s| f64::from(s))
                .sum::<f64>()
                / ch as f64;
        }
        let logs: Vec<f64> = magnitude_spectrum(&frame, FRAME)
            .iter()
            .map(|m| (1.0 + 100.0 * m).ln())
            .collect();
        let f = if t == 0 {
            0.0
        } else {
            logs.iter().zip(&prev).map(|(a, b)| (a - b).max(0.0)).sum()
        };
        flux.push(f);
        prev = logs;
    }

    let len = flux.len();
    let mean_flux = flux.iter().sum::<f64>() / len as f64;
    let half = ((0.5 * rate) / hop as f64).round() as usize;
    let mut scratch = Vec::with_capacity(2 * half + 1);
    let mut threshold = Vec::with_capacity(len);
    for t in 0..len {
        scratch.clear();
        scratch.extend_from_slice(&flux[t.saturating_sub(half)..(t + half + 1).min(len)]);
        let mid = scratch.len() / 2;
        scratch.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
        threshold.push(1.5 * scratch[mid] + 0.05 * mean_flux);
    }

    let reach = ((0.05 * rate) / hop as f64).round().max(1.0) as usize;
    let mut times = Vec::new();
    for (t, &f) in flux.iter().enumerate().skip(1) {
        if f <= 0.0 || f <= threshold[t] {
            continue;
        }
        let lo = t.saturating_sub(reach);
        let hi = (t + reach + 1).min(len);
        // Strict on the left, non-strict on the right, so a plateau yields one onset.
        let is_peak = flux[lo..t].iter().all(|&g| g < f) && flux[t + 1..hi].iter().all(|&g| g <= f);
        if is_peak {
            times.push((t * hop + FRAME / 2) as f64 / rate);
        }
    }
    Ok(times)
}

// ---------------------------------------------------------------------------------------------
// Stereo
// ---------------------------------------------------------------------------------------------

/// (width, mono_compat). Both are null unless the audio is exactly two channels.
fn stereo(chans: &[Vec<f64>]) -> (Value, Value) {
    let n = chans.first().map_or(0, Vec::len);
    if chans.len() != 2 || n == 0 {
        return (Value::Null, Value::Null);
    }
    let (l, r) = (&chans[0], &chans[1]);
    let (mut ll, mut rr, mut lr, mut mid, mut side) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for (&a, &b) in l.iter().zip(r) {
        ll += a * a;
        rr += b * b;
        lr += a * b;
        let (m, s) = ((a + b) / 2.0, (a - b) / 2.0);
        mid += m * m;
        side += s * s;
    }
    let corr = (ll > 0.0 && rr > 0.0).then(|| lr / (ll * rr).sqrt());
    let ms = db10(mid / side);
    let mono_rms = (mid / n as f64).sqrt();
    let avg_rms = ((ll / n as f64).sqrt() + (rr / n as f64).sqrt()) / 2.0;
    let loss = (mono_rms > 0.0 && avg_rms > 0.0).then(|| 20.0 * (avg_rms / mono_rms).log10());
    let cancels = mono_rms == 0.0 && avg_rms > 0.0;

    let width = json!({
        "inter_channel_correlation": num(corr, 4),
        "inter_channel_correlation_reason": if corr.is_none() { json!("one channel is silent") } else { Value::Null },
        "mid_side_energy_ratio_db": num(ms, 2),
        "mid_side_energy_ratio_reason": if ms.is_none() {
            json!("mid or side energy is zero (identical or fully inverted channels), so the ratio is unbounded")
        } else {
            Value::Null
        },
    });
    let mono_compat = json!({
        "mono_compat_loss_db": num(loss, 2),
        "mono_compat_loss_reason": if loss.is_some() {
            Value::Null
        } else if cancels {
            json!("(L+R)/2 cancels to exact silence, so the drop is unbounded")
        } else {
            json!("one channel is silent")
        },
        "mono_cancels": cancels,
        "method": "20 log10 of mean(RMS(L), RMS(R)) over RMS((L+R)/2); positive means the mono fold-down is quieter",
    });
    (width, mono_compat)
}

/// Tempo, beat grid and bars (4/4 assumed) of the first 180 s, from the shape module's tracker.
fn pulse_of(chans: &[Vec<f64>], rate: f64) -> Value {
    let n = chans.first().map_or(0, Vec::len).min((180.0 * rate) as usize);
    let mono: Vec<f64> = (0..n).map(|i| chans.iter().map(|c| c[i]).sum::<f64>() / chans.len().max(1) as f64).collect();
    match crate::shape::pulse(&mono, rate) {
        Some(p) => {
            let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
            json!({
                "bpm": (p.bpm * 10.0).round() / 10.0,
                "bar_s": r3(4.0 * 60.0 / p.bpm),
                "confidence": (p.confidence * 100.0).round() / 100.0,
                "beats": p.beats.len(),
                "first_beats": p.beats.iter().take(8).map(|b| r3(*b)).collect::<Vec<_>>(),
                "downbeats": p.downbeats.iter().map(|b| r3(*b)).collect::<Vec<_>>(),
                "method": "spectral-flux onsets (1024/512) above a 0.5 s local mean, autocorrelation 60-190 BPM with a log prior at 120, grid phase by onset energy, bars by low-band (<200 Hz) energy, 4/4 assumed",
                "trust": if p.confidence >= 4.0 { "measured" } else { "low: confirm against the score or a click before cutting to it" },
                "known_limit": "orchestral and rubato cues are often read at a related tempo (2/3, 1/2, 3/2); measured on v7's Arctic cue (hand-measured 144.7 BPM) it is not reliable",
            })
        }
        None => json!({
            "bpm": null,
            "reason": "no steady pulse: free time, a held pad, a riser or too short (needs 4 s)",
        }),
    }
}

// ---------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SampleFormat;
    use std::f64::consts::TAU;

    fn tone(rate: u32, hz: f64, amp: f64, secs: f64, phase: f64) -> Vec<f32> {
        let r = f64::from(rate);
        (0..(r * secs) as usize)
            .map(|i| (amp * (TAU * hz * i as f64 / r + phase).sin()) as f32)
            .collect()
    }

    fn mono(rate: u32, samples: Vec<f32>) -> Wav {
        Wav {
            sample_rate: rate,
            channels: 1,
            bits: 32,
            format: SampleFormat::Float,
            samples,
        }
    }

    fn stereo_wav(rate: u32, l: &[f32], r: &[f32]) -> Wav {
        Wav {
            sample_rate: rate,
            channels: 2,
            bits: 32,
            format: SampleFormat::Float,
            samples: l.iter().zip(r).flat_map(|(&a, &b)| [a, b]).collect(),
        }
    }

    /// Deterministic uniform noise in [-1, 1).
    fn noise(seed: &mut u64) -> f64 {
        *seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((*seed >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0
    }

    fn f(v: &Value, key: &str) -> f64 {
        v[key]
            .as_f64()
            .unwrap_or_else(|| panic!("{key} is not a number: {}", v[key]))
    }

    #[test]
    fn a_sine_lands_in_its_octave_band_at_its_rms() {
        let r = hear(&mono(48_000, tone(48_000, 1000.0, 0.5, 2.0, 0.0)));
        let bands = r["bands"].as_array().unwrap();
        let loudest = bands
            .iter()
            .max_by(|a, b| {
                let key = |v: &Value| v["db"].as_f64().unwrap_or(f64::NEG_INFINITY);
                key(a).total_cmp(&key(b))
            })
            .unwrap();
        assert_eq!(loudest["centre_hz"].as_f64(), Some(1000.0), "{r}");
        // RMS of a 0.5 sine is 0.354, which is -9.03 dBFS.
        let db = f(loudest, "db");
        assert!((db - -9.03).abs() < 0.3, "1 kHz band read {db}");
        assert!(f(&r, "true_peak_dbtp") >= f(&r, "sample_peak_dbfs"));
    }

    #[test]
    fn true_peak_of_997_hz_is_its_amplitude_within_a_tenth_of_a_db() {
        let amp = 0.7;
        let r = hear(&mono(48_000, tone(48_000, 997.0, amp, 1.0, 0.3)));
        let tp = f(&r, "true_peak_dbtp");
        let want = 20.0 * amp.log10();
        assert!((tp - want).abs() < 0.1, "true peak {tp}, want {want}");
        assert!(tp >= f(&r, "sample_peak_dbfs"));
    }

    #[test]
    fn the_true_peak_wrapper_matches_the_report() {
        let w = mono(48_000, tone(48_000, 997.0, 0.7, 1.0, 0.3));
        let direct = true_peak_dbtp(&w).expect("a sine has a peak");
        let reported = f(&hear(&w), "true_peak_dbtp");
        assert!((direct - reported).abs() < 0.01, "{direct} vs {reported}");
        assert!(true_peak_dbtp(&mono(48_000, vec![0.0; 480])).is_none());
    }

    #[test]
    fn an_inter_sample_peak_is_above_the_sample_peak() {
        // A quarter-rate sine at 45 degrees: every sample is 0.9 in magnitude, but the
        // waveform peaks between them at 0.9 / sin(45 deg), about 1.27.
        let amp = 0.9 / (PI / 4.0).sin();
        let s: Vec<f32> = (0..256)
            .map(|i| (amp * (PI / 2.0 * i as f64 + PI / 4.0).sin()) as f32)
            .collect();
        let r = hear(&mono(48_000, s));
        let sample = f(&r, "sample_peak_dbfs");
        let tp = f(&r, "true_peak_dbtp");
        assert!((sample - -0.915).abs() < 0.05, "sample peak {sample}");
        assert!(
            tp > sample + 2.0,
            "true {tp} should exceed sample {sample} by about 3 dB"
        );
        assert!(
            tp < sample + 3.5,
            "true {tp} is too far above sample {sample}"
        );
    }

    #[test]
    fn sixty_hertz_hum_under_noise_is_detected_as_sixty() {
        let mut seed = 7u64;
        let s: Vec<f32> = (0..6 * 48_000)
            .map(|i| {
                let hum = 0.05 * (TAU * 60.0 * i as f64 / 48_000.0).sin();
                (hum + 0.01 * noise(&mut seed)) as f32
            })
            .collect();
        let r = hear(&mono(48_000, s));
        assert_eq!(r["hum"]["hz"].as_f64(), Some(60.0), "{}", r["hum"]);
        assert!(
            f(&r["hum"], "level_db_over_neighbours") > 10.0,
            "{}",
            r["hum"]
        );
    }

    #[test]
    fn identical_channels_correlate_and_inverted_channels_cancel() {
        let m = tone(48_000, 440.0, 0.3, 1.0, 0.0);
        let same = hear(&stereo_wav(48_000, &m, &m));
        assert!(f(&same["width"], "inter_channel_correlation") > 0.999);
        assert!(f(&same["mono_compat"], "mono_compat_loss_db").abs() < 0.01);

        let inverted: Vec<f32> = m.iter().map(|x| -x).collect();
        let opp = hear(&stereo_wav(48_000, &m, &inverted));
        assert!(f(&opp["width"], "inter_channel_correlation") < -0.999);
        assert_eq!(opp["mono_compat"]["mono_cancels"], json!(true));
        assert!(opp["mono_compat"]["mono_compat_loss_db"].is_null());
        assert!(opp["mono_compat"]["mono_compat_loss_reason"].is_string());
    }

    #[test]
    fn three_clicks_half_a_second_apart_give_three_onsets() {
        let mut s = vec![0.0f32; 2 * 48_000 + 24_000];
        for at in [24_000usize, 48_000, 72_000] {
            s[at] = 0.9;
        }
        let r = hear(&mono(48_000, s));
        let got: Vec<f64> = r["onsets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        assert_eq!(got.len(), 3, "{got:?}");
        for (g, want) in got.iter().zip([0.5, 1.0, 1.5]) {
            assert!(
                (g - want).abs() < 0.02,
                "onset {g} not within 20 ms of {want}"
            );
        }
    }

    #[test]
    fn a_constant_tone_has_no_loudness_range() {
        let r = hear(&mono(48_000, tone(48_000, 1000.0, 0.1, 6.0, 0.0)));
        let lra = f(&r, "loudness_range_lu");
        assert!(lra < 0.1, "constant tone LRA {lra}");
    }

    #[test]
    fn a_ten_db_step_gives_a_clear_loudness_range() {
        let quiet = tone(48_000, 1000.0, 0.1, 4.0, 0.0);
        let loud = tone(48_000, 1000.0, 0.1 * 10f64.powf(10.0 / 20.0), 4.0, 0.0);
        let mut s = quiet;
        s.extend(loud);
        let r = hear(&mono(48_000, s));
        let lra = f(&r, "loudness_range_lu");
        assert!(lra > 5.0, "10 dB step LRA {lra}");
    }

    #[test]
    fn a_tone_has_no_pulse_and_says_why() {
        let r = hear(&mono(48_000, tone(48_000, 440.0, 0.1, 4.0, 0.0)));
        assert!(r["pulse"]["bpm"].is_null());
        assert!(r["pulse"]["reason"].as_str().unwrap().contains("no steady pulse"));
    }

    #[test]
    fn not_measured_lists_what_is_not_implemented() {
        let r = hear(&mono(48_000, tone(48_000, 440.0, 0.1, 1.0, 0.0)));
        let listed: Vec<&str> = r["not_measured"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(
            listed,
            [
                "vad",
                "diarisation",
                "word_timings",
                "key",
                "sections",
                "reverb"
            ]
        );
    }

    #[test]
    fn noise_floor_of_steady_noise_is_its_level() {
        // Alternating +-0.01 gives a mean square of 1e-4 in every frame: -40 dBFS.
        let s: Vec<f32> = (0..48_000)
            .map(|i| if i % 2 == 0 { 0.01 } else { -0.01 })
            .collect();
        let r = hear(&mono(48_000, s));
        let nf = f(&r, "noise_floor_dbfs");
        assert!((nf - -40.0).abs() < 0.01, "noise floor {nf}");
    }

    #[test]
    fn empty_audio_reports_nulls_without_panicking() {
        let w = Wav {
            sample_rate: 48_000,
            channels: 2,
            bits: 32,
            format: SampleFormat::Float,
            samples: Vec::new(),
        };
        let r = hear(&w);
        assert!(r["true_peak_dbtp"].is_null());
        assert!(r["loudness_range_lu"].is_null());
        assert!(r["width"].is_null());
        assert_eq!(r["onsets"].as_array().unwrap().len(), 0);
    }
}
