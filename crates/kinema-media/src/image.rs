//! Image decoding stub: owned by one implementer.

use crate::{Image, MediaError};

/// Decode PNG, JPEG or BMP bytes to straight RGBA8.
pub fn decode_image(_bytes: &[u8]) -> Result<Image, MediaError> {
    Err(MediaError::new(
        "media-unavailable",
        "not implemented yet",
        "see docs",
    ))
}
