//! RIFF/WAVE writer: PCM 16 or 24 bit, or IEEE float 32 bit.
//!
//! Integer output is plain rounding with a clamp to the target range, with no dither, so an
//! in-range sample is off by at most half an LSB. A sample that had to be clamped, or was NaN,
//! is counted; [`write_wav_counted`] returns that count. Float output is written exactly as
//! given, so it never clips.

use crate::{AudioError, Wav};

/// True when `samples` divides into whole frames of `channels` (`channels` non-zero).
fn whole_frames(samples: &[f32], channels: usize) -> bool {
    samples.chunks_exact(channels).remainder().is_empty()
}

/// Encode `wav` as a RIFF/WAVE file. `bits` is 16 or 24 for PCM, or 32 for IEEE float.
pub fn write_wav(wav: &Wav, bits: u16) -> Result<Vec<u8>, AudioError> {
    write_wav_counted(wav, bits).map(|(bytes, _)| bytes)
}

/// As [`write_wav`], also returning how many samples were clamped or were NaN.
pub fn write_wav_counted(wav: &Wav, bits: u16) -> Result<(Vec<u8>, usize), AudioError> {
    if !matches!(bits, 16 | 24 | 32) {
        return Err(AudioError {
            code: "audio-unsupported",
            message: format!("cannot write a {bits}-bit WAV"),
            hint: "write 16 or 24 bit PCM, or 32 bit float (bits = 32)",
        });
    }
    let channels = usize::from(wav.channels);
    if channels == 0 || wav.sample_rate == 0 || !whole_frames(&wav.samples, channels) {
        return Err(AudioError {
            code: "audio-corrupt",
            message: "audio has zero channels, a zero sample rate, or a partial frame".to_string(),
            hint: "build the Wav with whole frames at a non-zero rate",
        });
    }
    let too_big = || AudioError {
        code: "audio-unsupported",
        message: "the audio is too large for a RIFF file (over 4 GiB)".to_string(),
        hint: "split the audio into shorter files",
    };

    let float = bits == 32;
    let width = usize::from(bits / 8);
    let mut data = Vec::with_capacity(wav.samples.len() * width + 1);
    let mut clamped = 0usize;
    if float {
        for &x in &wav.samples {
            data.extend_from_slice(&x.to_le_bytes());
        }
    } else {
        let full = 2f64.powi(i32::from(bits) - 1);
        let (lo, hi) = (-full, full - 1.0);
        for &x in &wav.samples {
            let v = (f64::from(x) * full).round();
            if v.is_nan() || v < lo || v > hi {
                clamped += 1;
            }
            // NaN survives the clamp and casts to 0, which is silence.
            let q = v.clamp(lo, hi) as i32;
            data.extend_from_slice(&q.to_le_bytes()[..width]);
        }
    }

    let data_len = u32::try_from(data.len()).map_err(|_| too_big())?;
    let pad = (data.len() % 2) as u32;
    let fmt_len: u32 = if float { 18 } else { 16 };
    let riff_len = 4 + (8 + fmt_len) + (8 + data_len + pad);
    let block_align = u16::try_from(channels * width).map_err(|_| too_big())?;
    let byte_rate = wav.sample_rate.saturating_mul(u32::from(block_align));
    let tag: u16 = if float { 3 } else { 1 };

    let mut out = Vec::with_capacity(riff_len as usize + 8);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_len.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&fmt_len.to_le_bytes());
    out.extend_from_slice(&tag.to_le_bytes());
    out.extend_from_slice(&wav.channels.to_le_bytes());
    out.extend_from_slice(&wav.sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    if float {
        // cbSize: no extension bytes follow.
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&data);
    if pad == 1 {
        out.push(0);
    }
    Ok((out, clamped))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse_wav, SampleFormat};

    fn wav(channels: u16, samples: Vec<f32>) -> Wav {
        Wav {
            sample_rate: 48_000,
            channels,
            bits: 32,
            format: SampleFormat::Float,
            samples,
        }
    }

    /// Two-channel sine with a little headroom, so 16 and 24 bit are both in range.
    fn sine_stereo(frames: usize) -> Wav {
        let mut s = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let v = (0.9 * (std::f64::consts::TAU * 440.0 * i as f64 / 48_000.0).sin()) as f32;
            s.push(v);
            s.push(-v * 0.5);
        }
        wav(2, s)
    }

    fn max_error(a: &[f32], b: &[f32]) -> f32 {
        a.iter()
            .zip(b)
            .map(|(x, y)| (x - y).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn sixteen_bit_round_trips_within_half_an_lsb() {
        let src = sine_stereo(2_000);
        let (bytes, clamped) = write_wav_counted(&src, 16).unwrap();
        assert_eq!(clamped, 0);
        let back = parse_wav(&bytes).unwrap();
        assert_eq!(
            (back.sample_rate, back.channels, back.bits),
            (48_000, 2, 16)
        );
        assert_eq!(back.format, SampleFormat::Pcm);
        let err = max_error(&src.samples, &back.samples);
        assert!(err <= 0.5 / 32_768.0 + 1e-9, "16-bit error {err}");
    }

    #[test]
    fn twenty_four_bit_round_trips_within_half_an_lsb() {
        let src = sine_stereo(2_000);
        let bytes = write_wav(&src, 24).unwrap();
        let back = parse_wav(&bytes).unwrap();
        assert_eq!((back.bits, back.format), (24, SampleFormat::Pcm));
        let err = max_error(&src.samples, &back.samples);
        assert!(err <= 0.5 / 8_388_608.0 + 1e-9, "24-bit error {err}");
    }

    #[test]
    fn float_round_trips_exactly() {
        let src = sine_stereo(500);
        let bytes = write_wav(&src, 32).unwrap();
        let back = parse_wav(&bytes).unwrap();
        assert_eq!((back.bits, back.format), (32, SampleFormat::Float));
        assert_eq!(back.samples, src.samples);
    }

    #[test]
    fn header_is_plain_riff_with_the_right_tag() {
        let bytes = write_wav(&sine_stereo(10), 16).unwrap();
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..16], b"WAVEfmt ");
        assert_eq!(u16::from_le_bytes([bytes[20], bytes[21]]), 1);
        let f = write_wav(&sine_stereo(10), 32).unwrap();
        assert_eq!(u16::from_le_bytes([f[20], f[21]]), 3);
        // RIFF size covers everything after the first eight bytes.
        let riff = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        assert_eq!(riff as usize, bytes.len() - 8);
    }

    #[test]
    fn counts_clamped_samples_in_integer_output_only() {
        let src = wav(1, vec![0.5, 1.5, -1.25, 1.0, 0.0]);
        let (bytes, clamped) = write_wav_counted(&src, 16).unwrap();
        // 1.5 and -1.25 are out of range; 1.0 is one LSB past full scale and is clamped too.
        assert_eq!(clamped, 3);
        let back = parse_wav(&bytes).unwrap();
        assert_eq!(back.samples[1], 32_767.0 / 32_768.0);
        assert_eq!(back.samples[2], -1.0);
        let (_, none) = write_wav_counted(&src, 32).unwrap();
        assert_eq!(none, 0, "float output never clips");
    }

    #[test]
    fn rejects_other_widths_with_a_code() {
        for bits in [8u16, 12, 20, 64] {
            let err = write_wav(&sine_stereo(4), bits).unwrap_err();
            assert_eq!(err.code, "audio-unsupported", "bits {bits}");
        }
    }

    #[test]
    fn odd_data_length_is_padded_and_still_parses() {
        // Mono 24-bit, three frames: nine data bytes, so a pad byte follows.
        let src = wav(1, vec![0.25, -0.25, 0.5]);
        let bytes = write_wav(&src, 24).unwrap();
        assert_eq!(bytes.len() % 2, 0);
        let back = parse_wav(&bytes).unwrap();
        assert_eq!(back.frames(), 3);
    }
}
