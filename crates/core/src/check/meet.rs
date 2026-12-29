//! Whether sewn edges run on from one stretch of stitching to the next.
//!
//! Lengths can match while the wrong parts of two edges are joined. These checks compare what
//! meets at the places where one stretch of stitching ends and another begins.

use std::collections::BTreeSet;

use crate::check::fit;
use crate::geometry::joined::{
    Groups, Image, Place, Stretch, is_symmetric, joined_by, joints, piece_of, stretches,
};
use crate::geometry::path::{Leg, Path, SAME_PLACE_MM, edge_name, known_place, paths, run_names};
use crate::{Code, Design, Diagnostic, EdgeRun, Face, Kind, Layer, Seam, Severity};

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
                let known = |p: &Place| known_place(design, p.piece, p.edge, p.at);
                let ((edge, _), (other, from), (_, to)) = (known(edge), known(place), known(next));
                let message = format!(
                    "{edge} runs on from seam \"{seam}\" into seam \"{next_seam}\", but {other} jumps from {:.0} to {:.0} percent of its length there",
                    from * 100.0,
                    to * 100.0
                );
                let help = format!(
                    "check the part() of {other} in both seams. Fractions count from the edge's first point, whichever way the seam runs, so part(0, 0.4) of a right edge lies on part(0.6, 1) of a left one"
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

const LISTING: &str = "list the edges in the order in which the seam passes them, with every layer from the same end: [b, a] in place of [a, b]. Right sides together, a second copy of a piece runs the other way around, so its edges are listed in reverse, unless it is cut with mirrored = True";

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

/// What to write instead, for a layer whose edges would all meet if they were listed from the other end.
fn listed_backward(design: &Design, groups: &Groups, path: &Path) -> Option<String> {
    let name = |leg: &Leg, at: f64| Place::new(leg, at).name(design);
    let meets = |pair: &[Leg]| {
        let (end, start) = (name(&pair[1], pair[1].end), name(&pair[0], pair[0].begin));
        end == start || groups.has_both(&end, &start)
    };
    if path.legs.len() < 2 || !path.legs.windows(2).all(meets) {
        return None;
    }
    let mut runs: Vec<EdgeRun> = path.legs.iter().rev().map(|leg| leg.run.clone()).collect();
    // Around a ring, the first edge can stay the first.
    if meets(&[path.legs[path.legs.len() - 1].clone(), path.legs[0].clone()]) {
        runs.rotate_right(1);
    }
    let names = run_names(design, &runs);
    let names = match &names[..] {
        [first, second, .., last] if names.len() > 5 => format!("{first}, {second}, ..., {last}"),
        names => names.join(", "),
    };
    Some(format!(
        "the edges are listed the wrong way around. List them as [{names}], and check that every other layer starts at the same place"
    ))
}

/// Where a layer has to jump from the end of one of its edges to the start of the next one: they are two
/// places of one piece, or other seams hold them apart. `None` where they can lie next to each other.
fn held_apart(design: &Design, groups: &Groups, path: &Path, joint: usize) -> Option<String> {
    let place = |leg: &Leg, at: f64| Place::new(leg, at).name(design);
    let (here, there) = (path.legs.get(joint)?, path.legs.get(joint + 1)?);
    let (end, start) = (place(here, here.end), place(there, there.begin));
    // Straps and the like are bent as needed.
    let piece = |place: &str| piece_of(design, place).filter(|p| !design.trims.contains_key(*p));
    let on_one_piece = groups.with(&end).find_map(|a| {
        let on = piece(a)?;
        let other = groups.with(&start).find(|b| piece(b) == Some(on))?;
        Some((a.to_owned(), other.to_owned()))
    });
    // An edge that is sewn on there, and that the layer passes elsewhere.
    let passed = |at: &str, not: usize| {
        let others = path.legs.iter().enumerate().filter(|(i, _)| *i != not);
        let mut ends = others.flat_map(|(_, leg)| [place(leg, leg.begin), place(leg, leg.end)]);
        ends.find(|other| other != at && groups.has_both(at, other))
    };
    let (one, other) = on_one_piece.or_else(|| {
        let (one, other) = (passed(&end, joint), passed(&start, joint + 1));
        let is_held = one.is_some() || other.is_some();
        is_held.then(|| {
            (
                one.unwrap_or_else(|| end.clone()),
                other.unwrap_or_else(|| start.clone()),
            )
        })
    })?;
    let told = |place: &str, held: &str| {
        if place == held {
            place.to_owned()
        } else {
            format!("{place}, which is sewn to {held}")
        }
    };
    Some(format!(
        "the first ends at {}, and the second starts at {}",
        told(&end, &one),
        told(&start, &other)
    ))
}

/// Where a seam can go on from the end of an edge.
fn joined_at(design: &Design, groups: &Groups, end: &str) -> Option<String> {
    let here = piece_of(design, end);
    let others = groups.with(end).filter_map(|place| piece_of(design, place));
    let others: BTreeSet<&str> = others.filter(|piece| Some(*piece) != here).collect();
    let named: Vec<String> = others.iter().map(|piece| format!("\"{piece}\"")).collect();
    (!named.is_empty()).then(|| {
        format!(
            "at {end}, the seam can go on along {}. Check which piece belongs there, and that every layer lists its edges from the same end",
            named.join(" or ")
        )
    })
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
            let around = listed_around(design, seam, layer, path)
                .or_else(|| listed_backward(design, &groups, path));
            for (joint, (here, there, end, start)) in joints(design, path).into_iter().enumerate() {
                if end == start || groups.has_both(&end, &start) {
                    continue;
                }
                let goes = format!(
                    "seam \"{name}\" goes from {} on to {}",
                    edge_name(design, here),
                    edge_name(design, there)
                );
                // One piece of fabric cannot jump. Two pieces can be left open between them, unless
                // other seams hold them apart.
                let apart = held_apart(design, &groups, path, joint);
                let problem = if let Some(places) = &apart {
                    let message = format!("{goes}, but the two do not meet: {places}");
                    Diagnostic::error(Code::LooseJoint, message)
                } else {
                    let message = format!("{goes}, but nothing joins the two where they meet");
                    if here.piece == there.piece {
                        Diagnostic::error(Code::LooseJoint, message)
                    } else {
                        Diagnostic::warning(Code::LooseJoint, message)
                    }
                };
                let next = apart.is_some().then(|| joined_at(design, &groups, &end));
                let help = around.clone().or(next.flatten());
                found.push(
                    problem
                        .with_help(help.as_deref().unwrap_or(LISTING))
                        .at(design.source(Kind::Seam, name)),
                );
                // The rest of the list is wrong in the same way.
                if around.is_some() || apart.is_some() {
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
