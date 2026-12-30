//! What smocking does to its piece: it has to lie on it, and the edges beside it get shorter.

use kurbo::Point;

use crate::geometry::outline::reach_outside;
use crate::geometry::path::{edge_names, paths};
use crate::geometry::smocked::taken_up_mm;
use crate::{Code, Design, Diagnostic, EdgeName, Kind};

pub(super) fn check(design: &Design) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for (i, smocking) in design.smocked.iter().enumerate() {
        let (piece, flat_mm) = (&smocking.piece, smocking.flat_mm);
        let Some(panel) = design.panel_of(piece) else {
            continue;
        };
        let at = design.source(Kind::Smocking, &i.to_string());
        let places: Vec<Point> = smocking.lines.iter().flatten().copied().collect();
        let by = reach_outside(panel, &places);
        if by > 0.5 {
            let message = format!(
                "the smocking on \"{piece}\" is {:.0} x {:.0} mm before it is drawn together, and reaches {by:.0} mm beyond the edge",
                flat_mm[0], flat_mm[1]
            );
            let help = "take a finer grid or fewer repeats, or make the piece larger";
            found.push(
                Diagnostic::warning(Code::TrimPlace, message)
                    .with_help(help)
                    .at(at),
            );
            continue;
        }
        found.extend(too_long(design, piece).map(|d| d.at(at)));
    }
    found
}

/// The edge of a smocked piece that a seam takes for longer than the smocking leaves it.
fn too_long(design: &Design, piece: &str) -> Option<Diagnostic> {
    /// Folds can be pushed together or pulled apart by so much, as a share of the edge.
    const GIVES: f64 = 0.1;
    let mut worst: Option<(f64, Diagnostic)> = None;
    for (name, seam) in &design.seams {
        for (path, layer) in paths(design, seam).into_iter().zip(&seam.layers) {
            for leg in path.legs.iter().filter(|leg| leg.run.piece == piece) {
                let taken = taken_up_mm(design, leg.run);
                let long = leg.shape.length_mm * (leg.run.end - leg.run.start).abs();
                let (left, wanted) = (long - taken, long / layer.ease_ratio);
                let over = wanted - left;
                let is_less = worst.as_ref().is_some_and(|(most, _)| over <= *most);
                if taken < 1e-6 || over <= GIVES * long || is_less {
                    continue;
                }
                let edge = EdgeName {
                    piece: piece.to_owned(),
                    edge: leg.run.edge.clone(),
                };
                let edge = edge_names(design, &[edge]).join("");
                let message = format!(
                    "the smocking takes up {taken:.0} mm of {edge}, which leaves {left:.0} mm, but seam \"{name}\" needs {wanted:.0} mm there"
                );
                let apart = if layer.runs.len() == 1 {
                    ""
                } else {
                    "sew it in a seam of its own, "
                };
                let help = format!(
                    "draw \"{piece}\" {over:.0} mm longer along this edge, {apart}and give its layer ease = {:.0} * pct, after the layer that it is sewn to",
                    100.0 * taken / wanted
                );
                let found = Diagnostic::warning(Code::SeamLength, message).with_help(help);
                worst = Some((over, found));
            }
        }
    }
    worst.map(|(_, found)| found)
}
