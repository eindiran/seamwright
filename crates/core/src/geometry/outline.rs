//! The shape of edges and outlines, as points along the sewing line.

use kurbo::{BezPath, CubicBez, ParamCurveArclen, ParamCurveNearest, PathEl, Point, Shape, Vec2};

use crate::{Curve, Design, Edge, Panel};

/// Edges that meet at this angle or closer to straight look like one edge.
pub(crate) const SMOOTH_DEG: f64 = 15.0;

/// How far a flattened curve may lie from the true one. Well under the width of a pen line.
const FLATTEN_TOLERANCE_MM: f64 = 0.02;
/// Points closer than this are one point. Rounding decides which way a shorter line runs.
const SAME_POINT_MM: f64 = 1e-4;

/// One edge, flattened to a polyline from its `from` point to its `to` point.
#[derive(Debug, Clone)]
pub struct EdgeShape {
    pub points: Vec<Point>,
    pub length_mm: f64,
    /// Unit directions of travel at the first and the last point.
    pub end_directions: [Vec2; 2],
}

impl EdgeShape {
    /// `None` when the edge names a point that the panel does not have.
    #[must_use]
    pub fn new(panel: &Panel, edge: &Edge) -> Option<Self> {
        let from = *panel.points.get(&edge.from)?;
        let to = *panel.points.get(&edge.to)?;
        let end_directions = end_directions(from, edge.curve, to);
        Some(match edge.curve {
            Curve::Line => Self {
                points: vec![from, to],
                length_mm: from.distance(to),
                end_directions,
            },
            Curve::Cubic {
                control_1,
                control_2,
            } => {
                let curve = CubicBez::new(from, control_1, control_2, to);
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
                // Flattening can put its last step right before the end.
                points.dedup_by(|next, kept| next.distance(*kept) < SAME_POINT_MM);
                if points.len() > 1 {
                    points.pop();
                }
                points.push(to);
                Self {
                    points,
                    length_mm: curve.arclen(1e-9),
                    end_directions,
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

    /// How far the direction of travel turns from one end to the other, in degrees.
    pub(crate) fn bend_deg(&self) -> f64 {
        let ways: Vec<Vec2> = self.points.windows(2).map(|w| w[1] - w[0]).collect();
        let turn = |w: &[Vec2]| w[0].cross(w[1]).atan2(w[0].dot(w[1])).abs();
        ways.windows(2).map(turn).sum::<f64>().to_degrees()
    }

    /// True when a fraction of the length is more than a distance away from both ends.
    pub(crate) fn is_inside(&self, fraction: f64, distance_mm: f64) -> bool {
        fraction * self.length_mm > distance_mm && (1.0 - fraction) * self.length_mm > distance_mm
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

/// The length of an edge between two places.
#[must_use]
pub fn curve_length(from: Point, curve: Curve, to: Point) -> f64 {
    match curve {
        Curve::Line => from.distance(to),
        Curve::Cubic {
            control_1,
            control_2,
        } => CubicBez::new(from, control_1, control_2, to).arclen(1e-9),
    }
}

/// The unit directions of an edge where it leaves its first point and where it arrives at its last one.
#[must_use]
pub fn end_directions(from: Point, curve: Curve, to: Point) -> [Vec2; 2] {
    let mut stops = vec![from, to];
    if let Curve::Cubic {
        control_1,
        control_2,
    } = curve
    {
        stops.splice(1..1, [control_1, control_2]);
    }
    // A control point on top of an end gives no direction there. The next one does.
    let leaving = stops.iter().map(|p| *p - from).find(|v| v.hypot() > 1e-9);
    let arriving = stops
        .iter()
        .rev()
        .map(|p| to - *p)
        .find(|v| v.hypot() > 1e-9);
    [leaving, arriving].map(|v| unit(v.unwrap_or_default()))
}

/// The angle inside the outline at each point where one edge follows another, in degrees. It is
/// 180 where the edges run on smoothly, and more where the outline turns inward.
#[must_use]
pub fn corner_angles(panel: &Panel) -> Vec<(String, f64)> {
    let edge = |name: &String| {
        panel
            .edges
            .get(name)
            .and_then(|e| Some((e, EdgeShape::new(panel, e)?)))
    };
    let next = panel.outline.iter().cycle().skip(1);
    let corner = |(before, after): (&String, &String)| {
        let ((before, shape), (after, next_shape)) = (edge(before)?, edge(after)?);
        let (arriving, leaving) = (shape.end_directions[1], next_shape.end_directions[0]);
        let turn = arriving.cross(leaving).atan2(arriving.dot(leaving));
        (before.to == after.from).then(|| (before.to.clone(), 180.0 - turn.to_degrees()))
    };
    panel.outline.iter().zip(next).filter_map(corner).collect()
}

/// The distance from a place to a polyline.
pub(crate) fn distance_to(line: &[Point], from: Point) -> f64 {
    let to_part = |w: &[Point]| {
        let along = w[1] - w[0];
        let share = (from - w[0]).dot(along) / along.hypot2().max(1e-9);
        from.distance(w[0].lerp(w[1], share.clamp(0.0, 1.0)))
    };
    line.windows(2).map(to_part).fold(f64::INFINITY, f64::min)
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

/// The area of a piece without its allowances.
pub(crate) fn area_of(design: &Design, piece: &str) -> f64 {
    let panel = design.panel_of(piece);
    panel.map_or(0.0, |p| signed_area(&sewing_line(p)).abs())
}

/// The first place where two sides of a polygon that are not neighbors meet.
pub(crate) fn self_crossing(polygon: &[Point]) -> Option<Point> {
    // Around a side without length, the two sides that touch are not neighbors.
    let mut polygon = polygon.to_vec();
    polygon.dedup_by(|next, kept| next.distance(*kept) < SAME_POINT_MM);
    while polygon.len() > 1 && polygon[0].distance(polygon[polygon.len() - 1]) < SAME_POINT_MM {
        polygon.pop();
    }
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

pub(crate) fn crossing(first: (Point, Point), second: (Point, Point)) -> Option<Point> {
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

/// One straight side of a sewing line, with the fabric to add outside it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Side {
    /// Where the side starts. It ends where the next one starts.
    pub from: Point,
    pub width: f64,
    /// The depth of one fold, for a side that is hemmed.
    pub fold: Option<f64>,
}

/// Moves each side of a closed polygon outward by its own width and joins the results.
/// A corner that would reach far past the outline is cut off square.
pub(crate) fn offset(sides: &[Side]) -> Vec<Point> {
    /// Longest corner, as a multiple of the wider allowance.
    const MITER_LIMIT: f64 = 4.0;
    /// How far the allowances at an inner corner may cross, as a multiple of the wider one.
    const CROSSING_LIMIT: f64 = 12.0;
    /// The sine of a turn between two sides of a flattened curve is less than this.
    const SMOOTH_TURN: f64 = 0.05;
    // Sides without length have no direction to move in.
    let mut kept: Vec<Side> = Vec::new();
    for (i, side) in sides.iter().enumerate() {
        if side.from.distance(sides[(i + 1) % sides.len()].from) > SAME_POINT_MM {
            kept.push(*side);
        }
    }
    let n = kept.len();
    let direction = |i: usize| unit(kept[(i + 1) % n].from - kept[i].from);
    let mut out = Vec::new();
    let mut inner_corners: Vec<InnerCorner> = Vec::new();
    for i in 0..n {
        let before = (i + n - 1) % n;
        let corner = kept[i].from;
        let (d0, d1) = (direction(before), direction(i));
        let (w0, w1) = (kept[before].width, kept[i].width);
        // Where a hem meets another side, its folds follow that side back and forth.
        let folded = match (kept[before].fold, kept[i].fold) {
            (None, Some(depth)) => hem_end(corner + outward(d0) * w0, corner, d1, w1, depth, d0),
            (Some(depth), None) => hem_end(corner + outward(d1) * w1, corner, d0, w0, depth, -d1)
                .map(|mut points| {
                    points.reverse();
                    points
                }),
            _ => None,
        };
        if let Some(points) = folded {
            out.extend(points);
            continue;
        }
        let (p0, p1) = (corner + outward(d0) * w0, corner + outward(d1) * w1);
        let cross = d0.cross(d1);
        if cross.abs() > 1e-6 {
            let tip = p0 + d0 * ((p1 - p0).cross(d1) / cross);
            // The tip joins the two cut lines when it is past the end of the first one and before
            // the start of the second one, or, where the outline turns inward, the reverse.
            let (past, before) = ((tip - p0).dot(d0), (p1 - tip).dot(d1));
            let is_outward = past.min(before) >= -1e-9;
            let is_inward = past.max(before) <= 1e-9;
            if is_inward || (is_outward && corner.distance(tip) <= MITER_LIMIT * w0.max(w1) + 1e-9)
            {
                if is_inward && cross.abs() > SMOOTH_TURN {
                    inner_corners.push(InnerCorner {
                        tip,
                        ends: [p0, p1],
                        reach: CROSSING_LIMIT * w0.max(w1),
                    });
                }
                out.push(tip);
                continue;
            }
            if is_outward {
                out.push(p0 + d0 * w1);
                out.push(p1 - d1 * w0);
                continue;
            }
        }
        // Nearly straight on. A change of width makes a step, so that each side keeps its own
        // allowance up to the corner.
        out.push(p0);
        if p0.distance(p1) > 1e-9 {
            out.push(p1);
        }
    }
    for corner in inner_corners {
        out = without_loop(out, &corner);
    }
    out
}

/// A corner where the outline turns inward, so that the allowances of its two sides cross.
struct InnerCorner {
    /// Where the cut lines of the two sides cross, if both are long enough.
    tip: Point,
    /// Where the cut line of the side before it ends, and where that of the side after it starts.
    ends: [Point; 2],
    /// How far from the corner the two may cross.
    reach: f64,
}

/// Joins two curved cut lines at an inner corner of the outline.
///
/// The sides of a flattened curve are short, so the two lines can cross past the sides at the corner,
/// and the tip lies beyond them. What goes past the crossing is cut off when it stays within reach. A
/// longer one is an overlap that the author has to know about.
fn without_loop(points: Vec<Point>, corner: &InnerCorner) -> Vec<Point> {
    let Some(at) = points.iter().position(|p| *p == corner.tip) else {
        return points;
    };
    let n = points.len();
    let [before, after] = corner.ends;
    let ahead = |i: usize| if i == 0 { after } else { points[(at + i) % n] };
    let behind = |i: usize| {
        if i == 0 {
            before
        } else {
            points[(at + n - i) % n]
        }
    };
    let near = |walk: &dyn Fn(usize) -> Point| {
        let mut walked = 0.0;
        let within = |i: &usize| {
            let is_near = walked <= corner.reach;
            walked += walk(*i).distance(walk(i + 1));
            is_near
        };
        (0..n / 2).take_while(within).count()
    };
    let (sides_ahead, sides_behind) = (near(&ahead), near(&behind));
    let mut widest: Option<(usize, usize, Point)> = None;
    for i in 0..sides_ahead {
        for j in 0..sides_behind {
            // The sides at the corner itself cross in the tip.
            if i + j == 0 || widest.is_some_and(|(a, b, _)| i + j <= a + b) {
                continue;
            }
            let found = crossing((ahead(i), ahead(i + 1)), (behind(j), behind(j + 1)));
            if let Some(p) = found {
                widest = Some((i, j, p));
            }
        }
    }
    let Some((i, j, p)) = widest else {
        return points;
    };
    let kept = (i + 1..n - j).map(ahead);
    std::iter::once(p).chain(kept).collect()
}

/// The cut line at one end of a hem, from the sewing line outward.
///
/// Folded up, the hem lies on the piece itself, so each fold is a mirror image of what is under
/// it: where the piece narrows toward the hem, the first fold widens again. `beside` is a point on
/// the cut line of the neighboring side, and `side` its direction toward the hem. `None` when the
/// two meet at a right angle, or so flat that a fold cannot follow the side.
pub(crate) fn hem_end(
    beside: Point,
    corner: Point,
    hem: Vec2,
    width: f64,
    depth: f64,
    side: Vec2,
) -> Option<Vec<Point>> {
    let out = outward(hem);
    let outward_part = side.dot(out);
    if outward_part < 0.3 || depth <= 0.0 {
        return None;
    }
    // How far the side moves along the hem for each millimeter outward.
    let lean = side.dot(hem) / outward_part;
    if lean.abs() < 1e-9 {
        return None;
    }
    let on_line = beside + side * ((corner - beside).dot(out) / outward_part);
    let mut points = vec![on_line];
    let mut distance = 0.0;
    let mut is_mirrored = true;
    while distance < width - 1e-9 {
        distance = (distance + depth).min(width);
        let along = if is_mirrored { -lean * depth } else { 0.0 };
        points.push(on_line + out * distance + hem * along);
        is_mirrored = !is_mirrored;
    }
    Some(points)
}

/// How far the farthest of these points lies outside of a panel's sewing line.
pub(crate) fn reach_outside(panel: &Panel, points: &[Point]) -> f64 {
    let outline = sewing_line(panel);
    let mut area = BezPath::new();
    area.move_to(outline[0]);
    outline[1..].iter().for_each(|p| area.line_to(*p));
    area.close_path();
    let over = |p: &Point| {
        if area.contains(*p) {
            return 0.0;
        }
        let sides = area.segments();
        let sides = sides.map(|s| s.nearest(*p, 1e-3).distance_sq.sqrt());
        sides.fold(f64::INFINITY, f64::min)
    };
    points.iter().map(over).fold(0.0, f64::max)
}

/// Whether a place lies inside a polygon.
pub(crate) fn contains(polygon: &[Point], place: Point) -> bool {
    let next = polygon.iter().cycle().skip(1);
    let is_passed = |(a, b): &(&Point, &Point)| {
        (a.y > place.y) != (b.y > place.y)
            && place.x < a.x + (place.y - a.y) / (b.y - a.y) * (b.x - a.x)
    };
    polygon.iter().zip(next).filter(is_passed).count() % 2 == 1
}

pub(crate) fn bounds(points: &[Point]) -> (Point, Point) {
    let mut low = Point::new(f64::INFINITY, f64::INFINITY);
    let mut high = Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in points {
        low = Point::new(low.x.min(p.x), low.y.min(p.y));
        high = Point::new(high.x.max(p.x), high.y.max(p.y));
    }
    (low, high)
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use proptest::prelude::*;

    use super::*;

    fn sides(points: &[Point], widths: &[f64]) -> Vec<Side> {
        let widths = widths.iter().cycle();
        points
            .iter()
            .zip(widths)
            .map(|(p, w)| Side {
                from: *p,
                width: *w,
                fold: None,
            })
            .collect()
    }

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
        let at = |x, y| crate::Point { x, y };
        let edge = Edge {
            from: "a".into(),
            to: "b".into(),
            curve: Curve::Cubic {
                control_1: at(100.0, k),
                control_2: at(k, 100.0),
            },
        };
        let panel = Panel {
            points: [("a".into(), at(100.0, 0.0)), ("b".into(), at(0.0, 100.0))].into(),
            edges: [("arc".into(), edge)].into(),
            outline: vec!["arc".into()],
            marks: [].into(),
            darts: [].into(),
            fold_x_mm: None,
            chains: [].into(),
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
    fn corners_are_measured_inside_the_outline() {
        let at = |x, y| crate::Point { x, y };
        let line = |from: &str, to: &str| Edge {
            from: from.into(),
            to: to.into(),
            curve: Curve::Line,
        };
        // An arrowhead: the notch at `d` points inward. `b` to `c` arrives going straight up.
        let bend = Curve::Cubic {
            control_1: at(100.0, 0.0),
            control_2: at(100.0, 50.0),
        };
        let panel = Panel {
            points: [
                ("a", 0.0, 0.0),
                ("b", 100.0, 0.0),
                ("c", 100.0, 100.0),
                ("d", 50.0, 50.0),
            ]
            .map(|(n, x, y)| (n.into(), at(x, y)))
            .into(),
            edges: [
                ("ab".into(), line("a", "b")),
                (
                    "bc".into(),
                    Edge {
                        curve: bend,
                        ..line("b", "c")
                    },
                ),
                ("cd".into(), line("c", "d")),
                ("da".into(), line("d", "a")),
            ]
            .into(),
            outline: ["ab", "bc", "cd", "da"].map(Into::into).into(),
            marks: [].into(),
            darts: [].into(),
            fold_x_mm: None,
            chains: [].into(),
        };
        let angles: Vec<f64> = corner_angles(&panel)
            .into_iter()
            .map(|(_, angle)| angle)
            .collect();
        for (angle, wanted) in angles.iter().zip([90.0, 45.0, 180.0, 45.0]) {
            assert!((angle - wanted).abs() < 1e-9, "{angles:?}");
        }
    }

    #[test]
    fn equal_allowances_grow_a_square_on_every_side() {
        assert_eq!(
            offset(&sides(&square(), &[10.0])),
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
        assert_eq!(
            offset(&sides(&square(), &[30.0, 10.0, 10.0, 10.0])),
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
        for gap in [0.0, 1e-13, 1e-6] {
            let mut doubled = square();
            doubled.insert(1, Point::new(100.0 - gap, gap));
            doubled.push(Point::new(gap, -gap));
            assert_eq!(self_crossing(&doubled), None, "{gap}");
        }
    }

    /// Where a side runs on into a curve, each keeps its own allowance up to the corner.
    #[test]
    fn a_smooth_corner_steps_from_one_allowance_to_the_other() {
        let outline = polygon(&[
            (0.0, 0.0),
            (100.0, 0.0),
            (199.0, 10.0),
            (199.0, 100.0),
            (0.0, 100.0),
        ]);
        for (first, second) in [(0.0, 10.0), (12.0, 10.0), (6.0, 15.0), (15.0, 6.0)] {
            let cut = offset(&sides(&outline, &[first, second, 10.0, 10.0, 10.0]));
            let turned = unit(Vec2::new(99.0, 10.0));
            let corner = Point::new(100.0, 0.0);
            for wanted in [
                corner + Vec2::new(0.0, -first),
                corner + outward(turned) * second,
            ] {
                assert!(
                    cut.iter().any(|p| p.distance(wanted) < 1e-9),
                    "{first} {second}: {cut:?}"
                );
            }
        }
    }

    /// A piece that narrows toward its hem, with different sides and allowances.
    #[test]
    fn a_hem_folds_back_onto_the_shape_above_it() {
        let outline = polygon(&[(20.0, 0.0), (90.0, 0.0), (100.0, 100.0), (0.0, 100.0)]);
        let mut all = sides(&outline, &[40.0, 10.0, 10.0, 15.0]);
        all[0].fold = Some(20.0);
        let cut = offset(&all);
        // The cut lines of the two sides, as x at a height.
        let (steep, flat) = (100.0_f64.hypot(10.0) / 100.0, 100.0_f64.hypot(20.0) / 100.0);
        let right = |y: f64| 90.0 + 0.1 * y + 10.0 * steep;
        let left = |y: f64| 20.0 - 0.2 * y - 15.0 * flat;
        let has = |x: f64, y: f64| cut.iter().any(|p| p.distance(Point::new(x, y)) < 1e-9);
        for (y, over) in [(0.0, 0.0), (-20.0, 20.0), (-40.0, 0.0)] {
            assert!(has(right(over), y) && has(left(over), y), "{y}: {cut:?}");
        }
        assert_eq!(cut.len(), 8);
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
        /// Around any convex shape, the allowance of each side is there along its whole length,
        /// whatever its neighbors have.
        #[test]
        fn every_side_gets_all_of_its_own_allowance(
            angles in prop::collection::btree_set(0_u32..360, 3..14),
            widths in prop::collection::vec(0.0..40.0_f64, 14),
        ) {
            let outline: Vec<Point> = angles
                .iter()
                .map(|a| Point::ORIGIN + Vec2::from_angle(f64::from(*a) / 360.0 * TAU) * 200.0)
                .collect();
            let cut = offset(&sides(&outline, &widths));
            let mut region = kurbo::BezPath::new();
            region.move_to(cut[0]);
            cut[1..].iter().for_each(|p| region.line_to(*p));
            region.close_path();
            for (i, from) in outline.iter().enumerate() {
                let to = outline[(i + 1) % outline.len()];
                let out = outward(unit(to - *from));
                for step in 0..=20 {
                    // Beside a neighbor without allowance, the cut line goes straight out from the
                    // corner, and rounding would decide whether a place on it is inside.
                    let share = (f64::from(step) / 20.0).clamp(1e-6, 1.0 - 1e-6);
                    let on_line = from.lerp(to, share);
                    let edge = on_line + out * (widths[i] - 1e-6);
                    prop_assert!(widths[i] < 1e-3 || region.contains(edge), "side {i} at step {step}");
                }
            }
        }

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
            let cut = offset(&sides(&outline, &[width]));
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
