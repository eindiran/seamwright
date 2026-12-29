//! Whether the allowance of a hem can be folded over: on a curve it has to stretch or to bunch up, and
//! in a corner that points into the piece it is too short.

use std::collections::BTreeSet;

use kurbo::Vec2;

use crate::geometry::outline::{EdgeShape, SMOOTH_DEG, corner_angles};
use crate::geometry::path::known_place;
use crate::sewability::{Ease, Found};
use crate::{Design, EdgeName, Finish};

/// How much a piece stretches in a direction, 0 when it is not known. Panels are drawn with the warp
/// upward.
pub(crate) fn stretch_along(design: &Design, piece: &str, along: Vec2) -> f64 {
    let stretch = design.material_of(piece).and_then(|m| m.stretch);
    stretch.map_or(0.0, |s| {
        s.warp * along.y * along.y + s.weft * along.x * along.x
    })
}

/// Folded over, the allowance of a curved hem has to stretch or to bunch up.
pub(crate) fn on_curve(design: &Design, edge: &EdgeName) -> Option<Found> {
    /// Presses flat by itself. Up to twice as much can be eased in, or stretched on the bias.
    const FLAT: f64 = 0.05;
    const EASED: f64 = 0.14;
    let Some(Finish::Hem { depth_mm, .. }) = design.pieces[&edge.piece].finishes.get(&edge.edge)
    else {
        return None;
    };
    let panel = design.panel_of(&edge.piece)?;
    let shape = EdgeShape::new(panel, panel.edges.get(&edge.edge)?)?;
    // Curvature over about a hand's width, with its sign: positive bulges outward.
    let window = (60.0 / shape.length_mm).min(1.0);
    let bend = |from: f64| {
        let (a, b) = (shape.at(from).1, shape.at(from + window).1);
        a.cross(b).atan2(a.dot(b)) / (window * shape.length_mm)
    };
    let at = |i: u32| {
        let from = (1.0 - window) * f64::from(i) / 20.0;
        // The cut edge lies one depth outside the fold, and one depth inside it once folded.
        let change = 2.0 * bend(from) * depth_mm;
        let give = stretch_along(design, &edge.piece, shape.at(from + window / 2.0).1);
        // What stretches is also eased in.
        ((change.abs() - give).max(0.0), change)
    };
    let places = (0..=20).map(at);
    let (needed, change) = places.max_by(|a, b| a.0.total_cmp(&b.0))?;
    if needed <= FLAT {
        return None;
    }
    let does = if change < 0.0 { "stretch" } else { "bunch up" };
    let reason = format!(
        "{} curves {}, so its hem of {depth_mm:.0} mm has to {does} by {:.0} percent",
        known_place(design, &edge.piece, &edge.edge, 0.0).0,
        if change < 0.0 { "inward" } else { "outward" },
        needed * 100.0
    );
    let narrow = depth_mm * FLAT / needed;
    let instead = if narrow >= 5.0 {
        format!("make the hem {narrow:.0} mm deep or less, or bind or face the edge")
    } else {
        "bind or face the edge".to_owned()
    };
    let ease = if needed > EASED {
        Ease::Impossible
    } else {
        Ease::Difficult
    };
    Some((ease, reason, Some(instead)))
}

/// A hem cannot be folded over at a corner that points into the piece, such as a V-neck.
pub(crate) fn in_corner(design: &Design, edges: &[EdgeName]) -> Option<Found> {
    let is_hem = |piece: &str, edge: &String| {
        matches!(
            design.pieces[piece].finishes.get(edge),
            Some(Finish::Hem { .. })
        )
    };
    let pieces: BTreeSet<&str> = edges.iter().map(|e| e.piece.as_str()).collect();
    pieces.into_iter().find_map(|piece| {
        let panel = design.panel_of(piece)?;
        let mut inward = corner_angles(panel).into_iter().filter(|(_, a)| *a > 180.0 + SMOOTH_DEG);
        let (corner, angle) = inward.find(|(corner, _)| {
            let mut beside = panel.outline.iter().filter(|e| {
                let edge = &panel.edges[*e];
                edge.from == *corner || edge.to == *corner
            });
            beside.all(|e| is_hem(piece, e))
        })?;
        let reason = format!(
            "the hem goes into the corner {piece}.{corner}, which points inward by {:.0} degrees. The allowance is too short there to be folded",
            angle - 180.0
        );
        Some((Ease::Impossible, reason, Some("face or bind the edge, or round the corner".into())))
    })
}
