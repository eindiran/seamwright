//! Geometry, cut lines, and checks on a solved design.

mod check;
mod cut;
mod draft;
mod meet;
mod order;
mod outline;
mod path;
mod solve;
mod svd;
mod trims;

pub use check::check;
pub use cut::{CutPattern, EdgeLabel, LabelKind, Notch, cut_patterns, seam_letters};
pub use draft::{DartPlan, DartTip, insert_darts, unfold};
pub use order::stuffed_volume_mm3;
pub use outline::{EdgeShape, corner_angles, signed_area};
pub use path::{LayerLength, edge_names, layer_lengths, run_names, seam_start};
pub use solve::solve;
pub use trims::{Bought, bought, catching, edges_length_mm, uncut_length_mm};
