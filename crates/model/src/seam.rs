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

use crate::{Caught, HeldZip};

/// Part of one edge of one piece, as fractions of the edge's length from its `from` point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EdgeRun {
    pub piece: String,
    pub edge: String,
    pub start: f64,
    pub end: f64,
}

impl EdgeRun {
    #[must_use]
    pub fn whole(piece: &str, edge: &str) -> Self {
        Self {
            piece: piece.to_owned(),
            edge: edge.to_owned(),
            start: 0.0,
            end: 1.0,
        }
    }

    #[must_use]
    pub fn is_whole(&self) -> bool {
        self.start <= 1e-9 && self.end >= 1.0 - 1e-9
    }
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
    /// The two legs of a dart. The fabric between them is folded and stays.
    Dart,
    /// The two halves of what a pleat takes up at an edge.
    Pleat,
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
    /// Ends of straps and cords that lie between the first layer and the next.
    pub caught: Vec<Caught>,
    pub zip: Option<HeldZip>,
    /// Fractions of the seam left unsewn, for turning the work right side out.
    pub opening: Option<(f64, f64)>,
    /// What the opening is for when it stays, such as "the cord".
    pub open_for: Option<String>,
    /// What a person who sews calls it, such as "the back, from the tail to the neck".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

impl Seam {
    /// True when a binding goes around the cut edges of all layers, which then have no allowance.
    #[must_use]
    pub fn is_edge_bound(&self) -> bool {
        self.kind == SeamKind::Bound && self.layers.iter().all(|l| l.allowance_mm <= 0.0)
    }

    /// True when the seam follows a layer's runs from the edge's `to` point toward its `from`
    /// point. The first layer is 0.
    #[must_use]
    pub fn is_reversed(&self, layer: usize, mirrored: bool) -> bool {
        self.kind.reverses(layer, self.layers[layer].face, mirrored)
    }
}

impl SeamKind {
    /// True for what is folded within one piece, without an allowance or a second layer.
    #[must_use]
    pub fn is_within_piece(self) -> bool {
        matches!(self, Self::Dart | Self::Pleat)
    }

    /// See [`Seam::is_reversed`], for a layer that is not in a seam yet.
    #[must_use]
    pub fn reverses(self, layer: usize, face: Face, mirrored: bool) -> bool {
        let is_across = self == Self::Lapped && layer > 0;
        ((face == Face::Down) != is_across) != mirrored
    }
}
