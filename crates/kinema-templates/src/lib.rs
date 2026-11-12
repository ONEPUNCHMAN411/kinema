//! Reusables: templates, component extraction, instantiation, and transitions.
//!
//! A template is a datablock (see [`Template`]): an id, a semver version, a [`kinema_doc::Licence`],
//! typed params, slots, and a body of ordinary document layers. The four operations are
//! [`validate`], [`save_from`] (promote a layer's literals to params), [`instantiate`]
//! (turn a template plus overrides into [`kinema_doc::Op`] values), and
//! [`verify_handles`] / [`land_on_beat`] for transitions.
//!
//! Determinism: nothing here reads a clock, a random source, or the environment, and every
//! map is a `BTreeMap`. The same template, document and inputs always produce the same
//! ops, the same JSON, and the same numbers. Tests check this directly.
//!
//! Not built here: slot wiring beyond placeholder substitution, rendering or frame-level
//! invalidation (the host decides which frames a changed template affects), and storing an
//! [`InstanceLink`] in the document (the document model has no field for it yet).

mod error;
mod extract;
mod instance;
mod manifest;
mod transition;
mod validate;

pub use error::{code, TemplateError, TEMPLATE_DOC};
pub use extract::{save_from, save_from_reported, Promotion};
pub use instance::{affected_instances, instantiate, InstanceLink, Instantiation};
pub use manifest::{
    Accepts, Binding, Bounds, Example, Handles, Param, ParamType, Slot, Template, TemplateKind,
};
pub use transition::{
    land_on_beat, land_on_beat_report, verify_handles, BeatSnap, Fallback, HandleReport, HandleSide,
};
pub use validate::validate;
