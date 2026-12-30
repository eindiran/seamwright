//! The surface of a form: its pieces, glued to each other along the seams that hold them. It tells what is open
//! around it, and whether it goes around a hole.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::Point;

use crate::geometry::joined::Place;
use crate::geometry::outline::EdgeShape;
use crate::geometry::path::{Leg, Path, SAME_PLACE_MM, paths};
use crate::work::order::glued;
use crate::{Design, Seam};

/// The part of an edge that is glued, or open.
#[derive(Debug, Clone)]
pub(crate) struct Side<'a> {
    pub piece: &'a str,
    pub edge: &'a str,
    /// Fractions of the edge from its first point, where the glue starts and ends.
    pub from: f64,
    pub to: f64,
    /// Names for the two places.
    pub(super) ends: [String; 2],
}

impl<'a> Side<'a> {
    /// The part of a layer between two of its fractions, which lie on one edge.
    pub(super) fn new(design: &Design, path: &Path<'a>, start: f64, end: f64) -> Option<Self> {
        let leg: &Leg<'a> = path.leg_at(f64::midpoint(start, end))?;
        Some(Self {
            piece: &leg.run.piece,
            edge: &leg.run.edge,
            from: leg.on_edge(start),
            to: leg.on_edge(end),
            ends: [start, end].map(|at| Place::new(leg, at).name(design)),
        })
    }
}

/// A stretch of a seam in which two layers follow a single edge each.
#[derive(Debug, Clone)]
pub(crate) struct Glue<'a> {
    pub sides: [Side<'a>; 2],
    pub length_mm: f64,
    /// Of the wider layer.
    pub allowance_mm: f64,
    /// Whether it closes a dart or a pleat.
    pub(super) is_dart: bool,
}

/// What is sewn along a seam, apart from its opening while that is open.
pub(super) fn glues<'a>(design: &'a Design, seam: &'a Seam, is_open: bool) -> Vec<Glue<'a>> {
    let all = paths(design, seam);
    let Some([low, high]) = glued(design, seam) else {
        return Vec::new();
    };
    let pair = [&all[low], &all[high]];
    let length = pair[0].length_mm;
    let gap = seam.opening.filter(|_| is_open);
    let bounds = gap.into_iter().flat_map(|(start, end)| [start, end]);
    let joints = pair.iter().flat_map(|p| p.stops());
    let mut stops: Vec<f64> = joints.chain(bounds).chain([0.0, 1.0]).collect();
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|a, b| (*a - *b).abs() * length < SAME_PLACE_MM);
    let one = |stop: &[f64]| -> Option<Glue<'a>> {
        let (start, end) = (stop[0], stop[1]);
        let middle = f64::midpoint(start, end);
        let is_open = gap.is_some_and(|(a, b)| a < middle && middle < b);
        if is_open || pair.iter().any(|p| p.is_zip(middle)) {
            return None;
        }
        let side = |path: &Path<'a>| Side::new(design, path, start, end);
        Some(Glue {
            sides: [side(pair[0])?, side(pair[1])?],
            length_mm: (end - start) * length,
            allowance_mm: seam.layers[low]
                .allowance_mm
                .max(seam.layers[high].allowance_mm),
            is_dart: seam.kind.is_within_piece(),
        })
    };
    stops.windows(2).filter_map(one).collect()
}

/// An edge of the form all around: parts of edges that are not glued.
#[derive(Debug, Clone, Default)]
pub(crate) struct Opening<'a> {
    pub lines: Vec<(&'a str, Vec<Point>)>,
    pub around_mm: f64,
}

pub(crate) struct Form<'a> {
    pub pieces: BTreeSet<&'a str>,
    pub glues: Vec<Glue<'a>>,
    pub openings: Vec<Opening<'a>>,
    /// How many ways there are around the form that do not come together when it is pulled inside out. It is 2
    /// for a ring, and 0 for a bag, a sleeve, or a pair of trousers. Strips that are open along both sides do not count.
    pub loops: usize,
}

/// Numbers for names, the same one for those that belong together.
#[derive(Default)]
pub(super) struct Classes(BTreeMap<String, String>);

impl Classes {
    pub(super) fn root(&self, name: &str) -> String {
        let mut at = name;
        while let Some(next) = self.0.get(at).filter(|next| *next != at) {
            at = next;
        }
        at.to_owned()
    }

    fn join(&mut self, a: &str, b: &str) {
        let (a, b) = (self.root(a), self.root(b));
        self.0.entry(a.clone()).or_insert_with(|| a.clone());
        self.0.insert(b, a);
    }

    fn count<'n>(&self, names: impl Iterator<Item = &'n String>) -> usize {
        let roots: BTreeSet<String> = names.map(|n| self.root(n)).collect();
        roots.len()
    }
}

impl<'a> Form<'a> {
    /// The form around a piece, of some seams. `is_open` tells which of them have their opening still open.
    pub fn new(
        design: &'a Design,
        piece: &'a str,
        seams: impl IntoIterator<Item = &'a str>,
        is_open: impl Fn(&str) -> bool,
    ) -> Self {
        let named = seams.into_iter().map(|name| (name, &design.seams[name]));
        let all: Vec<Glue> = named
            .flat_map(|(name, seam)| glues(design, seam, is_open(name)))
            .collect();
        let pieces = joined(piece, &all);
        let glues: Vec<Glue> = all
            .into_iter()
            .filter(|g| pieces.contains(g.sides[0].piece))
            .collect();
        let held: Vec<&Glue> = glues.iter().collect();
        let openings = around(&free(design, &pieces, &held), &corners(&held));
        let loops = loops(design, &pieces, held);
        Self {
            pieces,
            glues,
            openings,
            loops,
        }
    }
}

/// A piece with all that is glued to it.
pub(super) fn joined<'a>(piece: &'a str, glues: &[Glue<'a>]) -> BTreeSet<&'a str> {
    let mut pieces = BTreeSet::from([piece]);
    loop {
        let count = pieces.len();
        for glue in glues {
            let two = glue.sides.each_ref().map(|s| s.piece);
            if two.iter().any(|p| pieces.contains(p)) {
                pieces.extend(two);
            }
        }
        if pieces.len() == count {
            return pieces;
        }
    }
}

/// The places that are glued to each other.
pub(super) fn corners(glues: &[&Glue]) -> Classes {
    let mut corners = Classes::default();
    for glue in glues {
        for end in 0..2 {
            corners.join(&glue.sides[0].ends[end], &glue.sides[1].ends[end]);
        }
    }
    corners
}

fn free<'a>(design: &'a Design, pieces: &BTreeSet<&'a str>, glues: &[&Glue<'a>]) -> Vec<Free<'a>> {
    let parts = pieces.iter().map(|piece| free_parts(design, piece, glues));
    parts.flatten().collect()
}

/// See [`Form::loops`].
fn loops<'a>(design: &'a Design, pieces: &BTreeSet<&'a str>, mut held: Vec<&Glue<'a>>) -> usize {
    // A strip that is open along both sides, such as a strap, is turned over by itself, however it goes. What it
    // was sewn to can be a strip without it.
    let is_strip = |piece: &str, held: &[&Glue<'a>]| {
        // An edge goes on over its darts.
        let darts: Vec<&Glue> = held.iter().filter(|g| g.is_dart).copied().collect();
        around(&free_parts(design, piece, held), &corners(&darts)).len() > 1
    };
    while let Some(strip) = pieces.iter().find(|piece| is_strip(piece, &held)) {
        let count = held.len();
        held.retain(|g| g.sides.iter().all(|s| s.piece != *strip));
        if held.len() == count {
            break;
        }
    }
    let corners = corners(&held);
    let openings = around(&free(design, pieces, &held), &corners);
    let sides = || held.iter().flat_map(|g| &g.sides);
    let places: BTreeSet<&String> = sides().flat_map(|s| &s.ends).collect();
    let mut parts = Classes::default();
    for glue in &held {
        parts.join(glue.sides[0].piece, glue.sides[1].piece);
    }
    let names: Vec<String> = pieces.iter().map(|p| (*p).to_owned()).collect();
    // Euler's number of the discs, glued along lines.
    let discs = pieces.len() + held.len() + corners.count(places.iter().copied());
    let closed = 2 * parts.count(names.iter()) + places.len();
    closed.saturating_sub(discs + openings.len())
}

/// A part of the outline of a piece that no seam holds, between two named places.
pub(super) struct Free<'a> {
    pub piece: &'a str,
    pub ends: [String; 2],
    /// Along the outline, where one edge is as long as another. The end can lie past the last edge, on the first ones.
    pub span: (f64, f64),
    line: Vec<Point>,
}

pub(super) fn free_parts<'a>(
    design: &'a Design,
    piece: &'a str,
    glues: &[&Glue<'a>],
) -> Vec<Free<'a>> {
    let Some(panel) = design.panel_of(piece) else {
        return Vec::new();
    };
    let count = panel.outline.len();
    let shape = |i: usize| {
        let edge = panel.edges.get(&panel.outline[i % count])?;
        EdgeShape::new(panel, edge)
    };
    // Along the outline, where one edge is as long as another.
    let place = |side: &Side| {
        let at = panel.outline.iter().position(|e| e == side.edge)?;
        let along = |f: f64| f64::from(u32::try_from(at).unwrap_or(0)) + f;
        let mut ends = [
            (along(side.from), &side.ends[0]),
            (along(side.to), &side.ends[1]),
        ];
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        Some(ends.map(|(at, name)| (at, name.clone())))
    };
    let own = glues.iter().flat_map(|g| &g.sides);
    let mut held: Vec<[(f64, String); 2]> =
        own.filter(|s| s.piece == piece).filter_map(place).collect();
    held.sort_by(|a, b| a[0].0.total_cmp(&b[0].0));
    let whole = f64::from(u32::try_from(count).unwrap_or(0));
    let line = |from: f64, to: f64| {
        let mut points: Vec<Point> = Vec::new();
        for (i, edge) in (0..2 * count).zip(0_u32..) {
            let start = f64::from(edge);
            let (a, b) = ((from - start).max(0.0), (to - start).min(1.0));
            if a < b
                && let Some(shape) = shape(i)
            {
                points.extend(shape.between(a, b));
            }
        }
        points
    };
    if held.is_empty() {
        let name = || format!("{piece}.");
        return vec![Free {
            piece,
            ends: [name(), name()],
            span: (0.0, whole),
            line: line(0.0, whole),
        }];
    }
    let next = held.iter().cycle().skip(1);
    let between = held
        .iter()
        .zip(next)
        .enumerate()
        .filter_map(|(i, (here, next))| {
            let (from, to) = (&here[1], &next[0]);
            let is_last = i + 1 == held.len();
            let end = if is_last { to.0 + whole } else { to.0 };
            (from.1 != to.1 && end > from.0).then(|| Free {
                piece,
                ends: [from.1.clone(), to.1.clone()],
                span: (from.0, end),
                line: line(from.0, end),
            })
        });
    between.collect()
}

/// The free parts that run on from each other.
fn around<'a>(free: &[Free<'a>], corners: &Classes) -> Vec<Opening<'a>> {
    let mut rings = Classes::default();
    for part in free {
        rings.join(&corners.root(&part.ends[0]), &corners.root(&part.ends[1]));
    }
    let mut openings: BTreeMap<String, Opening> = BTreeMap::new();
    for part in free {
        let ring = rings.root(&corners.root(&part.ends[0]));
        let opening = openings.entry(ring).or_default();
        opening.around_mm += part
            .line
            .windows(2)
            .map(|w| w[0].distance(w[1]))
            .sum::<f64>();
        opening.lines.push((part.piece, part.line.clone()));
    }
    openings.into_values().collect()
}
