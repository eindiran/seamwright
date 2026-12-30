//! Whether pieces can lie on each other the way their seams ask for.
//!
//! Equal lengths are not enough. A half that was not cut mirrored, or two edges that were
//! swapped, give seams of the right length that nobody can sew.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::{Line, ParamCurveNearest, Point, Vec2};

use crate::geometry::joined::{Groups, Stretch, ends_of, is_symmetric, joined_by, piece_of};
use crate::geometry::outline::{EdgeShape, SMOOTH_DEG, corner_angles, sewing_line};
use crate::geometry::path::{Path, SAME_PLACE_MM, paths};
use crate::{Code, Design, Diagnostic, Face, Kind, Layer, Panel, Seam};

pub(crate) fn check(design: &Design, all: &[Stretch]) -> Vec<Diagnostic> {
    let (mut found, torn) = corners_torn(design, all);
    found.extend(twisted(design, all));
    found.extend(turned_around(design, all, torn));
    for (name, seam) in &design.seams {
        found.extend(apart(design, name, seam).map(|d| d.at(design.source(Kind::Seam, name))));
    }
    found
}

/// The ends of a band that is laid once around a tube come together, or lie over each other.
fn join_bands(design: &Design, own: &mut Groups) {
    for (name, seam) in &design.seams {
        let others = design.seams.iter().filter(|(n, _)| *n != name);
        let joined = joined_by(design, others.map(|(n, s)| (n.as_str(), s)));
        let paths = paths(design, seam);
        let ends: Vec<_> = paths.iter().map(|p| ends_of(design, p)).collect();
        let is_tube = paths.iter().zip(&ends).any(|(path, ends)| {
            let Some((start, end)) = ends else {
                return false;
            };
            start == end || (path.legs.len() > 1 && joined.has_both(start, end))
        });
        if is_tube {
            for (start, end) in ends.into_iter().flatten() {
                own.join([start, end]);
            }
        }
    }
}

/// Seams that bring one corner of a piece to two different corners of another.
///
/// Two corners of one piece do meet where the piece is sewn to itself, as at the seam of a tube.
/// Where only other pieces bring them together, an edge is in the wrong seam or turned around.
///
/// Gives the pairs of pieces that it reports as well, with their names in order.
fn corners_torn(design: &Design, all: &[Stretch]) -> (Vec<Diagnostic>, BTreeSet<[String; 2]>) {
    let (mut met, mut own) = (Groups::default(), Groups::default());
    let mut seams_at: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for stretch in all {
        for end in &stretch.ends {
            let names: Vec<(&str, String)> =
                end.iter().map(|p| (p.piece, p.name(design))).collect();
            for (_, name) in &names {
                seams_at
                    .entry(name.clone())
                    .or_default()
                    .insert(stretch.seam);
            }
            let pieces: BTreeSet<&str> = names.iter().map(|(piece, _)| *piece).collect();
            for piece in pieces {
                own.join(
                    names
                        .iter()
                        .filter(|(p, _)| *p == piece)
                        .map(|(_, n)| n.clone()),
                );
            }
            met.join(names.into_iter().map(|(_, name)| name));
        }
    }
    join_bands(design, &mut own);
    let mut found = Vec::new();
    let mut reported: BTreeSet<[String; 2]> = BTreeSet::new();
    for group in met.groups() {
        let names: Vec<&String> = group.iter().collect();
        for (i, first) in names.iter().enumerate() {
            let piece = |name: &str| piece_of(design, name);
            let Some(torn) = piece(first) else { continue };
            // Straps and the like are bent as needed.
            if design.trims.contains_key(torn) {
                continue;
            }
            let other = names[i + 1..]
                .iter()
                .find(|n| piece(n) == Some(torn) && !own.has_both(first, n));
            let Some(second) = other else { continue };
            let through: Vec<&String> = names
                .iter()
                .copied()
                .filter(|n| piece(n) != Some(torn))
                .collect();
            let Some(between) = through.iter().find(|n| {
                let seams = &seams_at[**n];
                [first, second]
                    .iter()
                    .all(|c| !seams.is_disjoint(&seams_at[c.as_str()]))
            }) else {
                continue;
            };
            let partner = piece(between).unwrap_or_default().to_owned();
            let mut pair = [torn.to_owned(), partner.clone()];
            pair.sort_unstable();
            if !reported.insert(pair) {
                continue;
            }
            let seams: BTreeSet<&str> = [first, second]
                .iter()
                .flat_map(|c| {
                    seams_at[c.as_str()]
                        .intersection(&seams_at[between.as_str()])
                        .copied()
                })
                .collect();
            let seams: Vec<String> = seams.iter().map(|s| format!("\"{s}\"")).collect();
            let message = format!(
                "the seams bring {between} to {first} and to {second}, which are two different corners: {}",
                seams.join(", ")
            );
            found.push(
                Diagnostic::warning(Code::CornersApart, message)
                    .with_help(format!(
                        "check which edges of \"{torn}\" and \"{partner}\" are sewn to each other{}",
                        hand(design, torn, &partner)
                    ))
                    .at(design.source(Kind::Piece, torn)),
            );
        }
    }
    (found, reported)
}

/// A place of a strip where a seam of another piece starts, ends, or turns.
struct Met {
    seam: String,
    edge: String,
    position: Point,
    /// True when the other piece turns a corner there.
    is_corner: bool,
}

/// Whether a piece is only a part of its side of a strip, such as one of a patchwork. Each part turns elsewhere.
fn has_others(design: &Design, piece: &str, met: &[Met]) -> bool {
    let mut layers = met.iter().flat_map(|m| &design.seams[&m.seam].layers);
    layers.any(|layer| {
        let (own, others): (Vec<_>, Vec<_>) = layer.runs.iter().partition(|r| r.piece == piece);
        !own.is_empty() && !others.is_empty()
    })
}

/// Two sides of a box that turn their corners at different places of the strip between them.
fn twisted(design: &Design, all: &[Stretch]) -> Vec<Diagnostic> {
    /// Less than this is lost in the bulk of a corner.
    const SLACK_MM: f64 = 5.0;
    // For each strip and each piece on it: the edge of the strip, and where corners meet it.
    let mut met: BTreeMap<(&str, &str), Vec<Met>> = BTreeMap::new();
    for (seam, end) in all.iter().flat_map(|s| s.ends.iter().map(|e| (s.seam, e))) {
        for side in end {
            let is_corner = side.corner(design).is_some_and(|corner| {
                let angles = design.panel_of(side.piece).map_or_default(corner_angles);
                angles
                    .iter()
                    .any(|(n, angle)| n == corner && (angle - 180.0).abs() > SMOOTH_DEG)
            });
            for strip in end.iter().filter(|p| p.piece != side.piece) {
                met.entry((strip.piece, side.piece)).or_default().push(Met {
                    seam: seam.to_owned(),
                    edge: strip.edge.to_owned(),
                    position: strip.position,
                    is_corner,
                });
            }
        }
    }
    let mut found = Vec::new();
    let pairs: Vec<_> = met.iter().collect();
    for (i, ((strip, first), here)) in pairs.iter().enumerate() {
        for ((other_strip, second), there) in &pairs[i + 1..] {
            // In one layer they follow each other, as the squares of a patchwork do.
            let is_one_layer = || {
                let seams = here.iter().map(|m| &design.seams[&m.seam]);
                let mut layers = seams.flat_map(|s| &s.layers);
                let has = |layer: &Layer, piece: &str| layer.runs.iter().any(|r| r.piece == piece);
                layers.any(|l| has(l, first) && has(l, second))
            };
            if strip != other_strip
                || is_one_layer()
                || has_others(design, first, here)
                || has_others(design, second, there)
                || !is_same_shape(design, first, second)
            {
                continue;
            }
            let Some((along, other_way)) =
                direction(design, strip, here).zip(direction(design, strip, there))
            else {
                continue;
            };
            let shares_edge = here.iter().any(|a| there.iter().any(|b| a.edge == b.edge));
            // Beside each other on one side of it, such as two ears, they may turn anywhere.
            let across = |list: &[Met]| {
                let sum: f64 = list.iter().map(|m| along.cross(m.position.to_vec2())).sum();
                sum / f64::from(u32::try_from(list.len()).unwrap_or(u32::MAX))
            };
            let is_one_side = (across(here) - across(there)).abs() < SLACK_MM;
            if along.cross(other_way).abs() > 0.02 || shares_edge || is_one_side {
                continue;
            }
            let places = |list: &[Met]| {
                let corners = list.iter().filter(|m| m.is_corner);
                let mut places: Vec<f64> =
                    corners.map(|m| m.position.to_vec2().dot(along)).collect();
                places.sort_by(f64::total_cmp);
                places.dedup_by(|a, b| (*a - *b).abs() < SLACK_MM);
                places
            };
            let (a, b) = (places(here), places(there));
            let is_even =
                a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| (a - b).abs() < SLACK_MM);
            if is_even {
                continue;
            }
            let start = a.iter().chain(&b).copied().fold(f64::INFINITY, f64::min);
            let seams: BTreeSet<String> = here
                .iter()
                .chain(there.iter())
                .map(|m| format!("seam \"{}\"", m.seam))
                .collect();
            let seams: Vec<String> = seams.into_iter().collect();
            let list = |places: &[f64]| {
                let texts: Vec<String> =
                    places.iter().map(|p| format!("{:.0}", p - start)).collect();
                if texts.is_empty() {
                    "nowhere".to_owned()
                } else {
                    format!("at {} mm", texts.join(", "))
                }
            };
            let message = format!(
                "\"{first}\" and \"{second}\" turn their corners at different places along \"{strip}\", so the work is twisted: {}, and {}. See {}",
                list(&a),
                list(&b),
                seams.join(", ")
            );
            found.push(
                Diagnostic::warning(Code::CornersApart, message)
                    .with_help("start both seams at the same corner, and check the order of the edges in the second one")
                    .at(design.source(Kind::Seam, &there[0].seam)),
            );
        }
    }
    found
}

/// The direction of the straight edges of a strip that hold some places. `None` when they do not
/// have one.
fn direction(design: &Design, strip: &str, places: &[Met]) -> Option<Vec2> {
    let panel = design.panel_of(strip)?;
    let mut found: Option<Vec2> = None;
    for Met { edge, .. } in places {
        let shape = EdgeShape::new(panel, panel.edges.get(edge)?)?;
        let [leaving, arriving] = shape.end_directions;
        let is_straight = leaving.cross(arriving).abs() < 0.02;
        if !is_straight || found.is_some_and(|d| d.cross(leaving).abs() > 0.02) {
            return None;
        }
        found = found.or(Some(leaving));
    }
    found
}

/// A stretch of a seam along one edge of each of two pieces.
pub(crate) struct Side<'a> {
    pub pieces: [&'a str; 2],
    pub seam: &'a str,
    /// From the start of the stretch to its end, on each piece as drawn. The second piece is
    /// turned over where it lies that way on the first one.
    pub directions: [Vec2; 2],
    ends: [[Point; 2]; 2],
    is_turned_over: bool,
}

/// Every stretch for every two pieces that it holds, with the pieces in the order of their names.
pub(crate) fn sides<'a>(design: &Design, all: &[Stretch<'a>]) -> Vec<Side<'a>> {
    let mut out = Vec::new();
    for stretch in all {
        let [starts, stops] = &stretch.ends;
        let layers = &design.seams[stretch.seam].layers;
        if design.seams[stretch.seam].kind.is_within_piece() || starts.len() != layers.len() {
            continue;
        }
        let is_over = |i: usize| {
            let mirrored = design
                .pieces
                .get(starts[i].piece)
                .is_some_and(|p| p.mirrored);
            (layers[i].face == Face::Down) != mirrored
        };
        for i in 0..layers.len() {
            for j in 0..layers.len() {
                if starts[i].piece >= starts[j].piece {
                    continue;
                }
                let is_turned_over = is_over(i) != is_over(j);
                let ends = [i, j].map(|k| [starts[k].position, stops[k].position]);
                let [first, second] = ends.map(|[a, b]| b - a);
                let second = if is_turned_over {
                    Vec2::new(-second.x, second.y)
                } else {
                    second
                };
                out.push(Side {
                    pieces: [starts[i].piece, starts[j].piece],
                    seam: stretch.seam,
                    directions: [first, second],
                    ends,
                    is_turned_over,
                });
            }
        }
    }
    out
}

/// The angle from one direction to another, in degrees from -180 to 180.
pub(crate) fn turn(from: Vec2, to: Vec2) -> f64 {
    from.cross(to).atan2(from.dot(to)).to_degrees()
}

/// Two seams between the same pieces, one of which lays the second piece the other way up.
///
/// Pieces can wrap around each other, so only a turn by more than a right angle counts. It is
/// right along a strip, which goes straight on around a corner, and at an inset corner. A fan, such as the brim of a hat,
/// has every direction, so the parts of the two seams that agree best count.
fn turned_around(
    design: &Design,
    all: &[Stretch],
    mut reported: BTreeSet<[String; 2]>,
) -> Vec<Diagnostic> {
    const TWISTED_DEG: f64 = 120.0;
    /// A piece that turns by less is a strip.
    const STRIP_DEG: f64 = 30.0;
    let sides = sides(design, all);
    // For two pieces and two seams, the least turn of all their parts. `None` once a part needs none.
    let mut least: BTreeMap<([&str; 2], [&str; 2]), Option<f64>> = BTreeMap::new();
    for (i, a) in sides.iter().enumerate() {
        for b in &sides[i + 1..] {
            let is_comparable = a.pieces == b.pieces
                && a.seam != b.seam
                && a.is_turned_over == b.is_turned_over
                && !a.pieces.iter().any(|p| design.is_strap(p));
            if !is_comparable {
                continue;
            }
            let touches = (0..2).any(|k| {
                let near = |p: &Point| {
                    b.ends[k]
                        .iter()
                        .any(|q| p.distance(*q) < 5.0 * SAME_PLACE_MM)
                };
                a.ends[k].iter().any(near)
            });
            let turns = [0, 1].map(|k| turn(a.directions[k], b.directions[k]));
            let between = turn(
                Vec2::from_angle(turns[1].to_radians()),
                Vec2::from_angle(turns[0].to_radians()),
            );
            let is_strip = turns.iter().any(|t| t.abs() < STRIP_DEG);
            let is_right = touches || is_strip || between.abs() < TWISTED_DEG;
            let key = (a.pieces, [a.seam.min(b.seam), a.seam.max(b.seam)]);
            let known = least.entry(key).or_insert(Some(f64::INFINITY));
            *known = known
                .filter(|_| !is_right)
                .map(|turn| turn.min(between.abs()));
        }
    }
    let mut found = Vec::new();
    for ((pieces, [one, other]), turn) in least {
        let Some(turn) = turn.filter(|_| reported.insert(pieces.map(str::to_owned))) else {
            continue;
        };
        let [first, second] = pieces;
        let message = format!(
            "\"{first}\" and \"{second}\" cannot lie on each other at both seam \"{one}\" and seam \"{other}\": from one to the other, \"{second}\" is turned around by {turn:.0} degrees"
        );
        found.push(
            Diagnostic::warning(Code::CornersApart, message)
                .with_help("check which edges these seams join. Right sides together, a right edge meets the left edge of the other piece, as in seam(\"side\", front.side_r, back.side_l)")
                .at(design.source(Kind::Seam, other)),
        );
    }
    found
}

/// A hint for two pieces of one shape that are both cut the same way around. The one that is laid
/// on the other is to be changed.
fn hand(design: &Design, first: &str, second: &str) -> String {
    let is_in = |layers: &[Layer], piece: &str| {
        layers
            .iter()
            .flat_map(|l| &l.runs)
            .any(|r| r.piece == piece)
    };
    let is_below = design
        .seams
        .values()
        .any(|s| is_in(&s.layers[..1], second) && is_in(&s.layers[1..], first));
    let (first, second) = if is_below {
        (second, first)
    } else {
        (first, second)
    };
    let (Some(a), Some(b)) = (design.pieces.get(first), design.pieces.get(second)) else {
        return String::new();
    };
    let is_even = design.panels.get(&a.panel).is_some_and(is_symmetric);
    if a.mirrored == b.mirrored && !is_even && is_same_shape(design, first, second) {
        return format!(
            ". For right sides together, one of the two has to be the other way around: piece(\"{second}\", ..., mirrored = {})",
            if b.mirrored { "False" } else { "True" }
        );
    }
    String::new()
}

/// True when two pieces are cut from the same outline.
fn is_same_shape(design: &Design, first: &str, second: &str) -> bool {
    let (Some(a), Some(b)) = (design.panel_of(first), design.panel_of(second)) else {
        return false;
    };
    let near = |a: &[f64], b: &[f64], by: f64| {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < by)
    };
    let lengths = |panel: &Panel| -> Vec<f64> {
        let edges = panel.outline.iter().filter_map(|e| panel.edges.get(e));
        edges
            .filter_map(|e| EdgeShape::new(panel, e))
            .map(|s| s.length_mm)
            .collect()
    };
    let angles =
        |panel: &Panel| -> Vec<f64> { corner_angles(panel).into_iter().map(|c| c.1).collect() };
    std::ptr::eq(a, b) || (near(&lengths(a), &lengths(b), 1.0) && near(&angles(a), &angles(b), 1.0))
}

/// A layer as a line of evenly spaced points, seen from above the stack.
///
/// There is none on a joint. At a pleat, two layers could be read on different sides of it.
fn seen_from_above(design: &Design, seam: &Seam, layer: usize, path: &Path) -> Vec<Option<Point>> {
    const POINTS: u32 = 48;
    let is_turned_over = |piece: &str| {
        let mirrored = design.pieces.get(piece).is_some_and(|p| p.mirrored);
        (seam.layers[layer].face == Face::Down) != mirrored
    };
    let joints = path.joints();
    let at = |i: u32| {
        let fraction = f64::from(i) / f64::from(POINTS);
        let is_near = |j: &f64| (j - fraction).abs() * path.length_mm < 2.0 * SAME_PLACE_MM;
        if joints.iter().any(is_near) {
            return None;
        }
        let leg = path.leg_at(fraction)?;
        let p = leg.shape.at(leg.on_edge(fraction)).0;
        Some(if is_turned_over(&leg.run.piece) {
            Point::new(-p.x, p.y)
        } else {
            p
        })
    };
    (0..=POINTS).map(at).collect()
}

/// Two pieces that a seam joins at the mouths of two tubes, one of which goes into the other: how far the
/// outline of the second one misses that of the first one then, and how far it would when it were cut the
/// other way around.
pub(crate) fn misses_in_tube(design: &Design, seam: &Seam, layers: [usize; 2]) -> Option<[f64; 2]> {
    let paths = paths(design, seam);
    let pieces = layers.map(|i| {
        let mut runs = seam.layers[i].runs.iter().map(|r| r.piece.as_str());
        let first = runs.next()?;
        runs.all(|p| p == first).then_some(first)
    });
    let [first, second] = [pieces[0]?, pieces[1]?];
    if first == second {
        return None;
    }
    // Right sides together, both are seen from above with one of them turned over.
    let ends = |k: usize| {
        let line = seen_from_above(design, seam, layers[k], &paths[layers[k]]);
        let mut known = line.into_iter().flatten();
        Some((known.next()?, known.next_back()?))
    };
    let (one, two) = (ends(0)?, ends(1)?);
    let outline = |k: usize, piece: &str| -> Option<Vec<Point>> {
        let mirrored = design.pieces.get(piece)?.mirrored;
        let is_turned_over = (seam.layers[layers[k]].face == Face::Down) != mirrored;
        let side = if is_turned_over { -1.0 } else { 1.0 };
        let line = sewing_line(design.panel_of(piece)?).into_iter();
        Some(line.map(|p| Point::new(side * p.x, p.y)).collect())
    };
    let (own, other) = (outline(0, first)?, outline(1, second)?);
    let away = |p: Point| {
        let next = own.iter().cycle().skip(1);
        let sides = own.iter().zip(next);
        let sides = sides.map(|(a, b)| Line::new(*a, *b).nearest(p, 1e-3).distance_sq);
        sides.fold(f64::INFINITY, f64::min).sqrt()
    };
    // Along the line from one end of the seam to the other, and across it.
    let along = |from: Point, to: Point| (to - from) / (to - from).hypot().max(1e-9);
    let (here, there) = (along(one.0, one.1), along(two.0, two.1));
    let (middle, from) = (one.0.midpoint(one.1), two.0.midpoint(two.1));
    let miss = |way: f64| {
        let lay = |p: &Point| {
            let v = *p - from;
            let across = Vec2::new(-here.y, here.x);
            middle + here * (way * v.dot(there)) + across * there.cross(v)
        };
        other.iter().map(|p| away(lay(p))).fold(0.0, f64::max)
    };
    Some([miss(1.0), miss(-1.0)])
}

/// How far two lines are apart when one is moved and turned onto the other as well as possible,
/// and where along them, as a fraction.
fn distance_apart(a: &[Option<Point>], b: &[Option<Point>]) -> (f64, f64) {
    let last = f64::from(u32::try_from(a.len()).unwrap_or(u32::MAX)) - 1.0;
    let both = (0_u32..).zip(a.iter().zip(b));
    let both: Vec<(f64, Vec2, Vec2)> = both
        .filter_map(|(i, (p, q))| Some((f64::from(i) / last, (*p)?.to_vec2(), (*q)?.to_vec2())))
        .collect();
    let count = f64::from(u32::try_from(both.len()).unwrap_or(u32::MAX)).max(1.0);
    let sum = both
        .iter()
        .fold((Vec2::ZERO, Vec2::ZERO), |sum, (_, p, q)| {
            (sum.0 + *p, sum.1 + *q)
        });
    let (center_a, center_b) = (sum.0 / count, sum.1 / count);
    let pairs = || {
        both.iter()
            .map(|(at, p, q)| (*at, *p - center_a, *q - center_b))
    };
    let (dot, cross) = pairs().fold((0.0, 0.0), |(dot, cross), (_, p, q)| {
        (dot + q.dot(p), cross + q.cross(p))
    });
    let turn = Vec2::from_angle(f64::atan2(cross, dot));
    let turned = |v: Vec2| Vec2::new(v.x * turn.x - v.y * turn.y, v.x * turn.y + v.y * turn.x);
    let gaps = pairs().map(|(at, p, q)| ((p - turned(q)).hypot(), at));
    gaps.fold(
        (0.0, 0.0),
        |best, gap| if gap.0 > best.0 { gap } else { best },
    )
}

/// Two pieces of the same shape whose outlines do not lie on each other along their seam.
fn apart(design: &Design, name: &str, seam: &Seam) -> Option<Diagnostic> {
    if seam.kind.is_within_piece() {
        return None;
    }
    let paths = paths(design, seam);
    let piece_of = |path: &Path| {
        let first = path.legs.first()?.run.piece.clone();
        path.legs
            .iter()
            .all(|l| l.run.piece == first)
            .then_some(first)
    };
    let (first, first_path) = (piece_of(paths.first()?)?, paths.first()?);
    let first_line = seen_from_above(design, seam, 0, first_path);
    paths.iter().enumerate().skip(1).find_map(|(layer, path)| {
        let second = piece_of(path)?;
        if second == first || !is_same_shape(design, &first, &second) {
            return None;
        }
        let line = seen_from_above(design, seam, layer, path);
        let (gap, at) = distance_apart(&first_line, &line);
        if gap < 3.0 + 0.01 * first_path.length_mm {
            return None;
        }
        let message = format!(
            "\"{first}\" and \"{second}\" have the same shape, but do not lie on each other along seam \"{name}\": {:.0} mm along it, they are {gap:.0} mm apart",
            at * first_path.length_mm
        );
        let help = match hand(design, &first, &second) {
            hint if hint.is_empty() => {
                let is_turned = |name: &String| design.pieces.get(name).is_some_and(|p| p.mirrored);
                let order = "check the order of the edges in both layers";
                if is_turned(&first) || is_turned(&second) {
                    order.to_owned()
                } else {
                    format!(
                        "{order}. The order is the same in both when one is cut the other way around: piece(\"{second}\", ..., mirrored = True)"
                    )
                }
            }
            hint => hint.trim_start_matches(". ").to_owned(),
        };
        Some(Diagnostic::warning(Code::CornersApart, message).with_help(help))
    })
}
