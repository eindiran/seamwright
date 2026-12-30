//! Rims: the edges of the work around an opening, over the seams that are made so far. A seam finds out by itself how
//! two rims lie on each other.

use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::Context;
use seamwright_core::{Design, EdgeName, EdgeRun, Face, SeamKind, rim};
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

/// The edges of rims in the order in which a seam passes them. Each one starts at the edge that its author named, unless
/// it has as many edges as the first one and fits better from another one on.
pub(crate) fn paired(
    design: &Design,
    kind: SeamKind,
    rings: &[Ring],
) -> anyhow::Result<Vec<Vec<EdgeRef>>> {
    let passed = rings.iter().enumerate().map(|(i, r)| r.passed(i, kind));
    let passed: Vec<Vec<&OnRim>> = passed.collect();
    let is_turned = |i: usize, one: &OnRim| {
        let is_mirrored = one.edge.piece.as_ref().is_some_and(|p| p.mirrored);
        kind.reverses(i, rings[i].face, is_mirrored)
    };
    let mut out = Vec::new();
    for (i, edges) in passed.iter().enumerate() {
        let start = if i > 0 && edges.len() == passed[0].len() {
            let is_over = |a: usize, b: usize| is_turned(0, passed[0][a]) != is_turned(i, edges[b]);
            best_start(design, &passed[0], edges, is_over)?
        } else {
            0
        };
        let order = edges[start..].iter().chain(&edges[..start]);
        out.push(order.map(|one| one.edge.clone()).collect());
    }
    Ok(out)
}

/// The edge of a rim that lies on the first one of another rim with as many edges: by their lengths, and then by the
/// shapes of the pieces.
fn best_start(
    design: &Design,
    one: &[&OnRim],
    other: &[&OnRim],
    is_over: impl Fn(usize, usize) -> bool,
) -> anyhow::Result<usize> {
    /// What differs by less does not tell which edges belong together.
    const ALIKE_MM: f64 = 1.0;
    let count = one.len();
    let around = |edges: &[&OnRim]| -> f64 { edges.iter().map(|e| e.edge.length_mm()).sum() };
    let scale = around(one) / around(other).max(1e-9);
    let pairs = |start: usize| (0..count).map(move |k| (k, (start + k) % count));
    let lengths = |start: usize| -> f64 {
        let [a, b] = [one, other].map(|edges| move |i: usize| edges[i].edge.length_mm());
        pairs(start).map(|(i, j)| (a(i) - scale * b(j)).abs()).sum()
    };
    let least = (0..count).map(lengths).fold(f64::INFINITY, f64::min);
    let outlines = |edges: &[&OnRim]| -> anyhow::Result<Vec<Outline>> {
        let outlines = edges.iter().map(|one| Outline::new(design, &one.piece));
        outlines.collect()
    };
    let (ours, theirs) = (outlines(one)?, outlines(other)?);
    let misses = |start: usize| -> f64 {
        let miss = |(i, j): (usize, usize)| {
            let names = [&one[i].edge.name, &other[j].edge.name];
            ours[i].miss_where(&theirs[j], names, is_over(i, j))
        };
        pairs(start).map(miss).sum()
    };
    let mut best = (0, f64::INFINITY);
    for start in (0..count).filter(|s| lengths(*s) < least + ALIKE_MM) {
        let miss = misses(start);
        if miss < best.1 - ALIKE_MM {
            best = (start, miss);
        }
    }
    Ok(best.0)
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
