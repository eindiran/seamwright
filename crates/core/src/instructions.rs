//! The design in words: what to cut, and how to sew it. Edges are named as in the design file.

use std::collections::BTreeMap;

use kurbo::Point;

use crate::geometry::fastened;
use crate::geometry::flat::layouts;
use crate::geometry::measured::listed;
use crate::geometry::mouth::{Pressed, pleat_move, pressed};
use crate::geometry::outline::EdgeShape;
use crate::geometry::path::{edge_name, layer_lengths, lines_between, paths, run_names};
use crate::geometry::stitched;
use crate::geometry::trim::{caught_allowance, holding, strap_on_line, zip_length_mm};
use crate::pattern::{Cut, Pattern, few, patches, patterns, seam_letters};
use crate::sewability::clip::clips;
use crate::sewability::fullness;
use crate::sewability::points::points;
use crate::work::Work;
use crate::work::nest::{is_held_flat, lies_double, two_tubes};
use crate::work::stack::{is_batting, is_filling, stack_layers};
use crate::{
    Attached, BoughtKind, Construction, Dart, Design, EdgeName, EdgeRun, Face, Finish, Half, Layer,
    Lying, Made, Operation, Panel, Seam, SeamKind, Smocking, Step, Stitching, StripFold, Target,
    Trim, Units,
};

/// What to cut from each fabric, and how straps are made of their strips.
#[must_use]
pub fn cut_list(design: &Design) -> Vec<String> {
    const MOST: usize = 12;
    let units = design.units;
    let layouts = layouts(design);
    let is_laid_out = |piece: &str| {
        let mut pieces = layouts.iter().flat_map(|layout| &layout.pieces);
        pieces.any(|(name, _)| name == piece)
    };
    let mut out = Vec::new();
    let patterns = patterns(design);
    for pattern in &patterns {
        let (wide, high) = pattern.size_mm();
        for cut in &pattern.cuts {
            let count = cut.pieces.len() + cut.turned.len();
            // The steps call the pieces by their own names.
            let pieces: Vec<&String> = cut.pieces.iter().chain(&cut.turned).collect();
            let is_told = |piece: &&&String| cut.name.split(" + ").any(|name| name == **piece);
            let of = if pieces.iter().filter(is_told).count() == count {
                String::new()
            } else if count > MOST && pieces.iter().all(|piece| is_laid_out(piece)) {
                ", as in the layout".to_owned()
            } else {
                format!(", for {}", few(&pieces, MOST, ", "))
            };
            let turned = match cut.turned.len() {
                0 => String::new(),
                all if all == count => ", with the pattern turned over".into(),
                _ => format!(
                    "{} {} with the pattern turned over",
                    if of.is_empty() { "," } else { ";" },
                    cut.turned.join(" and ")
                ),
            };
            let strap = cut.pieces.first().and_then(|piece| design.trims.get(piece));
            let strap = strap.map(|trim| make_strap(units, trim));
            let strap = strap.filter(|how| !how.is_empty());
            let strap = strap.map_or(String::new(), |how| format!(". {how}"));
            let instead = pattern.instead.iter().map(|how| format!(", {how}"));
            let instead: String = instead.chain(measured(pattern, cut)).collect();
            out.push(format!(
                "{}: {count} of {}, {} x {}{of}{turned}{instead}{strap}",
                cut.name,
                cut.material,
                units.about(wide),
                units.tell(high)
            ));
        }
    }
    out.extend(one_way(design, &patterns));
    out.extend(stretchy(design));
    out.extend(bindings(design));
    let mut bought: Vec<(String, Vec<&str>)> = Vec::new();
    for (name, trim) in &design.trims {
        let Made::Bought { what, .. } = &trim.made else {
            continue;
        };
        let caught = design.seams.values().flat_map(|seam| {
            let ends = seam.caught.iter().filter(|c| c.trim == *name);
            ends.map(|_| caught_allowance(seam))
        });
        let lap = lap(design, name);
        let long = trim.length_mm + caught.sum::<f64>() + lap.unwrap_or(0.0);
        let lapped = lap.map_or(String::new(), |lap| {
            format!(", {} of it to lap its ends", units.tell_exact(lap))
        });
        let how = format!(
            "{} of {what}, {} wide{lapped}",
            units.tell(long),
            units.tell_exact(trim.width_mm)
        );
        match bought.iter_mut().find(|(known, _)| *known == how) {
            Some((_, names)) => names.push(name),
            None => bought.push((how, vec![name])),
        }
    }
    out.extend(bought.into_iter().map(|(how, names)| match names.len() {
        1 => format!("{}: {how}", names[0]),
        count => format!("{}: {count} x {how}", names.join(" + ")),
    }));
    out.extend(small_parts(design));
    for name in design.zippers.keys() {
        let long = zip_length_mm(design, name);
        out.push(format!("{name}: a zip, {} long", units.tell(long)));
    }
    out
}

fn opening_mm(design: &Design, seam: &Seam) -> f64 {
    let (from, to) = seam.opening.unwrap_or_default();
    (to - from) * length_mm(design, seam)
}

/// Closures, hardware such as rivets, and zips for openings, with how many of each.
fn small_parts(design: &Design) -> Vec<String> {
    let closures = design.closures.iter().map(|(name, closure)| {
        let size = closure.size_mm.map(|size| {
            let [long, wide] = size.map(|mm| design.units.about(mm));
            format!(", {long} x {wide} {}", design.units.name())
        });
        (closure.what.clone() + &size.unwrap_or_default(), Some(name))
    });
    let set = design
        .steps
        .iter()
        .filter_map(|step| match &step.operation {
            Operation::Attach {
                what: Attached::Hardware { what },
                ..
            } => Some((what.clone(), None)),
            _ => None,
        });
    let zips = design.steps.iter().filter_map(|step| {
        let Operation::Zip { seam, what } = &step.operation else {
            return None;
        };
        let gap = opening_mm(design, &design.seams[seam]);
        let gap = design.units.tell(gap);
        Some((format!("{what}, for an opening of {gap}"), None))
    });
    let mut alike: Vec<(String, usize, Vec<&String>)> = Vec::new();
    for (what, name) in closures.chain(set).chain(zips) {
        match alike.iter_mut().find(|(known, ..)| *known == what) {
            Some((_, count, names)) => {
                *count += 1;
                names.extend(name);
            }
            None => alike.push((what, 1, name.into_iter().collect())),
        }
    }
    let told = alike
        .into_iter()
        .map(|(what, count, names)| match &names[..] {
            [] => format!("{count} x {what}"),
            names => {
                let names: Vec<&str> = names.iter().map(|name| name.as_str()).collect();
                format!("{}: {count} x {what}", names.join(" + "))
            }
        });
    told.collect()
}

/// How a knit is sewn whose seams have to stretch with it.
fn stretchy(design: &Design) -> Vec<String> {
    /// The seams of a stiffer knit, such as a plush, hold without.
    const STRETCHES: f64 = 0.25;
    let is_used = |name: &String| design.pieces.values().any(|p| p.material == *name);
    let knits = design.materials.iter().filter(|(name, m)| {
        let stretch = m.stretch.map_or(0.0, |s| s.warp.max(s.weft));
        m.construction == Construction::Knit && stretch >= STRETCHES && is_used(name)
    });
    let told = knits.map(|(name, _)| {
        format!(
            "{name}: sew it with a stretch stitch, such as a narrow zigzag, and a ballpoint needle"
        )
    });
    told.collect()
}

/// How the pieces of each fabric with an up lie on it.
fn one_way(design: &Design, patterns: &[Pattern]) -> Vec<String> {
    let with_up = || patterns.iter().filter(|p| p.has_up);
    let cuts = with_up().flat_map(|p| p.cuts.iter().map(|cut| (cut, p.instead.is_none())));
    // Each fabric, and whether a pattern with an arrow is printed for it.
    let mut fabrics: BTreeMap<&str, bool> = BTreeMap::new();
    let has_up = |cut: &Cut| {
        design
            .materials
            .get(&cut.material)
            .is_some_and(|m| m.one_way)
    };
    for (cut, is_printed) in cuts.filter(|(cut, _)| has_up(cut)) {
        *fabrics.entry(&cut.material).or_default() |= is_printed;
    }
    let told = fabrics.into_iter().map(|(material, is_printed)| {
        let arrow = if is_printed {
            ". The arrow on a pattern points to its top"
        } else {
            ""
        };
        format!("{material}: lay all pieces with their tops the same way{arrow}")
    });
    told.collect()
}

/// By how much the ends of an elastic lie on each other, when it is threaded through a hem and nothing else holds
/// them.
fn lap(design: &Design, trim: &str) -> Option<f64> {
    let Made::Bought {
        kind: BoughtKind::Elastic,
        ..
    } = &design.trims[trim].made
    else {
        return None;
    };
    let caught = design.seams.values().flat_map(|s| &s.caught);
    let is_caught = caught.map(|c| &c.trim).any(|name| name == trim);
    let is_threaded = design.steps.iter().any(
        |step| matches!(&step.operation, Operation::Thread { trim: name, .. } if name == trim),
    );
    let is_attached = design.steps.iter().any(|step| {
        matches!(&step.operation, Operation::Attach { what: Attached::Trim { trim: name, .. }, .. } if name == trim)
    });
    let lap = match design.units {
        Units::Millimeters => 25.0,
        Units::Inches => 25.4,
    };
    (is_threaded && !is_caught && !is_attached).then_some(lap)
}

/// What is cut out of the pieces of a measured rectangle, and where they are notched.
fn measured(pattern: &Pattern, cut: &Cut) -> Vec<String> {
    let cut_out = alike(cut, |piece| Some(&pattern.measured.get(piece)?.cut_out));
    let notches = alike(cut, |piece| Some(&pattern.measured.get(piece)?.notches));
    let told = [("Cut out", cut_out), ("Notches", notches)].into_iter();
    let told = told.filter(|(_, text)| !text.is_empty());
    told.map(|(what, text)| format!(". {what}, seen from the right side: {text}"))
        .collect()
}

/// A text for each piece, once for those that are alike.
fn alike<'a>(cut: &'a Cut, text: impl Fn(&'a String) -> Option<&'a String>) -> String {
    let mut found: Vec<(&String, Vec<&String>)> = Vec::new();
    for piece in &cut.pieces {
        let Some(text) = text(piece).filter(|t| !t.is_empty()) else {
            continue;
        };
        match found.iter_mut().find(|(known, _)| *known == text) {
            Some((_, pieces)) => pieces.push(piece),
            None => found.push((text, vec![piece])),
        }
    }
    let told = found.iter().map(|(text, pieces)| {
        if pieces.len() == cut.pieces.len() {
            return (*text).clone();
        }
        format!("on {}, {text}", few(pieces, 4, ", "))
    });
    told.collect::<Vec<_>>().join("; ")
}

/// The binding for each bound seam, and for the edges that are finished with it.
fn bindings(design: &Design) -> Vec<String> {
    /// Miters at the corners, and ends that lie over each other.
    const MORE_MM: f64 = 150.0;
    let seams = design
        .seams
        .iter()
        .filter(|(_, s)| s.kind == SeamKind::Bound);
    let seams = seams.map(|(name, seam)| (format!("seam \"{name}\""), length_mm(design, seam)));
    let works = design.steps.iter().filter_map(|step| {
        let Operation::Finish { edges } = &step.operation else {
            return None;
        };
        let is_bound =
            |e: &&EdgeName| design.pieces[&e.piece].finishes.get(&e.edge) == Some(&Finish::Bound);
        let bound: Vec<EdgeName> = edges.iter().filter(is_bound).cloned().collect();
        let length = |e: &EdgeName| {
            let panel = design.panel_of(&e.piece)?;
            Some(EdgeShape::new(panel, panel.edges.get(&e.edge)?)?.length_mm)
        };
        let long = bound.iter().filter_map(length).sum();
        (!bound.is_empty()).then(|| (runs(design, &whole(&bound)), long))
    });
    let told = seams.chain(works).map(|(what, long): (String, f64)| {
        format!(
            "binding for {what}: {}, {} of it for corners and ends",
            design.units.tell(long + MORE_MM),
            design.units.tell(MORE_MM)
        )
    });
    told.collect()
}

/// How the strip of a strap becomes the strap.
fn make_strap(units: Units, trim: &Trim) -> String {
    let (width, Made::Fabric { fold, closed, .. }) = (units.tell_exact(trim.width_mm), &trim.made)
    else {
        return String::new();
    };
    let has_closed = closed.contains(&true);
    match fold {
        StripFold::None => String::new(),
        StripFold::InFour => {
            let ends = if has_closed {
                "Turn each closed end in, press"
            } else {
                "Press"
            };
            format!(
                "{ends} both long edges to the middle, fold it in half to {width}, and stitch both long sides"
            )
        }
        StripFold::Tube => {
            let ends = if has_closed {
                " and each closed end"
            } else {
                ""
            };
            format!(
                "Fold it in half along its length, right sides together, sew the long side{ends}, and turn it. It is {width} wide then"
            )
        }
    }
}

/// How to do a step, or a few that are alike.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instruction {
    /// The steps that it is for, by their places in [`Design::steps`].
    pub steps: std::ops::Range<usize>,
    pub text: String,
}

impl Instruction {
    /// "7", or "1 to 15", counted from 1.
    #[must_use]
    pub fn number(&self) -> String {
        match self.steps.len() {
            0 | 1 => (self.steps.start + 1).to_string(),
            _ => format!("{} to {}", self.steps.start + 1, self.steps.end),
        }
    }
}

/// The work in words. Pieces that are sewn to each other in a row, such as those of a patchwork, are one
/// instruction.
#[must_use]
pub fn instructions(design: &Design) -> Vec<Instruction> {
    let words = Words {
        design,
        letters: seam_letters(design),
    };
    let mut work = Work::new(design);
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(step) = design.steps.get(at) {
        let row = row_from(design, at);
        let pleats = words.pleats_from(at);
        let count = row.len().max(pleats.len()).max(1);
        let text = if !pleats.is_empty() {
            sentence(&words.pleats(&pleats))
        } else if row.is_empty() {
            let parts = [Some(words.step(&work, at)), step.note.clone()];
            let parts = parts.into_iter().flatten().filter(|t| !t.is_empty());
            parts.map(|t| sentence(&t)).collect::<Vec<_>>().join(" ")
        } else {
            sentence(&words.row(&row))
        };
        for step in &design.steps[at..at + count] {
            work.apply(step);
        }
        out.push(Instruction {
            steps: at..at + count,
            text,
        });
        at += count;
    }
    out
}

/// A seam of a row: its name, and the edge of one piece that is sewn to an edge of the next one.
type Link<'a> = (&'a str, [&'a EdgeRun; 2]);

/// Fewer steps than this are told one by one.
const LEAST_ALIKE: usize = 3;

/// The seams from a step on that sew pieces to each other in a row, all in the same way. Empty when there are too
/// few to be told together.
fn row_from(design: &Design, start: usize) -> Vec<Link<'_>> {
    let link = |step: &Step| -> Option<Link> {
        let Operation::Sew { seam } = &step.operation else {
            return None;
        };
        let (name, seam) = design.seams.get_key_value(seam)?;
        let [low, high] = &seam.layers[..] else {
            return None;
        };
        let ([one], [other]) = (&low.runs[..], &high.runs[..]) else {
            return None;
        };
        let is_simple = design.zippers.is_empty()
            && seam.kind == SeamKind::Plain
            && seam.opening.is_none()
            && seam.caught.is_empty()
            && seam.zip.is_none()
            && [low.face, high.face] == [Face::Up, Face::Down]
            && (high.ease_ratio - 1.0).abs() < 1e-6
            && one.is_whole()
            && other.is_whole()
            && step.note.is_none()
            && clips(design, seam).is_empty();
        is_simple.then_some((name.as_str(), [one, other]))
    };
    let width = |link: &Link| design.seams[link.0].layers[0].allowance_mm;
    let mut row: Vec<Link> = Vec::new();
    for step in &design.steps[start..] {
        let Some(next) = link(step) else { break };
        if let Some(last) = row.last() {
            let [_, before] = last.1;
            let is_alike = [0, 1].iter().all(|i| last.1[*i].edge == next.1[*i].edge)
                && (width(last) - width(&next)).abs() < 1e-6;
            let is_new = row.iter().all(|l| l.1[0].piece != next.1[1].piece);
            if before.piece != next.1[0].piece || !is_alike || !is_new {
                break;
            }
        }
        row.push(next);
    }
    if row.len() < LEAST_ALIKE {
        Vec::new()
    } else {
        row
    }
}

fn sentence(text: &str) -> String {
    let text = text.trim_end_matches('.');
    let end = if text.ends_with(['!', '?', '\u{3002}']) {
        ""
    } else {
        "."
    };
    // A name of the design stays as it is written there.
    let start = text.split(' ').next().unwrap_or_default();
    if start.contains(['_', '.']) && !start.ends_with('.') {
        return format!("{text}{end}");
    }
    let mut letters = text.chars();
    let first: String = letters
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .collect();
    format!("{first}{}{end}", letters.as_str())
}

struct Words<'a> {
    design: &'a Design,
    letters: BTreeMap<String, String>,
}

impl<'a> Words<'a> {
    fn seam(&self, name: &str) -> String {
        format!("{} ({name})", self.letters[name])
    }

    /// Pieces in a row, each sewn to the next one.
    fn row(&self, row: &[Link]) -> String {
        let (first, last) = (&row[0], &row[row.len() - 1]);
        let [one, other] = first.1;
        let pieces = std::iter::once(one).chain(row.iter().map(|link| link.1[1]));
        let pieces: Vec<&str> = pieces.map(|run| run.piece.as_str()).collect();
        let edge = |run: &EdgeRun| edge_name(self.design, run).split_off(run.piece.len() + 1);
        let width = self.design.seams[first.0].layers[0].allowance_mm;
        let allowance = self.design.units.tell_exact(width);
        format!(
            "sew {} to {} ({} to {}): {} in a row. The {} edge of each goes to the {} edge of the next, right sides together, {allowance} allowance",
            self.letters[first.0],
            self.letters[last.0],
            first.0,
            last.0,
            pieces.join(", "),
            edge(one),
            edge(other),
        )
    }

    fn edges(&self, edges: &[EdgeName]) -> String {
        runs(self.design, &whole(edges))
    }

    fn attach(&self, operation: &Operation, what: &Attached, piece: &str, mark: &str) -> String {
        match what {
            Attached::Trim { trim, end } if strap_on_line(self.design, operation).is_some() => {
                let part = end.map_or(trim.clone(), |end| {
                    format!("{trim} from its {} on", end.edge())
                });
                format!("stitch {part} onto {piece} along \"{mark}\", close to both edges")
            }
            Attached::Trim { trim, end: None } => {
                format!("stitch {trim} onto {piece} at \"{mark}\", close to its edges")
            }
            Attached::Trim {
                trim,
                end: Some(end),
            } => {
                let end = end.edge();
                format!("stitch {trim}.{end} onto {piece} at \"{mark}\", with a box and a cross")
            }
            Attached::Hardware { what } => format!("set a {what} on {piece} at \"{mark}\""),
            Attached::Form { piece: form, .. } => {
                format!(
                    "sew {form} onto {piece} at \"{mark}\" by hand, with its open edges turned under"
                )
            }
        }
    }

    fn smock(&self, piece: &str, count: usize, flat: &[f64; 2], finished: &[f64; 2]) -> String {
        let units = self.design.units;
        let size = |[wide, high]: &[f64; 2]| {
            format!(
                "{} x {} {}",
                units.about(*wide),
                units.about(*high),
                units.name()
            )
        };
        format!(
            "smock {piece} from its wrong side: draw the points of each of the {count} lines together with a few small stitches, and knot the thread. The part of {} is at most {} then",
            size(flat),
            size(finished)
        )
    }

    /// How a closure is put on, by both halves or by one.
    fn set(&self, name: &str, half: Option<usize>) -> String {
        let closure = &self.design.closures[name];
        let halves = closure.names();
        // A tape is sewn to one side of the fabric. Two pieces that are sewn to each other meet with their wrong sides once
        // they are turned, and with their right sides in a lining, so there it is left open.
        let is_seam_of_both = |seam: &Seam| {
            let has = |half: &Half| {
                let mut runs = seam.layers.iter().flat_map(|l| &l.runs);
                runs.any(|run| run.piece == half.piece)
            };
            closure.halves.iter().all(has)
        };
        let are_joined = self.design.seams.values().any(is_seam_of_both);
        let lying = closure.meet.as_ref().filter(|_| closure.size_mm.is_some());
        let sides = match lying.map(|meet| meet.lying) {
            Some(Lying::Lapped { .. }) => ["the wrong side of ", "the right side of "],
            Some(Lying::Facing { .. }) if !are_joined => ["the right side of "; 2],
            _ => [""; 2],
        };
        let at = |i: usize| {
            let piece = &closure.halves[i].piece;
            format!("{} on {}{piece}", halves[i], sides[i])
        };
        let both = match half {
            Some(half) => at(half),
            None => format!("{}, and {}", at(0), at(1)),
        };
        let place = if closure.size_mm.is_some() {
            "in its outline"
        } else {
            "at its mark"
        };
        let each = if half.is_none() { "each " } else { "" };
        format!(
            "put on the {} \"{name}\": {both}, {each}{place}",
            closure.what
        )
    }

    /// Before the work is turned, what would lie in a lump in its corners is cut off.
    fn turn(&self, work: &Work, through: &Target, index: usize) -> String {
        let place = self.target(through);
        let left = match self.design.units {
            Units::Millimeters => "3 mm",
            Units::Inches => "1/8 in",
        };
        let mut said = Vec::new();
        if let Target::Seam { seam } = through {
            let is_zip = |step: &Step| matches!(&step.operation, Operation::Zip { seam: at, .. } if at == seam);
            if self.design.steps[..index].iter().any(is_zip) {
                said.push(format!("open the zip in {}", self.seam(seam)));
            }
        }
        let found = points(self.design, &work.turned_through(through));
        let corners = match found.outer {
            0 => None,
            1 => Some("the outer corner".to_owned()),
            count => Some(format!("the {count} outer corners")),
        };
        said.extend(corners.map(|corners| {
            format!("cut the allowances off at a slant at {corners}, {left} from the stitching")
        }));
        if !found.inner.is_empty() {
            /// More pairs of seams than that are not named.
            const MOST: usize = 3;
            let between = if found.inner.len() > MOST {
                "the inner corners between two seams".to_owned()
            } else {
                let pairs = found.inner.iter().map(|[a, b]| {
                    format!(
                        "the inner corner between {} and {}",
                        self.letters[*a], self.letters[*b]
                    )
                });
                listed(pairs.collect())
            };
            said.push(format!(
                "clip the allowances almost to the stitching at {between}"
            ));
        }
        said.push(format!("turn the work right side out through {place}"));
        said.iter()
            .map(|s| sentence(s))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Lines of stitching, through what lies there by now.
    fn stitch(&self, work: &Work, piece: &str, along: &[Stitching]) -> String {
        let own = work.joined_to(piece);
        let is_layered = work
            .layered
            .iter()
            .any(|l| l.iter().any(|p| own.contains(p)))
            || is_held_flat(work, piece)
            || lies_double(work, piece);
        let steps = self.design.steps.iter();
        let mut onto = steps.filter_map(|step| match &step.operation {
            Operation::SewOn {
                piece: patch, onto, ..
            } if patch == piece => Some(onto),
            _ => None,
        });
        let onto = onto.next().filter(|_| work.patches.contains(piece));
        let through = match onto {
            Some(onto) => format!("{piece} and {onto}"),
            None if is_layered => format!("all layers at {piece}"),
            None => piece.to_owned(),
        };
        let lines = self.lines(piece, along).into_iter();
        let (rounds, open): (Vec<_>, Vec<_>) = lines.partition(|(_, is_round)| *is_round);
        let rows = along.iter().filter_map(|one| match one {
            Stitching::Rows {
                apart_mm,
                angle_deg,
            } => {
                let way = match angle_deg.rem_euclid(180.0) {
                    a if a.min(180.0 - a) < 0.05 => "across the grain".to_owned(),
                    a if (a - 90.0).abs() < 0.05 => "along the grain".to_owned(),
                    a if a < 90.0 => format!("rising to the right at {a:.0} degrees"),
                    a => format!("rising to the left at {:.0} degrees", 180.0 - a),
                };
                Some(format!(
                    "{} apart, {way}",
                    self.design.units.tell_exact(*apart_mm)
                ))
            }
            Stitching::Mark(_) => None,
        });
        let rows: Vec<String> = rows.collect();
        let mut said = Vec::new();
        for (lines, how) in [
            (open, "back and forth at the ends"),
            (rounds, "a few stitches over the start of each round"),
        ] {
            if lines.is_empty() {
                continue;
            }
            let each = if lines.len() == 1 { "line" } else { "lines" };
            let names = lines.into_iter().map(|(name, _)| name).collect();
            said.push(format!(
                "stitch through {through} along the {each} {}, and {how}",
                listed(names)
            ));
        }
        if !rows.is_empty() {
            said.push(format!(
                "quilt through {through} in rows {}, from the middle outward",
                rows.join(", and in rows ")
            ));
        }
        said.join(". Then ")
    }

    /// The marks that are stitched along, those that run on from each other as one line, and whether that ends where it
    /// starts.
    fn lines(&self, piece: &str, along: &[Stitching]) -> Vec<(String, bool)> {
        const SAME_MM: f64 = 0.1;
        let marks = along.iter().filter_map(|one| match one {
            Stitching::Mark(name) => Some(name),
            Stitching::Rows { .. } => None,
        });
        let panel = self.design.panel_of(piece);
        let ends = |name: &String| {
            let line = panel?.marks.get(name)?;
            Some([*line.first()?, *line.last()?])
        };
        let mut left: Vec<(String, [Point; 2])> = marks
            .filter_map(|name| Some((format!("\"{name}\""), ends(name)?)))
            .collect();
        let mut out = Vec::new();
        while !left.is_empty() {
            let (mut told, [mut start, mut end]) = left.remove(0);
            let is_same = |a: Point, b: Point| a.distance(b) <= SAME_MM;
            while !is_same(start, end) {
                let meets = |(_, [a, b]): &(String, [Point; 2])| {
                    [start, end]
                        .iter()
                        .any(|at| is_same(*a, *at) || is_same(*b, *at))
                };
                let Some(next) = left.iter().position(meets) else {
                    break;
                };
                let (name, [a, b]) = left.remove(next);
                told = format!("{told} + {name}");
                match () {
                    () if is_same(a, end) => end = b,
                    () if is_same(b, end) => end = a,
                    () if is_same(a, start) => start = b,
                    () => start = a,
                }
            }
            out.push((told, is_same(start, end)));
        }
        out
    }

    fn target(&self, on: &Target) -> String {
        match on {
            Target::Seam { seam } => self.seam(seam),
            Target::Edges { edges } => self.edges(edges),
            Target::Piece { piece } => piece.clone(),
            Target::Zip { zipper } => zipper.clone(),
        }
    }

    fn step(&self, work: &Work, index: usize) -> String {
        let operation = &self.design.steps[index].operation;
        match operation {
            Operation::Sew { seam } => {
                let zip = self.zip_to_open(work, seam, index);
                let zip = zip.map(|zip| sentence(&format!("open {zip} halfway")) + " ");
                zip.unwrap_or_default() + &self.sew(work, seam)
            }
            Operation::Close { seam } => format!("sew the opening of {} shut", self.seam(seam)),
            Operation::Turn { through } => self.turn(work, through, index),
            Operation::Finish { edges } => self.finish(edges),
            Operation::Press { target } => format!("press {}", self.target(target)),
            Operation::Topstitch { target } => format!("topstitch {}", self.target(target)),
            Operation::Attach { what, piece, mark } => self.attach(operation, what, piece, mark),
            Operation::SewOn {
                piece, onto, edges, ..
            } => format!(
                "lay {piece} on {onto} at its lines, right side up, and stitch {} close to the edge",
                self.edges(edges)
            ),
            Operation::Set { closure, half } => self.set(closure, *half),
            Operation::Smock(Smocking {
                piece,
                lines,
                flat_mm,
                finished_mm,
            }) => self.smock(piece, lines.len(), flat_mm, finished_mm),
            Operation::Stitch { piece, along } => self.stitch(work, piece, along),
            Operation::Stack { .. } => {
                let layers = stack_layers(self.design, index);
                let own: Vec<&str> = layers.iter().map(|l| l.piece).collect();
                let named = layers.iter().map(|l| {
                    let beside = work.beside(l.piece).into_iter();
                    let mut others = beside.filter(|p| !own.contains(p));
                    let with = others.next().map_or("", |_| " with all that is sewn to it");
                    let side = l.side.filter(|_| !is_filling(self.design, l.piece));
                    format!("{}{with}{}", l.piece, side.map_or("", self::side))
                });
                let laid = named.collect::<Vec<_>>().join(", ");
                let later = &self.design.steps[index + 1..];
                let is_quilted = later.iter().any(|step| {
                    matches!(&step.operation, Operation::Stitch { along, .. }
                        if along.iter().any(|a| matches!(a, Stitching::Rows { .. })))
                });
                let hold = if is_quilted {
                    "Baste"
                } else {
                    "Baste or quilt"
                };
                format!("lay on each other, from the bottom: {laid}. {hold} them")
            }
            Operation::Insert { piece, into } => format!("put {piece} into {into}"),
            Operation::Zip { seam, what } => {
                let gap = opening_mm(self.design, &self.design.seams[seam]);
                format!(
                    "sew the {what} into the opening of {}, which is {} long",
                    self.seam(seam),
                    self.design.units.tell(gap)
                )
            }
            Operation::Thread { trim, through } => {
                let ends = lap(self.design, trim).map_or(String::new(), |lap| {
                    let lap = self.design.units.tell_exact(lap);
                    format!(", lap its ends by {lap}, and sew them together")
                });
                format!(
                    "pull {trim} through the hem of {}{ends}",
                    self.edges(through)
                )
            }
            Operation::Stuff { what, through, .. } => {
                format!("fill the work with {what} through {}", self.target(through))
            }
            Operation::Manual => String::new(),
        }
    }

    /// A zip that this seam is the first one to shut in, in work that is turned later.
    fn zip_to_open(&self, work: &Work, name: &str, index: usize) -> Option<&String> {
        let steps = &self.design.steps;
        let is_turn = |step: &Step| matches!(step.operation, Operation::Turn { .. });
        if !steps[index..].iter().any(is_turn) {
            return None;
        }
        self.design.zippers.keys().find(|zipper| {
            let holds = |seam: &str| {
                let zip = self.design.seams[seam].zip.as_ref();
                zip.is_some_and(|zip| zip.zipper == **zipper)
            };
            let sewn: Vec<&str> = steps[..index].iter().filter_map(sewn_by).collect();
            let sides = sewn.iter().filter(|s| holds(s)).count();
            let Some(last) = sewn.iter().rposition(|s| holds(s)).filter(|_| sides > 1) else {
                return false;
            };
            let held = &self.design.seams[sewn[last]].layers[0].runs[0].piece;
            let body = work.joined_to(held);
            let shuts = |seam: &str| {
                let is_dart = self.design.seams[seam].kind.is_within_piece();
                !is_dart && work.pieces_of(seam).iter().any(|p| body.contains(p))
            };
            shuts(name) && !sewn[last + 1..].iter().any(|s| shuts(s))
        })
    }

    fn sew(&self, work: &Work, name: &str) -> String {
        let units = self.design.units;
        let seam = &self.design.seams[name];
        let titled = self.seam(name);
        match seam.kind {
            SeamKind::Dart => return self.dart(seam, &titled),
            SeamKind::Pleat => return self.pleat(seam, &titled),
            _ => {}
        }
        let is_french = seam.kind == SeamKind::French;
        let how = match seam.kind {
            SeamKind::French => ", as a French seam".into(),
            SeamKind::FlatFelled => ", flat-felled".into(),
            SeamKind::Lapped => {
                let widths = seam.layers.iter().map(|l| l.allowance_mm);
                match widths.take(2).sum::<f64>() {
                    0.0 => ", one lapped over the other".into(),
                    both => format!(", lapped over each other by {}", units.tell_exact(both)),
                }
            }
            SeamKind::Bound => {
                let long = length_mm(self.design, seam);
                format!(", and bind the edge with {} of binding", units.tell(long))
            }
            _ => String::new(),
        };
        let allowance = match seam.layers[0].allowance_mm {
            0.0 => String::new(),
            wide => {
                let both = if is_french { " in all" } else { "" };
                format!(", {} allowance{both}", units.tell_exact(wide))
            }
        };
        // The faces of a French seam are those of its second row.
        let (first, second) = match seam.layers[0].face {
            Face::Up => ("wrong", "right"),
            Face::Down => ("right", "wrong"),
        };
        let together = if is_french { first } else { "right" };
        let mut said = Vec::new();
        if let Some([low, high]) = two_tubes(work, seam) {
            let [low, high] = [low, high].map(|i| &seam.layers[i].runs[0].piece);
            said.push(format!(
                "put {low} and {high} into each other, {together} sides together"
            ));
        }
        if let Some((piece, face)) = folded_band(self.design, seam) {
            let inside = match face {
                Face::Up => "right",
                Face::Down => "wrong",
            };
            said.push(format!(
                "fold {piece} in half along its length, {inside} sides together"
            ));
        }
        said.push(format!(
            "sew {titled}: {}{how}{allowance}",
            self.layers(seam)
        ));
        if is_french {
            let half = units.tell_exact(seam.layers[0].allowance_mm / 2.0);
            said.push(format!(
                "sew it first with {first} sides together, {half} from the edges"
            ));
            said.push(format!(
                "trim the allowance to half, turn {second} sides together, press, and sew it again, {half} from the fold"
            ));
        }
        if seam.kind == SeamKind::FlatFelled {
            let [low, high] = [0, 1].map(|i| self.runs(&seam.layers[i]));
            said.push(format!(
                "trim the allowance of {low} to a little less than half, fold the one of {high} around it, press both flat to the side of {low}, and stitch along the fold"
            ));
        }
        said.extend(fullness::told(self.design, seam, |layer| self.runs(layer)));
        if !seam.caught.is_empty() {
            let ends = seam.caught.iter();
            let ends = ends.map(|c| format!("{}.{}", c.trim, c.end.edge()));
            let ends = ends.collect::<Vec<_>>().join(" and ");
            said.push(format!("catch {ends} between the layers at the notches"));
        }
        if let Some(zip) = &seam.zip {
            let (side, name) = (zip.side.name(), &zip.zipper);
            let long = zip_length_mm(self.design, name);
            said.push(format!(
                "the {side} side of {name}, at least {} long, lies between the first two layers",
                units.tell(long)
            ));
        }
        said.extend(self.zip_ends(seam));
        if seam.opening.is_some() {
            said.push("leave it open between the notches".into());
        }
        said.extend(clips(self.design, seam));
        let said: Vec<String> = said.iter().map(|s| sentence(s)).collect();
        said.join(" ")
    }

    /// The ends of zips that a seam crosses.
    fn zip_ends(&self, seam: &Seam) -> Vec<String> {
        let paths = paths(self.design, seam);
        let ends = paths.iter().flat_map(|path| {
            path.zips.iter().map(|end| {
                let wide = (end.end - end.begin) * path.length_mm;
                format!(
                    "an end of {} lies in this seam, {} wide: stitch over it slowly, with the slider out of the way",
                    end.zipper,
                    self.design.units.tell_exact(wide)
                )
            })
        });
        // Once for a shell and its lining, which end at the same zip.
        let mut told: Vec<String> = Vec::new();
        for end in ends {
            if !told.contains(&end) {
                told.push(end);
            }
        }
        told
    }

    /// The layers of a seam, from the bottom when they do not lie right sides together.
    fn layers(&self, seam: &Seam) -> String {
        if let ([low, high], SeamKind::French) = (&seam.layers[..], seam.kind) {
            return format!("{} to {}", self.runs(low), self.runs(high));
        }
        if let [low, high] = &seam.layers[..]
            && [low.face, high.face] == [Face::Up, Face::Down]
        {
            let (low, high) = (self.runs(low), self.runs(high));
            return format!("{low} to {high}, right sides together");
        }
        let layers = seam.layers.iter();
        let named = layers.map(|l| {
            let is_padding = l.runs.iter().all(|run| is_batting(self.design, &run.piece));
            let side = if is_padding { "" } else { side(l.face) };
            format!("{}{side}", self.runs(l))
        });
        format!("from the bottom {}", named.collect::<Vec<_>>().join(", "))
    }

    fn runs(&self, layer: &Layer) -> String {
        runs(self.design, &layer.runs)
    }

    /// The dart or the pleat that a seam closes, with its panel.
    fn closed_by(&self, seam: &Seam) -> Option<(&Panel, &Dart)> {
        let run = &seam.layers[0].runs[0];
        let panel = self.design.panel_of(&run.piece)?;
        let mut darts = panel.darts.values();
        Some((panel, darts.find(|d| d.legs[0] == run.edge)?))
    }

    /// The pleats from a step on that are folded alike on one piece. Empty when they are too few to be told together.
    fn pleats_from(&self, start: usize) -> Vec<&'a str> {
        let mut out: Vec<(&str, String)> = Vec::new();
        for step in &self.design.steps[start..] {
            let Operation::Sew { seam: name } = &step.operation else {
                break;
            };
            let seam = &self.design.seams[name];
            if seam.kind != SeamKind::Pleat || step.note.is_some() {
                break;
            }
            let how = self.folded(seam) + &seam.layers[0].runs[0].piece;
            if out.first().is_some_and(|(_, first)| *first != how) {
                break;
            }
            out.push((name, how));
        }
        if out.len() < LEAST_ALIKE {
            return Vec::new();
        }
        out.into_iter().map(|(name, _)| name).collect()
    }

    fn pleats(&self, names: &[&str]) -> String {
        let (first, last) = (names[0], names[names.len() - 1]);
        let how = self.folded(&self.design.seams[first]);
        format!(
            "fold pleats {} to {} ({first} to {last}), each along its fold line, lay the fold{how}",
            self.letters[first], self.letters[last],
        )
    }

    fn pleat(&self, seam: &Seam, titled: &str) -> String {
        let how = self.folded(seam);
        format!("fold pleat {titled} along its fold line, lay the fold{how}")
    }

    /// Where the fold of a pleat is laid, and how it is held.
    fn folded(&self, seam: &Seam) -> String {
        let is_mirrored = self.design.pieces[&seam.layers[0].runs[0].piece].mirrored;
        let moved = self.closed_by(seam);
        let is_across = moved.is_some_and(|(_, dart)| {
            let pleat = dart.pleat.as_ref();
            pleat.is_some_and(|p| p.partner.is_some())
        });
        let moved = moved.and_then(|(panel, dart)| pleat_move(panel, dart));
        let moved = moved.map_or(String::new(), |by| {
            let way = match (by.x.abs() > by.y.abs(), by.x > 0.0, by.y > 0.0) {
                (true, is_right, _) if is_right != is_mirrored => "to the right",
                (true, ..) => "to the left",
                (false, _, true) => "up",
                (false, _, false) => "down",
            };
            let far = self.design.units.tell_exact(by.hypot());
            format!(" {far} {way}, seen from the right side,")
        });
        let ends = if is_across { " at both ends" } else { "" };
        format!("{moved} onto its placement line, and baste it in the allowance{ends}")
    }

    fn dart(&self, seam: &Seam, titled: &str) -> String {
        let toward = match self
            .closed_by(seam)
            .and_then(|(panel, dart)| pressed(panel, dart))
        {
            Some(Pressed::Down) => "down",
            Some(Pressed::Left) => "to the left",
            Some(Pressed::Right) => "to the right",
            Some(Pressed::Center) | None => "toward the center",
        };
        format!("sew dart {titled} from the edge to its tip, and press it {toward}")
    }

    /// Edges with one finish together.
    fn finish(&self, edges: &[EdgeName]) -> String {
        let mut kinds: Vec<(String, Vec<EdgeName>)> = Vec::new();
        for edge in edges {
            let how = match self.design.pieces[&edge.piece].finishes.get(&edge.edge) {
                Some(Finish::Hem { depth_mm, folds }) => {
                    let times = if *folds == 1 { "once" } else { "twice" };
                    let wide = self.design.units.tell_exact(*depth_mm);
                    format!("hem, {wide} folded over {times}")
                }
                Some(Finish::Serged { .. }) => "serge".into(),
                Some(Finish::Bound) => "bind".into(),
                _ => continue,
            };
            match kinds.iter_mut().find(|(known, _)| *known == how) {
                Some((_, same)) => same.push(edge.clone()),
                None => kinds.push((how, vec![edge.clone()])),
            }
        }
        let told = kinds
            .iter()
            .map(|(how, edges)| format!("{how}: {}", self.edges(edges)));
        told.collect::<Vec<_>>().join(". ")
    }
}

fn sewn_by(step: &Step) -> Option<&str> {
    match &step.operation {
        Operation::Sew { seam } => Some(seam),
        _ => None,
    }
}

fn whole(edges: &[EdgeName]) -> Vec<EdgeRun> {
    let whole = |e: &EdgeName| EdgeRun::whole(&e.piece, &e.edge);
    edges.iter().map(whole).collect()
}

/// A piece that is folded over the edge of others, such as a neckband: two layers of a seam are its two long sides, across
/// from each other. With it, the face of the lower one.
fn folded_band<'s>(design: &Design, seam: &'s Seam) -> Option<(&'s String, Face)> {
    fn only(layer: &Layer) -> Option<&EdgeRun> {
        match &layer.runs[..] {
            [only] => Some(only),
            _ => None,
        }
    }
    let is_across = |low: &EdgeRun, high: &EdgeRun| {
        let ends = [low, high].map(|run| {
            let panel = design.panel_of(&run.piece)?;
            let points = EdgeShape::new(panel, panel.edges.get(&run.edge)?)?.points;
            Some((points[0], points[points.len() - 1]))
        });
        let [Some((a, b)), Some((c, d))] = ends else {
            return false;
        };
        let (one, other) = (b - a, d - c);
        // Around a piece, the two sides run opposite ways.
        let is_opposite = one.dot(other) < -0.9 * one.hypot() * other.hypot();
        let apart = one.cross(c.midpoint(d) - a).abs() / one.hypot().max(1e-9);
        is_opposite && apart <= one.hypot().min(other.hypot())
    };
    if seam.layers.len() < 3 {
        return None;
    }
    seam.layers.windows(2).find_map(|pair| {
        let (low, high) = (only(&pair[0])?, only(&pair[1])?);
        let is_folded = low.piece == high.piece && pair[0].face != pair[1].face;
        (is_folded && is_across(low, high)).then_some((&low.piece, pair[0].face))
    })
}

/// Edges that follow each other. Most of a piece is told by the edges that are left out.
fn runs(design: &Design, all: &[EdgeRun]) -> String {
    /// As many pieces with the same edge in a seam are told by the first and the last.
    const MANY: usize = 6;
    let of_piece = |runs: &[EdgeRun]| {
        let piece = &runs[0].piece;
        let edges = run_names(design, runs);
        let outline = design.panel_of(piece).map_or(&[][..], |p| &p.outline);
        if edges.len() < 2 || !runs.iter().all(EdgeRun::is_whole) {
            return edges.join(" + ");
        }
        let listed = |names: &[String]| names.join(", ").replace(&format!("{piece}."), "");
        let only = format!("{piece} ({})", listed(&edges));
        // From where the sewn part ends, so that an edge around the first point stays in one.
        let is_out = |edge: &&String| !runs.iter().any(|r| r.edge == **edge);
        let sewn = outline.iter().take_while(is_out).count();
        let out = outline.iter().cycle().skip(sewn).take(outline.len());
        let out: Vec<EdgeRun> = out
            .filter(is_out)
            .map(|edge| EdgeRun::whole(piece, edge))
            .collect();
        if out.is_empty() {
            return format!("{piece} all around");
        }
        let out = run_names(design, &out);
        let but = format!("{piece} (all but {})", listed(&out));
        if out.len() == 1 || but.len() < only.len() {
            but
        } else {
            only
        }
    };
    let of_pieces = |runs: &[EdgeRun]| {
        let pieces = runs.chunk_by(|a, b| a.piece == b.piece);
        pieces.map(of_piece).collect::<Vec<_>>()
    };
    let is_alike = |a: &EdgeRun, b: &EdgeRun| {
        a.edge == b.edge && a.piece != b.piece && a.is_whole() && b.is_whole()
    };
    let mut out = Vec::new();
    // What stands before the next long row.
    let (mut begin, mut at) = (0, 0);
    for row in all.chunk_by(is_alike) {
        if let [first, .., last] = row
            && row.len() >= MANY
        {
            out.extend(of_pieces(&all[begin..at]));
            let edge = edge_name(design, first).split_off(first.piece.len() + 1);
            let (count, first, last) = (row.len(), &first.piece, &last.piece);
            out.push(format!(
                "the {edge} edges of {count} pieces from {first} to {last}"
            ));
            begin = at + count;
        }
        at += row.len();
    }
    out.extend(of_pieces(&all[begin..]));
    out.join(" + ")
}

fn side(face: Face) -> &'static str {
    match face {
        Face::Up => " (right side up)",
        Face::Down => " (right side down)",
    }
}

fn length_mm(design: &Design, seam: &Seam) -> f64 {
    layer_lengths(design, seam)
        .first()
        .map_or(0.0, |l| l.first_mm)
}

/// The pieces that a step works on, each with the lines that it is worked along, as the pieces are drawn.
/// Empty for a step that no line shows.
#[must_use]
pub fn worked_lines(design: &Design, step: &Operation) -> Vec<(String, Vec<Vec<Point>>)> {
    let seam = |name: &String| &design.seams[name];
    let all = |name: &String| lines_between(design, seam(name), (0.0, 1.0));
    let open = |name: &String| match seam(name).opening {
        Some(open) => lines_between(design, seam(name), open),
        None => all(name),
    };
    let sewn = |name: &String| {
        let (from, to) = seam(name).opening.unwrap_or((1.0, 1.0));
        let parts = [(0.0, from), (to, 1.0)].into_iter();
        parts
            .flat_map(|part| lines_between(design, seam(name), part))
            .collect()
    };
    let edges = |edges: &'_ [EdgeName]| -> Vec<(&str, Vec<Point>)> {
        let shape = |e: &EdgeName| {
            let (piece, panel) = design.pieces.get_key_value(&e.piece)?;
            let panel = &design.panels[&panel.panel];
            let shape = EdgeShape::new(panel, panel.edges.get(&e.edge)?)?;
            Some((piece.as_str(), shape.points))
        };
        edges.iter().filter_map(shape).collect()
    };
    let lines: Vec<(&str, Vec<Point>)> = match step {
        Operation::Sew { seam } => sewn(seam),
        Operation::Close { seam }
        | Operation::Zip { seam, .. }
        | Operation::Turn {
            through: Target::Seam { seam },
        }
        | Operation::Stuff {
            through: Target::Seam { seam },
            ..
        } => open(seam),
        Operation::Press {
            target: Target::Seam { seam },
        }
        | Operation::Topstitch {
            target: Target::Seam { seam },
        } => all(seam),
        Operation::Turn {
            through: Target::Zip { zipper },
        }
        | Operation::Stuff {
            through: Target::Zip { zipper },
            ..
        } => holding(design, zipper).flat_map(all).collect(),
        Operation::Finish { edges: on }
        | Operation::Thread { through: on, .. }
        | Operation::Turn {
            through: Target::Edges { edges: on },
        }
        | Operation::Stuff {
            through: Target::Edges { edges: on },
            ..
        }
        | Operation::Press {
            target: Target::Edges { edges: on },
        }
        | Operation::Topstitch {
            target: Target::Edges { edges: on },
        } => edges(on),
        Operation::SewOn { piece, onto, .. } => {
            let laid = patches(design, onto).into_iter();
            let own = laid.filter(|(name, _)| name == piece);
            own.map(|(_, line)| (onto.as_str(), line)).collect()
        }
        Operation::Attach { piece, mark, .. } => {
            let mark = design.panel_of(piece).and_then(|p| p.marks.get(mark));
            let mark = mark.into_iter().cloned();
            mark.map(|line| (piece.as_str(), line)).collect()
        }
        Operation::Smock(Smocking { piece, lines, .. }) => {
            let lines = lines.iter().cloned();
            lines.map(|line| (piece.as_str(), line)).collect()
        }
        Operation::Set { closure, half } => {
            let halves = design.closures[closure].halves.iter().enumerate();
            let set = halves.filter(|(i, _)| half.is_none_or(|half| half == *i));
            set.map(|(i, one)| (one.piece.as_str(), fastened::outline(design, closure, i)))
                .collect()
        }
        Operation::Stitch { .. } => {
            let mut steps = design.steps.iter();
            let index = steps.position(|one| std::ptr::eq(&raw const one.operation, step));
            index.map_or_default(|index| stitched::of_step(design, index))
        }
        _ => Vec::new(),
    };
    let mut out: Vec<(String, Vec<Vec<Point>>)> = Vec::new();
    for (piece, line) in lines {
        match out.iter_mut().find(|(known, _)| known == piece) {
            Some((_, lines)) => lines.push(line),
            None => out.push((piece.to_owned(), vec![line])),
        }
    }
    out
}
