//! Whether sewn edges run on from one stretch of stitching to the next.
//!
//! Lengths can match while the wrong parts of two edges are joined. These checks compare what
//! meets at the places where one stretch of stitching ends and another begins.

use std::collections::BTreeSet;

use kurbo::Point;
use seamwright_model::{
    Code, Design, Diagnostic, EdgeRun, Face, Kind, Layer, Panel, Seam, Severity,
};

use crate::cut::bounds;
use crate::fit;
use crate::path::{Leg, Path, SAME_PLACE_MM, paths, run_names};

/// A place on an edge of a piece, as a fraction of the edge from its first point.
#[derive(Debug, Clone)]
pub(crate) struct Place<'a> {
    pub piece: &'a str,
    pub edge: &'a str,
    at: f64,
    edge_mm: f64,
    pub position: Point,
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
    pub fn corner(&self, design: &'a Design) -> Option<&'a str> {
        let edge = design.panel_of(self.piece)?.edges.get(self.edge)?;
        let end = if self.at < 0.5 { &edge.from } else { &edge.to };
        (!self.is_inside_edge).then_some(end)
    }

    /// A name for the place. Edges that share a corner give it the same name.
    pub fn name(&self, design: &Design) -> String {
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
pub(crate) struct Stretch<'a> {
    pub seam: &'a str,
    /// The place of every layer at the start, and at the end.
    pub ends: [Vec<Place<'a>>; 2],
}

pub(crate) fn stretches<'a>(design: &Design, name: &'a str, seam: &'a Seam) -> Vec<Stretch<'a>> {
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

/// Groups of names that belong together.
#[derive(Default)]
pub(crate) struct Groups(Vec<BTreeSet<String>>);

impl Groups {
    pub fn join(&mut self, names: impl IntoIterator<Item = String>) {
        let mut joined: BTreeSet<String> = names.into_iter().collect();
        self.0.retain(|group| {
            let is_apart = group.is_disjoint(&joined);
            if !is_apart {
                joined.extend(group.iter().cloned());
            }
            is_apart
        });
        self.0.push(joined);
    }

    pub fn groups(&self) -> &[BTreeSet<String>] {
        &self.0
    }

    pub fn has_both(&self, a: &str, b: &str) -> bool {
        self.0
            .iter()
            .any(|group| group.contains(a) && group.contains(b))
    }
}

/// What a set of seams brings together, by the names of places.
pub(crate) fn joined_by<'a>(
    design: &Design,
    seams: impl IntoIterator<Item = (&'a str, &'a Seam)>,
) -> Groups {
    let mut groups = Groups::default();
    for (name, seam) in seams {
        for stretch in stretches(design, name, seam) {
            for end in &stretch.ends {
                groups.join(end.iter().map(|p| p.name(design)));
            }
        }
    }
    groups
}

/// The names of the places where a layer of a seam starts and ends.
pub(crate) fn ends_of(design: &Design, path: &Path) -> Option<(String, String)> {
    let (first, last) = (path.legs.first()?, path.legs.last()?);
    Some((
        Place::new(first, first.begin).name(design),
        Place::new(last, last.end).name(design),
    ))
}

/// Pairs of edges that a layer passes one after the other, with the names of the two places that
/// have to be joined for that.
pub(crate) fn joints<'a>(
    design: &Design,
    path: &Path<'a>,
) -> Vec<(&'a EdgeRun, &'a EdgeRun, String, String)> {
    let joint = |pair: &[Leg<'a>]| {
        let end = Place::new(&pair[0], pair[0].end).name(design);
        let start = Place::new(&pair[1], pair[1].begin).name(design);
        (pair[0].run, pair[1].run, end, start)
    };
    path.legs.windows(2).map(joint).collect()
}

pub(crate) fn check(design: &Design) -> Vec<Diagnostic> {
    let all: Vec<Stretch> = design
        .seams
        .iter()
        .flat_map(|(n, s)| stretches(design, n, s))
        .collect();
    let mut found = jumps(design, &all);
    found.extend(loose_joints(design));
    found.extend(uneven_pairs(design, &all));
    // An edge that is listed in the wrong place tears corners apart as well.
    if !found
        .iter()
        .any(|d| d.code == Code::LooseJoint && d.severity == Severity::Error)
    {
        found.extend(fit::check(design, &all));
    }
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
                // The two ends of a strip are one place where the strip is sewn into a ring.
                let names = [place.name(design), next.name(design)];
                let is_ring = all
                    .iter()
                    .filter(|s| s.seam != *seam && s.seam != *next_seam)
                    .any(|s| {
                        let ends = s.ends.iter();
                        let has = |end: &Vec<Place>, name: &String| {
                            end.iter().any(|p| p.name(design) == *name)
                        };
                        ends.into_iter()
                            .any(|end| names.iter().all(|name| has(end, name)))
                    });
                if is_ring {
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
                    "check the part() of {piece}.{name} in both seams. Fractions count from the edge's first point, whichever way the seam runs, so part(0, 0.4) of a right edge lies on part(0.6, 1) of a left one"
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

const LISTING: &str = "list the edges in the order in which the seam passes them, with every layer from the same end. Right sides together, a second copy of a piece runs the other way around, so its edges are listed in reverse, unless it is cut with mirrored = True";

/// What to write instead, for a layer whose edges are listed the wrong way around for the side that
/// it lies on.
fn listed_around(design: &Design, seam: &Seam, layer: &Layer, path: &Path) -> Option<String> {
    let name = |leg: &Leg, at: f64| Place::new(leg, at).name(design);
    let (first, last) = (path.legs.first()?, path.legs.last()?);
    let is_one_piece = |pair: &&[Leg]| pair[0].run.piece == pair[1].run.piece;
    let is_joined = |pair: &[Leg]| name(&pair[0], pair[0].begin) == name(&pair[1], pair[1].end);
    let mut within = path.legs.windows(2).filter(is_one_piece).peekable();
    if within.peek().is_none() || !within.all(is_joined) {
        return None;
    }
    // Each piece keeps its place in the list, and its own edges are turned around. Around a whole
    // piece, the first edge can stay the first.
    let is_ring = first.run.piece == last.run.piece
        && path.legs.len() > 2
        && name(first, first.end) == name(last, last.begin);
    let runs: Vec<EdgeRun> = if is_ring {
        let rest = path.legs[1..].iter().rev();
        std::iter::once(first)
            .chain(rest)
            .map(|l| l.run.clone())
            .collect()
    } else {
        let pieces = path.legs.chunk_by(|a, b| a.run.piece == b.run.piece);
        pieces
            .flat_map(|legs| legs.iter().rev().map(|l| l.run.clone()))
            .collect()
    };
    let names = run_names(design, &runs).join(", ");
    let (side, other) = match layer.face {
        Face::Up => ("up", "down"),
        Face::Down => ("down", "up"),
    };
    // The backing under a binding shows its right side.
    let or = if seam.is_edge_bound() {
        String::new()
    } else {
        format!(
            ", cut the piece the other way around with mirrored = {}, or say layer([...], face = \"{other}\") if it lies the other way",
            if design
                .pieces
                .get(&first.run.piece)
                .is_some_and(|p| p.mirrored)
            {
                "False"
            } else {
                "True"
            }
        )
    };
    let piece = &first.run.piece;
    if seam.layers.len() > 2 && !seam.is_edge_bound() {
        return Some(format!(
            "\"{piece}\" lies with its right side {side}, where its edges run the other way around. If its right side should be {other}, say layer([...], face = \"{other}\"). If not, list the edges as [{names}], or cut the piece the other way around with mirrored"
        ));
    }
    Some(format!(
        "\"{piece}\" lies with its right side {side}, where its edges run the other way around. List them as [{names}]{or}"
    ))
}

/// Edges that follow each other in a layer have to be joined where they meet.
fn loose_joints(design: &Design) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for (name, seam) in &design.seams {
        if seam.layers.iter().all(|l| l.runs.len() < 2) {
            continue;
        }
        let others = design.seams.iter().filter(|(n, _)| *n != name);
        let groups = joined_by(design, others.map(|(n, s)| (n.as_str(), s)));
        for (path, layer) in paths(design, seam).iter().zip(&seam.layers) {
            let around = listed_around(design, seam, layer, path);
            for (here, there, end, start) in joints(design, path) {
                if end == start || groups.has_both(&end, &start) {
                    continue;
                }
                let message = format!(
                    "seam \"{name}\" goes from {}.{} on to {}.{}, but nothing joins the two where they meet",
                    here.piece, here.edge, there.piece, there.edge
                );
                // One piece of fabric cannot jump. Two pieces can be left open between them.
                let problem = if here.piece == there.piece {
                    Diagnostic::error(Code::LooseJoint, message)
                } else {
                    Diagnostic::warning(Code::LooseJoint, message)
                };
                found.push(
                    problem
                        .with_help(around.as_deref().unwrap_or(LISTING))
                        .at(design.source(Kind::Seam, name)),
                );
                // The rest of the list is wrong in the same way.
                if around.is_some() {
                    break;
                }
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
    let pairs = mirrored_pairs(design);
    for (name, other) in &pairs {
        let (here, there) = (
            corners_met(design, all, name),
            corners_met(design, all, other),
        );
        let targets: BTreeSet<&str> = here.iter().map(|(_, p)| p.piece).collect();
        // Batting between a top and its back has them on its two sides, and not at its left and right.
        let is_between = |target: &&str| {
            all.iter().any(|s| {
                let holds = |piece: &str| s.ends[0].iter().any(|p| p.piece == piece);
                holds(name) && holds(other) && holds(target)
            })
        };
        let targets = targets.into_iter().filter(|t| !is_between(t));
        let odd = targets.into_iter().find_map(|target| {
            let partner = pairs.iter().find_map(|(a, b)| match target {
                t if t == *a => Some(*b),
                t if t == *b => Some(*a),
                _ => None,
            });
            // Corners that both pieces of the pair have on the target, or on it and its partner.
            let opposite = partner.unwrap_or(target);
            let mut both: Vec<(&str, &Place, Vec<Place>)> = Vec::new();
            for (corner, place) in here.iter().filter(|(_, p)| p.piece == target) {
                let places = there
                    .iter()
                    .filter(|(c, p)| c == corner && p.piece == opposite);
                let places: Vec<Place> = places.map(|(_, p)| p.clone()).collect();
                if !places.is_empty() {
                    both.push((*corner, place, places));
                }
            }
            let images = if partner.is_some() {
                vec![Image::Same]
            } else if is_symmetric(design.panel_of(target)?) {
                both.first()
                    .map_or(Vec::new(), |(_, p, places)| Image::between(p, places))
            } else {
                return None;
            };
            let miss = |image: &Image| {
                let off = |(_, p, places): &&(&str, &Place, Vec<Place>)| {
                    let wanted = image.of(p.position);
                    !places
                        .iter()
                        .any(|q| q.position.distance(wanted) < Image::NEAR_MM)
                };
                both.iter().find(off)
            };
            if images.iter().any(|image| miss(image).is_none()) {
                return None;
            }
            images.first().map_or(both.first(), miss).cloned()
        });
        if let Some((corner, place, instead)) = odd {
            let message = format!(
                "\"{name}\" and \"{other}\" are a mirrored pair, but are not sewn in as mirror images: {corner} of the first meets {}, and {corner} of the second meets {}",
                place.name(design),
                instead[0].name(design)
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

/// What each corner of a piece is sewn to.
fn corners_met<'a>(
    design: &'a Design,
    all: &[Stretch<'a>],
    piece: &str,
) -> Vec<(&'a str, Place<'a>)> {
    let mut out = Vec::new();
    for end in all.iter().flat_map(|s| &s.ends) {
        let corners = end
            .iter()
            .filter(|p| p.piece == piece)
            .filter_map(|p| p.corner(design));
        for corner in corners {
            let others = end.iter().filter(|p| p.piece != piece);
            out.extend(others.map(|p| (corner, p.clone())));
        }
    }
    out
}

/// Where the other half of the body is, on the piece that both pieces of a pair are sewn to.
#[derive(Debug, Clone, Copy)]
enum Image {
    /// On the other piece of a pair, at the same place.
    Same,
    /// About an upright line at this x.
    Upright(f64),
    /// About a level line at this y, on a piece like a waistband that is drawn lengthwise.
    Level(f64),
}

impl Image {
    const NEAR_MM: f64 = 5.0 * SAME_PLACE_MM;

    fn of(self, p: Point) -> Point {
        match self {
            Self::Same => p,
            Self::Upright(x) => Point::new(2.0 * x - p.x, p.y),
            Self::Level(y) => Point::new(p.x, 2.0 * y - p.y),
        }
    }

    /// The mirror lines that bring a place to one of the others. A piece with an overlap at one
    /// end shows that the line need not be in its middle.
    fn between(place: &Place, others: &[Place]) -> Vec<Self> {
        let here = place.position;
        let lines = |other: &Place| {
            let (there, middle) = (other.position, here.midpoint(other.position));
            let upright = (here.y - there.y).abs() < Self::NEAR_MM;
            let level = (here.x - there.x).abs() < Self::NEAR_MM;
            let upright = upright.then_some(Self::Upright(middle.x));
            [upright, level.then_some(Self::Level(middle.y))]
        };
        others.iter().flat_map(lines).flatten().collect()
    }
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

/// True when a panel's corners are the same left and right, or top and bottom.
pub(crate) fn is_symmetric(panel: &Panel) -> bool {
    let corners: Vec<Point> = panel
        .points
        .values()
        .map(|p| Point::new(p.x_mm, p.y_mm))
        .collect();
    let (low, high) = bounds(&corners);
    let middle = low.midpoint(high);
    [Image::Upright(middle.x), Image::Level(middle.y)]
        .iter()
        .any(|image| {
            let has_image = |p: &Point| {
                corners
                    .iter()
                    .any(|q| q.distance(image.of(*p)) < SAME_PLACE_MM)
            };
            corners.iter().all(has_image)
        })
}
