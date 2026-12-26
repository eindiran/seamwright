//! The order of work, like a routing sheet.

use serde::{Deserialize, Serialize};

/// What an operation works on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "on", rename_all = "snake_case")]
pub enum Target {
    Seam { seam: String },
    Edge { piece: String, edge: String },
    Piece { piece: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Operation {
    /// Sew a seam, apart from its opening.
    Sew {
        seam: String,
    },
    /// Sew a seam's opening shut.
    Close {
        seam: String,
    },
    /// Pull the work right side out through a seam's opening or an unsewn edge.
    Turn {
        through: Target,
    },
    /// Apply the finish that an edge has.
    Finish {
        piece: String,
        edge: String,
    },
    Press {
        target: Target,
    },
    Topstitch {
        target: Target,
    },
    /// Fuse one piece, such as interfacing, to the wrong side of another.
    Fuse {
        piece: String,
        onto: String,
    },
    /// Work that the model does not describe. The step's note says what to do.
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub operation: Operation,
    /// Text for the person sewing, when the operation alone does not say enough.
    pub note: Option<String>,
}
