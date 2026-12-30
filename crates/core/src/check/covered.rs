//! Stitching that goes over a pocket or a flap that is on the piece already, and holds it down.

use kurbo::{Point, Vec2};

use crate::check::trims::tape_edges;
use crate::geometry::outline::{EdgeShape, contains, distance_to};
use crate::geometry::path::edge_names;
use crate::pattern::laid_on;
use crate::{Attached, Code, Design, Diagnostic, EdgeName, Kind, Operation};

/// A pocket or a flap, as it lies on the piece below.
struct Patch<'a> {
    name: &'a str,
    outline: Vec<Point>,
    /// The edges that are stitched down.
    sewn: Vec<Vec<Point>>,
    /// The edges that stay open, such as a mouth.
    free: Vec<EdgeName>,
}

fn patch<'a>(design: &'a Design, operation: &'a Operation) -> Option<(&'a str, Patch<'a>)> {
    let Operation::SewOn {
        piece,
        onto,
        at,
        edges,
    } = operation
    else {
        return None;
    };
    let panel = design.panel_of(piece)?;
    let place = laid_on(design, piece, onto, *at);
    let of = |edge: &String| {
        let shape = EdgeShape::new(panel, panel.edges.get(edge)?)?;
        Some(shape.points.into_iter().map(&place).collect::<Vec<Point>>())
    };
    let is_sewn = |edge: &&String| edges.iter().any(|e| e.edge == **edge);
    let (sewn, free): (Vec<&String>, Vec<&String>) = panel.outline.iter().partition(is_sewn);
    // The inside of a dart or a pleat is no edge.
    let free = free.into_iter().filter(|edge| {
        let mut darts = panel.darts.values();
        !darts.any(|dart| dart.legs.contains(edge))
    });
    let free = free.map(|edge| EdgeName {
        piece: piece.clone(),
        edge: edge.clone(),
    });
    let patch = Patch {
        name: piece,
        outline: panel.outline.iter().filter_map(of).flatten().collect(),
        sewn: sewn.into_iter().filter_map(of).collect(),
        free: free.collect(),
    };
    Some((onto, patch))
}

/// How much of a line lies on a patch, and not just along the edges that are stitched down anyway.
fn on_patch_mm(patch: &Patch, line: &[Point], beside_mm: f64) -> f64 {
    const STEP_MM: f64 = 2.0;
    let mut long = 0.0;
    for pair in line.windows(2) {
        let way: Vec2 = pair[1] - pair[0];
        let steps = (way.hypot() / STEP_MM).ceil().max(1.0);
        let mut k = 0.5;
        while k < steps {
            let place = pair[0] + way * (k / steps);
            let is_beside = patch
                .sewn
                .iter()
                .any(|edge| distance_to(edge, place) < beside_mm);
            if !is_beside && contains(&patch.outline, place) {
                long += way.hypot() / steps;
            }
            k += 1.0;
        }
    }
    long
}

pub(super) fn check(design: &Design) -> Vec<Diagnostic> {
    /// Less is where the ends of two lines of stitching meet.
    const LEAST_MM: f64 = 10.0;
    /// A line right beside the edge of a pocket goes along its own stitching.
    const BESIDE_MM: f64 = 4.0;
    let mut found = Vec::new();
    let mut patches: Vec<(&str, Patch)> = Vec::new();
    for (i, step) in design.steps.iter().enumerate() {
        let own = patch(design, &step.operation);
        let (what, onto, lines, beside_mm) = match (&step.operation, &own) {
            (_, Some((onto, own))) => (own.name.to_owned(), *onto, own.sewn.clone(), BESIDE_MM),
            (
                Operation::Attach {
                    what: Attached::Trim { trim, .. },
                    piece,
                    mark,
                },
                _,
            ) => {
                let line = design.panel_of(piece).and_then(|p| p.marks.get(mark));
                let width = design.trims.get(trim).map_or(0.0, |t| t.width_mm);
                let Some(line) = line.filter(|line| line.len() > 1) else {
                    continue;
                };
                // A webbing often covers the side of a pocket.
                (
                    trim.clone(),
                    piece.as_str(),
                    sides(line, width),
                    BESIDE_MM + width,
                )
            }
            _ => continue,
        };
        let below = patches
            .iter()
            .filter(|(other, patch)| *other == onto && !patch.free.is_empty());
        for (_, below) in below {
            let long: f64 = lines
                .iter()
                .map(|line| on_patch_mm(below, line, beside_mm))
                .sum();
            // The note of a pocket can come from the block that makes it.
            let is_meant = own.is_none() && step.note.is_some();
            if long < LEAST_MM || is_meant {
                continue;
            }
            let free = edge_names(design, &below.free).join(" + ");
            let message = format!(
                "the stitching of \"{what}\" goes over \"{}\" for {long:.0} mm and holds it down, although {free} is to stay open",
                below.name
            );
            let mut help = format!(
                "move one of the two, or put \"{what}\" on first, so that \"{}\" covers it",
                below.name
            );
            if own.is_none() {
                help += ". If it is meant like this, say so in the note";
            }
            found.push(
                Diagnostic::warning(Code::TrimPlace, message)
                    .with_help(help)
                    .at(design.source(Kind::Step, &i.to_string())),
            );
        }
        patches.extend(own);
    }
    found
}

/// The two rows of stitching along a tape.
fn sides(line: &[Point], width_mm: f64) -> Vec<Vec<Point>> {
    let corners = tape_edges(line, width_mm);
    let side = |k: usize| corners.iter().skip(k).step_by(2).copied().collect();
    vec![side(0), side(1)]
}
