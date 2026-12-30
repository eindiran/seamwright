//! Lines of stitching through a piece: along its marks, or in parallel rows over all that lies flat with it.

use kurbo::{Affine, Point, Vec2};

use crate::geometry::flat::lay_flat;
use crate::geometry::outline::{bounds, sewing_line};
use crate::{Design, Operation, Stitching};

/// The lines of some stitching on each piece that it goes over. `is_sewn` tells which seams are sewn by then.
pub(crate) fn lines<'a>(
    design: &'a Design,
    piece: &'a str,
    along: &Stitching,
    is_sewn: impl Fn(&str) -> bool,
) -> Vec<(&'a str, Vec<Point>)> {
    let (apart_mm, angle_deg) = match along {
        Stitching::Mark(name) => {
            let mark = design.panel_of(piece).and_then(|p| p.marks.get(name));
            return mark.map(|line| (piece, line.clone())).into_iter().collect();
        }
        Stitching::Rows {
            apart_mm,
            angle_deg,
        } => (*apart_mm, *angle_deg),
    };
    let flat = lay_flat(design, is_sewn).into_iter();
    let mut flat = flat.filter(|part| part.0.contains_key(piece));
    let Some(flat) = flat.next() else {
        return Vec::new();
    };
    // The angle is the one on the piece as it is drawn, and the middle row goes through the middle of the work.
    let own = flat.0[piece].inverse();
    let motions: Vec<(&str, Affine)> = flat.0.iter().map(|(p, m)| (*p, own * *m)).collect();
    let outline = |(piece, motion): &(&'a str, Affine)| -> Vec<Point> {
        let line = design.panel_of(piece).map_or_default(sewing_line);
        line.into_iter().map(|p| *motion * p).collect()
    };
    let (low, high) = bounds(&motions.iter().flat_map(outline).collect::<Vec<_>>());
    let middle = low.midpoint(high);
    let mut out = Vec::new();
    for one in &motions {
        let back = one.1.inverse();
        for row in rows(&outline(one), middle, apart_mm, angle_deg) {
            out.push((one.0, row.map(|p| back * p).to_vec()));
        }
    }
    out
}

/// Parallel lines over a shape, one of them through a place.
fn rows(shape: &[Point], through: Point, apart_mm: f64, angle_deg: f64) -> Vec<[Point; 2]> {
    /// Shorter ones, in a corner, are not sewn.
    const LEAST_MM: f64 = 2.0;
    let way = Vec2::from_angle(angle_deg.to_radians());
    let across = Vec2::new(-way.y, way.x);
    let place = |p: &Point| {
        let from = *p - through;
        (from.dot(way), from.dot(across) / apart_mm)
    };
    let places: Vec<(f64, f64)> = shape.iter().map(place).collect();
    let next = || places.iter().cycle().skip(1);
    let ends = |pick: fn(f64, f64) -> f64| places.iter().map(|p| p.1).reduce(pick).unwrap_or(0.0);
    let mut out = Vec::new();
    let mut number = ends(f64::min).ceil();
    while number <= ends(f64::max) {
        let sides = places.iter().zip(next());
        let crossed = sides.filter(|(a, b)| (a.1 > number) != (b.1 > number));
        let crossed = crossed.map(|(a, b)| a.0 + (number - a.1) / (b.1 - a.1) * (b.0 - a.0));
        let mut crossed: Vec<f64> = crossed.collect();
        crossed.sort_by(f64::total_cmp);
        for pair in crossed.as_chunks::<2>().0 {
            if pair[1] - pair[0] > LEAST_MM {
                out.push(pair.map(|along| through + way * along + across * (number * apart_mm)));
            }
        }
        number += 1.0;
    }
    out
}

/// The lines of a step that stitches, over the work as it is by then.
pub(crate) fn of_step(design: &Design, index: usize) -> Vec<(&str, Vec<Point>)> {
    let Operation::Stitch { piece, along } = &design.steps[index].operation else {
        return Vec::new();
    };
    let before = design.steps[..index].iter();
    let sewn: Vec<&str> = before
        .filter_map(|step| match &step.operation {
            Operation::Sew { seam } => Some(seam.as_str()),
            _ => None,
        })
        .collect();
    let of = |along| lines(design, piece, along, |seam| sewn.contains(&seam));
    along.iter().flat_map(of).collect()
}
