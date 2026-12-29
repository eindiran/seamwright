//! The surface of a form: its pieces, glued to each other along the seams that hold them. It tells whether the form goes
//! around a hole.

use std::collections::{BTreeMap, BTreeSet};

use crate::geometry::joined::Place;
use crate::geometry::path::{Leg, Path, SAME_PLACE_MM, paths};
use crate::work::order::glued;
use crate::{Design, Seam};

/// The part of an edge that is glued, or open.
#[derive(Debug, Clone)]
struct Side<'a> {
    piece: &'a str,
    edge: &'a str,
    /// Fractions of the edge from its first point, where the glue starts and ends.
    from: f64,
    to: f64,
    /// Names for the two places.
    ends: [String; 2],
}

/// A stretch of a seam in which two layers follow a single edge each.
#[derive(Debug, Clone)]
struct Glue<'a> {
    sides: [Side<'a>; 2],
    /// Whether it closes a dart or a pleat.
    is_dart: bool,
}

/// What is sewn along a seam, apart from its opening while that is open.
fn glues<'a>(design: &'a Design, seam: &'a Seam, is_open: bool) -> Vec<Glue<'a>> {
    let all = paths(design, seam);
    let Some([low, high]) = glued(design, seam) else {
        return Vec::new();
    };
    let pair = [&all[low], &all[high]];
    let length = pair[0].length_mm;
    let gap = seam.opening.filter(|_| is_open);
    let bounds = gap.into_iter().flat_map(|(start, end)| [start, end]);
    let joints = pair.iter().flat_map(|p| p.joints());
    let mut stops: Vec<f64> = joints.chain(bounds).chain([0.0, 1.0]).collect();
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|a, b| (*a - *b).abs() * length < SAME_PLACE_MM);
    let one = |stop: &[f64]| -> Option<Glue<'a>> {
        let (start, end) = (stop[0], stop[1]);
        let middle = f64::midpoint(start, end);
        if gap.is_some_and(|(a, b)| a < middle && middle < b) {
            return None;
        }
        let side = |path: &Path<'a>| -> Option<Side<'a>> {
            let leg: &Leg<'a> = path.leg_at(middle)?;
            Some(Side {
                piece: &leg.run.piece,
                edge: &leg.run.edge,
                from: leg.on_edge(start),
                to: leg.on_edge(end),
                ends: [start, end].map(|at| Place::new(leg, at).name(design)),
            })
        };
        Some(Glue {
            sides: [side(pair[0])?, side(pair[1])?],
            is_dart: seam.kind.is_within_piece(),
        })
    };
    stops.windows(2).filter_map(one).collect()
}

pub(crate) struct Form {
    /// How many ways there are around the form that do not come together when it is pulled inside out. It is 2
    /// for a ring, and 0 for a bag, a sleeve, or a pair of trousers. Strips that are open along both sides do not count.
    pub loops: usize,
}

/// Numbers for names, the same one for those that belong together.
#[derive(Default)]
struct Classes(BTreeMap<String, String>);

impl Classes {
    fn root(&self, name: &str) -> String {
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

impl Form {
    /// The form around a piece, of some seams. `is_open` tells which of them have their opening still open.
    pub fn new<'a>(
        design: &'a Design,
        piece: &'a str,
        seams: impl IntoIterator<Item = &'a str>,
        is_open: impl Fn(&str) -> bool,
    ) -> Self {
        let named = seams.into_iter().map(|name| (name, &design.seams[name]));
        let all: Vec<Glue> = named
            .flat_map(|(name, seam)| glues(design, seam, is_open(name)))
            .collect();
        let mut pieces = BTreeSet::from([piece]);
        loop {
            let count = pieces.len();
            for glue in &all {
                let two = glue.sides.each_ref().map(|s| s.piece);
                if two.iter().any(|p| pieces.contains(p)) {
                    pieces.extend(two);
                }
            }
            if pieces.len() == count {
                break;
            }
        }
        let glues: Vec<Glue> = all
            .into_iter()
            .filter(|g| pieces.contains(g.sides[0].piece))
            .collect();
        Self {
            loops: loops(design, &pieces, glues.iter().collect()),
        }
    }
}

/// The places that are glued to each other.
fn corners(glues: &[&Glue]) -> Classes {
    let mut corners = Classes::default();
    for glue in glues {
        for end in 0..2 {
            corners.join(&glue.sides[0].ends[end], &glue.sides[1].ends[end]);
        }
    }
    corners
}

/// See [`Form::loops`].
fn loops(design: &Design, pieces: &BTreeSet<&str>, mut held: Vec<&Glue>) -> usize {
    // A strip that is open along both sides, such as a strap, is turned over by itself, however it goes. What it
    // was sewn to can be a strip without it.
    let is_strip = |piece: &str, held: &[&Glue]| {
        // An edge goes on over its darts.
        let darts: Vec<&Glue> = held.iter().filter(|g| g.is_dart).copied().collect();
        around(&free_parts(design, piece, held), &corners(&darts)) > 1
    };
    while let Some(strip) = pieces.iter().find(|piece| is_strip(piece, &held)) {
        let count = held.len();
        held.retain(|g| g.sides.iter().all(|s| s.piece != *strip));
        if held.len() == count {
            break;
        }
    }
    let corners = corners(&held);
    let free = pieces.iter().map(|piece| free_parts(design, piece, &held));
    let openings = around(&free.flatten().collect::<Vec<_>>(), &corners);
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
    closed.saturating_sub(discs + openings)
}

/// A part of the outline of a piece that no seam holds, between two named places.
struct Free {
    ends: [String; 2],
}

fn free_parts(design: &Design, piece: &str, glues: &[&Glue]) -> Vec<Free> {
    let Some(panel) = design.panel_of(piece) else {
        return Vec::new();
    };
    let count = panel.outline.len();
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
    if held.is_empty() {
        let name = || format!("{piece}.");
        return vec![Free {
            ends: [name(), name()],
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
                ends: [from.1.clone(), to.1.clone()],
            })
        });
    between.collect()
}

/// How many rings the free parts make that run on from each other.
fn around(free: &[Free], corners: &Classes) -> usize {
    let mut rings = Classes::default();
    for part in free {
        rings.join(&corners.root(&part.ends[0]), &corners.root(&part.ends[1]));
    }
    let ends = free.iter().map(|part| corners.root(&part.ends[0]));
    rings.count(ends.collect::<Vec<_>>().iter())
}
