//! The rim of the work: the edges that run on from each other around an opening, over the seams that join their pieces.

use crate::geometry::path::paths;
use crate::work::form::{Free, Glue, Side, corners, free_parts, glues, joined};
use crate::{Design, EdgeName, EdgeRun};

/// The rim that an edge lies on, once around and with that edge first. It goes counterclockwise around the piece of that
/// edge, seen from the right side of its fabric. Openings of seams count as sewn.
///
/// # Errors
///
/// Says why there is no rim to follow there.
pub fn rim(design: &Design, edge: &EdgeName) -> Result<Vec<EdgeRun>, String> {
    let of_seams = design.seams.values().filter(|seam| seam.zip.is_none());
    let mut all: Vec<Glue> = of_seams
        .flat_map(|seam| glues(design, seam, false))
        .collect();
    all.extend(design.zippers.keys().flat_map(|zip| over_zip(design, zip)));
    let held: Vec<&Glue> = all.iter().collect();
    let corners = corners(&held);
    let pieces = joined(&edge.piece, &all);
    let parts = pieces
        .iter()
        .flat_map(|piece| free_parts(design, piece, &held));
    let parts: Vec<Free> = parts.collect();
    let first = parts.iter().position(|part| {
        let mut runs = runs(design, part).into_iter();
        part.piece == edge.piece && runs.any(|run| run.edge == edge.edge)
    });
    let first = first.ok_or_else(|| {
        format!(
            "{}.{} is sewn all along, so it lies on no rim",
            edge.piece, edge.edge
        )
    })?;
    // Each place where a part ends, with the part and its end.
    let ends = |place: &str| -> Vec<(usize, usize)> {
        let all = (0..parts.len()).flat_map(|i| [(i, 0), (i, 1)]);
        all.filter(|(i, end)| corners.root(&parts[*i].ends[*end]) == place)
            .collect()
    };
    let is_mirrored = design.pieces.get(&edge.piece).is_some_and(|p| p.mirrored);
    let mut out = Vec::new();
    let (mut at, mut start) = (first, usize::from(is_mirrored));
    loop {
        let mut own = runs(design, &parts[at]);
        if start == 1 {
            own.reverse();
        }
        out.extend(own);
        let end = 1 - start;
        let place = corners.root(&parts[at].ends[end]);
        let mut others = ends(&place);
        others.retain(|other| *other != (at, end));
        let [next] = others[..] else {
            return Err(format!(
                "more than one rim goes through {}, where {}.{} leads",
                parts[at].ends[end], edge.piece, edge.edge
            ));
        };
        if next.0 == first {
            break;
        }
        (at, start) = next;
    }
    if let Some((run, seam)) = out.iter().find_map(|run| Some((run, inner(design, run)?))) {
        return Err(format!(
            "{}.{} lies on or between the layers that seam \"{seam}\" joins, so no rim can be followed there. Name an edge of one of these layers",
            run.piece, run.edge
        ));
    }
    let own = out
        .iter()
        .position(|run| run.piece == edge.piece && run.edge == edge.edge);
    out.rotate_left(own.unwrap_or(0));
    Ok(out)
}

/// The two sides of a zip, as if the pieces that hold them were sewn to each other: shell to shell, and lining to lining.
fn over_zip<'a>(design: &'a Design, zipper: &str) -> Vec<Glue<'a>> {
    let holding = design.seams.values();
    let holding: Vec<_> = holding
        .filter(|seam| seam.zip.as_ref().is_some_and(|z| z.zipper == zipper))
        .collect();
    let [one, other] = holding[..] else {
        return Vec::new();
    };
    let (left, right) = (paths(design, one), paths(design, other));
    let mut out = Vec::new();
    for (i, (a, b)) in left.iter().zip(&right).enumerate() {
        let is_opposite = one.layers[i].face == other.layers[i].face;
        let across = |at: f64| if is_opposite { 1.0 - at } else { at };
        let stops = b.stops().into_iter().map(across);
        let mut stops: Vec<f64> = a.stops().into_iter().chain(stops).collect();
        stops.extend([0.0, 1.0]);
        stops.sort_by(f64::total_cmp);
        stops.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        let glue = |stop: &[f64]| {
            Some(Glue {
                sides: [
                    Side::new(design, a, stop[0], stop[1])?,
                    Side::new(design, b, across(stop[0]), across(stop[1]))?,
                ],
                length_mm: (stop[1] - stop[0]) * a.length_mm,
                allowance_mm: one.layers[i].allowance_mm,
                is_dart: false,
            })
        };
        out.extend(stops.windows(2).filter_map(glue));
    }
    out
}

/// The edges that a free part follows, in the order of the outline.
fn runs(design: &Design, part: &Free) -> Vec<EdgeRun> {
    const NONE: f64 = 1e-6;
    let Some(panel) = design.panel_of(part.piece) else {
        return Vec::new();
    };
    let count = panel.outline.len();
    let run = |(i, start): (usize, u32)| {
        let start = f64::from(start);
        let from = (part.span.0 - start).max(0.0);
        let to = (part.span.1 - start).min(1.0);
        (to - from > NONE).then(|| EdgeRun {
            piece: part.piece.to_owned(),
            edge: panel.outline[i % count].clone(),
            start: from,
            end: to,
        })
    };
    (0..2 * count).zip(0..).filter_map(run).collect()
}

/// The seam that holds a part of a rim all the same, as it does batting or a layer that is sewn on with others.
fn inner<'a>(design: &'a Design, run: &EdgeRun) -> Option<&'a str> {
    const NONE: f64 = 1e-3;
    let is_same = |other: &EdgeRun| {
        let shared = run.end.min(other.end) - run.start.max(other.start);
        other.piece == run.piece && other.edge == run.edge && shared > NONE
    };
    let mut seams = design.seams.iter();
    let found = seams.find(|(_, seam)| {
        let mut runs = seam.layers.iter().flat_map(|l| &l.runs);
        runs.any(is_same)
    });
    found.map(|(name, _)| name.as_str())
}
