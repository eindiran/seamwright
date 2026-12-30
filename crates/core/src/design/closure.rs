use kurbo::Point;

use super::EdgeName;

/// Something with two halves that hold each other when the work is closed, such as a snap.
#[derive(Debug, Clone, PartialEq)]
pub struct Closure {
    /// In words, as it is bought.
    pub what: String,
    /// Of a tape or a patch: along the edges that meet, and across.
    pub size_mm: Option<[f64; 2]>,
    /// The one that ends up on top comes first.
    pub halves: [Half; 2],
    /// `None` when nothing in the design tells how it is closed.
    pub meet: Option<Meet>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Half {
    pub piece: String,
    /// On the panel of the piece.
    pub at: Point,
}

/// How the two pieces lie when the work is closed.
#[derive(Debug, Clone, PartialEq)]
pub struct Meet {
    /// An edge of each piece, in parts where a dart or a fold splits it.
    pub edges: [Vec<EdgeName>; 2],
    pub lying: Lying,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lying {
    /// The right sides face each other, as those of a flap and of what it covers. The first edge stays away from the second
    /// one by a distance, such as the depth of a bag.
    Facing { apart_mm: f64 },
    /// Both right sides point up, and the first piece lies on the second one by this width, as the two fronts of a coat.
    Lapped { by_mm: f64 },
}

impl Closure {
    /// What each half is called.
    #[must_use]
    pub fn names(&self) -> [&'static str; 2] {
        let what = self.what.to_lowercase();
        if what.contains("button") {
            ["the buttonhole", "the button"]
        } else if what.contains("loop") {
            ["the hook side", "the loop side"]
        } else {
            ["one half", "the other half"]
        }
    }
}
