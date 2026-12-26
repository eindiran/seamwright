//! What gets drawn on paper: cut lines, notches, and seam letters.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::{Point, Vec2};
use seamwright_model::{Design, Finish, Operation, Panel, Seam};

use crate::outline::{EdgeShape, Side, corner_angles, offset, outward, sewing_line};
use crate::path::{Leg, Path, SAME_PLACE_MM, paths};

/// Seams shorter than this get no notch: their ends are enough to match them by.
const MIN_NOTCHED_SEAM_MM: f64 = 80.0;
/// Seams longer than this get three notches.
const LONG_SEAM_MM: f64 = 300.0;

/// A mark across the seam allowance that meets the same mark on the other layers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Notch {
    /// On the cut line.
    pub outer: Point,
    pub inner: Point,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EdgeLabel {
    /// On the sewing line.
    pub at: Point,
    /// Unit direction into the piece.
    pub inward: Vec2,
    /// One text for each of the pattern's pieces, in the same order.
    pub texts: Vec<String>,
}

/// One shape to print. Pieces of a panel share it when their cut lines and notches agree.
#[derive(Debug, Clone, PartialEq)]
pub struct CutPattern {
    pub panel: String,
    pub material: String,
    pub pieces: Vec<String>,
    /// How many of `pieces` are cut with the pattern turned over.
    pub mirrored: usize,
    pub cut_line: Vec<Point>,
    pub sewing_line: Vec<Point>,
    pub notches: Vec<Notch>,
    pub labels: Vec<EdgeLabel>,
    /// Named places and lines inside the shape.
    pub marks: Vec<(String, Vec<Point>)>,
}

impl CutPattern {
    /// The width and height of the cut line.
    #[must_use]
    pub fn size_mm(&self) -> (f64, f64) {
        let (low, high) = bounds(&self.cut_line);
        (high.x - low.x, high.y - low.y)
    }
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

/// A letter for each seam, in the order of work: A for the seam that is sewn first.
#[must_use]
pub fn seam_letters(design: &Design) -> BTreeMap<String, String> {
    let sewn = design.steps.iter().filter_map(|s| match &s.operation {
        Operation::Sew { seam } => Some(seam),
        _ => None,
    });
    let mut letters = BTreeMap::new();
    for seam in sewn.chain(design.seams.keys()) {
        let next = letters.len();
        letters.entry(seam.clone()).or_insert_with(|| letter(next));
    }
    letters
}

/// 0 is A, 25 is Z, 26 is AA.
fn letter(mut index: usize) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, char::from(b"ABCDEFGHIJKLMNOPQRSTUVWXYZ"[index % 26]));
        if index < 26 {
            return out;
        }
        index = index / 26 - 1;
    }
}

/// Joints of a layer that show on the fabric without a mark: another seam ends there, or the edge
/// has a corner. As fractions of the layer's length.
fn visible_joints(design: &Design, path: &Path) -> Vec<f64> {
    /// Edges that meet at this angle or closer to straight look like one edge.
    const SMOOTH_DEG: f64 = 15.0;
    let is_visible = |pair: &[Leg]| {
        let (first, second) = (pair[0].run, pair[1].run);
        let panel = design.panel_of(&first.piece);
        let edges =
            panel.and_then(|p| Some((p, p.edges.get(&first.edge)?, p.edges.get(&second.edge)?)));
        let Some((panel, first_edge, second_edge)) = edges.filter(|_| first.piece == second.piece)
        else {
            return true;
        };
        let ends =
            |edge: &seamwright_model::Edge, name: &String| [&edge.from, &edge.to].contains(&name);
        let corners = corner_angles(panel);
        let mut shared = corners
            .iter()
            .filter(|(n, _)| ends(first_edge, n) && ends(second_edge, n));
        !shared.any(|(_, angle)| (angle - 180.0).abs() < SMOOTH_DEG)
    };
    let pairs = path.legs.windows(2);
    pairs
        .filter(|pair| is_visible(pair))
        .map(|pair| pair[1].begin)
        .collect()
}

/// The fractions of a seam at which each of its layers is marked.
fn notch_fractions(design: &Design, seam: &Seam, paths: &[Path]) -> Vec<Vec<f64>> {
    /// A mark this close to a crossing seam or to an opening would be taken for it.
    const CLEAR_MM: f64 = 15.0;
    let length = paths.first().map_or(0.0, |p| p.length_mm);
    let is_near = |a: f64, b: f64| (a - b).abs() * length < SAME_PLACE_MM;
    let all: Vec<Vec<f64>> = paths.iter().map(Path::joints).collect();
    let visible: Vec<Vec<f64>> = paths.iter().map(|p| visible_joints(design, p)).collect();
    let has = |list: &[f64], fraction: f64| list.iter().any(|f| is_near(*f, fraction));

    let mut wanted: Vec<f64> = seam
        .opening
        .map_or(Vec::new(), |(start, end)| vec![start, end]);
    let even: &[f64] = match length {
        l if l >= LONG_SEAM_MM => &[0.25, 0.5, 0.75],
        l if l >= MIN_NOTCHED_SEAM_MM => &[0.5],
        _ => &[],
    };
    let is_clear = |f: &f64| {
        let clear = CLEAR_MM / length;
        // Only its two ends are marked in an opening, so that nobody takes another mark for one.
        let in_opening = seam
            .opening
            .is_some_and(|(s, e)| s - clear < *f && *f < e + clear);
        !in_opening && all.iter().flatten().all(|j| (j - f).abs() > clear)
    };
    wanted.extend(even.iter().filter(|f| is_clear(f)));
    // A joint is marked on the layers where it does not show. Where every layer has a joint and
    // none shows, the edges match along their whole length.
    wanted.extend(all.iter().flatten().filter(|j| {
        !all.iter().all(|list| has(list, **j)) || visible.iter().any(|list| has(list, **j))
    }));
    let mut fractions: Vec<f64> = Vec::new();
    for fraction in wanted {
        let is_end = is_near(fraction, 0.0) || is_near(fraction, 1.0);
        if !is_end && !has(&fractions, fraction) {
            fractions.push(fraction);
        }
    }
    let hidden = |list: &Vec<f64>| {
        fractions
            .iter()
            .copied()
            .filter(|f| !has(list, *f))
            .collect()
    };
    visible.iter().map(hidden).collect()
}

/// What decides the fabric outside a part of an edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Cover {
    /// Seams, with the widest of their allowances.
    Seam(f64),
    Finish(Finish),
    Nothing,
}

impl Cover {
    pub fn width_mm(self) -> f64 {
        match self {
            Self::Seam(width) => width,
            Self::Finish(finish) => finish.allowance_mm(),
            Self::Nothing => 0.0,
        }
    }
}

/// The parts of one edge of one piece, as fractions of the edge from its first point.
pub(crate) fn edge_covers(design: &Design, piece: &str, edge: &str) -> Vec<(f64, f64, Cover)> {
    let mut sewn: Vec<(f64, f64, f64)> = Vec::new();
    for layer in design.seams.values().flat_map(|s| &s.layers) {
        for run in layer
            .runs
            .iter()
            .filter(|r| r.piece == piece && r.edge == edge)
        {
            sewn.push((run.start, run.end, layer.allowance_mm));
        }
    }
    let finish = design.pieces.get(piece).and_then(|p| p.finishes.get(edge));
    let mut stops: Vec<f64> = sewn
        .iter()
        .flat_map(|c| [c.0, c.1])
        .chain([0.0, 1.0])
        .collect();
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let cover = |stop: &[f64]| {
        let middle = f64::midpoint(stop[0], stop[1]);
        let widths = sewn
            .iter()
            .filter(|c| c.0 < middle && middle < c.1)
            .map(|c| c.2);
        let cover = match (widths.reduce(f64::max), finish) {
            (Some(width), _) => Cover::Seam(width),
            (None, Some(finish)) => Cover::Finish(*finish),
            (None, None) => Cover::Nothing,
        };
        (stop[0], stop[1], cover)
    };
    stops.windows(2).map(cover).collect()
}

/// The cut line of one piece.
pub(crate) fn cut_line(design: &Design, piece: &str, panel: &Panel) -> Vec<Point> {
    let mut sides: Vec<Side> = Vec::new();
    for name in &panel.outline {
        let Some(shape) = panel.edges.get(name).and_then(|e| EdgeShape::new(panel, e)) else {
            continue;
        };
        for (start, end, cover) in edge_covers(design, piece, name) {
            let fold = match cover {
                Cover::Finish(Finish::Hem { depth_mm, .. }) => Some(depth_mm),
                _ => None,
            };
            let points = shape.between(start, end);
            let side = |from: &Point| Side {
                from: *from,
                width: cover.width_mm(),
                fold,
            };
            sides.extend(points[..points.len() - 1].iter().map(side));
        }
    }
    offset(&sides)
}

fn notch(on_line: Point, out_of_piece: Vec2, width: f64) -> Notch {
    /// Long enough to see, and short enough to stay clear of the stitching.
    const DEPTH_MM: f64 = 4.0;
    Notch {
        outer: on_line + out_of_piece * width,
        inner: on_line + out_of_piece * (width - DEPTH_MM.min(width / 2.0)),
    }
}

fn notches(design: &Design, piece: &str) -> Vec<Notch> {
    let mut out = Vec::new();
    for seam in design.seams.values() {
        let paths = paths(design, seam);
        for (path, mut fractions) in paths.iter().zip(notch_fractions(design, seam, &paths)) {
            // Where the seam starts or stops in the middle of an edge, that is marked too.
            fractions.extend([0.0, 1.0].into_iter().filter(|end| {
                let leg = path.leg_at(*end);
                leg.is_some_and(|leg| leg.shape.is_inside(leg.on_edge(*end), SAME_PLACE_MM))
            }));
            for fraction in fractions {
                let Some(leg) = path.leg_at(fraction).filter(|leg| leg.run.piece == piece) else {
                    continue;
                };
                let at = leg.on_edge(fraction);
                let (on_line, direction) = leg.shape.at(at);
                let covers = edge_covers(design, piece, &leg.run.edge);
                let touching = covers
                    .iter()
                    .filter(|c| c.0 - 1e-9 <= at && at <= c.1 + 1e-9);
                let width = touching.map(|c| c.2.width_mm()).fold(0.0, f64::max);
                out.push(notch(on_line, outward(direction), width));
            }
        }
    }
    out.sort_by(|a, b| {
        (a.outer.x, a.outer.y)
            .partial_cmp(&(b.outer.x, b.outer.y))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    // Two seams that meet in the middle of an edge both mark the place.
    out.dedup_by(|a, b| a.outer.distance(b.outer) < SAME_PLACE_MM);
    out
}

fn labels(
    design: &Design,
    letters: &BTreeMap<String, String>,
    piece: &str,
    panel: &Panel,
) -> Vec<EdgeLabel> {
    let mut out = Vec::new();
    let mut add = |edge: &str, fraction: f64, text: String| {
        if let Some(shape) = panel.edges.get(edge).and_then(|e| EdgeShape::new(panel, e)) {
            let (at, direction) = shape.at(fraction);
            out.push(EdgeLabel {
                at,
                inward: -outward(direction),
                texts: vec![text],
            });
        }
    };
    for (name, seam) in &design.seams {
        for run in seam
            .layers
            .iter()
            .flat_map(|l| &l.runs)
            .filter(|r| r.piece == piece)
        {
            // Off the middle, where a notch may be.
            let fraction = run.start + 0.4 * (run.end - run.start);
            add(
                &run.edge,
                fraction,
                letters.get(name).cloned().unwrap_or_default(),
            );
        }
    }
    for edge in &panel.outline {
        for (start, end, cover) in edge_covers(design, piece, edge) {
            let Cover::Finish(finish) = cover else {
                continue;
            };
            let text = match finish {
                Finish::Hem { depth_mm, folds } => format!("hem {folds} x {depth_mm} mm"),
                Finish::Serged { .. } => "serge".into(),
                Finish::Bound => "bind".into(),
                // A raw edge needs no work, and no label.
                _ => continue,
            };
            add(edge, start + 0.4 * (end - start), text);
        }
    }
    out.sort_by(|a, b| {
        (a.at.x, a.at.y)
            .partial_cmp(&(b.at.x, b.at.y))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

fn marks(panel: &Panel) -> Vec<(String, Vec<Point>)> {
    let points = |mark: &Vec<seamwright_model::Point>| {
        mark.iter().map(|p| Point::new(p.x_mm, p.y_mm)).collect()
    };
    panel
        .marks
        .iter()
        .map(|(name, mark)| (name.clone(), points(mark)))
        .collect()
}

/// The shapes to print, one for each group of pieces that can share a pattern.
/// The design must have no structure errors.
#[must_use]
pub fn cut_patterns(design: &Design) -> Vec<CutPattern> {
    let letters = seam_letters(design);
    let mut out: Vec<CutPattern> = Vec::new();
    for (name, piece) in &design.pieces {
        let Some(panel) = design.panels.get(&piece.panel) else {
            continue;
        };
        let cut_line = cut_line(design, name, panel);
        let notches = notches(design, name);
        let labels = labels(design, &letters, name, panel);
        let same = |p: &&mut CutPattern| {
            p.panel == piece.panel
                && close(p.cut_line.iter().copied(), cut_line.iter().copied())
                && close(
                    p.notches.iter().map(|n| n.outer),
                    notches.iter().map(|n| n.outer),
                )
                && close(p.labels.iter().map(|l| l.at), labels.iter().map(|l| l.at))
        };
        if let Some(shared) = out.iter_mut().find(same) {
            shared.pieces.push(name.clone());
            shared.mirrored += usize::from(piece.mirrored);
            for (all, mine) in shared.labels.iter_mut().zip(labels) {
                all.texts.extend(mine.texts);
            }
        } else {
            out.push(CutPattern {
                panel: piece.panel.clone(),
                material: panel.material.clone(),
                pieces: vec![name.clone()],
                mirrored: usize::from(piece.mirrored),
                cut_line,
                sewing_line: sewing_line(panel),
                notches,
                labels,
                marks: marks(panel),
            });
        }
    }
    out
}

fn close(a: impl ExactSizeIterator<Item = Point>, b: impl ExactSizeIterator<Item = Point>) -> bool {
    a.len() == b.len() && a.zip(b).all(|(a, b)| a.distance(b) < 1e-6)
}

/// The materials that the design's pieces are cut from.
pub(crate) fn used_materials(design: &Design) -> BTreeSet<&str> {
    let panels = design.pieces.keys().filter_map(|p| design.panel_of(p));
    panels.map(|p| p.material.as_str()).collect()
}
