//! Rectangles that are measured on the fabric, and where their edges are notched: distances take the place of the
//! printed pattern.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::Point;

use crate::geometry::outline::{bounds, outward, signed_area};
use crate::geometry::path::{Leg, Path, SAME_PLACE_MM, paths};
use crate::geometry::trim::spans;
use crate::{Design, Seam};

/// Other layers with more joints than this along a seam are matched by its ends and corners.
const MOST_JOINTS: usize = 8;
/// A turn of another layer by more than this is a corner.
const CORNER_DEG: f64 = 30.0;

const SIDES: [(&str, &str); 4] = [
    ("bottom", "left"),
    ("right", "bottom"),
    ("top", "left"),
    ("left", "bottom"),
];

/// Whether a closed line is an upright rectangle. It may have points between its corners.
pub(crate) fn is_rectangle(line: &[Point]) -> bool {
    let (low, high) = bounds(line);
    let is_end = |v: f64, a: f64, b: f64| (v - a).abs() < 0.01 || (v - b).abs() < 0.01;
    let is_on = |p: &Point| is_end(p.x, low.x, high.x) || is_end(p.y, low.y, high.y);
    let full = (high.x - low.x) * (high.y - low.y);
    line.iter().all(is_on) && (signed_area(line).abs() - full).abs() < 1.0
}

/// The notches along one side with one use: their distances, and the letters of their seams.
type Notches<'a> = (Vec<f64>, BTreeSet<&'a str>);

/// What a notch is for.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Use {
    /// The other layers of some seams, by their letters.
    Match,
    /// The end of an opening.
    Opening(String),
    Strap(String),
}

/// Where a layer turns a corner, or goes on from one piece to another: the place as a fraction of the layer, and
/// whether it is a corner.
fn joints(path: &Path) -> Vec<(f64, bool)> {
    let joint = |pair: &[Leg]| {
        let way = |leg: &Leg, at: f64| {
            let way = leg.shape.at(leg.on_edge(at)).1;
            let is_backward = leg.on_edge(leg.end) < leg.on_edge(leg.begin);
            if is_backward { -way } else { way }
        };
        let (here, there) = (way(&pair[0], pair[0].end), way(&pair[1], pair[1].begin));
        let turn = here.cross(there).atan2(here.dot(there)).abs().to_degrees();
        let is_one = pair[0].run.piece == pair[1].run.piece;
        (is_one, turn, pair[1].begin)
    };
    let all = path.legs.windows(2).map(joint);
    let shown = all.filter(|(is_one, turn, _)| !is_one || *turn > CORNER_DEG);
    shown.map(|(is_one, _, at)| (at, is_one)).collect()
}

/// The places of a seam that a rectangle in it is notched at, as fractions, each with what it is for.
fn wanted(design: &Design, seam: &Seam, letter: &str, all: &[Path], own: usize) -> Vec<(f64, Use)> {
    let mut out: Vec<(f64, Use)> = Vec::new();
    if let Some((from, to)) = seam.opening {
        out.extend([from, to].map(|at| (at, Use::Opening(letter.to_owned()))));
    }
    for caught in &seam.caught {
        let spans = spans(design, seam, caught);
        let ends = spans.first().zip(spans.last());
        let ends = ends.map(|(first, last)| [first.0, last.1]);
        let what = Use::Strap(caught.trim.clone());
        out.extend(ends.into_iter().flatten().map(|at| (at, what.clone())));
    }
    let others = all.iter().enumerate().filter(|(i, _)| *i != own);
    let mut met: Vec<(f64, bool)> = others.flat_map(|(_, path)| joints(path)).collect();
    met.sort_by(|a, b| a.0.total_cmp(&b.0));
    let length = all[own].length_mm;
    // At one place, a corner counts more than a joint.
    let mut places: Vec<(f64, bool)> = Vec::new();
    for (at, is_corner) in met {
        match places.last_mut() {
            Some(last) if (last.0 - at) * length > -SAME_PLACE_MM => last.1 |= is_corner,
            _ => places.push((at, is_corner)),
        }
    }
    if places.len() > MOST_JOINTS {
        places.retain(|(_, is_corner)| *is_corner);
    }
    // The ends of a seam that stops inside an edge.
    let ends = [(0.0, true), (1.0, true)];
    let places = places.into_iter().chain(ends);
    out.extend(places.map(|(at, _)| (at, Use::Match)));
    out
}

/// How to notch a rectangle, seen from its right side, by distances along its cut edges. Empty when it is matched
/// by its corners alone.
pub(crate) fn notched(
    design: &Design,
    letters: &BTreeMap<String, String>,
    piece: &str,
    cut_line: &[Point],
) -> String {
    let (low, high) = bounds(cut_line);
    let is_mirrored = design.pieces.get(piece).is_some_and(|p| p.mirrored);
    let mut found: BTreeMap<(usize, Use), Notches> = BTreeMap::new();
    for (name, seam) in &design.seams {
        if seam.kind.is_within_piece() {
            continue;
        }
        let letter = letters.get(name).map_or("", String::as_str);
        let all = paths(design, seam);
        for (own, path) in all.iter().enumerate() {
            for (at, what) in wanted(design, seam, letter, &all, own) {
                let Some(leg) = path.leg_at(at).filter(|leg| leg.run.piece == piece) else {
                    continue;
                };
                let place = leg.on_edge(at);
                // A corner needs no notch.
                if !leg.shape.is_inside(place, 5.0 * SAME_PLACE_MM) {
                    continue;
                }
                let (on_line, along) = leg.shape.at(place);
                let out = outward(along);
                let side = match (out.x.abs() > out.y.abs(), out.x > 0.0, out.y > 0.0) {
                    (true, is_right, _) if is_right != is_mirrored => 1,
                    (true, ..) => 3,
                    (false, _, true) => 2,
                    (false, _, false) => 0,
                };
                let distance = match (side % 2 == 1, is_mirrored) {
                    (true, _) => on_line.y - low.y,
                    (false, true) => high.x - on_line.x,
                    (false, false) => on_line.x - low.x,
                };
                let (known, seams) = found.entry((side, what)).or_default();
                seams.insert(letter);
                if !known.iter().any(|d| (d - distance).abs() < SAME_PLACE_MM) {
                    known.push(distance);
                }
            }
        }
    }
    let units = design.units;
    let told = found
        .into_iter()
        .map(|((side, what), (mut distances, seams))| {
            distances.sort_by(f64::total_cmp);
            let numbers = listed(distances.iter().map(|d| units.about(*d)).collect());
            let what = match what {
                Use::Match => {
                    let seams = seams.into_iter().map(str::to_owned).collect();
                    format!("to match {}", listed(seams))
                }
                Use::Opening(letter) => format!("where {letter} stays open"),
                Use::Strap(name) => format!("for {name}"),
            };
            let (edge, from) = SIDES[side];
            format!(
                "the {edge} edge at {numbers} {} from the {from} {what}",
                units.name()
            )
        });
    told.collect::<Vec<_>>().join("; ")
}

/// "a", "a and b", or "a, b, and c".
pub(crate) fn listed(mut all: Vec<String>) -> String {
    let last = all.pop().unwrap_or_default();
    match all.len() {
        0 => last,
        1 => format!("{} and {last}", all[0]),
        _ => format!("{}, and {last}", all.join(", ")),
    }
}
