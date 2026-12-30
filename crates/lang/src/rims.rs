//! Rims: the edges of the work around an opening, over the seams that are made so far. A seam finds out by itself how
//! two rims lie on each other.

use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::Context;
use seamwright_core::{Design, EdgeName, EdgeRun, Face, SeamKind, Vec2, rim};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;

use crate::args::{edit, piece_edges, wrong};
use crate::lay::Outline;
use crate::panels::shape_of;
use crate::value::{EdgePart, EdgeRef, Item, ItemValue, PieceRef};

/// An edge of a rim, with its piece.
#[derive(Debug, Clone)]
pub(crate) struct OnRim {
    pub piece: ItemValue,
    pub edge: EdgeRef,
}

/// The piece of a design as a file sees it.
pub(crate) fn piece_of(design: &Design, name: &str) -> Option<ItemValue> {
    let piece = design.pieces.get(name)?;
    Some(ItemValue::new(Item::Piece {
        piece: PieceRef {
            name: name.to_owned(),
            mirrored: piece.mirrored,
        },
        panel: piece.panel.clone(),
        shape: Arc::new(shape_of(design.panels.get(&piece.panel)?)),
    }))
}

/// The parts of edges as the author named them, each once for its parts that follow each other.
fn as_named(design: &Design, runs: Vec<EdgeRun>) -> anyhow::Result<Vec<OnRim>> {
    let mut pieces: BTreeMap<String, (ItemValue, Vec<EdgeRef>)> = BTreeMap::new();
    let mut out: Vec<OnRim> = Vec::new();
    for run in runs {
        if !pieces.contains_key(&run.piece) {
            let piece = piece_of(design, &run.piece).context("a rim of unknown pieces")?;
            let edges = piece.around(&[], false)?;
            let edges = edges.iter().filter_map(ItemValue::as_edge).collect();
            pieces.insert(run.piece.clone(), (piece, edges));
        }
        let (piece, edges) = &pieces[&run.piece];
        let is_in = |edge: &&EdgeRef| edge.parts.iter().any(|p| p.edge == run.edge);
        let edge = edges.iter().find(is_in).context("a rim of unknown edges")?;
        let whole = edge.parts.iter().find(|p| p.edge == run.edge);
        let part = EdgePart {
            length_mm: whole.map_or(0.0, |p| p.length_mm) * (run.end - run.start),
            edge: run.edge,
            start: run.start,
            end: run.end,
        };
        let same = out.last_mut().filter(|last| {
            let own = &last.edge;
            own.name == edge.name
                && own.piece.as_ref().is_some_and(|p| p.name == run.piece)
                && own.parts.iter().all(|p| p.edge != part.edge)
        });
        if let Some(last) = same {
            last.edge.parts.push(part);
        } else {
            let edge = EdgeRef {
                parts: vec![part],
                ..edge.clone()
            };
            let piece = piece.clone();
            out.push(OnRim { piece, edge });
        }
    }
    // A rim that starts within an edge, such as at a fold, comes back to that edge.
    let is_same = |a: &EdgeRef, b: &EdgeRef| {
        let of = |e: &EdgeRef| e.piece.as_ref().map(|p| p.name.clone());
        let is_shared = |p: &EdgePart| b.parts.iter().any(|q| q.edge == p.edge);
        a.name == b.name && of(a) == of(b) && !a.parts.iter().any(is_shared)
    };
    if out.len() > 1 && is_same(&out[0].edge, &out[out.len() - 1].edge) {
        let last = out.pop().context("a rim without edges")?;
        out[0].edge.parts.extend(last.edge.parts);
    }
    // The parts of an edge are in the order of the outline, whichever way the rim goes.
    for one in &mut out {
        let (_, edges) = &pieces[&one.edge.piece.as_ref().context("a rim of a panel")?.name];
        let whole = edges.iter().find(|e| e.name == one.edge.name);
        let place =
            |part: &EdgePart| whole.and_then(|e| e.parts.iter().position(|p| p.edge == part.edge));
        one.edge.parts.sort_by_key(place);
    }
    Ok(out)
}

/// A layer that is a rim, or a piece with its whole outline as one.
pub(crate) struct Ring {
    /// Counterclockwise, seen from the right side of the fabric.
    rim: Vec<OnRim>,
    face: Face,
}

impl Ring {
    pub fn new(layer: &ItemValue, face: Face) -> anyhow::Result<Self> {
        if let Item::Rim(rim) = &*layer.0 {
            let rim = rim.clone();
            return Ok(Self { rim, face });
        }
        let edges = layer.around(&[], false)?;
        let edges = edges.iter().filter_map(ItemValue::as_edge);
        let piece = layer.clone();
        let on_rim = |edge| OnRim {
            piece: piece.clone(),
            edge,
        };
        let mut rim: Vec<OnRim> = edges.map(on_rim).collect();
        if matches!(&*layer.0, Item::Piece { piece, .. } if piece.mirrored) && rim.len() > 1 {
            rim[1..].reverse();
        }
        Ok(Self { rim, face })
    }

    pub fn of_edge(design: &Design, edge: &EdgeRef, face: Face) -> anyhow::Result<Self> {
        let piece = edge.piece.as_ref().and_then(|p| piece_of(design, &p.name));
        let one = OnRim {
            piece: piece.context("an edge without a piece")?,
            edge: edge.clone(),
        };
        let rim = vec![one];
        Ok(Self { rim, face })
    }

    /// Its edges in the order in which a seam passes them, from the first one on.
    fn passed(&self, index: usize, kind: SeamKind) -> Vec<&OnRim> {
        let mut edges: Vec<&OnRim> = self.rim.iter().collect();
        if kind.reverses(index, self.face, false) && edges.len() > 1 {
            edges[1..].reverse();
        }
        edges
    }
}

/// What differs by less does not tell which edges of two rims belong together.
const ALIKE_MM: f64 = 1.0;

/// A rim in the order in which a seam passes it.
struct Passed<'a> {
    edges: Vec<&'a OnRim>,
    /// Whether the seam passes each edge from its last point to its first one.
    is_reversed: Vec<bool>,
    /// The direction of each edge as it lies in the seam, seen from above, with its grain up.
    ways: Vec<Vec2>,
    /// Where each edge starts, as a share of the way around.
    starts: Vec<f64>,
    /// The places among them where the work has a corner, once its pieces are sewn to each other.
    corners: Vec<f64>,
    length_mm: f64,
}

impl<'a> Passed<'a> {
    fn new(design: &Design, ring: &'a Ring, index: usize, kind: SeamKind) -> Self {
        let edges = ring.passed(index, kind);
        let is_reversed = edges.iter().map(|one| {
            let is_mirrored = one.edge.piece.as_ref().is_some_and(|p| p.mirrored);
            kind.reverses(index, ring.face, is_mirrored)
        });
        let is_reversed: Vec<bool> = is_reversed.collect();
        let ways = edges.iter().zip(&is_reversed).map(|(one, is_reversed)| {
            let is_mirrored = one.edge.piece.as_ref().is_some_and(|p| p.mirrored);
            let is_turned_over = (ring.face == Face::Down) != is_mirrored;
            let way = way_of(design, &one.edge).unwrap_or_default();
            let way = if *is_reversed { -way } else { way };
            Vec2::new(if is_turned_over { -way.x } else { way.x }, way.y)
        });
        let ways = ways.collect();
        let length_mm: f64 = edges.iter().map(|e| e.edge.length_mm()).sum();
        let starts = edges.iter().scan(0.0, |walked, one| {
            let start = *walked / length_mm.max(1e-9);
            *walked += one.edge.length_mm();
            Some(start)
        });
        let starts: Vec<f64> = starts.collect();
        let count = edges.len();
        let is_corner = |i: &usize| {
            let before = (*i + count - 1) % count;
            turn(
                end_of(design, edges[before], !is_reversed[before]),
                end_of(design, edges[*i], is_reversed[*i]),
            )
        };
        let corners = (0..count).filter(is_corner).map(|i| starts[i]).collect();
        Self {
            edges,
            is_reversed,
            ways,
            starts,
            corners,
            length_mm,
        }
    }

    /// How far the corners of two rims are apart, when they start at these edges. It is 0 when one of them has none.
    fn twist(&self, own: usize, other: &Self, theirs: usize) -> f64 {
        if self.corners.is_empty() || other.corners.is_empty() {
            return 0.0;
        }
        let from = |rim: &Self, start: usize| -> Vec<f64> {
            let start = rim.starts[start];
            rim.corners
                .iter()
                .map(|at| (at - start).rem_euclid(1.0))
                .collect()
        };
        let (a, b) = (from(self, own), from(other, theirs));
        let nearest = |at: &f64, others: &[f64]| {
            let away = others.iter().map(|other| {
                let gap = (at - other).abs();
                gap.min(1.0 - gap)
            });
            away.fold(1.0, f64::min)
        };
        let all = a.iter().map(|at| nearest(at, &b));
        let all = all.chain(b.iter().map(|at| nearest(at, &a)));
        all.sum::<f64>() * self.length_mm
    }

    /// How far the grains of two rims lean from each other, when they start at these edges: the mean angle between the
    /// edges that lie on each other, times the length of the rim.
    fn lean(&self, own: usize, other: &Self, theirs: usize) -> f64 {
        const STEPS: u32 = 48;
        let way = |rim: &Self, start: usize, share: f64| -> Vec2 {
            let at = (rim.starts[start] + share).rem_euclid(1.0);
            let edge = rim.starts.iter().rposition(|s| *s <= at + 1e-9);
            rim.ways[edge.unwrap_or(0)]
        };
        let one = |k: u32| {
            let share = (f64::from(k) + 0.5) / f64::from(STEPS);
            let (a, b) = (way(self, own, share), way(other, theirs, share));
            a.cross(b).atan2(a.dot(b)).abs()
        };
        (0..STEPS).map(one).sum::<f64>() / f64::from(STEPS) * self.length_mm
    }
}

/// From the start of an edge to its end, as it is drawn.
fn way_of(design: &Design, edge: &EdgeRef) -> Option<Vec2> {
    let panel = design.panels.get(&edge.panel)?;
    let point = |name: &String| panel.points.get(name).copied();
    let first = panel.edges.get(&edge.parts.first()?.edge)?;
    let last = panel.edges.get(&edge.parts.last()?.edge)?;
    Some(point(&last.to)? - point(&first.from)?)
}

/// The point where an edge starts or ends, with its piece and the angle inside of it. `None` within an edge.
fn end_of<'a>(design: &'a Design, one: &OnRim, is_last: bool) -> Option<(String, &'a str, f64)> {
    let (part, share) = if is_last {
        let part = one.edge.parts.last()?;
        (part, 1.0 - part.end)
    } else {
        let part = one.edge.parts.first()?;
        (part, part.start)
    };
    if share.abs() > 1e-6 {
        return None;
    }
    let edge = design.panels.get(&one.edge.panel)?.edges.get(&part.edge)?;
    let point = if is_last { &edge.to } else { &edge.from };
    let (Item::Piece { shape, .. } | Item::Panel { shape, .. }) = &*one.piece.0 else {
        return None;
    };
    let (_, angle) = shape.corners.iter().find(|(name, _)| name == point)?;
    Some((one.edge.piece.as_ref()?.name.clone(), point, *angle))
}

/// Whether the work has a corner where one edge ends and the next one starts.
fn turn(end: Option<(String, &str, f64)>, start: Option<(String, &str, f64)>) -> bool {
    const CORNER_DEG: f64 = 30.0;
    let (Some(end), Some(start)) = (end, start) else {
        return false;
    };
    let is_one = (&end.0, end.1) == (&start.0, start.1);
    let inside = if is_one { end.2 } else { end.2 + start.2 };
    (180.0 - inside).abs() > CORNER_DEG
}

/// The edges of rims in the order in which a seam passes them. Each one starts at the edge that its author named, unless
/// their corners or their edges fit better from another one on.
pub(crate) fn paired(
    design: &Design,
    kind: SeamKind,
    rings: &[Ring],
) -> anyhow::Result<Vec<Vec<EdgeRef>>> {
    let passed = rings.iter().enumerate();
    let passed: Vec<Passed> = passed
        .map(|(i, r)| Passed::new(design, r, i, kind))
        .collect();
    // All of them lie on the first one that has corners.
    let led = passed.iter().position(|p| !p.corners.is_empty());
    let led = led.unwrap_or(0);
    let first = &passed[led];
    // The other rims have to come close to its corners, wherever it starts.
    let twist = |own: usize| -> f64 {
        let others = passed.iter().enumerate().filter(|(i, _)| *i != led);
        let least = others.map(|(_, other)| {
            let all = (0..other.edges.len()).map(|start| first.twist(own, other, start));
            all.fold(f64::INFINITY, f64::min)
        });
        least.sum()
    };
    let all: Vec<f64> = (0..first.edges.len()).map(twist).collect();
    let least = all.iter().copied().fold(f64::INFINITY, f64::min);
    let good = (0..all.len()).filter(|own| all[*own] < least + ALIKE_MM);
    let good: Vec<usize> = good.collect();
    // The first rim starts where its author named it, if it can.
    let mut own = good.first().copied().unwrap_or(0);
    if led > 0 {
        for start in &good {
            if best_start(design, first, *start, &passed[0])? == 0 {
                own = *start;
                break;
            }
        }
    }
    let mut out = Vec::new();
    for (i, other) in passed.iter().enumerate() {
        let start = if i == led {
            own
        } else {
            best_start(design, first, own, other)?
        };
        let order = other.edges[start..].iter().chain(&other.edges[..start]);
        out.push(order.map(|one| one.edge.clone()).collect());
    }
    Ok(out)
}

/// The edge of a rim that starts where one of the first rim does: by their corners, for as many edges by the lengths of
/// these and the shapes of the pieces, and then by the grain.
fn best_start(
    design: &Design,
    first: &Passed,
    own: usize,
    other: &Passed,
) -> anyhow::Result<usize> {
    let count = other.edges.len();
    let mut starts: Vec<usize> = (0..count).collect();
    let mut keep_least = |miss: &dyn Fn(usize) -> f64| {
        let least = starts
            .iter()
            .map(|s| miss(*s))
            .fold(f64::INFINITY, f64::min);
        starts.retain(|start| miss(*start) < least + ALIKE_MM);
    };
    keep_least(&|start| first.twist(own, other, start));
    if count == first.edges.len() {
        let scale = first.length_mm / other.length_mm.max(1e-9);
        let pairs =
            |start: usize| (0..count).map(move |k| ((own + k) % count, (start + k) % count));
        keep_least(&|start| {
            let miss = |(a, b): (usize, usize)| {
                (first.edges[a].edge.length_mm() - scale * other.edges[b].edge.length_mm()).abs()
            };
            pairs(start).map(miss).sum()
        });
        let outlines = |rim: &Passed| -> anyhow::Result<Vec<Outline>> {
            let outlines = rim.edges.iter().map(|one| Outline::new(design, &one.piece));
            outlines.collect()
        };
        let (ours, theirs) = (outlines(first)?, outlines(other)?);
        keep_least(&|start| {
            let miss = |(a, b): (usize, usize)| {
                let names = [&first.edges[a].edge.name, &other.edges[b].edge.name];
                let is_over = first.is_reversed[a] != other.is_reversed[b];
                ours[a].miss_where(&theirs[b], names, is_over)
            };
            pairs(start).map(miss).sum()
        });
    }
    if !first.corners.is_empty() && !other.corners.is_empty() {
        keep_least(&|start| first.lean(own, other, start));
    }
    // As the author named it, or the next one after that.
    Ok(starts.first().copied().unwrap_or(0))
}

#[starlark_module]
pub(crate) fn functions(builder: &mut GlobalsBuilder) {
    /// All edges that run on from an edge around an opening of the work, over the seams that are made so far.
    fn rim_of<'v>(edge: Value<'v>, eval: &mut Evaluator<'v, '_, '_>) -> anyhow::Result<ItemValue> {
        let edges = piece_edges(edge)?;
        let [(piece, edge)] = &edges[..] else {
            return Err(wrong(edge, "one edge of a piece"));
        };
        let first = edge.parts.first().context("the edge has no parts")?;
        let name = EdgeName {
            piece: piece.name.clone(),
            edge: first.edge.clone(),
        };
        let edges = edit(eval, |design, _| {
            let runs = rim(design, &name).map_err(anyhow::Error::msg)?;
            as_named(design, runs)
        })?;
        Ok(ItemValue::new(Item::Rim(edges)))
    }
}
