//! Pieces as the layers of a seam: finds which of their edges lie on each other.
//!
//! The outlines are laid on each other as they lie in the seam, some of them turned over, with their middles in
//! one place and their tops the same way. The edges whose corners are nearest to each other belong together.

use anyhow::{Context, bail};
use seamwright_core::{Design, Point};

use crate::value::{EdgeRef, Item, ItemValue};

/// An outline as an author sees it: one edge where a dart or a fold has split it.
struct Outline {
    piece: ItemValue,
    names: Vec<String>,
    /// Where each edge starts, around the middle of the shape.
    corners: Vec<Point>,
    /// From one corner of its bounding box to the other.
    size_mm: f64,
}

/// Which edge of another outline lies on each edge of the first one.
struct Match {
    /// By the places in the outlines.
    of: Vec<usize>,
    /// The mean distance between the corners.
    miss_mm: f64,
}

impl Outline {
    fn new(design: &Design, piece: &ItemValue) -> anyhow::Result<Self> {
        let edges = piece.around(&[], false)?;
        let edges: Vec<EdgeRef> = edges.iter().filter_map(edge_of).collect();
        let start = |edge: &EdgeRef| {
            let panel = design.panels.get(&edge.panel)?;
            let first = panel.edges.get(&edge.parts.first()?.edge)?;
            panel.points.get(&first.from).copied()
        };
        let corners: Option<Vec<Point>> = edges.iter().map(start).collect();
        let corners = corners.with_context(|| format!("{piece} has an edge without a start"))?;
        let bound = |of: fn(&Point) -> f64, pick: fn(f64, f64) -> f64| {
            corners.iter().map(of).reduce(pick).unwrap_or_default()
        };
        let low = Point::new(bound(|p| p.x, f64::min), bound(|p| p.y, f64::min));
        let high = Point::new(bound(|p| p.x, f64::max), bound(|p| p.y, f64::max));
        let middle = low.midpoint(high).to_vec2();
        Ok(Self {
            piece: piece.clone(),
            names: edges.into_iter().map(|e| e.name).collect(),
            corners: corners.into_iter().map(|p| p - middle).collect(),
            size_mm: low.distance(high),
        })
    }

    /// The best match with an outline that lies the same way up, or turned over.
    fn matched(&self, other: &Self, is_turned: bool) -> Match {
        let count = self.names.len();
        let place = |start: usize, i: usize| {
            if is_turned {
                (start + count - i) % count
            } else {
                (start + i) % count
            }
        };
        let miss = |start: usize| -> f64 {
            let pairs = self.corners.iter().enumerate().map(|(i, here)| {
                let there = place(start, i);
                if is_turned {
                    // Turned over, an edge starts where it ends as drawn.
                    let end = other.corners[(there + 1) % count];
                    here.distance(Point::new(-end.x, end.y))
                } else {
                    here.distance(other.corners[there])
                }
            });
            pairs.sum::<f64>() / f64::from(u32::try_from(count).unwrap_or(1).max(1))
        };
        let best = (0..count).map(|start| (miss(start), start));
        let best = best.min_by(|a, b| a.0.total_cmp(&b.0));
        let (miss_mm, start) = best.unwrap_or_default();
        Match {
            of: (0..count).map(|i| place(start, i)).collect(),
            miss_mm,
        }
    }
}

fn edge_of(value: &ItemValue) -> Option<EdgeRef> {
    match &*value.0 {
        Item::Edge(edge) => Some(edge.clone()),
        _ => None,
    }
}

/// A piece that is a layer, with whether the seam sees it turned over. `None` is for batting, which can lie
/// either way.
pub(crate) struct Lying {
    pub piece: ItemValue,
    pub is_turned: Option<bool>,
}

/// The edges of every layer in the order in which the seam passes them. `left_out` has names of edges of the
/// first piece that has sides.
pub(crate) fn paired(
    design: &Design,
    layers: &[Lying],
    left_out: &[String],
) -> anyhow::Result<Vec<Vec<EdgeRef>>> {
    /// Shapes whose corners are this far apart, as a share of their size, are different ones.
    const UNLIKE: f64 = 0.2;
    /// A share that a drawing does not have by chance.
    const CLOSE: f64 = 0.03;
    let first = layers.iter().find(|l| l.is_turned.is_some());
    let first = first.or(layers.first()).context("a seam needs layers")?;
    let outline = Outline::new(design, &first.piece)?;
    let kept = first.piece.around(left_out, false)?;
    let kept: Vec<String> = kept.iter().filter_map(edge_of).map(|e| e.name).collect();
    let is_first_turned = first.is_turned.unwrap_or(false);
    let of_layer = |layer: &Lying| -> anyhow::Result<Vec<EdgeRef>> {
        let other = Outline::new(design, &layer.piece)?;
        if other.names.len() != outline.names.len() {
            bail!(
                "{} has {} edges and {} has {}, so they cannot be paired. List the edges of both, from the same end",
                outline.piece,
                outline.names.len(),
                other.piece,
                other.names.len()
            );
        }
        let [same, turned] = [false, true].map(|is| outline.matched(&other, is));
        let found = match layer.is_turned {
            Some(is) => {
                let (found, instead) = if is == is_first_turned {
                    (same, turned)
                } else {
                    (turned, same)
                };
                let size = outline.size_mm.min(other.size_mm);
                if found.miss_mm > CLOSE * size && instead.miss_mm < 0.5 * found.miss_mm {
                    bail!(
                        "{} lies on {} the wrong way around. Cut one of the two the other way: piece(..., mirrored = True)",
                        other.piece,
                        outline.piece
                    );
                }
                if found.miss_mm > UNLIKE * size {
                    bail!(
                        "{} and {} are drawn too differently to pair their edges. List the edges of both, from the same end",
                        outline.piece,
                        other.piece
                    );
                }
                found
            }
            None if turned.miss_mm < same.miss_mm => turned,
            None => same,
        };
        let edge = |name: &String| {
            let at = outline.names.iter().position(|n| n == name)?;
            edge_of(&other.piece.edge(&other.names[found.of[at]])?)
        };
        let edges: Option<Vec<EdgeRef>> = kept.iter().map(edge).collect();
        edges.with_context(|| format!("{} has no edges to pair", other.piece))
    };
    layers.iter().map(of_layer).collect()
}
