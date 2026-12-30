//! Everything that can be said about a design without sewing it.

mod closures;
mod covered;
pub(crate) mod fit;
pub(crate) mod meet;
mod nap;
mod smocked;
pub(crate) mod structure;
pub(crate) mod trims;

pub use structure::nearest;

use std::collections::BTreeSet;

use kurbo::Point;

use crate::check::nap::upside_down;
use crate::check::structure::structure;
use crate::geometry::cutline::{Cover, edge_covers};
use crate::geometry::outline::{
    EdgeShape, SMOOTH_DEG, bounds, corner_angles, distance_to, reach_outside, self_crossing,
    sewing_line, signed_area,
};
use crate::geometry::path::{
    LayerLength, edge_names, known_place, layer_lengths, pleats_across, run_names,
};
use crate::pattern::{Pattern, patterns};
use crate::sewability::fullness;
use crate::work::order;
use crate::{
    Attached, Code, Construction, Design, Diagnostic, EdgeName, Kind, Layer, Operation, Panel,
    Piece, Relation, Requirement, Seam, SeamKind, Trim,
};

/// Lengths that differ by less than this are equal. It is finer than anyone cuts.
pub(crate) const LENGTH_TOLERANCE_MM: f64 = 0.5;

/// A seam with less allowance than this does not hold.
const NARROW_MM: f64 = 4.0;
/// Leather does not fray, but its stitches tear out closer to the edge than this.
const NARROW_LEATHER_MM: f64 = 2.0;
/// With less than this, the two rows of a French or a flat-felled seam do not both fit.
const NARROW_DOUBLE_MM: f64 = 9.0;

/// Runs every check. A design with structure errors gets only those, because the other checks
/// need names that resolve and outlines that close.
#[must_use]
pub fn check(design: &Design) -> Vec<Diagnostic> {
    let mut found = design.mistakes.clone();
    // A part that is a mistake where it is written is one in its seam as well.
    let is_new = |d: &Diagnostic| d.code != Code::BadEdgeRun || design.mistakes.is_empty();
    found.extend(structure(design).into_iter().filter(is_new));
    if !found.is_empty() {
        return found;
    }
    // First, because an outline can be wrong only at the values of a solve that failed.
    found = solution(design);
    let outlines = outlines(design);
    if !outlines.is_empty() {
        found.extend(outlines);
        return found;
    }
    let patterns = patterns(design);
    found.extend(seam_lengths(design));
    found.extend(meet::check(design));
    found.extend(edge_cover(design));
    found.extend(trims::check(design));
    found.extend(closures::check(design));
    found.extend(smocked::check(design));
    found.extend(covered::check(design));
    found.extend(narrow_pieces(design));
    found.extend(needles(design));
    found.extend(marks_outside(design));
    found.extend(allowances(design, &patterns));
    found.extend(upside_down(design));
    found.extend(fabric_width(design, &patterns));
    if design.pieces.is_empty() {
        let message = "the design has no pieces, so there is nothing to sew".to_owned();
        found.push(
            Diagnostic::error(Code::NoPieces, message)
                .with_help("draw a panel, and cut a piece from it: piece(\"front\", panel)"),
        );
    } else {
        // Pieces that are joined at the wrong places make a surface that says nothing about the right one.
        let is_misjoined = |d: &Diagnostic| {
            matches!(
                d.code,
                Code::LooseJoint | Code::CornersApart | Code::SeamLength
            )
        };
        let joins_fit = !found.iter().any(is_misjoined);
        found.extend(order::check(design, joins_fit));
    }
    found.extend(design.requirements.iter().filter_map(|r| unmet(design, r)));
    found
}

/// The dart with a leg through a place.
fn dart_near(panel: &Panel, place: Point) -> Option<&str> {
    let is_on = |leg: &String| {
        let shape = panel.edges.get(leg).and_then(|e| EdgeShape::new(panel, e));
        shape.is_some_and(|s| {
            let (from, to) = (s.points[0], s.points[s.points.len() - 1]);
            let square = (to - from).cross(place - from).abs() / from.distance(to).max(1e-9);
            square < 1.0 && place.distance(from.midpoint(to)) <= from.distance(to) / 2.0 + 1.0
        })
    };
    let mut darts = panel.darts.iter();
    let (name, _) = darts.find(|(_, dart)| dart.legs.iter().any(is_on))?;
    Some(name)
}

fn outlines(design: &Design) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for (name, panel) in &design.panels {
        let at = design.source(Kind::Panel, name);
        let line = sewing_line(panel);
        for edge in &panel.outline {
            let length = EdgeShape::new(panel, &panel.edges[edge]).map_or(0.0, |s| s.length_mm);
            if length < LENGTH_TOLERANCE_MM {
                let message = format!("edge \"{edge}\" of panel \"{name}\" is {length:.1} mm long");
                found.push(
                    Diagnostic::error(Code::TooSmall, message)
                        .with_help("leave the edge out, or check the sizes that it lies between")
                        .at(at.clone()),
                );
            }
        }
        if let Some(p) = self_crossing(&line) {
            let message = format!(
                "panel \"{name}\" crosses its own outline near ({:.1} mm, {:.1} mm)",
                p.x, p.y
            );
            let error = Diagnostic::error(Code::CrossedOutline, message).at(at);
            found.push(match dart_near(panel, p) {
                Some(dart) => error.with_help(format!(
                    "\"{dart}\" reaches across the panel there: make it less deep, or move its tip"
                )),
                None => error,
            });
        } else if signed_area(&line) <= 0.0 {
            let message = format!("the outline of panel \"{name}\" runs clockwise");
            found.push(
                Diagnostic::error(Code::ClockwiseOutline, message)
                    .with_help("list the edges counterclockwise, with +y up and the right side of the fabric facing you")
                    .at(at),
            );
        }
    }
    found
}

/// How the solve ended, when that needs the author's attention.
fn solution(design: &Design) -> Vec<Diagnostic> {
    let Some(solution) = &design.solution else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let source = |name: &str| design.source(Kind::Unknown, name);
    for hit in solution
        .limits
        .iter()
        .filter(|_| solution.conflict.is_empty())
    {
        let Some(wanted) = &hit.wanted else { continue };
        let message = format!(
            "\"{}\" stops at its limit of {}, but the other conditions need {wanted}",
            hit.unknown, hit.limit
        );
        found.push(
            Diagnostic::error(Code::Unsolved, message)
                .with_help("if that value makes sense, widen between. If not, change a number that the conditions rest on")
                .at(source(&hit.unknown)),
        );
    }
    if !solution.met && found.is_empty() {
        let limits: Vec<String> = solution
            .limits
            .iter()
            .map(|l| format!("\"{}\" at {}", l.unknown, l.limit))
            .collect();
        let mut message = match solution.conflict.as_slice() {
            [] if !solution.any_of.is_empty() => format!(
                "the solver found no values that meet every condition together. Without any one of these it does: {}",
                solution.any_of.join(", ")
            ),
            [] => "the solver found no values that meet every condition".to_owned(),
            [one] => format!("no value of the unknowns can meet {one}"),
            many => format!(
                "these conditions contradict each other: {}",
                many.join(", ")
            ),
        };
        if !limits.is_empty() {
            message.push_str(". Held by a limit: ");
            message.push_str(&limits.join(", "));
        }
        let help = match &solution.trouble {
            Some(trouble) => format!("some values could not be tried, because {trouble}"),
            None => "relax or drop one of the conditions, or make another number free()".to_owned(),
        };
        let at = design.unknowns.first().and_then(|u| source(&u.name));
        found.push(
            Diagnostic::error(Code::Unsolved, message)
                .with_help(help)
                .at(at),
        );
    }
    for name in &solution.undetermined {
        let value = design
            .unknowns
            .iter()
            .find(|u| u.name == *name)
            .map(|u| u.value.to_string());
        let message = format!(
            "nothing decides \"{name}\": it could be more or less than {} without breaking a condition",
            value.unwrap_or_default()
        );
        found.push(
            Diagnostic::warning(Code::Undetermined, message)
                .with_help(
                    "add a require() or a prefer() that depends on it, or give it a fixed value",
                )
                .at(source(name)),
        );
    }
    found
}

fn seam_lengths(design: &Design) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for (name, seam) in &design.seams {
        let at = design.source(Kind::Seam, name);
        for LayerLength {
            layer,
            actual_mm,
            wanted_mm,
            first_mm,
        } in layer_lengths(design, seam)
        {
            if (actual_mm - wanted_mm).abs() <= LENGTH_TOLERANCE_MM {
                continue;
            }
            let runs = &seam.layers[layer].runs;
            let calls_for = if (first_mm - wanted_mm).abs() < 0.05 {
                String::new()
            } else {
                format!(" and calls for {wanted_mm:.1} mm")
            };
            let message = format!(
                "seam \"{name}\": layer {} ({}) is {actual_mm:.1} mm, but layer 1 is {first_mm:.1} mm{calls_for}",
                layer + 1,
                run_names(design, runs).join(" + "),
            );
            let pleats = [0, layer].map(|i| pleats_across(design, seam, i));
            let help = if pleats[0] == pleats[1] {
                let change = format!("change a panel by {:.1} mm", (actual_mm - wanted_mm).abs());
                match fullness::meant(design, seam, layer, actual_mm / first_mm) {
                    Some(meant) => format!(
                        "{change}, or give the layer ease = {:.1} * pct if it is meant to be {meant}",
                        (actual_mm / first_mm - 1.0) * 100.0
                    ),
                    None => change,
                }
            } else {
                format!(
                    "layer 1 has {} darts or pleats along the seam, and layer {} has {}",
                    pleats[0],
                    layer + 1,
                    pleats[1]
                )
            };
            found.push(
                Diagnostic::error(Code::SeamLength, message)
                    .with_help(help)
                    .at(at.clone()),
            );
        }
        found.extend(narrow_allowance(design, name, seam).map(|narrow| narrow.at(at)));
    }
    found
}

/// A seam whose stitches are too close to the edge of a layer.
fn narrow_allowance(design: &Design, name: &str, seam: &Seam) -> Option<Diagnostic> {
    if matches!(
        seam.kind,
        SeamKind::Bound | SeamKind::Dart | SeamKind::Pleat
    ) {
        return None;
    }
    if seam.layers.iter().any(|l| l.allowance_mm <= 0.0) {
        let message = format!(
            "seam \"{name}\" has a layer without allowance, so it is sewn right at the cut edge"
        );
        return Some(Diagnostic::warning(Code::NoAllowance, message).with_help(
            "give the layer an allowance. For a dart, give the panel a dart() instead of a cut-out wedge",
        ));
    }
    let is_leather = |layer: &Layer| {
        layer.runs.iter().all(|run| {
            let material = design.material_of(&run.piece);
            material.is_some_and(|m| m.construction == Construction::Leather)
        })
    };
    let least = |layer: &Layer| match seam.kind {
        kind if kind.is_enclosed() => (
            NARROW_DOUBLE_MM,
            "too little for the two rows of stitches, one of which encloses the other",
            "10 to 15 mm in all is usual",
        ),
        _ if is_leather(layer) => (
            NARROW_LEATHER_MM,
            "so the stitches tear through the edge of the leather",
            "3 mm is usual for leather",
        ),
        _ => (
            NARROW_MM,
            "which slips out of the stitches",
            "5 mm is narrow, and 10 mm is usual. After sewing it can be trimmed",
        ),
    };
    let layers = seam.layers.iter().map(|l| (l.allowance_mm, least(l)));
    let narrow = layers.filter(|(allowance_mm, (least_mm, ..))| allowance_mm < least_mm);
    let (narrow, (_, why, help)) = narrow.min_by(|a, b| a.0.total_cmp(&b.0))?;
    let message = format!("seam \"{name}\" has an allowance of only {narrow:.1} mm, {why}");
    Some(Diagnostic::warning(Code::NoAllowance, message).with_help(help))
}

/// Every part of every edge is in one seam or has a finish.
fn edge_cover(design: &Design) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for (name, piece) in &design.pieces {
        let Some(panel) = design.panels.get(&piece.panel) else {
            continue;
        };
        let is_cut_strip = design.trims.get(name).is_some_and(Trim::is_cut_strip);
        // Edges with a gap, and its size, and edges whose finish is not used.
        let mut bare: Vec<(EdgeName, f64)> = Vec::new();
        let mut unused: Vec<EdgeName> = Vec::new();
        for edge in &panel.outline {
            let Some(shape) = EdgeShape::new(panel, &panel.edges[edge]) else {
                continue;
            };
            let this = EdgeName {
                piece: name.clone(),
                edge: edge.clone(),
            };
            let covers = edge_covers(design, name, edge);
            let gaps = covers.iter().filter(|c| c.2 == Cover::Nothing);
            let gap: f64 = gaps
                .map(|(start, end, _)| (end - start) * shape.length_mm)
                .sum();
            if gap > LENGTH_TOLERANCE_MM {
                bare.push((this.clone(), gap));
            }
            let is_used = covers.iter().any(|c| matches!(c.2, Cover::Finish(_)));
            if piece.finishes.contains_key(edge) && !is_used && !is_cut_strip {
                unused.push(this);
            }
        }
        let at = design.source(Kind::Piece, name);
        if !bare.is_empty() {
            let gap: f64 = bare.iter().map(|(_, gap)| gap).sum();
            let edges: Vec<EdgeName> = bare.into_iter().map(|(edge, _)| edge).collect();
            let message = format!(
                "{gap:.1} mm{} of {} is in no seam and has no finish, so its allowance is not known",
                if edges.len() > 1 { " in all" } else { "" },
                edge_names(design, &edges).join(" + ")
            );
            let is_attached = design.steps.iter().any(|s| {
                matches!(&s.operation, Operation::Attach { what: Attached::Trim { trim, .. }, .. } if trim == name)
            });
            let material = design.material_of(name);
            let is_nonwoven = material.is_some_and(|m| m.construction == Construction::Nonwoven);
            let help = if design.is_strap(name) && is_attached {
                "attach() stitches an end down, but does not close it: give the strap ends = \"closed\", which are folded in and sewn shut"
            } else if design.is_strap(name) {
                "catch the end in a seam, or give the strap ends = \"closed\", which are sewn shut"
            } else if is_nonwoven {
                "add the edge to a seam. Batting that is only laid in, and felt, stay as they are cut: finish([...], \"raw\", allowance = 0 * mm)"
            } else {
                "add the edge to a seam, or give it a hem() or finish()"
            };
            found.push(
                Diagnostic::error(Code::UnfinishedEdge, message)
                    .with_help(help)
                    .at(at.clone()),
            );
        }
        for edge in edge_names(design, &unused) {
            let message = format!(
                "{edge} has a finish, but all of it is in seams, so nothing is cut for the finish"
            );
            found.push(
                Diagnostic::error(Code::UnusedFinish, message)
                    .with_help("drop the finish, or leave a part() of the edge out of the seams")
                    .at(at.clone()),
            );
        }
    }
    let runs: Vec<_> = design
        .seams
        .iter()
        .flat_map(|(name, seam)| {
            seam.layers
                .iter()
                .flat_map(move |l| l.runs.iter().map(move |r| (name, r)))
        })
        .collect();
    for (i, (seam_a, a)) in runs.iter().enumerate() {
        for (seam_b, b) in &runs[i + 1..] {
            let same_edge = a.piece == b.piece && a.edge == b.edge;
            if same_edge && a.start.max(b.start) + 1e-6 < a.end.min(b.end) {
                let message = format!(
                    "{} is used by seam \"{seam_a}\" and again by seam \"{seam_b}\"",
                    known_place(design, &a.piece, &a.edge, 0.0).0
                );
                found.push(
                    Diagnostic::warning(Code::EdgeUsedTwice, message)
                        .with_help("if one line of stitching holds all the layers, make them layers of one seam")
                        .at(design.source(Kind::Seam, seam_b)),
                );
            }
        }
    }
    found
}

fn allowances(design: &Design, patterns: &[Pattern]) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for pattern in patterns {
        if let Some(p) = self_crossing(&pattern.cut_line) {
            let message = format!(
                "the allowances of \"{}\" run into each other near ({:.1} mm, {:.1} mm)",
                pattern.name, p.x, p.y
            );
            found.push(
                Diagnostic::error(Code::AllowanceOverlap, message)
                    .with_help("narrow the allowance there, or open the angle between the edges")
                    .at(design.source(Kind::Piece, &pattern.name)),
            );
        } else {
            found.extend(deep_clips(design, pattern));
        }
    }
    found
}

/// Inner corners so narrow that the allowances of their two sides lie on each other for a long way.
fn deep_clips(design: &Design, pattern: &Pattern) -> Vec<Diagnostic> {
    /// The allowances cross this far from a corner of 45 degrees, and a little further on curves.
    const DEEP: f64 = 4.0;
    let piece = pattern.cuts[0]
        .pieces
        .iter()
        .chain(&pattern.cuts[0].turned)
        .next();
    let Some((piece, panel)) = piece.and_then(|p| Some((p, design.panel_of(p)?))) else {
        return Vec::new();
    };
    let covers = panel
        .outline
        .iter()
        .flat_map(|e| edge_covers(design, piece, e));
    let widest = covers.map(|c| c.2.width_mm()).fold(0.0, f64::max);
    let closed: Vec<Point> = pattern
        .cut_line
        .iter()
        .chain(pattern.cut_line.first())
        .copied()
        .collect();
    // The tip of a dart lies inside the piece.
    let legs = panel.darts.values().flat_map(|dart| &dart.legs);
    let tips: BTreeSet<&String> = legs
        .flat_map(|leg| [&panel.edges[leg].from, &panel.edges[leg].to])
        .collect();
    let inner = corner_angles(panel).into_iter();
    let inner = inner.filter(|(at, angle)| *angle > 180.0 + SMOOTH_DEG && !tips.contains(at));
    let deep = inner.filter_map(|(corner, _)| {
        let depth = distance_to(&closed, panel.points[&corner]);
        (widest > 0.0 && depth > DEEP * widest).then(|| {
            let message = format!(
                "the allowances beside corner \"{corner}\" of \"{piece}\" lie on each other, so it is cut only up to {depth:.0} mm from the corner"
            );
            Diagnostic::note(Code::AllowanceOverlap, message)
                .with_help("after sewing, cut between the two lines of stitches up to the corner. A wider angle or a narrower allowance leaves more fabric beside the seam")
                .at(design.source(Kind::Piece, piece))
        })
    });
    deep.collect()
}

/// Pieces that are narrower than their own seam allowance, as with millimeters for centimeters.
fn narrow_pieces(design: &Design) -> Vec<Diagnostic> {
    const WIDE_MM: f64 = 25.0;
    const MUCH: f64 = 1.5;
    let bodies = design
        .pieces
        .iter()
        .filter(|(name, _)| !design.is_strap(name));
    let narrow = |(name, piece): (&String, &Piece)| {
        let panel = design.panels.get(&piece.panel)?;
        let (low, high) = bounds(&sewing_line(panel));
        let width = (high.x - low.x).min(high.y - low.y);
        let covers = panel
            .outline
            .iter()
            .flat_map(|e| edge_covers(design, name, e));
        let allowance = covers.map(|c| c.2.width_mm()).fold(0.0, f64::max);
        let is_tiny = width < allowance && width < 10.0;
        // A narrow band is often mostly allowance, but not one of several centimeters.
        let is_wide = allowance > WIDE_MM && allowance > MUCH * width;
        (is_tiny || is_wide).then(|| {
            let message = format!(
                "piece \"{name}\" is only {width:.1} mm wide between its sewing lines, and has {allowance:.0} mm of allowance"
            );
            let help = if is_tiny {
                "check the units of its sizes"
            } else {
                "check the units of the allowance. 10 mm is usual"
            };
            Diagnostic::warning(Code::TooSmall, message)
                .with_help(help)
                .at(design.source(Kind::Piece, name))
        })
    };
    bodies.filter_map(narrow).collect()
}

/// Corners that run out to nothing, where a curve leaves the edge beside it in the same direction.
fn needles(design: &Design) -> Vec<Diagnostic> {
    const LEAST_DEG: f64 = 4.0;
    let mut found = Vec::new();
    for (name, piece) in &design.pieces {
        let corners = design.panel_of(name).map_or_default(corner_angles);
        for (point, angle) in corners.into_iter().filter(|(_, angle)| *angle < LEAST_DEG) {
            let message = format!(
                "\"{name}\" runs out to a tip of {angle:.0} degrees at \"{point}\", which cannot be cut or sewn"
            );
            found.push(
                Diagnostic::warning(Code::TooSmall, message)
                    .with_help("let the curve leave the corner at an angle: leave = \"square\", or another direction")
                    .at(design.source(Kind::Panel, &piece.panel)),
            );
        }
    }
    found
}

/// Marks that disappear in a seam, or that are not on the piece at all.
fn marks_outside(design: &Design) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for (name, panel) in &design.panels {
        for (mark, points) in &panel.marks {
            let by = reach_outside(panel, points);
            if by > LENGTH_TOLERANCE_MM {
                let message = format!(
                    "mark \"{mark}\" of panel \"{name}\" lies {by:.0} mm outside its sewing line"
                );
                let at = design.source(Kind::Panel, name);
                found.push(Diagnostic::error(Code::MarkOutside, message).at(at));
            }
        }
    }
    found
}

fn fabric_width(design: &Design, patterns: &[Pattern]) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for pattern in patterns {
        let needed = pattern.size_mm().0;
        for cut in &pattern.cuts {
            let Some(width) = design.materials[&cut.material].usable_width_mm else {
                if seen.insert(&cut.material) {
                    let message = format!(
                        "the width of \"{}\" is not known, so nothing checks that the pieces fit across it",
                        cut.material
                    );
                    let at = design.source(Kind::Material, &cut.material);
                    let unknown = Diagnostic::warning(Code::UnknownProperty, message);
                    found.push(unknown.with_help("give the material a usable_width").at(at));
                }
                continue;
            };
            if needed > width {
                let names: Vec<String> = cut
                    .pieces
                    .iter()
                    .chain(&cut.turned)
                    .map(|p| format!("\"{p}\""))
                    .collect();
                let verb = if names.len() > 1 { "are" } else { "is" };
                let message = format!(
                    "{} {verb} {needed:.0} mm across the grain, but \"{}\" is {width:.0} mm wide",
                    names.join(" and "),
                    cut.material
                );
                let first = cut
                    .pieces
                    .iter()
                    .chain(&cut.turned)
                    .next()
                    .expect("a cut has a piece");
                found.push(
                    Diagnostic::error(Code::WiderThanFabric, message)
                        .with_help("split the panel with a seam, or draw it turned so that its long side runs along y")
                        .at(design.source(Kind::Piece, first)),
                );
            }
        }
    }
    found
}

fn unmet(design: &Design, requirement: &Requirement) -> Option<Diagnostic> {
    if requirement.is_met() {
        return None;
    }
    let relation = match requirement.relation {
        Relation::Equals => "",
        Relation::AtLeast => "at least ",
        Relation::AtMost => "at most ",
    };
    let message = format!(
        "\"{}\" is {}, but has to be {relation}{}",
        requirement.name, requirement.actual, requirement.target
    );
    Some(
        Diagnostic::error(Code::UnmetRequirement, message)
            .at(design.source(Kind::Requirement, &requirement.name)),
    )
}
