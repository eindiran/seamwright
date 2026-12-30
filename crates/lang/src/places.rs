//! Places that are named by the edge they lie on, in place of a number that an author has to work out.

use anyhow::{Context, anyhow, bail};
use seamwright_core::{Design, EdgeName, EdgeShape, Point, Seam, Vec2, folded, place_on_seam};
use starlark::environment::GlobalsBuilder;
use starlark::starlark_module;
use starlark::values::Value;

use crate::args::{length, place, wrong};
use crate::value::{EdgeRef, Item, ItemValue, Place};

/// A place on an edge, as a share of its length from its first point.
#[derive(Debug, Clone)]
pub(crate) struct Spot {
    pub edge: EdgeRef,
    pub share: f64,
}

impl Spot {
    /// `at` is a length or a share. A negative one counts from the end of the edge.
    pub fn new(edge: &EdgeRef, at: Value<'_>) -> anyhow::Result<Self> {
        let whole = edge.length_mm();
        let share = match place(at, "the place on the edge")? {
            Place::Fraction(share) => share,
            Place::Millimeters(mm) => mm / whole.max(1e-9),
        };
        let share = if share < 0.0 { 1.0 + share } else { share };
        let edge = edge.clone();
        Ok(Self { edge, share })
    }

    pub fn is_on_edge(&self) -> bool {
        (-1e-9..=1.0 + 1e-9).contains(&self.share)
    }

    pub fn middle(edge: &EdgeRef) -> Self {
        let edge = edge.clone();
        Self { edge, share: 0.5 }
    }

    /// The part of the edge that it lies on, and the fraction there.
    pub fn on_part(&self) -> Option<(&str, f64)> {
        // A trial value of an unknown can put it past an end.
        let mut left = self.share.clamp(0.0, 1.0) * self.edge.length_mm();
        let last = self.edge.parts.len().checked_sub(1)?;
        for (i, part) in self.edge.parts.iter().enumerate() {
            if left <= part.length_mm || i == last {
                let share = (left / part.length_mm.max(1e-9)).clamp(0.0, 1.0);
                return Some((&part.edge, part.start + share * (part.end - part.start)));
            }
            left -= part.length_mm;
        }
        None
    }

    /// Where it lies on its panel, with the unit direction of the edge there.
    fn on_panel(&self, design: &Design) -> Option<(Point, Vec2)> {
        let (edge, fraction) = self.on_part()?;
        let panel = design.panels.get(&self.edge.panel)?;
        Some(EdgeShape::new(panel, panel.edges.get(edge)?)?.at(fraction))
    }
}

/// The place on an edge that a value names: a place, or an edge for its middle.
pub(crate) fn spot(value: Value<'_>) -> Option<Spot> {
    match ItemValue::of(value).as_deref() {
        Some(Item::Spot(spot)) => Some(spot.clone()),
        Some(Item::Edge(edge)) => Some(Spot::middle(edge)),
        _ => None,
    }
}

/// True for a value that [`share_on`] can place on a seam.
pub(crate) fn is_spot(value: Value<'_>) -> bool {
    spot(value).is_some()
}

/// Where a place lies along a finished seam, as a share of its length.
pub(crate) fn share_on(design: &Design, seam: &Seam, value: Value<'_>) -> anyhow::Result<f64> {
    let spot = spot(value).ok_or_else(|| wrong(value, "a place on an edge"))?;
    let known = spot.on_part().zip(spot.edge.piece.as_ref());
    let ((edge, at), piece) = known.with_context(|| {
        format!("{value} is on a panel. Use the same edge of a piece() cut from it")
    })?;
    let edge = EdgeName {
        piece: piece.name.clone(),
        edge: edge.to_owned(),
    };
    let share = place_on_seam(design, seam, &edge, at);
    share.ok_or_else(|| anyhow!("{value} does not lie on this seam"))
}

/// A place at a distance from an edge, square into the piece.
#[derive(Debug, Clone)]
pub(crate) struct FromEdge {
    pub spot: Spot,
    pub distance_mm: f64,
}

impl FromEdge {
    /// The place on the panel, and the way that leads there from the edge.
    fn found(&self, design: &Design, piece: &str) -> anyhow::Result<(Point, Vec2)> {
        let owner = self.spot.edge.piece.as_ref().map(|p| p.name.as_str());
        if owner.is_some_and(|owner| owner != piece) {
            bail!(
                "the place lies on an edge of \"{}\", and not of \"{piece}\"",
                owner.unwrap_or_default()
            );
        }
        let on_panel = self.spot.on_panel(design);
        let (at, along) = on_panel.ok_or_else(|| anyhow!("the edge has no length"))?;
        // Outlines run counterclockwise, so the inside is at the left.
        let inward = Vec2::new(-along.y, along.x);
        Ok((at + inward * self.distance_mm, inward))
    }

    pub fn point(&self, design: &Design, piece: &str) -> anyhow::Result<Point> {
        Ok(self.found(design, piece)?.0)
    }

    /// Where the origin of another panel has to lie, so that its near side has the distance, with its middle
    /// across from the place.
    pub fn origin_of(&self, design: &Design, on: &str, piece: &str) -> anyhow::Result<Point> {
        let (at, inward) = self.found(design, on)?;
        let panel = design.panel_of(piece);
        let edges = panel
            .into_iter()
            .flat_map(|p| p.edges.values().map(move |e| (p, e)));
        let points = edges.filter_map(|(panel, edge)| EdgeShape::new(panel, edge));
        let fold = panel.map(folded);
        let points = points.flat_map(|s| s.points);
        let points = points.map(|p| fold.as_ref().map_or(p, |fold| fold(p)).to_vec2());
        let points: Vec<Vec2> = points.collect();
        let along = Vec2::new(inward.y, -inward.x);
        let reach = |way: Vec2, pick: fn(f64, f64) -> f64| {
            let all = points.iter().map(|p| p.dot(way));
            all.reduce(pick).unwrap_or_default()
        };
        let middle = f64::midpoint(reach(along, f64::min), reach(along, f64::max));
        Ok(at - inward * reach(inward, f64::min) - along * middle)
    }
}

#[starlark_module]
pub(crate) fn functions(builder: &mut GlobalsBuilder) {
    /// A place at a distance from an edge, square into the piece. It is across from the middle of an edge, or
    /// from a place on it.
    fn from_edge<'v>(edge: Value<'v>, distance: Value<'v>) -> anyhow::Result<ItemValue> {
        let spot = spot(edge).ok_or_else(|| wrong(edge, "an edge, or a place on one"))?;
        let distance_mm = length(distance, "the distance from the edge")?;
        Ok(ItemValue::new(Item::FromEdge(FromEdge {
            spot,
            distance_mm,
        })))
    }
}
