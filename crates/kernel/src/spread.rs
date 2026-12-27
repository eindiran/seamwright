//! How far the work goes on beside a stitch, when it is spread out: straight across each piece, and over
//! the seams that are sewn.

use std::collections::BTreeMap;

use kurbo::{Point, Vec2};
use seamwright_model::{Design, SeamKind};

use crate::order::Work;
use crate::outline::distance_to;
use crate::ring::{SeamPoints, rings};

/// Over more seams than this, a way is not followed.
const SEAMS: usize = 24;

/// The outlines of all pieces with their right sides up, and what each seam brings together.
pub(crate) struct Outlines {
    names: Vec<String>,
    polygons: Vec<Vec<Point>>,
    seams: BTreeMap<String, SeamPoints>,
}

/// A short part of a seam on one of its layers.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Side {
    piece: usize,
    from: Point,
    to: Point,
    /// The unit direction into the piece.
    into: Vec2,
}

impl Outlines {
    pub fn new(design: &Design) -> Self {
        /// Close enough for the curves of an armhole.
        const STEP_MM: f64 = 15.0;
        let (rings, seams) = rings(design, STEP_MM);
        let polygon = |points: &[seamwright_model::Point]| {
            points.iter().map(|p| Point::new(p.x_mm, p.y_mm)).collect()
        };
        Self {
            polygons: rings.iter().map(|r| polygon(&r.points)).collect(),
            names: rings.into_iter().map(|r| r.piece).collect(),
            seams,
        }
    }

    /// The parts of a seam, with one side for each layer that is in it there.
    pub fn sides(&self, seam: &str) -> Vec<(f64, Vec<Side>)> {
        let points = &self.seams[seam];
        let part = |k: usize| {
            let (here, next) = (&points.places[k], &points.places[k + 1]);
            let sides = here.iter().zip(next).filter_map(|(a, b)| self.side(*a, *b));
            (
                f64::midpoint(points.at[k], points.at[k + 1]),
                sides.collect(),
            )
        };
        (0..points.places.len().saturating_sub(1))
            .map(part)
            .collect()
    }

    pub fn is_of(&self, side: &Side, piece: &str) -> bool {
        self.names[side.piece] == piece
    }

    fn side(&self, (piece, i): (usize, usize), (other, j): (usize, usize)) -> Option<Side> {
        let ring = &self.polygons[piece];
        if piece != other || ring[i] == ring[j] {
            return None;
        }
        let along = (ring[j] - ring[i]).normalize();
        // A ring has its piece to the left.
        let left = Vec2::new(-along.y, along.x);
        let is_ahead = (j + ring.len() - i) % ring.len() <= ring.len() / 2;
        Some(Side {
            piece,
            from: ring[i],
            to: ring[j],
            into: if is_ahead { left } else { -left },
        })
    }
}

/// The work as it is sewn by now.
pub(crate) struct Spread<'o> {
    outlines: &'o Outlines,
    /// For each piece: its sewn lines, with the sides that the cloth goes on to from there.
    over: Vec<Vec<(Side, Vec<Side>)>>,
}

impl<'o> Spread<'o> {
    pub fn new(outlines: &'o Outlines, work: &Work, design: &Design) -> Self {
        let mut over = vec![Vec::new(); outlines.names.len()];
        // A binding is the edge of what it holds together.
        let is_bound = |name: &&&str| design.seams[**name].kind == SeamKind::Bound;
        for name in work.sewn.iter().filter(|name| !is_bound(name)) {
            let gap = design.seams[*name].opening;
            let gap = gap.filter(|_| !work.closed.contains(name));
            for (at, sides) in outlines.sides(name) {
                if gap.is_some_and(|(start, end)| start < at && at < end) {
                    continue;
                }
                for (i, side) in sides.iter().enumerate() {
                    let others = sides.iter().enumerate().filter(|(j, _)| *j != i);
                    over[side.piece].push((*side, others.map(|(_, other)| *other).collect()));
                }
            }
        }
        Self { outlines, over }
    }

    /// How far the work goes on from a side of a seam, away from the seam. Infinite for a closed form,
    /// where the way comes back.
    pub fn beside(&self, side: &Side) -> f64 {
        let start = side.from.midpoint(side.to) + NEAR_MM * side.into;
        NEAR_MM + self.ahead(side.piece, start, side.into, &mut Vec::new())
    }

    /// How far it goes on from a place of a piece, seen from the right side, in some direction.
    pub fn from(&self, piece: &str, place: Point, way: Vec2) -> f64 {
        let number = self.outlines.names.iter().position(|name| name == piece);
        number.map_or(0.0, |i| {
            self.ahead(i, place, way.normalize(), &mut Vec::new())
        })
    }

    fn ahead(&self, piece: usize, start: Point, way: Vec2, passed: &mut Vec<usize>) -> f64 {
        if passed.contains(&piece) || passed.len() > SEAMS {
            return f64::INFINITY;
        }
        let polygon = &self.outlines.polygons[piece];
        let next = polygon.iter().cycle().skip(1);
        let hits = polygon.iter().zip(next);
        let hits = hits.filter_map(|(a, b)| hit(start, way, *a, *b));
        let Some(edge) = hits.filter(|t| *t > 1e-6).min_by(f64::total_cmp) else {
            return 0.0;
        };
        let end = start + way * edge;
        let away = |side: &Side| distance_to(&[side.from, side.to], end);
        let sewn = self.over[piece].iter();
        let closest = sewn.min_by(|a, b| away(&a.0).total_cmp(&away(&b.0)));
        let Some((side, others)) = closest.filter(|(side, _)| away(side) < NEAR_MM) else {
            return edge;
        };
        // Beyond the seam the way goes on at the same angle to it.
        let along = (side.to - side.from).normalize();
        let share = (end - side.from).dot(along) / side.from.distance(side.to);
        passed.push(piece);
        let mut furthest = 0.0_f64;
        for other in others {
            let start = other.from.lerp(other.to, share.clamp(0.0, 1.0)) + NEAR_MM * other.into;
            let ahead = (other.to - other.from).normalize() * way.dot(along);
            let way = ahead - other.into * way.dot(side.into);
            furthest = furthest.max(self.ahead(other.piece, start, way, passed));
        }
        passed.pop();
        edge + NEAR_MM + furthest
    }
}

/// A way starts this far beside a seam, and ends at one that is this close.
const NEAR_MM: f64 = 0.6;

/// How far a way goes until it crosses a line.
fn hit(start: Point, way: Vec2, a: Point, b: Point) -> Option<f64> {
    let line = b - a;
    let cross = way.cross(line);
    if cross.abs() < 1e-12 {
        return None;
    }
    let to = a - start;
    let (t, share) = (to.cross(line) / cross, to.cross(way) / cross);
    (t > 0.0 && (0.0..=1.0).contains(&share)).then_some(t)
}
