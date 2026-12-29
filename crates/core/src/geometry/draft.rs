//! Turns what an author draws into a whole panel: darts are put into their edges, and a half
//! that is cut on a fold is unfolded.
//!
//! After this, a dart is two more edges of the outline with a seam between them, and a folded
//! piece is a piece like any other. Lengths, joints, notches, and the solver need no rules of
//! their own for either.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::{CubicBez, ParamCurve, ParamCurveArclen, Point, Vec2};

use crate::geometry::outline::{outward, unit};
use crate::{Curve, Dart, Edge, Panel, Pleat};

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
    /// The edge is a line, and is straight again once the dart is sewn. It moves outward at the
    /// dart, and the corners at its ends change.
    pub is_straight: bool,
}

#[derive(Debug, Clone)]
pub enum DartTip {
    At(Point),
    /// Square into the panel, this far from the edge.
    Deep(f64),
    /// On the edge itself, which makes it a pleat.
    Fold(Pleat),
}

/// A pleat as an author asks for it.
#[derive(Debug, Clone)]
pub struct PleatPlan {
    pub name: String,
    pub edge: String,
    /// The middle of what is taken up, as a fraction of the drawn edge.
    pub at: f64,
    /// From the visible fold to the hidden one. The edge gets shorter by twice as much.
    pub depth_mm: f64,
    /// The edge that the folds run to, square to the first one.
    pub to: Option<String>,
    pub toward: Toward,
}

/// Where the visible fold of a pleat points, as the panel is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toward {
    Up,
    Down,
    Left,
    Right,
}

impl Toward {
    fn direction(self) -> Vec2 {
        match self {
            Self::Up => Vec2::new(0.0, 1.0),
            Self::Down => Vec2::new(0.0, -1.0),
            Self::Left => Vec2::new(-1.0, 0.0),
            Self::Right => Vec2::new(1.0, 0.0),
        }
    }
}

/// Stands for the mirror image of the pleat itself, until the panel is unfolded.
const OWN_IMAGE: &str = "";

/// The folds of a pleat at its edge, and at the edge that it runs to. `fold` is the edge that the
/// panel is cut on, if any. A pleat that runs to it goes on to the other half.
///
/// Fails with a message for the author when the pleat does not fit.
pub fn pleat(panel: &Panel, plan: &PleatPlan, fold: Option<&str>) -> Result<Vec<DartPlan>, String> {
    let PleatPlan { name, edge, .. } = plan;
    let curve_of = |edge: &String| {
        let known = panel.edges.get(edge);
        let known = known.ok_or_else(|| format!("there is no edge \"{edge}\" for a pleat"))?;
        Ok::<_, String>(cubic(panel, known))
    };
    // An edge to a missing point is reported by the structure check.
    let Some(curve) = curve_of(edge)? else {
        return Ok(Vec::new());
    };
    let length = curve.arclen(ACCURACY);
    let point_at = |mm: f64| curve.eval(curve.inv_arclen(mm.clamp(0.0, length), ACCURACY));
    let middle = plan.at * length;
    let [a, tip, b] = [-1.0, 0.0, 1.0].map(|side| point_at(middle + side * plan.depth_mm));
    let along = unit(b - a).dot(plan.toward.direction());
    if along.abs() < 0.3 {
        return Err(format!(
            "pleat \"{name}\" cannot be folded {:?} on edge \"{edge}\", which runs across that. Give toward another direction",
            plan.toward
        )
        .replace("Up", "up").replace("Down", "down").replace("Left", "left").replace("Right", "right"));
    }
    // The visible fold is laid onto the end that lies in the direction it points to.
    let over = usize::from(along < 0.0);
    let here = |partner: Option<String>| DartPlan {
        name: name.clone(),
        edge: edge.clone(),
        at: plan.at,
        width_mm: 2.0 * plan.depth_mm,
        tip: DartTip::Fold(Pleat { over, partner }),
        is_straight: false,
    };
    let Some(to) = &plan.to else {
        return Ok(vec![here(None)]);
    };
    if fold == Some(to.as_str()) {
        return Ok(vec![here(Some(OWN_IMAGE.to_owned()))]);
    }
    let Some(other) = curve_of(to)? else {
        return Ok(Vec::new());
    };
    let inward = -outward(unit(b - a));
    let reached = [a, tip, b].map(|p| place_across(other, p, inward));
    let [Some(first), Some(center), Some(last)] = reached else {
        return Err(format!(
            "the folds of pleat \"{name}\" run square to edge \"{edge}\", and do not reach edge \"{to}\""
        ));
    };
    let far = format!("{name}_end");
    let over_there = usize::from((first > last) != (over == 1));
    let there = DartPlan {
        name: far.clone(),
        edge: to.clone(),
        at: center / other.arclen(ACCURACY),
        width_mm: (first - last).abs(),
        tip: DartTip::Fold(Pleat {
            over: over_there,
            partner: Some(name.clone()),
        }),
        is_straight: false,
    };
    Ok(vec![here(Some(far)), there])
}

/// How far along a curve a straight line from a point meets it.
fn place_across(curve: CubicBez, from: Point, direction: Vec2) -> Option<f64> {
    const STEPS: u32 = 400;
    let side = |t: f64| direction.cross(curve.eval(t) - from);
    let at = |i: u32| f64::from(i) / f64::from(STEPS);
    let crossing = (0..STEPS).map(|i| (at(i), at(i + 1))).find(|(low, high)| {
        side(*low) * side(*high) <= 0.0 && direction.dot(curve.eval(*low) - from) > 0.0
    });
    // The corner itself can be missed by a rounding error.
    let is_on = |p: Point| direction.cross(p - from).abs() < ON_LINE_MM;
    let Some((mut low, mut high)) = crossing else {
        let ends = [(curve.p0, 0.0), (curve.p3, curve.arclen(ACCURACY))];
        return ends.into_iter().find(|(p, _)| is_on(*p)).map(|(_, at)| at);
    };
    for _ in 0..50 {
        let middle = f64::midpoint(low, high);
        if side(low) * side(middle) <= 0.0 {
            high = middle;
        } else {
            low = middle;
        }
    }
    Some(curve.subsegment(0.0..low).arclen(ACCURACY))
}

/// Any edge as a cubic. `None` when it names a point that is not there.
fn cubic(panel: &Panel, edge: &Edge) -> Option<CubicBez> {
    let from = *panel.points.get(&edge.from)?;
    let to = *panel.points.get(&edge.to)?;
    Some(match edge.curve {
        Curve::Line => CubicBez::new(from, from.lerp(to, 1.0 / 3.0), from.lerp(to, 2.0 / 3.0), to),
        Curve::Cubic {
            control_1,
            control_2,
        } => CubicBez::new(from, control_1, control_2, to),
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
/// Closing a dart turns the edge by the dart's angle. The edge keeps its ends, its directions
/// there, and its place at the dart, so it is hollow between its ends when sewn, whatever the bend
/// looks like. [`DartPlan::is_straight`] gives up the last two instead.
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
pub(crate) struct Mouth {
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
        let point_at = |mm: f64| curve.eval(curve.inv_arclen(mm.clamp(0.0, length), ACCURACY));
        let direction_at = |mm: f64| unit(point_at(mm + 0.01) - point_at(mm - 0.01));
        let middle = plan.at * length;
        let range = (middle - opening / 2.0, middle + opening / 2.0);
        let tip = match &plan.tip {
            DartTip::At(point) => *point,
            DartTip::Deep(depth) => point_at(middle) - outward(direction_at(middle)) * *depth,
            DartTip::Fold(_) => {
                return Ok(Self {
                    range,
                    tip: point_at(middle),
                    ends: [range.0, range.1].map(point_at),
                    directions: [range.0, range.1].map(direction_at),
                });
            }
        };
        let raw = [range.0, range.1].map(|mm| point_at(mm) - tip);
        let reach = f64::midpoint(raw[0].hypot(), raw[1].hypot());
        let legs = raw.map(unit);
        let shut = legs[1].cross(legs[0]).atan2(legs[1].dot(legs[0]));
        let natural = [range.0, range.1].map(direction_at);
        let arriving = unit(natural[0] + rotated(natural[1], shut));
        if !is_across(legs[0], arriving) {
            return Err(not_across(plan));
        }
        Ok(Self {
            range,
            tip,
            ends: legs.map(|leg| tip + leg * reach),
            directions: [arriving, rotated(arriving, -shut)],
        })
    }
}

/// Legs that leave the edge at a flatter angle than this make a sliver.
const FLATTEST_DEG: f64 = 20.0;

/// `leg` is the direction from the tip to the edge, and `arriving` the direction of the edge there.
fn is_across(leg: Vec2, arriving: Vec2) -> bool {
    // Negative for a tip outside the panel.
    leg.cross(arriving) >= FLATTEST_DEG.to_radians().sin()
}

fn not_across(plan: &DartPlan) -> String {
    format!(
        "the tip of dart \"{}\" has to lie inside the panel, across from its place on edge \"{}\"",
        plan.name, plan.edge
    )
}

fn too_wide(plan: &DartPlan) -> String {
    format!(
        "dart \"{}\" cannot take {:.0} mm out of edge \"{}\": it is too wide for its depth, or its tip is too far to one side",
        plan.name, plan.width_mm, plan.edge
    )
}

const ACCURACY: f64 = 1e-9;

/// How much longer than its width the part of the edge is that a dart replaces.
///
/// The legs of a slanted dart are not square to the edge, so making them equally long moves the
/// ends of the edge's parts. The opening is scaled until the edge gets shorter by the width.
fn scale_of(plan: &DartPlan, curve: CubicBez, length: f64) -> Result<f64, String> {
    if matches!(plan.tip, DartTip::Fold(_)) {
        return Ok(1.0);
    }
    let taken = |scale: f64| -> Result<f64, String> {
        let mouth = Mouth::new(plan, plan.width_mm * scale, curve, length)?;
        let parts = parts(curve, length, std::slice::from_ref(&mouth));
        Ok(length - parts.iter().map(|p| p.arclen(ACCURACY)).sum::<f64>())
    };
    settle(1.0, plan.width_mm, taken).unwrap_or_else(|| Err(too_wide(plan)))
}

/// The scale at which `taken` gives what is wanted. `None` when no scale does.
fn settle(
    mut scale: f64,
    wanted: f64,
    taken: impl Fn(f64) -> Result<f64, String>,
) -> Option<Result<f64, String>> {
    for _ in 0..40 {
        let now = match taken(scale) {
            Ok(now) => now,
            Err(message) => return Some(Err(message)),
        };
        if (now - wanted).abs() < 1e-7 {
            return Some(Ok(scale));
        }
        // It has to stay a dart on the way there.
        if now <= 0.0 || scale > 5.0 {
            return None;
        }
        scale *= (wanted / now).clamp(0.5, 2.0);
    }
    None
}

/// Fails for a dart that reaches from `start` to `end` along an edge when that is over an end, or
/// into the dart before it, which goes up to `reached`. Only pleats can touch each other or an end.
fn check_place(
    dart: &DartPlan,
    (start, end): (f64, f64),
    (reached, is_after_dart): (f64, bool),
    length: f64,
) -> Result<(), String> {
    let is_pleat = matches!(dart.tip, DartTip::Fold(_));
    let gap = |can_touch: bool| if can_touch { -ON_LINE_MM } else { ON_LINE_MM };
    if start >= reached + gap(is_pleat && !is_after_dart) && end <= length - gap(is_pleat) {
        return Ok(());
    }
    // The author has not named the other end of a pleat.
    let what = match &dart.tip {
        DartTip::Fold(Pleat {
            partner: Some(p), ..
        }) if dart.name.strip_suffix("_end") == Some(p) => {
            format!("the other end of \"{p}\"")
        }
        _ => format!("\"{}\"", dart.name),
    };
    Err(format!(
        "{what} does not fit on edge \"{}\": it reaches from {start:.1} to {end:.1} mm of {length:.1} mm, over an end or into the next dart or pleat",
        dart.edge
    ))
}

/// The dart of a line that is straight once the dart is sewn, and the line's two parts.
///
/// Closing the dart turns the part beyond it about the tip. It is turned until the ends of the edge
/// are as far apart as the sewn edge is long. The mouth lies on the straight line between them.
fn straightened(line: CubicBez, dart: &DartPlan) -> Result<(Vec<Mouth>, Vec<CubicBez>), String> {
    let (from, to) = (line.p0, line.p3);
    let length = from.distance(to);
    let sewn = length - dart.width_mm;
    let middle = dart.at * length;
    let range = (middle - dart.width_mm / 2.0, middle + dart.width_mm / 2.0);
    check_place(dart, range, (0.0, false), length)?;
    let along = unit(to - from);
    let tip = match &dart.tip {
        DartTip::At(point) => *point,
        DartTip::Deep(depth) => from + along * middle - outward(along) * *depth,
        DartTip::Fold(_) => return Err(format!("pleat \"{}\" has no tip", dart.name)),
    };
    let [near, far] = [from, to].map(|end| end - tip);
    // Negative for a tip outside the panel, which would close in the other direction.
    let open = near.cross(far).atan2(near.dot(far));
    if open <= 0.0 {
        return Err(not_across(dart));
    }
    let cos = (near.hypot2() + far.hypot2() - sewn * sewn) / (2.0 * near.hypot() * far.hypot());
    if cos >= 1.0 {
        return Err(too_wide(dart));
    }
    let shut = open - cos.acos();
    let closed = tip + rotated(far, -shut);
    let mouth = from.lerp(closed, range.0 / sewn);
    let arriving = unit(closed - from);
    if !is_across(unit(mouth - tip), arriving) {
        return Err(not_across(dart));
    }
    let ends = [mouth, tip + rotated(mouth - tip, shut)];
    let part = |a: Point, b: Point| CubicBez::new(a, a.lerp(b, 1.0 / 3.0), a.lerp(b, 2.0 / 3.0), b);
    let parts = vec![part(from, ends[0]), part(ends[1], to)];
    let mouth = Mouth {
        range,
        tip,
        ends,
        directions: [arriving, rotated(arriving, shut)],
    };
    Ok((vec![mouth], parts))
}

/// The darts of one edge, and what is left of the edge around them. Each one gets its own width,
/// and a last common correction makes the sum exact.
fn openings(
    name: &str,
    curve: CubicBez,
    darts: &[&DartPlan],
) -> Result<(Vec<Mouth>, Vec<CubicBez>), String> {
    let length = curve.arclen(ACCURACY);
    // Where a dart is over an end, its width tells the author more than what the drafting makes of it.
    let plainly = |dart: &DartPlan, message: String| {
        let (middle, half) = (dart.at * length, dart.width_mm / 2.0);
        let range = (middle - half, middle + half);
        let found = check_place(dart, range, (0.0, false), length);
        found.err().unwrap_or(message)
    };
    let scales: Vec<f64> = darts
        .iter()
        .map(|d| scale_of(d, curve, length).map_err(|message| plainly(d, message)))
        .collect::<Result<_, _>>()?;
    let mouths = |common: f64| -> Result<Vec<Mouth>, String> {
        let (mut reached, mut last) = ((0.0, false), curve.p0);
        let mut mouths = Vec::new();
        for (dart, own) in darts.iter().zip(&scales) {
            let is_pleat = matches!(dart.tip, DartTip::Fold(_));
            let scale = if is_pleat { 1.0 } else { own * common };
            let mut mouth = Mouth::new(dart, dart.width_mm * scale, curve, length)?;
            check_place(dart, mouth.range, reached, length)
                .map_err(|message| plainly(dart, message))?;
            if is_pleat && (mouth.range.0 - reached.0).abs() < 2.0 * ON_LINE_MM {
                (mouth.range.0, mouth.ends[0]) = (reached.0, last);
            }
            if is_pleat && (mouth.range.1 - length).abs() < 2.0 * ON_LINE_MM {
                (mouth.range.1, mouth.ends[1]) = (length, curve.p3);
            }
            (reached, last) = ((mouth.range.1, !is_pleat), mouth.ends[1]);
            mouths.push(mouth);
        }
        Ok(mouths)
    };
    let wanted: f64 = darts.iter().map(|d| d.width_mm).sum();
    let taken = |common: f64| -> Result<f64, String> {
        let parts = parts(curve, length, &mouths(common)?);
        Ok(length - parts.iter().map(|p| p.arclen(ACCURACY)).sum::<f64>())
    };
    let common = settle(1.0, wanted, taken).unwrap_or_else(|| {
        Err(format!(
            "the darts on edge \"{name}\" are too wide to be there together"
        ))
    })?;
    let mouths = mouths(common)?;
    let parts = parts(curve, length, &mouths);
    Ok((mouths, parts))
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

/// Whether nothing is left of the parts of an edge before, between, and after its darts.
fn taken_up(mouths: &[Mouth], length: f64) -> Vec<bool> {
    let starts = std::iter::once(0.0).chain(mouths.iter().map(|m| m.range.1));
    let ends = mouths.iter().map(|m| m.range.0).chain([length]);
    starts.zip(ends).map(|(a, b)| b - a < 1e-6).collect()
}

/// Replaces one edge by its parts and the legs of its darts, which are in order along the edge. Where a pleat touches
/// an end of the edge or another pleat, there is no part, and the two share a point.
fn split(
    panel: &mut Panel,
    name: &str,
    edge: &Edge,
    curve: CubicBez,
    darts: &[&DartPlan],
) -> Result<(), String> {
    let straight = darts.iter().find(|d| d.is_straight);
    let (mouths, parts) = match straight {
        Some(dart) if edge.curve != Curve::Line => {
            return Err(format!(
                "dart \"{}\" has straight = True, but edge \"{name}\" is not a line()",
                dart.name
            ));
        }
        Some(dart) if darts.len() > 1 => {
            return Err(format!(
                "dart \"{}\" has straight = True, so it has to be the only dart or pleat on edge \"{name}\"",
                dart.name
            ));
        }
        Some(dart) => straightened(curve, dart)?,
        None => openings(name, curve, darts)?,
    };
    let is_gone = taken_up(&mouths, curve.arclen(ACCURACY));
    if is_gone.iter().all(|gone| *gone) {
        return Err(format!("the pleats on edge \"{name}\" leave nothing of it"));
    }
    panel.edges.remove(name);
    let mut outline: Vec<String> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut from = edge.from.clone();
    for (i, part) in parts.into_iter().enumerate() {
        let after = darts.get(i).map(|d| &d.name);
        let to = match after {
            Some(_) if is_gone[i] => from.clone(),
            Some(dart) => format!("{dart}_a"),
            None => edge.to.clone(),
        };
        let curve = if straight.is_some() {
            Curve::Line
        } else {
            Curve::Cubic {
                control_1: part.p1,
                control_2: part.p2,
            }
        };
        if !is_gone[i] {
            let part = format!("{name}_{}", i + 1);
            let to = to.clone();
            add_edge(panel, &part, Edge { from, to, curve })?;
            outline.push(part.clone());
            names.push(part);
        }
        let Some(dart) = after else {
            from = String::new();
            continue;
        };
        let mouth = &mouths[i];
        let is_last = i + 1 == darts.len();
        let (a, tip) = (to, format!("{dart}_tip"));
        let b = if is_last && is_gone[i + 1] {
            edge.to.clone()
        } else {
            format!("{dart}_b")
        };
        let points = [
            (&a, mouth.ends[0], !is_gone[i]),
            (&b, mouth.ends[1], b != edge.to),
            (&tip, mouth.tip, true),
        ];
        for (point, at, _) in points.into_iter().filter(|(.., is_new)| *is_new) {
            if panel.points.insert(point.clone(), at).is_some() {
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
        let pleat = match &darts[i].tip {
            DartTip::Fold(pleat) => Some(pleat.clone()),
            _ => None,
        };
        let edge = name.to_owned();
        let sewn = Dart {
            edge,
            legs,
            tip,
            pleat,
        };
        panel.darts.insert(dart.clone(), sewn);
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
            .map(|p| p.x)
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
                .filter(|(_, p)| is_on(p.x))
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

    fn image(&self, p: Point) -> Point {
        Point {
            x: 2.0 * self.axis - p.x,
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
    if edge.curve != Curve::Line || (start.x - end.x).abs() > ON_LINE_MM {
        return Err(format!(
            "the fold \"{fold}\" has to be a straight line along the grain, with the same x at both ends"
        ));
    }
    let sides = Sides::new(half, fold, start.x)?;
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
                edge: sides.name(&dart.edge, i),
                legs: legs.map(|leg| sides.name(leg, i)),
                tip: sides.point_name(&dart.tip, i),
                pleat: dart.pleat.as_ref().map(|pleat| Pleat {
                    // The image has its legs the other way around.
                    over: if i == 0 { pleat.over } else { 1 - pleat.over },
                    partner: pleat
                        .partner
                        .as_ref()
                        .map(|partner| match partner.as_str() {
                            OWN_IMAGE => sides.name(name, 1 - i),
                            partner => sides.name(partner, i),
                        }),
                }),
            };
            whole.darts.insert(sides.name(name, i), dart);
        }
    }
    for (name, mark) in &half.marks {
        if mark.iter().all(|p| (p.x - sides.axis).abs() <= ON_LINE_MM) {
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
    // A pleat can lie between the last part of an edge and the fold.
    let touches_fold = |name: &String, part: Option<&String>, end: fn(&Edge) -> &String| {
        let own = half.darts.values().filter(|d| d.edge == *name);
        let legs = own.flat_map(|d| &d.legs);
        let mut edges = part
            .into_iter()
            .chain(legs)
            .filter_map(|e| half.edges.get(e));
        edges.any(|e| sides.on_fold.contains(end(e)))
    };
    let mut out = BTreeMap::new();
    for (name, parts) in split.chain(singles) {
        let here: Vec<String> = parts.iter().map(|p| sides.name(p, 0)).collect();
        let there: Vec<String> = parts.iter().rev().map(|p| sides.name(p, 1)).collect();
        if touches_fold(&name, parts.last(), |e| &e.to) {
            out.insert(name.clone(), [&here[..], &there].concat());
        } else if touches_fold(&name, parts.first(), |e| &e.from) {
            out.insert(name.clone(), [&there[..], &here].concat());
        }
        if half.chains.contains_key(&name) {
            out.insert(sides.name(&name, 0), here);
            out.insert(sides.name(&name, 1), there);
        }
    }
    out
}
