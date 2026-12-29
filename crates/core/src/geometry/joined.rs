//! The places of the pieces that seams bring together.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::Point;

use crate::geometry::outline::bounds;
use crate::geometry::path::{Leg, Path, SAME_PLACE_MM, known_place, paths};
use crate::{Design, EdgeRun, Panel, Seam};

/// A place on an edge of a piece, as a fraction of the edge from its first point.
#[derive(Debug, Clone)]
pub(crate) struct Place<'a> {
    pub piece: &'a str,
    pub edge: &'a str,
    pub at: f64,
    pub edge_mm: f64,
    pub position: Point,
    pub is_inside_edge: bool,
}

impl<'a> Place<'a> {
    pub fn new(leg: &Leg<'a>, fraction: f64) -> Self {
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

    pub fn is_same_edge(&self, other: &Self) -> bool {
        self.piece == other.piece && self.edge == other.edge
    }

    pub fn is_same_place(&self, other: &Self) -> bool {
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
        if let Some(corner) = self.corner(design) {
            return format!("{}.{corner}", self.piece);
        }
        let (edge, at) = known_place(design, self.piece, self.edge, self.at);
        format!("{edge} at {:.1} percent", at * 100.0)
    }
}

/// A stretch of a seam in which every layer follows a single edge.
pub(crate) struct Stretch<'a> {
    pub seam: &'a str,
    /// The place of every layer at the start, and at the end.
    pub ends: [Vec<Place<'a>>; 2],
    pub middle: Vec<Place<'a>>,
}

pub(crate) fn stretches<'a>(design: &Design, name: &'a str, seam: &'a Seam) -> Vec<Stretch<'a>> {
    let paths = paths(design, seam);
    let length = paths.first().map_or(0.0, |p| p.length_mm);
    let mut stops: Vec<f64> = paths
        .iter()
        .flat_map(Path::stops)
        .chain([0.0, 1.0])
        .collect();
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|a, b| (*a - *b).abs() * length < SAME_PLACE_MM);
    let stretch = |stop: &[f64]| {
        let middle = f64::midpoint(stop[0], stop[1]);
        // The other layers go on along the zip, and this one does not.
        if paths.iter().any(|p| p.is_zip(middle)) {
            return None;
        }
        let legs: Vec<&Leg> = paths.iter().filter_map(|p| p.leg_at(middle)).collect();
        let end = |fraction: f64| legs.iter().map(|leg| Place::new(leg, fraction)).collect();
        Some(Stretch {
            seam: name,
            ends: [end(stop[0]), end(stop[1])],
            middle: end(middle),
        })
    };
    stops.windows(2).filter_map(stretch).collect()
}

/// Groups of names that belong together.
#[derive(Default)]
pub(crate) struct Groups {
    /// The place of each name's group.
    of: BTreeMap<String, usize>,
    /// One that was joined to another is empty.
    groups: Vec<BTreeSet<String>>,
}

impl Groups {
    pub fn join(&mut self, names: impl IntoIterator<Item = String>) {
        let mut joined: BTreeSet<String> = names.into_iter().collect();
        let known = joined.iter().filter_map(|name| self.of.get(name));
        for at in known.copied().collect::<BTreeSet<usize>>() {
            joined.append(&mut self.groups[at]);
        }
        let place = |name: &String| (name.clone(), self.groups.len());
        self.of.extend(joined.iter().map(place));
        self.groups.push(joined);
    }

    pub fn groups(&self) -> &[BTreeSet<String>] {
        &self.groups
    }

    /// The place itself, and all that is joined to it.
    pub fn with<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        let group = self.of.get(name).map(|at| &self.groups[*at]);
        let others = group.into_iter().flatten().map(String::as_str);
        std::iter::once(name).chain(others.filter(move |other| *other != name))
    }

    pub fn has_both(&self, a: &str, b: &str) -> bool {
        self.of.get(a).is_some_and(|at| self.of.get(b) == Some(at))
    }
}

/// The piece that a place is on, from the name of the place.
pub(crate) fn piece_of<'a>(design: &'a Design, place: &str) -> Option<&'a str> {
    let is_on = |piece: &&String| {
        let rest = place.strip_prefix(piece.as_str());
        rest.is_some_and(|rest| rest.starts_with('.'))
    };
    design.pieces.keys().find(is_on).map(String::as_str)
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
/// have to be joined for that. A zip between them joins them, and then both have one name.
pub(crate) fn joints<'a>(
    design: &Design,
    path: &Path<'a>,
) -> Vec<(&'a EdgeRun, &'a EdgeRun, String, String)> {
    let joint = |pair: &[Leg<'a>]| {
        let end = Place::new(&pair[0], pair[0].end).name(design);
        let start = if path.is_zip(f64::midpoint(pair[0].end, pair[1].begin)) {
            end.clone()
        } else {
            Place::new(&pair[1], pair[1].begin).name(design)
        };
        (pair[0].run, pair[1].run, end, start)
    };
    path.legs.windows(2).map(joint).collect()
}

/// Where the other half of the body is, on the piece that both pieces of a pair are sewn to.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Image {
    /// On the other piece of a pair, at the same place.
    Same,
    /// About an upright line at this x.
    Upright(f64),
    /// About a level line at this y, on a piece like a waistband that is drawn lengthwise.
    Level(f64),
}

impl Image {
    pub const NEAR_MM: f64 = 5.0 * SAME_PLACE_MM;

    pub fn of(self, p: Point) -> Point {
        match self {
            Self::Same => p,
            Self::Upright(x) => Point::new(2.0 * x - p.x, p.y),
            Self::Level(y) => Point::new(p.x, 2.0 * y - p.y),
        }
    }

    /// The mirror lines that bring a place to one of the others. A piece with an overlap at one
    /// end shows that the line need not be in its middle.
    pub fn between(place: &Place, others: &[Place]) -> Vec<Self> {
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

/// True when a panel's corners are the same left and right, or top and bottom.
pub(crate) fn is_symmetric(panel: &Panel) -> bool {
    let corners: Vec<Point> = panel.points.values().copied().collect();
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
