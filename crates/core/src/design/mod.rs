//! A design as data: panels, the pieces cut from them, seams, trims, and the steps to sew them.
//!
//! Lengths are in millimeters, and +y of a panel runs along the lengthwise grain. Items refer to each other
//! by name.

mod closure;
mod material;
mod operation;
mod panel;
mod requirement;
mod seam;
mod trim;
mod units;

use std::collections::BTreeMap;

use crate::{Diagnostic, SourceSpan};

pub use closure::{Closure, Half, Lying, Meet};
pub use material::{Construction, Material, WarpWeft};
pub use operation::{Attached, EdgeName, Operation, Smocking, Step, Stitching, Target};
pub use panel::{Curve, Dart, Edge, Finish, Panel, Piece, Pleat};
pub use requirement::{LimitHit, Quantity, Relation, Requirement, Solution, Unit, Unknown};
pub use seam::{EdgeRun, Face, Layer, Seam, SeamKind};
pub use trim::{BoughtKind, Caught, HeldZip, Made, StripFold, Trim, TrimEnd, ZipSide, Zipper};
pub use units::Units;

/// What an item is, to find where the design file makes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Material,
    Panel,
    Piece,
    Seam,
    Trim,
    Zipper,
    Closure,
    Requirement,
    Preference,
    Unknown,
    /// Named by its index in [`Design::steps`].
    Step,
    /// Named by its index in [`Design::smocked`].
    Smocking,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Design {
    pub name: String,
    /// `None` for a design in one size.
    pub size: Option<String>,
    pub units: Units,
    /// What the author chose without being told, in words.
    pub assumptions: Vec<String>,
    pub materials: BTreeMap<String, Material>,
    pub panels: BTreeMap<String, Panel>,
    pub pieces: BTreeMap<String, Piece>,
    pub seams: BTreeMap<String, Seam>,
    pub trims: BTreeMap<String, Trim>,
    pub zippers: BTreeMap<String, Zipper>,
    pub closures: BTreeMap<String, Closure>,
    /// All smocking that was asked for, whether a step does it or not.
    pub smocked: Vec<Smocking>,
    pub steps: Vec<Step>,
    pub requirements: Vec<Requirement>,
    /// Met as closely as the requirements allow.
    pub preferences: Vec<Requirement>,
    pub unknowns: Vec<Unknown>,
    /// `None` for a design without unknowns.
    pub solution: Option<Solution>,
    /// Mistakes in values that nothing else in the design shows, such as a part of an edge past its end.
    pub mistakes: Vec<Diagnostic>,
    sources: BTreeMap<(Kind, String), SourceSpan>,
}

impl Design {
    #[must_use]
    pub fn source(&self, kind: Kind, name: &str) -> Option<SourceSpan> {
        self.sources.get(&(kind, name.to_owned())).cloned()
    }

    pub fn set_source(&mut self, kind: Kind, name: &str, source: Option<SourceSpan>) {
        if let Some(source) = source {
            self.sources.insert((kind, name.to_owned()), source);
        }
    }

    /// True for a piece that is the strip of a strap.
    #[must_use]
    pub fn is_strap(&self, piece: &str) -> bool {
        let trim = self.trims.get(piece);
        trim.is_some_and(|t| matches!(t.made, Made::Fabric { .. }))
    }

    /// Whether a piece is of a fabric with a pile or a print that has an up. The strip of a strap can lie either way.
    #[must_use]
    pub fn has_up(&self, piece: &str) -> bool {
        !self.is_strap(piece) && self.material_of(piece).is_some_and(|m| m.one_way)
    }

    #[must_use]
    pub fn panel_of(&self, piece: &str) -> Option<&Panel> {
        self.panels.get(&self.pieces.get(piece)?.panel)
    }

    #[must_use]
    pub fn material_of(&self, piece: &str) -> Option<&Material> {
        self.materials.get(&self.pieces.get(piece)?.material)
    }
}
