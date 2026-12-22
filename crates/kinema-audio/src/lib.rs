//! Audio the engine can measure honestly: WAV in, numbers out.
//!
//! Agents cannot hear, so this crate is the ear. It decodes PCM and float WAV with no
//! dependencies and reports what it measured, with each number labelled for what it is:
//!
//! - `sample_peak_dbfs` is the largest sample, **not** a true peak (no oversampling).
//! - `rms_dbfs` is a plain unweighted RMS over every channel.
//! - `lufs_integrated` is ITU-R BS.1770-4 K-weighted, gated loudness (absolute gate
//!   -70 LUFS, relative gate -10 LU), the same number a broadcast meter reads.
//!
//! The two loudness figures are different quantities and are never conflated.

// `as_chunks` needs Rust 1.88; the workspace MSRV is 1.80.
#![allow(unknown_lints, clippy::chunks_exact_to_as_chunks)]

pub mod chain;
pub mod clean;
pub mod containers;
pub mod convolve;
pub mod dsp;
pub mod musicfit;
pub mod fingerprint;
pub mod hear;
pub mod import;
pub mod master;
pub mod mix;
pub mod pick;
pub mod players;
pub mod shape;
pub mod spatial;
pub mod unmask;
pub mod revs;
pub mod room;
pub mod score;
pub mod sfx_lib;
pub mod lips;
pub mod speech;
pub mod sync;
pub mod takes;
pub mod textedit;
pub mod stage;
pub mod surround;
pub mod synth;
pub mod timeline;
pub mod wavwrite;

use serde_json::{json, Value};

/// A failure to read audio, shaped like every other Kinema error.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioError {
    pub code: &'static str,
    pub message: String,
    pub hint: &'static str,
}

impl AudioError {
    fn new(code: &'static str, message: impl Into<String>, hint: &'static str) -> Self {
        Self {
            code,
            message: message.into(),
            hint,
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "code": self.code,
            "message": self.message,
            "hint": self.hint,
            "fix_op": null,
            "doc": "docs/PLAN.md#audio",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleFormat {
    Pcm,
    Float,
}

/// Decoded audio: interleaved samples scaled to nominal full scale of 1.0.
#[derive(Debug, Clone)]
pub struct Wav {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits: u16,
    pub format: SampleFormat,
    /// Interleaved, `frames * channels` long.
    pub samples: Vec<f32>,
}

impl Wav {
    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels.max(1) as usize
    }

    pub fn duration(&self) -> f64 {
        self.frames() as f64 / self.sample_rate as f64
    }
}

fn u16le(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32le(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn corrupt(message: &str) -> AudioError {
    AudioError::new(
        "audio-corrupt",
        message,
        "the file is truncated or not a real WAV",
    )
}

/// Decode a RIFF/WAVE file: PCM 8/16/24/32 bit, IEEE float 32/64 bit, plain or
/// `WAVE_FORMAT_EXTENSIBLE`. A data chunk whose declared size overruns the file (a stream
/// that was never finalised) is clamped to what is actually there; a trailing partial frame
/// is dropped.
pub fn parse_wav(bytes: &[u8]) -> Result<Wav, AudioError> {
    if bytes.len() < 12 {
        return Err(AudioError::new(
            "audio-not-wav",
            "file is shorter than a RIFF header",
            "only RIFF/WAVE files are read in this build",
        ));
    }
    match &bytes[0..4] {
        b"RIFF" => {}
        b"RF64" => {
            return Err(AudioError::new(
                "audio-unsupported",
                "RF64 (files over 4 GiB) is not read in this build",
                "split the file or convert to a plain RIFF WAV",
            ))
        }
        _ => {
            return Err(AudioError::new(
                "audio-not-wav",
                "missing RIFF signature",
                "only RIFF/WAVE files are read in this build; convert mp3/flac/ogg to wav first",
            ))
        }
    }
    if &bytes[8..12] != b"WAVE" {
        return Err(AudioError::new(
            "audio-not-wav",
            "RIFF container is not WAVE",
            "only RIFF/WAVE files are read in this build",
        ));
    }

    let mut fmt: Option<(u16, u16, u32, u16)> = None; // tag, channels, rate, bits
    let mut data: Option<&[u8]> = None;
    let mut at = 12usize;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32le(bytes, at + 4) as usize;
        let body = at + 8;
        let end = body.saturating_add(size).min(bytes.len());
        match id {
            b"fmt " => {
                if end - body < 16 {
                    return Err(corrupt("fmt chunk is shorter than 16 bytes"));
                }
                let mut tag = u16le(bytes, body);
                let channels = u16le(bytes, body + 2);
                let rate = u32le(bytes, body + 4);
                let bits = u16le(bytes, body + 14);
                if tag == 0xFFFE {
                    if end - body < 26 {
                        return Err(corrupt("extensible fmt chunk is too short"));
                    }
                    tag = u16le(bytes, body + 24);
                }
                fmt = Some((tag, channels, rate, bits));
            }
            b"data" => {
                data = Some(&bytes[body..end]);
                if fmt.is_some() {
                    break;
                }
            }
            _ => {}
        }
        // Chunks are word aligned.
        at = body.saturating_add(size).saturating_add(size & 1);
    }

    let Some((tag, channels, rate, bits)) = fmt else {
        return Err(corrupt("no fmt chunk"));
    };
    let Some(data) = data else {
        return Err(corrupt("no data chunk"));
    };
    if channels == 0 || rate == 0 {
        return Err(corrupt("zero channels or zero sample rate"));
    }
    let format = match (tag, bits) {
        (1, 8 | 16 | 24 | 32) => SampleFormat::Pcm,
        (3, 32 | 64) => SampleFormat::Float,
        _ => {
            return Err(AudioError::new(
                "audio-unsupported",
                format!("format tag {tag} at {bits} bits is not read in this build"),
                "supported: PCM 8/16/24/32 bit and IEEE float 32/64 bit; compressed WAV (ADPCM, mu-law) must be converted first",
            ))
        }
    };

    let width = (bits / 8) as usize;
    let frame_bytes = width * channels as usize;
    let usable = data.len() - data.len() % frame_bytes;
    let data = &data[..usable];
    let mut samples = Vec::with_capacity(usable / width);
    match (format, bits) {
        (SampleFormat::Pcm, 8) => {
            // 8-bit WAV is unsigned, centred on 128.
            samples.extend(data.iter().map(|&b| (b as f32 - 128.0) / 128.0));
        }
        (SampleFormat::Pcm, 16) => {
            for c in data.chunks_exact(2) {
                samples.push(i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0);
            }
        }
        (SampleFormat::Pcm, 24) => {
            for c in data.chunks_exact(3) {
                // Sign-extend by placing the 24 bits in the top of an i32.
                let v = i32::from_le_bytes([0, c[0], c[1], c[2]]) >> 8;
                samples.push(v as f32 / 8_388_608.0);
            }
        }
        (SampleFormat::Pcm, _) => {
            for c in data.chunks_exact(4) {
                let v = i32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                samples.push((v as f64 / 2_147_483_648.0) as f32);
            }
        }
        (SampleFormat::Float, 32) => {
            for c in data.chunks_exact(4) {
                samples.push(f32::from_le_bytes([c[0], c[1], c[2], c[3]]));
            }
        }
        (SampleFormat::Float, _) => {
            for c in data.chunks_exact(8) {
                let v = f64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
                samples.push(v as f32);
            }
        }
    }
    Ok(Wav {
        sample_rate: rate,
        channels,
        bits,
        format,
        samples,
    })
}

/// dBFS of a linear amplitude, `None` for digital silence.
fn dbfs(x: f64) -> Option<f64> {
    (x > 0.0).then(|| 20.0 * x.log10())
}

fn round(x: f64, places: i32) -> f64 {
    let k = 10f64.powi(places);
    (x * k).round() / k
}

#[derive(Debug, Clone, Copy)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
}

impl Biquad {
    fn apply(&self, x: impl Iterator<Item = f64>) -> Vec<f64> {
        let (mut z1, mut z2) = (0.0f64, 0.0f64);
        x.map(|x| {
            let y = self.b[0] * x + z1;
            z1 = self.b[1] * x - self.a[0] * y + z2;
            z2 = self.b[2] * x - self.a[1] * y;
            y
        })
        .collect()
    }
}

/// BS.1770 stage 1 (head-related shelf) and stage 2 (RLB high-pass) for any sample rate,
/// derived from the analogue prototypes the standard's 48 kHz coefficients come from.
fn k_weighting(rate: f64) -> (Biquad, Biquad) {
    use std::f64::consts::PI;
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

/// Channel weights from BS.1770 for a WAV channel order, and whether the layout was
/// assumed. 1, 2 and 3 channels are weighted flat; 6 is read as L R C LFE Ls Rs (LFE
/// excluded, surrounds +1.5 dB). Anything else is weighted flat and flagged as assumed.
fn channel_weights(channels: usize) -> (Vec<f64>, bool) {
    match channels {
        1..=3 => (vec![1.0; channels], false),
        6 => (vec![1.0, 1.0, 1.0, 0.0, 1.41, 1.41], false),
        // Only speakers beside the listener weigh more; those behind and above do not (BS.1770-4, table 4).
        8 => (vec![1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.41, 1.41], false),
        12 => (vec![1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.41, 1.41, 1.0, 1.0, 1.0, 1.0], false),
        n => (vec![1.0; n], true),
    }
}

/// Integrated loudness in LUFS (BS.1770-4: 400 ms blocks, 75% overlap, -70 LUFS absolute
/// gate, -10 LU relative gate). `None` when the audio is shorter than one block or every
/// block is gated out.
pub fn integrated_lufs(wav: &Wav) -> Option<f64> {
    let ch = wav.channels as usize;
    let rate = wav.sample_rate as f64;
    let step = ((rate * 0.1).round() as usize).max(1);
    let n = wav.frames();
    if n < step * 4 {
        return None;
    }
    let (shelf, high_pass) = k_weighting(rate);
    let (weights, _) = channel_weights(ch);

    // Mean weighted square per 100 ms step, summed across channels.
    let steps = n / step;
    let mut seg = vec![0.0f64; steps];
    for (c, &w) in weights.iter().enumerate() {
        if w == 0.0 {
            continue;
        }
        let x = wav.samples.chunks_exact(ch).map(|f| f[c] as f64);
        let y = high_pass.apply(shelf.apply(x).into_iter());
        for (s, slot) in seg.iter_mut().enumerate() {
            let sum: f64 = y[s * step..(s + 1) * step].iter().map(|v| v * v).sum();
            *slot += w * sum / step as f64;
        }
    }

    // A 400 ms block is four consecutive 100 ms steps (75% overlap).
    let blocks: Vec<f64> = (0..=steps - 4)
        .map(|i| seg[i..i + 4].iter().sum::<f64>() / 4.0)
        .collect();
    let lufs = |e: f64| -0.691 + 10.0 * e.log10();

    let above_abs: Vec<f64> = blocks
        .iter()
        .copied()
        .filter(|&e| e > 0.0 && lufs(e) > -70.0)
        .collect();
    if above_abs.is_empty() {
        return None;
    }
    let mean_abs = above_abs.iter().sum::<f64>() / above_abs.len() as f64;
    let relative = lufs(mean_abs) - 10.0;
    let kept: Vec<f64> = above_abs
        .into_iter()
        .filter(|&e| lufs(e) > relative)
        .collect();
    if kept.is_empty() {
        return None;
    }
    Some(lufs(kept.iter().sum::<f64>() / kept.len() as f64))
}

/// Momentary loudness in LUFS: BS.1770-4 K-weighting over the whole file, ungated. Unlike
/// [`integrated_lufs`] it has no 400 ms minimum, so a 40 ms tick can be levelled against a hit.
/// `None` for silence.
pub fn momentary_lufs(wav: &Wav) -> Option<f64> {
    let ch = wav.channels as usize;
    let rate = wav.sample_rate as f64;
    if ch == 0 || wav.frames() == 0 {
        return None;
    }
    let (shelf, high_pass) = k_weighting(rate);
    let (weights, _) = channel_weights(ch);
    let mut energy = 0.0f64;
    for (c, &w) in weights.iter().enumerate() {
        if w == 0.0 {
            continue;
        }
        let x = wav.samples.chunks_exact(ch).map(|f| f[c] as f64);
        let y = high_pass.apply(shelf.apply(x).into_iter());
        let sum: f64 = y.iter().map(|v| v * v).sum();
        energy += w * sum / wav.frames() as f64;
    }
    if energy <= 0.0 || !energy.is_finite() {
        return None;
    }
    let lufs = -0.691 + 10.0 * energy.log10();
    (lufs > -70.0).then_some(lufs)
}

/// Everything `kin audio info` reports, as one bounded JSON bundle.
pub fn analyze(wav: &Wav) -> Value {
    let ch = wav.channels as usize;
    let frames = wav.frames();

    let mut ch_peak = vec![0.0f64; ch];
    let mut ch_sum = vec![0.0f64; ch];
    let mut ch_sq = vec![0.0f64; ch];
    let (mut clipped, mut clip_runs, mut run) = (0usize, 0usize, 0usize);
    for frame in wav.samples.chunks_exact(ch) {
        let mut clipping_here = false;
        for (c, &s) in frame.iter().enumerate() {
            let s = s as f64;
            let a = s.abs();
            if a > ch_peak[c] {
                ch_peak[c] = a;
            }
            ch_sum[c] += s;
            ch_sq[c] += s * s;
            if a >= 0.9999 {
                clipped += 1;
                clipping_here = true;
            }
        }
        if clipping_here {
            run += 1;
        } else {
            if run >= 3 {
                clip_runs += 1;
            }
            run = 0;
        }
    }
    if run >= 3 {
        clip_runs += 1;
    }
    let peak = ch_peak.iter().copied().fold(0.0, f64::max);
    let n = frames.max(1) as f64;
    let total_sq: f64 = ch_sq.iter().sum();
    let rms = (total_sq / (n * ch as f64)).sqrt();
    let dc: Vec<f64> = ch_sum.iter().map(|s| round(s / n, 6)).collect();

    // Silence at either end, against a -60 dBFS floor on the loudest channel of each frame.
    let floor = 10f64.powf(-60.0 / 20.0);
    let loud = |frame: &[f32]| frame.iter().any(|s| (*s as f64).abs() > floor);
    let lead = wav.samples.chunks_exact(ch).position(loud);
    let trail = wav.samples.chunks_exact(ch).rev().position(loud);
    let rate = wav.sample_rate as f64;
    let (leading, trailing) = match (lead, trail) {
        (Some(l), Some(t)) => (round(l as f64 / rate, 3), round(t as f64 / rate, 3)),
        _ => (round(wav.duration(), 3), round(wav.duration(), 3)),
    };

    let (_, layout_assumed) = channel_weights(ch);
    let lufs = integrated_lufs(wav);
    json!({
        "format": match wav.format { SampleFormat::Pcm => "pcm", SampleFormat::Float => "float" },
        "bits": wav.bits,
        "sample_rate": wav.sample_rate,
        "channels": wav.channels,
        "frames": frames,
        "duration": round(wav.duration(), 6),
        "sample_peak_dbfs": dbfs(peak).map(|d| round(d, 2)),
        "channel_sample_peak_dbfs": ch_peak.iter().map(|p| dbfs(*p).map(|d| round(d, 2))).collect::<Vec<_>>(),
        "rms_dbfs": dbfs(rms).map(|d| round(d, 2)),
        "lufs_integrated": lufs.map(|l| round(l, 2)),
        "lufs_note": if lufs.is_none() {
            "null: under 400 ms, silent, or every block gated out"
        } else {
            "ITU-R BS.1770-4, K-weighted, gated; this is the broadcast loudness number, rms_dbfs is not"
        },
        "loudness_range": "not in this output; `kin audio hear` measures it",
        "true_peak": "not in this output; sample_peak_dbfs is the largest sample, which can sit below the reconstructed peak; `kin audio hear` estimates true peak",
        "dc_offset": dc,
        "clipped_samples": clipped,
        "clip_runs": clip_runs,
        "leading_silence": leading,
        "trailing_silence": trailing,
        "channel_layout_assumed": layout_assumed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(rate: u32, channels: u16, bits: u16, tag: u16, data: &[u8]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&tag.to_le_bytes());
        b.extend_from_slice(&channels.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * channels as u32 * (bits as u32 / 8)).to_le_bytes());
        b.extend_from_slice(&(channels * (bits / 8)).to_le_bytes());
        b.extend_from_slice(&bits.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(data.len() as u32).to_le_bytes());
        b.extend_from_slice(data);
        b
    }

    /// Build a 16-bit PCM WAV in memory.
    fn wav_bytes(rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
        let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        header(rate, channels, 16, 1, &data)
    }

    fn sine(rate: u32, hz: f64, amp: f64, secs: f64) -> Vec<f32> {
        (0..(rate as f64 * secs) as usize)
            .map(|i| (amp * (std::f64::consts::TAU * hz * i as f64 / rate as f64).sin()) as f32)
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

    fn stereo(rate: u32, m: &[f32]) -> Wav {
        Wav {
            sample_rate: rate,
            channels: 2,
            bits: 32,
            format: SampleFormat::Float,
            samples: m.iter().flat_map(|&s| [s, s]).collect(),
        }
    }

    #[test]
    fn decodes_sixteen_bit_pcm() {
        let w = parse_wav(&wav_bytes(
            48_000,
            2,
            &[0, 0, 16384, -16384, i16::MIN, i16::MAX],
        ))
        .unwrap();
        assert_eq!((w.sample_rate, w.channels, w.frames()), (48_000, 2, 3));
        assert_eq!(w.samples[2], 0.5);
        assert_eq!(w.samples[3], -0.5);
        assert_eq!(w.samples[4], -1.0);
    }

    #[test]
    fn sign_extends_twenty_four_bit() {
        // -1 LSB and +half scale.
        let b = header(48_000, 1, 24, 1, &[0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x40]);
        let w = parse_wav(&b).unwrap();
        assert!(w.samples[0] < 0.0 && w.samples[0] > -1e-6);
        assert!((w.samples[1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn decodes_float_and_eight_bit() {
        let f: Vec<u8> = [0.25f32, -0.5]
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        let w = parse_wav(&header(8_000, 1, 32, 3, &f)).unwrap();
        assert_eq!(w.samples, vec![0.25, -0.5]);
        let w = parse_wav(&header(8_000, 1, 8, 1, &[128, 255, 0])).unwrap();
        assert_eq!(w.samples[0], 0.0);
        assert!(w.samples[1] > 0.99);
        assert_eq!(w.samples[2], -1.0);
    }

    #[test]
    fn clamps_an_unfinalised_data_chunk_and_drops_a_partial_frame() {
        let mut b = wav_bytes(8_000, 1, &[1000, 2000, 3000]);
        let at = b.len() - 6 - 4;
        b[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        b.push(0x7F); // half a sample
        let w = parse_wav(&b).unwrap();
        assert_eq!(w.frames(), 3);
    }

    #[test]
    fn refuses_what_it_cannot_read_with_a_code() {
        assert_eq!(
            parse_wav(b"hello world, not a wav").unwrap_err().code,
            "audio-not-wav"
        );
        assert_eq!(parse_wav(b"RIFF").unwrap_err().code, "audio-not-wav");
        assert_eq!(
            parse_wav(&header(8_000, 1, 4, 2, &[0, 0]))
                .unwrap_err()
                .code,
            "audio-unsupported"
        );
        let mut b = wav_bytes(8_000, 1, &[0, 0]);
        b.truncate(30);
        assert_eq!(parse_wav(&b).unwrap_err().code, "audio-corrupt");
    }

    #[test]
    fn peak_and_rms_of_a_sine_are_what_the_maths_says() {
        let w = stereo(48_000, &sine(48_000, 1000.0, 0.5, 2.0));
        let r = analyze(&w);
        assert_eq!(r["sample_peak_dbfs"], json!(-6.02));
        // RMS of a sine is amplitude / sqrt 2: -6.02 - 3.01.
        let rms = r["rms_dbfs"].as_f64().unwrap();
        assert!((rms - -9.03).abs() < 0.02, "rms {rms}");
    }

    #[test]
    fn ebu_reference_tone_reads_minus_twenty_three() {
        // EBU Tech 3341: 1 kHz sine, -23 dBFS peak, both channels = -23.0 LUFS.
        let amp = 10f64.powf(-23.0 / 20.0);
        let w = stereo(48_000, &sine(48_000, 1000.0, amp, 5.0));
        let l = integrated_lufs(&w).unwrap();
        assert!((l - -23.0).abs() < 0.1, "got {l}");
    }

    #[test]
    fn loudness_tracks_level_and_survives_other_rates() {
        for rate in [44_100u32, 48_000, 96_000] {
            let amp = 10f64.powf(-23.0 / 20.0);
            let l = integrated_lufs(&stereo(rate, &sine(rate, 1000.0, amp, 4.0))).unwrap();
            assert!((l - -23.0).abs() < 0.15, "{rate} Hz read {l}");
        }
        let quiet = integrated_lufs(&stereo(48_000, &sine(48_000, 1000.0, 0.05, 3.0))).unwrap();
        let loud = integrated_lufs(&stereo(48_000, &sine(48_000, 1000.0, 0.5, 3.0))).unwrap();
        assert!((loud - quiet - 20.0).abs() < 0.05, "{quiet} {loud}");
    }

    #[test]
    fn k_weighting_discounts_low_frequencies() {
        let low = integrated_lufs(&stereo(48_000, &sine(48_000, 40.0, 0.1, 4.0))).unwrap();
        let mid = integrated_lufs(&stereo(48_000, &sine(48_000, 1000.0, 0.1, 4.0))).unwrap();
        assert!(low < mid - 3.0, "40 Hz {low} vs 1 kHz {mid}");
    }

    #[test]
    fn the_relative_gate_ignores_a_quiet_tail() {
        let amp = 10f64.powf(-20.0 / 20.0);
        let mut m = sine(48_000, 1000.0, amp, 4.0);
        let solo = integrated_lufs(&stereo(48_000, &m)).unwrap();
        m.extend(sine(48_000, 1000.0, amp * 0.01, 6.0)); // 40 dB down
        let with_tail = integrated_lufs(&stereo(48_000, &m)).unwrap();
        // Blocks straddling the join are part-loud and legitimately pass the gate, so the
        // two readings differ by a fraction of a dB. Without gating the tail would drag the
        // figure down by roughly 10 dB.
        assert!((solo - with_tail).abs() < 0.25, "{solo} vs {with_tail}");
    }

    #[test]
    fn short_or_silent_audio_has_no_loudness() {
        assert!(integrated_lufs(&stereo(48_000, &sine(48_000, 1000.0, 0.5, 0.2))).is_none());
        assert!(integrated_lufs(&stereo(48_000, &vec![0.0; 48_000 * 2])).is_none());
        let r = analyze(&stereo(48_000, &vec![0.0; 48_000]));
        assert!(r["sample_peak_dbfs"].is_null());
        assert!(r["lufs_integrated"].is_null());
    }

    #[test]
    fn clipping_counts_runs_not_isolated_touches() {
        let mut m = vec![0.1f32; 100];
        m[10] = 1.0; // a touch, not a run
        for s in &mut m[40..46] {
            *s = 1.0;
        }
        let r = analyze(&mono(48_000, m));
        assert_eq!(r["clipped_samples"], json!(7));
        assert_eq!(r["clip_runs"], json!(1));
    }

    #[test]
    fn leading_and_trailing_silence_are_measured() {
        let mut m = vec![0.0f32; 4_800];
        m.extend(sine(48_000, 440.0, 0.5, 1.0));
        m.extend(vec![0.0f32; 9_600]);
        let r = analyze(&mono(48_000, m));
        assert_eq!(r["leading_silence"], json!(0.1));
        assert!((r["trailing_silence"].as_f64().unwrap() - 0.2).abs() < 0.01);
    }
}
