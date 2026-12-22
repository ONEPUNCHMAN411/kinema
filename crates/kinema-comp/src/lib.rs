//! Kinema's node compositor (`kin comp`).
//!
//! A graph is JSON: nodes with an `id`, an `op`, inputs named by id, and parameters. Everything is
//! premultiplied, scene-linear ACEScg in f32, so light adds the way light does and values above 1
//! survive to the grade. Any number can be animated: `{"keys": [[frame, value], ...], "ease": "smooth"}`.
//!
//! The graph is checked before anything is drawn: unknown operations and parameters, missing inputs,
//! loops and unused nodes are named, with what is accepted instead.

pub mod calm;
pub mod deep;
pub mod exr;
pub mod film;
pub mod graph;
pub mod image;
pub mod lens;
pub mod roto;

pub use graph::{Graph, Source};
pub use image::{par_map, Image};
