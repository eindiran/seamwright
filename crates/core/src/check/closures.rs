//! Whether the halves of closures lie on each other when the work is closed.

use kurbo::{Point, Vec2};

use crate::geometry::fastened;
use crate::geometry::outline::reach_outside;
use crate::geometry::path::edge_names;
use crate::{Code, Design, Diagnostic, EdgeName, Half, Kind, Lying};

pub(super) fn check(design: &Design) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for name in design.closures.keys() {
        let at = design.source(Kind::Closure, name);
        let here = over_an_edge(design, name)
            .into_iter()
            .chain(apart(design, name));
        found.extend(here.map(|d| d.at(at.clone())));
    }
    found
}

/// A half that does not lie on its piece.
fn over_an_edge(design: &Design, name: &str) -> Option<Diagnostic> {
    const SLACK_MM: f64 = 0.5;
    let halves = (0..2).filter_map(|i| {
        let piece = &design.closures[name].halves[i].piece;
        let by = reach_outside(design.panel_of(piece)?, &fastened::outline(design, name, i));
        (by > SLACK_MM).then_some((piece, by))
    });
    let (piece, by) = halves.max_by(|a, b| a.1.total_cmp(&b.1))?;
    let message = format!("\"{name}\" reaches {by:.0} mm beyond the edge of \"{piece}\"");
    Some(
        Diagnostic::warning(Code::TrimPlace, message)
            .with_help("move it inward by that much, or take a smaller one"),
    )
}

/// Halves that miss each other when the edges that meet lie in their places.
fn apart(design: &Design, name: &str) -> Option<Diagnostic> {
    /// Fabric gives this much, and a snap still closes.
    const LOOSE_MM: f64 = 2.0;
    /// A tape holds with the rest of its width.
    const SHARE: f64 = 0.25;
    let closure = &design.closures[name];
    let meet = closure.meet.as_ref()?;
    let place = |i: usize| beside(design, &closure.halves[i], &meet.edges[i]);
    let (one, other) = (place(0)?, place(1)?);
    let along = one.x + other.x;
    // How far the second half has to be from its edge.
    let wanted = match meet.lying {
        Lying::Facing { apart_mm } => one.y - apart_mm,
        Lying::Lapped { by_mm } => by_mm - one.y,
    };
    let away = other.y - wanted;
    let loose = closure
        .size_mm
        .map_or([LOOSE_MM; 2], |size| size.map(|mm| mm * SHARE));
    if along.abs() <= loose[0] && away.abs() <= loose[1] {
        return None;
    }
    let units = design.units;
    let edge = |i: usize| edge_names(design, &meet.edges[i]).join(" + ");
    let (along_mm, away_mm) = (along.abs(), away.abs());
    let missed = match (along_mm > loose[0], away_mm > loose[1]) {
        (true, true) => format!(
            "{} apart along the edges that meet, and {} across them",
            units.tell_exact(along_mm),
            units.tell_exact(away_mm)
        ),
        (true, false) => format!(
            "{} apart along the edges that meet",
            units.tell_exact(along_mm)
        ),
        _ => format!("{} apart", units.tell_exact(away_mm)),
    };
    let from_edges = if away_mm > loose[1] {
        format!(
            ": one is {} from {}, and the other one {} from {}",
            units.tell_exact(one.y),
            edge(0),
            units.tell_exact(other.y),
            edge(1),
        )
    } else {
        String::new()
    };
    let message = format!("closed, the halves of \"{name}\" lie {missed}{from_edges}");
    let to = across_from(design, &closure.halves[1], &meet.edges[1], -one.x, wanted);
    let help = if along_mm > loose[0]
        && wanted > 0.0
        && let Some(to) = to
    {
        format!(
            "move the one on \"{}\" to ({}, {}), where the other one lies then, or put both at the middles of the edges",
            closure.halves[1].piece,
            units.tell_exact(to.x),
            units.tell_exact(to.y)
        )
    } else if away.abs() > loose[1] && wanted > 0.0 {
        format!(
            "move the one on \"{}\" to {} from {}",
            closure.halves[1].piece,
            units.tell_exact(wanted),
            edge(1)
        )
    } else if away.abs() > loose[1] {
        format!(
            "the one on \"{}\" does not reach \"{}\" when it is closed",
            closure.halves[0].piece, closure.halves[1].piece
        )
    } else {
        "give both the same place along the edges that meet, such as their middles".to_owned()
    };
    Some(Diagnostic::warning(Code::TrimPlace, message).with_help(help))
}

/// The place on the panel of a half that lies beside an edge as [`beside`] tells it.
fn across_from(
    design: &Design,
    half: &Half,
    edge: &[EdgeName],
    along: f64,
    inward: f64,
) -> Option<Point> {
    let (middle, way) = fastened::chord(design, edge)?;
    let along = if design.pieces[&half.piece].mirrored {
        -along
    } else {
        along
    };
    Some(middle + way * along + Vec2::new(-way.y, way.x) * inward)
}

/// Where a half lies beside an edge: along it from its middle, counterclockwise seen from the right side of the fabric, and
/// away from it into the piece.
fn beside(design: &Design, half: &Half, edge: &[EdgeName]) -> Option<Vec2> {
    let (middle, way) = fastened::chord(design, edge)?;
    let from: Vec2 = half.at - Point::new(middle.x, middle.y);
    let inward = Vec2::new(-way.y, way.x);
    let along = if design.pieces[&half.piece].mirrored {
        -from.dot(way)
    } else {
        from.dot(way)
    };
    Some(Vec2::new(along, from.dot(inward)))
}
