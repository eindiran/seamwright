//! The order of work: each step is applied to the work before it, which finds steps that cannot be done and work
//! that is left over. `sewability` rates the step in the same pass.

use std::collections::{BTreeMap, BTreeSet};

use crate::geometry::joined::{ends_of, joined_by, joints};
use crate::geometry::mouth::{other_end, pleat_name};
use crate::geometry::path::{
    Leg, Path, SAME_PLACE_MM, edge_names, known_place, open_length, paths,
};
use crate::geometry::smocked::taken_up_mm;
use crate::sewability::spread::Outlines;
use crate::sewability::{rate, rate_straps};
use crate::work::form::Form;
use crate::work::nest::{check_outlines, check_pushed, check_seam, meeting, two_parts};
use crate::work::stack::fabric_layers;
use crate::work::{Work, stack};
use crate::{
    Attached, Code, Design, Diagnostic, EdgeName, EdgeRun, Face, Kind, Layer, Operation, Seam,
    SeamKind, Smocking, Step, Target,
};

const TURNED_BACK: &str = "it was right side out, and the last turn() brought its right sides back inside: take that one out";

/// Two layers whose right sides lie on each other, by their places in the seam. Those are the sides that
/// a seam hides.
fn right_sides(layers: &[(usize, &Layer)]) -> Option<[usize; 2]> {
    let mut pairs = layers.windows(2);
    let pair = pairs.find(|w| [w[0].1.face, w[1].1.face] == [Face::Up, Face::Down])?;
    Some([pair[0].0, pair[1].0])
}

fn face_to_face(design: &Design, seam: &Seam) -> Option<[usize; 2]> {
    right_sides(&fabric_layers(design, seam))
}

/// The same for two sides of either kind, right sides first.
pub(crate) fn facing(design: &Design, seam: &Seam) -> Option<[usize; 2]> {
    let layers = fabric_layers(design, seam);
    let apart = || {
        let pair = layers.windows(2).find(|w| w[0].1.face != w[1].1.face)?;
        Some([pair[0].0, pair[1].0])
    };
    right_sides(&layers).or_else(apart)
}

/// The pieces of a seam that hold the work together. What lies between its outer layers, such as a
/// limb or a collar, only hangs on them, and so does batting.
pub(crate) fn holding<'a>(design: &Design, seam: &'a Seam) -> BTreeSet<&'a str> {
    let layers = fabric_layers(design, seam);
    let last = layers.len() - 1;
    let is_flat = !matches!(seam.kind, SeamKind::Lapped | SeamKind::Bound);
    // Around two right sides that lie on each other, the outer layers are a backing.
    let place = |at: usize| layers.iter().position(|(i, _)| *i == at);
    let up = right_sides(&layers).and_then(|[up, _]| place(up));
    let is_backed = up.is_some_and(|up| up > 0 && up + 1 < last);
    let is_holding = |i: usize| !is_flat || is_backed || i == 0 || i == last;
    let held = layers.iter().enumerate().filter(|(i, _)| is_holding(*i));
    let runs = held.flat_map(|(_, (_, layer))| &layer.runs);
    runs.map(|r| r.piece.as_str()).collect()
}

/// The two layers of a seam that run on into each other when the work is opened out. Others lie between them
/// or on them.
pub(crate) fn glued(design: &Design, seam: &Seam) -> Option<[usize; 2]> {
    if seam.kind.is_within_piece() {
        return (seam.layers.len() == 2).then_some([0, 1]);
    }
    let layers = fabric_layers(design, seam);
    let (first, last) = (layers.first()?.0, layers.last()?.0);
    let is_flat = !matches!(seam.kind, SeamKind::Lapped | SeamKind::Bound);
    let backed = right_sides(&layers).filter(|[up, down]| is_flat && *up > first && *down < last);
    let pair = backed.unwrap_or([first, last]);
    (pair[0] != pair[1]).then_some(pair)
}

/// True when every layer of a seam has the same pleat where one of them goes from one edge to the
/// next.
fn are_pleated_alike(paths: &[Path], here: &EdgeRun, there: &EdgeRun) -> bool {
    let gap = |pair: &[Leg]| {
        let end = pair[0].shape.at(pair[0].on_edge(pair[0].end)).0;
        end.distance(pair[1].shape.at(pair[1].on_edge(pair[1].begin)).0)
    };
    let is_here =
        |pair: &&[Leg]| std::ptr::eq(pair[0].run, here) && std::ptr::eq(pair[1].run, there);
    let Some((at, length, depth)) = paths.iter().find_map(|path| {
        let pair = path.legs.windows(2).find(is_here)?;
        (here.piece == there.piece).then(|| (pair[1].begin, path.length_mm, gap(pair)))
    }) else {
        return false;
    };
    depth > SAME_PLACE_MM
        && paths.iter().all(|path| {
            path.legs.windows(2).any(|pair| {
                (pair[1].begin - at).abs() * length < SAME_PLACE_MM
                    && pair[0].run.piece == pair[1].run.piece
                    && (gap(pair) - depth).abs() < SAME_PLACE_MM
            })
        })
}

/// `joins_fit` is false when some seam brings places together that do not belong there.
pub(crate) fn check(design: &Design, joins_fit: bool) -> Vec<Diagnostic> {
    if design.steps.is_empty() {
        let message = "the design has no steps, so the order of work is not checked";
        return vec![Diagnostic::warning(Code::StepOrder, message).with_help(
            "list the work with steps([sew(...), ...]). `seamwright plan` proposes an order",
        )];
    }
    let mut work = Work::new(design);
    work.joins_fit = joins_fit;
    let outlines = Outlines::new(design);
    let mut found = rate_straps(&work, &outlines);
    for (i, step) in design.steps.iter().enumerate() {
        let at = design.source(Kind::Step, &i.to_string());
        let mut here = rate(&work, &outlines, i);
        here.extend(work.apply(step));
        here.extend(work.comes_too_early(i));
        found.extend(here.into_iter().map(|d| d.at(at.clone())));
    }
    found.extend(work.leftovers());
    found
}

pub(super) fn out_of_order(message: String) -> Diagnostic {
    Diagnostic::error(Code::StepOrder, message)
}

impl<'a> Work<'a> {
    pub fn apply(&mut self, step: &'a Step) -> Vec<Diagnostic> {
        match &step.operation {
            Operation::Sew { seam } => self.sew(seam),
            Operation::Close { seam } => self.close(seam),
            Operation::Zip { seam, .. } => {
                if self.design.seams[seam].opening.is_none() {
                    let message = format!("seam \"{seam}\" has no opening for a zip");
                    return vec![out_of_order(message).with_help(
                        "give the seam an opening as long as the zip, such as opening = (10 * pct, 90 * pct)",
                    )];
                }
                if !self.zipped.insert(seam) || self.closed.contains(seam.as_str()) {
                    let message = format!("the opening of seam \"{seam}\" is closed already");
                    return vec![out_of_order(message)];
                }
                Vec::new()
            }
            Operation::Turn { through } => self.turn(through),
            Operation::Stack { pieces } => self.stack(pieces, step.note.is_some()),
            Operation::SewOn {
                piece, onto, edges, ..
            } => self.sew_on(piece, onto, edges),
            Operation::Insert { piece, into } => {
                let found = check_pushed(self, piece, into, step.note.is_some());
                let met = meeting(self, piece, into);
                // A lining stays with its right side in, where it is seen. A shell that it is sewn to does not.
                let inner = self.joined_to(piece);
                let [_, outer] = two_parts(self, piece, into);
                let seams: Vec<&str> = self.inside_out.iter().copied().collect();
                let of_inner = |s: &&str| {
                    let pieces = self.pieces_of(s);
                    pieces.iter().any(|p| inner.contains(p))
                        && !pieces.iter().any(|p| outer.contains(p))
                };
                for seam in seams.into_iter().filter(of_inner).collect::<Vec<_>>() {
                    self.inside_out.remove(seam);
                }
                self.nested.push(([inner, self.joined_to(into)], met));
                self.tie([piece.as_str(), into.as_str()]);
                self.filled.extend(self.joined_to(piece));
                found
            }
            Operation::Finish { edges } => {
                let mut found: Vec<Diagnostic> = self.open_darts(edges);
                self.finished
                    .extend(edges.iter().map(|e| (e.piece.as_str(), e.edge.as_str())));
                let has_none =
                    |e: &&EdgeName| !self.design.pieces[&e.piece].finishes.contains_key(&e.edge);
                let bare: Vec<EdgeName> = edges.iter().filter(has_none).cloned().collect();
                let names = edge_names(self.design, &bare).into_iter();
                found.extend(
                    names.map(|n| out_of_order(format!("{n} is worked, but has no finish"))),
                );
                found
            }
            Operation::Press { target } | Operation::Topstitch { target } => match target {
                Target::Seam { seam } if !self.sewn.contains(seam.as_str()) => {
                    vec![out_of_order(format!(
                        "seam \"{seam}\" is worked before it is sewn"
                    ))]
                }
                _ => Vec::new(),
            },
            Operation::Attach { what, piece, .. } => match what {
                Attached::Trim { trim, .. } => {
                    let strip = self.strip_of(trim);
                    self.tie(strip.into_iter().chain([piece.as_str()]));
                    Vec::new()
                }
                Attached::Form { piece: form, edges } => self.sew_form_on(form, edges, piece),
                Attached::Hardware { .. } => Vec::new(),
            },
            Operation::Thread { trim, through } => self.thread(trim, through),
            Operation::Stuff {
                through, size_mm, ..
            } => self.stuff(through, size_mm.is_some()),
            Operation::Set { closure, half } => {
                let halves = half.map_or(vec![0, 1], |half| vec![half]);
                let again = halves
                    .into_iter()
                    .filter(|half| !self.fastened.insert((closure, *half)));
                let again = again.map(|half| {
                    let piece = &self.design.closures[closure].halves[half].piece;
                    out_of_order(format!(
                        "the half of \"{closure}\" on \"{piece}\" is set a second time"
                    ))
                });
                again.collect()
            }
            Operation::Smock(smocking) => self.smock(smocking),
            Operation::Stitch { .. } | Operation::Manual => Vec::new(),
        }
    }

    /// Draws a piece together, which has to come before the seams that take its edges for as long as they are then.
    fn smock(&mut self, smocking: &'a Smocking) -> Vec<Diagnostic> {
        let piece = &smocking.piece;
        if self.smocked.contains(&smocking) {
            return vec![out_of_order(format!(
                "the smocking on \"{piece}\" is done a second time"
            ))];
        }
        self.smocked.push(smocking);
        let is_taken = |name: &&&str| {
            let runs = self.design.seams[**name]
                .layers
                .iter()
                .flat_map(|l| &l.runs);
            let mut own = runs.filter(|run| run.piece == *piece);
            own.any(|run| taken_up_mm(self.design, run) > SAME_PLACE_MM)
        };
        let Some(seam) = self.sewn.iter().find(is_taken) else {
            return Vec::new();
        };
        let message = format!(
            "\"{piece}\" is smocked after seam \"{seam}\", which takes its edge as long as the smocking leaves it"
        );
        vec![
            Diagnostic::warning(Code::StepOrder, message)
                .with_help("smock the piece before that seam, while it lies flat"),
        ]
    }

    fn sew(&mut self, name: &'a str) -> Vec<Diagnostic> {
        if self.sewn.contains(name) {
            return vec![out_of_order(format!(
                "seam \"{name}\" is sewn a second time"
            ))];
        }
        let seam = &self.design.seams[name];
        let mut found = Vec::new();
        found.extend(self.crosses_too_early(name, seam));
        found.extend(self.zip_is_loose(name, seam));
        found.extend(self.lies_wrong_already(name, seam));
        found.extend(self.lies_inside_out(name, seam));
        found.extend(check_seam(self, name, seam));
        found.extend(check_outlines(self, name, seam));
        found.extend(stack::check_seam(self.design, name, seam));
        found.extend(stack::against_stack(self, name, seam));
        found.extend(stack::all_one_way(self.design, name, seam));
        found.extend(stack::hidden(self.design, name, seam));
        // A stuffed limb that is caught between two layers is held at its flat end.
        if holding(self.design, seam)
            .iter()
            .any(|p| self.stuffed.contains(p))
        {
            let message = format!("seam \"{name}\" is sewn after the work was stuffed");
            found.push(Diagnostic::error(Code::Stuffing, message).with_help(
                "sew every seam first, and leave an opening to stuff through. A limb can be stuffed before when the seam catches it between two other layers",
            ));
        }
        self.sewn.insert(name);
        self.sewn.extend(other_end(self.design, seam));
        self.join(self.pieces_of(name));
        if !seam.kind.is_within_piece() && face_to_face(self.design, seam).is_some() {
            self.inside_out.insert(name);
        }
        // Folding a band double turns the seam between its own ends right side out.
        for band in self.folded_bands(&self.joined_to(&seam.layers[0].runs[0].piece)) {
            let is_own = |s: &&&str| self.pieces_of(s) == BTreeSet::from([band]);
            let own: Vec<&str> = self.inside_out.iter().filter(is_own).copied().collect();
            for ends in own {
                self.inside_out.remove(ends);
            }
        }
        if self.pieces_of(name).iter().any(|p| self.filled.contains(p)) {
            self.late.insert(name);
        }
        found.extend(self.sealed(name));
        let caught = self.caught_inside_out(name);
        if caught.is_empty() {
            found.extend(self.is_not_turned(name, seam));
        }
        found.extend(caught);
        found
    }

    /// Two pieces that were sewn right sides together and turned have their wrong sides against each
    /// other. Next to each other in a later seam, one lies with its right side up and one down.
    fn lies_inside_out(&self, name: &str, seam: &Seam) -> Option<Diagnostic> {
        let is_flat = !matches!(seam.kind, SeamKind::Lapped) && !seam.kind.is_within_piece();
        let pair = seam.layers.windows(2).filter(|_| is_flat).find_map(|pair| {
            let is_same_way = pair[0].face == pair[1].face;
            pair[0].runs.iter().filter(|_| is_same_way).find_map(|a| {
                let mut others = pair[1]
                    .runs
                    .iter()
                    .map(|b| [a.piece.as_str(), b.piece.as_str()]);
                others.find(|[a, b]| self.turned.contains(&[*a.min(b), *a.max(b)]))
            })
        });
        let [first, second] = pair?;
        let layer = seam
            .layers
            .iter()
            .find(|l| l.runs.iter().any(|r| r.piece == second))?;
        let (side, other) = match layer.face {
            Face::Up => ("up", "down"),
            Face::Down => ("down", "up"),
        };
        let message = format!(
            "\"{first}\" and \"{second}\" were turned right side out before seam \"{name}\", but both lie in it with their right side {side}"
        );
        Some(Diagnostic::warning(Code::StepOrder, message).with_help(format!(
            "their wrong sides lie against each other, so one has to lie the other way: layer([{second}. ...], face = \"{other}\")"
        )))
    }

    /// The seam or the pleat that is sewn later, although it brings two places of this seam together. At a corner, a
    /// pleat joins its edge to the corner, and another seam goes on from there.
    fn joined_later(&self, name: &str, end: &str, start: &str) -> Option<&'a str> {
        let all = self.design.seams.iter().map(|(n, s)| (n.as_str(), s));
        let all: Vec<(&'a str, &'a Seam)> = all.filter(|(n, _)| *n != name).collect();
        let is_pleat = |seam: &Seam| seam.kind == SeamKind::Pleat;
        let pleats = || all.iter().copied().filter(|(_, s)| is_pleat(s));
        let joins = |other: Option<(&'a str, &'a Seam)>, left_out: &str| {
            let some = pleats().chain(other).filter(|(n, _)| *n != left_out);
            joined_by(self.design, some).has_both(end, start)
        };
        let mut others = all.iter().copied().filter(|(_, s)| !is_pleat(s));
        let other = if joins(None, "") {
            None
        } else {
            Some(others.find(|one| joins(Some(*one), ""))?)
        };
        let names = other.into_iter().chain(pleats()).map(|(n, _)| n);
        let mut later = names.filter(|n| !self.sewn.contains(n));
        later.find(|n| !joins(other, n))
    }

    /// A seam passes from one edge to the next where another seam or a dart joins them, so that
    /// one is sewn before.
    fn crosses_too_early(&self, name: &str, seam: &Seam) -> Option<Diagnostic> {
        let sewn = self.sewn.iter().map(|n| (*n, &self.design.seams[*n]));
        let ready = joined_by(self.design, sewn);
        let paths = paths(self.design, seam);
        let ends = |path: &Path| ends_of(self.design, path);
        // Where one layer goes all around, the others have to be closed rings as well.
        let is_ring = paths
            .iter()
            .filter_map(ends)
            .any(|(start, end)| start == end);
        for path in &paths {
            let mut crossings = joints(self.design, path);
            if let (true, Some((start, end))) = (is_ring, ends(path)) {
                crossings.push((
                    path.legs[path.legs.len() - 1].run,
                    path.legs[0].run,
                    end,
                    start,
                ));
            }
            for (here, there, end, start) in crossings {
                if end == start || ready.has_both(&end, &start) {
                    continue;
                }
                // Without one, nothing joins the two edges, which is reported with the seams.
                let Some(other) = self.joined_later(name, &end, &start) else {
                    continue;
                };
                // Flat layers that are pleated alike can be sewn first and folded as one.
                if self.design.seams[other].kind == SeamKind::Pleat
                    && are_pleated_alike(&paths, here, there)
                {
                    continue;
                }
                let other = pleat_name(self.design, other);
                let known = |run: &EdgeRun| known_place(self.design, &run.piece, &run.edge, 0.0).0;
                let message = if here == there {
                    let edge = known(here);
                    format!(
                        "seam \"{name}\" goes all around {edge} before \"{other}\" closes it to a ring"
                    )
                } else {
                    let (here, there) = (known(here), known(there));
                    if here == there {
                        format!(
                            "seam \"{name}\" goes along {here} before \"{other}\" is sewn on that edge"
                        )
                    } else {
                        format!(
                            "seam \"{name}\" crosses from {here} to {there} before \"{other}\" joins them"
                        )
                    }
                };
                return Some(
                    out_of_order(message).with_help(format!("sew \"{other}\" before \"{name}\"")),
                );
            }
        }
        None
    }

    /// A limb or another form is sewn onto the work by hand, with its open end turned under.
    fn sew_form_on(
        &mut self,
        form: &'a str,
        edges: &'a [EdgeName],
        onto: &'a str,
    ) -> Vec<Diagnostic> {
        let mut found = Vec::new();
        let is_open = |e: &&EdgeName| open_length(self.design, &e.piece, &e.edge, &self.sewn) > 0.5;
        let shut: Vec<EdgeName> = edges.iter().filter(|e| !is_open(e)).cloned().collect();
        for edge in edge_names(self.design, &shut) {
            found.push(out_of_order(format!(
                "{edge} is sewn onto \"{onto}\", but a seam holds it already"
            )));
        }
        if self.form_of(form).contains(onto) {
            found.push(out_of_order(format!(
                "\"{form}\" is sewn onto \"{onto}\", but the two are one form already"
            )));
        }
        let (work, seams) = self.whole_form(form);
        let pockets = self.pockets(&work, &seams);
        if !pockets.is_empty() {
            let message = format!(
                "\"{form}\" is sewn onto \"{onto}\" while its right sides are inside at seam \"{}\"",
                pockets.join("\", \"")
            );
            self.told.extend(pockets);
            found.push(
                Diagnostic::error(Code::NoWayToTurn, message)
                    .with_help("turn() it through its open end before this step"),
            );
        }
        let edges = edges.iter().map(|e| (e.piece.as_str(), e.edge.as_str()));
        self.by_hand.extend(edges);
        self.tie([form, onto]);
        found
    }

    fn thread(&mut self, trim: &'a str, through: &'a [EdgeName]) -> Vec<Diagnostic> {
        let is_open = |e: &&EdgeName| !self.finished.contains(&(e.piece.as_str(), e.edge.as_str()));
        let open: Vec<EdgeName> = through.iter().filter(is_open).cloned().collect();
        let early = edge_names(self.design, &open).into_iter().map(|edge| {
            out_of_order(format!(
                "\"{trim}\" goes through {edge} before that hem is sewn"
            ))
        });
        let found = early.collect();
        let edges = through.iter().map(|e| (e.piece.as_str(), e.edge.as_str()));
        self.threaded.extend(edges.clone());
        self.tie(edges.map(|e| e.0).chain(self.strip_of(trim)));
        found
    }

    /// A patch is finished before it is sewn on, and what it is sewn on is a single layer by then.
    fn sew_on(&mut self, piece: &'a str, onto: &'a str, edges: &'a [EdgeName]) -> Vec<Diagnostic> {
        let mut found = Vec::new();
        let finishes = &self.design.pieces[piece].finishes;
        let is_open = |edge: &&String| {
            !finishes[*edge].is_left_alone() && !self.finished.contains(&(piece, edge.as_str()))
        };
        let open: Vec<EdgeName> = finishes
            .keys()
            .filter(is_open)
            .map(|edge| EdgeName {
                piece: piece.to_owned(),
                edge: edge.clone(),
            })
            .collect();
        for edge in edge_names(self.design, &open) {
            found.push(
                out_of_order(format!(
                    "\"{piece}\" is sewn onto \"{onto}\" before the finish of {edge} is worked"
                ))
                .with_help("work() the hems of a patch while it is loose"),
            );
        }
        let holds = |seam: &Seam, piece: &str| {
            seam.layers
                .iter()
                .flat_map(|l| &l.runs)
                .any(|r| r.piece == piece)
        };
        for (name, seam) in &self.design.seams {
            if holds(seam, piece) && !holds(seam, onto) && !self.sewn.contains(name.as_str()) {
                found.push(
                    out_of_order(format!(
                        "\"{piece}\" is sewn onto \"{onto}\" before its seam \"{name}\" is sewn"
                    ))
                    .with_help(format!("sew \"{name}\" first")),
                );
            }
        }
        let behind = self.turned.iter().find(|pair| pair.contains(&onto));
        if let Some([a, b]) = behind {
            let other = if *a == onto { b } else { a };
            found.push(
                Diagnostic::warning(
                    Code::StepOrder,
                    format!("\"{other}\" lies behind \"{onto}\" by now, and has to be kept away from the needle while \"{piece}\" is sewn on"),
                )
                .with_help(format!("sew \"{piece}\" on while \"{onto}\" is a single layer")),
            );
        }
        self.finished
            .extend(edges.iter().map(|e| (e.piece.as_str(), e.edge.as_str())));
        let patch = self.joined_to(piece);
        self.patches.extend(patch);
        self.tie([piece, onto]);
        found
    }

    fn close(&mut self, seam: &'a str) -> Vec<Diagnostic> {
        if self.design.seams[seam].opening.is_none() {
            return vec![out_of_order(format!(
                "seam \"{seam}\" has no opening to close"
            ))];
        }
        if let Some(why) = &self.design.seams[seam].open_for {
            return vec![out_of_order(format!(
                "seam \"{seam}\" is closed, but its opening stays open for {why}"
            ))];
        }
        if !self.sewn.contains(seam) {
            return vec![out_of_order(format!(
                "the opening of seam \"{seam}\" is closed before the seam is sewn"
            ))];
        }
        if self.zipped.contains(seam) || !self.closed.insert(seam) {
            return vec![out_of_order(format!(
                "the opening of seam \"{seam}\" is closed a second time"
            ))];
        }
        self.sealed(seam)
    }

    /// Darts that are still open where an edge is worked on both sides of them.
    fn open_darts(&self, edges: &[EdgeName]) -> Vec<Diagnostic> {
        let mut found = Vec::new();
        for (name, seam) in &self.design.seams {
            if !seam.kind.is_within_piece() || self.sewn.contains(name.as_str()) {
                continue;
            }
            let run = &seam.layers[0].runs[0];
            let Some(panel) = self.design.panel_of(&run.piece) else {
                continue;
            };
            let count = panel.outline.len();
            let at = panel
                .outline
                .iter()
                .position(|e| *e == run.edge)
                .unwrap_or(0);
            let is_worked = |i: usize| {
                let beside = &panel.outline[i % count];
                edges
                    .iter()
                    .any(|e| e.piece == run.piece && e.edge == *beside)
            };
            if is_worked(at + count - 1) && is_worked(at + 2) {
                let is_pleat = panel
                    .darts
                    .values()
                    .any(|d| d.legs[0] == run.edge && d.pleat.is_some());
                let known = pleat_name(self.design, name);
                let kind = if is_pleat { "pleat" } else { "dart" };
                let (what, free) = if known == name {
                    (kind.to_owned(), "")
                } else {
                    let free =
                        ". Where its folds hang free at this edge, as in a skirt, leave out to";
                    (format!("the other end of {kind}"), free)
                };
                let message = format!(
                    "{what} \"{known}\" is still open when the edge that it runs into is worked"
                );
                let help = format!("sew \"{known}\" first{free}");
                found.push(out_of_order(message).with_help(help));
            }
        }
        found
    }

    /// Reports a limb that a seam has just shut while its right sides are inside. The seam holds its
    /// open end, so it is not turned with the rest of the work.
    fn caught_inside_out(&mut self, name: &str) -> Vec<Diagnostic> {
        let seam = &self.design.seams[name];
        let holding = holding(self.design, seam);
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut found = Vec::new();
        let caught = |limb: Vec<&str>, inside: &[&str]| {
            let message = format!(
                "{} is caught in seam \"{name}\" inside out: nothing of it is open after that, and its right sides are inside at seam \"{}\"",
                limb.join(" + "),
                inside.join("\", \"")
            );
            Diagnostic::error(Code::NoWayToTurn, message).with_help(
                "turn() it through its open end before this seam. It is not turned together with what it hangs on",
            )
        };
        // The two rings of a brim, or of a cuff, are a tube of their own around the way into the work.
        if let Some((band, between)) = self.tube_of(name) {
            let is_inside = |seam: &&str| self.inside_out.contains(seam);
            let inside: Vec<&str> = between.into_iter().filter(is_inside).collect();
            if !inside.is_empty() {
                self.told.extend(&inside);
                found.push(caught(band.iter().copied().collect(), &inside));
            }
            seen.extend(&band);
        }
        for run in seam.layers.iter().flat_map(|l| &l.runs) {
            let piece = run.piece.as_str();
            if holding.contains(piece) || seen.contains(piece) {
                continue;
            }
            let form = self.form_of(piece);
            seen.extend(&form);
            if form.iter().any(|p| holding.contains(p)) || self.seams_of(&form).is_empty() {
                continue;
            }
            let (work, seams) = self.whole_form(piece);
            let inside: BTreeSet<&str> = seams.intersection(&self.inside_out).copied().collect();
            let pockets = self.forms(&work, &inside);
            if pockets.is_empty() || !self.is_shut(&work, &seams) {
                continue;
            }
            self.told.extend(&pockets);
            found.push(caught(form.into_iter().collect(), &pockets));
        }
        found
    }

    /// Reports work that has just lost its last way out while its right sides are inside.
    fn sealed(&mut self, seam: &str) -> Vec<Diagnostic> {
        let Some(run) = self.design.seams[seam].layers[0].runs.first() else {
            return Vec::new();
        };
        let (mut work, mut seams) = self.whole_form(&run.piece);
        // A brim that hangs on the work is shut by itself, whatever is open around it.
        let holding = self.sewn.iter().filter(|name| **name != seam);
        let mut tubes = holding.filter_map(|name| self.tube_of(name));
        let own = self.pieces_of(seam);
        let tube = tubes.find(|(band, _)| own.is_subset(band));
        let is_shut = if let Some((band, _)) = tube {
            seams.retain(|name| self.pieces_of(name).is_subset(&band));
            work = band.into_iter().collect();
            let is_gap = |name: &&str| {
                self.design.seams[*name].opening.is_some() && !self.closed.contains(name)
            };
            !seams.iter().any(is_gap) && self.open_edges(&work).is_empty()
        } else {
            self.is_shut(&work, &seams)
        };
        if !is_shut {
            return Vec::new();
        }
        // Work that could be opened flat until now has no right sides inside, as a pieced quilt top.
        let is_facing = face_to_face(self.design, &self.design.seams[seam]).is_some();
        if !is_facing && self.pockets(&work, &seams).is_empty() {
            return Vec::new();
        }
        let flaps = self.flaps(&work);
        let is_hidden = |name: &&&str| {
            let is_body =
                |(_, l): &(usize, &Layer)| l.runs.iter().any(|r| !flaps.contains(r.piece.as_str()));
            let mut layers = fabric_layers(self.design, &self.design.seams[**name]);
            layers.retain(is_body);
            right_sides(&layers).is_some()
        };
        let hidden = self
            .inside_out
            .iter()
            .filter(|s| seams.contains(*s))
            .filter(is_hidden);
        let hidden: Vec<&str> = hidden.copied().collect();
        if hidden.is_empty() {
            return Vec::new();
        }
        self.told.extend(&hidden);
        let is_turned_back = hidden.iter().all(|s| self.turned_back.contains(s));
        let hidden: Vec<String> = hidden.iter().map(|s| format!("\"{s}\"")).collect();
        let message = format!(
            "after this step nothing is open, and the right sides are still inside at seam {}",
            hidden.join(", ")
        );
        vec![Diagnostic::error(Code::NoWayToTurn, message).with_help(if is_turned_back {
            TURNED_BACK
        } else {
            "leave an opening, turn() the work through it after the last seam with right sides together, and close() it then"
        })]
    }

    fn turn(&mut self, through: &'a Target) -> Vec<Diagnostic> {
        let way = match self.way_in(through, "turned") {
            Err(refused) => return vec![refused],
            Ok(way) => way,
        };
        let piece = way.piece;
        let (work, seams) = self.whole_form(piece);
        let mut found = Vec::new();
        let inside = self.inside_through(&way);
        found.extend(self.around_a_hole(piece, &seams));
        if inside.is_empty() {
            // Its right sides are outside already, and go back inside.
            let back: Vec<&str> = seams.intersection(&self.right_out).copied().collect();
            for seam in back {
                self.right_out.remove(seam);
                self.inside_out.insert(seam);
                self.turned_back.insert(seam);
            }
            self.turned
                .retain(|pair| !pair.iter().all(|p| work.contains(p)));
            let is_joining = |s: &&&str| !self.design.seams[**s].kind.is_within_piece();
            if !seams.iter().any(|s| self.turned_back.contains(s))
                && let Some(seam) = seams.iter().find(is_joining)
            {
                let message = format!(
                    "the work is turned, but no seam in it has two right sides on each other, so a wrong side comes out in \"{seam}\""
                );
                found.push(Diagnostic::warning(Code::NoWayToTurn, message).with_help(
                    "right sides together, one layer lies right side up and the next one right side down: layer([...], face = \"up\")",
                ));
            }
        }
        for seam in inside {
            self.inside_out.remove(seam);
            self.right_out.insert(seam);
            self.turned_back.remove(seam);
            let layers = &self.design.seams[seam].layers;
            let Some([up, down]) = face_to_face(self.design, &self.design.seams[seam]) else {
                continue;
            };
            for a in &layers[up].runs {
                let pairs = layers[down].runs.iter().map(|b| {
                    let (a, b) = (a.piece.as_str(), b.piece.as_str());
                    [a.min(b), a.max(b)]
                });
                self.turned.extend(pairs.filter(|[a, b]| a != b));
            }
        }
        found
    }

    /// Work that is sewn shut around a hole, such as a ring, or a lined vest with its sides. Pulled through a gap, the
    /// way around the hole and the way around the tube change places.
    fn around_a_hole(&self, piece: &'a str, seams: &BTreeSet<&'a str>) -> Option<Diagnostic> {
        // What was turned before is no longer flat, and can be sewn to a ring through a gap.
        if !self.joins_fit || seams.iter().any(|s| self.right_out.contains(s)) {
            return None;
        }
        let is_open = |seam: &str| !self.closed.contains(seam);
        let has_loop = |seams: &BTreeSet<&'a str>| {
            let form = Form::new(self.design, piece, seams.iter().copied(), is_open);
            form.loops > 1
        };
        if !has_loop(seams) {
            return None;
        }
        let steps = self.design.steps.iter();
        let sewn = steps.filter_map(|step| match &step.operation {
            Operation::Sew { seam } => Some((seams.get(seam.as_str()).copied()?, &step.note)),
            _ => None,
        });
        let mut before = BTreeSet::new();
        let (last, note) = sewn.into_iter().find(|(seam, _)| {
            before.insert(*seam);
            has_loop(&before)
        })?;
        if note.is_some() {
            return None;
        }
        let message = format!(
            "the work goes around a hole and is sewn shut on all its sides since seam \"{last}\", so it cannot be turned right side out through a gap"
        );
        Some(Diagnostic::warning(Code::NoWayToTurn, message).with_help(format!(
            "turn it before seam \"{last}\", and sew that one last. When that seam is reached through the gap, say how in the note of its sew()"
        )))
    }

    fn stack(&mut self, pieces: &'a [String], has_note: bool) -> Vec<Diagnostic> {
        let found = stack::check(self, self.design, pieces, has_note);
        let names = || pieces.iter().map(String::as_str);
        let whole = names().map(|piece| self.sewn_to(piece)).collect();
        self.quilted.push(whole);
        self.layered.push(names().collect());
        self.tie(names());
        found
    }

    /// Something with a form of its own needs a cover that holds it.
    fn stuff(&mut self, through: &'a Target, has_form: bool) -> Vec<Diagnostic> {
        let work = match self.fill(through, "stuffed") {
            Ok(work) => work,
            Err(found) => return found,
        };
        if has_form && self.closed_forms(&work).is_empty() {
            let message = format!(
                "{} is still flat, and nothing holds the stuffing in it",
                work.join(" + ")
            );
            return vec![
                Diagnostic::error(Code::Stuffing, message)
                    .with_help("sew the cover up first, but for the way in, and turn() it"),
            ];
        }
        if !has_form {
            self.stuffed.extend(work);
        }
        Vec::new()
    }

    /// The pieces that something is put into, or why it cannot be.
    fn fill(&self, through: &'a Target, done: &str) -> Result<Vec<&'a str>, Vec<Diagnostic>> {
        let piece = self.way_in(through, done).map_err(|e| vec![e])?.piece;
        let (work, seams) = self.whole_form(piece);
        if self.pockets(&work, &seams).is_empty() {
            return Ok(work);
        }
        let message = format!("the work is {done} while its right sides are inside");
        Err(vec![
            Diagnostic::error(Code::Stuffing, message).with_help("turn() it first"),
        ])
    }

    /// Whether some things are made of the same panels, and sewn by as many seams, such as a left and a
    /// right mitt. Each has to be a closed form, because a front and a back that no seam joins are alike as
    /// well.
    fn are_a_pair<'p>(&self, things: impl Iterator<Item = &'p Vec<&'p str>>) -> bool {
        let mut known = things.map(|pieces| {
            let mut panels: Vec<&str> = pieces
                .iter()
                .map(|p| self.design.pieces[*p].panel.as_str())
                .collect();
            panels.sort_unstable();
            let own = |name: &&&str| self.pieces_of(name).iter().any(|p| pieces.contains(p));
            let is_closed = !self.closed_forms(pieces).is_empty();
            (panels, self.sewn.iter().filter(own).count(), is_closed)
        });
        let Some(first) = known.next() else {
            return false;
        };
        first.2 && known.all(|other| other == first)
    }

    /// Work that ends up inside out, or that its stuffing falls out of.
    fn end_state(&self) -> Vec<Diagnostic> {
        let mut found = Vec::new();
        let everything: Vec<&str> = self.group.keys().copied().collect();
        let mut pockets = self.pockets(&everything, &self.sewn);
        pockets.retain(|s| !self.told.contains(s));
        if let Some(first) = pockets.first() {
            let names: Vec<String> = pockets.iter().map(|s| format!("\"{s}\"")).collect();
            let message = format!(
                "the work is still inside out at the end: no step turns it after seam{} {}",
                if names.len() > 1 { "s" } else { "" },
                names.join(" and ")
            );
            let help = if pockets.iter().all(|s| self.turned_back.contains(s)) {
                TURNED_BACK
            } else if pockets.iter().all(|s| self.late.contains(s)) {
                "sew these seams before insert(), and turn() the work before it"
            } else {
                "add a turn(through = ...) after the last of these seams"
            };
            found.push(
                Diagnostic::warning(Code::NoWayToTurn, message)
                    .with_help(help)
                    .at(self.design.source(Kind::Seam, first)),
            );
        }
        let bodies = everything.iter().filter(|p| !self.design.is_strap(p));
        let mut parts: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
        for piece in bodies {
            parts.entry(self.group[piece]).or_default().push(piece);
        }
        if parts.len() > 1 && !self.are_a_pair(parts.values()) {
            let names: Vec<String> = parts.into_values().map(|p| p.join(" + ")).collect();
            let message = format!(
                "the design ends as {} separate things that no step puts together: {}",
                names.len(),
                names.join(", and ")
            );
            found.push(Diagnostic::warning(Code::SeparateParts, message).with_help(
                "use insert() for a lining or a pad, stack() for layers, attach() for a limb that is sewn on by hand, and a file of its own for another product",
            ));
        }
        let stuffed: Vec<&str> = self.stuffed.iter().copied().collect();
        let mut open = self.open_edges(&stuffed);
        open.retain(|e| !self.threaded.contains(&(e.piece.as_str(), e.edge.as_str())));
        // A tape or a row of buttons closes the edges that it holds on each other.
        let closures = self.design.closures.values();
        let met = closures.filter_map(|closure| closure.meet.as_ref());
        let met: Vec<&EdgeName> = met.flat_map(|meet| meet.edges.iter().flatten()).collect();
        open.retain(|e| !met.contains(&e));
        if !open.is_empty() {
            let message = format!(
                "the stuffing falls out of {}, which no seam closes",
                edge_names(self.design, &open).join(" + ")
            );
            found.push(
                Diagnostic::warning(Code::Stuffing, message)
                    .with_help("close it with a seam. A pad that stays in by itself has a size: stuff(..., size = (w, h)). The open end of a limb can be sewn on by hand, with attach()")
                    .at(self.design.source(Kind::Piece, &open[0].piece)),
            );
        }
        found
    }

    fn leftovers(&self) -> Vec<Diagnostic> {
        let mut found = self.end_state();
        for (name, seam) in &self.design.seams {
            let at = self.design.source(Kind::Seam, name);
            if !self.sewn.contains(name.as_str()) {
                if pleat_name(self.design, name) != name {
                    continue;
                }
                found.push(out_of_order(format!("no step sews seam \"{name}\"")).at(at));
            } else if seam.opening.is_some()
                && seam.open_for.is_none()
                && !self.closed.contains(name.as_str())
                && !self.zipped.contains(name.as_str())
            {
                let message = format!("no step closes the opening of seam \"{name}\"");
                found.push(
                    Diagnostic::warning(Code::StepOrder, message)
                        .with_help("add close(), or insert_zip() for a zip. For an opening that stays, give the seam a reason, such as open_for = \"the cord\"")
                        .at(at),
                );
            }
        }
        for (i, smocking) in self.design.smocked.iter().enumerate() {
            if !self.smocked.contains(&smocking) {
                let message = format!("no step smocks \"{}\"", smocking.piece);
                let help = "smock() returns a step. List it in steps(), before the seams that take the edges of the piece";
                let at = self.design.source(Kind::Smocking, &i.to_string());
                found.push(
                    Diagnostic::warning(Code::StepOrder, message)
                        .with_help(help)
                        .at(at),
                );
            }
        }
        for (name, closure) in &self.design.closures {
            let left = (0..2).filter(|half| !self.fastened.contains(&(name.as_str(), *half)));
            let left: Vec<&str> = left
                .map(|half| closure.halves[half].piece.as_str())
                .collect();
            if !left.is_empty() {
                let message = format!("no step sets \"{name}\" on {}", left.join(" and "));
                let help = format!(
                    "add attach({name}) while both pieces can be reached, or attach({name}.one) and attach({name}.other) at two times"
                );
                let at = self.design.source(Kind::Closure, name);
                found.push(
                    Diagnostic::warning(Code::StepOrder, message)
                        .with_help(help)
                        .at(at),
                );
            }
        }
        for (name, piece) in &self.design.pieces {
            let is_left = |edge: &&String| {
                let finish = piece.finishes.get(*edge);
                finish.is_some_and(|f| !f.is_left_alone())
                    && !self.finished.contains(&(name.as_str(), edge.as_str()))
            };
            let outline = self.design.panels[&piece.panel].outline.iter();
            let left: Vec<EdgeName> = outline
                .filter(is_left)
                .map(|edge| EdgeName {
                    piece: name.clone(),
                    edge: edge.clone(),
                })
                .collect();
            for edge in edge_names(self.design, &left) {
                let message = format!("no step works the finish of {edge}");
                let at = self.design.source(Kind::Piece, name);
                found.push(Diagnostic::warning(Code::StepOrder, message).at(at));
            }
        }
        found
    }
}
