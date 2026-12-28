//! Printing one half of a piece that is cut on a fold.

use kurbo::{Line, ParamCurveNearest, Point};
use seamwright_model::Panel;

use crate::cut::{CutPattern, EdgeLabel, EdgePlace, outer_ends};
use crate::outline::EdgeShape;
use crate::path::SAME_PLACE_MM;
use crate::trims::StrapLines;

/// The half of a pattern that its author drew, to cut on a fold. `None` for a panel that was
/// drawn whole, and when the two halves are not cut and marked alike.
pub(crate) fn halved(whole: &CutPattern, panel: &Panel) -> Option<CutPattern> {
    let axis = panel.fold_x_mm?;
    let drawn = panel.edges.get(panel.outline.first()?)?;
    let ends = [&drawn.from, &drawn.to].map(|p| panel.points.get(p).map_or(axis, |p| p.x_mm));
    let side = if ends[0] + ends[1] > 2.0 * axis {
        1.0
    } else {
        -1.0
    };
    let is_here = |p: Point| (p.x - axis) * side > -SAME_PLACE_MM;
    let image = |p: Point| Point::new(2.0 * axis - p.x, p.y);
    let is_alike = |a: Point, b: Point| a.distance(b) < SAME_PLACE_MM / 2.0;
    let is_even = |points: &[Point]| {
        points
            .iter()
            .all(|p| points.iter().any(|q| is_alike(image(*p), *q)))
    };
    let cut_line = half_of(&whole.cut_line, axis, side)?;
    let other_half = half_of(&whole.cut_line, axis, -side)?;
    if !same_course(&cut_line, &other_half, image) || !is_even(&outer_ends(&whole.notches)) {
        return None;
    }
    let labels = labels_here(whole, axis, side)?;
    let (own_marks, patches) = whole
        .marks
        .split_at(panel.marks.len().min(whole.marks.len()));
    let pairs = patches_here(patches, axis, side)?;
    // A mark and its image were given two names, which end in the side.
    let single = |(name, mark): &(String, Vec<Point>)| {
        let is_crossing = mark.iter().all(|p| (p.x - axis).abs() < SAME_PLACE_MM);
        let short = name
            .get(..name.len().saturating_sub(2))
            .filter(|_| !is_crossing);
        (short.unwrap_or(name).to_owned(), mark.clone())
    };
    let is_mark_here = |mark: &&(String, Vec<Point>)| mark.1.iter().all(|p| is_here(*p));
    Some(CutPattern {
        dots: dots_here(whole, axis, side),
        fold: Some([*cut_line.last()?, *cut_line.first()?]),
        is_uneven: false,
        sewing_line: half_of(&whole.sewing_line, axis, side)?,
        notches: whole
            .notches
            .iter()
            .filter(|n| is_here(n.outer))
            .copied()
            .collect(),
        caught: straps_here(whole, axis, side),
        dart_hems: whole
            .dart_hems
            .iter()
            .filter(|line| line.iter().all(|p| is_here(*p)))
            .cloned()
            .collect(),
        pleats: whole
            .pleats
            .iter()
            .filter_map(|p| p.half(axis, side))
            .collect(),
        darts: whole
            .darts
            .iter()
            .filter(|d| is_here(d[1]))
            .copied()
            .collect(),
        marks: own_marks
            .iter()
            .filter(is_mark_here)
            .map(single)
            .chain(pairs)
            .collect(),
        openings: whole
            .openings
            .iter()
            .filter(|o| is_here(o.at))
            .cloned()
            .collect(),
        edges: edges_here(whole, axis, side),
        cut_line,
        labels,
        ..whole.clone()
    })
}

/// What is sewn onto one side. It is not mirrored by itself: a pair of pockets is one on the half, one in the
/// middle is cut in two by the fold like the piece, and anything else needs the whole pattern.
fn patches_here(
    patches: &[(String, Vec<Point>)],
    axis: f64,
    side: f64,
) -> Option<Vec<(String, Vec<Point>)>> {
    let image = |p: Point| Point::new(2.0 * axis - p.x, p.y);
    let is_image_of = |line: &[Point], other: &[Point]| {
        let near = |p: &Point| {
            let mut points = other.iter();
            points.any(|q| image(*p).distance(*q) < SAME_PLACE_MM / 2.0)
        };
        line.iter().all(near)
    };
    let (middle, others): (Vec<_>, Vec<_>) = patches
        .iter()
        .partition(|(_, line)| line.len() > 2 && is_image_of(line, line));
    let mut out = Vec::new();
    for (name, line) in &middle {
        let half = half_of(&line[..line.len() - 1], axis, side)?;
        out.push((name.clone(), half));
    }
    let is_here = |p: &Point| (p.x - axis) * side > -SAME_PLACE_MM;
    let here = others.iter().filter(|(_, line)| line.iter().all(is_here));
    for (name, line) in here {
        let (other, _) = others.iter().find(|(_, o)| is_image_of(line, o))?;
        out.push((format!("{name} / {other}"), line.clone()));
    }
    (2 * (out.len() - middle.len()) == others.len()).then_some(out)
}

/// A whole pattern of a panel that was drawn as a half. An edge across the fold is one edge, and has its
/// letter and its name once.
pub(crate) fn joined_at_fold(mut whole: CutPattern, panel: &Panel) -> CutPattern {
    let Some(axis) = panel.fold_x_mm else {
        return whole;
    };
    let image = |p: Point| Point::new(2.0 * axis - p.x, p.y);
    let is_image = |a: Point, b: Point| a.distance(image(b)) < SAME_PLACE_MM / 2.0;
    for (name, parts) in &panel.chains {
        let [first, last] = &parts[..] else { continue };
        let touches = |edge: &String| {
            let edge = panel.edges.get(edge);
            let ends = edge.into_iter().flat_map(|e| [&e.from, &e.to]);
            let mut ends = ends.filter_map(|p| panel.points.get(p));
            ends.any(|p| (p.x_mm - axis).abs() < SAME_PLACE_MM)
        };
        if !touches(first) || !touches(last) {
            continue;
        }
        let place = |edge: &String| whole.edges.iter().position(|e| e.names[0] == *edge);
        if let (Some(a), Some(b)) = (place(first), place(last)) {
            name.clone_into(&mut whole.edges[a].names[0]);
            whole.edges.remove(b);
        }
        let on = |label: &EdgeLabel, edge: &String| {
            let shape = panel.edges.get(edge).and_then(|e| EdgeShape::new(panel, e));
            shape.is_some_and(|s| {
                let mut sides = s.points.windows(2);
                sides.any(|w| {
                    Line::new(w[0], w[1]).nearest(label.at, 1e-3).distance_sq < SAME_PLACE_MM
                })
            })
        };
        let twice = whole.labels.iter().position(|label| {
            let mut others = whole.labels.iter();
            on(label, last)
                && others
                    .any(|o| on(o, first) && o.texts == label.texts && is_image(o.at, label.at))
        });
        if let Some(i) = twice {
            whole.labels.remove(i);
        }
    }
    whole
}

/// The labels on one side, with the texts of both where they differ. `None` when the sides have other
/// labels.
fn labels_here(whole: &CutPattern, axis: f64, side: f64) -> Option<Vec<EdgeLabel>> {
    let image = |p: Point| Point::new(2.0 * axis - p.x, p.y);
    let here = whole.labels.iter();
    let here = here.filter(|l| (l.at.x - axis) * side > -SAME_PLACE_MM);
    let both = here.map(|label| {
        let is_other = |l: &&EdgeLabel| l.at.distance(image(label.at)) < SAME_PLACE_MM / 2.0;
        let other = whole.labels.iter().find(is_other)?;
        let mut label = label.clone();
        if label.texts != other.texts {
            label.texts[0] = format!("{}, {}", label.texts[0], other.texts[0]);
        }
        Some(label)
    });
    both.collect()
}

/// The names of the edges on one side, as the author gave them to the half. An edge across the fold is
/// named on this side of it.
fn edges_here(whole: &CutPattern, axis: f64, side: f64) -> Vec<EdgePlace> {
    let has = |name: &str| whole.edges.iter().any(|e| e.names[0] == name);
    let here = whole.edges.iter().filter_map(|edge| {
        let name = &edge.names[0];
        let is_here = (edge.at.x - axis) * side > -SAME_PLACE_MM;
        let short = name
            .strip_suffix("_l")
            .or_else(|| name.strip_suffix("_r"))
            .filter(|short| has(&format!("{short}_l")) && has(&format!("{short}_r")));
        let mut out = edge.clone();
        match short {
            Some(_) if !is_here => return None,
            Some(short) => out.names = vec![short.to_owned()],
            None if !is_here => {
                out.at.x = 2.0 * axis - edge.at.x;
                out.inward.x = -edge.inward.x;
            }
            None => {}
        }
        Some(out)
    });
    here.collect()
}

/// The dots of both sides on one of them. One that only one side needs does no harm on the other.
fn dots_here(whole: &CutPattern, axis: f64, side: f64) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::new();
    for dot in &whole.dots {
        let away = (dot.x - axis).abs();
        let here = Point::new(axis + side * away, dot.y);
        if out.iter().all(|known| known.distance(here) > SAME_PLACE_MM) {
            out.push(here);
        }
    }
    out
}

/// The part of a closed polygon on one side of an upright line, from the line and back to it.
/// `None` when the polygon does not cross the line exactly twice.
fn half_of(polygon: &[Point], axis: f64, side: f64) -> Option<Vec<Point>> {
    /// A point this close to the line is on it.
    const ON_LINE_MM: f64 = 1e-6;
    let reach = |p: Point| (p.x - axis) * side;
    let n = polygon.len();
    let mut kept: Vec<Point> = Vec::new();
    for i in 0..n {
        let (p, q) = (polygon[i], polygon[(i + 1) % n]);
        if reach(p) > ON_LINE_MM {
            kept.push(p);
        } else if reach(p) > -ON_LINE_MM {
            kept.push(Point::new(axis, p.y));
        }
        if reach(p).min(reach(q)) < -ON_LINE_MM && reach(p).max(reach(q)) > ON_LINE_MM {
            let on_line = p.lerp(q, (axis - p.x) / (q.x - p.x));
            kept.push(Point::new(axis, on_line.y));
        }
    }
    kept.dedup_by(|a, b| a.distance(*b) < ON_LINE_MM);
    let is_on = |p: &Point| reach(*p).abs() <= ON_LINE_MM;
    if kept.iter().filter(|p| is_on(p)).count() != 2 {
        return None;
    }
    let first =
        (0..kept.len()).find(|i| is_on(&kept[*i]) && !is_on(&kept[(i + 1) % kept.len()]))?;
    kept.rotate_left(first);
    Some(kept)
}

/// True when two lines from the fold are mirror images, however many points each has.
fn same_course(line: &[Point], other: &[Point], image: impl Fn(Point) -> Point) -> bool {
    let near = |p: Point, line: &[Point]| {
        line.windows(2).any(|w| {
            let along = w[1] - w[0];
            let share = ((p - w[0]).dot(along) / along.hypot2().max(1e-12)).clamp(0.0, 1.0);
            p.distance(w[0] + along * share) < 0.1
        })
    };
    line.iter().all(|p| near(image(*p), other)) && other.iter().all(|p| near(image(*p), line))
}

/// What lies of each strap on one side of the fold. A strap that has another one as its mirror
/// image stands for both.
fn straps_here(whole: &CutPattern, axis: f64, side: f64) -> Vec<StrapLines> {
    let reach = |p: &Point| (p.x - axis) * side;
    let clip = |p: Point| {
        if reach(&p) < 0.0 {
            Point::new(axis, p.y)
        } else {
            p
        }
    };
    let mut out = Vec::new();
    for strap in &whole.caught {
        if strap.line.iter().all(|p| reach(p) <= SAME_PLACE_MM) {
            continue;
        }
        let image = 2.0 * axis - strap.foot.x;
        let is_image = |other: &&StrapLines| {
            (other.foot.x - image).abs() < SAME_PLACE_MM && other.name != strap.name
        };
        out.push(StrapLines {
            name: match whole.caught.iter().find(is_image) {
                Some(other) => format!("{}, {}", strap.name, other.name),
                None => strap.name.clone(),
            },
            line: strap.line.iter().map(|p| clip(*p)).collect(),
            foot: clip(strap.foot),
            ..strap.clone()
        });
    }
    out
}
