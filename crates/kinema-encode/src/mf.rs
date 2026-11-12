//! Backend stub: owned by one implementer.

use crate::{AudioSpec, EncodeError, Sink, VideoSpec};
use std::path::Path;

pub fn open(
    _path: &Path,
    _video: &VideoSpec,
    _audio: Option<&AudioSpec>,
) -> Result<Box<dyn Sink>, EncodeError> {
    Err(EncodeError::new(
        "encode-unavailable",
        "this backend is not implemented yet",
        "use another backend",
    ))
}
