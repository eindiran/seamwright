//! Where an allowance has to be clipped. A layer that is sewn around a curve or a corner of another one
//! bends with it, and then its cut edge has a longer way to go than it was cut for.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::Vec2;

use crate::geometry::measured::listed;
use crate::geometry::path::{Path, SAME_PLACE_MM, paths};
use crate::sewability::hem::stretch_along;
use crate::{Design, Seam, SeamKind, Units};

/// What to clip in a seam, in words: a sentence for the curves and one for the corners that a piece is sewn
/// around.
pub(crate) fn clips(design: &Design, seam: &Seam) -> Vec<String> {
    /// A part of a curve this long is looked at as one.
    const PART_MM: f64 = 20.0;
    const STEP_MM: f64 = 5.0;
    /// As a share of its length, a cut edge that has to grow by more than this pulls the seam into
    /// folds. It is a rule of thumb: with 1 cm of allowance, a radius of 5 cm.
    const PULLS: f64 = 0.2;
    const CORNER_DEG: f64 = 30.0;
    // In the other kinds the allowances lie on both sides of the stitching, or are enclosed.
    if seam.kind != SeamKind::Plain {
        return Vec::new();
    }
    let paths = paths(design, seam);
    let length = paths.first().map_or(0.0, |p| p.length_mm);
    let starts = std::iter::successors(Some(0.0), |at| Some(at + STEP_MM));
    // Each piece to clip, at corners or not, with the pieces that turn there. It has none where it curves
    // inward itself, more than the other one bulges.
    let mut found: BTreeMap<(&str, bool), BTreeSet<&str>> = BTreeMap::new();
    for start in starts.take_while(|at| at + PART_MM <= length) {
        let (from, to) = (start / length, (start + PART_MM) / length);
        let turns = paths.iter().zip(&seam.layers);
        let turns: Vec<(Turn, f64)> = turns
            .filter_map(|(path, layer)| Some((turn(path, from, to)?, layer.allowance_mm)))
            .collect();
        for (here, width) in &turns {
            let gives = stretch_along(design, here.piece, here.way);
            for (there, _) in &turns {
                let grows = width * (there.outward - here.outward) / PART_MM;
                if grows - gives > PULLS {
                    let is_corner = (there.corner - here.corner).to_degrees() > CORNER_DEG;
                    let around = found.entry((here.piece, is_corner)).or_default();
                    if there.outward > -here.outward {
                        around.insert(there.piece);
                    }
                }
            }
        }
    }
    let often = match design.units {
        Units::Millimeters => "every centimeter",
        Units::Inches => "every half inch",
    };
    let told = found.into_iter().map(|((piece, is_corner), around)| {
        let around = listed(around.into_iter().map(str::to_owned).collect());
        let place = match (is_corner, around.is_empty()) {
            (true, true) => "at its inner corners".to_owned(),
            (true, false) => format!("at the corners of {around}"),
            (false, true) => format!("{often} where it curves inward"),
            (false, false) => format!("{often} around the curves of {around}"),
        };
        format!("clip the allowance of {piece} {place}")
    });
    told.collect()
}

/// How a layer turns along a part of a seam.
struct Turn<'a> {
    piece: &'a str,
    /// In radians. It is positive where the piece bulges toward its allowance.
    outward: f64,
    /// The part of it that is in corners.
    corner: f64,
    way: Vec2,
}

/// `None` where the layer goes from one piece on to another, or has a fold.
fn turn<'a>(path: &Path<'a>, from: f64, to: f64) -> Option<Turn<'a>> {
    let legs = path.legs.iter();
    let legs: Vec<_> = legs
        .filter(|leg| leg.begin < to - 1e-6 && leg.end > from + 1e-6)
        .collect();
    let first = legs.first()?;
    let piece = first.run.piece.as_str();
    let is_backward = first.on_edge(first.end) < first.on_edge(first.begin);
    // Edges run counterclockwise, so a left turn along one bulges outward.
    let between = |a: Vec2, b: Vec2| {
        let turn = a.cross(b).atan2(a.dot(b));
        if is_backward { -turn } else { turn }
    };
    let mut corner = 0.0;
    for pair in legs.windows(2) {
        let (here, there) = (pair[0], pair[1]);
        let (end, arriving) = here.shape.at(here.on_edge(here.end));
        let (start, leaving) = there.shape.at(there.on_edge(there.begin));
        if there.run.piece != piece || end.distance(start) > SAME_PLACE_MM {
            return None;
        }
        corner += between(arriving, leaving);
    }
    let last = legs.last()?;
    let begin = first.shape.at(first.on_edge(from)).1;
    let end = last.shape.at(last.on_edge(to)).1;
    Some(Turn {
        piece,
        outward: between(begin, end),
        corner,
        way: begin,
    })
}
