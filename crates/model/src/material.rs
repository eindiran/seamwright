//! Fabric properties, kept separately for the warp and weft directions.

use serde::{Deserialize, Serialize};

use crate::Sourced;

/// A property that differs between the lengthwise (warp) and crosswise (weft) grain.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WarpWeft {
    pub warp: f64,
    pub weft: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Construction {
    Woven,
    Knit,
    Nonwoven,
    Leather,
}

/// A fabric. A property that is `None` is unknown, and a check that needs it says so.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub construction: Construction,
    pub mass_g_per_m2: Option<Sourced<f64>>,
    pub thickness_mm: Option<Sourced<f64>>,
    pub usable_width_mm: Option<Sourced<f64>>,
    /// Fraction of length lost in the first wash: 0.03 is 3 percent.
    pub shrinkage: Option<Sourced<WarpWeft>>,
    /// Fractional stretch at the load where the fabric stops being comfortable to pull.
    pub stretch: Option<Sourced<WarpWeft>>,
    /// True for nap, pile, or a one-way print: pieces cannot be turned end for end.
    pub one_way: bool,
    /// Red, green, and blue of its right side, for drawings.
    pub color: Option<[u8; 3]>,
}
