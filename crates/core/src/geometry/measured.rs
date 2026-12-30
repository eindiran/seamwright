//! Rectangles that are measured on the fabric, with what is cut out at their corners, and where their edges are
//! notched: distances take the place of the printed pattern.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::{Point, Vec2};

use crate::geometry::mouth::Mouth;
use crate::geometry::outline::{bounds, outward, sewing_line, signed_area};
use crate::geometry::path::{Leg, Path, SAME_PLACE_MM, paths, runs_on};
use crate::geometry::trim::spans;
use crate::{Design, Seam, Units};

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

const CORNERS: [&str; 4] = ["bottom left", "bottom right", "top right", "top left"];

/// The width and height of the upright rectangle that is missing at each corner of an upright rectangle, in the order
/// of [`CORNERS`], and 0 for a whole corner. `None` for a closed line of another shape. It may have points between its
/// corners.
pub(crate) fn cut_corners(line: &[Point]) -> Option<[(f64, f64); 4]> {
    const SAME_MM: f64 = 0.01;
    let (low, high) = bounds(line);
    let corners = [
        low,
        Point::new(high.x, low.y),
        high,
        Point::new(low.x, high.y),
    ];
    let from = |corner: &Point, p: &Point| ((p.x - corner.x).abs(), (p.y - corner.y).abs());
    let missing = |corner: &Point| {
        let distances = || line.iter().map(|p| from(corner, p));
        let wide = distances().filter(|d| d.1 < SAME_MM).map(|d| d.0);
        let high = distances().filter(|d| d.0 < SAME_MM).map(|d| d.1);
        let least = |all: &mut dyn Iterator<Item = f64>| all.fold(f64::INFINITY, f64::min);
        let whole = |mm: f64| if mm < SAME_MM { 0.0 } else { mm };
        (whole(least(&mut { wide })), whole(least(&mut { high })))
    };
    let missing = corners.each_ref().map(missing);
    let is_on = |p: &Point| {
        let mut each = corners.iter().zip(&missing);
        each.any(|(corner, (wide, high))| {
            let (x, y) = from(corner, p);
            let is_beside = (x - wide).abs() < SAME_MM && y < high + SAME_MM;
            let is_above = (y - high).abs() < SAME_MM && x < wide + SAME_MM;
            x < SAME_MM || y < SAME_MM || is_beside || is_above
        })
    };
    let out: f64 = missing.iter().map(|(wide, high)| wide * high).sum();
    let left = (high.x - low.x) * (high.y - low.y) - out;
    let is_it = line.iter().all(is_on) && (signed_area(line).abs() - left).abs() < 1.0;
    is_it.then_some(missing)
}

/// What to cut out at the corners of a rectangle, seen from its right side. Empty when all of them are whole.
pub(crate) fn cut_out(design: &Design, piece: &str, cut_line: &[Point]) -> String {
    let units = design.units;
    let mut missing = cut_corners(cut_line).unwrap_or_default();
    if design.pieces.get(piece).is_some_and(|p| p.mirrored) {
        missing = [1, 0, 3, 2].map(|i| missing[i]);
    }
    let sizes = missing.iter().zip(CORNERS);
    let mut found: Vec<(String, Vec<&str>)> = Vec::new();
    for ((wide, high), corner) in sizes.filter(|((wide, high), _)| wide * high > 0.0) {
        let size = format!("{} x {}", units.about(*wide), units.tell(*high));
        match found.iter_mut().find(|(known, _)| *known == size) {
            Some((_, corners)) => corners.push(corner),
            None => found.push((size, vec![corner])),
        }
    }
    let told = found.iter().map(|(size, corners)| {
        if corners.len() == CORNERS.len() {
            return format!("{size} at each corner");
        }
        let corners = corners.iter().map(|corner| format!("the {corner}"));
        format!("{size} at {}", listed(corners.collect()))
    });
    told.collect::<Vec<_>>().join("; ")
}

/// The sides of a rectangle, as the lower left and the upper right corner of its cut line and of its sewing line.
struct Sides {
    cut: (Point, Point),
    sewn: (Point, Point),
    is_mirrored: bool,
}

impl Sides {
    fn new(design: &Design, piece: &str, cut_line: &[Point]) -> Option<Self> {
        Some(Self {
            cut: bounds(cut_line),
            sewn: bounds(&sewing_line(design.panel_of(piece)?)),
            is_mirrored: design.pieces.get(piece)?.mirrored,
        })
    }

    /// Where a place on the sewing line lies, seen from the right side of the piece: the side, as in [`SIDES`], and the
    /// distance along it on the cut line. `None` at the edge of what is cut out. `out` points out of the piece.
    fn place(&self, at: Point, out: Vec2) -> Option<(usize, f64)> {
        let ((low, high), (first, last)) = (self.cut, self.sewn);
        let (is_upright, is_right, is_top) = (out.x.abs() > out.y.abs(), out.x > 0.0, out.y > 0.0);
        let off = match (is_upright, is_right, is_top) {
            (true, true, _) => last.x - at.x,
            (true, false, _) => at.x - first.x,
            (false, _, true) => last.y - at.y,
            (false, _, false) => at.y - first.y,
        };
        let side = match (is_upright, is_right, is_top) {
            (true, is_right, _) if is_right != self.is_mirrored => 1,
            (true, ..) => 3,
            (false, _, true) => 2,
            (false, _, false) => 0,
        };
        let distance = match (is_upright, self.is_mirrored) {
            (true, _) => at.y - low.y,
            (false, true) => high.x - at.x,
            (false, false) => at.x - low.x,
        };
        (off.abs() < SAME_PLACE_MM).then_some((side, distance))
    }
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
    let zips = path.zips.iter().flat_map(|zip| [zip.begin, zip.end]);
    let zips = zips.map(|at| (at, true));
    shown
        .map(|(is_one, _, at)| (at, is_one))
        .chain(zips)
        .collect()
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

/// The two lines of a pleat on a side of a rectangle, by their distances from the start of the side.
struct Folded<'a> {
    side: usize,
    fold: f64,
    onto: f64,
    letter: &'a str,
    /// Whether the lines go on to the opposite side.
    is_across: bool,
}

/// The pleats of a rectangle, those that are alike together.
fn folded(
    design: &Design,
    letters: &BTreeMap<String, String>,
    piece: &str,
    sides: &Sides,
) -> Option<Vec<String>> {
    let panel = design.panel_of(piece)?;
    let mut all: Vec<Folded> = Vec::new();
    for (name, dart) in &panel.darts {
        let Some(pleat) = &dart.pleat else { continue };
        // The other end of one that runs across.
        if pleat.partner.as_ref().is_some_and(|other| other < name) {
            continue;
        }
        let mouth = Mouth::new(panel, dart)?;
        let place = |end: usize| sides.place(mouth.ends[end], -mouth.ahead());
        let ((side, fold), (_, onto)) = (place(pleat.over)?, place(1 - pleat.over)?);
        let letter = design.seams.iter().find(|(_, seam)| {
            let run = &seam.layers[0].runs[0];
            run.piece == piece && run.edge == dart.legs[0]
        });
        all.push(Folded {
            side,
            fold,
            onto,
            letter: letter.and_then(|(seam, _)| letters.get(seam))?,
            is_across: pleat.partner.is_some(),
        });
    }
    all.sort_by(|a, b| a.side.cmp(&b.side).then(a.fold.total_cmp(&b.fold)));
    let is_alike = |a: &Folded, b: &Folded| {
        let (one, other) = (a.onto - a.fold, b.onto - b.fold);
        a.side == b.side && a.is_across == b.is_across && (one - other).abs() < SAME_PLACE_MM
    };
    let mut groups: Vec<Vec<Folded>> = Vec::new();
    for one in all {
        match groups.iter_mut().find(|group| is_alike(&group[0], &one)) {
            Some(group) => group.push(one),
            None => groups.push(vec![one]),
        }
    }
    let told = groups.iter().map(|group| told(design.units, group));
    Some(told.collect())
}

fn told(units: Units, alike: &[Folded]) -> String {
    let first = &alike[0];
    let ((edge, from), unit) = (SIDES[first.side], units.name());
    let across = if first.is_across {
        ", and right across from there"
    } else {
        ""
    };
    if let [
        Folded {
            fold, onto, letter, ..
        },
    ] = alike
    {
        return format!(
            "the {edge} edge at {} {unit} from the {from} for the fold line of {letter}, and at {} {unit} for its placement line{across}",
            units.about(*fold),
            units.about(*onto),
        );
    }
    let by = first.onto - first.fold;
    format!(
        "the {edge} edge at {} {unit} from the {from} for the fold lines of {}, and {} {unit} {} the {from} than each for its placement line{across}",
        listed(alike.iter().map(|f| units.about(f.fold)).collect()),
        listed(alike.iter().map(|f| f.letter.to_owned()).collect()),
        units.about(by.abs()),
        if by < 0.0 {
            "nearer to"
        } else {
            "farther from"
        },
    )
}

/// How to notch a rectangle, seen from its right side, by distances along its cut edges. Empty when it is matched
/// by its corners alone, and `None` when a notch is at the edge of what is cut out, which has no words.
pub(crate) fn notched(
    design: &Design,
    letters: &BTreeMap<String, String>,
    piece: &str,
    cut_line: &[Point],
) -> Option<String> {
    let sides = Sides::new(design, piece, cut_line)?;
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
                // A corner needs no notch, and the end of an edge that runs on into the next one does.
                if !leg.shape.is_inside(place, 5.0 * SAME_PLACE_MM) && !runs_on(design, leg, at) {
                    continue;
                }
                let (on_line, along) = leg.shape.at(place);
                let (side, distance) = sides.place(on_line, outward(along))?;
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
    let folded = folded(design, letters, piece, &sides)?;
    Some(told.chain(folded).collect::<Vec<_>>().join("; "))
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

#[cfg(test)]
mod tests {
    use super::{Point, cut_corners};

    fn line(points: &[(f64, f64)]) -> Vec<Point> {
        points.iter().map(|p| Point::from(*p)).collect()
    }

    #[test]
    fn corners_are_cut_out_of_a_rectangle() {
        let whole = line(&[
            (5.0, 5.0),
            (30.0, 5.0),
            (30.0, 9.0),
            (30.0, 25.0),
            (5.0, 25.0),
        ]);
        assert_eq!(cut_corners(&whole), Some([(0.0, 0.0); 4]));
        let stepped = line(&[
            (3.0, 0.0),
            (40.0, 0.0),
            (40.0, 20.0),
            (30.0, 20.0),
            (30.0, 25.0),
            (0.0, 25.0),
            (0.0, 4.0),
            (3.0, 4.0),
        ]);
        let missing = [(3.0, 4.0), (0.0, 0.0), (10.0, 5.0), (0.0, 0.0)];
        assert_eq!(cut_corners(&stepped), Some(missing));
        let slanted = line(&[(0.0, 0.0), (40.0, 0.0), (30.0, 25.0), (0.0, 25.0)]);
        assert_eq!(cut_corners(&slanted), None);
        let slotted = line(&[
            (0.0, 0.0),
            (40.0, 0.0),
            (40.0, 25.0),
            (25.0, 25.0),
            (25.0, 10.0),
            (15.0, 10.0),
            (15.0, 25.0),
            (0.0, 25.0),
        ]);
        assert_eq!(cut_corners(&slotted), None);
    }
}
