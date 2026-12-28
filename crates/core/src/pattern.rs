//! Patterns: the outlines to cut, with the notches, letters, and lines that are printed on them.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::{Point, Vec2};

use crate::check::structure::structure;
use crate::geometry::cutline::{Cover, cut_line, edge_covers};
use crate::geometry::mouth::{Mouth, other_end, pleats};
use crate::geometry::outline::{
    EdgeShape, SMOOTH_DEG, bounds, corner_angles, distance_to, outward, rounded, sewing_line,
};
use crate::geometry::path::{Leg, Path, SAME_PLACE_MM, paths};
use crate::geometry::trim::{catching, spans, straps_on};
use crate::{Design, Edge, Finish, Operation, Panel, Piece, Seam, Step};

/// Seams shorter than this get no notch: their ends are enough to match them by.
const MIN_NOTCHED_SEAM_MM: f64 = 80.0;
/// Seams longer than this get three notches, and more where they would be too far apart.
const LONG_SEAM_MM: f64 = 300.0;
const SPACING_MM: f64 = 350.0;

/// A mark across the seam allowance that meets the same mark on the other layers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Notch {
    /// On the cut line.
    pub outer: Point,
    pub inner: Point,
    /// On the sewing line.
    pub at: Point,
}

/// A text at an edge: the letter of its seam, how it is finished, or that it stays open.
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub text: String,
    /// On the sewing line. For a dart, its tip.
    pub at: Point,
    /// Unit direction into the piece.
    pub inward: Vec2,
}

/// Pieces that are cut from one fabric by one pattern.
#[derive(Debug, Clone, PartialEq)]
pub struct Cut {
    /// The piece, or the panel when there are several.
    pub name: String,
    pub material: String,
    /// As the pattern is drawn, and with it turned over.
    pub pieces: Vec<String>,
    pub turned: Vec<String>,
}

/// An outline to cut, for all pieces that have it, in any fabric.
#[derive(Debug, Clone, PartialEq)]
pub struct Pattern {
    pub name: String,
    pub cuts: Vec<Cut>,
    pub cut_line: Vec<Point>,
    pub sewing_line: Vec<Point>,
    pub notches: Vec<Notch>,
    pub labels: Vec<Label>,
    /// Lines and places inside the outline, with a name where they have one: marks, darts, pleats, straps,
    /// and the pieces that are sewn onto it.
    pub marks: Vec<(String, Vec<Point>)>,
    /// The parts of the sewing line that stay open until the work is turned.
    pub openings: Vec<Vec<Point>>,
    /// The strip of a strap, which is easier to measure than to cut from a pattern.
    pub is_strip: bool,
}

impl Pattern {
    /// The width and height of the cut line.
    #[must_use]
    pub fn size_mm(&self) -> (f64, f64) {
        let (low, high) = bounds(&self.cut_line);
        (high.x - low.x, high.y - low.y)
    }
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
        let ends = |edge: &Edge, name: &String| [&edge.from, &edge.to].contains(&name);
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

pub(crate) fn notch(on_line: Point, out_of_piece: Vec2, width: f64) -> Notch {
    /// Long enough to see, and short enough to stay clear of the stitching.
    const DEPTH_MM: f64 = 4.0;
    Notch {
        outer: on_line + out_of_piece * width,
        inner: on_line + out_of_piece * (width - DEPTH_MM.min(width / 2.0)),
        at: on_line,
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

fn notches(design: &Design, piece: &str) -> Vec<Notch> {
    let mut out: Vec<Notch> = Vec::new();
    for seam in design.seams.values() {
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
                out.push(notch(on_line, across / across.hypot().max(1e-9), width));
            }
        }
    }
    if let Some(panel) = design.panel_of(piece) {
        for mouth in panel.darts.values().filter_map(|d| Mouth::new(panel, d)) {
            out.extend(mouth.notches(&mouth.covers(design, piece)));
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
) -> Vec<Label> {
    /// Off the middle, where a notch may be.
    const SHARE: f64 = 0.4;
    let mut out = Vec::new();
    let mut add = |edge: &str, start: f64, end: f64, text: String| {
        if let Some(shape) = panel.edges.get(edge).and_then(|e| EdgeShape::new(panel, e)) {
            let (at, direction) = shape.at(start + SHARE * (end - start));
            let inward = -outward(direction);
            out.push(Label { text, at, inward });
        }
    };
    let letter = |seam: &str| letters.get(seam).cloned().unwrap_or_default();
    for (name, seam) in &design.seams {
        let runs = seam.layers.iter().flat_map(|l| &l.runs);
        for run in runs.filter(|r| r.piece == piece && !seam.kind.is_within_piece()) {
            add(&run.edge, run.start, run.end, letter(name));
        }
    }
    for (name, _, caught) in catching(design, piece) {
        add(caught.end.edge(), 0.0, 1.0, letter(name));
    }
    for edge in &panel.outline {
        for (start, end, cover) in edge_covers(design, piece, edge) {
            let text = match cover {
                Cover::Finish(Finish::Hem { depth_mm, folds }) => {
                    format!("hem {folds} x {} mm", rounded(depth_mm))
                }
                Cover::Finish(Finish::Serged { .. }) => "serge".into(),
                Cover::Finish(Finish::Bound) => "bind".into(),
                _ => continue,
            };
            add(edge, start, end, text);
        }
    }
    for (name, seam) in &design.seams {
        let run = &seam.layers[0].runs[0];
        if run.piece == piece && seam.kind.is_within_piece() {
            let dart = panel.darts.values().find(|d| d.legs[0] == run.edge);
            if let Some(mouth) = dart.and_then(|d| Mouth::new(panel, d)) {
                let inward = mouth.ahead();
                out.push(Label {
                    text: letter(name),
                    at: mouth.tip,
                    inward,
                });
            }
        }
        let Some((from, to)) = seam.opening else {
            continue;
        };
        let middle = f64::midpoint(from, to);
        for path in paths(design, seam) {
            if let Some(leg) = path.leg_at(middle).filter(|leg| leg.run.piece == piece) {
                let (at, direction) = leg.shape.at(leg.on_edge(middle));
                let inward = -outward(direction);
                out.push(Label {
                    text: format!("leave {} open", letter(name)),
                    at,
                    inward,
                });
            }
        }
    }
    out
}

/// Moves places of a piece to where they are when it lies right side up on another one, as the panel of that one
/// is drawn. A piece that is cut the other way around than the one below is mirrored where it lies.
pub(crate) fn laid_on(
    design: &Design,
    piece: &str,
    onto: &str,
    at: Point,
) -> impl Fn(Point) -> Point {
    let is_mirrored = |name: &str| design.pieces.get(name).is_some_and(|p| p.mirrored);
    let is_turned = is_mirrored(piece) != is_mirrored(onto);
    let (low, high) = bounds(&design.panel_of(piece).map_or_default(sewing_line));
    move |p| {
        let x = if is_turned { low.x + high.x - p.x } else { p.x };
        Point::new(at.x + x, at.y + p.y)
    }
}

/// The pieces that are sewn onto another one, where they lie on it.
pub(crate) fn patches(design: &Design, onto: &str) -> Vec<(String, Vec<Point>)> {
    let lie = |step: &Step| match &step.operation {
        Operation::SewOn {
            piece,
            onto: other,
            at,
            ..
        } if other == onto => {
            let line = sewing_line(design.panel_of(piece)?);
            let place = laid_on(design, piece, onto, *at);
            let line = line.iter().chain(line.first()).map(|p| place(*p));
            Some((piece.clone(), line.collect()))
        }
        _ => None,
    };
    design.steps.iter().filter_map(lie).collect()
}

/// The parts of a piece's sewing line that a seam leaves open.
fn openings(design: &Design, piece: &str) -> Vec<Vec<Point>> {
    let mut out = Vec::new();
    for seam in design.seams.values() {
        let Some((from, to)) = seam.opening else {
            continue;
        };
        for path in paths(design, seam) {
            for leg in path.legs.iter().filter(|leg| leg.run.piece == piece) {
                let (a, b) = (from.max(leg.begin), to.min(leg.end));
                if a < b {
                    let (a, b) = (leg.on_edge(a), leg.on_edge(b));
                    out.push(leg.shape.between(a.min(b), a.max(b)));
                }
            }
        }
    }
    out
}

/// What is drawn inside a piece.
fn marks(design: &Design, piece: &str, panel: &Panel) -> Vec<(String, Vec<Point>)> {
    let named = panel
        .marks
        .iter()
        .map(|(name, mark)| (name.clone(), mark.clone()));
    let darts = panel.darts.values().filter(|d| d.pleat.is_none());
    let darts = darts.filter_map(|d| Mouth::new(panel, d));
    let darts = darts.map(|m| vec![m.ends[0], m.tip, m.ends[1]]);
    let folds = pleats(panel)
        .into_iter()
        .flat_map(|p| [p.fold.to_vec(), p.onto.to_vec()]);
    let straps = straps_on(design, piece);
    named
        .chain(patches(design, piece))
        .chain(darts.chain(folds).map(|line| (String::new(), line)))
        .chain(straps)
        .collect()
}

/// The outlines alone, for a design whose seams cannot be followed.
fn bare_patterns(design: &Design) -> Vec<Pattern> {
    let bare = |(name, piece): (&String, &Piece)| {
        let panel = design.panels.get(&piece.panel)?;
        let line = sewing_line(panel);
        let cut = Cut {
            name: name.clone(),
            material: panel.material.clone(),
            pieces: vec![name.clone()],
            turned: Vec::new(),
        };
        (line.len() > 2).then(|| Pattern {
            name: name.clone(),
            cuts: vec![cut],
            cut_line: line.clone(),
            sewing_line: line,
            notches: Vec::new(),
            labels: Vec::new(),
            marks: Vec::new(),
            openings: Vec::new(),
            is_strip: design.is_strap(name),
        })
    };
    design.pieces.iter().filter_map(bare).collect()
}

/// The patterns of a design. One with errors in its structure has outlines without allowance.
#[must_use]
pub fn patterns(design: &Design) -> Vec<Pattern> {
    if !structure(design).is_empty() {
        return bare_patterns(design);
    }
    let letters = seam_letters(design);
    // The text that says how a strap is made is for all that share its pattern.
    let strap = |piece: &str| design.trims.get(piece).map(|t| (&t.made, t.width_mm));
    let mut out: Vec<Pattern> = Vec::new();
    for (name, piece) in &design.pieces {
        let panel = &design.panels[&piece.panel];
        let one = |is_it: bool| Vec::from_iter(is_it.then(|| name.clone()));
        let cut = Cut {
            name: name.clone(),
            material: panel.material.clone(),
            pieces: one(!piece.mirrored),
            turned: one(piece.mirrored),
        };
        let own = Pattern {
            name: name.clone(),
            cuts: vec![cut],
            cut_line: cut_line(design, name, panel),
            sewing_line: sewing_line(panel),
            notches: notches(design, name),
            labels: labels(design, &letters, name, panel),
            marks: marks(design, name, panel),
            openings: openings(design, name),
            is_strip: design.is_strap(name),
        };
        let is_same = |p: &&mut Pattern| {
            strap(&p.name) == strap(name)
                && is_close(&p.cut_line, &own.cut_line)
                && is_close(&p.sewing_line, &own.sewing_line)
        };
        match out.iter_mut().find(is_same) {
            Some(known) => share(known, own),
            None => out.push(own),
        }
    }
    for pattern in &mut out {
        // An opening has a notch at both ends, and one between them would be taken for an end.
        let is_between = |at: Point, line: &Vec<Point>| {
            let ends = [line[0], line[line.len() - 1]];
            distance_to(line, at) < SAME_PLACE_MM
                && ends.iter().all(|end| end.distance(at) > SAME_PLACE_MM)
        };
        let openings = &pattern.openings;
        pattern
            .notches
            .retain(|n| !openings.iter().any(|line| is_between(n.at, line)));
        for cut in &mut pattern.cuts {
            cut.name = named(design, cut.pieces.iter().chain(&cut.turned));
        }
        let all = pattern
            .cuts
            .iter()
            .flat_map(|c| c.pieces.iter().chain(&c.turned));
        pattern.name = named(design, all);
    }
    out
}

/// The only piece, or the panels that some pieces are cut from.
fn named<'a>(design: &Design, pieces: impl Iterator<Item = &'a String>) -> String {
    const MOST: usize = 4;
    let pieces: Vec<&String> = pieces.collect();
    if let [only] = pieces[..] {
        return only.clone();
    }
    let panels: BTreeSet<&str> = pieces
        .iter()
        .map(|p| design.pieces[*p].panel.as_str())
        .collect();
    let panels: Vec<&str> = panels.into_iter().collect();
    match panels.len().saturating_sub(MOST) {
        0 => panels.join(" + "),
        more => format!("{} and {more} more", panels[..MOST].join(" + ")),
    }
}

/// Adds the pieces of a pattern to another one with the same outline, and all that is printed for them.
fn share(known: &mut Pattern, own: Pattern) {
    for cut in own.cuts {
        match known.cuts.iter_mut().find(|c| c.material == cut.material) {
            Some(same) => {
                same.pieces.extend(cut.pieces);
                same.turned.extend(cut.turned);
            }
            None => known.cuts.push(cut),
        }
    }
    let is_at = |a: &Point, b: &Point| a.distance(*b) < SAME_PLACE_MM;
    for notch in own.notches {
        if !known.notches.iter().any(|n| is_at(&n.outer, &notch.outer)) {
            known.notches.push(notch);
        }
    }
    for label in own.labels {
        match known.labels.iter_mut().find(|l| is_at(&l.at, &label.at)) {
            Some(same) => add_name(&mut same.text, &label.text),
            None => known.labels.push(label),
        }
    }
    known.openings.extend(own.openings);
    for (name, line) in own.marks {
        let back: Vec<Point> = line.iter().rev().copied().collect();
        let is_same = |known: &[Point]| is_close(known, &line) || is_close(known, &back);
        match known.marks.iter_mut().find(|(_, known)| is_same(known)) {
            Some((same, _)) => add_name(same, &name),
            None => known.marks.push((name, line)),
        }
    }
}

/// Adds a name to those that share a place.
fn add_name(names: &mut String, name: &str) {
    if !names.split(" / ").any(|known| known == name) {
        *names = format!("{names} / {name}");
    }
}

fn is_close(a: &[Point], b: &[Point]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.distance(*b) < 1e-6)
}

/// What a cutter cuts out of one layer of fabric, which lies with its right side up and its grain along +y.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub name: String,
    pub material: String,
    pub pieces: Vec<String>,
    /// Counterclockwise, with the allowance, and with its lower left corner at (0, 0).
    pub outline: Vec<Point>,
}

/// Every shape to cut from each fabric. A pattern that is turned over is a shape of its own, unless it looks
/// the same then.
#[must_use]
pub fn parts(design: &Design) -> Vec<Part> {
    let mut out = Vec::new();
    for pattern in patterns(design) {
        let (low, high) = bounds(&pattern.cut_line);
        let line = pattern.cut_line.iter();
        let drawn: Vec<Point> = line
            .clone()
            .map(|p| Point::new(p.x - low.x, p.y - low.y))
            .collect();
        let over: Vec<Point> = line
            .rev()
            .map(|p| Point::new(high.x - p.x, p.y - low.y))
            .collect();
        let is_symmetric = is_same_line(&drawn, &over);
        for cut in pattern.cuts {
            let (mut pieces, mut turned) = (cut.pieces, cut.turned);
            if is_symmetric {
                pieces.append(&mut turned);
            }
            let both = [(pieces, "", &drawn), (turned, " turned over", &over)];
            for (pieces, way, outline) in both.into_iter().filter(|(pieces, ..)| !pieces.is_empty())
            {
                out.push(Part {
                    name: format!("{}{way}", cut.name),
                    material: cut.material.clone(),
                    pieces,
                    outline: outline.clone(),
                });
            }
        }
    }
    out
}

/// Whether two closed lines are the same one, wherever each begins.
fn is_same_line(a: &[Point], b: &[Point]) -> bool {
    let count = a.len();
    let is_at =
        |start: usize| (0..count).all(|i| a[i].distance(b[(start + i) % count]) < SAME_PLACE_MM);
    count == b.len() && (0..count).any(is_at)
}
