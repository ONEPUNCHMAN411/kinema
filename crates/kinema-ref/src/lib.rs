//! Reference probe: measure a reference video so an agent can compare a render against it.
//!
//! The output is a measurement, never a creative decision. Hard cuts come from a luma
//! histogram distance with an adaptive threshold, gated on how much of the frame changed.
//! Graphic inserts are stretches with no hard cut but localized change, found on a 16x9
//! tile grid. Whole-frame change is either camera motion (coherent block matching) or a
//! fade. Everything else is static. Each segment carries its motion energy, dominant
//! colours in OKLab and a background class.
//!
//! The analysis core ([`analyze`]) works on in-memory frames, so it is tested without a
//! video file. Decoding goes through `kinema-media` only.

pub mod acquire;
pub mod analyze;
pub mod audio;
pub mod color;
pub mod diff;
pub mod gate;
pub mod motion;
pub mod probe;
pub mod sheet;

#[cfg(test)]
pub(crate) mod fixtures;

use serde_json::{json, Value};

/// Schema tag written into `reference.json`. Bump it when a field changes meaning.
pub const SCHEMA: &str = "kinema-ref/1";

/// Where the error hints point.
pub const DOC: &str = "docs/HANDOFF-2026-11-13.md#reference-analysis";

/// A failure, shaped like every other Kinema error.
#[derive(Debug, Clone, PartialEq)]
pub struct RefError {
    pub code: &'static str,
    pub message: String,
    pub hint: &'static str,
}

impl RefError {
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
            "doc": DOC,
        })
    }
}

impl From<kinema_media::MediaError> for RefError {
    fn from(e: kinema_media::MediaError) -> Self {
        RefError {
            code: e.code,
            message: e.message,
            hint: e.hint,
        }
    }
}
