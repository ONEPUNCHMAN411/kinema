//! Media in: images, audio files and video frames decoded to the shapes the engine uses.
//!
//! - Images become straight (non-premultiplied) RGBA8 in sRGB.
//! - Audio becomes a `kinema_audio::Wav` (interleaved f32).
//! - Video is read frame-accurately by time through a [`video::VideoReader`].

use serde_json::{json, Value};

pub mod audio;
pub mod image;
pub mod video;

/// A decoded raster: straight RGBA8, row-major, top row first.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A failure, shaped like every other Kinema error.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaError {
    pub code: &'static str,
    pub message: String,
    pub hint: &'static str,
}

impl MediaError {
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
