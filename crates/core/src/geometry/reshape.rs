//! New panels from others: cut in two, moved outward or inward, a band along some edges, and wider at one end.

use std::collections::BTreeMap;

use kurbo::{
    Affine, CubicBez, Line, ParamCurve, ParamCurveArclen, ParamCurveDeriv, ParamCurveNearest,
    Point, Vec2,
};

use crate::geometry::outline::{EdgeShape, outward, sewing_line, signed_area, unit};
use crate::{Curve, Edge, Panel};

const ACCURACY: f64 = 1e-6;
/// Two places closer than this are one.
const SAME_MM: f64 = 0.01;

/// An edge with its curve, apart from the names of its points.
#[derive(Clone)]
struct Drawn {
    name: String,
    curve: CubicBez,
    is_line: bool,
}

impl Drawn {
    fn ways(&self) -> [Vec2; 2] {
        let c = self.curve;
        let first = |ends: [Vec2; 3]| ends.into_iter().find(|v| v.hypot() > 1e-9);
        [
            first([c.p1 - c.p0, c.p2 - c.p0, c.p3 - c.p0]),
            first([c.p3 - c.p2, c.p3 - c.p1, c.p3 - c.p0]),
        ]
        .map(|v| unit(v.unwrap_or_default()))
    }

    fn line(name: impl Into<String>, from: Point, to: Point) -> Self {
        Self {
            name: name.into(),
            curve: CubicBez::new(from, from.lerp(to, 1.0 / 3.0), from.lerp(to, 2.0 / 3.0), to),
            is_line: true,
        }
    }

    fn part(&self, from: f64, to: f64) -> Self {
        Self {
            curve: self.curve.subsegment(from..to),
            ..self.clone()
        }
    }

    fn backward(&self) -> Self {
        let c = self.curve;
        Self {
            curve: CubicBez::new(c.p3, c.p2, c.p1, c.p0),
            ..self.clone()
        }
    }

    /// The parameter of the curve at a fraction of its length.
    fn at(&self, fraction: f64) -> f64 {
        let length = self.curve.arclen(ACCURACY);
        self.curve
            .inv_arclen(fraction.clamp(0.0, 1.0) * length, ACCURACY)
    }

    /// The place beside the curve at a parameter, at a distance to its right side, which is outward along an outline. With
    /// it, the direction there. Beyond its ends, the curve goes on as it does.
    fn beside(&self, t: f64, by_mm: f64) -> (Point, Vec2) {
        let way = self.curve.deriv().eval(t).to_vec2();
        let way = if way.hypot() > 1e-6 {
            unit(way)
        } else {
            // A control point lies on an end.
            self.ways()[usize::from(t > 0.5)]
        };
        (self.curve.eval(t) + outward(way) * by_mm, way)
    }

    /// The part between two parameters, moved to its right side. Its ends keep their directions, and in between it is the
    /// curve of its kind that is closest to that distance.
    fn moved(&self, by_mm: f64, [from, to]: [f64; 2]) -> Self {
        let ends = [from, to].map(|t| self.beside(t, by_mm));
        if self.is_line {
            return Self::line(self.name.clone(), ends[0].0, ends[1].0);
        }
        let place = |share: f64| self.beside(from + share * (to - from), by_mm).0;
        Self {
            curve: fitted(ends, place),
            ..self.clone()
        }
    }
}

/// The cubic with these ends and directions that is closest to some places between them, which are told by shares of the
/// way.
fn fitted(
    [(start, leave), (end, arrive)]: [(Point, Vec2); 2],
    place: impl Fn(f64) -> Point,
) -> CubicBez {
    const PLACES: u32 = 24;
    /// Each one finds out better which places belong together.
    const ROUNDS: usize = 4;
    let shares = (1..PLACES).map(|k| f64::from(k) / f64::from(PLACES));
    let mut targets: Vec<(f64, Point)> = shares.map(|share| (share, place(share))).collect();
    let curve = |reach: [f64; 2]| {
        CubicBez::new(
            start,
            start + leave * reach[0],
            end - arrive * reach[1],
            end,
        )
    };
    let mut reach = [start.distance(end) / 3.0; 2];
    for _ in 0..ROUNDS {
        // Least squares for the two distances of the control points from their ends.
        let (mut aa, mut ab, mut bb, mut ac, mut bc) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (t, target) in &targets {
            let s = 1.0 - t;
            let (b1, b2) = (3.0 * s * s * t, 3.0 * s * t * t);
            let still = start.to_vec2() * (s * s * s + b1) + end.to_vec2() * (b2 + t * t * t);
            let (a, b, c) = (leave * b1, arrive * -b2, target.to_vec2() - still);
            aa += a.dot(a);
            ab += a.dot(b);
            bb += b.dot(b);
            ac += a.dot(c);
            bc += b.dot(c);
        }
        let whole = aa * bb - ab * ab;
        if whole < 1e-6 * aa * bb {
            break;
        }
        let found = [(ac * bb - bc * ab) / whole, (bc * aa - ac * ab) / whole];
        if found.iter().any(|r| *r <= 0.0) {
            break;
        }
        reach = found;
        let near = curve(reach);
        for (t, target) in &mut targets {
            *t = near.nearest(*target, 1e-6).t;
        }
    }
    curve(reach)
}

/// Where an edge meets the next one when both are moved outward by these distances, as parameters of the two. `None` for
/// edges that run on into each other and move differently.
fn meeting([one, next]: [(&Drawn, f64); 2]) -> Option<[f64; 2]> {
    /// About a degree.
    const SMOOTH: f64 = 0.02;
    const STEP: f64 = 1e-6;
    const FARTHEST: f64 = 0.25;
    const ROUNDS: usize = 60;
    if one.0.ways()[1].cross(next.0.ways()[0]).abs() < SMOOTH {
        return ((one.1 - next.1).abs() < 1e-9).then_some([1.0, 0.0]);
    }
    let place = |(edge, by): (&Drawn, f64), t: f64| edge.beside(t, by).0;
    let slope = |edge: (&Drawn, f64), t: f64| {
        (place(edge, t + STEP) - place(edge, t - STEP)) / (2.0 * STEP)
    };
    let mut at = [1.0, 0.0];
    for _ in 0..ROUNDS {
        let gap = place(next, at[1]) - place(one, at[0]);
        if gap.hypot() < 1e-9 {
            break;
        }
        let (u, v) = (slope(one, at[0]), slope(next, at[1]));
        let turn = u.cross(v);
        if turn.abs() < 1e-9 {
            break;
        }
        let steps = [gap.cross(v) / turn, gap.cross(u) / turn];
        for (at, step) in at.iter_mut().zip(steps) {
            *at += step.clamp(-FARTHEST, FARTHEST);
        }
    }
    Some(at)
}

/// The edges of a panel in the order of its outline.
fn drawn(panel: &Panel) -> Result<Vec<Drawn>, String> {
    let one = |name: &String| {
        let edge = panel.edges.get(name)?;
        let [from, to] = [&edge.from, &edge.to].map(|p| panel.points.get(p).copied());
        let (from, to) = (from?, to?);
        Some(match edge.curve {
            Curve::Line => Drawn::line(name.clone(), from, to),
            Curve::Cubic {
                control_1,
                control_2,
            } => Drawn {
                name: name.clone(),
                curve: CubicBez::new(from, control_1, control_2, to),
                is_line: false,
            },
        })
    };
    let all: Option<Vec<Drawn>> = panel.outline.iter().map(one).collect();
    all.ok_or_else(|| "it has an edge to a point that is not there".to_owned())
}

/// A panel of edges that follow each other. `names` has names for the places where they start.
fn panel_of(edges: &[Drawn], names: &[String]) -> Panel {
    let count = edges.len();
    let edge = |(i, one): (usize, &Drawn)| {
        let c = one.curve;
        let edge = Edge {
            from: names[i].clone(),
            to: names[(i + 1) % count].clone(),
            curve: if one.is_line {
                Curve::Line
            } else {
                Curve::Cubic {
                    control_1: c.p1,
                    control_2: c.p2,
                }
            },
        };
        (one.name.clone(), edge)
    };
    let points = names.iter().cloned().zip(edges.iter().map(|e| e.curve.p0));
    Panel {
        points: points.collect(),
        edges: edges.iter().enumerate().map(edge).collect(),
        outline: edges.iter().map(|e| e.name.clone()).collect(),
        marks: BTreeMap::new(),
        darts: BTreeMap::new(),
        fold_x_mm: None,
        chains: BTreeMap::new(),
    }
}

/// Lets each edge end where the next one starts, which rounding can put beside it.
fn close(edges: &mut [Drawn]) {
    for i in 0..edges.len() {
        edges[i].curve.p3 = edges[(i + 1) % edges.len()].curve.p0;
    }
}

/// The names of the points where the edges of a panel start.
fn starts(panel: &Panel) -> Vec<String> {
    let start = |name: &String| panel.edges.get(name).map(|e| e.from.clone());
    panel.outline.iter().filter_map(start).collect()
}

fn no_darts(panel: &Panel) -> Result<(), String> {
    match panel.darts.keys().next() {
        Some(dart) => Err(format!(
            "it has the dart or pleat \"{dart}\". Change the shape first, and draw that on the new panel"
        )),
        None => Ok(()),
    }
}

/// The names for split edges, as far as their parts are still there.
fn chains(panel: &Panel, edges: &[Drawn]) -> BTreeMap<String, Vec<String>> {
    let is_there = |name: &&String| edges.iter().any(|e| e.name == **name);
    let all = panel.chains.iter().map(|(name, parts)| {
        let parts: Vec<String> = parts.iter().filter(is_there).cloned().collect();
        (name.clone(), parts)
    });
    all.filter(|(_, parts)| !parts.is_empty()).collect()
}

/// Moves the outline outward, or inward with a negative distance. The edges in `fixed` stay on their lines.
///
/// # Errors
///
/// Says why the shape cannot be moved so far.
pub fn offset(panel: &Panel, by_mm: f64, fixed: &[String]) -> Result<Panel, String> {
    /// What a cutter does not see, and a share of the distance that does not matter for it.
    const EXACT_MM: f64 = 0.3;
    const SHARE: f64 = 0.05;
    no_darts(panel)?;
    let edges = drawn(panel)?;
    let count = edges.len();
    let by = |i: usize| {
        let is_fixed = fixed.contains(&edges[i].name);
        if is_fixed { 0.0 } else { by_mm }
    };
    let nothing = |edge: &Drawn| {
        let long = edge.curve.arclen(ACCURACY);
        format!(
            "nothing is left of \"{}\", which is {long:.1} mm long",
            edge.name
        )
    };
    let mut spans = vec![[0.0, 1.0]; count];
    for i in 0..count {
        let next = (i + 1) % count;
        let pair = [(&edges[i], by(i)), (&edges[next], by(next))];
        let [end, start] = meeting(pair).ok_or_else(|| {
            format!(
                "\"{}\" runs on smoothly into \"{}\", so they can only move together",
                edges[i].name, edges[next].name
            )
        })?;
        (spans[i][1], spans[next][0]) = (end, start);
    }
    let mut out = Vec::new();
    for (i, edge) in edges.iter().enumerate() {
        if spans[i][1] - spans[i][0] < 1e-6 {
            return Err(nothing(edge));
        }
        let moved = edge.moved(by(i), spans[i]);
        // Away from the ends, where the neighbors decide.
        let miss = |t: f64| {
            let near = edge.curve.nearest(moved.curve.eval(t), 1e-4);
            let is_beside = near.t > 1e-3 && near.t < 1.0 - 1e-3;
            if is_beside {
                (near.distance_sq.sqrt() - by(i).abs()).abs()
            } else {
                0.0
            }
        };
        let worst = (1..8).map(|k| miss(f64::from(k) / 8.0)).fold(0.0, f64::max);
        if worst > EXACT_MM + SHARE * by(i).abs() {
            return Err(format!(
                "\"{}\" curves too tightly to be moved by {:.1} mm: it would be off by {worst:.1} mm. Draw it as two edges, or move it by less",
                edge.name,
                by(i)
            ));
        }
        out.push(moved);
    }
    close(&mut out);
    let mut new = panel_of(&out, &starts(panel));
    new.chains = chains(panel, &out);
    new.fold_x_mm = panel.fold_x_mm;
    new.marks.clone_from(&panel.marks);
    if signed_area(&sewing_line(&new)) <= 0.0 {
        return Err("nothing is left of the shape".to_owned());
    }
    Ok(new)
}

/// A place on an outline: the edge by its number, and the parameter of its curve. A corner is the start of an edge.
#[derive(Clone, Copy)]
struct Spot {
    edge: usize,
    t: f64,
    /// Whether it is the second one, which tells the names of two points that are no corners.
    is_end: bool,
}

/// Cuts a panel along a straight line between two places, each an edge and a fraction of its length. The new edge of both
/// parts gets the name `cut`. The first part is the one above the line, or at the left of an upright one.
///
/// # Errors
///
/// Says why the panel cannot be cut there.
pub fn split(panel: &Panel, places: [(&str, f64); 2], cut: &str) -> Result<[Panel; 2], String> {
    /// A line that leans by less than this, across and along, is upright.
    const UPRIGHT: f64 = 0.01;
    let edges = drawn(panel)?;
    if edges.iter().any(|e| e.name == cut) {
        return Err(format!(
            "it already has an edge named \"{cut}\". Give the new one another name: cut = \"{cut}_2\""
        ));
    }
    let spot = |(edge, at): (&str, f64), is_end| {
        let i = edges.iter().position(|e| e.name == edge);
        let i = i.ok_or_else(|| format!("it has no edge \"{edge}\""))?;
        let length = edges[i].curve.arclen(ACCURACY);
        let (edge, t) = match at * length {
            mm if mm > length - SAME_MM => ((i + 1) % edges.len(), 0.0),
            mm if mm < SAME_MM => (i, 0.0),
            _ => (i, edges[i].at(at)),
        };
        Ok::<_, String>(Spot { edge, t, is_end })
    };
    let (a, b) = (spot(places[0], false)?, spot(places[1], true)?);
    let part = |from, to| between(panel, &edges, [from, to], cut);
    let mut parts = [part(a, b)?, part(b, a)?];
    for (name, mark) in &panel.marks {
        let is_in = |part: &&mut Panel| mark.iter().all(|p| holds(&sewing_line(part), *p));
        let part = parts.iter_mut().find(is_in);
        let part = part.ok_or_else(|| {
            format!("the mark \"{name}\" lies across the line. Draw it on the parts")
        })?;
        part.marks.insert(name.clone(), mark.clone());
    }
    let [from, to] = [a, b].map(|spot| edges[spot.edge].curve.eval(spot.t));
    if let Some(axis) = panel.fold_x_mm {
        // Each part is still a half and its image when the line is.
        let is_level = (from.y - to.y).abs() < SAME_MM;
        if is_level && (f64::midpoint(from.x, to.x) - axis).abs() < SAME_MM {
            for part in &mut parts {
                part.fold_x_mm = Some(axis);
            }
        }
    }
    // The first part lies at the left of the way back from the second place to the first one.
    let back = from - to;
    let is_upright = back.x.abs() < UPRIGHT * back.hypot();
    let is_first = if is_upright {
        back.y > 0.0
    } else {
        back.x > 0.0
    };
    if !is_first {
        parts.reverse();
    }
    Ok(parts)
}

/// The part of a panel along its outline from one place to another one, closed by a straight line.
fn between(
    panel: &Panel,
    edges: &[Drawn],
    [from, to]: [Spot; 2],
    cut: &str,
) -> Result<Panel, String> {
    let count = edges.len();
    let steps = (to.edge + count - from.edge) % count;
    if steps == 0 || (steps == 1 && from.t == 0.0 && to.t == 0.0) {
        return Err(format!(
            "both places lie on \"{}\". A cut goes from one edge to another one",
            edges[from.edge].name
        ));
    }
    let names = starts(panel);
    let point = |spot: Spot| match spot.t {
        0.0 => names[spot.edge].clone(),
        _ if spot.is_end => format!("{cut}_end"),
        _ => format!("{cut}_start"),
    };
    let (mut out, mut points) = (Vec::new(), Vec::new());
    for k in 0..=steps {
        let i = (from.edge + k) % count;
        let start = if k == 0 { from.t } else { 0.0 };
        let end = if k == steps { to.t } else { 1.0 };
        if end > start {
            out.push(edges[i].part(start, end));
            points.push(if k == 0 {
                point(from)
            } else {
                names[i].clone()
            });
        }
    }
    let [start, end] = [from, to].map(|spot| edges[spot.edge].curve.eval(spot.t));
    out.push(Drawn::line(cut, end, start));
    points.push(point(to));
    let mut part = panel_of(&out, &points);
    part.chains = chains(panel, &out);
    let length = |panel: &Panel, leg: &String| {
        let shape = panel.edges.get(leg).and_then(|e| EdgeShape::new(panel, e));
        shape.map_or(0.0, |s| s.length_mm)
    };
    for (name, dart) in &panel.darts {
        let [kept, whole] =
            [&part, panel].map(|p| -> f64 { dart.legs.iter().map(|l| length(p, l)).sum() });
        if (whole - kept).abs() < SAME_MM {
            part.darts.insert(name.clone(), dart.clone());
        } else if kept > 0.0 {
            return Err(format!(
                "the line goes through the dart or pleat \"{name}\""
            ));
        }
    }
    Ok(part)
}

/// Whether a place lies in a shape or on its outline.
fn holds(line: &[Point], at: Point) -> bool {
    let next = line.iter().cycle().skip(1);
    let sides = || line.iter().zip(next.clone());
    let crossed = sides().filter(|(a, b)| {
        (a.y > at.y) != (b.y > at.y) && at.x < a.x + (at.y - a.y) * (b.x - a.x) / (b.y - a.y)
    });
    let is_near = |(a, b): (&Point, &Point)| {
        Line::new(*a, *b).nearest(at, 1e-6).distance_sq < SAME_MM * SAME_MM
    };
    crossed.count() % 2 == 1 || sides().any(is_near)
}

/// A band along some edges of a panel that follow each other: the edges with their names, a part of both neighbors, and
/// the edge `inner`. Along several edges, that has a part for each of them, such as `inner_neckline`.
///
/// # Errors
///
/// Says why there is no such band.
pub fn facing(panel: &Panel, along: &[String], depth_mm: f64) -> Result<Panel, String> {
    const INNER: &str = "inner";
    let edges = drawn(panel)?;
    let count = edges.len();
    let place = |name: &String| {
        let at = edges.iter().position(|e| e.name == *name);
        at.ok_or_else(|| format!("it has no edge \"{name}\""))
    };
    let places: Vec<usize> = along.iter().map(place).collect::<Result<_, _>>()?;
    // In the order of the outline, from the one that none of the others leads to.
    let is_first = |i: &&usize| !places.contains(&((**i + count - 1) % count));
    let first = places.iter().find(is_first).copied();
    let first = first.ok_or("a facing goes along some of the edges, and not all around")?;
    let last = (first + places.len() - 1) % count;
    let own: Vec<&Drawn> = (0..places.len())
        .map(|k| &edges[(first + k) % count])
        .collect();
    if (0..places.len()).any(|k| !places.contains(&((first + k) % count))) {
        return Err("its edges have to follow each other".to_owned());
    }
    let (before, after) = (
        &edges[(first + count - 1) % count],
        &edges[(last + 1) % count],
    );
    // Where the inner edge meets the neighbors, which stay, and where its parts meet each other.
    let inner_mm = -depth_mm;
    let ends = |pair: [(&Drawn, f64); 2]| meeting(pair).unwrap_or([1.0, 0.0]);
    let [far_at, start] = ends([(before, 0.0), (own[0], inner_mm)]);
    let [end, near_at] = ends([(own[own.len() - 1], inner_mm), (after, 0.0)]);
    for (edge, at) in [(before, far_at), (after, near_at)] {
        if !(0.0..=1.0).contains(&at) {
            let long = edge.curve.arclen(ACCURACY);
            return Err(format!(
                "\"{}\" is {long:.1} mm long, and a facing of {depth_mm:.1} mm goes beyond it",
                edge.name
            ));
        }
    }
    let (near, far) = (after.part(0.0, near_at), before.part(far_at, 1.0));
    let mut spans = vec![[start, end]; own.len()];
    for i in 1..own.len() {
        let [end, start] = ends([(own[i - 1], inner_mm), (own[i], inner_mm)]);
        (spans[i - 1][1], spans[i][0]) = (end, start);
    }
    let inner = own.iter().zip(spans).map(|(edge, span)| {
        let mut inner = edge.moved(inner_mm, span).backward();
        if own.len() > 1 {
            inner.name = format!("{INNER}_{}", edge.name);
        } else {
            INNER.clone_into(&mut inner.name);
        }
        inner
    });
    let inner: Vec<Drawn> = inner.collect();
    let mut out: Vec<Drawn> = own.into_iter().cloned().collect();
    let parts: Vec<String> = inner.iter().rev().map(|e| e.name.clone()).collect();
    out.push(near);
    out.extend(inner.into_iter().rev());
    out.push(far);
    close(&mut out);
    let names: Vec<String> = out.iter().map(|e| format!("start_of_{}", e.name)).collect();
    let mut new = panel_of(&out, &names);
    new.chains = chains(panel, &out);
    if parts.len() > 1 {
        new.chains.insert(INNER.to_owned(), parts);
    }
    Ok(new)
}

/// Makes an edge longer by `by_mm`, and one across from it, by spreading the shape between them evenly. Each of the two is
/// one or several edges that follow each other. The middle keeps its grain.
///
/// # Errors
///
/// Says why the shape cannot be spread.
pub fn spread(
    panel: &Panel,
    [wide, other]: [&[String]; 2],
    by_mm: [f64; 2],
) -> Result<Panel, String> {
    const ROUNDS: usize = 12;
    const CLOSE_MM: f64 = 1e-6;
    /// Three quarters of a circle. One curve cannot go around much more.
    const WIDEST_FAN: f64 = 1.5 * std::f64::consts::PI;
    no_darts(panel)?;
    let edges = drawn(panel)?;
    let count = edges.len();
    let run = |names: &[String]| -> Result<Vec<usize>, String> {
        let place = |name: &String| {
            let at = edges.iter().position(|e| e.name == *name);
            at.ok_or_else(|| format!("it has no edge \"{name}\""))
        };
        let places: Vec<usize> = names.iter().map(place).collect::<Result<_, _>>()?;
        let is_next = |pair: &[usize]| pair[1] == (pair[0] + 1) % count;
        if places.is_empty() || !places.windows(2).all(is_next) {
            return Err(
                "the edges have to follow each other, in the order of the outline".to_owned(),
            );
        }
        Ok(places)
    };
    let runs = [run(wide)?, run(other)?];
    if runs[0].iter().any(|i| runs[1].contains(i)) {
        return Err("it is spread between two different edges".to_owned());
    }
    let goes_on = |[a, b]: [&Vec<usize>; 2]| b[0] == (a[a.len() - 1] + 1) % count;
    if goes_on([&runs[0], &runs[1]]) || goes_on([&runs[1], &runs[0]]) {
        let [a, b] = [0, 1].map(|i| &edges[runs[i][0]].name);
        return Err(format!(
            "\"{a}\" and \"{b}\" meet in a corner. The second one has to lie across from the first"
        ));
    }
    let whole = runs.each_ref().map(|run| length(&edges, run));
    for ((run, whole), by) in runs.iter().zip(whole).zip(by_mm) {
        if whole + by <= 0.1 * whole {
            return Err(format!(
                "\"{}\" is {whole:.1} mm long, and cannot get shorter by {:.1} mm",
                edges[run[0]].name, -by
            ));
        }
    }
    // An edge that is not square to the cuts, or that curves, gets longer by a little less than they open.
    let mut open = by_mm;
    let mut out = opened(&edges, &runs, open, CUTS);
    let fan = out.fan.abs();
    if fan > WIDEST_FAN {
        return Err(format!(
            "spread like that, it is a fan of {:.0} degrees. Make it of several panels, each with a part of the width",
            fan.to_degrees()
        ));
    }
    let cuts = if fan > QUARTER { 4 * CUTS } else { CUTS };
    for _ in 0..ROUNDS {
        out = opened(&edges, &runs, open, cuts);
        let long = |i: &usize| length(&out.edges[*i], &Vec::from_iter(0..out.edges[*i].len()));
        let found = runs.each_ref().map(|run| run.iter().map(long).sum::<f64>());
        let missing = [0, 1].map(|i| whole[i] + by_mm[i] - found[i]);
        if missing.iter().all(|mm| mm.abs() < CLOSE_MM) {
            break;
        }
        open = [open[0] + missing[0], open[1] + missing[1]];
    }
    let mut names = Vec::new();
    let mut parted = panel.chains.clone();
    for ((edge, parts), start) in edges.iter().zip(&out.edges).zip(starts(panel)) {
        names.push(start);
        names.extend(parts[1..].iter().map(|part| format!("{}_start", part.name)));
        if parts.len() > 1 {
            let new: Vec<String> = parts.iter().map(|part| part.name.clone()).collect();
            let known = parted.values_mut().find(|chain| chain.contains(&edge.name));
            if let Some(chain) = known {
                let at = chain
                    .iter()
                    .position(|name| *name == edge.name)
                    .unwrap_or(0);
                chain.splice(at..=at, new);
            } else {
                parted.insert(edge.name.clone(), new);
            }
        }
    }
    let mut all = out.edges.concat();
    close(&mut all);
    let mut new = panel_of(&all, &names);
    new.chains = parted;
    Ok(new)
}

fn length(edges: &[Drawn], run: &[usize]) -> f64 {
    run.iter().map(|i| edges[*i].curve.arclen(ACCURACY)).sum()
}

/// A shape after it was spread.
struct Opened {
    /// Each edge, in several parts where one curve cannot go around so far.
    edges: Vec<Vec<Drawn>>,
    /// The angle that all cuts together turn by.
    fan: f64,
}

/// So many cuts, evenly spread, are as good as a smooth change over a quarter of a circle.
const CUTS: u32 = 64;
const QUARTER: f64 = std::f64::consts::FRAC_PI_2;

/// How the parts of a shape move when it is cut many times between two runs of its edges, and each cut opens.
struct Cuts {
    /// The motion of what lies beyond each cut, the first one before any of them.
    motions: Vec<Affine>,
    /// How far they have turned there.
    turns: Vec<f64>,
}

impl Cuts {
    /// `count` cuts, each of which opens by its share of `open_mm`. The outline goes along the first run, and back along
    /// the other one.
    fn new(
        edges: &[Drawn],
        [wide, other]: &[Vec<usize>; 2],
        open_mm: [f64; 2],
        count: u32,
    ) -> Self {
        let at = |run: &[usize], share: f64| -> Point {
            let mut left = share * length(edges, run);
            for (k, i) in run.iter().enumerate() {
                let own = edges[*i].curve.arclen(ACCURACY);
                if left <= own || k + 1 == run.len() {
                    return edges[*i].curve.eval(edges[*i].at(left / own));
                }
                left -= own;
            }
            edges[run[0]].curve.p0
        };
        // Beyond a cut is where the first run goes on to. All of them open the same way, square to the one in the middle.
        let across = at(other, 0.5) - at(wide, 0.5);
        let way = Vec2::new(across.y, -across.x) / across.hypot();
        let (mut motions, mut turns) = (vec![Affine::IDENTITY], vec![0.0]);
        for k in 0..count {
            let share = (f64::from(k) + 0.5) / f64::from(count);
            let (a, b) = (at(wide, share), at(other, 1.0 - share));
            let [open_a, open_b] = open_mm.map(|by| by / f64::from(count));
            let turn = (open_a - open_b) / a.distance(b);
            // Half of the turn comes before what it opens at both ends, and half of it after that.
            let along = Affine::rotate(turn / 2.0) * (way * open_b).to_point();
            let one = Affine::rotate_about(turn, b).then_translate(along.to_vec2());
            motions.push(motions[motions.len() - 1] * one);
            turns.push(turns[turns.len() - 1] + turn);
        }
        Self { motions, turns }
    }

    fn fan(&self) -> f64 {
        self.turns[self.turns.len() - 1]
    }

    /// Half of the turn goes to each side.
    fn upright(&self) -> Affine {
        Affine::rotate(-self.fan() / 2.0)
    }

    /// What lies beyond all cuts.
    fn last(&self) -> Affine {
        self.motions[self.motions.len() - 1]
    }

    /// The cut before a share of the way from the first one to the last one, and the way from there to the next.
    #[expect(clippy::cast_precision_loss, reason = "there are a few hundred cuts")]
    fn between(&self, share: f64) -> (usize, f64) {
        let cuts = (self.motions.len() - 1) as f64;
        let at = (share * cuts).clamp(0.0, cuts);
        let low = index(at.floor(), self.motions.len() - 1);
        (low, at - at.floor().min(cuts - 1.0))
    }

    /// Where a place goes that was at a share of the way.
    fn moved(&self, share: f64, place: Point) -> Point {
        let (low, part) = self.between(share);
        self.upright() * (self.motions[low] * place).lerp(self.motions[low + 1] * place, part)
    }

    fn turned(&self, share: f64, way: Vec2) -> Vec2 {
        let (low, part) = self.between(share);
        let turn = self.turns[low] + part * (self.turns[low + 1] - self.turns[low]);
        (Affine::rotate(turn - self.fan() / 2.0) * way.to_point()).to_vec2()
    }
}

/// The edges after many cuts between two runs of them, each of which opens by its share of `open_mm`.
fn opened(
    edges: &[Drawn],
    runs: &[Vec<usize>; 2],
    open_mm: [f64; 2],
    count_of_cuts: u32,
) -> Opened {
    let [wide, other] = runs;
    let count = edges.len();
    let cuts = Cuts::new(edges, runs, open_mm, count_of_cuts);
    let fan = cuts.fan();
    let one = |(i, edge): (usize, &Drawn)| -> Vec<Drawn> {
        let place_in = |run: &[usize]| run.iter().position(|j| *j == i);
        let (run, is_forward) = match (place_in(wide), place_in(other)) {
            (Some(_), _) => (wide, true),
            (_, Some(_)) => (other, false),
            _ => {
                let after = |j: usize| (j + count - wide[0]) % count;
                let is_beyond = after(i) >= wide.len() && after(i) < after(other[0]);
                let motion = if is_beyond {
                    cuts.last()
                } else {
                    Affine::IDENTITY
                };
                let curve = cuts.upright() * motion * edge.curve;
                return vec![Drawn {
                    curve,
                    ..edge.clone()
                }];
            }
        };
        let before: Vec<usize> = run.iter().take_while(|j| **j != i).copied().collect();
        let (own, whole) = (edge.curve.arclen(ACCURACY), length(edges, run));
        let before = length(edges, &before);
        let share = |part: f64| {
            let share = (before + part * own) / whole;
            if is_forward { share } else { 1.0 - share }
        };
        let place = |part: f64| cuts.moved(share(part), edge.curve.eval(edge.at(part)));
        let end = |part: f64| {
            let way = match part {
                0.0 => edge.ways()[0],
                1.0 => edge.ways()[1],
                _ => edge.beside(edge.at(part), 0.0).1,
            };
            (place(part), cuts.turned(share(part), way))
        };
        let piece = |[from, to]: [f64; 2], name: String| {
            let ends = [end(from), end(to)];
            let chord = ends[1].0 - ends[0].0;
            let is_straight = |way: Vec2| way.cross(chord).abs() < 1e-6 * chord.hypot();
            if edge.is_line && ends.iter().all(|(_, way)| is_straight(*way)) {
                return Drawn::line(name, ends[0].0, ends[1].0);
            }
            Drawn {
                name,
                curve: fitted(ends, |along| place(from + along * (to - from))),
                is_line: false,
            }
        };
        let around = (fan * own / whole).abs();
        if around <= QUARTER {
            return vec![piece([0.0, 1.0], edge.name.clone())];
        }
        let parts = (around / QUARTER).ceil();
        let stops = std::iter::successors(Some(0.0), |k| Some(k + 1.0)).take_while(|k| *k < parts);
        let part = |k: f64| {
            piece(
                [k / parts, (k + 1.0) / parts],
                format!("{}_{}", edge.name, k + 1.0),
            )
        };
        stops.map(part).collect()
    };
    Opened {
        edges: edges.iter().enumerate().map(one).collect(),
        fan,
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a place in a short list"
)]
fn index(at: f64, count: usize) -> usize {
    (at.max(0.0) as usize).min(count - 1)
}
