//! Geometry, cut lines, and checks on a solved design.

mod check;
mod cut;
mod draft;
mod fit;
mod grade;
mod halve;
mod handle;
mod hem;
mod layout;
mod meet;
mod mouth;
mod nap;
mod nest;
mod order;
mod outline;
mod path;
mod ring;
mod solve;
mod spread;
mod stack;
mod stop;
mod surface;
mod svd;
mod toy;
mod trims;

pub use check::check;
pub use cut::{
    CutPart, CutPattern, EdgeLabel, EdgePlace, LabelKind, Notch, Twin, cut_parts, cut_patterns,
    seam_letters, whole_patterns,
};
pub use draft::{DartPlan, DartTip, PleatPlan, Toward, insert_darts, pleat, unfold};
pub use grade::check_sizes;
pub use handle::obstacles;
pub use layout::{FabricLayout, Lain, Rows, fabric_layouts, rows};
pub use mouth::{PleatLines, Pressed, pleats, pressed};
pub use nest::{Meeting, Nesting, insertion, nesting};
pub use order::{is_folded_late, stitched_down, stuffed_volume_mm3, worked_on};
pub use outline::{EdgeShape, corner_angles, rise_mm, signed_area};
pub use path::{
    Bends, LayerLength, SeamEnd, bends, edge_around, edge_names, layer_lengths, run_names,
    seam_ends,
};
pub use ring::{Ring, SeamPoints, rings};
pub use solve::solve;
pub use stack::{StackLayer, bare_sides, fabric_layers, is_batting, left_bare, stack_layers};
pub use stop::stops;
pub use toy::{is_felt, is_grainy};
pub use trims::{
    Bought, LAP_MM, StrapLines, bought, bound_length_mm, catching, finished_length_mm,
    is_tunnel_closed, strap_on_line, tunnel_length_mm, uncut_length_mm, zip_length_mm,
    zips_crossed,
};
