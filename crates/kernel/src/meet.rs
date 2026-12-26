//! Whether sewn edges run on from one stretch of stitching to the next.
//!
//! Lengths can match while the wrong parts of two edges are joined. These checks compare what
//! meets at the places where one stretch of stitching ends and another begins.

use std::collections::BTreeSet;

use kurbo::Point;
use seamwright_model::{Code, Design, Diagnostic, Kind, Panel, Seam};

use crate::path::{Leg, Path, SAME_PLACE_MM, paths};

/// A place on an edge of a piece, as a fraction of the edge from its first point.
#[derive(Debug, Clone)]
struct Place<'a> {
    piece: &'a str,
    edge: &'a str,
    at: f64,
    edge_mm: f64,
    position: Point,
    is_inside_edge: bool,
}

impl<'a> Place<'a> {
    fn new(leg: &Leg<'a>, fraction: f64) -> Self {
        let at = leg.on_edge(fraction);
        Self {
            piece: &leg.run.piece,
            edge: &leg.run.edge,
            at,
            edge_mm: leg.shape.length_mm,
            position: leg.shape.at(at).0,
            is_inside_edge: leg.shape.is_inside(at, SAME_PLACE_MM),
        }
    }

    fn is_same_edge(&self, other: &Self) -> bool {
        self.piece == other.piece && self.edge == other.edge
    }

    fn is_same_place(&self, other: &Self) -> bool {
        self.is_same_edge(other) && (self.at - other.at).abs() * self.edge_mm < SAME_PLACE_MM
    }

    /// The name of the corner here, when this is an end of the edge.
    fn corner(&self, design: &'a Design) -> Option<&'a str> {
        let edge = design.panel_of(self.piece)?.edges.get(self.edge)?;
        let end = if self.at < 0.5 { &edge.from } else { &edge.to };
        (!self.is_inside_edge).then_some(end)
    }

    /// A name for the place. Edges that share a corner give it the same name.
    fn name(&self, design: &Design) -> String {
        match self.corner(design) {
            Some(corner) => format!("{}.{corner}", self.piece),
            None => format!(
                "{}.{} at {:.1} percent",
                self.piece,
                self.edge,
                self.at * 100.0
            ),
        }
    }
}

/// A stretch of a seam in which every layer follows a single edge.
struct Stretch<'a> {
    seam: &'a str,
    /// The place of every layer at the start, and at the end.
    ends: [Vec<Place<'a>>; 2],
}

fn stretches<'a>(design: &Design, name: &'a str, seam: &'a Seam) -> Vec<Stretch<'a>> {
    let paths = paths(design, seam);
    let length = paths.first().map_or(0.0, |p| p.length_mm);
    let mut stops: Vec<f64> = paths
        .iter()
        .flat_map(Path::joints)
        .chain([0.0, 1.0])
        .collect();
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|a, b| (*a - *b).abs() * length < SAME_PLACE_MM);
    let stretch = |stop: &[f64]| {
        let middle = f64::midpoint(stop[0], stop[1]);
        let legs: Vec<&Leg> = paths.iter().filter_map(|p| p.leg_at(middle)).collect();
        let end = |fraction: f64| legs.iter().map(|leg| Place::new(leg, fraction)).collect();
        Stretch {
            seam: name,
            ends: [end(stop[0]), end(stop[1])],
        }
    };
    stops.windows(2).map(stretch).collect()
}

pub(crate) fn check(design: &Design) -> Vec<Diagnostic> {
    let all: Vec<Stretch> = design
        .seams
        .iter()
        .flat_map(|(n, s)| stretches(design, n, s))
        .collect();
    let mut found = jumps(design, &all);
    found.extend(loose_joints(design, &all));
    found.extend(uneven_pairs(design, &all));
    found
}

/// Two stretches of stitching follow each other along one edge. Every other edge that is in both
/// has to run on as well.
fn jumps(design: &Design, all: &[Stretch]) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    let mut reported = BTreeSet::new();
    let ends: Vec<_> = all
        .iter()
        .flat_map(|s| {
            [
                (s.seam, &s.ends[0], &s.ends[1]),
                (s.seam, &s.ends[1], &s.ends[0]),
            ]
        })
        .collect();
    for (i, (seam, here, far)) in ends.iter().enumerate() {
        for (next_seam, next_here, next_far) in &ends[i + 1..] {
            let runs_on = here.iter().zip(*far).find_map(|(place, back)| {
                let mut next = next_here.iter().zip(*next_far);
                next.any(|(n, ahead)| {
                    let sides = (back.at - place.at) * (ahead.at - place.at);
                    place.is_inside_edge && place.is_same_place(n) && sides < 0.0
                })
                .then_some(place)
            });
            let Some(edge) = runs_on else { continue };
            for place in here.iter().filter(|p| !p.is_same_edge(edge)) {
                let Some(next) = next_here.iter().find(|n| n.is_same_edge(place)) else {
                    continue;
                };
                // A gap that is not sewn is a pleat or a slit, and is not a mistake in itself.
                if place.is_same_place(next) || !is_sewn(design, place, next) {
                    continue;
                }
                let (piece, name) = (place.piece, place.edge);
                if !reported.insert((edge.piece, edge.edge, piece, name, *seam, *next_seam)) {
                    continue;
                }
                let message = format!(
                    "{}.{} runs on from seam \"{seam}\" into seam \"{next_seam}\", but {piece}.{name} jumps from {:.0} to {:.0} percent of its length there",
                    edge.piece,
                    edge.edge,
                    place.at * 100.0,
                    next.at * 100.0
                );
                let help = format!(
                    "check the part() of {piece}.{name} in both seams. Fractions count from the edge's first point, whichever way the seam runs"
                );
                found.push(
                    Diagnostic::error(Code::SeamJump, message)
                        .with_help(help)
                        .at(design.source(Kind::Seam, next_seam)),
                );
            }
        }
    }
    found
}

/// True when seams cover the whole edge between two places on it.
fn is_sewn(design: &Design, a: &Place, b: &Place) -> bool {
    let (low, high) = (a.at.min(b.at), a.at.max(b.at));
    let runs = design
        .seams
        .values()
        .flat_map(|s| s.layers.iter().flat_map(|l| &l.runs));
    let mut covers: Vec<_> = runs
        .filter(|r| r.piece == a.piece && r.edge == a.edge)
        .map(|r| (r.start, r.end))
        .collect();
    covers.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut reached = low;
    for (start, end) in covers {
        if (start - reached) * a.edge_mm < SAME_PLACE_MM {
            reached = reached.max(end);
        }
    }
    (high - reached) * a.edge_mm < SAME_PLACE_MM
}

/// Edges that follow each other in a layer have to be joined where they meet.
fn loose_joints(design: &Design, all: &[Stretch]) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for (name, seam) in &design.seams {
        if seam.layers.iter().all(|l| l.runs.len() < 2) {
            continue;
        }
        // What the other seams bring together, as groups of point names.
        let mut groups: Vec<BTreeSet<String>> = Vec::new();
        for end in all.iter().filter(|s| s.seam != name).flat_map(|s| &s.ends) {
            let mut joined: BTreeSet<String> = end.iter().map(|p| p.name(design)).collect();
            groups.retain(|group| {
                let apart = group.is_disjoint(&joined);
                if !apart {
                    joined.extend(group.iter().cloned());
                }
                apart
            });
            groups.push(joined);
        }
        for path in paths(design, seam) {
            for pair in path.legs.windows(2) {
                let end = Place::new(&pair[0], pair[0].end).name(design);
                let start = Place::new(&pair[1], pair[1].begin).name(design);
                if end == start
                    || groups
                        .iter()
                        .any(|g| g.contains(&end) && g.contains(&start))
                {
                    continue;
                }
                let message = format!(
                    "seam \"{name}\" goes from {}.{} on to {}.{}, but nothing joins the two where they meet",
                    pair[0].run.piece, pair[0].run.edge, pair[1].run.piece, pair[1].run.edge
                );
                found.push(
                    Diagnostic::warning(Code::LooseJoint, message)
                        .with_help("list the edges in the order in which the seam passes them, with every layer from the same end")
                        .at(design.source(Kind::Seam, name)),
                );
            }
        }
    }
    found
}

/// A left and a right piece cut from one pattern are sewn in as mirror images of each other.
///
/// Lengths and joints can be right with a sleeve set in upside down, when the sleeve was closed
/// before. Then the other sleeve shows the difference.
fn uneven_pairs(design: &Design, all: &[Stretch]) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for (name, other) in mirrored_pairs(design) {
        let meets = |piece: &str| -> Vec<(&str, &Place)> {
            let ends = all.iter().flat_map(|s| &s.ends);
            ends.flat_map(|end| {
                let corners = end
                    .iter()
                    .filter(|p| p.piece == piece)
                    .filter_map(|p| p.corner(design));
                corners.flat_map(move |c| {
                    end.iter()
                        .filter(move |p| p.piece != piece)
                        .map(move |p| (c, p))
                })
            })
            .collect()
        };
        let (here, there) = (meets(name), meets(other));
        let odd = here.iter().find_map(|(corner, place)| {
            let (piece, position) = counterpart(design, place)?;
            let mut same_corner = there.iter().filter(|(c, _)| c == corner).peekable();
            same_corner.peek()?;
            let close =
                |p: &Place| p.piece == piece && p.position.distance(position) < 5.0 * SAME_PLACE_MM;
            let mut others = same_corner.clone().filter(|(_, p)| p.piece == piece);
            let instead = others.clone().next()?;
            (!others.any(|(_, p)| close(p))).then_some((corner, place, instead.1))
        });
        if let Some((corner, place, instead)) = odd {
            let message = format!(
                "\"{name}\" and \"{other}\" are a mirrored pair, but are not sewn in as mirror images: {corner} of the first meets {}, and {corner} of the second meets {}",
                place.name(design),
                instead.name(design)
            );
            found.push(
                Diagnostic::warning(Code::UnevenPair, message)
                    .with_help("check the order of the edges in the seams of both pieces. A mirrored piece runs the other way around")
                    .at(design.source(Kind::Piece, other)),
            );
        }
    }
    found
}

/// Panels that are cut exactly once as drawn and once turned over.
fn mirrored_pairs(design: &Design) -> Vec<(&str, &str)> {
    let pair = |panel: &String| {
        let mut pieces = design.pieces.iter().filter(|(_, p)| p.panel == *panel);
        let (first, second) = (pieces.next()?, pieces.next()?);
        let is_pair = pieces.next().is_none() && first.1.mirrored != second.1.mirrored;
        is_pair.then_some((first.0.as_str(), second.0.as_str()))
    };
    design.panels.keys().filter_map(pair).collect()
}

/// What lies opposite a place on the other half of the body: the same place on the other piece of
/// a mirrored pair, or the mirror image on a piece that is the same left and right.
fn counterpart<'a>(design: &'a Design, place: &Place<'a>) -> Option<(&'a str, Point)> {
    for (first, second) in mirrored_pairs(design) {
        if place.piece == first {
            return Some((second, place.position));
        }
        if place.piece == second {
            return Some((first, place.position));
        }
    }
    let center = axis_of_symmetry(design.panel_of(place.piece)?)?;
    Some((
        place.piece,
        Point::new(2.0 * center - place.position.x, place.position.y),
    ))
}

/// The x of a vertical line about which a panel's corners are symmetric.
fn axis_of_symmetry(panel: &Panel) -> Option<f64> {
    let corners: Vec<Point> = panel
        .points
        .values()
        .map(|p| Point::new(p.x_mm, p.y_mm))
        .collect();
    let low = corners.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let high = corners
        .iter()
        .map(|p| p.x)
        .fold(f64::NEG_INFINITY, f64::max);
    let mirrored = |p: &Point| Point::new(low + high - p.x, p.y);
    let has_image = |p: &Point| {
        corners
            .iter()
            .any(|q| q.distance(mirrored(p)) < SAME_PLACE_MM)
    };
    corners
        .iter()
        .all(has_image)
        .then(|| f64::midpoint(low, high))
}
