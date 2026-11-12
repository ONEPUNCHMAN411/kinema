//! Audio file decoding stub: owned by one implementer.

use crate::MediaError;
use std::path::Path;

/// Decode an audio file (wav, and on Windows mp3/aac/m4a/mp4) to interleaved f32.
pub fn decode_audio(_path: &Path) -> Result<kinema_audio::Wav, MediaError> {
    Err(MediaError::new(
        "media-unavailable",
        "not implemented yet",
        "see docs",
    ))
}
