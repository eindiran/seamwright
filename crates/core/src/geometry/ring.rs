//! Pieces as rings of points that lie on each other along every seam, for whoever moves the work in
//! space.
//!
//! All coordinates have the right side of the piece facing the viewer, so a mirrored piece is turned
//! over already.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::Point;

use crate::geometry::cutline::{Cover, edge_covers};
use crate::geometry::outline::EdgeShape;
use crate::geometry::path::{Path, paths};
use crate::{Design, Seam};

/// The sewing line of a piece as a closed polygon, counterclockwise.
#[derive(Debug, Clone)]
pub struct Ring {
    pub piece: String,
    pub points: Vec<Point>,
    /// For the line from each point to the next one: its edge, and the fabric outside it.
    pub edges: Vec<String>,
    pub allowance_mm: Vec<f64>,
}

/// The points that a seam brings together: for each place along it, one point of each layer.
#[derive(Debug, Clone)]
pub struct SeamPoints {
    /// A piece, by its place in the list of rings, and a point of its ring.
    pub places: Vec<Vec<(usize, usize)>>,
    /// Where each place is, as a fraction of the seam.
    pub at: Vec<f64>,
}

/// A curve has a point each time it has turned by so much, so that a small circle stays round.
const BEND_DEG: f64 = 30.0;

type EdgeKey = (String, String);
/// An edge, and a fraction of it.
type Stop = (EdgeKey, f64);

/// Points with about this distance along all edges. The design must have no structure errors.
#[must_use]
pub fn rings(design: &Design, step_mm: f64) -> (Vec<Ring>, BTreeMap<String, SeamPoints>) {
    let mut stops: BTreeMap<EdgeKey, Vec<f64>> = BTreeMap::new();
    for (name, piece) in &design.pieces {
        for edge in &design.panels[&piece.panel].outline {
            stops.insert((name.clone(), edge.clone()), vec![0.0, 1.0]);
        }
    }
    let shape = |(piece, edge): &EdgeKey| {
        let panel = design.panel_of(piece)?;
        EdgeShape::new(panel, panel.edges.get(edge)?)
    };
    let shapes: BTreeMap<EdgeKey, EdgeShape> = stops
        .keys()
        .filter_map(|key| Some((key.clone(), shape(key)?)))
        .collect();
    // A stop close to another one would make a sliver of a triangle, so it moves there.
    let mut add = |key: &EdgeKey, at: f64, apart_mm: f64| -> f64 {
        let near = 0.3 * apart_mm / shapes[key].length_mm.max(1e-9);
        let known = stops
            .get_mut(key)
            .expect("every edge of an outline is known");
        let closest = known
            .iter()
            .copied()
            .min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()));
        if let Some(close) = closest.filter(|c| (c - at).abs() <= near) {
            return close;
        }
        known.push(at);
        at
    };
    let mut on_edges: BTreeMap<&str, (Vec<Vec<Stop>>, Vec<f64>)> = BTreeMap::new();
    for (name, seam) in &design.seams {
        let paths = paths(design, seam);
        let at = places(seam, &paths, step_mm);
        // The points of a small circle are closer than the others.
        let length = paths.first().map_or(0.0, |p| p.length_mm);
        #[expect(clippy::cast_precision_loss, reason = "a seam has some hundred places")]
        let apart_mm = step_mm.min(length / (at.len() - 1).max(1) as f64);
        let row = |f: &f64| {
            paths
                .iter()
                .filter_map(|path| {
                    let leg = path.leg_at(*f)?;
                    let key = (leg.run.piece.clone(), leg.run.edge.clone());
                    let stop = add(&key, leg.on_edge(*f), apart_mm);
                    Some((key, stop))
                })
                .collect()
        };
        on_edges.insert(name, (at.iter().map(row).collect(), at));
    }
    let rows = on_edges.values().flat_map(|(rows, _)| rows);
    let in_seams: BTreeSet<EdgeKey> = rows.flatten().map(|(key, _)| key.clone()).collect();
    // What no seam has divided, such as a hem, gets points as well.
    for (key, known) in &mut stops {
        known.sort_by(f64::total_cmp);
        let length = shapes[key].length_mm;
        // In a seam, a point needs its partner on the other layers.
        let bends = if in_seams.contains(key) {
            0.0
        } else {
            shapes[key].bend_deg() / BEND_DEG
        };
        let between = known.windows(2).flat_map(|w| {
            let count = (w[1] - w[0]) * (length / step_mm).max(bends);
            let count = count.round().max(1.0);
            let part = (w[1] - w[0]) / count;
            (1..64)
                .take_while(move |i| f64::from(*i) < count)
                .map(move |i| w[0] + f64::from(i) * part)
        });
        let between: Vec<f64> = between.collect();
        known.extend(between);
        known.sort_by(f64::total_cmp);
    }
    let mut index: BTreeMap<(EdgeKey, u64), usize> = BTreeMap::new();
    let mut out = Vec::new();
    for (name, piece) in &design.pieces {
        out.push(ring(
            design,
            name,
            piece.mirrored,
            &stops,
            &shapes,
            &mut index,
        ));
    }
    let number: BTreeMap<&str, usize> = design.pieces.keys().map(String::as_str).zip(0..).collect();
    let rows = on_edges.into_iter().map(|(name, (rows, at))| {
        let of_row = |row: Vec<Stop>| {
            let place = |(key, stop): Stop| (number[key.0.as_str()], index[&(key, stop.to_bits())]);
            row.into_iter().map(place).collect()
        };
        let places = rows.into_iter().map(of_row).collect();
        (name.to_owned(), SeamPoints { places, at })
    });
    (out, rows.collect())
}

/// Where the points of a seam are: evenly, and at each joint, gap, and strap.
fn places(seam: &Seam, paths: &[Path], step_mm: f64) -> Vec<f64> {
    let length = paths.first().map_or(0.0, |p| p.length_mm).max(1e-9);
    let bend = |path: &Path| {
        let legs = path.legs.iter();
        let bends = legs.map(|leg| leg.shape.bend_deg() * (leg.run.end - leg.run.start).abs());
        bends.sum::<f64>() / BEND_DEG
    };
    let bends = paths.iter().map(bend).fold(0.0, f64::max);
    let count = (length / step_mm).max(bends).round().clamp(2.0, 400.0);
    let joints = paths.iter().flat_map(Path::joints);
    let gap = seam.opening.into_iter().flat_map(|(a, b)| [a, b]);
    let fixed = joints.chain(gap).chain([0.0, 1.0]);
    let mut fixed: Vec<f64> = fixed.collect();
    fixed.sort_by(f64::total_cmp);
    fixed.dedup_by(|a, b| (*a - *b).abs() * length < 0.3 * step_mm);
    let mut out = Vec::new();
    for w in fixed.windows(2) {
        let parts = ((w[1] - w[0]) * count).round().max(1.0);
        out.extend(
            (0..400)
                .map(f64::from)
                .take_while(|i| *i < parts)
                .map(|i| w[0] + (w[1] - w[0]) * i / parts),
        );
    }
    out.push(1.0);
    out
}

fn ring(
    design: &Design,
    name: &str,
    mirrored: bool,
    stops: &BTreeMap<EdgeKey, Vec<f64>>,
    shapes: &BTreeMap<EdgeKey, EdgeShape>,
    index: &mut BTreeMap<(EdgeKey, u64), usize>,
) -> Ring {
    let mut ring = Ring {
        piece: name.to_owned(),
        points: Vec::new(),
        edges: Vec::new(),
        allowance_mm: Vec::new(),
    };
    let outline = &design.panels[&design.pieces[name].panel].outline;
    let mut last: Vec<(EdgeKey, u64)> = Vec::new();
    for edge in outline {
        let key = (name.to_owned(), edge.clone());
        let covers = edge_covers(design, name, edge);
        for pair in stops[&key].windows(2) {
            let point = shapes[&key].at(pair[0]).0;
            // The end of one edge is the start of the next.
            for end in last.drain(..) {
                index.insert(end, ring.points.len());
            }
            index.insert((key.clone(), pair[0].to_bits()), ring.points.len());
            ring.points.push(Point {
                x: point.x,
                y: point.y,
            });
            ring.edges.push(edge.clone());
            let middle = f64::midpoint(pair[0], pair[1]);
            let cover = covers.iter().find(|(a, b, _)| *a <= middle && middle <= *b);
            ring.allowance_mm
                .push(cover.map_or(0.0, |(_, _, c): &(f64, f64, Cover)| c.width_mm()));
        }
        last.push((key, 1.0_f64.to_bits()));
    }
    for end in last {
        index.insert(end, 0);
    }
    if mirrored {
        turn_over(&mut ring, name, index);
    }
    ring
}

/// The same ring seen from the other side, again counterclockwise.
fn turn_over(ring: &mut Ring, name: &str, index: &mut BTreeMap<(EdgeKey, u64), usize>) {
    let count = ring.points.len();
    ring.points.reverse();
    for p in &mut ring.points {
        p.x = -p.x;
    }
    // The line from a point to the next one now starts at its former end.
    ring.edges.reverse();
    ring.edges.rotate_left(1);
    ring.allowance_mm.reverse();
    ring.allowance_mm.rotate_left(1);
    for ((key, _), place) in index.iter_mut() {
        if key.0 == name {
            *place = count - 1 - *place;
        }
    }
}
