//! Long, narrow parts and what is put inside or bought: straps, belts, ties, cords, and
//! zips.

/// A strap, belt, tie, tape, or cord.
#[derive(Debug, Clone, PartialEq)]
pub struct Trim {
    pub made: Made,
    /// Finished. The diameter of a cord.
    pub width_mm: f64,
    /// Finished, without what is caught in a seam at either end.
    pub length_mm: f64,
    /// What holds it where no step does, such as two rings.
    pub held_by: Option<String>,
}

impl Trim {
    /// True for a strap of one layer, whose edges and ends stay as they are cut.
    #[must_use]
    pub fn is_cut_strip(&self) -> bool {
        matches!(
            self.made,
            Made::Fabric {
                fold: StripFold::None,
                ..
            }
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Made {
    /// Sewn from a strip of fabric, which is a piece with the trim's own name. Its ends are the
    /// edges `start` and `end`.
    Fabric {
        fold: StripFold,
        /// Whether the first and the last end are sewn shut.
        closed: [bool; 2],
        allowance_mm: f64,
    },
    Bought {
        what: String,
        kind: BoughtKind,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoughtKind {
    /// Tape, webbing, or ribbon.
    Flat,
    Cord,
    /// Flat, and made to be stretched.
    Elastic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StripFold {
    /// Both long edges are pressed to the middle, and the strip is folded in half: four layers.
    InFour,
    /// Sewn right sides together along its length, and turned.
    Tube,
    /// Used as it is cut, one layer thick.
    None,
}

impl StripFold {
    #[must_use]
    pub fn layers(self) -> u32 {
        match self {
            Self::InFour => 4,
            Self::Tube => 2,
            Self::None => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrimEnd {
    Start,
    End,
}

impl TrimEnd {
    /// The edge of the trim's piece at this end.
    #[must_use]
    pub fn edge(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::End => "end",
        }
    }
}

/// An end of a trim that lies between the layers of a seam.
#[derive(Debug, Clone, PartialEq)]
pub struct Caught {
    pub trim: String,
    pub end: TrimEnd,
    /// The middle of the trim, as a fraction of the seam's length.
    pub at: f64,
}

/// A zip that is held by its two long sides, each between a fabric and its lining. The one that fills
/// an opening is an [`Operation::Zip`](super::Operation::Zip).
#[derive(Debug, Clone, PartialEq)]
pub struct Zipper {
    /// With its tape, from edge to edge.
    pub width_mm: f64,
    /// How much of the tape lies in the seam on each side.
    pub allowance_mm: f64,
    /// `None` when it is cut to what its seams need.
    pub length_mm: Option<f64>,
}

impl Zipper {
    /// What shows between its two seams.
    #[must_use]
    pub fn visible_mm(&self) -> f64 {
        self.width_mm - 2.0 * self.allowance_mm
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZipSide {
    Left,
    Right,
}

impl ZipSide {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

/// A side of a zip that lies between the first layer of a seam and the next, right sides together
/// with the first.
#[derive(Debug, Clone, PartialEq)]
pub struct HeldZip {
    pub zipper: String,
    pub side: ZipSide,
}
