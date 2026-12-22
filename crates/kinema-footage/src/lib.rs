//! Real footage: follow points and flat things, find the camera that took a shot, see how every pixel moves,
//! and use that to slow, steady, clean and match.
//!
//! Pictures are planes of f32, 0 black to 1 white as displayed. Pixel centres are whole numbers.

pub mod flow;
pub mod marks;
pub mod mend;
pub mod lin;
pub mod look;
pub mod net;

pub mod people;
pub mod plane;
pub mod solve;
pub mod steady;
pub mod stereo;
pub mod track;

pub use plane::{Colour, Plane};
