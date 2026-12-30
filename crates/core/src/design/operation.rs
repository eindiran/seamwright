//! The order of work, like a routing sheet.

use kurbo::Point;

use super::TrimEnd;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EdgeName {
    pub piece: String,
    pub edge: String,
}

/// What an operation works on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Seam {
        seam: String,
    },
    Edges {
        edges: Vec<EdgeName>,
    },
    Piece {
        piece: String,
    },
    /// A zip that two seams hold by its sides, as a way in.
    Zip {
        zipper: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Attached {
    /// `end` is `None` for a trim that is stitched on along its length.
    Trim { trim: String, end: Option<TrimEnd> },
    /// A form such as a stuffed limb, by one of its pieces. The edges are its open end, which this
    /// closes. A form that is closed has none.
    Form { piece: String, edges: Vec<EdgeName> },
    /// Something bought that is set in one place, such as a rivet, in words.
    Hardware { what: String },
}

/// Where a piece is stitched.
#[derive(Debug, Clone, PartialEq)]
pub enum Stitching {
    /// A mark of the piece that is a line.
    Mark(String),
    /// Parallel rows over the piece and all that lies flat with it. The angle is counted from the right, as the piece
    /// is drawn.
    Rows { apart_mm: f64, angle_deg: f64 },
}

/// Points of a piece that are drawn together, so that it gets smaller there.
#[derive(Debug, Clone, PartialEq)]
pub struct Smocking {
    pub piece: String,
    /// On the panel of the piece.
    pub lines: Vec<Vec<Point>>,
    /// Across and up, before and after.
    pub flat_mm: [f64; 2],
    pub finished_mm: [f64; 2],
}

#[derive(Debug, Clone, PartialEq)]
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
    /// Put on a closure, or one of its halves by its number.
    Set {
        closure: String,
        half: Option<usize>,
    },
    /// Stitch along lines, through a piece and all that it lies on.
    Stitch {
        piece: String,
        along: Vec<Stitching>,
    },
    /// Draw the points of each line together, by hand.
    Smock(Smocking),
    /// Lay pieces on each other, from the bottom, and baste or quilt them together.
    Stack {
        pieces: Vec<String>,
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
    /// Pull a cord or a tape through a hem.
    Thread {
        trim: String,
        through: Vec<EdgeName>,
    },
    /// Push fiber, or something bought in its own form such as a cushion pad, into the work.
    Stuff {
        what: String,
        through: Target,
        /// The width and height of something with a form of its own.
        size_mm: Option<[f64; 2]>,
    },
    /// Work that the model does not describe. The step's note says what to do.
    Manual,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub operation: Operation,
    /// Text for the person sewing, when the operation alone does not say enough.
    pub note: Option<String>,
}
