//! The shape of edges and outlines, as points along the sewing line.

use kurbo::{CubicBez, ParamCurveArclen, PathEl, Point, Shape, Vec2};
use seamwright_model::{Curve, Edge, Panel};

/// How far a flattened curve may lie from the true one. Well under the width of a pen line.
const FLATTEN_TOLERANCE_MM: f64 = 0.02;

/// One edge, flattened to a polyline from its `from` point to its `to` point.
#[derive(Debug, Clone)]
pub struct EdgeShape {
    pub points: Vec<Point>,
    pub length_mm: f64,
}

fn point(p: seamwright_model::Point) -> Point {
    Point::new(p.x_mm, p.y_mm)
}

impl EdgeShape {
    /// `None` when the edge names a point that the panel does not have.
    #[must_use]
    pub fn new(panel: &Panel, edge: &Edge) -> Option<Self> {
        let from = point(*panel.points.get(&edge.from)?);
        let to = point(*panel.points.get(&edge.to)?);
        Some(match edge.curve {
            Curve::Line => Self {
                points: vec![from, to],
                length_mm: from.distance(to),
            },
            Curve::Cubic {
                control_1,
                control_2,
            } => {
                let curve = CubicBez::new(from, point(control_1), point(control_2), to);
                let mut points = Vec::new();
                kurbo::flatten(
                    curve.path_elements(FLATTEN_TOLERANCE_MM),
                    FLATTEN_TOLERANCE_MM,
                    |el| {
                        if let PathEl::MoveTo(p) | PathEl::LineTo(p) = el {
                            points.push(p);
                        }
                    },
                );
                Self {
                    points,
                    length_mm: curve.arclen(1e-6),
                }
            }
        })
    }

    /// The point at a fraction of the length, and the unit direction of travel there.
    #[must_use]
    pub fn at(&self, fraction: f64) -> (Point, Vec2) {
        let lengths: Vec<f64> = self
            .points
            .windows(2)
            .map(|w| w[0].distance(w[1]))
            .collect();
        let mut left = fraction.clamp(0.0, 1.0) * lengths.iter().sum::<f64>();
        let last = lengths.len() - 1;
        for (i, length) in lengths.iter().enumerate() {
            if left <= *length || i == last {
                let (a, b) = (self.points[i], self.points[i + 1]);
                let share = if *length > 0.0 {
                    (left / length).min(1.0)
                } else {
                    0.0
                };
                return (a.lerp(b, share), unit(b - a));
            }
            left -= length;
        }
        (self.points[0], Vec2::ZERO)
    }

    /// The polyline between two fractions of the length.
    #[must_use]
    pub fn between(&self, start: f64, end: f64) -> Vec<Point> {
        let total: f64 = self.points.windows(2).map(|w| w[0].distance(w[1])).sum();
        let mut out = vec![self.at(start).0];
        let mut walked = 0.0;
        for w in self.points.windows(2) {
            walked += w[0].distance(w[1]);
            if walked > start * total + 1e-9 && walked < end * total - 1e-9 {
                out.push(w[1]);
            }
        }
        out.push(self.at(end).0);
        out
    }
}

pub(crate) fn unit(v: Vec2) -> Vec2 {
    if v.hypot() > 0.0 {
        v / v.hypot()
    } else {
        Vec2::ZERO
    }
}

/// The unit direction out of a counterclockwise outline, given the direction of travel.
pub(crate) fn outward(direction: Vec2) -> Vec2 {
    Vec2::new(direction.y, -direction.x)
}

/// The sewing line as one closed polygon, without a repeated last point.
pub(crate) fn sewing_line(panel: &Panel) -> Vec<Point> {
    let edges = panel.outline.iter().filter_map(|e| panel.edges.get(e));
    let mut out = Vec::new();
    for shape in edges.filter_map(|e| EdgeShape::new(panel, e)) {
        out.extend_from_slice(&shape.points[..shape.points.len() - 1]);
    }
    out
}

/// The area inside a polygon, positive when it runs counterclockwise.
#[must_use]
pub fn signed_area(polygon: &[Point]) -> f64 {
    let next = polygon.iter().cycle().skip(1);
    polygon
        .iter()
        .zip(next)
        .map(|(a, b)| a.to_vec2().cross(b.to_vec2()))
        .sum::<f64>()
        / 2.0
}

/// The first place where two sides of a polygon that are not neighbors meet.
pub(crate) fn self_crossing(polygon: &[Point]) -> Option<Point> {
    let n = polygon.len();
    let side = |i: usize| (polygon[i], polygon[(i + 1) % n]);
    for i in 0..n {
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if let Some(p) = crossing(side(i), side(j)) {
                return Some(p);
            }
        }
    }
    None
}

fn crossing(first: (Point, Point), second: (Point, Point)) -> Option<Point> {
    let (along_first, along_second) = (first.1 - first.0, second.1 - second.0);
    let cross = along_first.cross(along_second);
    if cross.abs() < 1e-12 {
        return None;
    }
    let between = second.0 - first.0;
    let on_first = between.cross(along_second) / cross;
    let on_second = between.cross(along_first) / cross;
    let is_inside = |share: f64| (0.0..=1.0).contains(&share);
    (is_inside(on_first) && is_inside(on_second)).then(|| first.0 + along_first * on_first)
}

/// Moves each side of a closed polygon outward by its own width and joins the results.
///
/// `sides[i]` runs from its point to the point of `sides[i + 1]`. A corner that would reach
/// far past the outline is cut off square.
pub(crate) fn offset(sides: &[(Point, f64)]) -> Vec<Point> {
    /// Longest corner, as a multiple of the wider allowance.
    const MITER_LIMIT: f64 = 4.0;
    // Sides without length have no direction to move in.
    let mut kept: Vec<(Point, f64)> = Vec::new();
    for (i, side) in sides.iter().enumerate() {
        if side.0.distance(sides[(i + 1) % sides.len()].0) > 1e-9 {
            kept.push(*side);
        }
    }
    let n = kept.len();
    let direction = |i: usize| unit(kept[(i + 1) % n].0 - kept[i].0);
    let mut out = Vec::new();
    for i in 0..n {
        let before = (i + n - 1) % n;
        let corner = kept[i].0;
        let (d0, d1) = (direction(before), direction(i));
        let (w0, w1) = (kept[before].1, kept[i].1);
        let (p0, p1) = (corner + outward(d0) * w0, corner + outward(d1) * w1);
        let cross = d0.cross(d1);
        if cross.abs() > 1e-6 {
            let tip = p0 + d0 * ((p1 - p0).cross(d1) / cross);
            if corner.distance(tip) <= MITER_LIMIT * w0.max(w1) + 1e-9 {
                out.push(tip);
                continue;
            }
            out.push(p0 + d0 * w1);
            out.push(p1 - d1 * w0);
        } else {
            // Straight on. A change of width makes a step in the cut line.
            out.push(p0);
            if p0.distance(p1) > 1e-9 {
                out.push(p1);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use proptest::prelude::*;

    use super::*;

    fn polygon(points: &[(f64, f64)]) -> Vec<Point> {
        points.iter().map(|&(x, y)| Point::new(x, y)).collect()
    }

    fn square() -> Vec<Point> {
        polygon(&[(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)])
    }

    #[test]
    fn a_quarter_circle_has_the_length_of_its_arc() {
        // The usual cubic for a quarter circle is 0.03 percent off the true arc.
        let k = 100.0 * 0.552_284_749_8;
        let at = |x_mm, y_mm| seamwright_model::Point { x_mm, y_mm };
        let edge = Edge {
            from: "a".into(),
            to: "b".into(),
            curve: Curve::Cubic {
                control_1: at(100.0, k),
                control_2: at(k, 100.0),
            },
        };
        let panel = Panel {
            material: String::new(),
            points: [("a".into(), at(100.0, 0.0)), ("b".into(), at(0.0, 100.0))].into(),
            edges: [("arc".into(), edge)].into(),
            outline: vec!["arc".into()],
            marks: [].into(),
        };
        let shape = EdgeShape::new(&panel, &panel.edges["arc"]).unwrap();
        assert!(
            (shape.length_mm - TAU * 25.0).abs() < 0.05,
            "{}",
            shape.length_mm
        );
        let (middle, direction) = shape.at(0.5);
        assert!((middle.x - middle.y).abs() < 0.05 && direction.x < 0.0 && direction.y > 0.0);
    }

    #[test]
    fn equal_allowances_grow_a_square_on_every_side() {
        let sides: Vec<_> = square().into_iter().map(|p| (p, 10.0)).collect();
        assert_eq!(
            offset(&sides),
            polygon(&[
                (-10.0, -10.0),
                (110.0, -10.0),
                (110.0, 110.0),
                (-10.0, 110.0)
            ])
        );
    }

    #[test]
    fn a_wider_side_moves_only_that_side() {
        let widths = [30.0, 10.0, 10.0, 10.0];
        let sides: Vec<_> = square().into_iter().zip(widths).collect();
        assert_eq!(
            offset(&sides),
            polygon(&[
                (-10.0, -30.0),
                (110.0, -30.0),
                (110.0, 110.0),
                (-10.0, 110.0)
            ])
        );
    }

    #[test]
    fn a_figure_eight_crosses_itself_and_a_square_does_not() {
        let eight = polygon(&[(0.0, 0.0), (100.0, 100.0), (100.0, 0.0), (0.0, 100.0)]);
        assert_eq!(self_crossing(&eight), Some(Point::new(50.0, 50.0)));
        assert_eq!(self_crossing(&square()), None);
    }

    fn distance_to_outline(from: Point, outline: &[Point]) -> f64 {
        let ends = outline.iter().cycle().skip(1);
        outline
            .iter()
            .zip(ends)
            .map(|(start, end)| {
                let side = *end - *start;
                let share = ((from - *start).dot(side) / side.hypot2()).clamp(0.0, 1.0);
                from.distance(start.lerp(*end, share))
            })
            .fold(f64::INFINITY, f64::min)
    }

    proptest! {
        /// Around any convex shape, the middle of each cut side is one allowance away, and no
        /// corner is closer than that.
        #[test]
        fn the_cut_line_keeps_its_distance(
            angles in prop::collection::btree_set(0_u32..720, 3..12),
            width in 1.0..30.0_f64,
        ) {
            let outline: Vec<Point> = angles
                .iter()
                .map(|a| Point::ORIGIN + Vec2::from_angle(f64::from(*a) / 720.0 * TAU) * 200.0)
                .collect();
            let sides: Vec<_> = outline.iter().map(|p| (*p, width)).collect();
            let cut = offset(&sides);
            prop_assert!(signed_area(&cut) > signed_area(&outline));
            for corner in &cut {
                prop_assert!(distance_to_outline(*corner, &outline) > width - 1e-6);
            }
            if cut.len() == outline.len() {
                for (i, a) in outline.iter().enumerate() {
                    let b = outline[(i + 1) % outline.len()];
                    let middle = a.midpoint(b) + outward(unit(b - *a)) * width;
                    prop_assert!((distance_to_outline(middle, &outline) - width).abs() < 1e-6);
                    prop_assert!(distance_to_outline(middle, &cut) < 1e-6);
                }
            }
        }
    }
}
