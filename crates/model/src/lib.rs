//! The solved sewing design: panels, pieces, seams, materials, and operations.
//!
//! The model holds plain numbers. Lengths are millimeters, and a panel's +y axis is the
//! warp (lengthwise grain) of its fabric. A panel is a part, a piece is one cut copy of
//! it, and a seam joins edges of pieces. Items refer to each other by name.

mod design;
mod diagnostic;
mod machine;
mod material;
mod operation;
mod panel;
mod quantity;
mod seam;
mod size;
mod trim;
mod unknown;

pub use design::{Design, Kind, Relation, Requirement, SCHEMA, nearest};
pub use diagnostic::{Code, Diagnostic, Severity, SourceSpan};
pub use machine::{Ease, Machine, Obstacle};
pub use material::{Construction, Material, WarpWeft};
pub use operation::{Attached, EdgeName, Operation, Step, Target};
pub use panel::{Curve, Dart, Edge, Finish, Panel, Piece, Pleat, Point};
pub use quantity::{Origin, Quantity, Sourced, Unit};
pub use seam::{EdgeRun, Face, Layer, Seam, SeamKind};
pub use size::{SizeColumn, SizeTable};
pub use trim::{
    BoughtKind, Bow, Caught, Filling, HeldZip, Made, Purchase, StripFold, Trim, TrimEnd, ZipSide,
    Zipper,
};
pub use unknown::{LimitHit, Solution, Unknown};
