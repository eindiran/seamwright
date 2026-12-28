//! Fabric with a pile or a print that has an up, and pieces of it that are sewn upside down.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::Vec2;
use seamwright_model::{Code, Design, Diagnostic, Kind};

use crate::path::{Path, paths};

/// Two pieces that are joined along their lengthwise grain, one with its top at the bottom of the other.
/// Joined across the grain, the way up depends on how the work is folded there.
pub(crate) fn upside_down(design: &Design) -> Vec<Diagnostic> {
    const PLACES: u32 = 20;
    /// How upright an edge has to be, as the cosine of its angle to the grain.
    const UPRIGHT: f64 = 0.9;
    let is_one_way = |piece: &str| {
        let material = design.panel_of(piece).map(|p| &p.material);
        let material = material.and_then(|m| design.materials.get(m));
        !design.is_strap(piece) && material.is_some_and(|m| m.one_way)
    };
    let mut same: BTreeSet<[&str; 2]> = BTreeSet::new();
    let mut opposite: BTreeMap<[&str; 2], &str> = BTreeMap::new();
    for (name, seam) in &design.seams {
        if seam.kind.is_within_piece() {
            continue;
        }
        let paths = paths(design, seam);
        for i in 0..PLACES {
            let at = (f64::from(i) + 0.5) / f64::from(PLACES);
            let ways = paths.iter().filter_map(|path| {
                let (piece, way) = way(path, at)?;
                (is_one_way(piece) && way.y.abs() > UPRIGHT).then_some((piece, way.y > 0.0))
            });
            let ways: Vec<(&str, bool)> = ways.collect();
            for (k, (a, up)) in ways.iter().enumerate() {
                for (b, other) in ways[k + 1..].iter().filter(|(b, _)| b != a) {
                    let pair = [*a.min(b), *a.max(b)];
                    if up == other {
                        same.insert(pair);
                    } else {
                        opposite.entry(pair).or_insert(name);
                    }
                }
            }
        }
    }
    // A strip around a cushion runs up on one side and down on the other, which nobody can change.
    let turned = opposite
        .into_iter()
        .filter(|(pair, _)| !same.contains(pair));
    let told = turned.map(|([a, b], seam)| {
        let message = format!(
            "\"{a}\" and \"{b}\" are of a one-way fabric, and seam \"{seam}\" joins them with the top of one at the bottom of the other, so their pile or print runs opposite ways"
        );
        Diagnostic::warning(Code::CornersApart, message)
            .with_help(format!(
                "sew \"{b}\" in the other way up. When that is meant, leave out one_way and lay the pieces out by hand"
            ))
            .at(design.source(Kind::Piece, b))
    });
    told.collect()
}

/// The piece at a place of a layer, and the direction in which the seam goes on there.
fn way<'a>(path: &Path<'a>, at: f64) -> Option<(&'a str, Vec2)> {
    const STEP: f64 = 0.005;
    let leg = path.leg_at(at)?;
    let point = |at: f64| leg.shape.at(leg.on_edge(at)).0;
    let along = point(at + STEP) - point(at - STEP);
    let length = along.hypot();
    (length > 0.0).then(|| (leg.run.piece.as_str(), along / length))
}
