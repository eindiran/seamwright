//! Whether pieces can lie on each other the way their seams ask for.
//!
//! Equal lengths are not enough. A half that was not cut mirrored, or two edges that were
//! swapped, give seams of the right length that nobody can sew.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::{Point, Vec2};
use seamwright_model::{Code, Design, Diagnostic, Face, Kind, Panel, Seam};

use crate::cut::SMOOTH_DEG;
use crate::meet::{Groups, Stretch, ends_of, is_symmetric, joined_by};
use crate::outline::{EdgeShape, corner_angles};
use crate::path::{Path, paths};

pub(crate) fn check(design: &Design, all: &[Stretch]) -> Vec<Diagnostic> {
    let mut found = corners_torn(design, all);
    found.extend(twisted(design, all));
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
fn corners_torn(design: &Design, all: &[Stretch]) -> Vec<Diagnostic> {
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
    let mut reported: BTreeSet<(String, String)> = BTreeSet::new();
    for group in met.groups() {
        let names: Vec<&String> = group.iter().collect();
        for (i, first) in names.iter().enumerate() {
            let piece = |name: &str| {
                design.pieces.keys().find(|p| {
                    name.strip_prefix(p.as_str())
                        .is_some_and(|r| r.starts_with('.'))
                })
            };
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
            let partner = piece(between).cloned().unwrap_or_default();
            if !reported.insert((torn.clone(), partner.clone())) {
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
    found
}

/// A place of a strip where a seam of another piece starts, ends, or turns.
struct Met {
    edge: String,
    position: Point,
    /// True when the other piece turns a corner there.
    is_corner: bool,
}

/// Two sides of a box that turn their corners at different places of the strip between them.
fn twisted(design: &Design, all: &[Stretch]) -> Vec<Diagnostic> {
    /// Less than this is lost in the bulk of a corner.
    const SLACK_MM: f64 = 5.0;
    // For each strip and each piece on it: the edge of the strip, and where corners meet it.
    let mut met: BTreeMap<(&str, &str), Vec<Met>> = BTreeMap::new();
    for end in all.iter().flat_map(|s| &s.ends) {
        for side in end {
            let is_corner = side.corner(design).is_some_and(|corner| {
                let angles = design.panel_of(side.piece).map_or_default(corner_angles);
                angles
                    .iter()
                    .any(|(n, angle)| n == corner && (angle - 180.0).abs() > SMOOTH_DEG)
            });
            for strip in end.iter().filter(|p| p.piece != side.piece) {
                met.entry((strip.piece, side.piece)).or_default().push(Met {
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
            if strip != other_strip || !is_same_shape(design, first, second) {
                continue;
            }
            let Some((along, other_way)) =
                direction(design, strip, here).zip(direction(design, strip, there))
            else {
                continue;
            };
            let shares_edge = here.iter().any(|a| there.iter().any(|b| a.edge == b.edge));
            if along.cross(other_way).abs() > 0.02 || shares_edge {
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
                "\"{first}\" and \"{second}\" turn their corners at different places along \"{strip}\", so the work is twisted: {}, and {}",
                list(&a),
                list(&b)
            );
            found.push(
                Diagnostic::warning(Code::CornersApart, message)
                    .with_help("start both seams at the same corner, and check the order of the edges in the second one")
                    .at(design.source(Kind::Piece, strip)),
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

/// A hint for two pieces of one shape that are both cut the same way around.
fn hand(design: &Design, first: &str, second: &str) -> String {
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
fn seen_from_above(design: &Design, seam: &Seam, layer: usize, path: &Path) -> Vec<Point> {
    const POINTS: u32 = 48;
    let is_turned_over = |piece: &str| {
        let mirrored = design.pieces.get(piece).is_some_and(|p| p.mirrored);
        (seam.layers[layer].face == Face::Down) != mirrored
    };
    let at = |i: u32| {
        let fraction = f64::from(i) / f64::from(POINTS);
        let leg = path.leg_at(fraction)?;
        let p = leg.shape.at(leg.on_edge(fraction)).0;
        Some(if is_turned_over(&leg.run.piece) {
            Point::new(-p.x, p.y)
        } else {
            p
        })
    };
    (0..=POINTS).filter_map(at).collect()
}

/// How far two lines are apart when one is moved and turned onto the other as well as possible,
/// and where along them, as a fraction.
fn distance_apart(a: &[Point], b: &[Point]) -> (f64, f64) {
    let count = f64::from(u32::try_from(a.len()).unwrap_or(u32::MAX));
    let center = |line: &[Point]| line.iter().fold(Vec2::ZERO, |sum, p| sum + p.to_vec2()) / count;
    let (center_a, center_b) = (center(a), center(b));
    let pairs = || {
        a.iter()
            .zip(b)
            .map(|(p, q)| (p.to_vec2() - center_a, q.to_vec2() - center_b))
    };
    let (dot, cross) = pairs().fold((0.0, 0.0), |(dot, cross), (p, q)| {
        (dot + q.dot(p), cross + q.cross(p))
    });
    let turn = Vec2::from_angle(f64::atan2(cross, dot));
    let turned = |v: Vec2| Vec2::new(v.x * turn.x - v.y * turn.y, v.x * turn.y + v.y * turn.x);
    let gaps = pairs().map(|(p, q)| (p - turned(q)).hypot());
    let widest = gaps.zip(0_u32..).fold(
        (0.0, 0_u32),
        |best, gap| if gap.0 > best.0 { gap } else { best },
    );
    (widest.0, f64::from(widest.1) / (count - 1.0))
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
            hint if hint.is_empty() => "check the order of the edges in both layers".to_owned(),
            hint => hint.trim_start_matches(". ").to_owned(),
        };
        Some(Diagnostic::warning(Code::CornersApart, message).with_help(help))
    })
}
