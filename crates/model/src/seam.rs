//! Seams: the joints of a design, like the mates of an assembly.
//!
//! A seam is sewn along one line, from its start to its end. Every layer lists its runs in
//! that order, so the first runs of all layers meet at the start of the seam.
//!
//! The direction in which a run follows its edge comes from how its layer lies. Seen from
//! above, a layer with its right side up is followed counterclockwise around the piece as
//! cut, and one with its right side down clockwise. A mirrored piece swaps the two, because
//! its edges run the other way around. So does a layer on the other side of the stitching,
//! which is where a lapped seam has all layers but the first. [`Seam::is_reversed`] applies the
//! rule.

use serde::{Deserialize, Serialize};

/// Part of one edge of one piece, as fractions of the edge's length from its `from` point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EdgeRun {
    pub piece: String,
    pub edge: String,
    pub start: f64,
    pub end: f64,
}

/// Which way a layer's right side points when the seam is sewn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Face {
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SeamKind {
    Plain,
    French,
    FlatFelled,
    Lapped,
    Bound,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub runs: Vec<EdgeRun>,
    pub face: Face,
    /// Intended length divided by the length of the first layer: 1.04 eases 4 percent in.
    pub ease_ratio: f64,
    pub allowance_mm: f64,
}

/// Two or more layers sewn together along one line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Seam {
    pub kind: SeamKind,
    pub layers: Vec<Layer>,
    /// Fractions of the seam left unsewn, for turning the work right side out.
    pub opening: Option<(f64, f64)>,
}

impl Seam {
    /// True when the seam follows a layer's runs from the edge's `to` point toward its `from`
    /// point. The first layer is 0.
    #[must_use]
    pub fn is_reversed(&self, layer: usize, mirrored: bool) -> bool {
        let is_down = self.layers[layer].face == Face::Down;
        let is_across = self.kind == SeamKind::Lapped && layer > 0;
        (is_down != is_across) != mirrored
    }
}
