//! Everything that can be said about a design without sewing it.

use std::collections::BTreeSet;

use kurbo::{BezPath, ParamCurveNearest, Point, Shape};
use seamwright_model::{Code, Design, Diagnostic, Kind, Relation, Requirement};

use crate::cut::{CutPattern, cut_patterns, edge_widths, layer_length, used_materials};
use crate::meet;
use crate::order;
use crate::outline::{EdgeShape, self_crossing, sewing_line, signed_area};

/// Lengths that differ by less than this are equal. It is finer than anyone cuts.
const LENGTH_TOLERANCE_MM: f64 = 0.5;

/// Runs every check. A design with structure errors gets only those, because the other checks
/// need names that resolve and outlines that close.
#[must_use]
pub fn check(design: &Design) -> Vec<Diagnostic> {
    let mut found = design.structure_errors();
    if found.is_empty() {
        found = outlines(design);
    }
    if !found.is_empty() {
        return found;
    }
    let patterns = cut_patterns(design);
    found.extend(seam_lengths(design));
    found.extend(meet::check(design));
    found.extend(edge_cover(design));
    found.extend(marks_outside(design, &patterns));
    found.extend(allowances(design, &patterns));
    found.extend(fabric_width(design, &patterns));
    found.extend(order::check(design));
    found.extend(design.requirements.iter().filter_map(|r| unmet(design, r)));
    found
}

fn outlines(design: &Design) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for (name, panel) in &design.panels {
        let at = design.source(Kind::Panel, name);
        let line = sewing_line(panel);
        if let Some(p) = self_crossing(&line) {
            let message = format!(
                "panel \"{name}\" crosses its own outline near ({:.1} mm, {:.1} mm)",
                p.x, p.y
            );
            found.push(Diagnostic::error(Code::CrossedOutline, message).at(at));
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

fn seam_lengths(design: &Design) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for (name, seam) in &design.seams {
        let first = layer_length(design, &seam.layers[0]);
        for (i, layer) in seam.layers.iter().enumerate().skip(1) {
            let actual = layer_length(design, layer);
            let wanted = first * layer.ease_ratio;
            if (actual - wanted).abs() <= LENGTH_TOLERANCE_MM {
                continue;
            }
            let edges: Vec<_> = layer
                .runs
                .iter()
                .map(|r| format!("{}.{}", r.piece, r.edge))
                .collect();
            let message = format!(
                "seam \"{name}\": layer {} ({}) is {actual:.1} mm, but layer 1 is {first:.1} mm and calls for {wanted:.1} mm",
                i + 1,
                edges.join(" + "),
            );
            let help = format!(
                "change a panel by {:.1} mm, or give the layer ease = {:.1} * pct if the difference is meant to be eased in",
                (actual - wanted).abs(),
                (actual / first - 1.0) * 100.0
            );
            found.push(
                Diagnostic::error(Code::SeamLength, message)
                    .with_help(help)
                    .at(design.source(Kind::Seam, name)),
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
        for edge in &panel.outline {
            let Some(shape) = EdgeShape::new(panel, &panel.edges[edge]) else {
                continue;
            };
            let bare: f64 = edge_widths(design, name, edge)
                .iter()
                .filter(|(_, _, width)| width.is_none())
                .map(|(start, end, _)| (end - start) * shape.length_mm)
                .sum();
            if bare > LENGTH_TOLERANCE_MM {
                let message = format!(
                    "{bare:.1} mm of {name}.{edge} is in no seam and has no finish, so its allowance is not known"
                );
                found.push(
                    Diagnostic::error(Code::UnfinishedEdge, message)
                        .with_help("add the edge to a seam, or give it a hem() or finish()")
                        .at(design.source(Kind::Piece, name)),
                );
            }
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
            let (needed, _) = pattern.size_mm();
            if needed > width.value {
                let piece = &pattern.pieces[0];
                let message = format!(
                    "piece \"{piece}\" is {needed:.0} mm across the grain, but \"{name}\" is {:.0} mm wide",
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
