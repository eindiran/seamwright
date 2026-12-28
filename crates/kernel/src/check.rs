//! Everything that can be said about a design without sewing it.

use std::collections::BTreeSet;

use kurbo::{BezPath, ParamCurveNearest, Point, Shape, Vec2};
use seamwright_model::{
    Attached, Code, Construction, Design, Diagnostic, EdgeName, Kind, Operation, Panel, Piece,
    Relation, Requirement, SeamKind,
};

use crate::cut::{
    Cover, CutPattern, bounds, cut_patterns, edge_covers, own_patterns, patches, used_materials,
};
use crate::meet;
use crate::nap::upside_down;
use crate::order;
use crate::outline::{EdgeShape, self_crossing, sewing_line, signed_area};
use crate::path::{LayerLength, edge_names, layer_lengths, pleats_across, run_names};
use crate::toy::toy;
use crate::trims::{self, strap_on_line};

/// Lengths that differ by less than this are equal. It is finer than anyone cuts.
pub(crate) const LENGTH_TOLERANCE_MM: f64 = 0.5;

/// A seam with less allowance than this does not hold.
const NARROW_MM: f64 = 4.0;
/// With less than this, the two rows of a French or a flat-felled seam do not both fit.
const NARROW_DOUBLE_MM: f64 = 9.0;

/// Runs every check. A design with structure errors gets only those, because the other checks
/// need names that resolve and outlines that close.
#[must_use]
pub fn check(design: &Design) -> Vec<Diagnostic> {
    let mut found = design.structure_errors();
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
    let patterns = cut_patterns(design);
    found.extend(seam_lengths(design));
    found.extend(meet::check(design));
    found.extend(edge_cover(design));
    found.extend(trims::check(design));
    found.extend(narrow_pieces(design));
    found.extend(marks_outside(design, &own_patterns(design)));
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
        found.extend(order::check(design));
    }
    found.extend(patches_outside(design));
    found.extend(toy(design));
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
            let message = format!(
                "seam \"{name}\": layer {} ({}) is {actual_mm:.1} mm, but layer 1 is {first_mm:.1} mm and calls for {wanted_mm:.1} mm",
                layer + 1,
                run_names(design, runs).join(" + "),
            );
            let pleats = [0, layer].map(|i| pleats_across(design, seam, i));
            let help = if pleats[0] == pleats[1] {
                format!(
                    "change a panel by {:.1} mm, or give the layer ease = {:.1} * pct if the difference is meant to be eased in",
                    (actual_mm - wanted_mm).abs(),
                    (actual_mm / first_mm - 1.0) * 100.0
                )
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
        let has_none = !matches!(
            seam.kind,
            SeamKind::Bound | SeamKind::Dart | SeamKind::Pleat
        );
        if has_none && seam.layers.iter().any(|l| l.allowance_mm <= 0.0) {
            let message = format!(
                "seam \"{name}\" has a layer without allowance, so it is sewn right at the cut edge"
            );
            found.push(
                Diagnostic::warning(Code::NoAllowance, message)
                    .with_help("give the layer an allowance. For a dart, give the panel a dart() instead of a cut-out wedge")
                    .at(at),
            );
        } else if let Some(narrow) = seam.layers.iter().map(|l| l.allowance_mm).reduce(f64::min)
            && has_none
            && let is_double = matches!(seam.kind, SeamKind::French | SeamKind::FlatFelled)
            && narrow
                < if is_double {
                    NARROW_DOUBLE_MM
                } else {
                    NARROW_MM
                }
        {
            let (why, help) = if is_double {
                (
                    "too little for the two rows of stitches, one of which encloses the other",
                    "10 to 15 mm in all is usual",
                )
            } else {
                (
                    "which slips out of the stitches",
                    "5 mm is narrow, and 10 mm is usual. After sewing it can be trimmed",
                )
            };
            let message = format!("seam \"{name}\" has an allowance of only {narrow:.1} mm, {why}");
            found.push(
                Diagnostic::warning(Code::NoAllowance, message)
                    .with_help(help)
                    .at(at),
            );
        }
    }
    found
}

/// Every part of every edge is in one seam or has a finish.
fn edge_cover(design: &Design) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for (name, piece) in &design.pieces {
        let Some(panel) = design.panels.get(&piece.panel) else {
            continue;
        };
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
            if piece.finishes.contains_key(edge) && !is_used {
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
            let material = design.materials.get(&panel.material);
            let is_nonwoven = material.is_some_and(|m| m.construction == Construction::Nonwoven);
            let help = if design.is_strap(name) && is_attached {
                "attach() stitches an end down, but does not close it: give the strap ends = \"square\", which are folded in and sewn shut"
            } else if design.is_strap(name) {
                "catch the end in a seam, or give the strap ends = \"square\", which are sewn shut"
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
                    "{}.{} is used by seam \"{seam_a}\" and again by seam \"{seam_b}\"",
                    a.piece, a.edge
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

fn allowances(design: &Design, patterns: &[CutPattern]) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for pattern in patterns {
        if let Some(p) = self_crossing(&pattern.cut_line) {
            let message = format!(
                "the allowances of piece \"{}\" run into each other near ({:.1} mm, {:.1} mm)",
                pattern.pieces[0], p.x, p.y
            );
            found.push(
                Diagnostic::error(Code::AllowanceOverlap, message)
                    .with_help("narrow the allowance there, or open the angle between the edges")
                    .at(design.source(Kind::Piece, &pattern.pieces[0])),
            );
        }
    }
    found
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

/// How far the farthest of these points lies outside of a panel's sewing line.
pub(crate) fn reach_outside(panel: &Panel, points: &[Point]) -> f64 {
    let outline = sewing_line(panel);
    let mut area = BezPath::new();
    area.move_to(outline[0]);
    outline[1..].iter().for_each(|p| area.line_to(*p));
    area.close_path();
    let over = |p: &Point| {
        if area.contains(*p) {
            return 0.0;
        }
        let sides = area.segments();
        let sides = sides.map(|s| s.nearest(*p, 1e-3).distance_sq.sqrt());
        sides.fold(f64::INFINITY, f64::min)
    };
    points.iter().map(over).fold(0.0, f64::max)
}

/// The two long edges of a tape whose middle lies on a line.
fn tape_edges(line: &[Point], width_mm: f64) -> Vec<Point> {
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
                let line: Vec<Point> = line.iter().map(|p| Point::new(p.x_mm, p.y_mm)).collect();
                let by = reach_outside(panel, &tape_edges(&line, tape.width_mm));
                if by > SLACK_MM {
                    let help = format!(
                        "the middle of it lies on the mark \"{mark}\": move the mark inward by that much, or take a narrower one"
                    );
                    found.push(hangs_over(trim, piece, by, &help));
                }
                let long: f64 = line.windows(2).map(|p| p[0].distance(p[1])).sum();
                if (tape.length_mm - long).abs() > TAPE_MM {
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
    let place = Point::new(place.x_mm, place.y_mm);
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

fn marks_outside(design: &Design, patterns: &[CutPattern]) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for pattern in patterns.iter().filter(|p| seen.insert(&p.panel)) {
        let mut outline = BezPath::new();
        outline.move_to(pattern.cut_line[0]);
        pattern.cut_line[1..]
            .iter()
            .for_each(|p| outline.line_to(*p));
        outline.close_path();
        let mut sewing = BezPath::new();
        sewing.move_to(pattern.sewing_line[0]);
        pattern.sewing_line[1..]
            .iter()
            .for_each(|p| sewing.line_to(*p));
        sewing.close_path();
        // A line may end on the outline, where rounding decides which side it is on.
        let near = |p: &Point| {
            outline
                .segments()
                .any(|s| s.nearest(*p, 1e-3).distance_sq < 0.25)
        };
        for (name, mark) in &pattern.marks {
            if let Some(p) = mark.iter().find(|p| !outline.contains(**p) && !near(p)) {
                let message = format!(
                    "mark \"{name}\" of panel \"{}\" is outside it, at ({:.1} mm, {:.1} mm)",
                    pattern.panel, p.x, p.y
                );
                let at = design.source(Kind::Panel, &pattern.panel);
                found.push(Diagnostic::error(Code::MarkOutside, message).at(at));
                continue;
            }
            let in_allowance = |p: &&Point| {
                let edges = || sewing.segments();
                !sewing.contains(**p) && !edges().any(|s| s.nearest(**p, 1e-3).distance_sq < 0.25)
            };
            if let Some(p) = mark.iter().find(in_allowance) {
                let message = format!(
                    "mark \"{name}\" of panel \"{}\" lies in the seam allowance, at ({:.1} mm, {:.1} mm), so it disappears in a seam",
                    pattern.panel, p.x, p.y
                );
                let at = design.source(Kind::Panel, &pattern.panel);
                found.push(Diagnostic::warning(Code::MarkOutside, message).at(at));
            }
        }
    }
    found
}

fn fabric_width(design: &Design, patterns: &[CutPattern]) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for name in used_materials(design) {
        let Some(width) = &design.materials[name].usable_width_mm else {
            let message = format!(
                "the width of \"{name}\" is not known, so nothing checks that the pieces fit across it"
            );
            found.push(
                Diagnostic::warning(Code::UnknownProperty, message)
                    .with_help("give the material a usable_width")
                    .at(design.source(Kind::Material, name)),
            );
            continue;
        };
        for pattern in patterns.iter().filter(|p| p.material == name) {
            let needed = pattern.fabric_width_mm();
            if needed > width.value {
                let piece = &pattern.pieces[0];
                let (many, verb) = match pattern.pieces.len() {
                    1 => ("piece", "is"),
                    _ => ("pieces", "are"),
                };
                let quoted: Vec<String> =
                    pattern.pieces.iter().map(|p| format!("\"{p}\"")).collect();
                let message = format!(
                    "{many} {} {verb} {needed:.0} mm across the grain, but \"{name}\" is {:.0} mm wide",
                    quoted.join(" and "),
                    width.value
                );
                found.push(
                    Diagnostic::error(Code::WiderThanFabric, message)
                        .with_help("split the panel with a seam, or draw it turned so that its long side runs along y")
                        .at(design.source(Kind::Piece, piece)),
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

/// The parts of an edge that a set of seams leaves open.
pub(crate) fn open_length(design: &Design, piece: &str, edge: &str, sewn: &BTreeSet<&str>) -> f64 {
    let Some(panel) = design.panel_of(piece) else {
        return 0.0;
    };
    let Some(shape) = panel.edges.get(edge).and_then(|e| EdgeShape::new(panel, e)) else {
        return 0.0;
    };
    let mut covered: Vec<(f64, f64)> = design
        .seams
        .iter()
        .filter(|(name, _)| sewn.contains(name.as_str()))
        .flat_map(|(_, seam)| seam.layers.iter().flat_map(|l| &l.runs))
        .filter(|r| r.piece == piece && r.edge == edge)
        .map(|r| (r.start, r.end))
        .collect();
    covered.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut open, mut reached) = (0.0, 0.0_f64);
    for (start, end) in covered {
        open += (start - reached).max(0.0);
        reached = reached.max(end);
    }
    (open + (1.0 - reached).max(0.0)) * shape.length_mm
}
