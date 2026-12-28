//! Fabric properties, kept separately for the warp and weft directions.

/// A property that differs between the lengthwise (warp) and crosswise (weft) grain.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WarpWeft {
    pub warp: f64,
    pub weft: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Construction {
    Woven,
    Knit,
    Nonwoven,
    Leather,
}

/// A fabric. A property that is `None` is unknown, and a check that needs it says so.
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    pub construction: Construction,
    pub thickness_mm: Option<f64>,
    pub usable_width_mm: Option<f64>,
    /// Fractional stretch at the load where the fabric stops being comfortable to pull.
    pub stretch: Option<WarpWeft>,
    /// True for nap, pile, or a one-way print: pieces cannot be turned end for end.
    pub one_way: bool,
    /// Red, green, and blue of its right side, for drawings.
    pub color: Option<[u8; 3]>,
}
