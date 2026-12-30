//! Patterns: the outlines to cut, with the notches, letters, and lines that are printed on them.

use std::collections::{BTreeMap, BTreeSet};

use kurbo::{Point, Vec2};

use crate::check::structure::structure;
use crate::geometry::cutline::{Cover, cut_line, edge_covers};
use crate::geometry::fastened;
use crate::geometry::measured::{cut_corners, cut_out, notched};
use crate::geometry::mouth::{Mouth, folded, line_past_folds, other_end, pleats};
use crate::geometry::outline::{
    EdgeShape, SMOOTH_DEG, bounds, corner_angles, distance_to, outward, sewing_line,
};
use crate::geometry::path::{Leg, Path, SAME_PLACE_MM, lines_between, paths};
use crate::geometry::stitched;
use crate::geometry::trim::{catching, spans, straps_on};
use crate::{Construction, Dart, Design, Edge, Finish, Operation, Panel, Piece, Seam, Step};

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

impl Label {
    /// Whether it is the letter of a seam, or a few of them.
    #[must_use]
    pub fn is_letter(&self) -> bool {
        let is_one = |one: &str| one.chars().all(|c| c.is_ascii_uppercase());
        self.text.split(" / ").all(is_one)
    }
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
    /// and the pieces that are sewn onto it. A name that is not for all pieces has the others behind it.
    pub marks: Vec<(String, Vec<Point>)>,
    /// The parts of the sewing line that stay open until the work is turned.
    pub openings: Vec<Vec<Point>>,
    /// The strip of a strap, which is easier to measure than to cut from a pattern.
    pub is_strip: bool,
    /// Whether a piece of it has an up, see [`Design::has_up`].
    pub has_up: bool,
    /// How it is cut without printing it, where that is easier.
    pub instead: Option<String>,
    /// For a rectangle that is measured: what is told about each of its pieces.
    pub measured: BTreeMap<String, Measured>,
}

/// How a rectangle is cut and notched, in words, seen from its right side. Empty where there is nothing to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measured {
    /// At its corners.
    pub cut_out: String,
    pub notches: String,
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
    let joints = pairs
        .filter(|pair| is_visible(pair))
        .map(|pair| pair[1].begin);
    joints
        .chain(path.zips.iter().map(|zip| zip.begin))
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
    let all: Vec<Vec<f64>> = paths.iter().map(Path::stops).collect();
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
                // A bound edge has no allowance to cut into.
                if width > 0.0 {
                    out.push(notch(on_line, across / across.hypot().max(1e-9), width));
                }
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
                    format!("hem {folds} x {}", design.units.tell_exact(depth_mm))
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
    let panel = design.panel_of(piece);
    let fold = panel.map(folded);
    let line = panel.map_or_default(line_past_folds).into_iter();
    let line: Vec<Point> = line
        .map(|p| fold.as_ref().map_or(p, |fold| fold(p)))
        .collect();
    let (low, high) = bounds(&line);
    move |p| {
        let p = fold.as_ref().map_or(p, |fold| fold(p));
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
            let place = laid_on(design, piece, onto, *at);
            let line = line_past_folds(design.panel_of(piece)?);
            let mut line: Vec<Point> = line.iter().chain(line.first()).map(|p| place(*p)).collect();
            line.dedup_by(|a, b| a.distance(*b) < 1e-6);
            Some((piece.clone(), line))
        }
        _ => None,
    };
    design.steps.iter().filter_map(lie).collect()
}

/// The parts of a piece's sewing line that a seam leaves open.
fn openings(design: &Design, piece: &str) -> Vec<Vec<Point>> {
    let seams = design.seams.values();
    let open = seams.filter_map(|seam| Some(lines_between(design, seam, seam.opening?)));
    let own = open.flatten().filter(|(on, _)| *on == piece);
    own.map(|(_, line)| line).collect()
}

fn is_smocked(design: &Design, piece: &str) -> bool {
    design.smocked.iter().any(|s| s.piece == piece)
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
    let folds = pleats(panel).into_iter().flat_map(|p| {
        let lines = [("fold line", p.fold), ("placement line", p.onto)];
        lines.map(|(name, line)| (name.to_owned(), line.to_vec()))
    });
    let straps = straps_on(design, piece);
    // Marks are drawn as such, and rows over a patchwork in the picture of its layout.
    let rows = (0..design.steps.len()).flat_map(|i| {
        let lines = stitched::of_step(design, i);
        let is_alone = lines.iter().all(|(on, _)| *on == piece);
        lines.into_iter().filter(move |_| is_alone)
    });
    let is_mark = |line: &[Point]| panel.marks.values().any(|mark| mark[..] == *line);
    let rows = rows.filter(|(_, line)| !is_mark(line)).enumerate();
    let rows = rows.map(|(i, (_, line))| {
        let name = if i == 0 { "quilting" } else { "" };
        (name.to_owned(), line)
    });
    let smocked = design.smocked.iter().filter(|s| s.piece == piece);
    let smocked = smocked.flat_map(|s| &s.lines);
    let smocked = smocked.enumerate().map(|(i, line)| {
        let name = if i == 0 { "smocking" } else { "" };
        (name.to_owned(), line.clone())
    });
    named
        .chain(smocked)
        .chain(patches(design, piece))
        .chain(folds)
        .chain(darts.map(|line| (String::new(), line)))
        .chain(straps)
        .chain(rows)
        .chain(fastened::on_piece(design, piece))
        .collect()
}

/// The outlines alone, for a design whose seams cannot be followed.
fn bare_patterns(design: &Design) -> Vec<Pattern> {
    let bare = |(name, piece): (&String, &Piece)| {
        let panel = design.panels.get(&piece.panel)?;
        let line = sewing_line(panel);
        let cut = Cut {
            name: name.clone(),
            material: piece.material.clone(),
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
            has_up: design.has_up(name),
            instead: None,
            measured: BTreeMap::new(),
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
    let mut groups: Vec<Vec<Pattern>> = Vec::new();
    for (name, piece) in &design.pieces {
        let panel = &design.panels[&piece.panel];
        let one = |is_it: bool| Vec::from_iter(is_it.then(|| name.clone()));
        let cut = Cut {
            name: name.clone(),
            material: piece.material.clone(),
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
            has_up: design.has_up(name),
            instead: None,
            measured: BTreeMap::new(),
        };
        let is_same = |group: &&mut Vec<Pattern>| {
            let known = &group[0];
            strap(&known.name) == strap(name)
                && is_close(&known.cut_line, &own.cut_line)
                && is_close(&known.sewing_line, &own.sewing_line)
        };
        match groups.iter_mut().find(is_same) {
            Some(group) => group.push(own),
            None => groups.push(vec![own]),
        }
    }
    let mut out: Vec<Pattern> = groups.into_iter().map(|g| shared(design, g)).collect();
    let instead: Vec<Option<String>> = out.iter().map(|p| instead(design, p, &out)).collect();
    for (pattern, instead) in out.iter_mut().zip(instead) {
        pattern.instead = instead;
        if pattern.instead.is_none() || pattern.instead != by_measure(design, pattern) {
            continue;
        }
        let cuts = pattern.cuts.iter();
        let pieces: Vec<&String> = cuts
            .flat_map(|c| c.pieces.iter().chain(&c.turned))
            .collect();
        let told = pieces.into_iter().map(|piece| {
            let line = cut_line(design, piece, design.panel_of(piece)?);
            let how = Measured {
                cut_out: cut_out(design, piece, &line),
                notches: notched(design, &letters, piece, &line)?,
            };
            Some((piece.clone(), how))
        });
        let Some(told) = told.collect::<Option<_>>() else {
            pattern.instead = None;
            continue;
        };
        pattern.measured = told;
        for cut in &mut pattern.cuts {
            // All is told as it is on each piece, so none has a way to be turned over.
            cut.pieces.append(&mut cut.turned);
        }
    }
    out
}

/// How a pattern is cut without printing it: a large rectangle is measured on the fabric faster than its pages are
/// taped, and batting without allowance is cut by the seam of its cover.
fn instead(design: &Design, pattern: &Pattern, all: &[Pattern]) -> Option<String> {
    if is_small(pattern) {
        return None;
    }
    let measured = by_measure(design, pattern);
    let is_whole = cut_corners(&pattern.cut_line).is_some_and(|out| out == [(0.0, 0.0); 4]);
    let is_plain =
        pattern.notches.is_empty() && pattern.marks.is_empty() && pattern.openings.is_empty();
    if !is_plain || (is_whole && measured.is_some()) {
        return measured;
    }
    let from_corner = |line: &[Point]| -> Vec<Point> {
        let (low, _) = bounds(line);
        line.iter().map(|p| *p - low.to_vec2()).collect()
    };
    let own = from_corner(&pattern.cut_line);
    let is_cover = |p: &&Pattern| {
        !std::ptr::eq(*p, pattern)
            && is_same_line(&from_corner(&p.sewing_line), &own)
            && by_measure(design, p).is_none()
    };
    let cover = all.iter().find(is_cover);
    let by_cover = cover.map(|cover| format!("cut by the dashed line of {}", cover.name));
    by_cover.or(measured)
}

/// Smaller patterns share a page with others.
fn is_small(pattern: &Pattern) -> bool {
    const LARGE_MM: f64 = 260.0;
    let (wide, high) = pattern.size_mm();
    pattern.is_strip || wide.max(high) < LARGE_MM
}

/// How a large rectangle is measured. With corners to cut out, that is faster only where many pages are saved.
fn by_measure(design: &Design, pattern: &Pattern) -> Option<String> {
    /// About four pages.
    const MANY_MM2: f64 = 200_000.0;
    let (wide, high) = pattern.size_mm();
    let cut_out = cut_corners(&pattern.cut_line)?;
    if is_small(pattern) || (cut_out != [(0.0, 0.0); 4] && wide * high < MANY_MM2) {
        return None;
    }
    // The straps in its seams are told by their notches, and its pleats by their lines.
    let mut pieces = pattern
        .cuts
        .iter()
        .flat_map(|c| c.pieces.iter().chain(&c.turned));
    let is_marked = pieces.any(|piece| {
        let panel = design.panel_of(piece);
        let is_dart = |d: &Dart| d.pleat.is_none();
        panel.is_some_and(|p| !p.marks.is_empty() || p.darts.values().any(is_dart))
            || !patches(design, piece).is_empty()
            || !fastened::on_piece(design, piece).is_empty()
            || is_smocked(design, piece)
    });
    if is_marked {
        return None;
    }
    let mut materials = pattern
        .cuts
        .iter()
        .map(|c| design.materials.get(&c.material));
    let has_grain = !materials.all(|m| m.is_some_and(|m| m.construction == Construction::Nonwoven));
    let grain = if !has_grain || (wide - high).abs() < SAME_PLACE_MM {
        ""
    } else {
        " with the second length along the grain"
    };
    let up = match (pattern.has_up, grain) {
        (false, _) => "",
        (true, "") => " with the top edge marked",
        (true, _) => " and the top edge marked",
    };
    Some(format!("measured on the fabric{grain}{up}"))
}

/// The only piece, or the panels that some pieces are cut from.
fn named<'a>(design: &Design, pieces: impl Iterator<Item = &'a String>) -> String {
    let pieces: Vec<&String> = pieces.collect();
    if let [only] = pieces[..] {
        return only.clone();
    }
    let panels = pieces.iter().map(|p| &design.pieces[*p].panel);
    let panels: Vec<&String> = panels.collect::<BTreeSet<_>>().into_iter().collect();
    few(&panels, 4, " + ")
}

/// Some names, and how many more there are.
#[must_use]
pub fn few<T: AsRef<str>>(names: &[T], most: usize, between: &str) -> String {
    let shown: Vec<&str> = names.iter().take(most).map(T::as_ref).collect();
    match names.len().saturating_sub(most) {
        0 => shown.join(between),
        more => format!("{} and {more} more", shown.join(between)),
    }
}

/// What is told at one place of a pattern, each text with the pieces that it is for.
#[derive(Default)]
struct Told(Vec<(String, Vec<String>)>);

impl Told {
    fn add(&mut self, text: String, piece: &str) {
        let at = self.0.iter().position(|(known, _)| *known == text);
        let at = at.unwrap_or_else(|| {
            self.0.push((text, Vec::new()));
            self.0.len() - 1
        });
        let on = &mut self.0[at].1;
        if !on.iter().any(|known| known == piece) {
            on.push(piece.to_owned());
        }
    }

    /// The letters of the seams at an edge, or a few of them where many pieces share a pattern. Empty for so many
    /// that none of them helps to match the edge, as in a patchwork.
    fn letters(&self) -> String {
        const MOST: usize = 4;
        const TOO_MANY: usize = 12;
        if self.0.len() > TOO_MANY {
            return String::new();
        }
        let letters: Vec<&String> = self.0.iter().map(|(text, _)| text).collect();
        let shown = if letters.len() > MOST { 2 } else { MOST };
        few(&letters, shown, " / ")
    }

    /// A text that is not for all `count` pieces says for which.
    fn text(&self, count: usize) -> String {
        let texts = self.0.iter().map(|(text, on)| {
            if on.len() >= count || text.is_empty() {
                text.clone()
            } else {
                format!("{text} ({})", few(on, 3, ", "))
            }
        });
        texts.collect::<Vec<_>>().join(" / ")
    }
}

/// One pattern for all pieces that have the same outline, with all that is printed for them.
fn shared(design: &Design, group: Vec<Pattern>) -> Pattern {
    let count = group.len();
    let is_at = |a: &Point, b: &Point| a.distance(*b) < SAME_PLACE_MM;
    let mut cuts: Vec<Cut> = Vec::new();
    let mut notches: Vec<Notch> = Vec::new();
    let mut labels: Vec<(Label, Told)> = Vec::new();
    let mut marks: Vec<(Vec<Point>, Told)> = Vec::new();
    let mut openings: Vec<Vec<Point>> = Vec::new();
    let mut lines = None;
    let has_up = group.iter().any(|own| own.has_up);
    for own in group {
        for cut in own.cuts {
            match cuts.iter_mut().find(|c| c.material == cut.material) {
                Some(same) => {
                    same.pieces.extend(cut.pieces);
                    same.turned.extend(cut.turned);
                }
                None => cuts.push(cut),
            }
        }
        for notch in own.notches {
            if !notches.iter().any(|n| is_at(&n.outer, &notch.outer)) {
                notches.push(notch);
            }
        }
        for label in own.labels {
            // An opening is beside the letter of its seam, and is told apart from it.
            let is_same = |(known, _): &(Label, Told)| {
                is_at(&known.at, &label.at) && known.is_letter() == label.is_letter()
            };
            let at = labels.iter().position(is_same).unwrap_or_else(|| {
                labels.push((label.clone(), Told::default()));
                labels.len() - 1
            });
            labels[at].1.add(label.text, &own.name);
        }
        for (name, line) in own.marks {
            let is_same = |(known, _): &(Vec<Point>, Told)| is_same_mark(known, &line);
            let at = marks.iter().position(is_same).unwrap_or_else(|| {
                marks.push((line.clone(), Told::default()));
                marks.len() - 1
            });
            marks[at].1.add(name, &own.name);
        }
        openings.extend(own.openings);
        lines.get_or_insert((own.cut_line, own.sewing_line, own.is_strip));
    }
    // An opening has a notch at both ends, and one between them would be taken for an end.
    notches.retain(|notch| {
        !openings.iter().any(|line| {
            let ends = [line[0], line[line.len() - 1]];
            distance_to(line, notch.at) < SAME_PLACE_MM
                && ends.iter().all(|end| !is_at(end, &notch.at))
        })
    });
    let pieces =
        |cut: &Cut| -> Vec<String> { cut.pieces.iter().chain(&cut.turned).cloned().collect() };
    for cut in &mut cuts {
        cut.name = named(design, pieces(cut).iter());
    }
    let (cut_line, sewing_line, is_strip) = lines.expect("a group has a piece");
    Pattern {
        name: named(
            design,
            cuts.iter().flat_map(pieces).collect::<Vec<_>>().iter(),
        ),
        cuts,
        cut_line,
        sewing_line,
        notches,
        labels: labels
            .into_iter()
            .map(|(label, told)| {
                let text = if label.is_letter() {
                    told.letters()
                } else {
                    told.text(count)
                };
                Label { text, ..label }
            })
            .filter(|label| !label.text.is_empty())
            .collect(),
        marks: marks
            .into_iter()
            .map(|(line, told)| (told.text(count), line))
            .collect(),
        openings,
        is_strip,
        has_up,
        instead: None,
        measured: BTreeMap::new(),
    }
}

/// Whether two marks lie on each other, whichever point each starts at and whichever way it goes.
fn is_same_mark(a: &[Point], b: &[Point]) -> bool {
    let is_on = |p: &Point, line: &[Point]| line.iter().any(|q| p.distance(*q) < SAME_PLACE_MM);
    a.len() == b.len() && a.iter().all(|p| is_on(p, b)) && b.iter().all(|p| is_on(p, a))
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
