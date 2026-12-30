//! Where an allowance has to be clipped. A layer that is sewn around a curve or a corner of another one
//! bends with it, and then its cut edge has a longer way to go than it was cut for. Where all layers turn
//! inward together, the allowance is folded back beside the seam, and its cut edge has a longer way there.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::{Point, Vec2};

use crate::geometry::measured::listed;
use crate::geometry::outline::EdgeShape;
use crate::geometry::path::{Path, SAME_PLACE_MM, paths};
use crate::pattern::few;
use crate::sewability::hem::stretch_along;
use crate::work::stack::is_batting;
use crate::{Design, Seam, SeamKind, Units};

/// Where a piece is clipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    OwnCurves,
    OwnCorners,
    CurvesOfOthers,
    CornersOfOthers,
}

#[derive(Debug)]
struct Clip<'a> {
    /// The pieces that turn there, when it is not the clipped one itself.
    around: BTreeSet<&'a str>,
    /// Of the tightest curve there.
    radius_mm: f64,
}

/// What to clip in a seam, in words: a sentence for the curves and one for the corners that a piece is sewn
/// around.
pub(crate) fn clips<'a>(design: &'a Design, seam: &'a Seam) -> Vec<String> {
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
    let long = PART_MM.min(length);
    let starts = std::iter::successors(Some(0.0), |at| Some(at + STEP_MM));
    let mut found: BTreeMap<(Place, &'a str), Clip<'a>> = BTreeMap::new();
    for start in starts.take_while(|at| at + long <= length + 1e-6) {
        let (from, to) = (start / length, (start + long) / length);
        let turns = paths.iter().zip(&seam.layers);
        let turns: Vec<(Turn<'a>, f64)> = turns
            .filter_map(|(path, layer)| Some((turn(path, from, to)?, layer.allowance_mm)))
            .collect();
        let is_shared = turns.len() == paths.len() && turns.iter().all(|(t, _)| t.outward < 0.0);
        // Batting is trimmed close to the stitching instead.
        for (here, width) in turns.iter().filter(|(t, _)| !is_batting(design, t.piece)) {
            let gives = stretch_along(design, here.piece, here.way);
            let mut pull = |by: f64, corner: f64, around: Option<&Turn<'a>>| {
                if width * by / long - gives <= PULLS {
                    return;
                }
                let place = match (corner.to_degrees() > CORNER_DEG, around) {
                    (false, None) => Place::OwnCurves,
                    (true, None) => Place::OwnCorners,
                    (false, Some(_)) => Place::CurvesOfOthers,
                    (true, Some(_)) => Place::CornersOfOthers,
                };
                let clip = found.entry((place, here.piece)).or_insert(Clip {
                    around: BTreeSet::new(),
                    radius_mm: f64::INFINITY,
                });
                clip.radius_mm = clip.radius_mm.min(around.unwrap_or(here).radius_mm);
                clip.around.extend(around.map(|t| t.piece));
            };
            for (there, _) in &turns {
                // It curves inward itself, more than the other one bulges.
                let is_own = there.outward <= -here.outward;
                pull(
                    there.outward - here.outward,
                    there.corner - here.corner,
                    (!is_own).then_some(there),
                );
            }
            if is_shared {
                // From one side of the stitching to the other.
                pull(-2.0 * here.outward, -here.corner, None);
            }
        }
    }
    let pieces = seam.layers.iter().flat_map(|l| &l.runs).map(|r| &r.piece);
    let pieces: BTreeSet<&String> = pieces.filter(|p| !is_batting(design, p)).collect();
    told(design.units, pieces.len(), &found)
}

/// Pieces that are clipped alike share a sentence. `count` is how many pieces the seam has.
fn told(units: Units, count: usize, found: &BTreeMap<(Place, &str), Clip>) -> Vec<String> {
    /// More pieces than that are not all named.
    const MOST: usize = 4;
    let mut alike: Vec<(Place, String, String, Vec<String>)> = Vec::new();
    for ((place, piece), clip) in found {
        let names: Vec<&str> = clip.around.iter().copied().collect();
        let around = if names.len() > MOST {
            few(&names, MOST - 1, ", ")
        } else {
            listed(names.into_iter().map(str::to_owned).collect())
        };
        let often = often(units, clip.radius_mm);
        let known = alike
            .iter_mut()
            .find(|(p, a, o, _)| (p, a, o) == (place, &around, &often));
        match known {
            Some((.., pieces)) => pieces.push((*piece).to_owned()),
            None => alike.push((*place, around, often, vec![(*piece).to_owned()])),
        }
    }
    let one = |(place, around, often, pieces): (Place, String, String, Vec<String>)| {
        let (its, curves) = match pieces.len() {
            1 => ("its", "it curves"),
            n if n == count => ("the", "the seam curves"),
            _ => ("their", "they curve"),
        };
        let is_own = matches!(place, Place::OwnCurves | Place::OwnCorners);
        let place = match place {
            Place::OwnCurves => format!("{often} where {curves} inward"),
            Place::OwnCorners => format!("at {its} inner corners"),
            Place::CurvesOfOthers => format!("{often} around the curves of {around}"),
            Place::CornersOfOthers => format!("at the corners of {around}"),
        };
        if is_own && pieces.len() == count {
            return format!("clip the allowance {place}");
        }
        format!("clip the allowance of {} {place}", listed(pieces))
    };
    alike.into_iter().map(one).collect()
}

/// How far the clips are apart. In a tight curve, each one takes about as much of the turn as in a wide one.
fn often(units: Units, radius_mm: f64) -> String {
    /// Of the radius.
    const SHARE: f64 = 0.4;
    const CLOSEST_MM: f64 = 2.0;
    const FARTHEST_MM: f64 = 10.0;
    let apart = (SHARE * radius_mm).max(CLOSEST_MM);
    let often = match units {
        Units::Millimeters if apart >= FARTHEST_MM => "every centimeter",
        Units::Millimeters => return format!("every {apart:.0} mm"),
        Units::Inches if apart >= FARTHEST_MM => "every half inch",
        Units::Inches if apart >= FARTHEST_MM / 2.0 => "every quarter inch",
        Units::Inches => "every eighth of an inch",
    };
    often.to_owned()
}

/// How a layer turns along a part of a seam.
pub(crate) struct Turn<'a> {
    piece: &'a str,
    /// In radians. It is positive where the piece bulges toward its allowance.
    pub outward: f64,
    /// The part of it that is in corners.
    corner: f64,
    /// Of its curves, as if they were one.
    radius_mm: f64,
    way: Vec2,
}

/// `None` where the layer goes from one piece on to another, or has a fold.
pub(crate) fn turn<'a>(path: &Path<'a>, from: f64, to: f64) -> Option<Turn<'a>> {
    let legs = path.legs.iter();
    let legs: Vec<_> = legs
        .filter(|leg| leg.begin < to - 1e-6 && leg.end > from + 1e-6)
        .collect();
    let first = legs.first()?;
    let piece = first.run.piece.as_str();
    let is_backward = first.on_edge(first.end) < first.on_edge(first.begin);
    // Edges run counterclockwise, so a left turn along one bulges outward.
    let between = |a: Vec2, b: Vec2| a.cross(b).atan2(a.dot(b));
    // Added up along the way, because the whole turn can be more than half a circle.
    let (mut curve, mut corner) = (0.0, 0.0);
    let mut last: Option<(Point, Vec2)> = None;
    let mut walk: Vec<_> = legs.iter().collect();
    if is_backward {
        walk.reverse();
    }
    for leg in walk {
        if leg.run.piece != piece {
            return None;
        }
        let ends = [
            leg.on_edge(leg.begin.max(from)),
            leg.on_edge(leg.end.min(to)),
        ];
        let (a, b) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
        let ways = ways(&leg.shape, a, b);
        let (start, end) = (leg.shape.at(a).0, leg.shape.at(b).0);
        if let Some((before, arriving)) = last {
            if before.distance(start) > SAME_PLACE_MM {
                return None;
            }
            corner += between(arriving, ways[0]);
        }
        curve += ways.windows(2).map(|w| between(w[0], w[1])).sum::<f64>();
        last = ways.last().map(|way| (end, *way));
    }
    Some(Turn {
        piece,
        outward: curve + corner,
        corner,
        radius_mm: (to - from) * path.length_mm / f64::abs(curve).max(1e-9),
        way: first.shape.at(first.on_edge(from)).1,
    })
}

/// The directions along a part of an edge, in the order that it is drawn in.
fn ways(shape: &EdgeShape, from: f64, to: f64) -> Vec<Vec2> {
    let line = shape.between(from, to);
    let mut ways: Vec<Vec2> = line.windows(2).map(|w| w[1] - w[0]).collect();
    ways.retain(|way| way.hypot() > 1e-9);
    if from <= 0.0 {
        ways.insert(0, shape.end_directions[0]);
    }
    if to >= 1.0 {
        ways.push(shape.end_directions[1]);
    }
    if ways.is_empty() {
        ways.push(shape.at(from).1);
    }
    ways
}
