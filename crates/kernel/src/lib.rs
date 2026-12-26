//! Geometry, cut lines, and checks on a solved design.

mod check;
mod cut;
mod meet;
mod order;
mod outline;

pub use check::check;
pub use cut::{CutPattern, EdgeLabel, Notch, cut_patterns, seam_letters};
pub use outline::{EdgeShape, signed_area};
