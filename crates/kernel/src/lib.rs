//! Geometry, cut lines, and checks on a solved design.

mod check;
mod cut;
mod meet;
mod order;
mod outline;
mod path;
mod solve;
mod svd;

pub use check::check;
pub use cut::{CutPattern, EdgeLabel, Notch, cut_patterns, seam_letters};
pub use outline::{EdgeShape, corner_angles, signed_area};
pub use path::{LayerLength, layer_lengths, seam_start};
pub use solve::solve;
