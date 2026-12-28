//! The order of work, like a routing sheet.

use serde::{Deserialize, Serialize};

use crate::{Point, TrimEnd};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EdgeName {
    pub piece: String,
    pub edge: String,
}

/// What an operation works on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "on", rename_all = "snake_case")]
pub enum Target {
    Seam { seam: String },
    Edges { edges: Vec<EdgeName> },
    Piece { piece: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "snake_case")]
pub enum Attached {
    /// `end` is `None` for a trim that is stitched on along its length.
    Trim {
        trim: String,
        end: Option<TrimEnd>,
    },
    Bow {
        bow: String,
    },
    /// A form such as a stuffed limb, by one of its pieces. The edges are its open end, which this
    /// closes. A form that is closed has none.
    Form {
        piece: String,
        edges: Vec<EdgeName>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Apply the finish that each edge has.
    Finish {
        edges: Vec<EdgeName>,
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
    /// Fold, sew, and turn a strip of fabric into a strap.
    Make {
        trim: String,
    },
    /// Put a bow together from its finished parts.
    MakeBow {
        bow: String,
    },
    /// Stitch something onto a marked place of a piece.
    Attach {
        what: Attached,
        piece: String,
        mark: String,
    },
    /// Stitch a piece flat onto another one, such as a patch pocket. Edges that are not listed stay
    /// open.
    SewOn {
        piece: String,
        onto: String,
        /// Where the origin of the piece's panel lies on the other panel.
        at: Point,
        edges: Vec<EdgeName>,
    },
    /// Lay pieces on each other, from the bottom, and baste or quilt them together.
    Stack {
        pieces: Vec<String>,
        /// What stays without batting, such as a flap, where the batting is smaller than the work.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bare_for: Option<String>,
    },
    /// Put finished work into other work, such as a lining into its shell.
    Insert {
        piece: String,
        into: String,
    },
    /// Sew a zip into a seam's opening, which stays a way in and out.
    Zip {
        seam: String,
        what: String,
    },
    /// Open a zip that seams hold by its sides, so that the work can be turned through it.
    OpenZip {
        zipper: String,
    },
    /// Pull a cord or a tape through a hem.
    Thread {
        trim: String,
        through: Vec<EdgeName>,
    },
    Stuff {
        through: Target,
        filling: String,
        /// `None` when the volume is to be estimated from the pieces.
        volume_mm3: Option<f64>,
    },
    /// Push something bought into the work, such as a cushion pad. It stays in its form.
    InsertPad {
        what: String,
        through: Target,
        /// Its width and height, when the author gave them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size_mm: Option<[f64; 2]>,
    },
    /// Embroider something by hand, or with the machine, at a place on a piece's panel.
    Embroider {
        what: String,
        piece: String,
        at: Point,
        thread: String,
    },
    /// Stitch along lines that are marks of a piece, through all that lies on each other there, such as
    /// between the parts of a pocket.
    StitchLine {
        piece: String,
        marks: Vec<String>,
    },
    /// Work that the model does not describe. The step's note says what to do.
    Manual,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub operation: Operation,
    /// Text for the person sewing, when the operation alone does not say enough.
    pub note: Option<String>,
}
