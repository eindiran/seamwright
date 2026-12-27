//! Where a seam has to stop on the sewing line. When an odd number of seams end in one point, such as
//! three at the corner of a box, none of them runs on through it. Stitches past the point would hold
//! two allowances together that have to spread for the third piece.

use std::collections::BTreeMap;

use kurbo::Point;
use seamwright_model::{Design, SeamKind};

use crate::path::{Leg, Path, SAME_PLACE_MM, paths};

/// The outermost layers of a seam. What lies between them does not go on beyond its ends.
struct Outer<'a> {
    name: &'a str,
    layers: [Path<'a>; 2],
}

/// A place on the outline of a piece, and which way to go on from there.
struct Spot<'a> {
    piece: &'a str,
    edge: &'a str,
    /// As a fraction of the edge.
    at: f64,
    is_onward: bool,
}

impl<'a> Outer<'a> {
    fn all(design: &'a Design) -> Vec<Self> {
        let of = |(name, seam): (&'a String, &'a _)| {
            let mut layers = paths(design, seam);
            let last = layers.pop()?;
            let first = layers.into_iter().next()?;
            let is_drawn = !first.legs.is_empty() && !last.legs.is_empty();
            is_drawn.then_some(Self {
                name,
                layers: [first, last],
            })
        };
        design.seams.iter().filter_map(of).collect()
    }

    /// The first or the last leg of a layer.
    fn leg(&self, layer: usize, is_last: bool) -> &Leg<'a> {
        let legs = &self.layers[layer].legs;
        &legs[if is_last { legs.len() - 1 } else { 0 }]
    }

    /// Where a layer goes on beyond an end of the seam.
    fn beyond(&self, design: &'a Design, layer: usize, is_last: bool) -> Option<Spot<'a>> {
        let leg = self.leg(layer, is_last);
        let at = leg.on_edge(if is_last { leg.end } else { leg.begin });
        let run = leg.run;
        let is_onward = (at - run.end).abs() < (at - run.start).abs();
        let mut spot = Spot {
            piece: &run.piece,
            edge: &run.edge,
            at,
            is_onward,
        };
        if !leg.shape.is_inside(at, SAME_PLACE_MM) {
            let outline = &design.panel_of(&run.piece)?.outline;
            let here = outline.iter().position(|edge| *edge == run.edge)?;
            let step = if is_onward { 1 } else { outline.len() - 1 };
            spot.edge = &outline[(here + step) % outline.len()];
            spot.at = if is_onward { 0.0 } else { 1.0 };
        }
        Some(spot)
    }

    /// The layer and the end of the seam that begin at a place. `None` when the seam is not there.
    fn at(&self, spot: &Spot) -> Option<(usize, Arm)> {
        for (layer, path) in self.layers.iter().enumerate() {
            for (i, leg) in path.legs.iter().enumerate() {
                let run = leg.run;
                let near = if spot.is_onward { run.start } else { run.end };
                let is_here = (near - spot.at).abs() * leg.shape.length_mm < SAME_PLACE_MM;
                if run.piece != spot.piece || run.edge != spot.edge || !is_here {
                    continue;
                }
                let is_begin = (leg.on_edge(leg.begin) - near).abs() < 1e-9;
                let is_end_of_seam = if is_begin {
                    i == 0
                } else {
                    i + 1 == path.legs.len()
                };
                let arm = if is_end_of_seam {
                    Arm::End(!is_begin)
                } else {
                    Arm::Through
                };
                return Some((layer, arm));
            }
        }
        None
    }
}

/// How a seam meets a point.
enum Arm {
    /// With its start (false) or its last point.
    End(bool),
    Through,
}

/// Goes around the point at an end of a seam, from piece to piece. True when an odd number of seams
/// end there, and nothing else is there.
fn is_junction(design: &Design, all: &[Outer], seam: usize, is_last: bool) -> bool {
    let mut met = vec![seam];
    let (mut here, mut layer, mut end) = (seam, 1, is_last);
    // Each turn finds a seam that was not met before, or ends.
    loop {
        let Some(spot) = all[here].beyond(design, layer, end) else {
            return false;
        };
        let found = all.iter().enumerate();
        let mut found = found.filter_map(|(i, outer)| Some((i, outer.at(&spot)?)));
        // An edge that is open or hemmed ends the way around.
        let Some((next, (there, Arm::End(next_end)))) = found.next() else {
            return false;
        };
        if next == seam && next_end == is_last && there == 0 {
            return met.len() > 2 && met.len() % 2 == 1;
        }
        // A seam that comes a second time is a ring, and runs through its own start.
        if met.contains(&next) {
            return false;
        }
        met.push(next);
        (here, layer, end) = (next, 1 - there, next_end);
    }
}

/// For each seam whether it has to stop on the sewing line at its start and at its end. Seams that
/// do not are left out.
#[must_use]
pub fn stops<'a>(design: &'a Design) -> BTreeMap<&'a str, [bool; 2]> {
    let all = Outer::all(design);
    let stop = |(i, outer): (usize, &Outer<'a>)| {
        let seam = &design.seams[outer.name];
        let is_stitched_flat = seam.kind == SeamKind::Lapped || seam.is_edge_bound();
        let ends = [false, true].map(|end| !is_stitched_flat && is_junction(design, &all, i, end));
        ends.contains(&true).then_some((outer.name, ends))
    };
    all.iter().enumerate().filter_map(stop).collect()
}

/// The places on a piece where a seam has to stop.
pub(crate) fn dots(design: &Design, piece: &str) -> Vec<Point> {
    let all = Outer::all(design);
    let mut out: Vec<Point> = Vec::new();
    for (name, ends) in stops(design) {
        let outer = all.iter().find(|o| o.name == name);
        let outer = outer.expect("stops() names the same seams");
        for layer in 0..2 {
            for is_last in [false, true] {
                let leg = outer.leg(layer, is_last);
                if !ends[usize::from(is_last)] || leg.run.piece != piece {
                    continue;
                }
                let at = leg.on_edge(if is_last { leg.end } else { leg.begin });
                let place = leg.shape.at(at).0;
                if out.iter().all(|p| p.distance(place) > SAME_PLACE_MM) {
                    out.push(place);
                }
            }
        }
    }
    out
}
