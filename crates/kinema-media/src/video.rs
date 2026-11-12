//! Video decoding stub: owned by one implementer.

use crate::{Image, MediaError};
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    /// Frame rate as a rational.
    pub fps: (u32, u32),
    pub duration_s: f64,
    pub has_audio: bool,
}

pub struct VideoReader {
    info: VideoInfo,
}

impl VideoReader {
    pub fn open(_path: &Path) -> Result<VideoReader, MediaError> {
        Err(MediaError::new(
            "media-unavailable",
            "not implemented yet",
            "see docs",
        ))
    }

    pub fn info(&self) -> &VideoInfo {
        &self.info
    }

    /// The frame shown at `seconds`: the latest frame whose timestamp is at or before it.
    pub fn frame_at(&mut self, _seconds: f64) -> Result<Image, MediaError> {
        Err(MediaError::new(
            "media-unavailable",
            "not implemented yet",
            "see docs",
        ))
    }
}
