//! Pieces as they lie on the table for a step: beside each other along the seams that are sewn, and
//! on each other along the one that is next.
//!
//! Points are in millimeters. A piece starts out as [`Ring`] has it, with its right side up.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::{Affine, Point, Vec2};
use seamwright_kernel::{Ring, SeamPoints, fabric_layers, rings};
use seamwright_model::{Design, Face, Operation};

/// The distance between points along the edges. Curves are smooth in a small picture then.
const STEP_MM: f64 = 8.0;
/// Turned over from left to right.
const OVER: Affine = Affine::new([-1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

/// The pieces of a design, and what its steps have sewn so far.
pub(crate) struct Table<'a> {
    pub design: &'a Design,
    pub rings: Vec<Ring>,
    pub seams: BTreeMap<String, SeamPoints>,
    pub sewn: Vec<&'a str>,
    /// The parts of the edges whose allowance is folded away by now, by the piece and the point
    /// where they start.
    pub folded: BTreeSet<(usize, usize)>,
}

/// Pieces that lie flat beside each other, with where each of them is.
pub(crate) type Flat = BTreeMap<usize, Affine>;

/// How the layers of a seam come to lie.
pub(crate) enum Join {
    /// On each other, from the bottom, with the seam lines on the first one's.
    Stacked(Vec<Flat>),
    /// One piece that is folded, so that its two edges meet. Its upper half is the same piece,
    /// moved. The line through the point in this direction is the fold, with the piece to its left.
    Folded {
        lower: Flat,
        upper: Flat,
        fold: (Point, Vec2),
    },
    /// Beside each other, because they cannot lie flat on each other. Each has the layers whose
    /// edges it shows: one work can have both sides of a seam.
    Apart(Vec<(Flat, Vec<usize>)>),
}

/// The motion that brings some points closest to others, and how far they are apart then at most.
/// With `over`, the points are turned over first.
fn fit(from: &[Point], to: &[Point], over: bool) -> (Affine, f64) {
    let first = if over { OVER } else { Affine::IDENTITY };
    let from: Vec<Point> = from.iter().map(|p| first * *p).collect();
    #[expect(clippy::cast_precision_loss, reason = "a few hundred points")]
    let middle = |points: &[Point]| {
        points.iter().map(|p| p.to_vec2()).sum::<Vec2>() / points.len().max(1) as f64
    };
    let (a, b) = (middle(&from), middle(to));
    let pairs = from.iter().zip(to);
    let pairs: Vec<(Vec2, Vec2)> = pairs
        .map(|(p, q)| (p.to_vec2() - a, q.to_vec2() - b))
        .collect();
    let along: f64 = pairs.iter().map(|(p, q)| p.dot(*q)).sum();
    let across: f64 = pairs.iter().map(|(p, q)| p.cross(*q)).sum();
    let motion = Affine::translate(b) * Affine::rotate(across.atan2(along)) * Affine::translate(-a);
    let miss = from.iter().zip(to).map(|(p, q)| (motion * *p).distance(*q));
    (motion * first, miss.fold(0.0, f64::max))
}

impl<'a> Table<'a> {
    pub fn new(design: &'a Design) -> Self {
        let (rings, seams) = rings(design, STEP_MM);
        Self {
            design,
            rings,
            seams,
            sewn: Vec::new(),
            folded: BTreeSet::new(),
        }
    }

    pub fn number(&self, piece: &str) -> Option<usize> {
        self.rings.iter().position(|r| r.piece == piece)
    }

    pub fn point(&self, (piece, point): (usize, usize)) -> Point {
        let p = self.rings[piece].points[point];
        Point::new(p.x_mm, p.y_mm)
    }

    /// The points of a layer along a seam, where its pieces lie.
    pub fn line(&self, seam: &str, layer: usize, flat: &Flat) -> Vec<Point> {
        let rows = self.seams[seam].places.iter();
        let place =
            |row: &Vec<(usize, usize)>| Some(*flat.get(&row[layer].0)? * self.point(row[layer]));
        rows.filter_map(place).collect()
    }

    /// Where the points of [`Self::line`] are along the seam, as fractions of it.
    pub fn places_along(&self, seam: &str, layer: usize, flat: &Flat) -> Vec<f64> {
        let known = &self.seams[seam];
        let rows = known.places.iter().zip(&known.at);
        let here = rows.filter(|(row, _)| flat.contains_key(&row[layer].0));
        here.map(|(_, at)| *at).collect()
    }

    /// The pieces of a layer, the one with the longest part of the seam first.
    pub fn layer(&self, seam: &str, layer: usize) -> Vec<usize> {
        let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
        for row in &self.seams[seam].places {
            *counts.entry(row[layer].0).or_default() += 1;
        }
        let mut out: Vec<usize> = counts.keys().copied().collect();
        out.sort_by_key(|piece| std::cmp::Reverse(counts[piece]));
        out
    }

    /// Marks what a step has sewn.
    pub fn done(&mut self, operation: &'a Operation) {
        match operation {
            Operation::Sew { seam } => {
                for pair in self.seams[seam].places.windows(2) {
                    for ((piece, from), (other, to)) in pair[0].iter().zip(&pair[1]) {
                        let count = self.rings[*piece].points.len();
                        if piece == other && (from + 1) % count == *to {
                            self.folded.insert((*piece, *from));
                        } else if piece == other && (to + 1) % count == *from {
                            self.folded.insert((*piece, *to));
                        }
                    }
                }
                self.sewn.push(seam);
            }
            Operation::Finish { edges } => {
                for edge in edges {
                    let all = self.edge_parts(&edge.piece, &edge.edge);
                    self.folded.extend(all);
                }
            }
            _ => {}
        }
    }

    /// The parts of a piece's ring that lie on an edge.
    pub fn edge_parts(&self, piece: &str, edge: &str) -> Vec<(usize, usize)> {
        let Some(number) = self.number(piece) else {
            return Vec::new();
        };
        let parts = self.rings[number].edges.iter().enumerate();
        parts
            .filter(|(_, e)| *e == edge)
            .map(|(i, _)| (number, i))
            .collect()
    }

    /// The line along some parts that follow each other on a piece.
    pub fn edge_line(&self, parts: &[(usize, usize)], lay: Affine) -> Vec<Point> {
        let next =
            |(piece, i): &(usize, usize)| (*piece, (i + 1) % self.rings[*piece].points.len());
        let ends = parts.iter().flat_map(|part| [*part, next(part)]);
        let mut line: Vec<Point> = ends.map(|p| lay * self.point(p)).collect();
        line.dedup_by(|a, b| a.distance(*b) < 1e-6);
        line
    }

    /// The cut edge of a piece where it lies, without the allowances that are folded away.
    pub fn outline(&self, piece: usize, lay: Affine) -> Vec<Point> {
        self.outline_without(piece, lay, &[])
    }

    /// The same, with some more parts folded away.
    pub fn outline_without(
        &self,
        piece: usize,
        lay: Affine,
        also: &[(usize, usize)],
    ) -> Vec<Point> {
        let ring = &self.rings[piece];
        let count = ring.points.len();
        let at = |i: usize| self.point((piece, i % count));
        // What lies outside each part, and how wide it is.
        let part = |i: usize| {
            let along = at(i + 1) - at(i);
            let out = Vec2::new(along.y, -along.x) / along.hypot().max(1e-9);
            let part = (piece, i % count);
            let is_folded = self.folded.contains(&part) || also.contains(&part);
            (
                out,
                if is_folded {
                    0.0
                } else {
                    ring.allowance_mm[i % count]
                },
            )
        };
        let mut points = Vec::new();
        for i in 0..count {
            let ((m, a), (n, b)) = (part(i + count - 1), part(i));
            let turn = m.cross(n);
            let corner = Vec2::new(a * n.y - b * m.y, b * m.x - a * n.x) / turn;
            if turn.abs() > 0.05 && corner.hypot() <= 3.0 * a.max(b) {
                points.push(at(i) + corner);
            } else {
                points.push(at(i) + m * a);
                if (a - b).abs() > 1e-9 || turn.abs() > 0.05 {
                    points.push(at(i) + n * b);
                }
            }
        }
        points.into_iter().map(|p| lay * p).collect()
    }

    /// The pieces that hang together with one.
    fn joined(&self, piece: usize) -> BTreeSet<usize> {
        let mut found = BTreeSet::from([piece]);
        loop {
            let before = found.len();
            for seam in &self.sewn {
                let all = 0..self.design.seams[*seam].layers.len();
                let pieces: BTreeSet<usize> = all.flat_map(|l| self.layer(seam, l)).collect();
                if !pieces.is_disjoint(&found) {
                    found.extend(pieces);
                }
            }
            if found.len() == before {
                return found;
            }
        }
    }

    /// Some pieces opened out flat along the seams between them, all with their right sides up.
    /// `None` when they do not lie flat, such as a tube.
    pub fn flat(&self, first: usize, among: &BTreeSet<usize>) -> Option<Flat> {
        /// Pieces that part by less lie flat, with a little easing.
        const LOOSE_MM: f64 = 4.0;
        let mut flat = Flat::from([(first, Affine::IDENTITY)]);
        // Two layers next to each other in a seam are opened out when their pieces differ.
        let mut pairs: Vec<Vec<[(usize, usize); 2]>> = Vec::new();
        for seam in &self.sewn {
            let layers = self.design.seams[*seam].layers.len();
            let last = layers - 1;
            for (a, b) in [(0, last), (0, 1), (last - 1, last)] {
                if a == b {
                    continue;
                }
                let rows = self.seams[*seam].places.iter().map(|r| [r[a], r[b]]);
                let rows = rows.filter(|[a, b]| among.contains(&a.0) && among.contains(&b.0));
                let rows: Vec<_> = rows.filter(|[a, b]| a.0 != b.0).collect();
                if rows.len() > 1 && !pairs.contains(&rows) {
                    pairs.push(rows);
                }
            }
        }
        loop {
            let open = pairs.iter().position(|rows| {
                rows.iter()
                    .any(|[a, b]| flat.contains_key(&a.0) != flat.contains_key(&b.0))
            });
            let Some(at) = open else { break };
            let rows = &pairs[at];
            let side = |row: &[(usize, usize); 2]| {
                let [a, b] = *row;
                match (flat.get(&a.0), flat.get(&b.0)) {
                    (Some(lay), None) => Some((b, *lay * self.point(a))),
                    (None, Some(lay)) => Some((a, *lay * self.point(b))),
                    _ => None,
                }
            };
            let sides: Vec<_> = rows.iter().filter_map(side).collect();
            let next = sides[0].0.0;
            let sides: Vec<_> = sides.into_iter().filter(|(p, _)| p.0 == next).collect();
            let from: Vec<Point> = sides.iter().map(|(p, _)| self.point(*p)).collect();
            let to: Vec<Point> = sides.iter().map(|(_, q)| *q).collect();
            flat.insert(next, fit(&from, &to, false).0);
        }
        let part = |[a, b]: &[(usize, usize); 2]| {
            let (a, b) = (
                flat.get(&a.0).map(|l| *l * self.point(*a)),
                flat.get(&b.0).map(|l| *l * self.point(*b)),
            );
            a.zip(b).map_or(0.0, |(a, b)| a.distance(b))
        };
        let widest = pairs.iter().flatten().map(part).fold(0.0, f64::max);
        (widest <= LOOSE_MM).then_some(flat)
    }

    /// The pieces of a layer, with those that lie flat around them, or without.
    fn spread(&self, seam: &str, layer: usize, around: bool) -> Option<Flat> {
        let own = self.layer(seam, layer);
        let few: BTreeSet<usize> = own.iter().copied().collect();
        let first = *own.first()?;
        let has_all = |flat: &Flat| own.iter().all(|p| flat.contains_key(p));
        let whole = around
            .then(|| self.flat(first, &self.joined(first)))
            .flatten();
        let own_only = || self.flat(first, &few);
        whole.filter(has_all).or_else(own_only).filter(has_all)
    }

    /// How the layers of a seam come to lie before it is sewn.
    pub fn join(&self, seam: &str) -> Option<Join> {
        /// What part by more than this, for the length of the seam, does not lie on each other.
        const FLAT: f64 = 0.035;
        let layers = &self.design.seams[seam].layers;
        let count = layers.len();
        let own: Vec<BTreeSet<usize>> = (0..count)
            .map(|l| self.layer(seam, l).into_iter().collect())
            .collect();
        let joined = self.joined(*own[0].first()?);
        let is_new = (1..count).all(|l| own[l].is_disjoint(&joined));
        let apart = || -> Option<Join> {
            let mut all: Vec<(Flat, Vec<usize>)> = Vec::new();
            for layer in 0..count {
                let flat = self.along(seam, layer)?;
                match all.iter_mut().find(|(other, _)| is_same(other, &flat)) {
                    Some((_, layers)) => layers.push(layer),
                    None => all.push((flat, vec![layer])),
                }
            }
            Some(Join::Apart(all))
        };
        let Some(first) = self.spread(seam, 0, is_new) else {
            return apart();
        };
        let turned = |flat: Flat, by: Affine| -> Flat {
            flat.into_iter().map(|(p, lay)| (p, by * lay)).collect()
        };
        let lower = if layers[0].face == Face::Up {
            first
        } else {
            turned(first, OVER)
        };
        let line = self.line(seam, 0, &lower);
        let length: f64 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
        let is_close = |miss: f64| miss <= (FLAT * length).max(3.0);
        if count == 2 && own[0] == own[1] && own[0].len() == 1 {
            let upper = self.line(seam, 1, &lower);
            let (by, miss) = fit(&upper, &line, true);
            let fold = mirror_line(by, &line).filter(|_| is_close(miss));
            return match fold {
                Some(fold) => Some(Join::Folded {
                    upper: turned(lower.clone(), by),
                    lower,
                    fold,
                }),
                None => apart(),
            };
        }
        let mut out = vec![lower];
        for (layer, definition) in layers.iter().enumerate().skip(1) {
            let Some(flat) = self.spread(seam, layer, is_new) else {
                return apart();
            };
            let own = self.line(seam, layer, &flat);
            let (by, miss) = fit(&own, &line, definition.face == Face::Down);
            if !is_close(miss) {
                return apart();
            }
            out.push(turned(flat, by));
        }
        Some(Join::Stacked(out))
    }

    /// The pieces of a layer in a row along the seam, each opened out from the one before at the
    /// place where the seam goes on to it. Other seams between them are left open.
    fn along(&self, seam: &str, layer: usize) -> Option<Flat> {
        let mut ways: Vec<(usize, usize)> = Vec::new();
        for row in &self.seams[seam].places {
            if ways.last().is_none_or(|last| last.0 != row[layer].0) {
                ways.push(row[layer]);
            }
        }
        let mut flat = Flat::from([(ways.first()?.0, Affine::IDENTITY)]);
        for pair in ways.windows(2) {
            let ((from, _), (to, start)) = (pair[0], pair[1]);
            if flat.contains_key(&to) {
                continue;
            }
            let start = self.point((to, start));
            let shared = |seam: &&str| -> Vec<[(usize, usize); 2]> {
                let rows = self.seams[*seam].places.iter();
                let pair = |row: &Vec<(usize, usize)>| {
                    let find = |piece: usize| row.iter().copied().find(|p| p.0 == piece);
                    Some([find(from)?, find(to)?])
                };
                rows.filter_map(pair).collect()
            };
            let away = |rows: &Vec<[(usize, usize); 2]>| {
                let all = rows.iter().map(|[_, b]| self.point(*b).distance(start));
                all.fold(f64::INFINITY, f64::min)
            };
            let seams = self.sewn.iter().map(shared).filter(|rows| rows.len() > 1);
            let rows = seams.min_by(|a, b| away(a).total_cmp(&away(b)))?;
            let there: Vec<Point> = rows
                .iter()
                .map(|[a, _]| flat[&from] * self.point(*a))
                .collect();
            let here: Vec<Point> = rows.iter().map(|[_, b]| self.point(*b)).collect();
            flat.insert(to, fit(&here, &there, false).0);
        }
        Some(flat)
    }

    /// The two sides of a seam opened out, with right sides up. `None` when they do not lie flat.
    pub fn opened(&self, seam: &str) -> Option<Flat> {
        // Batting lies behind the fabric that it is sewn to.
        let layers = fabric_layers(self.design, &self.design.seams[seam]);
        let (first, last) = (layers.first()?.0, layers.last()?.0);
        let own: BTreeSet<usize> = [first, last]
            .into_iter()
            .flat_map(|l| self.layer(seam, l))
            .collect();
        self.flat(*self.layer(seam, first).first()?, &own)
    }
}

/// True when the same pieces lie the same way beside each other.
fn is_same(a: &Flat, b: &Flat) -> bool {
    let Some(by) = a
        .iter()
        .next()
        .and_then(|(p, lay)| Some(*b.get(p)? * lay.inverse()))
    else {
        return false;
    };
    let is_near = |a: Affine, b: Affine| {
        let pairs = a.as_coeffs().into_iter().zip(b.as_coeffs());
        pairs.into_iter().all(|(a, b)| (a - b).abs() < 1e-3)
    };
    a.len() == b.len()
        && a.iter()
            .all(|(p, lay)| b.get(p).is_some_and(|other| is_near(by * *lay, *other)))
}

/// The line that a mirroring keeps, with some points to its left. `None` when it also moves along
/// it.
fn mirror_line(by: Affine, left: &[Point]) -> Option<(Point, Vec2)> {
    let [a, b, _, _, x, y] = by.as_coeffs();
    let way = Vec2::from_angle(b.atan2(a) / 2.0);
    let shift = Vec2::new(x, y);
    if shift.dot(way).abs() > 10.0 {
        return None;
    }
    let at = (shift - way * shift.dot(way)) / 2.0;
    let side = left
        .iter()
        .map(|p| way.cross(p.to_vec2() - at))
        .sum::<f64>();
    Some((at.to_point(), if side >= 0.0 { way } else { -way }))
}

/// The ring of a patch where it lies on the piece that it is sewn onto.
pub(crate) fn lies(design: &Design, rings: &[Ring], operation: &Operation) -> Option<Vec<Point>> {
    let Operation::SewOn {
        piece, onto, at, ..
    } = operation
    else {
        return None;
    };
    let ring = rings.iter().find(|r| r.piece == *piece)?;
    let way = |piece: &str| {
        if design.pieces[piece].mirrored {
            -1.0
        } else {
            1.0
        }
    };
    let (patch, below) = (way(piece), way(onto));
    let place = |p: &seamwright_model::Point| {
        Point::new(below * (patch * p.x_mm + at.x_mm), p.y_mm + at.y_mm)
    };
    Some(ring.points.iter().map(place).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fit_turns_moves_and_turns_over() {
        let from = [(0.0, 0.0), (10.0, 0.0), (10.0, 4.0)].map(Point::from);
        let by = Affine::translate((3.0, -2.0)) * Affine::rotate(0.7);
        let to = from.map(|p| by * p);
        assert!(fit(&from, &to, false).1 < 1e-9);
        assert!(fit(&from, &to, true).1 > 1.0);
        let over = from.map(|p| by * OVER * p);
        assert!(fit(&from, &over, true).1 < 1e-9);
    }

    #[test]
    fn a_strip_is_folded_at_its_middle() {
        let right = [(10.0, 0.0), (10.0, 5.0)].map(Point::from);
        let left = [(0.0, 0.0), (0.0, 5.0)].map(Point::from);
        let (by, miss) = fit(&left, &right, true);
        assert!(miss < 1e-9);
        let (at, way) = mirror_line(by, &right).expect("a fold");
        assert!(
            (at.x - 5.0).abs() < 1e-9 && way.x.abs() < 1e-9,
            "{at:?} {way:?}"
        );
        assert!(way.y < 0.0, "the right edge is to its left");
    }
}
