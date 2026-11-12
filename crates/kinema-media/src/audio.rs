//! Audio file decoding to interleaved f32.
//!
//! - RIFF/WAVE input (`RIFF` or `RF64` magic) goes through `kinema_audio::parse_wav` and is not
//!   retried elsewhere: a broken WAV is reported as broken.
//! - Anything else is probed by `symphonia` 0.5 (pure Rust): WAV, FLAC, MP3, AAC in MP4/M4A,
//!   ISO MP4 audio, Ogg Vorbis and ADPCM WAV, as enabled in `Cargo.toml`.
//! - The first audio track is decoded to its end. Nothing is resampled and the native sample
//!   rate and channel count are kept. A missing or wrong duration in the container is not
//!   needed: decoding stops at end of stream.
//! - `bits` is the source bit depth when the codec reports one, otherwise 32. `format` is
//!   `Pcm` for lossless integer sources (FLAC, PCM) and `Float` for lossy sources.

use crate::MediaError;
use kinema_audio::{parse_wav, AudioError, SampleFormat, Wav};
use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{
    CodecParameters, CodecType, DecoderOptions, CODEC_TYPE_FLAC, CODEC_TYPE_NULL,
    CODEC_TYPE_PCM_F32LE, CODEC_TYPE_PCM_F64LE, CODEC_TYPE_PCM_S16BE, CODEC_TYPE_PCM_S16LE,
    CODEC_TYPE_PCM_S24BE, CODEC_TYPE_PCM_S24LE, CODEC_TYPE_PCM_S32BE, CODEC_TYPE_PCM_S32LE,
    CODEC_TYPE_PCM_S8, CODEC_TYPE_PCM_U8,
};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

const CORRUPT_HINT: &str = "the file is truncated or damaged; re-export it and try again";
const UNSUPPORTED_HINT: &str =
    "supported audio: WAV, FLAC, MP3, AAC (M4A/MP4), Ogg Vorbis; convert other formats first";

/// Decode the first audio track of an audio file to interleaved f32 in [-1, 1].
///
/// Errors: `media-io` (cannot read the file), `media-unsupported` (no audio track, or a codec
/// that is not built in), `media-corrupt` (not recognised, or damaged).
pub fn decode_audio(path: &Path) -> Result<Wav, MediaError> {
    let bytes = std::fs::read(path).map_err(|e| {
        MediaError::new(
            "media-io",
            format!("cannot read {}: {e}", path.display()),
            "check that the path exists and the file is readable",
        )
    })?;
    let extension = path.extension().and_then(|e| e.to_str());
    decode_audio_bytes(&bytes, extension)
}

/// Decode audio held in memory. `hint_extension` (for example `"mp3"`) helps the probe when the
/// bytes are ambiguous; the content, not the extension, decides the format.
pub fn decode_audio_bytes(bytes: &[u8], hint_extension: Option<&str>) -> Result<Wav, MediaError> {
    if bytes.len() >= 4 && (&bytes[0..4] == b"RIFF" || &bytes[0..4] == b"RF64") {
        return parse_wav(bytes).map_err(wav_error);
    }
    decode_with_symphonia(bytes, hint_extension)
}

fn wav_error(error: AudioError) -> MediaError {
    let code = if error.code == "audio-unsupported" {
        "media-unsupported"
    } else {
        "media-corrupt"
    };
    MediaError::new(code, error.message, error.hint)
}

fn is_lossless(codec: CodecType) -> bool {
    matches!(
        codec,
        CODEC_TYPE_FLAC
            | CODEC_TYPE_PCM_S8
            | CODEC_TYPE_PCM_U8
            | CODEC_TYPE_PCM_S16LE
            | CODEC_TYPE_PCM_S16BE
            | CODEC_TYPE_PCM_S24LE
            | CODEC_TYPE_PCM_S24BE
            | CODEC_TYPE_PCM_S32LE
            | CODEC_TYPE_PCM_S32BE
            | CODEC_TYPE_PCM_F32LE
            | CODEC_TYPE_PCM_F64LE
    )
}

fn sym_error(error: SymError, context: &str, unsupported_code: bool) -> MediaError {
    match error {
        SymError::Unsupported(what) if unsupported_code => MediaError::new(
            "media-unsupported",
            format!("{context}: not supported ({what})"),
            UNSUPPORTED_HINT,
        ),
        other => MediaError::new("media-corrupt", format!("{context}: {other}"), CORRUPT_HINT),
    }
}

fn decode_with_symphonia(bytes: &[u8], hint_extension: Option<&str>) -> Result<Wav, MediaError> {
    let stream = MediaSourceStream::new(
        Box::new(std::io::Cursor::new(bytes.to_vec())),
        Default::default(),
    );
    let mut hint = Hint::new();
    if let Some(extension) = hint_extension {
        hint.with_extension(extension);
    }
    // A probe failure means no known container matched: report it as unrecognised.
    let mut format = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| sym_error(e, "not a recognised audio container", false))?
        .format;

    let (track_id, params): (u32, CodecParameters) = {
        let track = format
            .tracks()
            .iter()
            .find(|t| {
                t.codec_params.codec != CODEC_TYPE_NULL
                    && (t.codec_params.sample_rate.is_some() || t.codec_params.channels.is_some())
            })
            .ok_or_else(|| {
                MediaError::new(
                    "media-unsupported",
                    "the file has no audio track",
                    UNSUPPORTED_HINT,
                )
            })?;
        (track.id, track.codec_params.clone())
    };

    let mut decoder = symphonia::default::get_codecs()
        .make(&params, &DecoderOptions::default())
        .map_err(|e| sym_error(e, "audio codec", true))?;

    let mut samples: Vec<f32> = Vec::new();
    let mut spec: Option<(u32, u16)> = None;
    let mut bad_packets = 0usize;
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => {
                return Err(MediaError::new(
                    "media-corrupt",
                    "the stream changed its track layout mid-file",
                    CORRUPT_HINT,
                ))
            }
            Err(e) => return Err(sym_error(e, "reading audio packets", false)),
        };
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(decoded) => {
                let signal = *decoded.spec();
                spec.get_or_insert((signal.rate, signal.channels.count() as u16));
                let mut buffer = SampleBuffer::<f32>::new(decoded.capacity() as u64, signal);
                buffer.copy_interleaved_ref(decoded);
                samples.extend_from_slice(buffer.samples());
            }
            // A damaged packet is skipped; the rest of the stream is still decoded.
            Err(SymError::DecodeError(_)) => bad_packets += 1,
            Err(e) => return Err(sym_error(e, "decoding audio", true)),
        }
    }

    let (sample_rate, channels) = spec.ok_or_else(|| {
        MediaError::new(
            "media-corrupt",
            format!("no audio packets could be decoded ({bad_packets} damaged)"),
            CORRUPT_HINT,
        )
    })?;
    let lossless = is_lossless(params.codec);
    Ok(Wav {
        sample_rate,
        channels,
        bits: params.bits_per_sample.map_or(32, |b| b as u16),
        format: if lossless {
            SampleFormat::Pcm
        } else {
            SampleFormat::Float
        },
        samples,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 16-bit PCM WAV built in memory: `frames` frames of a stereo ramp.
    fn wav_bytes(sample_rate: u32, channels: u16, frames: usize) -> Vec<u8> {
        let mut data = Vec::new();
        for f in 0..frames {
            for c in 0..channels {
                let v = ((f as i32 * 37 + i32::from(c) * 1000) % 60000 - 30000) as i16;
                data.extend_from_slice(&v.to_le_bytes());
            }
        }
        let block_align = channels * 2;
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&((36 + data.len()) as u32).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes()); // PCM
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&(sample_rate * u32::from(block_align)).to_le_bytes());
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&data);
        out
    }

    /// MPEG-1 Layer III frames at 128 kbps, 44.1 kHz, stereo, with all-zero payloads. Zero side
    /// information decodes to silence. There is no Xing or Info header, so the file carries no
    /// duration: the decoder has to find the end of stream itself.
    fn silent_mp3(frames: usize) -> Vec<u8> {
        let mut out = Vec::new();
        for _ in 0..frames {
            // 144 * 128000 / 44100 = 417 bytes per frame, including the 4-byte header.
            out.extend_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
            out.extend(vec![0u8; 413]);
        }
        out
    }

    #[test]
    fn wav_bytes_match_parse_wav_exactly() {
        let bytes = wav_bytes(44_100, 2, 500);
        let expected = parse_wav(&bytes).unwrap();
        let decoded = decode_audio_bytes(&bytes, Some("wav")).unwrap();
        assert_eq!(decoded.sample_rate, expected.sample_rate);
        assert_eq!(decoded.channels, expected.channels);
        assert_eq!(decoded.bits, expected.bits);
        assert_eq!(decoded.format, expected.format);
        assert_eq!(decoded.samples, expected.samples);
        assert_eq!(decoded.frames(), 500);
    }

    #[test]
    fn decode_audio_from_file_matches_parse_wav() {
        let bytes = wav_bytes(48_000, 1, 321);
        let expected = parse_wav(&bytes).unwrap();
        let path = std::env::temp_dir().join(format!(
            "kinema-media-audio-test-{}.wav",
            std::process::id()
        ));
        std::fs::write(&path, &bytes).unwrap();
        let decoded = decode_audio(&path);
        let _ = std::fs::remove_file(&path);
        let decoded = decoded.unwrap();
        assert_eq!(decoded.samples, expected.samples);
        assert_eq!(decoded.sample_rate, 48_000);
        assert_eq!(decoded.channels, 1);
    }

    #[test]
    fn missing_file_is_media_io() {
        let path = std::env::temp_dir().join("kinema-media-definitely-missing-file.wav");
        assert_eq!(decode_audio(&path).unwrap_err().code, "media-io");
    }

    #[test]
    fn garbage_and_truncated_audio_is_corrupt_not_panic() {
        assert_eq!(
            decode_audio_bytes(b"", None).unwrap_err().code,
            "media-corrupt"
        );
        assert_eq!(
            decode_audio_bytes(b"this is definitely not audio data", None)
                .unwrap_err()
                .code,
            "media-corrupt"
        );
        let bytes = wav_bytes(44_100, 2, 100);
        // A RIFF header whose data is cut short is clamped by parse_wav, so it still decodes;
        // a header-only stub must fail cleanly.
        assert!(decode_audio_bytes(&bytes[..20], Some("wav")).is_err());
    }

    #[test]
    fn silent_mp3_without_duration_decodes_to_end_of_stream() {
        let frames = 10;
        let bytes = silent_mp3(frames);
        let decoded = decode_audio_bytes(&bytes, Some("mp3")).unwrap();
        assert_eq!(decoded.sample_rate, 44_100);
        assert_eq!(decoded.channels, 2);
        assert_eq!(decoded.format, SampleFormat::Float);
        assert_eq!(decoded.bits, 32);
        // Each frame is 1152 samples per channel; allow the decoder's own priming delay.
        assert!(
            decoded.frames() >= (frames - 1) * 1152,
            "frames {}",
            decoded.frames()
        );
        assert!(decoded.samples.iter().all(|s| s.abs() < 1e-6));
    }

    /// Real-file check. Set `KINEMA_MEDIA_SAMPLE` to an mp3, m4a/mp4, flac or ogg file to run it;
    /// without the variable the test returns immediately.
    #[test]
    fn real_sample_file_from_env_if_set() {
        let Some(path) = std::env::var_os("KINEMA_MEDIA_SAMPLE") else {
            return;
        };
        let path = std::path::PathBuf::from(path);
        let wav = decode_audio(&path).unwrap_or_else(|e| panic!("{}: {e:?}", path.display()));
        assert!(wav.channels >= 1 && wav.sample_rate > 0);
        assert!(!wav.samples.is_empty(), "{}", path.display());
        println!(
            "{}: {} Hz, {} ch, {:.3} s, {:?}",
            path.display(),
            wav.sample_rate,
            wav.channels,
            wav.duration(),
            wav.format
        );
    }
}
