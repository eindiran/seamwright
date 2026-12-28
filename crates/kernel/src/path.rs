//! A layer of a seam as one path along its edges. Notches, joints, lengths, and the solver all
//! follow a layer through this, so they agree on where a place on a seam is.

use seamwright_model::{Design, EdgeName, EdgeRun, Seam};

use crate::cut::edge_covers;
use crate::outline::EdgeShape;
use crate::stack::fabric_layers;

/// Two places on a seam closer than this are one place.
pub(crate) const SAME_PLACE_MM: f64 = 1.0;

/// The part of a layer that follows one edge.
#[derive(Debug, Clone)]
pub(crate) struct Leg<'a> {
    pub run: &'a EdgeRun,
    pub shape: EdgeShape,
    /// Where the leg lies on the layer, as fractions of the layer's length.
    pub begin: f64,
    pub end: f64,
    is_reversed: bool,
}

impl Leg<'_> {
    /// The fraction of the edge at a fraction of the layer.
    pub fn on_edge(&self, fraction: f64) -> f64 {
        let length = self.end - self.begin;
        let share = if length > 0.0 {
            ((fraction - self.begin) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let share = if self.is_reversed { 1.0 - share } else { share };
        self.run.start + share * (self.run.end - self.run.start)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Path<'a> {
    pub legs: Vec<Leg<'a>>,
    pub length_mm: f64,
}

impl<'a> Path<'a> {
    fn new(design: &Design, seam: &'a Seam, layer: usize) -> Self {
        let mut legs: Vec<Leg> = Vec::new();
        let mut walked = 0.0;
        for run in &seam.layers[layer].runs {
            let panel = design.panel_of(&run.piece);
            let shape = panel.and_then(|p| EdgeShape::new(p, p.edges.get(&run.edge)?));
            let Some(shape) = shape else { continue };
            let is_mirrored = design.pieces.get(&run.piece).is_some_and(|p| p.mirrored);
            let begin = walked;
            walked += shape.length_mm * (run.end - run.start);
            let is_reversed = seam.is_reversed(layer, is_mirrored);
            legs.push(Leg {
                run,
                shape,
                begin,
                end: walked,
                is_reversed,
            });
        }
        for leg in &mut legs {
            leg.begin /= walked.max(1e-9);
            leg.end /= walked.max(1e-9);
        }
        Self {
            legs,
            length_mm: walked,
        }
    }

    /// The leg at a fraction of the layer.
    pub fn leg_at(&self, fraction: f64) -> Option<&Leg<'a>> {
        self.legs
            .iter()
            .find(|leg| fraction <= leg.end)
            .or(self.legs.last())
    }

    /// Where one leg ends and the next begins, as fractions of the layer's length.
    pub fn joints(&self) -> Vec<f64> {
        self.legs.iter().skip(1).map(|leg| leg.begin).collect()
    }
}

/// One path for each layer. The design must have no structure errors.
pub(crate) fn paths<'a>(design: &Design, seam: &'a Seam) -> Vec<Path<'a>> {
    (0..seam.layers.len())
        .map(|layer| Path::new(design, seam, layer))
        .collect()
}

/// The length of a layer, and what the first layer and the ease ask for.
#[derive(Debug, Clone, Copy)]
pub struct LayerLength {
    /// The first layer is 0.
    pub layer: usize,
    pub actual_mm: f64,
    pub wanted_mm: f64,
    pub first_mm: f64,
}

/// Every layer but the first.
#[must_use]
pub fn layer_lengths(design: &Design, seam: &Seam) -> Vec<LayerLength> {
    let paths = paths(design, seam);
    let first_mm = paths.first().map_or(0.0, |p| p.length_mm);
    let length = |(layer, path): (usize, &Path)| LayerLength {
        layer,
        actual_mm: path.length_mm,
        wanted_mm: first_mm * seam.layers[layer].ease_ratio,
        first_mm,
    };
    paths.iter().enumerate().skip(1).map(length).collect()
}

/// An end of a seam, as one sees it on the first layer when its right side is up.
#[derive(Debug, Clone, PartialEq)]
pub struct SeamEnd {
    /// The edge that the seam starts or stops on.
    pub edge: String,
    /// Left, right, upper, or lower.
    pub side: &'static str,
    /// False when the seam starts or stops along the edge.
    pub is_at_corner: bool,
    /// What is cut beyond this end of the edge: the allowance or the hem of the next one.
    pub beyond_mm: f64,
}

/// An end of a leg, by the edge as its author named it.
fn end_of(design: &Design, leg: &Leg, fraction: f64) -> SeamEnd {
    let run = leg.run;
    let at = leg.on_edge(fraction);
    let here = leg.shape.at(at).0;
    // Darts and folds split edges. The author's name for the whole one is used at its ends.
    let whole = design.panel_of(&run.piece).and_then(|panel| {
        let chains = panel.chains.iter().filter(|(_, parts)| {
            let end = if at < 0.5 {
                parts.first()
            } else {
                parts.last()
            };
            parts.len() > 1 && end == Some(&run.edge)
        });
        let (name, parts) = chains.min_by_key(|(_, parts)| parts.len())?;
        let far = if at < 0.5 {
            parts.last()
        } else {
            parts.first()
        };
        let shape = EdgeShape::new(panel, panel.edges.get(far?)?)?;
        Some((
            name,
            if at < 0.5 {
                *shape.points.last()?
            } else {
                *shape.points.first()?
            },
        ))
    });
    let far = leg.shape.at(if at < 0.5 { 1.0 } else { 0.0 }).0;
    let (name, there) = whole.unwrap_or((&run.edge, far));
    let mut away = there - here;
    if design.pieces.get(&run.piece).is_some_and(|p| p.mirrored) {
        away.x = -away.x;
    }
    SeamEnd {
        edge: format!("{}.{name}", run.piece),
        side: match (away.x.abs() > away.y.abs(), away.x > 0.0, away.y > 0.0) {
            (true, true, _) => "left",
            (true, false, _) => "right",
            (false, _, true) => "lower",
            (false, _, false) => "upper",
        },
        is_at_corner: !leg.shape.is_inside(at, SAME_PLACE_MM),
        beyond_mm: beyond_mm(design, run, at >= 0.5).unwrap_or_default(),
    }
}

/// The layer whose edges are named: the first one that is no batting.
fn seen_layer(design: &Design, seam: &Seam) -> Option<usize> {
    fabric_layers(design, seam).first().map(|(i, _)| *i)
}

/// How wide the allowance of the edge is that comes after an edge, or before it.
fn beyond_mm(design: &Design, run: &EdgeRun, is_after: bool) -> Option<f64> {
    let outline = &design.panel_of(&run.piece)?.outline;
    let at = outline.iter().position(|e| *e == run.edge)?;
    let step = if is_after { 1 } else { outline.len() - 1 };
    let next = &outline[(at + step) % outline.len()];
    let covers = edge_covers(design, &run.piece, next);
    let cover = if is_after {
        covers.first()
    } else {
        covers.last()
    };
    Some(cover?.2.width_mm())
}

/// The two ends of a seam, its start first.
#[must_use]
pub fn seam_ends(design: &Design, seam: &Seam) -> Option<[SeamEnd; 2]> {
    let paths = paths(design, seam);
    let path = &paths[seen_layer(design, seam)?];
    let (first, last) = (path.legs.first()?, path.legs.last()?);
    Some([end_of(design, first, 0.0), end_of(design, last, 1.0)])
}

/// The edge of the first layer that a place on a seam lies on: where it starts and stops, as
/// fractions of the seam, and its two ends. A seam along several edges is measured on each.
#[must_use]
pub fn edge_around(design: &Design, seam: &Seam, place: f64) -> Option<([f64; 2], [SeamEnd; 2])> {
    let paths = paths(design, seam);
    let legs = &paths[seen_layer(design, seam)?].legs;
    let is_one_edge = |a: &Leg, b: &Leg| {
        let chains = design.panel_of(&a.run.piece).map(|p| &p.chains);
        let mut chains = chains.into_iter().flatten();
        a.run.piece == b.run.piece
            && chains.any(|(_, parts)| parts.contains(&a.run.edge) && parts.contains(&b.run.edge))
    };
    let at = legs.iter().position(|leg| place <= leg.end)?;
    let (mut from, mut to) = (at, at);
    while from > 0 && is_one_edge(&legs[from - 1], &legs[from]) {
        from -= 1;
    }
    while to + 1 < legs.len() && is_one_edge(&legs[to], &legs[to + 1]) {
        to += 1;
    }
    let (first, last) = (&legs[from], &legs[to]);
    let ends = [
        end_of(design, first, first.begin),
        end_of(design, last, last.end),
    ];
    Some(([first.begin, last.end], ends))
}

/// How many darts and pleats a layer passes.
pub(crate) fn pleats_across(design: &Design, seam: &Seam, layer: usize) -> usize {
    let path = Path::new(design, seam, layer);
    let is_folded = |pair: &&[Leg]| {
        let end = pair[0].shape.at(pair[0].on_edge(pair[0].end)).0;
        let start = pair[1].shape.at(pair[1].on_edge(pair[1].begin)).0;
        pair[0].run.piece == pair[1].run.piece && end.distance(start) > SAME_PLACE_MM
    };
    path.legs.windows(2).filter(is_folded).count()
}

/// What the layers of a seam do that lies flat only after clipping.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bends {
    /// Pieces that go straight on where another layer turns a corner.
    pub around_corners: Vec<String>,
    /// Two pieces that are joined just where another layer turns a corner.
    pub joined_at_corners: Vec<[String; 2]>,
    /// True when an edge is curved enough to need clips or notches in its allowance.
    pub is_curved: bool,
}

#[must_use]
pub fn bends(design: &Design, seam: &Seam) -> Bends {
    /// The turn of an edge, in radians, above which its allowance does not lie flat.
    const CURVED: f64 = 0.5;
    let paths = paths(design, seam);
    let direction = |leg: &Leg, fraction: f64| {
        let at = leg.on_edge(fraction);
        let along = leg.shape.end_directions[usize::from(at > 0.5)];
        if leg.is_reversed { -along } else { along }
    };
    let is_ring = paths.iter().any(|path| {
        let (Some(first), Some(last)) = (path.legs.first(), path.legs.last()) else {
            return false;
        };
        let start = first.shape.at(first.on_edge(first.begin)).0;
        let end = last.shape.at(last.on_edge(last.end)).0;
        first.run.piece == last.run.piece && start.distance(end) < SAME_PLACE_MM
    });
    // Where each leg goes on in the next one. A seam all around a piece also does so at its start.
    let joints = |path: &Path| -> Vec<(f64, usize, usize)> {
        let count = path.legs.len();
        let inner = (1..count).map(|i| (path.legs[i].begin, i - 1, i));
        let around = (is_ring && count > 1).then_some((0.0, count.saturating_sub(1), 0));
        inner.chain(around).collect()
    };
    let is_corner = |path: &Path, before: usize, after: usize| {
        let (before, after) = (&path.legs[before], &path.legs[after]);
        let (arriving, leaving) = (direction(before, before.end), direction(after, after.begin));
        before.run.piece == after.run.piece && arriving.cross(leaving).abs() > 0.4
    };
    let mut corners: Vec<f64> = Vec::new();
    for path in &paths {
        let all = joints(path).into_iter();
        corners.extend(all.filter(|(_, a, b)| is_corner(path, *a, *b)).map(|j| j.0));
    }
    let mut out = Bends::default();
    for path in &paths {
        let joints = joints(path);
        for corner in &corners {
            let near = |(at, _, _): &&(f64, usize, usize)| {
                (at - corner).abs() * path.length_mm < 3.0 * SAME_PLACE_MM
            };
            let mut here = joints.iter().filter(near);
            if here.clone().any(|(_, a, b)| is_corner(path, *a, *b)) {
                continue;
            }
            let joined = here.find(|(_, a, b)| path.legs[*a].run.piece != path.legs[*b].run.piece);
            if let Some((_, a, b)) = joined {
                let mut names = [*a, *b].map(|i| path.legs[i].run.piece.clone());
                names.sort_unstable();
                if !out.joined_at_corners.contains(&names) {
                    out.joined_at_corners.push(names);
                }
            } else if let Some(leg) = path.leg_at(*corner)
                && !out.around_corners.contains(&leg.run.piece)
            {
                out.around_corners.push(leg.run.piece.clone());
            }
        }
    }
    out.is_curved = paths.iter().flat_map(|p| &p.legs).any(|leg| {
        let [leaving, arriving] = leg.shape.end_directions;
        leaving.cross(arriving).atan2(leaving.dot(arriving)).abs() > CURVED
    });
    out
}

/// Names for the edges of a layer, as an author would write them: the parts of an edge that darts
/// or a fold have split are one edge again.
#[must_use]
pub fn run_names(design: &Design, runs: &[EdgeRun]) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = runs;
    while let Some(first) = rest.first() {
        let chains = design.panel_of(&first.piece).map(|p| &p.chains);
        let fits = |parts: &[String]| {
            let matches = |names: &mut dyn Iterator<Item = &String>| {
                names
                    .zip(rest)
                    .all(|(n, r)| r.is_whole() && r.piece == first.piece && r.edge == *n)
            };
            parts.len() <= rest.len()
                && (matches(&mut parts.iter()) || matches(&mut parts.iter().rev()))
        };
        let longest = chains
            .into_iter()
            .flatten()
            .filter(|(_, parts)| fits(parts))
            .max_by_key(|(_, parts)| parts.len());
        let (name, used) = longest.map_or((&first.edge, 1), |(name, parts)| (name, parts.len()));
        let part = if first.is_whole() {
            String::new()
        } else {
            format!(
                " ({:.0} to {:.0} percent)",
                first.start * 100.0,
                first.end * 100.0
            )
        };
        out.push(format!("{}.{name}{part}", first.piece));
        rest = &rest[used..];
    }
    out
}

/// See [`run_names`].
#[must_use]
pub fn edge_names(design: &Design, edges: &[EdgeName]) -> Vec<String> {
    let runs: Vec<EdgeRun> = edges
        .iter()
        .map(|e| EdgeRun::whole(&e.piece, &e.edge))
        .collect();
    run_names(design, &runs)
}
