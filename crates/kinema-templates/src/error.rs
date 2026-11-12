//! Errors in the same shape every `kin` command returns: code, message, hint, fix_op, doc.

use kinema_doc::DocError;
use serde_json::{json, Value};
use std::fmt;

/// Where the reusables section of the plan lives, for the `doc` field of an error.
pub const TEMPLATE_DOC: &str = "docs/PLAN.md#templates--reuse";

/// Every machine-readable code this crate can return.
pub mod code {
    pub const BAD_ID: &str = "template-bad-id";
    pub const BAD_VERSION: &str = "template-bad-version";
    pub const DUPLICATE_ID: &str = "template-duplicate-id";
    pub const UNKNOWN_PARAM: &str = "template-unknown-param";
    pub const BAD_BINDING: &str = "template-bad-binding";
    pub const BAD_DEFAULT: &str = "template-bad-default";
    pub const BAD_OVERRIDE: &str = "template-bad-override";
    pub const BAD_EXPOSE: &str = "template-bad-expose";
    pub const BAD_REQUIRES: &str = "template-bad-requires";
    pub const BOUNDS: &str = "template-bounds";
    pub const BAD_ASSERTS: &str = "template-bad-asserts";
    pub const BAD_HANDLES: &str = "template-bad-handles";
    pub const BAD_TRANSITION: &str = "template-bad-transition";
    pub const BAD_SLOT: &str = "template-bad-slot";
    pub const MISSING_SLOT: &str = "template-missing-slot";
    pub const BAD_BODY: &str = "template-bad-body";
    pub const BAD_INSTANCE: &str = "template-bad-instance";
    pub const LICENCE: &str = "template-licence";
    pub const NOT_FOUND: &str = "template-not-found";
    pub const EXTERNAL_LINK: &str = "template-external-link";
    pub const DOC: &str = "template-doc";
}

/// A failed template operation.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateError {
    pub code: &'static str,
    pub message: String,
    pub hint: String,
    /// A typed op that would repair the problem, when there is one.
    pub fix_op: Option<Value>,
}

impl TemplateError {
    pub(crate) fn new(
        code: &'static str,
        message: impl Into<String>,
        hint: impl Into<String>,
    ) -> Self {
        TemplateError {
            code,
            message: message.into(),
            hint: hint.into(),
            fix_op: None,
        }
    }

    /// The JSON every failing command prints.
    pub fn to_json(&self) -> Value {
        json!({
            "code": self.code,
            "message": self.message,
            "hint": self.hint,
            "fix_op": self.fix_op.clone().unwrap_or(Value::Null),
            "doc": TEMPLATE_DOC,
        })
    }
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for TemplateError {}

impl From<DocError> for TemplateError {
    fn from(e: DocError) -> Self {
        TemplateError::new(
            code::DOC,
            e.to_string(),
            "the document refused the operation; the message names the path",
        )
    }
}
