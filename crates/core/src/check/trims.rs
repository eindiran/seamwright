//! Straps, cords, elastic, and stuffing: where they go, whether they fit, and how much is needed.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::{ParamCurveNearest, Point, Vec2};

use crate::geometry::joined::{ends_of, joints};
use crate::geometry::outline::{SMOOTH_DEG, corner_angles, reach_outside, sewing_line};
use crate::geometry::path::{Path, edge_names, paths};
use crate::geometry::trim::{
    catching, corners, has_open_end, seam_length, spans, strap_on_line, tunnel_length_mm,
};
use crate::pattern::patches;
use crate::sewability::clip::turn;
use crate::{
    Attached, BoughtKind, Code, Design, Diagnostic, EdgeName, Finish, HeldZip, Kind, Layer, Made,
    Operation, Seam, Trim, TrimEnd, ZipSide, Zipper,
};

/// Common elastic reaches about twice its length, and holds well at 0.75 to 0.95.
const TIGHTEST: f64 = 0.55;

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
    found.extend(patches_outside(design));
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
    let attached = attached(design, name);
    let seams = |end: TrimEnd| -> Vec<&str> {
        let caught = catching(design, name).filter(|(_, _, c)| c.end == end);
        caught.map(|(seam, _, _)| seam).collect()
    };
    let is_held = |end: TrimEnd| {
        !seams(end).is_empty() || attached.iter().any(|a| a.is_none_or(|a| a == end))
    };
    let ends = [TrimEnd::Start, TrimEnd::End];
    let is_used = ends.into_iter().any(is_held) || is_threaded(design, name);
    // An open end of a strap of fabric has to go somewhere, and is told as an edge without a finish.
    let (is_done, made) = match &trim.made {
        Made::Bought { .. } => (true, "bought"),
        Made::Fabric { closed, .. } => (trim.is_cut_strip() || *closed == [true; 2], "made"),
    };
    if is_done && !is_used && trim.held_by.is_none() && !design.steps.is_empty() {
        let message = format!("\"{name}\" is {made}, but nothing holds it");
        found.push(
            Diagnostic::warning(Code::TrimPlace, message)
                .with_help("catch it in a seam, or add attach() or thread() for it. One that is not sewn on takes a reason, such as held_by = \"the two rings\""),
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
        let is_raw = !closed[end as usize] && !trim.is_cut_strip();
        if is_raw && !is_held(end) && ends.into_iter().any(is_held) {
            let message =
                format!("{end_name} hangs loose with a raw edge, while the other end is held");
            found.push(Diagnostic::warning(Code::TrimPlace, message).with_help(
                "hold it like the other end, or give the strap ends that are sewn shut",
            ));
        }
    }
    found
}

/// Whether a piece is folded or bent in the finished work: it is sewn to itself, or its edge follows one that turns
/// where it does not, as a side goes around a base. Then its places are closer to each other than on the flat piece.
fn is_bent(design: &Design, piece: &str) -> bool {
    const BENT_DEG: f64 = 60.0;
    let is_own = |path: &Path| path.legs.iter().any(|leg| leg.run.piece == piece);
    let within = |path: &Path, piece: &str| {
        let mut legs = path.legs.iter().filter(|leg| leg.run.piece == piece);
        let first = legs.next()?;
        Some((first.begin, legs.next_back().unwrap_or(first).end))
    };
    design.seams.values().any(|seam| {
        if seam.kind.is_within_piece() {
            return false;
        }
        let paths = paths(design, seam);
        let own: Vec<&Path> = paths.iter().filter(|path| is_own(path)).collect();
        let [own] = own[..] else {
            return own.len() > 1;
        };
        let Some((begin, end)) = within(own, piece) else {
            return false;
        };
        let others = paths.iter().filter(|path| !is_own(path));
        let mut beside = others.flat_map(|path| {
            let pieces: BTreeSet<&str> = path.legs.iter().map(|l| l.run.piece.as_str()).collect();
            pieces.into_iter().map(move |other| (path, other))
        });
        beside.any(|(path, other)| {
            let Some((from, to)) = within(path, other) else {
                return false;
            };
            let (from, to) = (from.max(begin), to.min(end));
            let turns = (from < to).then(|| (turn(own, from, to), turn(path, from, to)));
            matches!(turns, Some((Some(a), Some(b))) if (a.outward - b.outward).abs().to_degrees() > BENT_DEG)
        })
    })
}

/// A strap that is shorter than the piece between its two ends.
fn too_short(design: &Design, name: &str, trim: &Trim) -> Option<Diagnostic> {
    let places = |end: TrimEnd| {
        let caught = catching(design, name).filter(move |(_, _, c)| c.end == end);
        let on_pieces = caught.flat_map(|(_, seam, caught)| {
            let paths = paths(design, seam);
            let place = |path: &Path| {
                let leg = path.leg_at(caught.at)?;
                Some((
                    leg.run.piece.clone(),
                    leg.shape.at(leg.on_edge(caught.at)).0,
                ))
            };
            paths.iter().filter_map(place).collect::<Vec<_>>()
        });
        let attached = design.steps.iter().filter_map(|step| {
            let Operation::Attach { what, piece, mark } = &step.operation else {
                return None;
            };
            let is_it =
                matches!(what, Attached::Trim { trim, end: Some(e) } if trim == name && *e == end);
            // Along a line, it leaves the piece at the last place.
            let place = design.panel_of(piece)?.marks.get(mark)?.last()?;
            is_it.then(|| (piece.clone(), *place))
        });
        on_pieces
            .chain(attached)
            .collect::<BTreeMap<String, Point>>()
    };
    let (start, end) = (places(TrimEnd::Start), places(TrimEnd::End));
    let apart = start
        .iter()
        .filter_map(|(piece, a)| Some((piece, a.distance(*end.get(piece)?))))
        .filter(|(piece, _)| !is_bent(design, piece));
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
    // What lies along a line does not reach any farther.
    let along_lines = design.steps.iter().filter_map(|step| {
        let Operation::Attach { piece, mark, what } = &step.operation else {
            return None;
        };
        let is_end = matches!(what, Attached::Trim { trim, end: Some(_) } if trim == name);
        let line = design.panel_of(piece)?.marks.get(mark).filter(|_| is_end)?;
        Some(line.windows(2).map(|p| p[0].distance(p[1])).sum::<f64>())
    });
    let on_lines: f64 = along_lines.sum();
    // An elastic that is stitched on at marks is meant to pull, as far as it stretches.
    let reach = match trim.made {
        Made::Bought {
            kind: BoughtKind::Elastic,
            ..
        } if all.is_empty() => trim.length_mm / TIGHTEST,
        _ => trim.length_mm - on_lines,
    };
    (reach + 1.0 < apart).then(|| {
        let message = if on_lines > 0.0 {
            format!(
                "\"{name}\" is {:.0} mm long, but {on_lines:.0} mm of it lie along lines on \"{piece}\", and it leaves them {apart:.0} mm apart",
                trim.length_mm
            )
        } else {
            format!(
                "\"{name}\" is {:.0} mm long, but its ends are {apart:.0} mm apart on \"{piece}\", so it pulls the piece together",
                trim.length_mm
            )
        };
        Diagnostic::warning(Code::TrimPlace, message)
    })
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
                    .with_help(format!("end a side seam below the hem, give one an opening less than the hem's depth from its end, with open_for = \"{name}\", or say in the note of thread() how it gets in, such as a gap in the hem or two eyelets"))
                    .at(at),
            );
        }
    }
    found
}

fn reaches(name: &str, length: f64, tunnel: f64, kind: BoughtKind) -> Option<Diagnostic> {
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

/// The two long edges of a tape whose middle lies on a line.
pub(super) fn tape_edges(line: &[Point], width_mm: f64) -> Vec<Point> {
    let sides = line.windows(2).filter(|pair| pair[0] != pair[1]);
    let corners = sides.flat_map(|pair| {
        let along = (pair[1] - pair[0]).normalize();
        let across = Vec2::new(-along.y, along.x) * width_mm / 2.0;
        [
            pair[0] + across,
            pair[0] - across,
            pair[1] + across,
            pair[1] - across,
        ]
    });
    corners.collect()
}

/// Patches and tapes that hang over the edge of what they are sewn onto, and tapes that are not as long as
/// the line that they are sewn along.
fn patches_outside(design: &Design) -> Vec<Diagnostic> {
    /// An edge that lies on the seam is not outside.
    const SLACK_MM: f64 = 1.0;
    /// What the ends of a tape are cut or folded to.
    const TAPE_MM: f64 = 5.0;
    let mut found = Vec::new();
    for (i, step) in design.steps.iter().enumerate() {
        let at = design.source(Kind::Step, &i.to_string());
        let hangs_over = |name: &str, onto: &str, by: f64, help: &str| {
            let message = format!("\"{name}\" hangs over the edge of \"{onto}\" by {by:.0} mm");
            let error = Diagnostic::error(Code::TrimPlace, message);
            error.with_help(help).at(at.clone())
        };
        match &step.operation {
            Operation::SewOn { piece, onto, .. } => {
                let Some(panel) = design.panel_of(onto) else {
                    continue;
                };
                let lines = patches(design, onto).into_iter();
                let over = lines.filter(|(name, _)| name == piece);
                let over = over.map(|(_, line)| reach_outside(panel, &line));
                let help = "`at` is where the point (0, 0) of its panel lies on the other panel";
                found.extend(
                    over.filter(|by| *by > SLACK_MM)
                        .map(|by| hangs_over(piece, onto, by, help)),
                );
            }
            Operation::Attach { what, piece, mark } => {
                found.extend(end_at_edge(design, what, piece, mark).map(|d| d.at(at.clone())));
                let trim = strap_on_line(design, &step.operation);
                let (Some(trim), Some(panel)) = (trim, design.panel_of(piece)) else {
                    continue;
                };
                let (Some(tape), Some(line)) = (design.trims.get(trim), panel.marks.get(mark))
                else {
                    continue;
                };
                let by = reach_outside(panel, &tape_edges(line, tape.width_mm));
                if by > SLACK_MM {
                    let help = format!(
                        "the middle of it lies on the mark \"{mark}\": move the mark inward by that much, or take a narrower one"
                    );
                    found.push(hangs_over(trim, piece, by, &help));
                }
                let long: f64 = line.windows(2).map(|p| p[0].distance(p[1])).sum();
                let is_whole = matches!(what, Attached::Trim { end: None, .. });
                if is_whole && (tape.length_mm - long).abs() > TAPE_MM {
                    let message = format!(
                        "\"{trim}\" is {:.0} mm long, and the mark \"{mark}\" of \"{piece}\", along which it is sewn, {long:.0} mm",
                        tape.length_mm
                    );
                    found.push(
                        Diagnostic::warning(Code::TrimPlace, message)
                            .with_help("make both alike")
                            .at(at.clone()),
                    );
                }
            }
            _ => {}
        }
    }
    found
}

/// The end of a strap that is stitched down so close to an edge that nothing is left for the stitches.
fn end_at_edge(design: &Design, what: &Attached, piece: &str, mark: &str) -> Option<Diagnostic> {
    /// A small box of stitches, or a few rows of zigzag.
    const LEAST_MM: f64 = 8.0;
    let Attached::Trim { trim, end: Some(_) } = what else {
        return None;
    };
    let panel = design.panel_of(piece)?;
    let [place] = panel.marks.get(mark)?[..] else {
        return None;
    };
    let line = sewing_line(panel);
    let next = line.iter().skip(1).chain(line.first());
    let away = line.iter().zip(next).map(|(a, b)| {
        let side = kurbo::Line::new(*a, *b);
        side.nearest(place, 1e-3).distance_sq.sqrt()
    });
    let away = away.fold(f64::INFINITY, f64::min);
    (away < LEAST_MM).then(|| {
        let message = format!(
            "an end of \"{trim}\" is stitched down at the mark \"{mark}\", {away:.0} mm from the edge of \"{piece}\", which leaves no room for the stitches"
        );
        Diagnostic::warning(Code::TrimPlace, message).with_help(
            "move the mark inward to 15 mm or more, or catch the end in the seam: caught = [(strap.start, 5 * cm)]",
        )
    })
}
