//! Ways over work that is sewn together: around a tube at some place of it, and from there to an
//! opening.
//!
//! The ways go straight across each piece, and from piece to piece at places along the seams.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::{Affine, Point, Vec2};

use crate::geometry::outline::{EdgeShape, distance_to, outward};
use crate::geometry::path::{Leg, Path, paths};
use crate::{Design, EdgeName, Seam};

/// The quilted top that a piece belongs to. It is one piece of fabric with what it is quilted to.
#[derive(Default)]
pub(crate) struct Quilted<'a> {
    /// The piece that the top goes by, as it is drawn.
    pub name: &'a str,
    /// The pieces of the top, each with its motion to where it lies beside that one.
    pub top: BTreeMap<&'a str, Affine>,
    /// The layers below it.
    pub below: BTreeSet<&'a str>,
}

impl<'a> Quilted<'a> {
    fn whole(&self, piece: &'a str) -> (&'a str, Affine) {
        let motion = self.top.get(piece);
        motion.map_or((piece, Affine::IDENTITY), |motion| (self.name, *motion))
    }
}

struct Node<'a> {
    piece: &'a str,
    at: Point,
    /// The unit direction out of the piece.
    out: Vec2,
    seam: &'a str,
    /// The same number for what a seam brings together.
    place: usize,
}

pub(crate) struct Surface<'a> {
    nodes: Vec<Node<'a>>,
}

/// The shortest ways from some start: how long the way to each node is, and the node before it.
struct Ways {
    length_mm: Vec<f64>,
    before: Vec<Option<usize>>,
}

/// Where a leg comes closest to a place of its piece, as a fraction of the layer.
fn closest(leg: &Leg, place: Point) -> Option<f64> {
    const PARTS: u32 = 64;
    let width = leg.end - leg.begin;
    let inside = (0..=PARTS).map(|i| f64::from(i).clamp(0.01, 63.99) / f64::from(PARTS));
    let away = |f: f64| (leg.shape.at(leg.on_edge(f)).0).distance(place);
    let places = inside.map(|share| leg.begin + share * width);
    places.min_by(|a, b| away(*a).total_cmp(&away(*b)))
}

impl<'a> Surface<'a> {
    /// `is_open` tells which seams have their opening still open. The ways are most exact near one place
    /// of a piece.
    pub fn new(
        design: &'a Design,
        sewn: impl Iterator<Item = &'a str>,
        is_open: impl Fn(&str) -> bool,
        near: (&str, &[Point]),
        quilted: &Quilted<'a>,
    ) -> Self {
        const STEP_MM: f64 = 25.0;
        let mut nodes: Vec<Node> = Vec::new();
        let mut place = 0;
        for name in sewn {
            let seam = &design.seams[name];
            if seam.kind.is_within_piece() {
                continue;
            }
            let paths = paths(design, seam);
            let length = paths.first().map_or(0.0, |p| p.length_mm);
            let gap = seam.opening.filter(|_| is_open(name));
            // Between 4 and 16 places are enough for a rating.
            let count = (4..=16_u32)
                .find(|n| f64::from(*n) * STEP_MM >= length)
                .unwrap_or(16);
            let even = (0..count).map(|i| (f64::from(i) + 0.5) / f64::from(count));
            let legs = paths.iter().flat_map(|p| &p.legs);
            let closest = legs
                .filter(|leg| leg.run.piece == near.0)
                .filter_map(|leg| closest(leg, middle(near.1)));
            for at in even.chain(closest) {
                if gap.is_some_and(|(start, end)| start < at && at < end) {
                    continue;
                }
                place += 1;
                let legs = paths.iter().filter_map(|p| p.leg_at(at));
                let is_in = |leg: &&Leg| !quilted.below.contains(leg.run.piece.as_str());
                let legs: Vec<&Leg> = legs.filter(is_in).collect();
                // A seam within a quilted top is no edge of it.
                let is_inside = |leg: &&Leg| quilted.top.contains_key(leg.run.piece.as_str());
                if legs.iter().all(is_inside) {
                    continue;
                }
                for leg in legs {
                    let (point, along) = leg.shape.at(leg.on_edge(at));
                    let (piece, motion) = quilted.whole(&leg.run.piece);
                    let out = motion * (point + outward(along)) - motion * point;
                    nodes.push(Node {
                        piece,
                        at: motion * point,
                        out,
                        seam: name,
                        place,
                    });
                }
            }
        }
        Self { nodes }
    }

    /// The nodes that can be reached straight from each node, and how far they are. `passes` tells
    /// whether a way may go over a place of a piece.
    fn links(&self, passes: &dyn Fn(&str, Point) -> bool) -> Vec<Vec<(usize, f64)>> {
        let mut links = vec![Vec::new(); self.nodes.len()];
        let open: Vec<bool> = self.nodes.iter().map(|n| passes(n.piece, n.at)).collect();
        for (i, a) in self.nodes.iter().enumerate().filter(|(i, _)| open[*i]) {
            for (j, b) in self.nodes.iter().enumerate().skip(i + 1) {
                let is_same_place = a.place == b.place;
                let is_near = is_same_place || a.piece == b.piece;
                if !open[j] || !is_near || !(is_same_place || passes(a.piece, a.at.midpoint(b.at)))
                {
                    continue;
                }
                let length = if is_same_place {
                    0.0
                } else {
                    a.at.distance(b.at)
                };
                links[i].push((j, length));
                links[j].push((i, length));
            }
        }
        links
    }

    /// The shortest ways from some nodes, that have a length already. None goes across `closed`.
    fn ways(
        &self,
        from: &[(usize, f64)],
        links: &[Vec<(usize, f64)>],
        closed: Option<&str>,
    ) -> Ways {
        let count = self.nodes.len();
        let mut ways = Ways {
            length_mm: vec![f64::INFINITY; count],
            before: vec![None; count],
        };
        for (node, length) in from {
            ways.length_mm[*node] = ways.length_mm[*node].min(*length);
        }
        let mut left: BTreeSet<usize> = (0..count).collect();
        while let Some(next) = left
            .iter()
            .copied()
            .min_by(|a, b| ways.length_mm[*a].total_cmp(&ways.length_mm[*b]))
        {
            if ways.length_mm[next].is_infinite() {
                break;
            }
            left.remove(&next);
            let here = &self.nodes[next];
            for (other, length) in &links[next] {
                let is_across = self.nodes[*other].place != here.place;
                if is_across && Some(here.piece) == closed {
                    continue;
                }
                if ways.length_mm[next] + length < ways.length_mm[*other] {
                    ways.length_mm[*other] = ways.length_mm[next] + length;
                    ways.before[*other] = Some(next);
                }
            }
        }
        ways
    }

    /// How far each node is from an opening.
    fn depths(&self, opening: &Opening) -> Vec<f64> {
        let nodes = self.nodes.iter().enumerate();
        let start = nodes.map(|(i, n)| (i, opening.distance(n.piece, n.at)));
        let start: Vec<(usize, f64)> = start.filter(|(_, d)| d.is_finite()).collect();
        self.ways(&start, &self.links(&|_, _| true), None).length_mm
    }

    /// How far each of some places of a piece is from an opening.
    fn depth(&self, opening: &Opening, depths: &[f64], piece: &str, at: Point) -> f64 {
        let over = self.nodes.iter().zip(depths);
        let over = over.filter(|(n, _)| n.piece == piece);
        let over = over.map(|(n, depth)| depth + n.at.distance(at));
        over.fold(opening.distance(piece, at), f64::min)
    }

    /// The tubes between some openings and some places of a piece. There is none where the work can be
    /// spread flat, or does not reach the opening.
    pub fn tubes(&self, openings: &[Opening], piece: &str, places: &[Point]) -> Vec<Tube<'a>> {
        let tubes = openings.iter().filter_map(|o| self.tube(o, piece, places));
        let mut tubes: Vec<Tube> = tubes.collect();
        // The way around at the place is the same from every opening. The shortest one found is it.
        let around = tubes
            .iter()
            .map(|t| t.around_mm)
            .fold(f64::INFINITY, f64::min);
        for tube in &mut tubes {
            tube.around_mm = around.min(tube.opening_mm);
        }
        tubes
    }

    fn tube(&self, opening: &Opening, piece: &str, places: &[Point]) -> Option<Tube<'a>> {
        /// The way around may dip below the place by this much.
        const BELOW_MM: f64 = 30.0;
        /// Flat work spreads by twice pi for each millimeter away from its opening. What spreads by less
        /// than half of that stands up as a tube or a dome.
        const SPREADS: f64 = std::f64::consts::PI;
        let depths = self.depths(opening);
        let depth_of = |piece: &str, at: Point| self.depth(opening, &depths, piece, at);
        let depth = places
            .iter()
            .map(|p| depth_of(piece, *p))
            .fold(0.0, f64::max);
        if !depth.is_finite() {
            return None;
        }
        let middle = middle(places);
        let level = depth_of(piece, middle);
        let links = self.links(&|piece, at| depth_of(piece, at) <= level + BELOW_MM);
        let around = self.around(piece, middle, &links);
        // Behind a gap, the work can be much wider than the way in.
        let is_tube = |length: f64| {
            opening.is_gap || (opening.around_mm - length).abs() <= SPREADS * level + BELOW_MM
        };
        let (around_mm, seams) = match around {
            Some((length, _)) if !is_tube(length) => return None,
            Some(found) => found,
            None if opening.is_gap => (f64::INFINITY, BTreeSet::new()),
            None => return None,
        };
        Some(Tube {
            around_mm,
            opening_mm: opening.around_mm,
            depth_mm: depth,
            seams,
        })
    }

    /// How far it is around the work at a place of a piece, and the seams on the way. `None` when no
    /// way leads around.
    fn around(
        &self,
        piece: &str,
        at: Point,
        links: &[Vec<(usize, f64)>],
    ) -> Option<(f64, BTreeSet<&'a str>)> {
        /// The way leaves the place in one direction and comes back from about the other side.
        const OPPOSITE: f64 = -0.9;
        /// It crosses the seams there at 40 degrees or more. A flatter way runs up a seam that is near,
        /// and back down on its other side.
        const CROSSES: f64 = 0.64;
        let crosses = |(i, n): &(usize, &Node)| {
            let way: Vec2 = n.at - at;
            n.piece == piece
                && !links[*i].is_empty()
                && way.dot(n.out).abs() >= CROSSES * way.hypot()
        };
        let beside: Vec<(usize, Vec2)> = (self.nodes.iter().enumerate())
            .filter(crosses)
            .map(|(i, n)| (i, n.at - at))
            .collect();
        let mut best: Option<(f64, BTreeSet<&str>)> = None;
        for (out, first) in &beside {
            let ways = self.ways(&[(*out, first.hypot())], links, Some(piece));
            for (back, last) in beside.iter().filter(|(i, _)| i != out) {
                let is_opposite = first.dot(*last) <= OPPOSITE * first.hypot() * last.hypot();
                let length = ways.length_mm[*back] + last.hypot();
                if is_opposite && length < best.as_ref().map_or(f64::INFINITY, |b| b.0) {
                    let chain = std::iter::successors(Some(*back), |node| ways.before[*node]);
                    best = Some((length, chain.map(|n| self.nodes[n].seam).collect()));
                }
            }
        }
        best
    }
}

/// A way into the work: open edges that run on from each other, or a gap in a seam.
pub(crate) struct Opening<'a> {
    lines: Vec<(&'a str, Vec<Point>)>,
    around_mm: f64,
    is_gap: bool,
}

/// The part of the work between an opening and some place.
pub(crate) struct Tube<'a> {
    /// Where it is narrowest, the opening included.
    pub around_mm: f64,
    opening_mm: f64,
    /// From the opening to the place.
    pub depth_mm: f64,
    /// The seams that the way around crosses.
    pub seams: BTreeSet<&'a str>,
}

impl<'a> Opening<'a> {
    pub fn of_edges(design: &'a Design, edges: &[EdgeName], around_mm: f64) -> Self {
        let line = |e: &EdgeName| {
            let (name, piece) = design.pieces.get_key_value(&e.piece)?;
            let panel = design.panels.get(&piece.panel)?;
            let shape = EdgeShape::new(panel, panel.edges.get(&e.edge)?)?;
            Some((name.as_str(), shape.points))
        };
        Self {
            lines: edges.iter().filter_map(line).collect(),
            around_mm,
            is_gap: false,
        }
    }

    pub fn of_gap(design: &'a Design, seam: &'a Seam) -> Option<Self> {
        let (start, end) = seam.opening?;
        let paths = paths(design, seam);
        let gap = (end - start) * paths.first()?.length_mm;
        let middle = f64::midpoint(start, end);
        let line = |path: &Path<'a>| {
            let leg = path.leg_at(middle)?;
            let ends = [start, middle, end].map(|f| leg.shape.at(leg.on_edge(f)).0);
            Some((leg.run.piece.as_str(), ends.to_vec()))
        };
        Some(Self {
            lines: paths.iter().filter_map(line).collect(),
            around_mm: 2.0 * gap,
            is_gap: true,
        })
    }

    /// With the places of a quilted top where that is drawn.
    pub fn on(mut self, quilted: &Quilted<'a>) -> Self {
        for (piece, line) in &mut self.lines {
            let (whole, motion) = quilted.whole(piece);
            *piece = whole;
            for place in line {
                *place = motion * *place;
            }
        }
        self
    }

    /// Straight across a piece that lies at the opening.
    fn distance(&self, piece: &str, at: Point) -> f64 {
        let here = self.lines.iter().filter(|(p, _)| *p == piece);
        here.map(|(_, line)| distance_to(line, at))
            .fold(f64::INFINITY, f64::min)
    }
}

fn middle(places: &[Point]) -> Point {
    let count = u32::try_from(places.len().max(1)).unwrap_or(u32::MAX);
    let sum = places.iter().fold(Vec2::ZERO, |sum, p| sum + p.to_vec2());
    (sum / f64::from(count)).to_point()
}
