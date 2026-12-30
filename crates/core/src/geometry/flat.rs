//! Pieces that are sewn to each other, opened, and laid out on a table with their right sides up, such as the
//! squares of a patchwork.
//!
//! Two pieces lie flat when every stretch of a seam brings their edges together in one place. A seam that
//! closes a tube or goes around a corner does not, and is left out.

use std::collections::BTreeMap;

use kurbo::{Affine, Point, Rect, Vec2};

use crate::geometry::joined::{Place, stretches};
use crate::geometry::outline::{bounds, reach_outside, sewing_line};
use crate::geometry::stitched;
use crate::{Design, Operation, Seam};

/// Edges that miss each other by more do not lie flat.
const MISS_MM: f64 = 2.0;

/// Where the pieces of one part of the work lie. Each motion takes a place of the panel, as it is drawn, to the
/// table.
#[derive(Debug, Clone, Default)]
pub(crate) struct Flat<'a>(pub BTreeMap<&'a str, Affine>);

impl<'a> Flat<'a> {
    /// The sewing lines of the pieces where they lie.
    pub fn outlines(&self, design: &Design) -> Vec<(&'a str, Vec<Point>)> {
        let line = |(piece, motion): (&&'a str, &Affine)| {
            let line = sewing_line(design.panel_of(piece)?);
            Some((*piece, line.into_iter().map(|p| *motion * p).collect()))
        };
        self.0.iter().filter_map(line).collect()
    }

    pub fn bounds(&self, design: &Design) -> Rect {
        let lines = self.outlines(design).into_iter().flat_map(|(_, line)| line);
        let (low, high) = bounds(&lines.collect::<Vec<_>>());
        Rect::from_points(low, high)
    }

    /// How far a place on the table is from the closest piece. 0 on a piece.
    pub fn away(&self, design: &Design, at: Point) -> f64 {
        let from = |(piece, motion): (&&str, &Affine)| {
            let own = motion.inverse() * at;
            let panel = design.panel_of(piece);
            panel.map_or(f64::INFINITY, |panel| reach_outside(panel, &[own]))
        };
        self.0.iter().map(from).fold(f64::INFINITY, f64::min)
    }
}

/// The parts of the work after the steps for which `is_done` is true. A piece that nothing is sewn to is a part
/// of its own.
pub(crate) fn lay_flat<'a>(design: &'a Design, is_done: impl Fn(&str) -> bool) -> Vec<Flat<'a>> {
    let own = |(name, piece): (&'a String, &crate::Piece)| {
        // Seen from its right side, a piece that is cut turned over is drawn turned over.
        let motion = if piece.mirrored {
            Affine::FLIP_X
        } else {
            Affine::IDENTITY
        };
        Flat(BTreeMap::from([(name.as_str(), motion)]))
    };
    let mut parts: Vec<Flat> = design.pieces.iter().map(own).collect();
    let seams = design
        .steps
        .iter()
        .filter_map(|step| match &step.operation {
            Operation::Sew { seam } if is_done(seam) => design.seams.get_key_value(seam),
            _ => None,
        });
    for (name, seam) in seams {
        if let Some((first, second, motion)) = opened(design, &parts, name, seam) {
            let moved = std::mem::take(&mut parts[second]).0;
            let moved = moved.into_iter().map(|(piece, own)| (piece, motion * own));
            parts[first].0.extend(moved);
            parts.retain(|part| !part.0.is_empty());
        }
    }
    parts
}

/// The two parts that a seam joins, and how the second one has to be moved to lie beside the first. `None` when
/// they do not lie flat then.
fn opened(
    design: &Design,
    parts: &[Flat],
    name: &str,
    seam: &Seam,
) -> Option<(usize, usize, Affine)> {
    if seam.layers.len() != 2 || seam.kind.is_within_piece() || seam.is_edge_bound() {
        return None;
    }
    let part_of = |place: &Place| parts.iter().position(|p| p.0.contains_key(place.piece));
    let lies = |part: usize, place: &Place| parts[part].0[place.piece] * place.position;
    let mut found: Option<(usize, usize, Affine)> = None;
    for stretch in stretches(design, name, seam) {
        let [start, end] = &stretch.ends;
        let places = [start, &stretch.middle, end];
        let (first, second) = (part_of(&start[0])?, part_of(&start[1])?);
        if first == second {
            return None;
        }
        let here = places.map(|p| lies(first, &p[0]));
        let there = places.map(|p| lies(second, &p[1]));
        let (one, other, motion) =
            *found.get_or_insert_with(|| (first, second, onto(&there, &here)));
        let is_there = here
            .iter()
            .zip(&there)
            .all(|(a, b)| a.distance(motion * *b) < MISS_MM);
        if (one, other) != (first, second) || !is_there {
            return None;
        }
    }
    found
}

/// The turn and shift that take the start of one line to the start of another, and its end toward the other end.
fn onto(from: &[Point; 3], to: &[Point; 3]) -> Affine {
    let angle = |line: &[Point; 3]| (line[2] - line[0]).atan2();
    let turn = Affine::rotate(angle(to) - angle(from));
    let shift: Vec2 = to[0] - turn * from[0];
    Affine::translate(shift) * turn
}

/// A picture of pieces that lie beside each other, such as a patchwork, y up, as seen from the right side.
#[derive(Debug, Clone)]
pub struct Layout {
    /// Each piece with its outline.
    pub pieces: Vec<(String, Vec<Point>)>,
    /// The stitching that goes over them.
    pub stitching: Vec<Vec<Point>>,
}

/// The patchworks of a design: parts of at least nine pieces that lie flat.
#[must_use]
pub fn layouts(design: &Design) -> Vec<Layout> {
    const LEAST: usize = 9;
    let parts = lay_flat(design, |_| true);
    let large = parts.iter().filter(|part| part.0.len() >= LEAST);
    let stitched = || (0..design.steps.len()).flat_map(|i| stitched::of_step(design, i));
    let named = |part: &Flat| {
        let lines = part.outlines(design).into_iter();
        let on_part = stitched().filter_map(|(piece, line)| {
            let motion = *part.0.get(piece)?;
            Some(line.into_iter().map(|p| motion * p).collect())
        });
        Layout {
            pieces: lines
                .map(|(piece, line)| (piece.to_owned(), line))
                .collect(),
            stitching: on_part.collect(),
        }
    };
    large.map(named).collect()
}
