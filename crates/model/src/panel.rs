//! Flat shapes (panels) and the cut copies of them (pieces).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A position in panel coordinates: x runs along the weft, y along the warp.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x_mm: f64,
    pub y_mm: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Curve {
    Line,
    /// A cubic Bezier. The control points are absolute panel coordinates.
    Cubic {
        control_1: Point,
        control_2: Point,
    },
}

/// A stretch of the sewing line between two named points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub curve: Curve,
}

/// A flat shape on the sewing line, without seam allowance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Panel {
    pub material: String,
    pub points: BTreeMap<String, Point>,
    pub edges: BTreeMap<String, Edge>,
    /// The edge names in counterclockwise order, with the fabric's right side up.
    pub outline: Vec<String>,
    /// What is printed inside the shape: a place for one point, a line for more.
    pub marks: BTreeMap<String, Vec<Point>>,
    pub darts: BTreeMap<String, Dart>,
    /// The x of a line about which the panel was drawn as a half, to be cut on a fold.
    pub fold_x_mm: Option<f64>,
    /// Names for edges that darts and folds have split, with the parts in outline order.
    pub chains: BTreeMap<String, Vec<String>>,
}

/// Fabric that is taken up within a piece and stays on it: a wedge that is sewn shut, or a pleat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dart {
    /// The two edges that are sewn to each other, in outline order: from the outline to the tip,
    /// and back.
    pub legs: [String; 2],
    /// The point where the legs meet. It lies inside for a dart, and on the edge for a pleat.
    pub tip: String,
    /// `None` for a dart.
    pub pleat: Option<Pleat>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pleat {
    /// The leg, 0 or 1, whose end on the outline becomes the visible fold. It is laid onto the end
    /// of the other leg.
    pub over: usize,
    /// The same pleat at the opposite edge, when its folds run across the piece.
    pub partner: Option<String>,
}

/// How an edge that is in no seam is treated.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Finish {
    /// Folded to the wrong side `folds` times, each `depth_mm` deep, and stitched.
    Hem {
        depth_mm: f64,
        folds: u32,
    },
    /// Left as cut, `allowance_mm` outside the sewing line.
    Raw {
        allowance_mm: f64,
    },
    Serged {
        allowance_mm: f64,
    },
    /// Covered by a binding that ends at the sewing line.
    Bound,
    /// Ends up inside when a strap is made. It needs no work of its own.
    Inside {
        allowance_mm: f64,
    },
}

impl Finish {
    /// The width to cut outside the sewing line.
    #[must_use]
    pub fn allowance_mm(&self) -> f64 {
        match self {
            Self::Hem { depth_mm, folds } => depth_mm * f64::from(*folds),
            Self::Raw { allowance_mm }
            | Self::Serged { allowance_mm }
            | Self::Inside { allowance_mm } => *allowance_mm,
            Self::Bound => 0.0,
        }
    }

    /// True when the finish takes no work.
    #[must_use]
    pub fn is_left_alone(&self) -> bool {
        matches!(self, Self::Raw { .. } | Self::Inside { .. })
    }
}

/// One cut copy of a panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub panel: String,
    /// Cut with the pattern turned over, for the other half of a left and right pair.
    pub mirrored: bool,
    /// Treatments of edges that are in no seam, by edge name.
    pub finishes: BTreeMap<String, Finish>,
}
