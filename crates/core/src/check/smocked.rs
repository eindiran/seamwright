//! What smocking does to its piece: it has to lie on it, and the edges beside it get shorter.

use kurbo::{Point, Rect};

use crate::geometry::outline::reach_outside;
use crate::geometry::path::{edge_names, paths};
use crate::{Code, Design, Diagnostic, EdgeName, Kind, Operation};

pub(super) fn check(design: &Design) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for (i, step) in design.steps.iter().enumerate() {
        let Operation::Smock {
            piece,
            lines,
            flat_mm,
            finished_mm,
        } = &step.operation
        else {
            continue;
        };
        let Some(panel) = design.panel_of(piece) else {
            continue;
        };
        let at = design.source(Kind::Step, &i.to_string());
        let places: Vec<Point> = lines.iter().flatten().copied().collect();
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
        let taken = [0, 1].map(|i| flat_mm[i] - finished_mm[i]);
        found.extend(too_long(design, piece, &places, taken).map(|d| d.at(at)));
    }
    found
}

/// The edge of a smocked piece that a seam takes for longer than the smocking leaves it.
fn too_long(design: &Design, piece: &str, places: &[Point], taken: [f64; 2]) -> Option<Diagnostic> {
    /// Of what is taken up. Over a wider margin than this, the folds run out before they come to the edge.
    const MARGIN: f64 = 0.5;
    /// Folds can be pushed together or pulled apart by so much, as a share of the edge.
    const GIVES: f64 = 0.1;
    let area = Rect::from_points(*places.first()?, *places.first()?);
    let area = places.iter().fold(area, |area, p| area.union_pt(*p));
    let mut of_seams = Vec::new();
    for (name, seam) in &design.seams {
        for (path, layer) in paths(design, seam).into_iter().zip(&seam.layers) {
            let is_alone = layer.runs.len() == 1;
            let legs = path.legs.into_iter().filter(|leg| leg.run.piece == piece);
            of_seams.extend(legs.map(|leg| (name, leg, layer.ease_ratio, is_alone)));
        }
    }
    let mut worst: Option<(f64, Diagnostic)> = None;
    for (name, leg, ease, is_alone) in of_seams {
        let line = leg.shape.between(
            leg.run.start.min(leg.run.end),
            leg.run.end.max(leg.run.start),
        );
        let (Some(from), Some(to)) = (line.first(), line.last()) else {
            continue;
        };
        let along = *to - *from;
        // An edge that goes across gets shorter with the width, and one that goes up with the height.
        let axis = usize::from(along.y.abs() > along.x.abs());
        let middle = from.midpoint(*to);
        let margin = if axis == 0 {
            (area.y0 - middle.y).max(middle.y - area.y1)
        } else {
            (area.x0 - middle.x).max(middle.x - area.x1)
        };
        if margin > MARGIN * taken[axis] {
            continue;
        }
        let long = leg.shape.length_mm * (leg.run.end - leg.run.start).abs();
        let (left, wanted) = (long - taken[axis], long / ease);
        let over = wanted - left;
        if over <= GIVES * long || worst.as_ref().is_some_and(|(most, _)| over <= *most) {
            continue;
        }
        let edge = EdgeName {
            piece: piece.to_owned(),
            edge: leg.run.edge.clone(),
        };
        let edge = edge_names(design, &[edge]).join("");
        let message = format!(
            "the smocking takes up {:.0} mm of {edge}, which leaves {left:.0} mm, but seam \"{name}\" needs {wanted:.0} mm there",
            taken[axis]
        );
        let percent = 100.0 * taken[axis] / wanted;
        let apart = if is_alone {
            ""
        } else {
            "sew it in a seam of its own, "
        };
        let help = format!(
            "draw \"{piece}\" {:.0} mm longer along this edge, {apart}and give its layer ease = {percent:.0} * pct, after the layer that it is sewn to",
            wanted - left
        );
        worst = Some((
            over,
            Diagnostic::warning(Code::SeamLength, message).with_help(help),
        ));
    }
    worst.map(|(_, found)| found)
}
