//! Checks on the order of work.
//!
//! The steps are played through on a record of which seams are sewn, which openings are
//! closed, and which pieces hang together. This finds steps that cannot be done and work that
//! is left over. How well each step can be sewn is rated in `handle.rs`.

use std::collections::{BTreeMap, BTreeSet};

use seamwright_model::{
    Attached, Bow, Code, Design, Diagnostic, EdgeName, EdgeRun, Face, Finish, Kind, Layer, Made,
    Operation, Seam, SeamKind, Target, Trim,
};

use crate::check::open_length;
use crate::fit::{sides, turn};
use crate::meet::{Stretch, ends_of, joined_by, joints, stretches};
use crate::mouth::{other_end, pleat_name};
use crate::nest::{Meeting, check_outlines, check_pushed, check_seam, meeting};
use crate::outline::EdgeShape;
use crate::path::{Leg, Path, SAME_PLACE_MM, edge_names, paths};
use crate::stack::{self, fabric_layers};
use crate::trims::volume_mm3;

const TURNED_BACK: &str = "it was right side out, and the last turn() brought its right sides back inside: take that one out";

/// The pieces that are joined when a step turns or stuffs the work through something, without
/// straps. Empty for other steps.
#[must_use]
pub fn worked_on(design: &Design, step: usize) -> Vec<&str> {
    let mut work = Work::new(design);
    for done in &design.steps[..step] {
        work.apply(&done.operation);
    }
    let joined = match design.steps.get(step).map(|s| &s.operation) {
        Some(
            Operation::Stuff { through, .. }
            | Operation::InsertPad { through, .. }
            | Operation::Turn { through },
        ) => reached(design, through).map_or(Vec::new(), |piece| work.joined_to(piece)),
        _ => Vec::new(),
    };
    joined.into_iter().filter(|p| !design.is_strap(p)).collect()
}

/// The step that stitches a hem down when the patch that it belongs to is sewn on. Until then, the hem is
/// only pressed.
#[must_use]
pub fn stitched_down(design: &Design, step: usize) -> Option<usize> {
    let Operation::Finish { edges } = &design.steps.get(step)?.operation else {
        return None;
    };
    let is_hem = |e: &EdgeName| {
        let finish = design.pieces[&e.piece].finishes.get(&e.edge);
        matches!(finish, Some(Finish::Hem { .. }))
    };
    let later = design.steps.iter().enumerate().skip(step + 1);
    let mut later = later.filter(|(_, s)| match &s.operation {
        Operation::SewOn { edges: sewn, .. } => edges.iter().all(|e| is_hem(e) && sewn.contains(e)),
        _ => false,
    });
    later.next().map(|(i, _)| i)
}

/// A piece at the way into the work.
fn reached<'a>(design: &'a Design, through: &'a Target) -> Option<&'a str> {
    match through {
        Target::Seam { seam } => {
            let runs = &design.seams[seam].layers.first()?.runs;
            runs.first().map(|r| r.piece.as_str())
        }
        Target::Edges { edges } => edges.first().map(|e| e.piece.as_str()),
        Target::Piece { piece } => Some(piece),
    }
}

/// The rough volume of what a step stuffs, from the pieces around it. `None` when the step stuffs
/// nothing.
#[must_use]
pub fn stuffed_volume_mm3(design: &Design, step: usize) -> Option<f64> {
    let Operation::Stuff { through, .. } = &design.steps.get(step)?.operation else {
        return None;
    };
    let mut work = Work::new(design);
    for done in &design.steps[..step] {
        work.apply(&done.operation);
    }
    work.volume_mm3(reached(design, through)?)
}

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
fn holding<'a>(design: &Design, seam: &'a Seam) -> BTreeSet<&'a str> {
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

/// The seams that are sewn across a pleat before the step that folds it. Its layers are then folded
/// as one.
#[must_use]
pub fn is_folded_late(design: &Design, step: usize) -> bool {
    let Some(Operation::Sew { seam }) = design.steps.get(step).map(|s| &s.operation) else {
        return false;
    };
    let run = &design.seams[seam].layers[0].runs[0];
    let Some(panel) = design.panel_of(&run.piece) else {
        return false;
    };
    let count = panel.outline.len();
    let at = panel
        .outline
        .iter()
        .position(|e| *e == run.edge)
        .unwrap_or(0);
    let before = &panel.outline[(at + count - 1) % count];
    design.seams[seam].kind == SeamKind::Pleat
        && design.steps[..step].iter().any(|s| match &s.operation {
            Operation::Sew { seam } => {
                let runs = design.seams[seam].layers.iter().flat_map(|l| &l.runs);
                runs.into_iter()
                    .any(|r| r.piece == run.piece && r.edge == *before)
            }
            _ => false,
        })
}

/// A way into the work, to turn it or to stuff it through.
pub(crate) struct WayIn<'a> {
    /// A piece of the form that it opens.
    pub piece: &'a str,
    pub gap_mm: f64,
    /// Where it is, for a message.
    pub place: String,
}

pub(crate) struct Work<'a> {
    design: &'a Design,
    pub sewn: BTreeSet<&'a str>,
    pub closed: BTreeSet<&'a str>,
    pub finished: BTreeSet<(&'a str, &'a str)>,
    /// Pieces with the same number are joined.
    group: BTreeMap<&'a str, usize>,
    /// Pieces that something other than a seam holds together, such as a patch and what it lies on.
    ties: Vec<BTreeSet<&'a str>>,
    /// Seams that were sewn with right sides together and not turned since.
    inside_out: BTreeSet<&'a str>,
    /// Seams that were sewn with right sides together, and have them outside since a turn.
    right_out: BTreeSet<&'a str>,
    /// Seams whose right sides a second turn brought back inside.
    turned_back: BTreeSet<&'a str>,
    /// Seams that were reported to end inside out.
    told: BTreeSet<&'a str>,
    /// Edges that were closed by sewing them onto something by hand.
    by_hand: BTreeSet<(&'a str, &'a str)>,
    /// Pieces of work that something was put into, and the seams that were sewn on it after that.
    filled: BTreeSet<&'a str>,
    /// The pieces that were put into others, with those others, and the sides that meet.
    pub nested: Vec<([Vec<&'a str>; 2], Option<Meeting>)>,
    late: BTreeSet<&'a str>,
    /// Pieces that lie flat on others, such as a patch pocket. Their edges are no way into the work.
    pub patches: BTreeSet<&'a str>,
    /// Pieces that lie on each other as one, by a stack or by fusing.
    pub layered: Vec<Vec<&'a str>>,
    /// Two pieces with their right sides outside, since the seam between them was turned.
    pub turned: BTreeSet<[&'a str; 2]>,
    zipped: BTreeSet<&'a str>,
    /// Zips between two seams that were opened.
    unzipped: BTreeSet<&'a str>,
    /// Pieces of work that was stuffed.
    pub stuffed: BTreeSet<&'a str>,
    /// Edges with a cord through their hem.
    threaded: BTreeSet<(&'a str, &'a str)>,
    /// Straps and bows that are ready.
    made: BTreeSet<&'a str>,
}

pub(crate) fn check(design: &Design) -> Vec<Diagnostic> {
    if design.steps.is_empty() {
        let message = "the design has no steps, so the order of work is not checked";
        return vec![
            Diagnostic::warning(Code::StepOrder, message)
                .with_help("list the work with steps([sew(...), ...])"),
        ];
    }
    let mut work = Work::new(design);
    let mut found = Vec::new();
    for (i, step) in design.steps.iter().enumerate() {
        let at = design.source(Kind::Step, &i.to_string());
        found.extend(
            work.apply(&step.operation)
                .into_iter()
                .map(|d| d.at(at.clone())),
        );
    }
    found.extend(work.leftovers());
    found
}

fn out_of_order(message: String) -> Diagnostic {
    Diagnostic::error(Code::StepOrder, message)
}

impl<'a> Work<'a> {
    pub fn new(design: &'a Design) -> Self {
        Self {
            design,
            sewn: BTreeSet::new(),
            closed: BTreeSet::new(),
            finished: BTreeSet::new(),
            group: design
                .pieces
                .keys()
                .zip(0..)
                .map(|(p, i)| (p.as_str(), i))
                .collect(),
            ties: Vec::new(),
            inside_out: BTreeSet::new(),
            right_out: BTreeSet::new(),
            turned_back: BTreeSet::new(),
            told: BTreeSet::new(),
            by_hand: BTreeSet::new(),
            filled: BTreeSet::new(),
            nested: Vec::new(),
            late: BTreeSet::new(),
            patches: BTreeSet::new(),
            layered: Vec::new(),
            turned: BTreeSet::new(),
            zipped: BTreeSet::new(),
            unzipped: BTreeSet::new(),
            stuffed: BTreeSet::new(),
            threaded: BTreeSet::new(),
            made: BTreeSet::new(),
        }
    }

    pub fn apply(&mut self, operation: &'a Operation) -> Vec<Diagnostic> {
        match operation {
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
            Operation::OpenZip { zipper } => {
                self.unzipped.insert(zipper);
                Vec::new()
            }
            Operation::Turn { through } => self.turn(through),
            Operation::Stack { pieces, bare_for } => self.stack(pieces, bare_for.is_some()),
            Operation::SewOn {
                piece, onto, edges, ..
            } => self.sew_on(piece, onto, edges),
            Operation::Fuse { piece, onto } => {
                self.layered.push(vec![piece, onto]);
                self.tie([piece.as_str(), onto.as_str()]);
                Vec::new()
            }
            Operation::Insert { piece, into } => {
                let found = check_pushed(self, piece, into);
                let met = meeting(self, piece, into);
                // A lining stays with its right side in, where it is seen.
                let inner = self.joined_to(piece);
                let seams: Vec<&str> = self.inside_out.iter().copied().collect();
                let of_inner = |s: &&str| self.pieces_of(s).iter().any(|p| inner.contains(p));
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
            Operation::Make { trim } => {
                let is_new = self.made.insert(trim);
                let again = || out_of_order(format!("\"{trim}\" is made a second time"));
                (!is_new).then(again).into_iter().collect()
            }
            Operation::MakeBow { bow } => {
                let Bow {
                    loops, knot, tails, ..
                } = &self.design.bows[bow];
                let parts = [Some(loops), Some(knot), tails.as_ref()]
                    .into_iter()
                    .flatten();
                let found = parts
                    .filter_map(|p| self.unmade(p, "used in a bow"))
                    .collect();
                self.made.insert(bow);
                self.tie(self.parts_of(bow));
                found
            }
            Operation::Attach { what, piece, .. } => match what {
                Attached::Trim { trim: name, .. } | Attached::Bow { bow: name } => {
                    self.tie(self.parts_of(name).into_iter().chain([piece.as_str()]));
                    self.unmade(name, "stitched on").into_iter().collect()
                }
                Attached::Form { piece: form, edges } => self.sew_form_on(form, edges, piece),
            },
            Operation::Thread { trim, through } => self.thread(trim, through),
            Operation::Stuff { through, .. } => self.stuff(through),
            Operation::InsertPad { through, .. } => self.insert_pad(through),
            _ => Vec::new(),
        }
    }

    fn sew(&mut self, name: &'a str) -> Vec<Diagnostic> {
        if self.sewn.contains(name) {
            return vec![out_of_order(format!(
                "seam \"{name}\" is sewn a second time"
            ))];
        }
        let seam = &self.design.seams[name];
        // Both ends of a loop are one strap.
        let caught: BTreeSet<&str> = seam.caught.iter().map(|c| c.trim.as_str()).collect();
        let unmade = caught.iter().filter_map(|c| self.unmade(c, "sewn in"));
        let mut found: Vec<Diagnostic> = unmade.collect();
        found.extend(self.crosses_too_early(name, seam));
        found.extend(self.lies_inside_out(name, seam));
        found.extend(check_seam(self, name, seam));
        found.extend(check_outlines(self, name, seam));
        found.extend(stack::check_seam(self.design, name, seam));
        found.extend(stack::all_one_way(self.design, name, seam));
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
        found.extend(self.caught_inside_out(name));
        found
    }

    pub fn design(&self) -> &'a Design {
        self.design
    }

    /// Whether the right sides are inside the part of the work that a piece is in. `None` for a part
    /// without a seam that was sewn with right sides together.
    pub fn has_right_side_in(&self, piece: &str) -> Option<bool> {
        let part = self.joined_to(piece);
        let holds = |seam: &&str| self.pieces_of(seam).iter().any(|p| part.contains(p));
        if self.inside_out.iter().any(holds) {
            Some(true)
        } else {
            self.right_out.iter().any(holds).then_some(false)
        }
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
                let later = self
                    .design
                    .seams
                    .iter()
                    .filter(|(n, _)| *n != name && !self.sewn.contains(n.as_str()));
                let mut later = later.filter(|(n, s)| {
                    joined_by(self.design, [(n.as_str(), *s)]).has_both(&end, &start)
                });
                // Without one, nothing joins the two edges, which is reported with the seams.
                let Some((other, _)) = later.next() else {
                    continue;
                };
                // Flat layers that are pleated alike can be sewn first and folded as one.
                if self.design.seams[other].kind == SeamKind::Pleat
                    && are_pleated_alike(&paths, here, there)
                {
                    continue;
                }
                let other = pleat_name(self.design, other);
                let message = if here == there {
                    format!(
                        "seam \"{name}\" goes all around {}.{} before \"{other}\" closes it to a ring",
                        here.piece, here.edge
                    )
                } else {
                    format!(
                        "seam \"{name}\" crosses from {}.{} to {}.{} before \"{other}\" joins them",
                        here.piece, here.edge, there.piece, there.edge
                    )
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
        let found = early.chain(self.unmade(trim, "threaded")).collect();
        let edges = through.iter().map(|e| (e.piece.as_str(), e.edge.as_str()));
        self.threaded.extend(edges.clone());
        self.tie(edges.map(|e| e.0).chain(self.parts_of(trim)));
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

    /// The names of the pieces that something is made of: a strap's strip, or a bow's parts.
    fn parts_of(&self, name: &str) -> Vec<&'a str> {
        let bow = self.design.bows.get(name).map_or(Vec::new(), |b| {
            [Some(&b.loops), Some(&b.knot), b.tails.as_ref()]
                .into_iter()
                .flatten()
                .collect()
        });
        let strap = self.design.trims.get_key_value(name).map(|(name, _)| name);
        let names = bow.into_iter().chain(strap).map(String::as_str);
        names.filter(|n| self.design.is_strap(n)).collect()
    }

    /// Reports a strap or a bow of fabric that is used before it is made.
    fn unmade(&self, name: &str, used: &str) -> Option<Diagnostic> {
        let is_bought = |t: &Trim| matches!(t.made, Made::Bought { .. });
        let is_ready =
            self.made.contains(name) || self.design.trims.get(name).is_some_and(is_bought);
        // One that no step makes is told at the end.
        let is_made_later = self.design.steps.iter().any(|s| match &s.operation {
            Operation::Make { trim } => trim == name,
            Operation::MakeBow { bow } => bow == name,
            _ => false,
        });
        (!is_ready && is_made_later).then(|| {
            out_of_order(format!("\"{name}\" is {used} before it is made"))
                .with_help("put the .steps of the strap or bow before this step")
        })
    }

    pub fn pieces_of(&self, seam: &str) -> BTreeSet<&'a str> {
        let layers = &self.design.seams[seam].layers;
        let caught = self.design.seams[seam]
            .caught
            .iter()
            .map(|c| c.trim.as_str());
        let caught = caught.filter(|trim| self.design.is_strap(trim));
        let runs = layers.iter().flat_map(|l| &l.runs);
        runs.map(|r| r.piece.as_str()).chain(caught).collect()
    }

    /// Joins pieces without a seam.
    fn tie(&mut self, pieces: impl IntoIterator<Item = &'a str>) {
        let pieces: BTreeSet<&str> = pieces.into_iter().collect();
        self.join(pieces.iter().copied());
        self.ties.push(pieces);
    }

    fn join(&mut self, pieces: impl IntoIterator<Item = &'a str>) {
        let groups: BTreeSet<usize> = pieces
            .into_iter()
            .filter_map(|p| self.group.get(p).copied())
            .collect();
        let Some(&joined) = groups.first() else {
            return;
        };
        for group in self.group.values_mut().filter(|g| groups.contains(g)) {
            *group = joined;
        }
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
                let message = format!(
                    "{} \"{name}\" is still open when the edge that it runs into is worked",
                    if is_pleat { "pleat" } else { "dart" }
                );
                found.push(out_of_order(message).with_help(format!("sew \"{name}\" first")));
            }
        }
        found
    }

    pub fn joined_to(&self, piece: &str) -> Vec<&'a str> {
        let group = self.group[piece];
        self.group
            .iter()
            .filter(|(_, g)| **g == group)
            .map(|(p, _)| *p)
            .collect()
    }

    /// The pieces that lie flat beside this one, joined to it by seams.
    pub fn beside(&self, piece: &'a str) -> Vec<&'a str> {
        let mut form = BTreeSet::from([piece]);
        let seams = self
            .sewn
            .iter()
            .map(|name| holding(self.design, &self.design.seams[*name]));
        let mut links: Vec<BTreeSet<&str>> = seams.collect();
        while let Some(at) = links.iter().position(|l| !l.is_disjoint(&form)) {
            form.extend(links.swap_remove(at));
        }
        form.into_iter().collect()
    }

    /// The seam that closed the work around a piece last, when no gap and no edge is open any more.
    pub fn shuts_in(&self, piece: &'a str) -> Option<&'a str> {
        let (work, seams) = self.whole_form(piece);
        let is_around = |s: &&&str| self.pieces_of(s).len() > 1;
        if !seams.iter().any(|s| is_around(&s)) || !self.is_shut(&work, &seams) {
            return None;
        }
        let steps = self.design.steps.iter().rev();
        let sewn = steps.filter_map(|s| match &s.operation {
            Operation::Sew { seam } => seams.get(seam.as_str()).copied(),
            _ => None,
        });
        sewn.into_iter().next()
    }

    /// The pieces that make one form with this one, which is turned and stuffed as one.
    pub fn form_of(&self, piece: &'a str) -> BTreeSet<&'a str> {
        let seams = self
            .sewn
            .iter()
            .map(|name| holding(self.design, &self.design.seams[*name]));
        let mut links: Vec<BTreeSet<&str>> = self.ties.iter().cloned().chain(seams).collect();
        let mut form = BTreeSet::from([piece]);
        while let Some(at) = links.iter().position(|l| !l.is_disjoint(&form)) {
            form.extend(links.swap_remove(at));
        }
        form
    }

    /// The sewn seams that make a form.
    fn seams_of(&self, form: &BTreeSet<&str>) -> BTreeSet<&'a str> {
        let is_own = |s: &&&str| {
            holding(self.design, &self.design.seams[**s])
                .iter()
                .any(|p| form.contains(p))
        };
        self.sewn.iter().filter(is_own).copied().collect()
    }

    /// The form of a piece with all that is turned and stuffed with it, and its seams. A layer that
    /// only lies in the seams of others, such as batting, is a part of their form.
    fn whole_form(&self, piece: &'a str) -> (Vec<&'a str>, BTreeSet<&'a str>) {
        let form = self.form_of(piece);
        let seams = self.seams_of(&form);
        let joined = self.joined_to(piece);
        if seams.is_empty() {
            let is_in_work = |s: &&&str| self.pieces_of(s).iter().any(|p| joined.contains(p));
            let seams = self.sewn.iter().filter(is_in_work).copied().collect();
            return (joined, seams);
        }
        let is_part = |p: &&str| form.contains(p) || self.seams_of(&self.form_of(p)).is_empty();
        (joined.into_iter().filter(is_part).collect(), seams)
    }

    /// True when no gap and no edge of a form is open.
    fn is_shut(&self, work: &[&'a str], seams: &BTreeSet<&str>) -> bool {
        let is_gap = |name: &&&str| {
            self.design.seams[**name].opening.is_some() && !self.closed.contains(*name)
        };
        !seams.iter().any(|name| is_gap(&name))
            && self.open_edges(work).is_empty()
            && self.folded_bands(work).is_empty()
    }

    /// Reports a limb that a seam has just shut while its right sides are inside. The seam holds its
    /// open end, so it is not turned with the rest of the work.
    fn caught_inside_out(&mut self, name: &str) -> Vec<Diagnostic> {
        let seam = &self.design.seams[name];
        let holding = holding(self.design, seam);
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut found = Vec::new();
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
            let limb: Vec<&str> = form.into_iter().collect();
            let message = format!(
                "{} is caught in seam \"{name}\" inside out: nothing of it is open after that, and its right sides are inside at seam \"{}\"",
                limb.join(" + "),
                pockets.join("\", \"")
            );
            found.push(Diagnostic::error(Code::NoWayToTurn, message).with_help(
                "turn() it through its open end before this seam. It is not turned together with what it hangs on",
            ));
        }
        found
    }

    /// Reports work that has just lost its last way out while its right sides are inside.
    fn sealed(&mut self, seam: &str) -> Vec<Diagnostic> {
        let Some(run) = self.design.seams[seam].layers[0].runs.first() else {
            return Vec::new();
        };
        let (work, seams) = self.whole_form(&run.piece);
        if !self.is_shut(&work, &seams) {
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

    /// Pieces that are double with both edges in one seam at the end of the work, such as a rib cuff
    /// that is folded, or the two rings of a brim. The work stays open through them.
    pub fn folded_bands(&self, work: &[&'a str]) -> BTreeSet<&'a str> {
        let bands = self.sewn.iter().flat_map(|name| self.band_of(name));
        bands.filter(|band| work.contains(band)).collect()
    }

    /// The pieces of the band that a seam holds by both edges. None in most seams.
    fn band_of(&self, seam: &str) -> BTreeSet<&'a str> {
        let layers = &self.design.seams[seam].layers;
        let is_band = |band: &BTreeSet<&str>| {
            let is_own = |l: &Layer| l.runs.iter().all(|r| band.contains(r.piece.as_str()));
            let own: Vec<bool> = layers.iter().map(is_own).collect();
            let is_beside = own.windows(2).any(|pair| pair == [true, true]);
            // Between two other layers it is a flap.
            let is_outside = own.first() != own.last();
            let is_apart = layers
                .iter()
                .zip(&own)
                .all(|(l, own)| *own || !l.runs.iter().any(|r| band.contains(r.piece.as_str())));
            is_beside && is_outside && is_apart && own.iter().filter(|o| **o).count() == 2
        };
        let single = self
            .pieces_of(seam)
            .into_iter()
            .map(|p| BTreeSet::from([p]));
        let double = [layers.first(), layers.last()].into_iter().flatten();
        let double = double.filter_map(|layer| self.ring_around(seam, layer));
        single.chain(double).find(is_band).unwrap_or_default()
    }

    /// The pieces of a layer, when they are sewn to a ring, with all that hangs on them but for `seam`.
    fn ring_around(&self, seam: &str, layer: &'a Layer) -> Option<BTreeSet<&'a str>> {
        let ring: BTreeSet<&str> = layer.runs.iter().map(|r| r.piece.as_str()).collect();
        let others = || self.sewn.iter().filter(|n| **n != seam);
        let seams = others().map(|n| self.pieces_of(n));
        if seams.filter(|pieces| pieces.is_subset(&ring)).count() < ring.len() {
            return None;
        }
        let mut all = ring;
        loop {
            let count = all.len();
            for name in others() {
                let pieces = self.pieces_of(name);
                if !pieces.is_disjoint(&all) {
                    all.extend(pieces);
                }
            }
            if all.len() == count {
                return Some(all);
            }
        }
    }

    /// Edges that are not sewn all along. The ends of a strap are no way into the work.
    pub fn open_edges(&self, work: &[&str]) -> Vec<EdgeName> {
        let flaps = self.flaps(work);
        let is_body = |p: &&&str| {
            !self.design.is_strap(p) && !flaps.contains(**p) && !self.patches.contains(**p)
        };
        let bodies = work.iter().filter(is_body);
        let edges = |piece: &&str| {
            let piece = (*piece).to_owned();
            // Between the legs of a dart there is fabric.
            let outline = self.design.panel_of(&piece).map(|panel| {
                let is_leg = |e: &&String| panel.darts.values().any(|d| d.legs.contains(e));
                panel
                    .outline
                    .iter()
                    .filter(|e| !is_leg(e))
                    .cloned()
                    .collect::<Vec<_>>()
            });
            let name = move |edge| EdgeName {
                piece: piece.clone(),
                edge,
            };
            outline
                .unwrap_or_default()
                .into_iter()
                .map(name)
                .collect::<Vec<_>>()
        };
        let is_open = |e: &EdgeName| {
            open_length(self.design, &e.piece, &e.edge, &self.sewn) > 0.5
                && !self.by_hand.contains(&(e.piece.as_str(), e.edge.as_str()))
        };
        bodies.flat_map(edges).filter(is_open).collect()
    }

    /// Pieces that hang on the work without closing it, such as a flap in the seam between a front
    /// and a back. Their seams hold two other layers together without them.
    fn flaps(&self, work: &[&'a str]) -> BTreeSet<&'a str> {
        let mut flaps: BTreeSet<&str> = BTreeSet::new();
        for piece in work.iter().copied() {
            let is_in = |name: &&&str| self.pieces_of(name).contains(piece);
            let mut seams = self
                .sewn
                .iter()
                .filter(is_in)
                .map(|n| &self.design.seams[*n])
                .peekable();
            let has_others = |seam: &Seam| {
                let layers = seam.layers.iter();
                let holds = |r: &EdgeRun| r.piece != piece && !flaps.contains(r.piece.as_str());
                layers.filter(|l| l.runs.iter().any(holds)).count() >= 2
            };
            let is_flap =
                seams.peek().is_some() && seams.all(|s| !s.kind.is_within_piece() && has_others(s));
            if is_flap {
                flaps.insert(piece);
            }
        }
        flaps
    }

    /// The seams among some that make a pocket or a tube of the work with its right sides inside. A
    /// seam between two pieces that can be opened flat is none.
    fn pockets(&self, work: &[&str], among: &BTreeSet<&'a str>) -> Vec<&'a str> {
        let inside = self.inside_out.intersection(among).copied().collect();
        self.forms(work, &inside)
    }

    /// The seams that make a pocket or a tube of the work, turned or not, with either sides together.
    pub fn closed_forms(&self, work: &[&str]) -> Vec<&'a str> {
        let is_facing = |name: &&&str| {
            let seam = &self.design.seams[**name];
            !seam.kind.is_within_piece() && facing(self.design, seam).is_some()
        };
        let sewn = self.sewn.iter().filter(is_facing).copied().collect();
        self.forms(work, &sewn)
    }

    fn forms(&self, work: &[&str], among: &BTreeSet<&'a str>) -> Vec<&'a str> {
        /// A seam that turns by more than this goes around the work.
        const AROUND_DEG: f64 = 135.0;
        /// Less is enough where both pieces turn the same way, as at the tip of a triangle.
        const TIP_DEG: f64 = 100.0;
        let mut turns: BTreeMap<[&str; 2], (f64, BTreeSet<&'a str>)> = BTreeMap::new();
        // A folded band turns away from the work by itself.
        for name in among.iter().filter(|n| self.band_of(n).is_empty()).copied() {
            let seam = &self.design.seams[name];
            let Some([below, above]) = facing(self.design, seam) else {
                continue;
            };
            let paths = paths(self.design, seam);
            let is_in_work = |leg: &&Leg| work.contains(&leg.run.piece.as_str());
            for leg in paths[below].legs.iter().filter(is_in_work) {
                let middle = f64::midpoint(leg.begin, leg.end);
                if let Some(other) = paths[above].leg_at(middle) {
                    let mut pair = [leg.run.piece.as_str(), other.run.piece.as_str()];
                    pair.sort_unstable();
                    let (_, seams) = turns.entry(pair).or_default();
                    seams.insert(name);
                }
            }
        }
        let all: Vec<Stretch> = among
            .iter()
            .flat_map(|n| stretches(self.design, n, &self.design.seams[*n]))
            .collect();
        let sides = sides(self.design, &all);
        for (pair, (around, seams)) in &mut turns {
            let shared: Vec<_> = sides.iter().filter(|s| s.pieces == *pair).collect();
            let has_tip = shared.iter().enumerate().any(|(i, a)| {
                shared[i + 1..].iter().any(|b| {
                    let [one, other] = [0, 1].map(|k| turn(a.directions[k], b.directions[k]));
                    one.abs() > TIP_DEG && (one - other).abs() < 45.0
                })
            });
            *around = if pair[0] == pair[1] || has_tip {
                360.0
            } else {
                self.turn_along(pair[0], pair[1], seams)
            };
        }
        let around = turns.into_values().filter(|(turn, _)| *turn > AROUND_DEG);
        let seams: BTreeSet<&str> = around.flat_map(|(_, seams)| seams).collect();
        seams.into_iter().collect()
    }

    /// How far the directions of a piece's edges differ where it is sewn to another, in degrees.
    fn turn_along(&self, piece: &str, other: &str, seams: &BTreeSet<&str>) -> f64 {
        let Some(panel) = self.design.panel_of(piece) else {
            return 0.0;
        };
        let is_shared = |edge: &String| {
            seams.iter().any(|name| {
                let layers = &self.design.seams[*name].layers;
                let runs = || layers.iter().flat_map(|l| &l.runs);
                runs().any(|r| r.piece == piece && r.edge == *edge)
                    && runs().any(|r| r.piece == other)
            })
        };
        let shared = panel.outline.iter().filter(|e| is_shared(e));
        let shapes = shared.filter_map(|e| EdgeShape::new(panel, panel.edges.get(e)?));
        let directions: Vec<_> = shapes.flat_map(|s| s.end_directions).collect();
        let pairs = directions
            .iter()
            .flat_map(|a| directions.iter().map(move |b| (a, b)));
        let between = pairs.map(|(a, b)| a.cross(*b).atan2(a.dot(*b)).abs().to_degrees());
        between.fold(0.0, f64::max)
    }

    /// What the stuffing fills that goes into the form of a piece: neither what only hangs on it, nor
    /// patches, nor a limb that was stuffed before.
    fn volume_mm3(&self, piece: &'a str) -> Option<f64> {
        let form = self.form_of(piece);
        let (form, _) = if self.seams_of(&form).is_empty() {
            self.whole_form(piece)
        } else {
            (form.into_iter().collect(), BTreeSet::new())
        };
        let around = |p: &&&str| !self.patches.contains(**p);
        let around: Vec<&str> = form.iter().filter(around).copied().collect();
        let is_empty = |p: &&&str| !self.stuffed.contains(**p);
        let empty: Vec<&str> = around.iter().filter(is_empty).copied().collect();
        volume_mm3(self.design, if empty.is_empty() { around } else { empty })
    }

    /// The way that a step goes into the work, and the volume there. `None` when there is none.
    /// The pieces that seams alone hold together with one.
    pub fn sewn_to(&self, piece: &'a str) -> Vec<&'a str> {
        let mut found = BTreeSet::from([piece]);
        loop {
            let count = found.len();
            for name in &self.sewn {
                let pieces = self.pieces_of(name);
                if !pieces.is_disjoint(&found) {
                    found.extend(pieces);
                }
            }
            if found.len() == count {
                return found.into_iter().collect();
            }
        }
    }

    pub fn way(&self, through: &'a Target) -> Option<(WayIn<'a>, Option<f64>)> {
        let way = self.way_in(through, "reached").ok()?;
        let volume_mm3 = self.volume_mm3(way.piece);
        Some((way, volume_mm3))
    }

    /// The forms in the work of a piece that were stuffed, apart from its own.
    pub fn stuffed_limbs(&self, piece: &'a str) -> Vec<Vec<&'a str>> {
        let mut left: BTreeSet<&str> = self.joined_to(piece).into_iter().collect();
        left.retain(|p| self.stuffed.contains(p));
        for own in self.form_of(piece) {
            left.remove(own);
        }
        let mut out = Vec::new();
        while let Some(limb) = left.first().copied() {
            let form = self.form_of(limb);
            left.retain(|p| !form.contains(p));
            out.push(form.into_iter().collect());
        }
        out
    }

    /// The stuffed pieces that a seam catches between its outer layers.
    pub fn stuffed_in(&self, name: &str) -> Vec<&'a str> {
        let seam = &self.design.seams[name];
        let holding = holding(self.design, seam);
        let pieces = seam.layers.iter().flat_map(|l| &l.runs);
        let pieces: BTreeSet<&str> = pieces.map(|r| r.piece.as_str()).collect();
        let is_it = |p: &&str| self.stuffed.contains(p) && !holding.contains(p);
        pieces.into_iter().filter(is_it).collect()
    }

    /// `done` says what happens through it, such as "turned".
    fn way_in(&self, through: &'a Target, done: &str) -> Result<WayIn<'a>, Diagnostic> {
        let refuse = |message: String, help: &str| {
            Err(Diagnostic::error(Code::NoWayToTurn, message).with_help(help))
        };
        Ok(match through {
            Target::Seam { seam } => {
                let definition = &self.design.seams[seam];
                let Some((start, end)) = definition.opening else {
                    return refuse(
                        format!("the work is {done} through seam \"{seam}\", which has no opening"),
                        "give the seam an opening, such as opening = (30 * pct, 70 * pct)",
                    );
                };
                if !self.sewn.contains(seam.as_str()) {
                    return refuse(
                        format!(
                            "the work is {done} through seam \"{seam}\" before that seam is sewn"
                        ),
                        "sew the seam first, or use the open edge",
                    );
                }
                if self.closed.contains(seam.as_str()) {
                    return refuse(
                        format!(
                            "the work is {done} through seam \"{seam}\" after its opening is closed"
                        ),
                        "do it before close()",
                    );
                }
                let layer = &definition.layers[0];
                let gap = (end - start) * paths(self.design, definition)[0].length_mm;
                WayIn {
                    piece: layer.runs[0].piece.as_str(),
                    gap_mm: gap,
                    place: format!("seam \"{seam}\""),
                }
            }
            Target::Edges { edges } => {
                let open = |e: &EdgeName| open_length(self.design, &e.piece, &e.edge, &self.sewn);
                let named: f64 = edges.iter().map(open).sum();
                // Laid flat, an opening is half as wide as it is around.
                let around: f64 = self.open_around(edges).iter().map(open).sum();
                let gap = if named < 0.5 {
                    named
                } else {
                    named.max(around / 2.0)
                };
                let name = edge_names(self.design, edges).join(" + ");
                let whole =
                    |e: &EdgeName| open_length(self.design, &e.piece, &e.edge, &BTreeSet::new());
                let bands = self.folded_bands(&self.joined_to(&edges[0].piece));
                let gap = if gap < 0.5 && edges.iter().all(|e| bands.contains(e.piece.as_str())) {
                    // Through the fold of a band, which is as wide as its edge when it lies flat.
                    let layer = self.sewn.iter().flat_map(|n| &self.design.seams[*n].layers);
                    let is_own = |r: &EdgeRun, e: &EdgeName| r.piece == e.piece && r.edge == e.edge;
                    let mut layer = layer.filter(|l| l.runs.iter().any(|r| is_own(r, &edges[0])));
                    let runs = layer.next().map_or_default(|l| &l.runs[..]);
                    let around = runs
                        .iter()
                        .map(|r| open_length(self.design, &r.piece, &r.edge, &BTreeSet::new()));
                    around.sum::<f64>().max(edges.iter().map(whole).sum()) / 2.0
                } else {
                    gap
                };
                if gap < 0.5 {
                    let message =
                        format!("the work is {done} through {name}, which is already sewn shut");
                    let help = match self.gap_on(edges) {
                        Some(seam) => format!(
                            "name the seam, whose opening is still there: through = \"{seam}\""
                        ),
                        None => "do it before that seam, or leave an opening in it".to_owned(),
                    };
                    return refuse(message, &help);
                }
                WayIn {
                    piece: edges[0].piece.as_str(),
                    gap_mm: gap,
                    place: name,
                }
            }
            Target::Piece { piece } => {
                return refuse(
                    format!("the work is {done} through piece \"{piece}\""),
                    "name a seam with an opening, or an edge that is still open",
                );
            }
        })
    }

    /// A sewn seam with an opening that is not closed yet, on one of these edges.
    fn gap_on(&self, edges: &[EdgeName]) -> Option<&'a str> {
        let has_it = |seam: &&&str| {
            let runs = self.design.seams[**seam]
                .layers
                .iter()
                .flat_map(|l| &l.runs);
            let mut runs = runs.filter(|r| {
                let is_it = |e: &&EdgeName| e.piece == r.piece && e.edge == r.edge;
                edges.iter().any(|e| is_it(&e))
            });
            self.design.seams[**seam].opening.is_some()
                && !self.closed.contains(*seam)
                && runs.next().is_some()
        };
        self.sewn.iter().find(has_it).copied()
    }

    /// The open edges that run on from some others, over the seams that are sewn.
    fn open_around(&self, edges: &[EdgeName]) -> Vec<EdgeName> {
        let sewn = self.sewn.iter().map(|n| (*n, &self.design.seams[*n]));
        let joined = joined_by(self.design, sewn);
        let corners = |e: &EdgeName| -> Option<[String; 2]> {
            let edge = self.design.panel_of(&e.piece)?.edges.get(&e.edge)?;
            Some([&edge.from, &edge.to].map(|corner| format!("{}.{corner}", e.piece)))
        };
        let meets = |a: &EdgeName, b: &EdgeName| {
            let (Some(a), Some(b)) = (corners(a), corners(b)) else {
                return false;
            };
            a.iter()
                .any(|p| b.iter().any(|q| p == q || joined.has_both(p, q)))
        };
        let work = self.joined_to(&edges[0].piece);
        let mut left = self.open_edges(&work);
        let mut out: Vec<EdgeName> = edges.to_vec();
        left.retain(|e| !out.contains(e));
        while let Some(at) = left.iter().position(|e| out.iter().any(|o| meets(e, o))) {
            out.push(left.swap_remove(at));
        }
        out
    }

    /// A zip that some seams hold by both of its sides, and that is closed.
    fn shut_zip(&self, seams: &BTreeSet<&str>) -> Option<&'a str> {
        let held = |zipper: &str| {
            let zips = seams
                .iter()
                .filter_map(|s| self.design.seams[*s].zip.as_ref());
            zips.filter(|z| z.zipper == zipper).count()
        };
        let mut zips = self.design.zippers.keys().map(String::as_str);
        zips.find(|z| held(z) > 1 && !self.unzipped.contains(z))
    }

    fn turn(&mut self, through: &'a Target) -> Vec<Diagnostic> {
        let piece = match self.way_in(through, "turned") {
            Err(refused) => return vec![refused],
            Ok(way) => way.piece,
        };
        let (work, seams) = self.whole_form(piece);
        let mut found = Vec::new();
        if let (Target::Seam { seam }, Some(zipper)) = (through, self.shut_zip(&seams)) {
            let message = format!(
                "the work is turned through seam \"{seam}\" while \"{zipper}\" is closed, and what lies behind it cannot be pulled out"
            );
            found.push(Diagnostic::error(Code::NoWayToTurn, message).with_help(format!(
                "open the zip after it is sewn in, and before the seams that close the work: open_zip({zipper})"
            )));
        }
        let inside: Vec<&str> = seams.intersection(&self.inside_out).copied().collect();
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

    fn stack(&mut self, pieces: &'a [String], is_bare: bool) -> Vec<Diagnostic> {
        let found = stack::check(self, self.design, pieces, is_bare);
        let names = || pieces.iter().map(String::as_str);
        self.layered.push(names().collect());
        self.tie(names());
        found
    }

    fn stuff(&mut self, through: &'a Target) -> Vec<Diagnostic> {
        match self.fill(through, "stuffed") {
            Ok(work) => {
                self.stuffed.extend(work);
                Vec::new()
            }
            Err(found) => found,
        }
    }

    fn insert_pad(&self, through: &'a Target) -> Vec<Diagnostic> {
        let work = match self.fill(through, "filled") {
            Ok(work) => work,
            Err(found) => return found,
        };
        if !self.closed_forms(&work).is_empty() {
            return Vec::new();
        }
        let message = format!(
            "{} is still flat, and nothing holds the pad in it",
            work.join(" + ")
        );
        vec![
            Diagnostic::error(Code::Stuffing, message)
                .with_help("sew the cover up first, but for the way in, and turn() it"),
        ]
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
        if !open.is_empty() {
            let message = format!(
                "the stuffing falls out of {}, which no seam closes",
                edge_names(self.design, &open).join(" + ")
            );
            found.push(
                Diagnostic::warning(Code::Stuffing, message)
                    .with_help("close it with a seam. The open end of a limb can also be sewn on by hand, with attach()")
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
        let straps = self
            .design
            .trims
            .iter()
            .filter(|(_, t)| !matches!(t.made, Made::Bought { .. }));
        for name in straps.map(|(name, _)| name).chain(self.design.bows.keys()) {
            if !self.made.contains(name.as_str()) {
                let at = self.design.source(Kind::Trim, name);
                let message = format!("no step makes \"{name}\"");
                found.push(
                    out_of_order(message)
                        .with_help(format!("add {name}.steps to the steps"))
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
