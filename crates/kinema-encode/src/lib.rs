//! Encoding: frames and samples in, an MP4 out.
//!
//! The contract is deliberately small so backends are interchangeable. A backend receives
//! straight (non-premultiplied) RGBA8 frames and interleaved f32 audio, and produces a
//! playable MP4. Two backends exist:
//!
//! - `mf`: Windows Media Foundation. H.264 video and AAC audio. Hardware encoders (NVENC,
//!   Quick Sync, AMF) are used when the system exposes them. Windows only.
//! - `av1`: portable. rav1e AV1 video and lossless FLAC sound (1 to 8 channels, our own encoder)
//!   in an MP4 written by this crate. Used on platforms without Media Foundation, as the fallback
//!   when it cannot start, and for surround, which Media Foundation's AAC path does not take.
//!
//! Both are deterministic in what they are asked to encode; the bytes a hardware encoder
//! produces are not promised to be identical across machines.

use serde_json::{json, Value};
use std::path::Path;

pub mod av1;
pub mod ffv1;
pub mod flac;
pub mod j2k;
pub mod lossless;
pub mod mf;
pub mod mxf;
pub mod package;

/// What the samples in the file mean, and how finely they are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    /// 8-bit BT.709: plays everywhere.
    #[default]
    Sdr8,
    /// 10-bit BT.709: the same picture without banding.
    Sdr10,
    /// 10-bit BT.2020 PQ (HDR10): frames hold ST 2084 code values.
    Pq,
    /// 10-bit BT.2020 HLG: frames hold HLG code values.
    Hlg,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoSpec {
    pub width: u32,
    pub height: u32,
    /// Frame rate as a rational, e.g. (30, 1) or (30000, 1001).
    pub fps: (u32, u32),
    /// Target bitrate in kbit/s. 0 lets the backend choose from the resolution and rate.
    pub bitrate_kbps: u32,
    pub format: Format,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioSpec {
    pub sample_rate: u32,
    pub channels: u16,
    /// Target bitrate in kbit/s. 0 lets the backend choose.
    pub bitrate_kbps: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    /// Media Foundation on Windows when it starts, otherwise AV1.
    Auto,
    MediaFoundation,
    Av1,
}

/// A failure, shaped like every other Kinema error.
#[derive(Debug, Clone, PartialEq)]
pub struct EncodeError {
    pub code: &'static str,
    pub message: String,
    pub hint: &'static str,
}

impl EncodeError {
    pub fn new(code: &'static str, message: impl Into<String>, hint: &'static str) -> Self {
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
            "doc": "docs/PLAN.md#build",
        })
    }
}

/// What a finished encode did, so a caller can state it rather than assume it.
#[derive(Debug, Clone, PartialEq)]
pub struct EncodeReport {
    /// `"media-foundation"` or `"av1"`.
    pub backend: &'static str,
    /// `"h264"` or `"av1"`.
    pub codec: &'static str,
    /// True only if the system said a hardware encoder ran.
    pub hardware: bool,
    pub frames: u64,
    pub audio_samples: u64,
    pub bytes: u64,
    pub duration_s: f64,
}

impl EncodeReport {
    pub fn to_json(&self) -> Value {
        json!({
            "backend": self.backend,
            "codec": self.codec,
            "hardware": self.hardware,
            "frames": self.frames,
            "audio_samples": self.audio_samples,
            "bytes": self.bytes,
            "duration": self.duration_s,
        })
    }
}

/// One open encode. Frames must be written in order; audio may be written at any time
/// before `finish` and is interleaved by the sink.
pub trait Sink {
    /// One straight RGBA8 frame of exactly `width * height * 4` bytes.
    fn video_frame(&mut self, rgba: &[u8]) -> Result<(), EncodeError>;
    /// One straight RGBA16 frame (`width * height * 4` values), already encoded for the file's format.
    fn video_frame16(&mut self, _rgba: &[u16]) -> Result<(), EncodeError> {
        Err(EncodeError::new("encode-8bit-only", "this backend was opened for 8-bit frames", "open with a 10-bit format on the av1 backend"))
    }
    /// Interleaved f32 samples in [-1, 1]; a whole number of frames of `channels`.
    fn audio(&mut self, interleaved: &[f32]) -> Result<(), EncodeError>;
    /// Flush, finalise the container, and report.
    fn finish(self: Box<Self>) -> Result<EncodeReport, EncodeError>;
}

/// Open an MP4 for writing.
pub fn open(
    path: &Path,
    video: &VideoSpec,
    audio: Option<&AudioSpec>,
    backend: Backend,
) -> Result<Box<dyn Sink>, EncodeError> {
    validate(video, audio)?;
    // What only our own backend writes: more than two channels, or more than eight bits.
    let deep = video.format != Format::Sdr8;
    let surround = deep || audio.is_some_and(|a| a.channels > 2);
    match backend {
        Backend::MediaFoundation if surround => Err(EncodeError::new(
            "encode-bad-spec",
            "the Media Foundation backend writes 8-bit video with mono or stereo sound",
            "use the av1 backend for 10-bit, HDR or surround",
        )),
        Backend::MediaFoundation => mf::open(path, video, audio),
        Backend::Auto if surround => av1::open(path, video, audio),
        Backend::Av1 => av1::open(path, video, audio),
        Backend::Auto => match mf::open(path, video, audio) {
            Ok(s) => Ok(s),
            Err(_) => av1::open(path, video, audio),
        },
    }
}

fn validate(video: &VideoSpec, audio: Option<&AudioSpec>) -> Result<(), EncodeError> {
    if video.width == 0 || video.height == 0 {
        return Err(EncodeError::new(
            "encode-bad-spec",
            "width and height must be non-zero",
            "pass the comp size",
        ));
    }
    if (video.width | video.height) & 1 != 0 {
        return Err(EncodeError::new(
            "encode-odd-size",
            format!(
                "{}x{} has an odd side; 4:2:0 video needs even dimensions",
                video.width, video.height
            ),
            "round the comp size to even numbers, or pass --scale so both sides come out even",
        ));
    }
    if video.fps.0 == 0 || video.fps.1 == 0 {
        return Err(EncodeError::new(
            "encode-bad-spec",
            "frame rate numerator and denominator must be non-zero",
            "use a rational such as 30/1",
        ));
    }
    if let Some(a) = audio {
        if a.sample_rate == 0 || a.channels == 0 || a.channels > 8 {
            return Err(EncodeError::new(
                "encode-bad-spec",
                "audio needs a non-zero sample rate and 1 to 8 channels",
                "downmix to 7.1 or fewer channels first",
            ));
        }
    }
    Ok(())
}
