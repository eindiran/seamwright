//! What gets drawn on paper: cut lines, notches, and seam letters.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::{Point, Vec2};
use seamwright_model::{Design, EdgeRun, Finish, Layer, Operation, Panel, Seam};

use crate::meet::inner_ends;
use crate::outline::{EdgeShape, offset, outward, sewing_line};

/// Seams shorter than this get no notch: their ends are enough to match them by.
const MIN_NOTCHED_SEAM_MM: f64 = 80.0;
/// Seams longer than this get three notches.
const LONG_SEAM_MM: f64 = 300.0;
/// Two marks closer than this are one mark.
pub(crate) const SAME_PLACE_MM: f64 = 1.0;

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

/// The shape of the edge that a run lies on.
pub(crate) fn run_shape(design: &Design, run: &EdgeRun) -> Option<EdgeShape> {
    let panel = design.panel_of(&run.piece)?;
    EdgeShape::new(panel, panel.edges.get(&run.edge)?)
}

pub(crate) fn layer_length(design: &Design, layer: &Layer) -> f64 {
    let length = |run: &EdgeRun| Some(run_shape(design, run)?.length_mm * (run.end - run.start));
    layer.runs.iter().filter_map(length).sum()
}

/// The place on a layer at a fraction of the seam: the run, and the fraction of its edge.
fn place<'a>(design: &Design, layer: &'a Layer, fraction: f64) -> Option<(&'a EdgeRun, f64)> {
    let mut left = fraction * layer_length(design, layer);
    let last = layer.runs.len().checked_sub(1)?;
    for (i, run) in layer.runs.iter().enumerate() {
        let length = run_shape(design, run)?.length_mm * (run.end - run.start);
        if left <= length || i == last {
            let share = if length > 0.0 {
                (left / length).min(1.0)
            } else {
                0.0
            };
            let mirrored = design.pieces.get(&run.piece)?.mirrored;
            let share = if EdgeRun::is_reversed(layer.face, mirrored) {
                1.0 - share
            } else {
                share
            };
            return Some((run, run.start + share * (run.end - run.start)));
        }
        left -= length;
    }
    None
}

/// Where one run of a layer ends and the next begins, as fractions of the layer's length.
pub(crate) fn joints(design: &Design, layer: &Layer) -> Vec<f64> {
    let total = layer_length(design, layer);
    let mut walked = 0.0;
    let mut out = Vec::new();
    for run in &layer.runs[..layer.runs.len().saturating_sub(1)] {
        walked += run_shape(design, run).map_or(0.0, |s| s.length_mm * (run.end - run.start));
        out.push(walked / total);
    }
    out
}

/// Where along a seam its layers are marked, as fractions of its length.
fn notch_fractions(design: &Design, seam: &Seam) -> Vec<f64> {
    let Some(first) = seam.layers.first() else {
        return Vec::new();
    };
    let length = layer_length(design, first);
    let mut wanted: Vec<f64> = Vec::new();
    if let Some((start, end)) = seam.opening {
        wanted.extend([start, end]);
    }
    if length >= LONG_SEAM_MM {
        wanted.extend([0.25, 0.5, 0.75]);
    } else if length >= MIN_NOTCHED_SEAM_MM {
        wanted.push(0.5);
    }
    // A joint is a landmark on its own layer, and needs a mark on a layer that runs past it.
    let joints: Vec<Vec<f64>> = seam.layers.iter().map(|l| joints(design, l)).collect();
    let is_near = |a: f64, b: f64| (a - b).abs() * length < SAME_PLACE_MM;
    // Where every layer has a joint, the side seams that cross there are mark enough.
    let is_landmark = |fraction: f64| {
        let has_joint = |on: &Vec<f64>| on.iter().any(|j| is_near(*j, fraction));
        is_near(fraction, 0.0) || is_near(fraction, 1.0) || joints.iter().all(has_joint)
    };
    let mut out: Vec<f64> = Vec::new();
    for fraction in wanted.into_iter().chain(joints.iter().flatten().copied()) {
        if !is_landmark(fraction) && !out.iter().any(|f| is_near(*f, fraction)) {
            out.push(fraction);
        }
    }
    out
}

/// The allowance along one edge of one piece, as fractions of the edge and a width.
/// `None` marks a part that no seam or finish covers.
pub(crate) fn edge_widths(
    design: &Design,
    piece: &str,
    edge: &str,
) -> Vec<(f64, f64, Option<f64>)> {
    let mut covers: Vec<(f64, f64, f64)> = Vec::new();
    for layer in design.seams.values().flat_map(|s| &s.layers) {
        for run in layer
            .runs
            .iter()
            .filter(|r| r.piece == piece && r.edge == edge)
        {
            covers.push((run.start, run.end, layer.allowance_mm));
        }
    }
    let finish = design.pieces.get(piece).and_then(|p| p.finishes.get(edge));
    let mut stops: Vec<f64> = covers
        .iter()
        .flat_map(|c| [c.0, c.1])
        .chain([0.0, 1.0])
        .collect();
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    stops
        .windows(2)
        .map(|w| {
            let middle = f64::midpoint(w[0], w[1]);
            let sewn = covers
                .iter()
                .filter(|c| c.0 < middle && middle < c.1)
                .map(|c| c.2);
            let width = sewn
                .reduce(f64::max)
                .or_else(|| finish.map(Finish::allowance_mm));
            (w[0], w[1], width)
        })
        .collect()
}

/// The cut line of one piece.
pub(crate) fn cut_line(design: &Design, piece: &str, panel: &Panel) -> Vec<Point> {
    let mut sides: Vec<(Point, f64)> = Vec::new();
    for name in &panel.outline {
        let Some(shape) = panel.edges.get(name).and_then(|e| EdgeShape::new(panel, e)) else {
            continue;
        };
        for (start, end, width) in edge_widths(design, piece, name) {
            let points = shape.between(start, end);
            let width = width.unwrap_or(0.0);
            sides.extend(points[..points.len() - 1].iter().map(|p| (*p, width)));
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
        for fraction in notch_fractions(design, seam) {
            for layer in &seam.layers {
                let Some((run, at)) = place(design, layer, fraction) else {
                    continue;
                };
                if run.piece != piece {
                    continue;
                }
                if let Some(shape) = run_shape(design, run) {
                    let (p, direction) = shape.at(at);
                    let out_of_piece = outward(direction);
                    out.push(notch(p, out_of_piece, layer.allowance_mm));
                }
            }
        }
    }
    // Where a seam covers part of an edge, its ends are marked too.
    if let Some(panel) = design.panel_of(piece) {
        for seam in design.seams.values() {
            for ((_, edge), places) in inner_ends(design, seam)
                .into_iter()
                .filter(|((p, _), _)| p == piece)
            {
                let Some(shape) = panel
                    .edges
                    .get(&edge)
                    .and_then(|e| EdgeShape::new(panel, e))
                else {
                    continue;
                };
                for at in places {
                    let width = edge_widths(design, piece, &edge)
                        .iter()
                        .filter(|w| w.0 <= at && at <= w.1)
                        .filter_map(|w| w.2)
                        .fold(0.0, f64::max);
                    let (p, direction) = shape.at(at);
                    out.push(notch(p, outward(direction), width));
                }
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
    if let Some(piece) = design.pieces.get(piece) {
        for (edge, finish) in &piece.finishes {
            let text = match finish {
                Finish::Hem { depth_mm, folds } => format!("hem {folds} x {depth_mm} mm"),
                Finish::Serged { .. } => "serge".into(),
                Finish::Bound => "bind".into(),
                _ => String::new(),
            };
            if !text.is_empty() {
                add(edge, 0.4, text);
            }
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
