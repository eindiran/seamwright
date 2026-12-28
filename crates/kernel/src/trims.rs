//! Straps, cords, elastic, and stuffing: where they go, whether they fit, and how much is needed.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::{Point, Vec2};
use seamwright_model::{
    Attached, BoughtKind, Caught, Code, Design, Diagnostic, EdgeName, Finish, HeldZip, Kind, Layer,
    Made, Operation, Seam, Trim, TrimEnd, ZipSide, Zipper,
};

use crate::cut::{Cover, SMOOTH_DEG, edge_covers};
use crate::meet::{Groups, ends_of, joined_by, joints};
use crate::order::{Work, facing};
use crate::outline::{EdgeShape, corner_angles, crossing, outward, sewing_line, signed_area};
use crate::path::{edge_names, paths};

/// The strap that an operation stitches down along a mark that is a line, such as hook and loop tape.
#[must_use]
pub fn strap_on_line<'a>(design: &Design, operation: &'a Operation) -> Option<&'a str> {
    let Operation::Attach { what, piece, mark } = operation else {
        return None;
    };
    let line = design.panel_of(piece)?.marks.get(mark)?;
    match what {
        Attached::Trim { trim, end: None } if line.len() > 1 => Some(trim),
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
pub fn catching<'a>(
    design: &'a Design,
    trim: &'a str,
) -> impl Iterator<Item = (&'a str, &'a Seam, &'a Caught)> {
    let seams = design.seams.iter();
    seams.flat_map(move |(name, seam)| {
        let caught = seam.caught.iter().filter(move |c| c.trim == trim);
        caught.map(move |c| (name.as_str(), seam, c))
    })
}

/// The length of a trim before it is sewn in.
#[must_use]
pub fn uncut_length_mm(design: &Design, name: &str) -> f64 {
    let length = design.trims.get(name).map_or(0.0, |t| t.length_mm);
    length
        + catching(design, name)
            .map(|(_, seam, _)| caught_allowance(seam))
            .sum::<f64>()
}

/// True when a seam goes all the way around, so that its end meets its start.
fn is_ring(design: &Design, seam: &Seam) -> bool {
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

/// Where an end of a strap lies on a piece.
#[derive(Debug, Clone, PartialEq)]
pub struct StrapLines {
    pub name: String,
    /// The sides of the strap, from the sewing line into the piece.
    pub line: Vec<Point>,
    /// The middle of the side that is farthest from the seam, and the direction away from it.
    pub foot: Point,
    pub inward: Vec2,
}

/// A strap is drawn on every layer of its seam. It is drawn in parts where it lies over a joint or
/// a dart.
pub(crate) fn straps_on(design: &Design, piece: &str) -> Vec<StrapLines> {
    /// Enough to see which way it lies.
    const SHOWN_MM: f64 = 30.0;
    let mut out: Vec<StrapLines> = Vec::new();
    for seam in design.seams.values() {
        for caught in &seam.caught {
            let Some(trim) = design.trims.get(&caught.trim) else {
                continue;
            };
            let all = spans(design, seam, caught);
            for path in paths(design, seam) {
                for (low, high) in &all {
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
                        let mut line = vec![a + away, b + away];
                        // No line where the strap goes on over a joint.
                        if from <= low + 1e-9 {
                            line.insert(0, a);
                        }
                        if to >= high - 1e-9 {
                            line.push(b);
                        }
                        out.push(StrapLines {
                            name: caught.trim.clone(),
                            line,
                            foot: a.midpoint(b) + away,
                            inward,
                        });
                    }
                }
            }
        }
    }
    // Both ends of a loop are in one place.
    out.dedup_by(|a, b| a.name == b.name && a.foot.distance(b.foot) < 1.0);
    out
}

/// How far a piece reaches from a place on its outline.
fn room_ahead(design: &Design, piece: &str, from: Point, inward: Vec2) -> f64 {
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

/// A rough volume of a stuffed body, from the fabric around it. `None` without any fabric.
///
/// No body holds more than a ball with the same surface. A square cushion holds 0.7 of that, a
/// box or a long roll about half.
pub(crate) fn volume_mm3<'a>(
    design: &Design,
    pieces: impl IntoIterator<Item = &'a str>,
) -> Option<f64> {
    const SHARE_OF_BALL: f64 = 0.6;
    let outer = pieces.into_iter().filter(|p| !design.is_strap(p));
    let panels = outer.filter_map(|p| design.panel_of(p));
    let surface: f64 = panels.map(|p| signed_area(&sewing_line(p))).sum();
    let ball = surface.max(0.0).powf(1.5) / (6.0 * std::f64::consts::PI.sqrt());
    (ball > 0.0).then_some(SHARE_OF_BALL * ball)
}

fn end_name(trim: &str, end: TrimEnd) -> String {
    format!("{trim}.{}", end.edge())
}

pub(crate) fn check(design: &Design) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for (name, seam) in &design.seams {
        let at = design.source(Kind::Seam, name);
        found.extend(
            misplaced(design, name, seam)
                .into_iter()
                .map(|d| d.at(at.clone())),
        );
    }
    for (name, trim) in &design.trims {
        let at = design.source(Kind::Trim, name);
        found.extend(
            ends_held(design, name, trim)
                .into_iter()
                .map(|d| d.at(at.clone())),
        );
        found.extend(too_short(design, name, trim).map(|d| d.at(at)));
    }
    found.extend(tunnels(design));
    for (name, zipper) in &design.zippers {
        let at = design.source(Kind::Zipper, name);
        let wrong = zip_held(design, name, zipper).into_iter();
        found.extend(wrong.map(|d| d.at(at.clone())));
    }
    found
}

/// A zip that is not held by both sides, or does not fit between its seams.
fn zip_held(design: &Design, name: &str, zipper: &Zipper) -> Vec<Diagnostic> {
    /// The teeth of the narrowest zip, and room for a zip foot beside them.
    const LEAST_MM: f64 = 8.0;
    /// What sticks out at both ends, for the slider and the seams across.
    const OUT_MM: f64 = 20.0;
    let mut found = Vec::new();
    let mut lengths = Vec::new();
    for side in [ZipSide::Left, ZipSide::Right] {
        let is_it = |z: &HeldZip| z.zipper == name && z.side == side;
        let held = design.seams.iter();
        let held: Vec<(&String, f64)> = held
            .filter(|(_, seam)| seam.zip.as_ref().is_some_and(is_it))
            .map(|(seam, definition)| (seam, seam_length(design, definition)))
            .collect();
        let side = side.name();
        match &held[..] {
            [] => found.push(
                Diagnostic::error(Code::TrimPlace, format!("no seam holds {name}.{side}"))
                    .with_help(format!(
                        "sew it between a fabric and its lining: seam(\"zip_{side}\", front.top, {name}.{side}, lining_front.top)"
                    )),
            ),
            [(_, length)] => lengths.push(*length),
            [(one, _), (other, _), ..] => found.push(Diagnostic::error(
                Code::TrimPlace,
                format!("seams \"{one}\" and \"{other}\" both hold {name}.{side}"),
            )),
        }
    }
    if let [left, right] = lengths[..]
        && (left - right).abs() > 1.0
    {
        let message = format!(
            "\"{name}\" is sewn on along {left:.0} mm on its left side, and along {right:.0} mm on its right side"
        );
        found.push(Diagnostic::error(Code::TrimPlace, message));
    }
    if let Some([outside, inside]) = is_twisted(design, name) {
        let message = format!(
            "\"{name}\" is twisted: its right side lies on \"{outside}\" on one side and on \"{inside}\" on the other"
        );
        found.push(
            Diagnostic::error(Code::TrimPlace, message).with_help(
                "list the outer fabric first in both seams, and the lining after the zip",
            ),
        );
    }
    let longest = lengths.iter().copied().fold(0.0, f64::max);
    if let Some(length) = zipper.length_mm.filter(|l| *l < longest + OUT_MM) {
        let message = format!(
            "\"{name}\" is {length:.0} mm long, and its seams are {longest:.0} mm long, so its ends do not reach into the seams beside it"
        );
        found.push(
            Diagnostic::warning(Code::TrimPlace, message).with_help(format!(
                "buy one of {:.0} mm or more. What is too long is cut off",
                ((longest + OUT_MM) / 10.0).ceil() * 10.0
            )),
        );
    }
    let visible = zipper.visible_mm();
    if visible < LEAST_MM {
        let message = format!(
            "only {visible:.0} mm of \"{name}\" show between its seams, so the stitches run into the teeth"
        );
        found.push(Diagnostic::warning(Code::TrimPlace, message).with_help(
            "give zipper() a smaller allowance, or a wider zip. A number 3 zip has 24 mm with its tape, and 7 mm on each side lie in the seams",
        ));
    }
    found
}

/// The first layers of the two seams at a zip, when one is a fabric and the other a lining: the first
/// layer of each hangs together with the second layer of the other, apart from the zip.
fn is_twisted<'a>(design: &'a Design, name: &str) -> Option<[&'a str; 2]> {
    let mut links: Vec<BTreeSet<&str>> = Vec::new();
    let mut sides: Vec<[&str; 2]> = Vec::new();
    for seam in design.seams.values() {
        let pieces = |l: &'a Layer| l.runs.iter().map(|r| r.piece.as_str());
        match &seam.zip {
            Some(zip) if zip.zipper == name => {
                sides.push([0, 1].map(|i| seam.layers[i].runs[0].piece.as_str()));
            }
            Some(_) => {}
            None => links.push(seam.layers.iter().flat_map(pieces).collect()),
        }
    }
    let [[a, b], [c, d]] = sides[..] else {
        return None;
    };
    let reach = |piece: &'a str| {
        let mut left = links.clone();
        let mut form = BTreeSet::from([piece]);
        while let Some(at) = left.iter().position(|l| !l.is_disjoint(&form)) {
            form.extend(left.swap_remove(at));
        }
        form
    };
    let (outer, inner) = (reach(a), reach(b));
    let is_crossed = outer.contains(d) && inner.contains(c) && !outer.contains(b);
    is_crossed.then_some([a, c])
}

fn seam_length(design: &Design, seam: &Seam) -> f64 {
    paths(design, seam).first().map_or(0.0, |p| p.length_mm)
}

/// The zips that a seam crosses at its start or its end, where their ends are folded in half. They were
/// sewn in before.
#[must_use]
pub fn zips_crossed<'a>(design: &'a Design, name: &str) -> Vec<(&'a str, [bool; 2])> {
    let sewn = design.steps.iter().map_while(|s| match &s.operation {
        Operation::Sew { seam } if seam == name => None,
        other => Some(other),
    });
    let sewn: Vec<&str> = sewn
        .filter_map(|o| match o {
            Operation::Sew { seam } => Some(seam.as_str()),
            _ => None,
        })
        .collect();
    let ends = |seam: &Seam, first: bool| -> Vec<[String; 2]> {
        let paths = paths(design, seam);
        let some = if first { 1 } else { paths.len() };
        let ends = paths[..some].iter().filter_map(|p| ends_of(design, p));
        ends.map(|(a, b)| [a, b]).collect()
    };
    let here = ends(&design.seams[name], false);
    let mut out: BTreeMap<&str, [bool; 2]> = BTreeMap::new();
    for seam in sewn.iter().map(|n| &design.seams[*n]) {
        let Some(zip) = &seam.zip else { continue };
        for held in ends(seam, true) {
            let at = [0, 1].map(|i| here.iter().any(|e| held.contains(&e[i])));
            if at.contains(&true) {
                let known = out.entry(&zip.zipper).or_default();
                *known = [known[0] || at[0], known[1] || at[1]];
            }
        }
    }
    out.into_iter().collect()
}

/// The shortest zip to buy for the seams that hold it, or the length that the design gives.
#[must_use]
pub fn zip_length_mm(design: &Design, name: &str) -> f64 {
    /// What sticks out at both ends together, so that the slider stays out of the way.
    const OUT_MM: f64 = 40.0;
    let is_it = |seam: &&Seam| seam.zip.as_ref().is_some_and(|z| z.zipper == name);
    let seams = design.seams.values().filter(is_it);
    let longest = seams.map(|s| seam_length(design, s)).fold(0.0, f64::max);
    design.zippers[name].length_mm.unwrap_or(longest + OUT_MM)
}

/// Ends that hang over their seam, lie in its opening or over a corner, or lie on each other.
fn misplaced(design: &Design, name: &str, seam: &Seam) -> Vec<Diagnostic> {
    /// What nobody would see.
    const SLACK_MM: f64 = 0.5;
    let paths = paths(design, seam);
    let total = paths.first().map_or(0.0, |p| p.length_mm);
    let error = |message: String| Diagnostic::error(Code::TrimPlace, message);
    let slack = SLACK_MM / total.max(1e-9);
    let overlap = |a: &[(f64, f64)], b: &[(f64, f64)]| {
        a.iter().any(|(low, high)| {
            b.iter()
                .any(|(from, to)| low + slack < *to && from + slack < *high)
        })
    };
    let mut found = Vec::new();
    for (i, caught) in seam.caught.iter().enumerate() {
        let (all, end) = (
            spans(design, seam, caught),
            end_name(&caught.trim, caught.end),
        );
        let width = design.trims[&caught.trim].width_mm;
        if all
            .iter()
            .any(|(low, high)| *low < -slack || *high > 1.0 + slack)
        {
            found.push(error(format!(
                "{end} is {width:.0} mm wide, and hangs over an end of seam \"{name}\", which is {total:.0} mm long, when its middle is at {:.0} mm",
                caught.at * total
            )));
        }
        if seam.opening.is_some_and(|gap| overlap(&all, &[gap])) {
            found.push(error(format!(
                "{end} lies in the opening of seam \"{name}\", where nothing holds it"
            )));
        }
        for other in &seam.caught[i + 1..] {
            // A loop is a strap with both ends in one place.
            let is_loop = other.trim == caught.trim && (other.at - caught.at).abs() * total < 1.0;
            if !is_loop && overlap(&all, &spans(design, seam, other)) {
                found.push(error(format!(
                    "{end} and {} lie on each other in seam \"{name}\"",
                    end_name(&other.trim, other.end)
                )));
            }
        }
        let is_over_corner = paths.iter().any(|path| {
            let corners = path.legs.windows(2).zip(joints(design, path));
            corners
                .into_iter()
                .any(|(legs, (here, there, end, start))| {
                    let is_inside = all.iter().any(|(low, high)| {
                        *low + slack < legs[0].end && legs[0].end + slack < *high
                    });
                    let panel = design.panel_of(&here.piece);
                    let point = end
                        .strip_prefix(&format!("{}.", here.piece))
                        .unwrap_or(&end);
                    let mut angles = panel.map_or_default(corner_angles).into_iter();
                    is_inside
                        && here.piece == there.piece
                        && end == start
                        && angles.any(|(n, angle)| n == point && (angle - 180.0).abs() > SMOOTH_DEG)
                })
        });
        // Under a binding, a loop at a corner is as usual as one on a side.
        if is_over_corner && !seam.is_edge_bound() {
            let message =
                format!("{end} lies over a corner in seam \"{name}\", where it cannot lie flat");
            found.push(Diagnostic::warning(Code::TrimPlace, message));
        }
    }
    found
}

/// How a trim is used, apart from its place in seams.
fn attached(design: &Design, name: &str) -> Vec<Option<TrimEnd>> {
    let attached = design.steps.iter().filter_map(|s| match &s.operation {
        Operation::Attach {
            what: Attached::Trim { trim, end },
            ..
        } if trim == name => Some(*end),
        _ => None,
    });
    attached.collect()
}

fn is_threaded(design: &Design, name: &str) -> bool {
    let is_it = |o: &Operation| matches!(o, Operation::Thread { trim, .. } if trim == name);
    design.steps.iter().any(|s| is_it(&s.operation))
}

/// Ends that are held twice or not at all.
fn ends_held(design: &Design, name: &str, trim: &Trim) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    let in_bow = design.bows.values().any(|b| {
        [Some(&b.loops), Some(&b.knot), b.tails.as_ref()]
            .into_iter()
            .flatten()
            .any(|p| p == name)
    });
    let attached = attached(design, name);
    let seams = |end: TrimEnd| -> Vec<&str> {
        let caught = catching(design, name).filter(|(_, _, c)| c.end == end);
        caught.map(|(seam, _, _)| seam).collect()
    };
    let is_held = |end: TrimEnd| {
        !seams(end).is_empty() || attached.iter().any(|a| a.is_none_or(|a| a == end))
    };
    let ends = [TrimEnd::Start, TrimEnd::End];
    let is_used = ends.into_iter().any(is_held) || is_threaded(design, name) || in_bow;
    if matches!(trim.made, Made::Bought { .. }) && !is_used && !design.steps.is_empty() {
        let message = format!("\"{name}\" is bought, but nothing holds it");
        found.push(
            Diagnostic::warning(Code::TrimPlace, message)
                .with_help("catch it in a seam, or add attach() or thread() for it"),
        );
    }
    for end in ends {
        let seams = seams(end);
        let end_name = end_name(name, end);
        if let [first, second, ..] = seams[..] {
            let message =
                format!("{end_name} is caught in seam \"{first}\" and again in seam \"{second}\"");
            found.push(Diagnostic::error(Code::EdgeUsedTwice, message));
        }
        let Made::Fabric { closed, .. } = &trim.made else {
            continue;
        };
        if let (true, Some(seam)) = (closed[end as usize], seams.first()) {
            let message =
                format!("{end_name} is sewn shut, and is caught in seam \"{seam}\" as well");
            found.push(
                Diagnostic::warning(Code::TrimPlace, message)
                    .with_help("an end that disappears in a seam can stay \"open\""),
            );
        }
        if !closed[end as usize] && !is_held(end) && ends.into_iter().any(is_held) && !in_bow {
            let message =
                format!("{end_name} hangs loose with a raw edge, while the other end is held");
            found.push(Diagnostic::warning(Code::TrimPlace, message).with_help(
                "hold it like the other end, or give the strap ends that are sewn shut",
            ));
        }
    }
    found
}

/// A strap that is shorter than the piece between its two ends.
fn too_short(design: &Design, name: &str, trim: &Trim) -> Option<Diagnostic> {
    let places = |end: TrimEnd| {
        let caught = catching(design, name).filter(move |(_, _, c)| c.end == end);
        let on_pieces = caught.flat_map(|(_, seam, caught)| {
            let paths = paths(design, seam);
            let place = |path: &crate::path::Path| {
                let leg = path.leg_at(caught.at)?;
                Some((
                    leg.run.piece.clone(),
                    leg.shape.at(leg.on_edge(caught.at)).0,
                ))
            };
            paths.iter().filter_map(place).collect::<Vec<_>>()
        });
        on_pieces.collect::<BTreeMap<String, Point>>()
    };
    let (start, end) = (places(TrimEnd::Start), places(TrimEnd::End));
    let apart = start
        .iter()
        .filter_map(|(piece, a)| Some((piece, a.distance(*end.get(piece)?))));
    let (piece, apart) = apart.max_by(|a, b| a.1.total_cmp(&b.1))?;
    // Along one seam, the ends are closer once its pleats are folded.
    let all: Vec<_> = catching(design, name).collect();
    let along = all.iter().enumerate().flat_map(|(i, (first, seam, a))| {
        let same = all[i + 1..]
            .iter()
            .filter(move |(second, _, b)| first == second && a.end != b.end);
        same.map(move |(_, _, b)| {
            (a.at - b.at).abs() * paths(design, seam).first().map_or(0.0, |p| p.length_mm)
        })
    });
    let apart = along.fold(apart, f64::min);
    (trim.length_mm + 1.0 < apart).then(|| {
        let message = format!(
            "\"{name}\" is {:.0} mm long, but its ends are {apart:.0} mm apart on \"{piece}\", so it pulls the piece together",
            trim.length_mm
        );
        Diagnostic::warning(Code::TrimPlace, message)
    })
}

/// The part of some edges that their finish covers. The rest is in seams.
#[must_use]
pub fn finished_length_mm(design: &Design, edges: &[EdgeName]) -> f64 {
    let length = |e: &EdgeName| {
        let panel = design.panel_of(&e.piece)?;
        let shape = EdgeShape::new(panel, panel.edges.get(&e.edge)?)?;
        let covers = edge_covers(design, &e.piece, &e.edge);
        let finished = covers.iter().filter(|c| matches!(c.2, Cover::Finish(_)));
        Some(finished.map(|(from, to, _)| to - from).sum::<f64>() * shape.length_mm)
    };
    edges.iter().filter_map(length).sum()
}

/// The length of a binding around some edges. Those that lie on each other, such as a cuff and its
/// batting or a shell and the lining in it, are bound at once.
#[must_use]
pub fn bound_length_mm(design: &Design, edges: &[EdgeName]) -> f64 {
    /// A lining is a little smaller than its shell.
    const ALIKE: f64 = 0.9;
    let joined = joined_by(design, design.seams.iter().map(|(n, s)| (n.as_str(), s)));
    let mut single: Vec<EdgeName> = Vec::new();
    for edge in edges {
        if !single.iter().any(|e| are_layers(design, &joined, e, edge)) {
            single.push(edge.clone());
        }
    }
    let mut rings: Vec<(Vec<EdgeName>, f64)> = Vec::new();
    for ring in chains(design, &single, &joined) {
        let length = finished_length_mm(design, &ring);
        let is_in = |(other, around): &&mut (Vec<EdgeName>, f64)| {
            length.min(*around) > ALIKE * length.max(*around)
                && are_inserted(design, &other[0].piece, &ring[0].piece)
        };
        if let Some(other) = rings.iter_mut().find(is_in) {
            other.1 = other.1.max(length);
        } else {
            rings.push((ring, length));
        }
    }
    rings.iter().map(|(_, length)| length).sum()
}

/// Whether two edges with the same corners lie on the same side of what a seam holds, so that they
/// stay on each other once it is turned.
fn are_layers(design: &Design, joined: &Groups, a: &EdgeName, b: &EdgeName) -> bool {
    let [here, there] = [a, b].map(|e| corners(design, std::slice::from_ref(e)));
    let (Some(here), Some(there)) = (here.first(), there.first()) else {
        return false;
    };
    let is_same = |(a, b): (&String, &String)| a == b || joined.has_both(a, b);
    let has_same_ends =
        here.iter().zip(there).all(is_same) || here.iter().zip(there.iter().rev()).all(is_same);
    a.piece != b.piece
        && has_same_ends
        && design.seams.values().any(|seam| {
            let place = |piece: &str| {
                let is_of = |l: &Layer| l.runs.iter().any(|r| r.piece == piece);
                seam.layers.iter().position(is_of)
            };
            let sides = facing(design, seam);
            let (Some(a), Some(b), Some([low, high])) = (place(&a.piece), place(&b.piece), sides)
            else {
                return false;
            };
            // In one layer they follow each other, as at the armhole of a shirt.
            a != b && ((a <= low && b <= low) || (a >= high && b >= high))
        })
}

/// Whether one of two pieces is in work that was put into the work of the other one.
fn are_inserted(design: &Design, a: &str, b: &str) -> bool {
    let mut work = Work::new(design);
    design.steps.iter().any(|step| {
        let is_it = matches!(&step.operation, Operation::Insert { piece, into } if {
            let [piece, into] = [piece, into].map(|p| work.joined_to(p));
            (piece.contains(&a) && into.contains(&b)) || (piece.contains(&b) && into.contains(&a))
        });
        work.apply(&step.operation);
        is_it
    })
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
pub fn tunnel_length_mm(design: &Design, through: &[EdgeName]) -> f64 {
    let joined = joined_by(design, design.seams.iter().map(|(n, s)| (n.as_str(), s)));
    let parts = chains(design, through, &joined);
    let lengths = parts.iter().map(|part| finished_length_mm(design, part));
    if parts.iter().all(|part| !has_open_end(design, part)) {
        lengths.fold(0.0, f64::max)
    } else {
        lengths.sum()
    }
}

/// Whether cords and elastics fit through their hems, reach around, and can get in.
fn tunnels(design: &Design) -> Vec<Diagnostic> {
    /// Room to pull it through.
    const EASE_MM: f64 = 3.0;
    let mut found = Vec::new();
    let mut filled: BTreeMap<&EdgeName, f64> = BTreeMap::new();
    for (i, step) in design.steps.iter().enumerate() {
        let Operation::Thread {
            trim: name,
            through,
        } = &step.operation
        else {
            continue;
        };
        let at = design.source(Kind::Step, &i.to_string());
        let trim = &design.trims[name];
        let kind = match &trim.made {
            Made::Bought { kind, .. } => *kind,
            Made::Fabric { .. } => BoughtKind::Flat,
        };
        // Pressed flat, a hem around a cord is half of its circumference wide.
        let is_round = kind == BoughtKind::Cord;
        let flat = trim.width_mm
            * if is_round {
                std::f64::consts::FRAC_PI_2
            } else {
                1.0
            };
        // Edges with the same problem are told together.
        let mut tight: BTreeMap<(String, &str), Vec<EdgeName>> = BTreeMap::new();
        for edge in through {
            let taken = filled.entry(edge).or_default();
            *taken += flat;
            let needed = *taken + EASE_MM;
            let problem = match design.pieces[&edge.piece].finishes.get(&edge.edge) {
                Some(Finish::Hem { depth_mm, .. }) if *depth_mm + 1e-6 >= needed => continue,
                Some(Finish::Hem { depth_mm, .. }) => (
                    format!(
                        "{} a hem {needed:.0} mm deep to go through, and there is one of {depth_mm:.0} mm at",
                        if *taken > flat + 1e-6 {
                            format!("\"{name}\" and what is in it already need")
                        } else {
                            format!("\"{name}\" needs")
                        }
                    ),
                    "make the hem deeper, or what goes through it narrower",
                ),
                _ => (
                    format!("\"{name}\" goes through edges without a hem:"),
                    "give the edges a hem(), which is the tunnel",
                ),
            };
            tight.entry(problem).or_default().push(edge.clone());
        }
        for ((message, help), edges) in tight {
            let message = format!("{message} {}", edge_names(design, &edges).join(" + "));
            found.push(
                Diagnostic::error(Code::TrimPlace, message)
                    .with_help(help)
                    .at(at.clone()),
            );
        }
        let tunnel = tunnel_length_mm(design, through);
        found.extend(reaches(name, trim.length_mm, tunnel, kind).map(|d| d.at(at.clone())));
        if step.note.is_none() && !has_way_in(design, through) {
            let message = format!(
                "nothing lets \"{name}\" into its hem: every end of {} is sewn shut",
                edge_names(design, through).join(" + ")
            );
            found.push(
                Diagnostic::warning(Code::TrimPlace, message)
                    .with_help(format!("end a side seam below the hem, give one an opening less than the hem's depth from its end, with open_for = \"{name}\", or say in the step's note how it gets in, such as a gap in the hem or two eyelets"))
                    .at(at),
            );
        }
    }
    found
}

fn reaches(name: &str, length: f64, tunnel: f64, kind: BoughtKind) -> Option<Diagnostic> {
    /// Common elastic reaches about twice its length, and holds well at 0.75 to 0.95.
    const TIGHTEST: f64 = 0.55;
    /// Two ends that a cord lock or a knot holds.
    const TIED_MM: f64 = 80.0;
    let message = match kind {
        BoughtKind::Cord if length < tunnel => format!(
            "\"{name}\" is {length:.0} mm long, but its hem is {tunnel:.0} mm around, so its ends are lost inside"
        ),
        BoughtKind::Cord if length < tunnel + TIED_MM => format!(
            "\"{name}\" is {length:.0} mm long, and its hem {tunnel:.0} mm around, which leaves {:.0} mm to pull and to tie",
            length - tunnel
        ),
        BoughtKind::Elastic if length > tunnel - 1.0 => format!(
            "\"{name}\" is {length:.0} mm long, and its hem only {tunnel:.0} mm, so it does not hold"
        ),
        BoughtKind::Elastic if length < TIGHTEST * tunnel => format!(
            "\"{name}\" is {length:.0} mm long, and has to stretch to {tunnel:.0} mm to open its hem"
        ),
        _ => return None,
    };
    Some(Diagnostic::warning(Code::TrimPlace, message))
}

/// True when a tunnel has an open end: one that no seam brings to another end of the same tunnel.
/// Around a tube, every end meets the next one.
fn has_open_end(design: &Design, through: &[EdgeName]) -> bool {
    let all = design.seams.iter().map(|(n, s)| (n.as_str(), s));
    let joined = joined_by(design, all);
    let ends: Vec<String> = corners(design, through).into_iter().flatten().collect();
    ends.iter().enumerate().any(|(i, end)| {
        let mut others = ends.iter().enumerate().filter(|(j, _)| i != *j);
        !others.any(|(_, other)| end == other || joined.has_both(end, other))
    })
}

/// True when a cord gets into its tunnel at an open end, or through a gap in a seam that lies in the
/// tunnel.
fn has_way_in(design: &Design, through: &[EdgeName]) -> bool {
    let ends: Vec<String> = corners(design, through).into_iter().flatten().collect();
    let depths =
        through
            .iter()
            .filter_map(|e| match design.pieces[&e.piece].finishes.get(&e.edge) {
                Some(Finish::Hem { depth_mm, .. }) => Some(*depth_mm),
                _ => None,
            });
    let depth = depths.fold(0.0, f64::max);
    let has_gap = |seam: &Seam| {
        let Some((start, end)) = seam.opening else {
            return false;
        };
        paths(design, seam).iter().any(|path| {
            ends_of(design, path).is_some_and(|(first, last)| {
                (ends.contains(&first) && start * path.length_mm < depth - 1.0)
                    || (ends.contains(&last) && (1.0 - end) * path.length_mm < depth - 1.0)
            })
        })
    };
    has_open_end(design, through) || design.seams.values().any(has_gap)
}

/// Something to buy by length.
#[derive(Debug, Clone, PartialEq)]
pub struct Bought {
    pub what: String,
    pub width_mm: f64,
    pub kind: BoughtKind,
    /// The length of each piece, with what is caught in seams or lapped.
    pub lengths_mm: Vec<f64>,
}

/// How far the ends of an elastic lie over each other where they are sewn together.
pub const LAP_MM: f64 = 20.0;

/// True when some edges go all the way around, as at a waist.
#[must_use]
pub fn is_tunnel_closed(design: &Design, through: &[EdgeName]) -> bool {
    !has_open_end(design, through)
}

/// Every bought strap and cord, with pieces of the same kind together.
#[must_use]
pub fn bought(design: &Design) -> Vec<Bought> {
    let mut out: BTreeMap<(String, String), Bought> = BTreeMap::new();
    for (name, trim) in &design.trims {
        let Made::Bought { what, kind } = &trim.made else {
            continue;
        };
        let key = (what.clone(), format!("{:.2}", trim.width_mm));
        let entry = out.entry(key).or_insert_with(|| Bought {
            what: what.clone(),
            width_mm: trim.width_mm,
            kind: *kind,
            lengths_mm: Vec::new(),
        });
        let is_lapped = *kind == BoughtKind::Elastic && is_threaded(design, name);
        let lap = if is_lapped { LAP_MM } else { 0.0 };
        entry.lengths_mm.push(uncut_length_mm(design, name) + lap);
    }
    out.into_values().collect()
}
