//! What a design is, and all that can be known about it without a language or a file format: its geometry,
//! the checks, the solver, and the patterns to cut.

mod check;
mod design;
mod diagnostic;
mod geometry;
mod instructions;
mod pattern;
mod sewability;
mod solve;
mod work;

pub use check::check;
pub use check::nearest;
pub use design::*;
pub use diagnostic::{Code, Diagnostic, Severity, SourceSpan};
pub use geometry::draft::{DartPlan, DartTip, PleatPlan, Toward, insert_darts, pleat, unfold};
pub use geometry::flat::{Layout, layouts};
pub use geometry::mouth::folded;
pub use geometry::outline::{EdgeShape, corner_angles, curve_length, end_directions, signed_area};
pub use geometry::path::place_on_seam;
pub use geometry::reshape::{facing, offset, split, spread};
pub use geometry::smocked::drawn_together;
pub use geometry::trim::seam_length;
pub use instructions::{Instruction, cut_list, instructions, worked_lines};
pub use kurbo::{Point, Vec2};
pub use pattern::{Cut, Label, Notch, Part, Pattern, few, parts, patterns, seam_letters};
pub use solve::solve;
pub use work::plan::{Proposal, Proposed, plan};
pub use work::rim::rim;
