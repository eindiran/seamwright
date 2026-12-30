//! Where the halves of a closure lie on their pieces.

use kurbo::{Point, Vec2};

use crate::geometry::outline::unit;
use crate::{Design, EdgeName};

/// The middle between the ends of an edge, and the direction from its first point to its last one.
pub(crate) fn chord(design: &Design, edge: &[EdgeName]) -> Option<(Point, Vec2)> {
    let panel = design.panel_of(&edge.first()?.piece)?;
    let first = panel.edges.get(&edge.first()?.edge)?;
    let last = panel.edges.get(&edge.last()?.edge)?;
    let (from, to) = (
        *panel.points.get(&first.from)?,
        *panel.points.get(&last.to)?,
    );
    Some((from.midpoint(to), unit(to - from)))
}

/// What is printed for a half: its place, or the outline of a tape or a patch, along the edge that it meets.
pub(crate) fn outline(design: &Design, name: &str, half: usize) -> Vec<Point> {
    let closure = &design.closures[name];
    let at = closure.halves[half].at;
    let Some([long, wide]) = closure.size_mm else {
        return vec![at];
    };
    let edge = closure.meet.as_ref().map(|meet| &meet.edges[half]);
    let way = edge
        .and_then(|edge| chord(design, edge))
        .map_or(Vec2::new(1.0, 0.0), |(_, way)| way);
    let (along, across) = (way * long / 2.0, Vec2::new(-way.y, way.x) * wide / 2.0);
    let corners = [
        -along - across,
        along - across,
        along + across,
        -along + across,
        -along - across,
    ];
    corners.map(|by| at + by).to_vec()
}

/// All that is printed on a piece for closures.
pub(crate) fn on_piece(design: &Design, piece: &str) -> Vec<(String, Vec<Point>)> {
    let halves = design
        .closures
        .keys()
        .flat_map(|name| [(name, 0), (name, 1)]);
    let own = halves.filter(|(name, half)| design.closures[*name].halves[*half].piece == piece);
    own.map(|(name, half)| (name.clone(), outline(design, name, half)))
        .collect()
}
