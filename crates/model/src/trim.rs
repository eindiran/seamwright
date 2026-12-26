//! Long, narrow parts and what is put inside or bought: straps, belts, ties, cords, bows,
//! stuffing, and hardware.

use serde::{Deserialize, Serialize};

/// A strap, belt, tie, tape, or cord.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trim {
    pub made: Made,
    /// Finished. The diameter of a cord.
    pub width_mm: f64,
    /// Finished, without what is caught in a seam at either end.
    pub length_mm: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoughtKind {
    /// Tape, webbing, or ribbon.
    Flat,
    Cord,
    /// Flat, and made to be stretched.
    Elastic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StripFold {
    /// Both long edges are pressed to the middle, and the strip is folded in half: four layers.
    InFour,
    /// Sewn right sides together along its length, and turned.
    Tube,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Caught {
    pub trim: String,
    pub end: TrimEnd,
    /// The middle of the trim, as a fraction of the seam's length.
    pub at: f64,
}

/// A bow that is made up, as opposed to one that is tied. Its parts are trims.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bow {
    pub loops: String,
    pub knot: String,
    pub tails: Option<String>,
    pub width_mm: f64,
    pub height_mm: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Filling {
    pub grams_per_liter: f64,
}

/// Something to buy that the model knows no more about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Purchase {
    pub what: String,
    pub count: Option<u32>,
    pub length_mm: Option<f64>,
}
