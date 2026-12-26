//! What gets drawn on paper: cut lines, notches, and seam letters.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::{Point, Vec2};
use seamwright_model::{Dart, Design, Finish, Operation, Panel, Seam, SeamKind};

use crate::outline::{EdgeShape, Side, corner_angles, offset, outward, sewing_line, unit};
use crate::path::{Leg, Path, SAME_PLACE_MM, paths};
use crate::trims::{catching, caught_allowance};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelKind {
    /// The letter of a seam.
    Seam,
    /// How an edge is finished.
    Finish,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EdgeLabel {
    pub kind: LabelKind,
    /// On the sewing line. For a dart, its tip.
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
    /// The lines of each dart: its first end, its tip, and its second end. They are part of the
    /// sewing line too.
    pub darts: Vec<[Point; 3]>,
    /// Where straps and cords are caught in a seam: the name of each, and three sides of it.
    pub caught: Vec<(String, Vec<Point>)>,
    /// True for a strip with straight ends, which is easier to measure than to cut from a
    /// pattern.
    pub is_strip: bool,
    /// The ends of the edge to lay on a fold of the fabric. The shape is then one half of the
    /// piece, and its lines start and end there.
    pub fold: Option<[Point; 2]>,
    /// True for a piece that was drawn as a half on a fold, and is shown whole because its sides
    /// are not cut and marked alike.
    pub is_uneven: bool,
}

impl CutPattern {
    /// The width and height of the cut line.
    #[must_use]
    pub fn size_mm(&self) -> (f64, f64) {
        let (low, high) = bounds(&self.cut_line);
        (high.x - low.x, high.y - low.y)
    }

    /// The width of the whole piece across the grain.
    #[must_use]
    pub fn fabric_width_mm(&self) -> f64 {
        self.size_mm().0 * if self.fold.is_some() { 2.0 } else { 1.0 }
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
    // The legs of a dart are marked at their ends.
    if seam.kind == SeamKind::Dart {
        return vec![Vec::new(); paths.len()];
    }
    let length = paths.first().map_or(0.0, |p| p.length_mm);
    let is_near = |a: f64, b: f64| (a - b).abs() * length < SAME_PLACE_MM;
    let all: Vec<Vec<f64>> = paths.iter().map(Path::joints).collect();
    let visible: Vec<Vec<f64>> = paths.iter().map(|p| visible_joints(design, p)).collect();
    let has = |list: &[f64], fraction: f64| list.iter().any(|f| is_near(*f, fraction));

    let mut wanted: Vec<f64> = seam
        .opening
        .map_or(Vec::new(), |(start, end)| vec![start, end]);
    // On both sides of a strap that is caught in the seam.
    for caught in &seam.caught {
        let half = design
            .trims
            .get(&caught.trim)
            .map_or(0.0, |t| t.width_mm / 2.0);
        wanted.extend([-1.0, 1.0].map(|side| (caught.at + side * half / length).clamp(0.0, 1.0)));
    }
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
        let is_near_strap = seam.caught.iter().any(|c| {
            let half = design.trims.get(&c.trim).map_or(0.0, |t| t.width_mm / 2.0);
            (c.at - f).abs() < half / length + clear
        });
        !in_opening && !is_near_strap && all.iter().flatten().all(|j| (j - f).abs() > clear)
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
    for (_, seam, caught) in catching(design, piece) {
        if caught.end.edge() == edge {
            sewn.push((0.0, 1.0, caught_allowance(seam)));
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

/// Where a dart opens on the outline, with the edges on both sides of it.
struct Mouth<'a> {
    names: [&'a str; 2],
    /// The edge that arrives at the dart, and the one that leaves it.
    shapes: [EdgeShape; 2],
    ends: [Point; 2],
    tip: Point,
}

fn mirrored(p: Point, on: Point, along: Vec2) -> Point {
    on + along * (2.0 * (p - on).dot(along)) - (p - on)
}

impl<'a> Mouth<'a> {
    fn new(panel: &'a Panel, dart: &Dart) -> Option<Self> {
        let n = panel.outline.len();
        let at = panel.outline.iter().position(|e| *e == dart.legs[0])?;
        let names = [at + n - 1, at + 2].map(|i| panel.outline[i % n].as_str());
        let shape = |edge: &str| EdgeShape::new(panel, panel.edges.get(edge)?);
        let shapes = [shape(names[0])?, shape(names[1])?];
        Some(Self {
            names,
            ends: [*shapes[0].points.last()?, *shapes[1].points.first()?],
            tip: shape(&dart.legs[0])?.points[1],
            shapes,
        })
    }

    /// What the fabric beside each end of the mouth is for.
    fn covers(&self, design: &Design, piece: &str) -> [Cover; 2] {
        let before = edge_covers(design, piece, self.names[0]).pop();
        let after = edge_covers(design, piece, self.names[1]).into_iter().next();
        [before, after].map(|c| c.map_or(Cover::Nothing, |c| c.2))
    }

    /// The sewing line across the mouth, as the points from the first end to the dart's own fold
    /// line, and those from there to just before the second end.
    ///
    /// Sewn shut, the dart is folded and lies on the piece beside it, on the lower side. Its
    /// fabric has to end where the piece under it ends, so the line across the mouth is the image
    /// of the edge there: mirrored at the leg, and again at the dart's fold line.
    fn crossing(&self) -> [Vec<Point>; 2] {
        let [a, b] = self.ends;
        let is_first_lower = a.y <= b.y;
        let mut under = self.shapes[usize::from(!is_first_lower)].points.clone();
        if is_first_lower {
            under.reverse();
        }
        let leg = unit(under[0] - self.tip);
        let fold = unit(unit(a - self.tip) + unit(b - self.tip));
        let image = under.iter().map(|p| mirrored(*p, self.tip, leg));
        let past = |p: Point| fold.cross(p - self.tip);
        let mut near: Vec<Point> = Vec::new();
        let mut peak = a.midpoint(b);
        for p in image {
            if let Some(last) = near.last().copied()
                && past(last) * past(p) <= 0.0
            {
                peak = last.lerp(p, past(last) / (past(last) - past(p)));
                break;
            }
            near.push(p);
        }
        let far = near
            .iter()
            .skip(1)
            .rev()
            .map(|p| mirrored(*p, self.tip, fold));
        let far: Vec<Point> = std::iter::once(peak).chain(far).collect();
        if is_first_lower {
            return [near, far];
        }
        // Seen from the second end, so it is put the other way around.
        let first = std::iter::once(a)
            .chain(far.into_iter().skip(1).rev())
            .collect();
        let second = std::iter::once(peak)
            .chain(near.into_iter().skip(1).rev())
            .collect();
        [first, second]
    }
}

/// The cut line of one piece.
pub(crate) fn cut_line(design: &Design, piece: &str, panel: &Panel) -> Vec<Point> {
    let fold = |cover: Cover| match cover {
        Cover::Finish(Finish::Hem { depth_mm, .. }) => Some(depth_mm),
        _ => None,
    };
    let mut sides: Vec<Side> = Vec::new();
    for name in &panel.outline {
        if let Some(dart) = panel.darts.values().find(|d| d.legs.contains(name)) {
            // The legs lie inside. The cut line crosses the mouth.
            if let Some(mouth) = Mouth::new(panel, dart).filter(|_| dart.legs[0] == *name) {
                let halves = mouth.crossing().into_iter();
                for (points, cover) in halves.zip(mouth.covers(design, piece)) {
                    sides.extend(points.into_iter().map(|from| Side {
                        from,
                        width: cover.width_mm(),
                        fold: fold(cover),
                    }));
                }
            }
            continue;
        }
        let Some(shape) = panel.edges.get(name).and_then(|e| EdgeShape::new(panel, e)) else {
            continue;
        };
        for (start, end, cover) in edge_covers(design, piece, name) {
            let points = shape.between(start, end);
            let side = |from: &Point| Side {
                from: *from,
                width: cover.width_mm(),
                fold: fold(cover),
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
    if let Some(panel) = design.panel_of(piece) {
        for mouth in panel.darts.values().filter_map(|d| Mouth::new(panel, d)) {
            let [arriving, leaving] = &mouth.shapes;
            let directions = [arriving.end_directions[1], leaving.end_directions[0]];
            let sides = directions.into_iter().zip(mouth.covers(design, piece));
            for (end, (direction, cover)) in mouth.ends.into_iter().zip(sides) {
                let leg = unit(end - mouth.tip);
                // Along the leg, the cut line is farther away where the leg is not square to it.
                let square = leg.cross(direction).abs().max(0.3);
                out.push(notch(end, leg, cover.width_mm() / square));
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
    // Off the middle, where a notch may be, and at mirrored places on the two halves of a panel
    // that was unfolded.
    let place = |edge: &str, start: f64, end: f64| {
        let at = panel.outline.iter().position(|e| e == edge).unwrap_or(0);
        let is_image = panel.fold_x_mm.is_some() && at >= panel.outline.len() / 2;
        start + if is_image { 0.6 } else { 0.4 } * (end - start)
    };
    let mut out = Vec::new();
    let mut add = |kind: LabelKind, edge: &str, fraction: f64, text: String| {
        if let Some(shape) = panel.edges.get(edge).and_then(|e| EdgeShape::new(panel, e)) {
            let (at, direction) = shape.at(fraction);
            out.push(EdgeLabel {
                kind,
                at,
                inward: -outward(direction),
                texts: vec![text],
            });
        }
    };
    let plain = design
        .seams
        .iter()
        .filter(|(_, s)| s.kind != SeamKind::Dart);
    for (name, seam) in plain {
        for run in seam
            .layers
            .iter()
            .flat_map(|l| &l.runs)
            .filter(|r| r.piece == piece)
        {
            add(
                LabelKind::Seam,
                &run.edge,
                place(&run.edge, run.start, run.end),
                letters.get(name).cloned().unwrap_or_default(),
            );
        }
    }
    for (name, _, caught) in catching(design, piece) {
        let letter = letters.get(name).cloned().unwrap_or_default();
        add(LabelKind::Seam, caught.end.edge(), 0.5, letter);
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
                // A raw edge needs no work, and no label. Neither does one that ends up inside.
                _ => continue,
            };
            add(LabelKind::Finish, edge, place(edge, start, end), text);
        }
    }
    for (name, seam) in design
        .seams
        .iter()
        .filter(|(_, s)| s.kind == SeamKind::Dart)
    {
        let leg = &seam.layers[0].runs[0];
        let mut darts = panel.darts.values().filter(|_| leg.piece == piece);
        let dart = darts.find(|d| d.legs[0] == leg.edge);
        if let Some(mouth) = dart.and_then(|d| Mouth::new(panel, d)) {
            out.push(EdgeLabel {
                kind: LabelKind::Seam,
                at: mouth.tip,
                inward: unit(mouth.tip - mouth.ends[0].midpoint(mouth.ends[1])),
                texts: vec![letters.get(name).cloned().unwrap_or_default()],
            });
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
    let to_point = |p: &seamwright_model::Point| Point::new(p.x_mm, p.y_mm);
    let named = panel.marks.iter();
    named
        .map(|(name, mark)| (name.clone(), mark.iter().map(to_point).collect()))
        .collect()
}

/// A strap is drawn on every layer of its seam, from the sewing line into the piece.
fn places_of_straps(design: &Design, piece: &str) -> Vec<(String, Vec<Point>)> {
    /// Enough to see which way it lies.
    const SHOWN_MM: f64 = 30.0;
    let mut out = Vec::new();
    for seam in design.seams.values().filter(|s| !s.caught.is_empty()) {
        for path in paths(design, seam) {
            for caught in &seam.caught {
                let leg = path.leg_at(caught.at).filter(|leg| leg.run.piece == piece);
                let (Some(leg), Some(trim)) = (leg, design.trims.get(&caught.trim)) else {
                    continue;
                };
                let (middle, direction) = leg.shape.at(leg.on_edge(caught.at));
                let half = direction * (trim.width_mm / 2.0);
                let inward = -outward(direction) * SHOWN_MM.min(trim.length_mm);
                let line = [
                    middle - half,
                    middle - half + inward,
                    middle + half + inward,
                    middle + half,
                ];
                out.push((caught.trim.clone(), line.to_vec()));
            }
        }
    }
    out
}

fn darts(panel: &Panel) -> Vec<[Point; 3]> {
    let lines = panel.darts.values().filter_map(|d| Mouth::new(panel, d));
    lines.map(|m| [m.ends[0], m.tip, m.ends[1]]).collect()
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
        let whole = CutPattern {
            panel: piece.panel.clone(),
            material: panel.material.clone(),
            pieces: vec![name.clone()],
            mirrored: usize::from(piece.mirrored),
            cut_line: cut_line(design, name, panel),
            sewing_line: sewing_line(panel),
            notches: notches(design, name),
            labels: labels(design, &letters, name, panel),
            marks: marks(panel),
            darts: darts(panel),
            caught: places_of_straps(design, name),
            is_strip: design.trims.contains_key(name) && panel.outline.len() == 4,
            fold: None,
            is_uneven: panel.fold_x_mm.is_some(),
        };
        let pattern = halved(&whole, panel).unwrap_or(whole);
        let is_trim = |p: &CutPattern| p.pieces.iter().all(|n| design.trims.contains_key(n));
        let same = |p: &&mut CutPattern| {
            // Straps have a panel each, and are often made in pairs.
            let is_pair = p.material == pattern.material && is_trim(p) && is_trim(&pattern);
            (p.panel == pattern.panel || is_pair)
                && close(&p.cut_line, &pattern.cut_line)
                && close(&outer_ends(&p.notches), &outer_ends(&pattern.notches))
                && close(&places(&p.labels), &places(&pattern.labels))
        };
        if let Some(shared) = out.iter_mut().find(same) {
            shared.pieces.extend(pattern.pieces);
            shared.mirrored += pattern.mirrored;
            for (all, mine) in shared.labels.iter_mut().zip(pattern.labels) {
                all.texts.extend(mine.texts);
            }
            // The straps of two bodies are two straps in the same place.
            for ((names, _), (mine, _)) in shared.caught.iter_mut().zip(pattern.caught) {
                if !names.split(" / ").any(|name| name == mine) {
                    *names = format!("{names} / {mine}");
                }
            }
        } else {
            out.push(pattern);
        }
    }
    out
}

fn outer_ends(notches: &[Notch]) -> Vec<Point> {
    notches.iter().map(|n| n.outer).collect()
}

fn places(labels: &[EdgeLabel]) -> Vec<Point> {
    labels.iter().map(|l| l.at).collect()
}

fn close(a: &[Point], b: &[Point]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.distance(*b) < 1e-6)
}

/// The half of a pattern that its author drew, to cut on a fold. `None` for a panel that was
/// drawn whole, and when the two halves are not cut and marked alike.
fn halved(whole: &CutPattern, panel: &Panel) -> Option<CutPattern> {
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
    let mut labels = Vec::new();
    for label in whole.labels.iter().filter(|l| is_here(l.at)) {
        let other = whole
            .labels
            .iter()
            .find(|l| is_alike(l.at, image(label.at)))?;
        let mut label = label.clone();
        if label.texts != other.texts {
            label.texts[0] = format!("{}, {}", label.texts[0], other.texts[0]);
        }
        labels.push(label);
    }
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
        fold: Some([*cut_line.last()?, *cut_line.first()?]),
        is_uneven: false,
        sewing_line: half_of(&whole.sewing_line, axis, side)?,
        notches: whole
            .notches
            .iter()
            .filter(|n| is_here(n.outer))
            .copied()
            .collect(),
        caught: whole
            .caught
            .iter()
            .filter(|(_, line)| line.iter().all(|p| is_here(*p)))
            .cloned()
            .collect(),
        darts: whole
            .darts
            .iter()
            .filter(|d| is_here(d[1]))
            .copied()
            .collect(),
        marks: whole
            .marks
            .iter()
            .filter(is_mark_here)
            .map(single)
            .collect(),
        cut_line,
        labels,
        ..whole.clone()
    })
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

/// The materials that the design's pieces are cut from.
pub(crate) fn used_materials(design: &Design) -> BTreeSet<&str> {
    let panels = design.pieces.keys().filter_map(|p| design.panel_of(p));
    panels.map(|p| p.material.as_str()).collect()
}
