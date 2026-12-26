//! Turns what an author draws into a whole panel: darts are put into their edges, and a half
//! that is cut on a fold is unfolded.
//!
//! After this, a dart is two more edges of the outline with a seam between them, and a folded
//! piece is a piece like any other. Lengths, joints, notches, and the solver need no rules of
//! their own for either.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::{CubicBez, ParamCurve, ParamCurveArclen, Point, Vec2};
use seamwright_model::{Curve, Dart, Edge, Panel};

use crate::outline::{outward, unit};

/// Finer than any drawing, and far coarser than rounding.
const ON_LINE_MM: f64 = 0.01;

/// A dart as an author asks for it.
#[derive(Debug, Clone)]
pub struct DartPlan {
    pub name: String,
    pub edge: String,
    /// The middle of the dart, as a fraction of the drawn edge.
    pub at: f64,
    /// How much shorter the edge is once the dart is sewn.
    pub width_mm: f64,
    pub tip: DartTip,
}

#[derive(Debug, Clone, Copy)]
pub enum DartTip {
    At(seamwright_model::Point),
    /// Square into the panel, this far from the edge.
    Deep(f64),
}

fn to_kurbo(p: seamwright_model::Point) -> Point {
    Point::new(p.x_mm, p.y_mm)
}

fn to_model(p: Point) -> seamwright_model::Point {
    seamwright_model::Point {
        x_mm: p.x,
        y_mm: p.y,
    }
}

/// Any edge as a cubic. `None` when it names a point that is not there.
fn cubic(panel: &Panel, edge: &Edge) -> Option<CubicBez> {
    let from = to_kurbo(*panel.points.get(&edge.from)?);
    let to = to_kurbo(*panel.points.get(&edge.to)?);
    Some(match edge.curve {
        Curve::Line => CubicBez::new(from, from.lerp(to, 1.0 / 3.0), from.lerp(to, 2.0 / 3.0), to),
        Curve::Cubic {
            control_1,
            control_2,
        } => CubicBez::new(from, to_kurbo(control_1), to_kurbo(control_2), to),
    })
}

fn rotated(v: Vec2, angle: f64) -> Vec2 {
    let (sin, cos) = angle.sin_cos();
    Vec2::new(cos * v.x - sin * v.y, sin * v.x + cos * v.y)
}

/// Splits edges for their darts. Each edge `waist` with darts becomes `waist_1`, `waist_2`, and
/// so on, and each dart adds two legs and three points under its own name.
///
/// The legs are made equally long, and the edge on both sides of a dart is bent so that it runs
/// on smoothly once the dart is sewn. An edge that was drawn smooth would otherwise get a corner
/// there.
///
/// Fails with a message for the author when a dart does not fit its edge.
pub fn insert_darts(panel: &mut Panel, plans: &[DartPlan]) -> Result<(), String> {
    let edges: BTreeSet<&String> = plans.iter().map(|p| &p.edge).collect();
    for name in edges {
        let Some(edge) = panel.edges.get(name).cloned() else {
            return Err(format!("there is no edge \"{name}\" for a dart"));
        };
        // An edge to a missing point is reported by the structure check.
        let Some(curve) = cubic(panel, &edge) else {
            continue;
        };
        let mut darts: Vec<&DartPlan> = plans.iter().filter(|p| p.edge == *name).collect();
        darts.sort_by(|a, b| a.at.total_cmp(&b.at));
        split(panel, name, &edge, curve, &darts)?;
    }
    Ok(())
}

/// A dart's place on its edge.
struct Mouth {
    /// Where it starts and ends along the edge, in millimeters.
    range: (f64, f64),
    tip: Point,
    /// The ends of the legs, on the outline.
    ends: [Point; 2],
    /// The direction of the edge where it arrives at the dart, and where it leaves.
    directions: [Vec2; 2],
}

impl Mouth {
    /// `opening` is the length of edge that the dart replaces.
    fn new(plan: &DartPlan, opening: f64, curve: CubicBez, length: f64) -> Result<Self, String> {
        /// Legs that leave the edge at a flatter angle than this make a sliver.
        const FLATTEST_DEG: f64 = 20.0;
        let label = &plan.name;
        let point_at = |mm: f64| curve.eval(curve.inv_arclen(mm.clamp(0.0, length), ACCURACY));
        let direction_at = |mm: f64| unit(point_at(mm + 0.01) - point_at(mm - 0.01));
        let middle = plan.at * length;
        let range = (middle - opening / 2.0, middle + opening / 2.0);
        let tip = match plan.tip {
            DartTip::At(point) => to_kurbo(point),
            DartTip::Deep(depth) => point_at(middle) - outward(direction_at(middle)) * depth,
        };
        let raw = [range.0, range.1].map(|mm| point_at(mm) - tip);
        let reach = f64::midpoint(raw[0].hypot(), raw[1].hypot());
        let legs = raw.map(unit);
        let shut = legs[1].cross(legs[0]).atan2(legs[1].dot(legs[0]));
        let natural = [range.0, range.1].map(direction_at);
        let arriving = unit(natural[0] + rotated(natural[1], shut));
        // Negative for a tip outside the panel.
        let steepness = legs[0].cross(arriving);
        if steepness < FLATTEST_DEG.to_radians().sin() {
            return Err(format!(
                "the tip of dart \"{label}\" has to lie inside the panel, across from its place on edge \"{}\"",
                plan.edge
            ));
        }
        Ok(Self {
            range,
            tip,
            ends: legs.map(|leg| tip + leg * reach),
            directions: [arriving, rotated(arriving, -shut)],
        })
    }
}

const ACCURACY: f64 = 1e-9;

/// The darts of one edge, and what is left of the edge around them.
///
/// The legs of a slanted dart are not square to the edge, so making them equally long moves the
/// ends of the edge's parts. The openings are scaled until the edge is shorter by what was asked.
fn openings(
    name: &str,
    curve: CubicBez,
    darts: &[&DartPlan],
) -> Result<(Vec<Mouth>, Vec<CubicBez>), String> {
    let length = curve.arclen(ACCURACY);
    let wanted: f64 = darts.iter().map(|d| d.width_mm).sum();
    let mut scale = 1.0;
    let mut tries = 0;
    loop {
        let mut mouths = Vec::new();
        let mut reached = 0.0;
        for dart in darts {
            let mouth = Mouth::new(dart, dart.width_mm * scale, curve, length)?;
            let (start, end) = mouth.range;
            if start < reached + ON_LINE_MM || end > length - ON_LINE_MM {
                return Err(format!(
                    "dart \"{}\" does not fit on edge \"{name}\": it reaches from {start:.1} to {end:.1} mm of {length:.1} mm, over an end or into another dart",
                    dart.name
                ));
            }
            reached = end;
            mouths.push(mouth);
        }
        let parts = parts(curve, length, &mouths);
        let taken = length - parts.iter().map(|p| p.arclen(ACCURACY)).sum::<f64>();
        tries += 1;
        if (taken - wanted).abs() < 1e-7 || tries == 30 || taken <= 0.0 {
            return Ok((mouths, parts));
        }
        scale *= wanted / taken;
    }
}

/// The parts of an edge before, between, and after its darts, bent to run on smoothly over them.
fn parts(curve: CubicBez, length: f64, mouths: &[Mouth]) -> Vec<CubicBez> {
    let part = |i: usize| {
        let (before, after) = (i.checked_sub(1).map(|j| &mouths[j]), mouths.get(i));
        let start = before.map_or(0.0, |m| m.range.1);
        let end = after.map_or(length, |m| m.range.0);
        let range = curve.inv_arclen(start, ACCURACY)..curve.inv_arclen(end, ACCURACY);
        let mut part = curve.subsegment(range);
        let reach = [(part.p1 - part.p0).hypot(), (part.p3 - part.p2).hypot()];
        if let Some(mouth) = before {
            part.p0 = mouth.ends[1];
            part.p1 = mouth.ends[1] + mouth.directions[1] * reach[0];
        }
        if let Some(mouth) = after {
            part.p3 = mouth.ends[0];
            part.p2 = mouth.ends[0] - mouth.directions[0] * reach[1];
        }
        part
    };
    (0..=mouths.len()).map(part).collect()
}

/// Replaces one edge by its parts and the legs of its darts, which are in order along the edge.
fn split(
    panel: &mut Panel,
    name: &str,
    edge: &Edge,
    curve: CubicBez,
    darts: &[&DartPlan],
) -> Result<(), String> {
    let (mouths, parts) = openings(name, curve, darts)?;
    panel.edges.remove(name);
    let mut outline: Vec<String> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut from = edge.from.clone();
    for (i, part) in parts.into_iter().enumerate() {
        let after = darts.get(i).map(|d| &d.name);
        let to = after.map_or_else(|| edge.to.clone(), |dart| format!("{dart}_a"));
        let curve = Curve::Cubic {
            control_1: to_model(part.p1),
            control_2: to_model(part.p2),
        };
        let part = format!("{name}_{}", i + 1);
        add_edge(panel, &part, Edge { from, to, curve })?;
        outline.push(part.clone());
        names.push(part);
        let Some(dart) = after else {
            from = String::new();
            continue;
        };
        let mouth = &mouths[i];
        let [a, b, tip] = ["a", "b", "tip"].map(|p| format!("{dart}_{p}"));
        for (point, at) in [(&a, mouth.ends[0]), (&b, mouth.ends[1]), (&tip, mouth.tip)] {
            if panel.points.insert(point.clone(), to_model(at)).is_some() {
                return Err(format!(
                    "a dart needs the point name \"{point}\", which is taken"
                ));
            }
        }
        let legs = ["in", "out"].map(|leg| format!("{dart}_{leg}"));
        for (leg, from, to) in [(&legs[0], &a, &tip), (&legs[1], &tip, &b)] {
            let line = Edge {
                from: from.clone(),
                to: to.clone(),
                curve: Curve::Line,
            };
            add_edge(panel, leg, line)?;
            outline.push(leg.clone());
        }
        panel.darts.insert(dart.clone(), Dart { legs, tip });
        from = b;
    }
    let at = panel.outline.iter().position(|e| e == name);
    let at = at.unwrap_or(panel.outline.len());
    panel.outline.splice(at..=at, outline);
    panel.chains.insert(name.to_owned(), names);
    Ok(())
}

fn add_edge(panel: &mut Panel, name: &str, edge: Edge) -> Result<(), String> {
    match panel.edges.insert(name.to_owned(), edge) {
        None => Ok(()),
        Some(_) => Err(format!(
            "a dart needs the edge name \"{name}\", which is taken"
        )),
    }
}

/// How the names of a half and of its image are told apart.
struct Sides<'a> {
    /// The x of the fold.
    axis: f64,
    /// The endings for what was drawn, and for its image.
    endings: [&'static str; 2],
    on_fold: BTreeSet<&'a String>,
}

/// The half that was drawn is 0, and its image is 1.
type Half = usize;

impl<'a> Sides<'a> {
    fn new(half: &'a Panel, fold: &str, axis: f64) -> Result<Self, String> {
        let is_on = |x: f64| (x - axis).abs() <= ON_LINE_MM;
        let mut away = half
            .points
            .values()
            .map(|p| p.x_mm)
            .filter(|x| !is_on(*x))
            .peekable();
        let is_right = away.peek().is_some_and(|x| *x > axis);
        if away.peek().is_none() || away.any(|x| (x > axis) != is_right) {
            return Err(format!(
                "everything has to lie on one side of the fold \"{fold}\""
            ));
        }
        let points = half.points.iter();
        Ok(Self {
            axis,
            endings: if is_right { ["_r", "_l"] } else { ["_l", "_r"] },
            on_fold: points
                .filter(|(_, p)| is_on(p.x_mm))
                .map(|(name, _)| name)
                .collect(),
        })
    }

    fn name(&self, name: &str, half: Half) -> String {
        format!("{name}{}", self.endings[half])
    }

    /// Points on the fold belong to both halves, and keep their names.
    fn point_name(&self, name: &String, half: Half) -> String {
        if self.on_fold.contains(name) {
            name.clone()
        } else {
            self.name(name, half)
        }
    }

    fn image(&self, p: seamwright_model::Point) -> seamwright_model::Point {
        seamwright_model::Point {
            x_mm: 2.0 * self.axis - p.x_mm,
            ..p
        }
    }

    /// An edge and its image, which runs the other way so that the outline stays
    /// counterclockwise.
    fn edges(&self, edge: &Edge) -> [Edge; 2] {
        let image = match edge.curve {
            Curve::Line => Curve::Line,
            Curve::Cubic {
                control_1,
                control_2,
            } => Curve::Cubic {
                control_1: self.image(control_2),
                control_2: self.image(control_1),
            },
        };
        let named = |from, to, half, curve| Edge {
            from: self.point_name(from, half),
            to: self.point_name(to, half),
            curve,
        };
        [
            named(&edge.from, &edge.to, 0, edge.curve),
            named(&edge.to, &edge.from, 1, image),
        ]
    }
}

/// Unfolds a half that was drawn on one side of a straight, upright edge.
///
/// Names of what lies at larger x get `_r`, and of what lies at smaller x `_l`. Points on the fold
/// keep their names. An edge that ends at the fold can also be used whole, under its own name.
/// The outline starts with the half that was drawn, and its image follows in reverse order.
///
/// Fails with a message for the author when the edge is no fold.
pub fn unfold(half: &Panel, fold: &str) -> Result<Panel, String> {
    let edge = half.edges.get(fold);
    let edge = edge.ok_or_else(|| format!("there is no edge \"{fold}\" to fold on"))?;
    let ends = (half.points.get(&edge.from), half.points.get(&edge.to));
    // An edge to a missing point is reported by the structure check.
    let (Some(start), Some(end)) = ends else {
        return Ok(half.clone());
    };
    if edge.curve != Curve::Line || (start.x_mm - end.x_mm).abs() > ON_LINE_MM {
        return Err(format!(
            "the fold \"{fold}\" has to be a straight line along the grain, with the same x at both ends"
        ));
    }
    let sides = Sides::new(half, fold, start.x_mm)?;
    let is_on_fold = |e: &Edge| [&e.from, &e.to].iter().all(|p| sides.on_fold.contains(p));
    let mut others = half.edges.iter().filter(|(name, _)| *name != fold);
    if let Some((name, _)) = others.find(|(_, e)| e.curve == Curve::Line && is_on_fold(e)) {
        return Err(format!(
            "\"{name}\" lies on the fold too. Draw the fold as the one edge \"{fold}\""
        ));
    }
    let mut whole = Panel {
        material: half.material.clone(),
        points: BTreeMap::new(),
        edges: BTreeMap::new(),
        outline: Vec::new(),
        marks: BTreeMap::new(),
        darts: BTreeMap::new(),
        fold_x_mm: Some(sides.axis),
        chains: BTreeMap::new(),
    };
    for (name, point) in &half.points {
        whole
            .points
            .insert(sides.point_name(name, 1), sides.image(*point));
        whole.points.insert(sides.point_name(name, 0), *point);
    }
    let at = half.outline.iter().position(|e| e == fold).unwrap_or(0);
    let order = half.outline[at..].iter().chain(&half.outline[..at]);
    let order: Vec<&String> = order.skip(1).collect();
    for name in &order {
        let Some(edge) = half.edges.get(*name) else {
            continue;
        };
        for (i, edge) in sides.edges(edge).into_iter().enumerate() {
            whole.edges.insert(sides.name(name, i), edge);
        }
    }
    whole.outline = order.iter().map(|e| sides.name(e, 0)).collect();
    whole
        .outline
        .extend(order.iter().rev().map(|e| sides.name(e, 1)));
    for (name, dart) in &half.darts {
        let [first, second] = &dart.legs;
        for (i, legs) in [[first, second], [second, first]].into_iter().enumerate() {
            let dart = Dart {
                legs: legs.map(|leg| sides.name(leg, i)),
                tip: sides.point_name(&dart.tip, i),
            };
            whole.darts.insert(sides.name(name, i), dart);
        }
    }
    for (name, mark) in &half.marks {
        if mark
            .iter()
            .all(|p| (p.x_mm - sides.axis).abs() <= ON_LINE_MM)
        {
            whole.marks.insert(name.clone(), mark.clone());
        } else {
            let image = mark.iter().map(|p| sides.image(*p)).collect();
            whole.marks.insert(sides.name(name, 0), mark.clone());
            whole.marks.insert(sides.name(name, 1), image);
        }
    }
    whole.chains = chains(half, &order, &sides);
    Ok(whole)
}

/// Names for split edges on each side, and for edges that run on across the fold.
fn chains(half: &Panel, order: &[&String], sides: &Sides) -> BTreeMap<String, Vec<String>> {
    let is_part = |name: &String| {
        half.chains.values().flatten().any(|p| p == name)
            || half.darts.values().any(|d| d.legs.contains(name))
    };
    let singles = order.iter().filter(|e| !is_part(e));
    let singles = singles.map(|e| ((*e).clone(), vec![(*e).clone()]));
    let split = half
        .chains
        .iter()
        .map(|(name, parts)| (name.clone(), parts.clone()));
    let touches_fold = |part: Option<&String>, end: fn(&Edge) -> &String| {
        let edge = part.and_then(|p| half.edges.get(p));
        edge.is_some_and(|e| sides.on_fold.contains(end(e)))
    };
    let mut out = BTreeMap::new();
    for (name, parts) in split.chain(singles) {
        let here: Vec<String> = parts.iter().map(|p| sides.name(p, 0)).collect();
        let there: Vec<String> = parts.iter().rev().map(|p| sides.name(p, 1)).collect();
        if touches_fold(parts.last(), |e| &e.to) {
            out.insert(name.clone(), [&here[..], &there].concat());
        } else if touches_fold(parts.first(), |e| &e.from) {
            out.insert(name.clone(), [&there[..], &here].concat());
        }
        if parts.len() > 1 {
            out.insert(sides.name(&name, 0), here);
            out.insert(sides.name(&name, 1), there);
        }
    }
    out
}
