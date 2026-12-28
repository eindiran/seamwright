//! The design in words: what to cut, and how to sew it. Edges are named as in the design file.

use std::collections::BTreeMap;

use kurbo::Point;

use crate::geometry::mouth::{Pressed, pressed};
use crate::geometry::outline::{EdgeShape, rounded};
use crate::geometry::path::{edge_names, layer_lengths, run_names};
use crate::geometry::trim::{caught_allowance, strap_on_line, zip_length_mm};
use crate::pattern::{patches, patterns, seam_letters};
use crate::work::Work;
use crate::work::nest::two_tubes;
use crate::work::stack::stack_layers;
use crate::{
    Attached, BoughtKind, Design, EdgeName, EdgeRun, Face, Finish, Layer, Made, Operation, Seam,
    SeamKind, StripFold, Target, Trim,
};

/// What to cut from each fabric, and how straps are made of their strips.
#[must_use]
pub fn cut_list(design: &Design) -> Vec<String> {
    let mut out = Vec::new();
    for pattern in patterns(design) {
        let (wide, high) = pattern.size_mm();
        for cut in &pattern.cuts {
            let count = cut.pieces.len() + cut.turned.len();
            let turned = match cut.turned.len() {
                0 => String::new(),
                all if all == count => ", with the pattern turned over".into(),
                _ => format!(
                    ", {} with the pattern turned over",
                    cut.turned.join(" and ")
                ),
            };
            let strap = cut.pieces.first().and_then(|piece| design.trims.get(piece));
            let strap = strap.map_or(String::new(), |trim| format!(". {}", make_strap(trim)));
            out.push(format!(
                "{}: {count} of {}, {wide:.0} x {high:.0} mm{turned}{strap}",
                cut.name, cut.material
            ));
        }
    }
    for (name, trim) in &design.trims {
        let Made::Bought { what, .. } = &trim.made else {
            continue;
        };
        let caught = design.seams.values().flat_map(|seam| {
            let ends = seam.caught.iter().filter(|c| c.trim == *name);
            ends.map(|_| caught_allowance(seam))
        });
        let long = trim.length_mm + caught.sum::<f64>();
        out.push(format!(
            "{name}: {long:.0} mm of {what}, {} mm wide",
            rounded(trim.width_mm)
        ));
    }
    for name in design.zippers.keys() {
        let long = zip_length_mm(design, name);
        out.push(format!("{name}: a zip, {long:.0} mm long"));
    }
    out
}

/// How the strip of a strap becomes the strap.
fn make_strap(trim: &Trim) -> String {
    let (width_mm, Made::Fabric { fold, closed, .. }) = (rounded(trim.width_mm), &trim.made) else {
        return String::new();
    };
    let has_closed = closed.contains(&true);
    match fold {
        StripFold::InFour => {
            let ends = if has_closed {
                "Turn each closed end in, press"
            } else {
                "Press"
            };
            format!(
                "{ends} both long edges to the middle, fold it in half to {width_mm} mm, and stitch both long sides"
            )
        }
        StripFold::Tube => {
            let ends = if has_closed {
                " and each closed end"
            } else {
                ""
            };
            format!(
                "Fold it in half along its length, right sides together, sew the long side{ends}, and turn it. It is {width_mm} mm wide then"
            )
        }
    }
}

/// One text for each step.
#[must_use]
pub fn instructions(design: &Design) -> Vec<String> {
    let words = Words {
        design,
        letters: seam_letters(design),
    };
    let mut work = Work::new(design);
    let mut out = Vec::new();
    for (i, step) in design.steps.iter().enumerate() {
        let text = words.step(&work, i);
        work.apply(step);
        let parts = [Some(text), step.note.clone()].into_iter().flatten();
        let sentences = parts.filter(|t| !t.is_empty()).map(|t| sentence(&t));
        out.push(sentences.collect::<Vec<_>>().join(" "));
    }
    out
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

impl Words<'_> {
    fn seam(&self, name: &str) -> String {
        format!("{} ({name})", self.letters[name])
    }

    fn edges(&self, edges: &[EdgeName]) -> String {
        edge_names(self.design, edges).join(" + ")
    }

    fn target(&self, on: &Target) -> String {
        match on {
            Target::Seam { seam } => self.seam(seam),
            Target::Edges { edges } => self.edges(edges),
            Target::Piece { piece } => piece.clone(),
        }
    }

    fn step(&self, work: &Work, index: usize) -> String {
        let operation = &self.design.steps[index].operation;
        match operation {
            Operation::Sew { seam } => self.sew(work, seam),
            Operation::Close { seam } => format!("sew the opening of {} shut", self.seam(seam)),
            Operation::Turn { through } => {
                format!(
                    "turn the work right side out through {}",
                    self.target(through)
                )
            }
            Operation::Finish { edges } => self.finish(edges),
            Operation::Press { target } => format!("press {}", self.target(target)),
            Operation::Topstitch { target } => format!("topstitch {}", self.target(target)),
            Operation::Attach { what, piece, mark } => match what {
                Attached::Trim { trim, .. } if strap_on_line(self.design, operation).is_some() => {
                    format!("stitch {trim} onto {piece} along \"{mark}\", close to both edges")
                }
                Attached::Trim { trim, end: None } => {
                    format!("stitch {trim} onto {piece} at \"{mark}\", close to its edges")
                }
                Attached::Trim {
                    trim,
                    end: Some(end),
                } => {
                    let end = end.edge();
                    format!(
                        "stitch {trim}.{end} onto {piece} at \"{mark}\", with a box and a cross"
                    )
                }
                Attached::Form { piece: form, .. } => {
                    format!(
                        "sew {form} onto {piece} at \"{mark}\" by hand, with its open edges turned under"
                    )
                }
            },
            Operation::SewOn {
                piece, onto, edges, ..
            } => format!(
                "lay {piece} on {onto} at its lines, right side up, and stitch {} close to the edge",
                self.edges(edges)
            ),
            Operation::Stack { .. } => {
                let layers = stack_layers(self.design, index).into_iter();
                let named = layers.map(|l| format!("{}{}", l.piece, l.side.map_or("", side)));
                format!(
                    "lay on each other, from the bottom: {}. Baste or quilt them",
                    named.collect::<Vec<_>>().join(", ")
                )
            }
            Operation::Insert { piece, into } => format!("put {piece} into {into}"),
            Operation::Zip { seam, what } => {
                let of = &self.design.seams[seam];
                let (from, to) = of.opening.unwrap_or_default();
                let gap = (to - from) * length_mm(self.design, of);
                format!(
                    "sew the {what} into the opening of {}, which is {gap:.0} mm long",
                    self.seam(seam)
                )
            }
            Operation::Thread { trim, through } => {
                let seams = self.design.seams.values();
                let is_held = seams.flat_map(|s| &s.caught).any(|c| c.trim == *trim);
                let made = &self.design.trims[trim].made;
                let is_elastic = matches!(
                    made,
                    Made::Bought {
                        kind: BoughtKind::Elastic,
                        ..
                    }
                );
                let ends = if is_elastic && !is_held {
                    ", and sew its ends together"
                } else {
                    ""
                };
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

    fn sew(&self, work: &Work, name: &str) -> String {
        let seam = &self.design.seams[name];
        let titled = self.seam(name);
        match seam.kind {
            SeamKind::Dart => return self.dart(seam, &titled),
            SeamKind::Pleat => {
                return format!(
                    "fold pleat {titled} along its line, and baste it in the allowance"
                );
            }
            _ => {}
        }
        let how = match seam.kind {
            SeamKind::French => ", as a French seam".into(),
            SeamKind::FlatFelled => ", flat-felled".into(),
            SeamKind::Lapped => ", one lapped over the other".into(),
            SeamKind::Bound => {
                let long = length_mm(self.design, seam);
                format!(", and bind the edge with {long:.0} mm of binding")
            }
            _ => String::new(),
        };
        let allowance = match seam.layers[0].allowance_mm {
            0.0 => String::new(),
            wide => format!(", {} mm allowance", rounded(wide)),
        };
        let mut said = Vec::new();
        if let Some([low, high]) = two_tubes(work, seam) {
            let [low, high] = [low, high].map(|i| &seam.layers[i].runs[0].piece);
            said.push(format!(
                "put {low} and {high} into each other, right sides together"
            ));
        }
        said.push(format!(
            "sew {titled}: {}{how}{allowance}",
            self.layers(seam)
        ));
        for layer in &seam.layers {
            let percent = 100.0 * (layer.ease_ratio - 1.0);
            if percent.abs() > 1e-4 {
                let edges = self.runs(layer);
                said.push(format!(
                    "{edges} is {percent:.0} percent longer: ease it in"
                ));
            }
        }
        if !seam.caught.is_empty() {
            let ends = seam.caught.iter();
            let ends = ends.map(|c| format!("{}.{}", c.trim, c.end.edge()));
            let ends = ends.collect::<Vec<_>>().join(" and ");
            said.push(format!("catch {ends} between the layers at the marks"));
        }
        if let Some(zip) = &seam.zip {
            let (side, name) = (zip.side.name(), &zip.zipper);
            let long = zip_length_mm(self.design, name);
            said.push(format!(
                "the {side} side of {name}, at least {long:.0} mm long, lies between the first two layers"
            ));
        }
        if seam.opening.is_some() {
            said.push("leave it open between the notches".into());
        }
        let said: Vec<String> = said.iter().map(|s| sentence(s)).collect();
        said.join(" ")
    }

    /// The layers of a seam, from the bottom when they do not lie right sides together.
    fn layers(&self, seam: &Seam) -> String {
        if let [low, high] = &seam.layers[..]
            && [low.face, high.face] == [Face::Up, Face::Down]
        {
            let (low, high) = (self.runs(low), self.runs(high));
            return format!("{low} to {high}, right sides together");
        }
        let layers = seam.layers.iter();
        let named = layers.map(|l| format!("{}{}", self.runs(l), side(l.face)));
        format!("from the bottom {}", named.collect::<Vec<_>>().join(", "))
    }

    fn runs(&self, layer: &Layer) -> String {
        let piece = &layer.runs[0].piece;
        let count = self.design.panel_of(piece).map_or(0, |p| p.outline.len());
        let is_own = |r: &EdgeRun| r.piece == *piece && r.is_whole();
        if count > 1 && layer.runs.len() == count && layer.runs.iter().all(is_own) {
            return format!("{piece} all around");
        }
        run_names(self.design, &layer.runs).join(" + ")
    }

    fn dart(&self, seam: &Seam, titled: &str) -> String {
        let run = &seam.layers[0].runs[0];
        let panel = self.design.panel_of(&run.piece);
        let dart = panel.and_then(|p| Some((p, p.darts.values().find(|d| d.legs[0] == run.edge)?)));
        let toward = match dart.and_then(|(panel, dart)| pressed(panel, dart)) {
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
                    format!("hem, {folds} x {} mm", rounded(*depth_mm))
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
    let mut out: Vec<(String, Vec<Vec<Point>>)> = Vec::new();
    let mut add = |run: &EdgeRun| {
        let panel = design.panel_of(&run.piece);
        let shape = panel.and_then(|p| EdgeShape::new(p, p.edges.get(&run.edge)?));
        let Some(line) = shape.map(|s| s.between(run.start, run.end)) else {
            return;
        };
        match out.iter_mut().find(|(piece, _)| *piece == run.piece) {
            Some((_, lines)) => lines.push(line),
            None => out.push((run.piece.clone(), vec![line])),
        }
    };
    let seam = |name: &String| design.seams[name].layers.iter().flat_map(|l| &l.runs);
    let edges = |edges: &[EdgeName]| -> Vec<EdgeRun> {
        edges
            .iter()
            .map(|e| EdgeRun::whole(&e.piece, &e.edge))
            .collect()
    };
    match step {
        Operation::Sew { seam: name }
        | Operation::Close { seam: name }
        | Operation::Zip { seam: name, .. } => {
            seam(name).for_each(&mut add);
        }
        Operation::Finish { edges: on } | Operation::Thread { through: on, .. } => {
            edges(on).iter().for_each(&mut add);
        }
        Operation::Turn { through: on }
        | Operation::Stuff { through: on, .. }
        | Operation::Press { target: on }
        | Operation::Topstitch { target: on } => match on {
            Target::Seam { seam: name } => seam(name).for_each(&mut add),
            Target::Edges { edges: on } => edges(on).iter().for_each(&mut add),
            Target::Piece { .. } => {}
        },
        Operation::SewOn { piece, onto, .. } => {
            let lines = patches(design, onto).into_iter();
            let own = lines
                .filter(|(name, _)| name == piece)
                .map(|(_, line)| line);
            out.push((onto.clone(), own.collect()));
        }
        Operation::Attach { piece, mark, .. } => {
            let mark = design.panel_of(piece).and_then(|p| p.marks.get(mark));
            out.push((piece.clone(), mark.cloned().into_iter().collect()));
        }
        Operation::Stack { .. } | Operation::Insert { .. } | Operation::Manual => {}
    }
    out
}
