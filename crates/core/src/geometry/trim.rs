//! Where straps, cords, and zips lie, and how long they are.

use kurbo::{Point, Vec2};

use crate::geometry::cutline::{Cover, edge_covers};
use crate::geometry::joined::{Groups, ends_of, joined_by};
use crate::geometry::outline::{EdgeShape, crossing, outward, sewing_line};
use crate::geometry::path::paths;
use crate::{Attached, Caught, Design, EdgeName, Operation, Seam};

/// The strap that an operation stitches down along a mark that is a line: all of it, such as hook and loop tape, or one end
/// of a webbing that goes on as a handle.
#[must_use]
pub(crate) fn strap_on_line<'a>(design: &Design, operation: &'a Operation) -> Option<&'a str> {
    let Operation::Attach { what, piece, mark } = operation else {
        return None;
    };
    let line = design.panel_of(piece)?.marks.get(mark)?;
    match what {
        Attached::Trim { trim, .. } if line.len() > 1 => Some(trim),
        _ => None,
    }
}

/// The allowance that an end of a trim gets from the seam that it is caught in.
pub(crate) fn caught_allowance(seam: &Seam) -> f64 {
    /// What a binding covers of an end that lies even with the cut edges.
    const UNDER_BINDING_MM: f64 = 10.0;
    if seam.is_edge_bound() {
        return UNDER_BINDING_MM;
    }
    seam.layers
        .iter()
        .map(|l| l.allowance_mm)
        .fold(0.0, f64::max)
}

/// The seams that catch a trim, with the end that each one catches.
pub(crate) fn catching<'a>(
    design: &'a Design,
    trim: &'a str,
) -> impl Iterator<Item = (&'a str, &'a Seam, &'a Caught)> {
    let seams = design.seams.iter();
    seams.flat_map(move |(name, seam)| {
        let caught = seam.caught.iter().filter(move |c| c.trim == trim);
        caught.map(move |c| (name.as_str(), seam, c))
    })
}

/// True when a seam goes all the way around, so that its end meets its start.
pub(crate) fn is_ring(design: &Design, seam: &Seam) -> bool {
    let first = paths(design, seam).into_iter().next();
    let Some((start, end)) = first.and_then(|path| ends_of(design, &path)) else {
        return false;
    };
    let others = design.seams.iter().filter(|(_, s)| !std::ptr::eq(*s, seam));
    start == end || joined_by(design, others.map(|(n, s)| (n.as_str(), s))).has_both(&start, &end)
}

/// The part of a seam that an end of a strap takes, as fractions of its length. Where the seam is
/// a ring, a strap over its ends takes two parts.
pub(crate) fn spans(design: &Design, seam: &Seam, caught: &Caught) -> Vec<(f64, f64)> {
    let total = paths(design, seam)
        .first()
        .map_or(0.0, |p| p.length_mm)
        .max(1e-9);
    let half = design
        .trims
        .get(&caught.trim)
        .map_or(0.0, |t| t.width_mm / 2.0)
        / total;
    let (low, high) = (caught.at - half, caught.at + half);
    let is_over = low < -1e-9 || high > 1.0 + 1e-9;
    if !is_over || high - low >= 1.0 || !is_ring(design, seam) {
        return vec![(low, high)];
    }
    if low < 0.0 {
        vec![(low + 1.0, 1.0), (0.0, high)]
    } else {
        vec![(low, 1.0), (0.0, high - 1.0)]
    }
}

/// A strap is drawn on every layer of its seam. It is drawn in parts where it lies over a joint or
/// a dart.
pub(crate) fn straps_on(design: &Design, piece: &str) -> Vec<(String, Vec<Point>)> {
    /// Enough to see which way it lies.
    const SHOWN_MM: f64 = 30.0;
    let mut out: Vec<(String, Vec<Point>)> = Vec::new();
    for seam in design.seams.values() {
        for caught in &seam.caught {
            let Some(trim) = design.trims.get(&caught.trim) else {
                continue;
            };
            let all = spans(design, seam, caught);
            for path in paths(design, seam) {
                for (low, high) in &all {
                    // One line, also where the strap goes on over a joint of the piece.
                    let mut line: Vec<Point> = Vec::new();
                    for leg in path.legs.iter().filter(|l| l.run.piece == piece) {
                        let (from, to) = (low.max(leg.begin), high.min(leg.end));
                        if (to - from) * path.length_mm < 0.5 {
                            continue;
                        }
                        let (a, _) = leg.shape.at(leg.on_edge(from));
                        let (b, _) = leg.shape.at(leg.on_edge(to));
                        let (_, direction) = leg.shape.at(leg.on_edge(f64::midpoint(from, to)));
                        let inward = -outward(direction);
                        let room = room_ahead(design, piece, a.midpoint(b), inward);
                        let away = inward * SHOWN_MM.min(trim.length_mm).min(0.6 * room);
                        // No side where it goes on over a joint to another piece.
                        if from <= low + 1e-9 {
                            line.push(a);
                        }
                        line.extend([a + away, b + away]);
                        if to >= high - 1e-9 {
                            line.push(b);
                        }
                    }
                    if !line.is_empty() {
                        out.push((caught.trim.clone(), line));
                    }
                }
            }
        }
    }
    out
}

/// How far a piece reaches from a place on its outline.
pub(crate) fn room_ahead(design: &Design, piece: &str, from: Point, inward: Vec2) -> f64 {
    let Some(panel) = design.panel_of(piece) else {
        return f64::INFINITY;
    };
    let outline = sewing_line(panel);
    let next = outline.iter().cycle().skip(1);
    let far = from + inward * 1e4;
    let hits = outline
        .iter()
        .zip(next)
        .filter_map(|(a, b)| crossing((from, far), (*a, *b)));
    let distances = hits.map(|p| p.distance(from)).filter(|d| *d > 1.0);
    distances.fold(f64::INFINITY, f64::min)
}

/// The length of a seam along its first layer, with the ends of zips that it crosses.
#[must_use]
pub fn seam_length(design: &Design, seam: &Seam) -> f64 {
    paths(design, seam).first().map_or(0.0, |p| p.length_mm)
}

/// The seams that hold a zip by its sides.
pub(crate) fn holding<'a>(design: &'a Design, zipper: &str) -> impl Iterator<Item = &'a String> {
    let seams = design.seams.iter();
    let is_it = move |seam: &Seam| seam.zip.as_ref().is_some_and(|z| z.zipper == *zipper);
    seams
        .filter(move |(_, seam)| is_it(seam))
        .map(|(name, _)| name)
}

/// The shortest zip to buy for the seams that hold it, or the length that the design gives.
#[must_use]
pub(crate) fn zip_length_mm(design: &Design, name: &str) -> f64 {
    /// What sticks out at both ends together, so that the slider stays out of the way.
    const OUT_MM: f64 = 40.0;
    let seams = holding(design, name).map(|seam| seam_length(design, &design.seams[seam]));
    let longest = seams.fold(0.0, f64::max);
    design.zippers[name].length_mm.unwrap_or(longest + OUT_MM)
}

/// The part of some edges that their finish covers. The rest is in seams.
#[must_use]
pub(crate) fn finished_length_mm(design: &Design, edges: &[EdgeName]) -> f64 {
    let length = |e: &EdgeName| {
        let panel = design.panel_of(&e.piece)?;
        let shape = EdgeShape::new(panel, panel.edges.get(&e.edge)?)?;
        let covers = edge_covers(design, &e.piece, &e.edge);
        let finished = covers.iter().filter(|c| matches!(c.2, Cover::Finish(_)));
        Some(finished.map(|(from, to, _)| to - from).sum::<f64>() * shape.length_mm)
    };
    edges.iter().filter_map(length).sum()
}

/// The two corners of each edge, as the names of places.
pub(crate) fn corners(design: &Design, edges: &[EdgeName]) -> Vec<[String; 2]> {
    let of = |name: &EdgeName| {
        let edge = design.panel_of(&name.piece)?.edges.get(&name.edge)?;
        Some([&edge.from, &edge.to].map(|corner| format!("{}.{corner}", name.piece)))
    };
    edges.iter().filter_map(of).collect()
}

/// The edges sorted into chains that run on over the seams, such as the two cuffs of a shirt.
pub(crate) fn chains(design: &Design, edges: &[EdgeName], joined: &Groups) -> Vec<Vec<EdgeName>> {
    let meets = |a: &EdgeName, b: &EdgeName| {
        let [a, b] = [a, b].map(|e| corners(design, std::slice::from_ref(e)));
        let mut ends = a.iter().flatten();
        ends.any(|p| b.iter().flatten().any(|q| p == q || joined.has_both(p, q)))
    };
    let mut chains: Vec<Vec<EdgeName>> = Vec::new();
    for edge in edges {
        let (near, far): (Vec<_>, Vec<_>) = chains
            .into_iter()
            .partition(|chain| chain.iter().any(|other| meets(edge, other)));
        chains = far;
        chains.push(near.into_iter().flatten().chain([edge.clone()]).collect());
    }
    chains
}

/// How far a cord goes through some edges. Closed rings, such as the waist of a shell and of its
/// lining, lie in each other, and the cord goes around once.
#[must_use]
pub(crate) fn tunnel_length_mm(design: &Design, through: &[EdgeName]) -> f64 {
    let joined = joined_by(design, design.seams.iter().map(|(n, s)| (n.as_str(), s)));
    let parts = chains(design, through, &joined);
    let lengths = parts.iter().map(|part| finished_length_mm(design, part));
    if parts.iter().all(|part| !has_open_end(design, part)) {
        lengths.fold(0.0, f64::max)
    } else {
        lengths.sum()
    }
}

/// True when a tunnel has an open end: one that no seam brings to another end of the same tunnel.
/// Around a tube, every end meets the next one.
pub(crate) fn has_open_end(design: &Design, through: &[EdgeName]) -> bool {
    let all = design.seams.iter().map(|(n, s)| (n.as_str(), s));
    let joined = joined_by(design, all);
    let ends: Vec<String> = corners(design, through).into_iter().flatten().collect();
    ends.iter().enumerate().any(|(i, end)| {
        let mut others = ends.iter().enumerate().filter(|(j, _)| i != *j);
        !others.any(|(_, other)| end == other || joined.has_both(end, other))
    })
}
