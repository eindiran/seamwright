//! What gets drawn on paper: cut lines, notches, and seam letters.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::{Point, Vec2};
use seamwright_model::{Design, Finish, Operation, Panel, Piece, Seam};

use crate::halve::{halved, joined_at_fold};
use crate::mouth::{Mouth, PleatLines, other_end, pleats};
use crate::outline::{EdgeShape, Side, corner_angles, offset, outward, sewing_line};
use crate::path::{Leg, Path, SAME_PLACE_MM, paths};
use crate::stop::dots;
use crate::trims::{StrapLines, catching, caught_allowance, spans, straps_on};

/// Seams shorter than this get no notch: their ends are enough to match them by.
const MIN_NOTCHED_SEAM_MM: f64 = 80.0;
/// Edges that meet at this angle or closer to straight look like one edge.
pub(crate) const SMOOTH_DEG: f64 = 15.0;
/// Seams longer than this get three notches, and more where they would be too far apart.
const LONG_SEAM_MM: f64 = 300.0;
const SPACING_MM: f64 = 350.0;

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

/// Where a seam stays open on a pattern, or the name of an edge.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgePlace {
    /// On the sewing line.
    pub at: Point,
    /// Unit direction into the piece.
    pub inward: Vec2,
    /// The pieces of an opening, or the edge.
    pub names: Vec<String>,
    /// The seams of an opening.
    pub letters: Vec<String>,
}

/// Pieces of another panel, mostly in another fabric, that are cut by the pattern of the first one.
#[derive(Debug, Clone, PartialEq)]
pub struct Twin {
    pub material: String,
    pub pieces: Vec<String>,
    /// Those of `pieces` that are cut with the pattern turned over.
    pub mirrored: Vec<String>,
}

/// One shape to print. Pieces of a panel share it when their cut lines and notches agree.
#[derive(Debug, Clone, PartialEq)]
pub struct CutPattern {
    /// What to call it: its piece, or its panel when several pieces share it.
    pub title: String,
    /// An earlier pattern with the same cut line, such as the one for the fabric that this batting goes
    /// under. It shows what belongs to this one as well.
    pub same_as: Option<String>,
    /// The later patterns that this one is used for as well.
    pub twins: Vec<Twin>,
    /// An earlier pattern of another panel with the same cut line, and whether it is turned over. One
    /// panel would do for both.
    pub outline_of: Option<(String, bool)>,
    pub panel: String,
    pub material: String,
    /// The pieces of one product.
    pub pieces: Vec<String>,
    /// How many of the product are made, each with all these pieces.
    pub make: usize,
    /// Those of `pieces` that are cut with the pattern turned over.
    pub mirrored: Vec<String>,
    pub cut_line: Vec<Point>,
    pub sewing_line: Vec<Point>,
    pub notches: Vec<Notch>,
    /// Notches that only one piece of a mirrored pair has, such as at the gap to turn it through, with the
    /// letter of its seam.
    pub own_notches: Vec<(String, Notch)>,
    /// On the sewing line, where a seam has to start or stop.
    pub dots: Vec<Point>,
    pub labels: Vec<EdgeLabel>,
    /// The middle of each opening that is left to turn the work, or for something else.
    pub openings: Vec<EdgePlace>,
    /// The names of the edges, as the instructions use them. Straps have none.
    pub edges: Vec<EdgePlace>,
    /// Named places and lines inside the shape.
    pub marks: Vec<(String, Vec<Point>)>,
    /// The lines of each dart: its first end, its tip, and its second end. They are part of the
    /// sewing line too.
    pub darts: Vec<[Point; 3]>,
    /// Where a dart is sewn on through the hem below it.
    pub dart_hems: Vec<Vec<Point>>,
    pub pleats: Vec<PleatLines>,
    /// Where straps and cords are caught in a seam.
    pub caught: Vec<StrapLines>,
    /// True for a strip with straight ends, and for a large rectangle without marks. They are easier
    /// to measure than to cut from a pattern.
    pub is_strip: bool,
    /// The ends of the edge to lay on a fold of the fabric. The shape is then one half of the
    /// piece, and its lines start and end there.
    pub fold: Option<[Point; 2]>,
    /// True for a piece that was drawn as a half on a fold, and is shown whole because its sides
    /// are not cut and marked alike.
    pub is_uneven: bool,
}

impl CutPattern {
    /// All pieces that are cut by it, in the order of the texts of its labels.
    #[must_use]
    pub fn all_pieces(&self) -> Vec<&str> {
        let twins = self.twins.iter().flat_map(|t| &t.pieces);
        self.pieces
            .iter()
            .chain(twins)
            .map(String::as_str)
            .collect()
    }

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
    let mut letters: BTreeMap<String, String> = BTreeMap::new();
    let mut count = 0;
    for name in sewn.chain(design.seams.keys()) {
        if letters.contains_key(name) {
            continue;
        }
        let other = design
            .seams
            .get(name)
            .and_then(|seam| other_end(design, seam));
        for name in std::iter::once(name.as_str()).chain(other) {
            letters.insert(name.to_owned(), letter(count));
        }
        count += 1;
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
    if seam.kind.is_within_piece() {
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
        let spans = spans(design, seam, caught);
        let sides = spans
            .first()
            .map(|s| s.0)
            .into_iter()
            .chain(spans.last().map(|s| s.1));
        wanted.extend(sides);
    }
    let parts = match length {
        l if l >= LONG_SEAM_MM => (l / SPACING_MM).ceil().max(4.0),
        l if l >= MIN_NOTCHED_SEAM_MM => 2.0,
        _ => 1.0,
    };
    let even: Vec<f64> = (1..100_u32)
        .map(|i| f64::from(i) / parts)
        .take_while(|f| *f < 1.0 - 1e-9)
        .collect();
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
                let covers = mouth.covers(design, piece);
                let halves = mouth.crossing(&covers).into_iter();
                for (points, cover) in halves.zip(covers) {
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

pub(crate) fn notch(on_line: Point, out_of_piece: Vec2, width: f64) -> Notch {
    /// Long enough to see, and short enough to stay clear of the stitching.
    const DEPTH_MM: f64 = 4.0;
    Notch {
        outer: on_line + out_of_piece * width,
        inner: on_line + out_of_piece * (width - DEPTH_MM.min(width / 2.0)),
    }
}

/// True when an end of a seam does not show on the fabric: it is inside an edge, or where two
/// edges run on into each other.
fn runs_on(design: &Design, leg: &Leg, end: f64) -> bool {
    let at = leg.on_edge(end);
    if leg.shape.is_inside(at, SAME_PLACE_MM) {
        return true;
    }
    let Some(panel) = design.panel_of(&leg.run.piece) else {
        return false;
    };
    let edge = &panel.edges[&leg.run.edge];
    let corner = if at < 0.5 { &edge.from } else { &edge.to };
    let is_smooth = |angle: f64| (angle - 180.0).abs() < SMOOTH_DEG;
    corner_angles(panel)
        .iter()
        .any(|(name, angle)| name == corner && is_smooth(*angle))
}

/// The notches of a piece, each with the letter of its seam.
fn notches(
    design: &Design,
    piece: &str,
    letters: &BTreeMap<String, String>,
) -> Vec<(String, Notch)> {
    let mut out: Vec<(String, Notch)> = Vec::new();
    for (name, seam) in &design.seams {
        let letter = letters.get(name).cloned().unwrap_or_default();
        let paths = paths(design, seam);
        for (path, mut fractions) in paths.iter().zip(notch_fractions(design, seam, &paths)) {
            // Where the seam starts or stops along a line that runs on, that is marked too.
            fractions.extend([0.0, 1.0].into_iter().filter(|end| {
                path.leg_at(*end)
                    .is_some_and(|leg| runs_on(design, leg, *end))
            }));
            for fraction in fractions {
                let Some(leg) = path.leg_at(fraction).filter(|leg| leg.run.piece == piece) else {
                    continue;
                };
                let on_line = leg.shape.at(leg.on_edge(fraction)).0;
                // Where two edges run on into each other, rounding decides which one has the place.
                // Both together give a mirrored pair of pieces the same mark.
                let (mut across, mut width) = (Vec2::ZERO, 0.0_f64);
                for leg in path.legs.iter().filter(|l| l.run.piece == piece) {
                    let at = leg.on_edge(fraction.clamp(leg.begin, leg.end));
                    let (place, direction) = leg.shape.at(at);
                    if place.distance(on_line) > 1e-3 {
                        continue;
                    }
                    across += outward(direction);
                    let covers = edge_covers(design, piece, &leg.run.edge).into_iter();
                    let touching = covers.filter(|c| c.0 - 1e-9 <= at && at <= c.1 + 1e-9);
                    width = touching.map(|c| c.2.width_mm()).fold(width, f64::max);
                }
                let mark = notch(on_line, across / across.hypot().max(1e-9), width);
                out.push((letter.clone(), mark));
            }
        }
    }
    if let Some(panel) = design.panel_of(piece) {
        for mouth in panel.darts.values().filter_map(|d| Mouth::new(panel, d)) {
            let marks = mouth.notches(&mouth.covers(design, piece)).into_iter();
            out.extend(marks.map(|mark| (String::new(), mark)));
        }
    }
    out.sort_by(|(_, a), (_, b)| {
        (a.outer.x, a.outer.y)
            .partial_cmp(&(b.outer.x, b.outer.y))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    // Two seams that meet in the middle of an edge both mark the place.
    out.dedup_by(|(_, a), (_, b)| a.outer.distance(b.outer) < SAME_PLACE_MM);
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
        .filter(|(_, s)| !s.kind.is_within_piece());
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
        .filter(|(_, s)| s.kind.is_within_piece())
    {
        let leg = &seam.layers[0].runs[0];
        let mut darts = panel.darts.values().filter(|_| leg.piece == piece);
        let dart = darts.find(|d| d.legs[0] == leg.edge);
        if let Some(mouth) = dart.and_then(|d| Mouth::new(panel, d)) {
            out.push(EdgeLabel {
                kind: LabelKind::Seam,
                at: mouth.tip,
                inward: mouth.ahead(),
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

fn openings(design: &Design, letters: &BTreeMap<String, String>, piece: &str) -> Vec<EdgePlace> {
    let mut out = Vec::new();
    for (name, seam) in &design.seams {
        let Some((from, to)) = seam.opening else {
            continue;
        };
        let middle = f64::midpoint(from, to);
        for path in paths(design, seam) {
            let Some(leg) = path.leg_at(middle).filter(|leg| leg.run.piece == piece) else {
                continue;
            };
            let (at, direction) = leg.shape.at(leg.on_edge(middle));
            out.push(EdgePlace {
                at,
                inward: -outward(direction),
                names: vec![piece.to_owned()],
                letters: letters.get(name).cloned().into_iter().collect(),
            });
        }
    }
    out
}

/// Edges that are sewn or finished. No step names the others.
fn edge_names_on(design: &Design, piece: &str, panel: &Panel) -> Vec<EdgePlace> {
    /// Away from the letter of the seam and from the middle, where a notch may be.
    const SHARE: f64 = 0.75;
    let is_worked = |name: &&String| {
        let covers = edge_covers(design, piece, name).into_iter();
        let mut covers = covers.map(|(_, _, cover)| cover);
        covers.any(|c| !matches!(c, Cover::Finish(Finish::Raw { .. })))
    };
    // Darts and pleats have a letter, and lines that show them.
    let is_leg = |name: &str| {
        let mut darts = panel.darts.values();
        darts.any(|dart| dart.legs.iter().any(|leg| leg == name))
    };
    let used = panel.outline.iter().filter(is_worked);
    let used = used.filter(|name| !is_leg(name));
    let named = used.filter_map(|name| {
        let shape = EdgeShape::new(panel, panel.edges.get(name)?)?;
        let (at, direction) = shape.at(SHARE);
        Some(EdgePlace {
            at,
            inward: -outward(direction),
            names: vec![name.clone()],
            letters: Vec::new(),
        })
    });
    named.collect()
}

fn marks(panel: &Panel) -> Vec<(String, Vec<Point>)> {
    let to_point = |p: &seamwright_model::Point| Point::new(p.x_mm, p.y_mm);
    let named = panel.marks.iter();
    named
        .map(|(name, mark)| (name.clone(), mark.iter().map(to_point).collect()))
        .collect()
}

/// The outlines of the pieces that are sewn onto another one, where they lie on it, and the places of
/// what is embroidered there without a mark.
pub(crate) fn patches(design: &Design, onto: &str) -> Vec<(String, Vec<Point>)> {
    let lie = |operation: &Operation| match operation {
        Operation::SewOn {
            piece,
            onto: other,
            at,
            ..
        } if other == onto => {
            let mirrored = design.pieces.get(piece)?.mirrored;
            let way = if mirrored { -1.0 } else { 1.0 };
            let line = sewing_line(design.panel_of(piece)?).into_iter();
            let line = line.map(|p| Point::new(at.x_mm + way * p.x, at.y_mm + p.y));
            let mut line: Vec<Point> = line.collect();
            line.extend(line.first().copied());
            Some((piece.clone(), line))
        }
        Operation::Embroider {
            what, piece, at, ..
        } if piece == onto => {
            let mut marks = design.panel_of(piece)?.marks.values();
            let is_marked = marks.any(|mark| mark[..] == [*at]);
            (!is_marked).then(|| (what.clone(), vec![Point::new(at.x_mm, at.y_mm)]))
        }
        _ => None,
    };
    design
        .steps
        .iter()
        .filter_map(|s| lie(&s.operation))
        .collect()
}

fn darts(panel: &Panel) -> Vec<[Point; 3]> {
    let wedges = panel.darts.values().filter(|d| d.pleat.is_none());
    let lines = wedges.filter_map(|d| Mouth::new(panel, d));
    lines.map(|m| [m.ends[0], m.tip, m.ends[1]]).collect()
}

fn dart_hems(design: &Design, piece: &str, panel: &Panel) -> Vec<Vec<Point>> {
    let mouths = panel.darts.values().filter_map(|d| Mouth::new(panel, d));
    mouths
        .flat_map(|m| m.hem_lines(&m.covers(design, piece)))
        .collect()
}

/// A single piece as a pattern of its own, unfolded.
fn whole_piece(
    design: &Design,
    letters: &BTreeMap<String, String>,
    name: &str,
    piece: &Piece,
    panel: &Panel,
) -> CutPattern {
    CutPattern {
        title: String::new(),
        same_as: None,
        twins: Vec::new(),
        outline_of: None,
        panel: piece.panel.clone(),
        material: panel.material.clone(),
        pieces: vec![name.to_owned()],
        make: design.make,
        mirrored: Vec::from_iter(piece.mirrored.then(|| name.to_owned())),
        cut_line: cut_line(design, name, panel),
        sewing_line: sewing_line(panel),
        notches: notches(design, name, letters)
            .into_iter()
            .map(|n| n.1)
            .collect(),
        own_notches: Vec::new(),
        dots: dots(design, name),
        labels: labels(design, letters, name, panel),
        openings: openings(design, letters, name),
        edges: if design.is_strap(name) {
            Vec::new()
        } else {
            edge_names_on(design, name, panel)
        },
        marks: marks(panel)
            .into_iter()
            .chain(patches(design, name))
            .collect(),
        darts: darts(panel),
        dart_hems: dart_hems(design, name, panel),
        pleats: pleats(panel),
        caught: straps_on(design, name),
        is_strip: design.is_strap(name) && panel.outline.len() == 4,
        fold: None,
        is_uneven: panel.fold_x_mm.is_some(),
    }
}

/// The patterns for a cutter or a CAD program, which fold no fabric: every one is the whole piece.
/// Pieces share one when they have the same panel, cut line, and notches, turned over or not.
#[must_use]
pub fn whole_patterns(design: &Design) -> Vec<CutPattern> {
    let letters = seam_letters(design);
    let mut out: Vec<CutPattern> = Vec::new();
    for (name, piece) in &design.pieces {
        let Some(panel) = design.panels.get(&piece.panel) else {
            continue;
        };
        let whole = whole_piece(design, &letters, name, piece, panel);
        let is_same = |p: &&mut CutPattern| {
            p.panel == whole.panel
                && close(&p.cut_line, &whole.cut_line)
                && close(&outer_ends(&p.notches), &outer_ends(&whole.notches))
        };
        if let Some(known) = out.iter_mut().find(is_same) {
            known.pieces.extend(whole.pieces);
            known.mirrored.extend(whole.mirrored);
        } else {
            out.push(whole);
        }
    }
    let titles: Vec<String> = {
        let all: Vec<&CutPattern> = out.iter().collect();
        all.iter().map(|p| title(p, &all)).collect()
    };
    for (pattern, title) in out.iter_mut().zip(titles) {
        pattern.title = title;
    }
    out
}

/// The shapes to print, one for each group of pieces that can share a pattern.
/// The design must have no structure errors.
#[must_use]
pub fn cut_patterns(design: &Design) -> Vec<CutPattern> {
    let mut groups = grouped(design);
    // One in another fabric needs no pages of its own.
    for i in 1..groups.len() {
        let (earlier, later) = groups.split_at_mut(i);
        let mine = &mut later[0];
        let is_twin = |known: &&mut Group| {
            let p = &known.pattern;
            !p.is_strip && p.same_as.is_none() && have_one_outline(p, &mine.pattern)
        };
        if mine.pattern.is_strip {
            continue;
        }
        if let Some(known) = earlier.iter_mut().find(is_twin) {
            mine.pattern.same_as = Some(known.pattern.title.clone());
            known.pattern.twins.push(Twin {
                material: mine.pattern.material.clone(),
                pieces: mine.pattern.pieces.clone(),
                mirrored: mine.pattern.mirrored.clone(),
            });
            known.add(mine.clone());
        }
    }
    let mut out: Vec<CutPattern> = groups.into_iter().map(Group::into_pattern).collect();
    name_twins(&mut out);
    out
}

/// The patterns with one for each panel and what is on its own pieces, also when another panel has the same
/// outline.
pub(crate) fn own_patterns(design: &Design) -> Vec<CutPattern> {
    let groups = grouped(design).into_iter();
    groups.map(Group::into_pattern).collect()
}

/// The pieces of each panel that are cut alike.
fn grouped(design: &Design) -> Vec<Group> {
    let letters = seam_letters(design);
    let mut groups: Vec<Group> = Vec::new();
    for (name, piece) in &design.pieces {
        let Some(panel) = design.panels.get(&piece.panel) else {
            continue;
        };
        let whole = whole_piece(design, &letters, name, piece, panel);
        let pattern = halved(&whole, panel).unwrap_or_else(|| joined_at_fold(whole, panel));
        let is_trim = |p: &CutPattern| p.pieces.iter().all(|n| design.is_strap(n));
        let same = |known: &&mut Group| {
            let p = &known.pattern;
            // Straps have a panel each, and are often made in pairs.
            let is_pair = p.material == pattern.material && is_trim(p) && is_trim(&pattern);
            (p.panel == pattern.panel || is_pair) && have_one_outline(p, &pattern)
        };
        let new = Group::new(pattern.clone(), notches(design, name, &letters));
        if let Some(known) = groups.iter_mut().find(same) {
            known.pattern.pieces.extend(pattern.pieces);
            known.pattern.mirrored.extend(pattern.mirrored);
            known.add(new);
        } else {
            groups.push(new);
        }
    }
    let titles: Vec<String> = {
        let all: Vec<&CutPattern> = groups.iter().map(|g| &g.pattern).collect();
        all.iter().map(|p| title(p, &all)).collect()
    };
    for (group, title) in groups.iter_mut().zip(titles) {
        group.pattern.title = title;
        group.pattern.is_strip |= is_measured(&group.pattern);
    }
    groups
}

/// True for two patterns that are cut alike, and whose seams divide the edges at the same places.
fn have_one_outline(a: &CutPattern, b: &CutPattern) -> bool {
    a.fold.is_some() == b.fold.is_some()
        && close(&a.cut_line, &b.cut_line)
        && close(&places(&a.labels), &places(&b.labels))
}

/// Pieces that share a pattern.
#[derive(Clone)]
struct Group {
    pattern: CutPattern,
    marks: Vec<Mark>,
    /// The notches of each piece, with the letter of the seam that each belongs to.
    notches: Vec<Vec<(String, Notch)>>,
}

impl Group {
    fn new(pattern: CutPattern, notches: Vec<(String, Notch)>) -> Self {
        let name = &pattern.pieces[0];
        let marks = pattern.marks.iter().map(|(mark, line)| Mark {
            line: line.clone(),
            on: vec![(name.clone(), mark.clone())],
        });
        // The half on a fold has only some of them.
        let is_here = |(_, notch): &(String, Notch)| {
            let mut own = pattern.notches.iter();
            own.any(|n| n.outer.distance(notch.outer) < SAME_PLACE_MM)
        };
        Self {
            marks: marks.collect(),
            notches: vec![notches.into_iter().filter(is_here).collect()],
            pattern,
        }
    }

    /// Adds what the pieces of another group have.
    fn add(&mut self, other: Self) {
        for mark in other.marks {
            match self.marks.iter_mut().find(|m| close(&m.line, &mark.line)) {
                Some(known) => known.on.extend(mark.on),
                None => self.marks.push(mark),
            }
        }
        self.notches.extend(other.notches);
        share(&mut self.pattern, other.pattern);
    }

    fn into_pattern(mut self) -> CutPattern {
        let is_same = |a: &Notch, b: &Notch| a.outer.distance(b.outer) < SAME_PLACE_MM;
        let mut own: Vec<(Vec<String>, Notch)> = Vec::new();
        let count = self.notches.len();
        let mut common = Vec::new();
        for (i, notches) in self.notches.iter().enumerate() {
            for (letter, notch) in notches {
                let has = |of: &&Vec<(String, Notch)>| of.iter().any(|(_, n)| is_same(n, notch));
                if self.notches.iter().filter(has).count() == count {
                    if i == 0 {
                        common.push(*notch);
                    }
                    continue;
                }
                match own.iter_mut().find(|(_, n)| is_same(n, notch)) {
                    Some((letters, _)) if letters.contains(letter) => {}
                    Some((letters, _)) => letters.push(letter.clone()),
                    None => own.push((vec![letter.clone()], *notch)),
                }
            }
        }
        let names = self.pattern.all_pieces();
        let marks = self.marks.iter().map(|m| (m.name(&names), m.line.clone()));
        self.pattern.marks = marks.collect();
        self.pattern.notches = common;
        let own = own.into_iter().map(|(letters, n)| (letters.join(" / "), n));
        self.pattern.own_notches = own.collect();
        self.pattern
    }
}

/// Names the earlier pattern with the same outline, where one panel would do for both.
fn name_twins(out: &mut [CutPattern]) {
    for i in 1..out.len() {
        let is_drawn =
            |p: &&CutPattern| !p.is_strip && p.same_as.is_none() && p.panel != out[i].panel;
        let like = |p: &CutPattern| {
            let is_turned = outline_like(&p.cut_line, &out[i].cut_line)?;
            Some((p.title.clone(), is_turned))
        };
        let is_alone = out[i].same_as.is_none() && !out[i].is_strip;
        out[i].outline_of = is_alone
            .then(|| out[..i].iter().filter(is_drawn).find_map(like))
            .flatten();
    }
}

/// A shape to cut out of one layer of fabric that lies with its right side up and its grain along +y.
#[derive(Debug, Clone, PartialEq)]
pub struct CutPart {
    /// Its only piece, or the panel when that is cut in no other shape, turned over or not. Otherwise its
    /// pieces.
    pub name: String,
    pub material: String,
    /// All pieces that have this shape, of one product.
    pub pieces: Vec<String>,
    /// For everything that is made.
    pub count: usize,
    /// Counterclockwise, with the allowance, and with its lower left corner at (0, 0).
    pub outline: Vec<Point>,
}

/// What a cutting machine cuts: each shape once, with how often it is needed. A pattern that is turned
/// over is a shape of its own, unless it looks the same then.
#[must_use]
pub fn cut_parts(design: &Design) -> Vec<CutPart> {
    let mut out: Vec<CutPart> = Vec::new();
    let mut is_over: Vec<bool> = Vec::new();
    for pattern in whole_patterns(design) {
        let (low, high) = bounds(&pattern.cut_line);
        let as_drawn = pattern.cut_line.iter();
        let as_drawn: Vec<Point> = as_drawn
            .map(|p| Point::new(p.x - low.x, p.y - low.y))
            .collect();
        let over = pattern.cut_line.iter().rev();
        let over: Vec<Point> = over
            .map(|p| Point::new(high.x - p.x, p.y - low.y))
            .collect();
        let (turned, straight): (Vec<String>, Vec<String>) = pattern
            .pieces
            .iter()
            .cloned()
            .partition(|p| pattern.mirrored.contains(p));
        for (pieces, outline, is_turned) in [(straight, as_drawn, false), (turned, over, true)] {
            if pieces.is_empty() {
                continue;
            }
            let is_same = |p: &&mut CutPart| {
                p.material == pattern.material && outline_like(&p.outline, &outline) == Some(false)
            };
            let count = pieces.len() * design.make;
            if let Some(known) = out.iter_mut().find(is_same) {
                known.pieces.extend(pieces);
                known.count += count;
                continue;
            }
            is_over.push(is_turned);
            out.push(CutPart {
                name: String::new(),
                material: pattern.material.clone(),
                pieces,
                count,
                outline,
            });
        }
    }
    let names: Vec<String> = (0..out.len())
        .map(|part| part_name(design, &out, &is_over, part))
        .collect();
    for (part, name) in out.iter_mut().zip(names) {
        part.name = name;
    }
    out
}

/// What a part is called among all parts. `is_over` says which of them are drawn turned over.
fn part_name(design: &Design, parts: &[CutPart], is_over: &[bool], part: usize) -> String {
    /// A name with more pieces than this is too long for a file.
    const MOST: usize = 3;
    let pieces = &parts[part].pieces;
    let panel = |piece: &String| design.pieces[piece].panel.as_str();
    let own = panel(&pieces[0]);
    let has_only_own = |i: usize| parts[i].pieces.iter().all(|p| panel(p) == own);
    let has_own = |i: &usize| *i != part && parts[*i].pieces.iter().any(|p| panel(p) == own);
    let others: Vec<usize> = (0..parts.len()).filter(has_own).collect();
    let is_one_shape = pieces.len() > 1
        && has_only_own(part)
        && match others[..] {
            [] => true,
            [other] => {
                let turned = outline_like(&parts[part].outline, &parts[other].outline);
                has_only_own(other) && is_over[part] != is_over[other] && turned == Some(true)
            }
            _ => false,
        };
    if !is_one_shape {
        return match &pieces[..] {
            [first, rest @ ..] if rest.len() >= MOST => format!("{first} and {} more", rest.len()),
            few => few.join(" "),
        };
    }
    if is_over[part] && !others.is_empty() {
        format!("{own} turned over")
    } else {
        own.to_owned()
    }
}

/// Whether a closed line is another one, wherever the two are drawn. `Some(true)` when it is that only
/// once it is turned over.
fn outline_like(line: &[Point], other: &[Point]) -> Option<bool> {
    if line.len() != other.len() {
        return None;
    }
    let from_corner = |line: &[Point], is_turned: bool| -> Vec<Point> {
        let (low, high) = bounds(line);
        let x = |p: &Point| if is_turned { high.x - p.x } else { p.x - low.x };
        line.iter().map(|p| Point::new(x(p), p.y - low.y)).collect()
    };
    let known = from_corner(line, false);
    let count = known.len();
    [false, true].into_iter().find(|is_turned| {
        let mut mine = from_corner(other, *is_turned);
        if *is_turned {
            mine.reverse();
        }
        // The same points in another order are another shape.
        let is_same = |i: usize, j: usize| known[i].distance(mine[j % count]) < SAME_PLACE_MM;
        (0..count).any(|start| (0..count).all(|i| is_same(i, start + i)))
    })
}

/// A large rectangle with nothing on it is measured on the fabric faster than its pages are taped,
/// such as batting or a length of hook tape.
fn is_measured(pattern: &CutPattern) -> bool {
    /// Shorter ones share a page with others.
    const LONG_MM: f64 = 260.0;
    let (low, high) = bounds(&pattern.cut_line);
    let is_corner = |p: &Point| {
        let is_end = |v: f64, a: f64, b: f64| (v - a).abs() < 0.01 || (v - b).abs() < 0.01;
        is_end(p.x, low.x, high.x) && is_end(p.y, low.y, high.y)
    };
    let is_bare = pattern.notches.is_empty()
        && pattern.own_notches.is_empty()
        && pattern.marks.is_empty()
        && pattern.dots.is_empty()
        && pattern.darts.is_empty()
        && pattern.pleats.is_empty()
        && pattern.caught.is_empty();
    is_bare
        && pattern.fold.is_none()
        && (high.x - low.x).max(high.y - low.y) > LONG_MM
        && pattern.cut_line.iter().all(is_corner)
}

/// A mark or a patch on a pattern, with each piece that has it and what it is called there.
#[derive(Clone)]
struct Mark {
    line: Vec<Point>,
    on: Vec<(String, String)>,
}

impl Mark {
    /// Each side of a toy has an eye in the same place. A patch can be on some of the pieces only.
    fn name(&self, pieces: &[&str]) -> String {
        let mut names: Vec<&str> = Vec::new();
        for (_, name) in &self.on {
            if !names.contains(&name.as_str()) {
                names.push(name);
            }
        }
        let names = names.join(" / ");
        let has = |piece: &&str| self.on.iter().any(|(on, _)| on == piece);
        let with: Vec<&str> = pieces.iter().copied().filter(has).collect();
        if with.len() == pieces.len() {
            names
        } else {
            format!("{names}, on {} only", with.join(" and "))
        }
    }
}

/// Adds what is on a pattern to an earlier one with the same cut line, but for its notches and marks.
fn share(shared: &mut CutPattern, pattern: CutPattern) {
    for dot in pattern.dots {
        if shared
            .dots
            .iter()
            .all(|known| known.distance(dot) > SAME_PLACE_MM)
        {
            shared.dots.push(dot);
        }
    }
    for (all, mine) in shared.labels.iter_mut().zip(pattern.labels) {
        all.texts.extend(mine.texts);
    }
    for mine in pattern.openings {
        let mut known = shared.openings.iter_mut();
        match known.find(|o| o.at.distance(mine.at) < SAME_PLACE_MM) {
            Some(known) => {
                known.names.extend(mine.names);
                let new = |letter: &String| !known.letters.contains(letter);
                let new: Vec<String> = mine.letters.into_iter().filter(new).collect();
                known.letters.extend(new);
            }
            None => shared.openings.push(mine),
        }
    }
    // The straps of two bodies are two straps in the same place.
    for mine in pattern.caught {
        // The two layers of a seam run along it in opposite directions.
        let backward: Vec<Point> = mine.line.iter().rev().copied().collect();
        let is_there = |other: &&mut StrapLines| {
            close(&other.line, &mine.line) || close(&other.line, &backward)
        };
        match shared.caught.iter_mut().find(is_there) {
            Some(strap) => {
                for name in mine.name.split(" / ") {
                    if !strap.name.split(" / ").any(|known| known == name) {
                        strap.name = format!("{} / {name}", strap.name);
                    }
                }
            }
            None => shared.caught.push(mine),
        }
    }
}

fn title(pattern: &CutPattern, all: &[&CutPattern]) -> String {
    match &pattern.pieces[..] {
        [only] => only.clone(),
        _ if all.iter().filter(|p| p.panel == pattern.panel).count() == 1 => pattern.panel.clone(),
        pieces => pieces.join(" + "),
    }
}

pub(crate) fn outer_ends(notches: &[Notch]) -> Vec<Point> {
    notches.iter().map(|n| n.outer).collect()
}

fn places(labels: &[EdgeLabel]) -> Vec<Point> {
    labels.iter().map(|l| l.at).collect()
}

fn close(a: &[Point], b: &[Point]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.distance(*b) < 1e-6)
}

/// The materials that the design's pieces are cut from.
pub(crate) fn used_materials(design: &Design) -> BTreeSet<&str> {
    let panels = design.pieces.keys().filter_map(|p| design.panel_of(p));
    panels.map(|p| p.material.as_str()).collect()
}
