//! Whether sewn edges run on from one stretch of stitching to the next.
//!
//! Lengths can match while the wrong parts of two edges are joined. These checks compare what
//! meets at the places where one stretch of stitching ends and another begins.

use std::collections::{BTreeMap, BTreeSet};

use seamwright_model::{Code, Design, Diagnostic, EdgeRun, Kind, Layer, Seam};

use crate::cut::{SAME_PLACE_MM, joints, layer_length, run_shape};

/// A place on an edge of a piece, as a fraction of the edge from its first point.
#[derive(Debug, Clone)]
struct Place<'a> {
    piece: &'a str,
    edge: &'a str,
    at: f64,
    edge_mm: f64,
}

impl Place<'_> {
    fn is_same_edge(&self, other: &Self) -> bool {
        self.piece == other.piece && self.edge == other.edge
    }

    fn is_same_place(&self, other: &Self) -> bool {
        self.is_same_edge(other) && (self.at - other.at).abs() * self.edge_mm < SAME_PLACE_MM
    }

    fn is_inside_edge(&self) -> bool {
        self.at * self.edge_mm > SAME_PLACE_MM && (1.0 - self.at) * self.edge_mm > SAME_PLACE_MM
    }

    /// The name of the point here. Edges that share a corner give it the same name.
    fn point(&self, design: &Design) -> String {
        let edge = design
            .panel_of(self.piece)
            .and_then(|p| p.edges.get(self.edge));
        match edge {
            Some(edge) if !self.is_inside_edge() => {
                let corner = if self.at < 0.5 { &edge.from } else { &edge.to };
                format!("{} {corner}", self.piece)
            }
            _ => format!("{} {} {:.3}", self.piece, self.edge, self.at),
        }
    }
}

/// A stretch of a seam in which every layer follows a single edge.
struct Stretch<'a> {
    seam: &'a str,
    /// The place of every layer at the start, and at the end.
    ends: [Vec<Place<'a>>; 2],
}

/// Where a layer is between two fractions of a seam that have no joint between them.
fn layer_places<'a>(
    design: &Design,
    layer: &'a Layer,
    from: f64,
    to: f64,
) -> Option<[Place<'a>; 2]> {
    let total = layer_length(design, layer);
    let middle = f64::midpoint(from, to);
    let mut begin = 0.0;
    for (i, run) in layer.runs.iter().enumerate() {
        let edge_mm = run_shape(design, run)?.length_mm;
        let end = begin + edge_mm * (run.end - run.start) / total;
        if middle <= end || i + 1 == layer.runs.len() {
            let mirrored = design.pieces.get(&run.piece)?.mirrored;
            let reversed = EdgeRun::is_reversed(layer.face, mirrored);
            let place = |fraction: f64| {
                let share = ((fraction - begin) / (end - begin)).clamp(0.0, 1.0);
                let share = if reversed { 1.0 - share } else { share };
                Place {
                    piece: &run.piece,
                    edge: &run.edge,
                    at: run.start + share * (run.end - run.start),
                    edge_mm,
                }
            };
            return Some([place(from), place(to)]);
        }
        begin = end;
    }
    None
}

fn stretches<'a>(design: &'a Design, name: &'a str, seam: &'a Seam) -> Vec<Stretch<'a>> {
    let length = layer_length(design, &seam.layers[0]);
    let mut stops: Vec<f64> = seam
        .layers
        .iter()
        .flat_map(|l| joints(design, l))
        .chain([0.0, 1.0])
        .collect();
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|a, b| (*a - *b).abs() * length < SAME_PLACE_MM);
    let stretch = |stop: &[f64]| {
        let places: Option<Vec<[Place; 2]>> = seam
            .layers
            .iter()
            .map(|l| layer_places(design, l, stop[0], stop[1]))
            .collect();
        let places = places?;
        let end = |i: usize| places.iter().map(|p| p[i].clone()).collect();
        Some(Stretch {
            seam: name,
            ends: [end(0), end(1)],
        })
    };
    stops.windows(2).filter_map(stretch).collect()
}

pub(crate) fn check(design: &Design) -> Vec<Diagnostic> {
    let all: Vec<Stretch> = design
        .seams
        .iter()
        .flat_map(|(n, s)| stretches(design, n, s))
        .collect();
    let mut found = jumps(design, &all);
    found.extend(loose_joints(design, &all));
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
                    place.is_inside_edge() && place.is_same_place(n) && sides < 0.0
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
            let mut joined: BTreeSet<String> = end.iter().map(|p| p.point(design)).collect();
            groups.retain(|group| {
                let apart = group.is_disjoint(&joined);
                if !apart {
                    joined.extend(group.iter().cloned());
                }
                apart
            });
            groups.push(joined);
        }
        for layer in &seam.layers {
            for pair in layer.runs.windows(2) {
                let ends = |run: &'_ EdgeRun, last: bool| -> Option<String> {
                    let edge_mm = run_shape(design, run)?.length_mm;
                    let mirrored = design.pieces.get(&run.piece)?.mirrored;
                    let reversed = EdgeRun::is_reversed(layer.face, mirrored);
                    let at = if last == reversed { run.start } else { run.end };
                    let place = Place {
                        piece: &run.piece,
                        edge: &run.edge,
                        at,
                        edge_mm,
                    };
                    Some(place.point(design))
                };
                let (Some(end), Some(start)) = (ends(&pair[0], true), ends(&pair[1], false)) else {
                    continue;
                };
                if end == start
                    || groups
                        .iter()
                        .any(|g| g.contains(&end) && g.contains(&start))
                {
                    continue;
                }
                let message = format!(
                    "seam \"{name}\" goes from {}.{} on to {}.{}, but nothing joins the two where they meet",
                    pair[0].piece, pair[0].edge, pair[1].piece, pair[1].edge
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

/// Places in the middle of an edge where a seam starts or stops.
pub(crate) fn inner_ends(design: &Design, seam: &Seam) -> BTreeMap<(String, String), Vec<f64>> {
    let mut out: BTreeMap<(String, String), Vec<f64>> = BTreeMap::new();
    let all = stretches(design, "", seam);
    let ends = all
        .first()
        .map(|s| &s.ends[0])
        .into_iter()
        .chain(all.last().map(|s| &s.ends[1]));
    for place in ends.flatten().filter(|p| p.is_inside_edge()) {
        out.entry((place.piece.to_owned(), place.edge.to_owned()))
            .or_default()
            .push(place.at);
    }
    out
}
