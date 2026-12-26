//! Checks on the order of work.
//!
//! The steps are played through on a record of which seams are sewn, which openings are
//! closed, and which pieces hang together. This finds steps that cannot be done and work that
//! is left over. It does not know whether a seam can still be reached under a presser foot.

use std::collections::{BTreeMap, BTreeSet};

use seamwright_model::{
    Code, Design, Diagnostic, EdgeName, Face, Kind, Operation, SeamKind, Target,
};

use crate::check::open_length;
use crate::path::{edge_names, paths};

/// About the width of a hand. The narrowest gap that work can be pulled through also depends
/// on its bulk, so this is a rule of thumb.
const HAND_MM: f64 = 75.0;

struct Work<'a> {
    design: &'a Design,
    sewn: BTreeSet<&'a str>,
    closed: BTreeSet<&'a str>,
    finished: BTreeSet<(&'a str, &'a str)>,
    /// Pieces with the same number are joined.
    group: BTreeMap<&'a str, usize>,
    turned: BTreeSet<&'a str>,
}

pub(crate) fn check(design: &Design) -> Vec<Diagnostic> {
    if design.steps.is_empty() {
        let message = "the design has no steps, so the order of work is not checked";
        return vec![
            Diagnostic::warning(Code::StepOrder, message)
                .with_help("list the work with steps([sew(...), ...])"),
        ];
    }
    let mut work = Work {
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
        turned: BTreeSet::new(),
    };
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
    fn apply(&mut self, operation: &'a Operation) -> Vec<Diagnostic> {
        match operation {
            Operation::Sew { seam } => {
                if !self.sewn.insert(seam) {
                    return vec![out_of_order(format!(
                        "seam \"{seam}\" is sewn a second time"
                    ))];
                }
                self.join(seam);
                self.sealed(seam)
            }
            Operation::Close { seam } => {
                if self.design.seams[seam].opening.is_none() {
                    return vec![out_of_order(format!(
                        "seam \"{seam}\" has no opening to close"
                    ))];
                }
                if !self.sewn.contains(seam.as_str()) {
                    return vec![out_of_order(format!(
                        "the opening of seam \"{seam}\" is closed before the seam is sewn"
                    ))];
                }
                if !self.closed.insert(seam) {
                    return vec![out_of_order(format!(
                        "the opening of seam \"{seam}\" is closed a second time"
                    ))];
                }
                self.sealed(seam)
            }
            Operation::Turn { through } => self.turn(through),
            Operation::Finish { edges } => {
                self.finished
                    .extend(edges.iter().map(|e| (e.piece.as_str(), e.edge.as_str())));
                let has_none =
                    |e: &&EdgeName| !self.design.pieces[&e.piece].finishes.contains_key(&e.edge);
                let bare: Vec<EdgeName> = edges.iter().filter(has_none).cloned().collect();
                let names = edge_names(self.design, &bare).into_iter();
                names
                    .map(|n| out_of_order(format!("{n} is worked, but has no finish")))
                    .collect()
            }
            Operation::Press { target } | Operation::Topstitch { target } => match target {
                Target::Seam { seam } if !self.sewn.contains(seam.as_str()) => {
                    vec![out_of_order(format!(
                        "seam \"{seam}\" is worked before it is sewn"
                    ))]
                }
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    fn pieces_of(&self, seam: &str) -> BTreeSet<&'a str> {
        let layers = &self.design.seams[seam].layers;
        layers
            .iter()
            .flat_map(|l| &l.runs)
            .map(|r| r.piece.as_str())
            .collect()
    }

    fn join(&mut self, seam: &str) {
        let pieces = self.pieces_of(seam);
        let groups: BTreeSet<usize> = pieces.iter().map(|p| self.group[p]).collect();
        let Some(&joined) = groups.first() else {
            return;
        };
        for group in self.group.values_mut().filter(|g| groups.contains(g)) {
            *group = joined;
        }
    }

    fn joined_to(&self, piece: &str) -> Vec<&'a str> {
        let group = self.group[piece];
        self.group
            .iter()
            .filter(|(_, g)| **g == group)
            .map(|(p, _)| *p)
            .collect()
    }

    /// Reports work that has just lost its last way out while its right sides are inside.
    fn sealed(&self, seam: &str) -> Vec<Diagnostic> {
        let Some(piece) = self.pieces_of(seam).into_iter().next() else {
            return Vec::new();
        };
        let work = self.joined_to(piece);
        let is_in_work = |s: &str| self.pieces_of(s).iter().any(|p| work.contains(p));
        let mut seams = self
            .sewn
            .iter()
            .filter(|s| is_in_work(s))
            .map(|s| (*s, &self.design.seams[*s]));
        let gap_left = seams
            .clone()
            .any(|(n, s)| s.opening.is_some() && !self.closed.contains(n));
        let right_sides_in = seams.any(|(_, s)| {
            s.kind != SeamKind::Dart && s.layers.iter().any(|l| l.face == Face::Down)
        });
        let edge_open = work.iter().any(|p| {
            let panel = self.design.panel_of(p);
            panel.is_some_and(|panel| {
                panel
                    .outline
                    .iter()
                    .any(|e| open_length(self.design, p, e, &self.sewn) > 0.5)
            })
        });
        if gap_left || edge_open || !right_sides_in || work.iter().any(|p| self.turned.contains(p))
        {
            return Vec::new();
        }
        vec![
            Diagnostic::error(
                Code::NoWayToTurn,
                format!("after this step nothing is open, and the work around \"{piece}\" was never turned right side out"),
            )
            .with_help("give one seam an opening, then turn() through it before close()"),
        ]
    }

    fn turn(&mut self, through: &'a Target) -> Vec<Diagnostic> {
        let refuse = |message: String, help: &str| {
            vec![Diagnostic::error(Code::NoWayToTurn, message).with_help(help)]
        };
        let (piece, gap, place) = match through {
            Target::Seam { seam } => {
                let definition = &self.design.seams[seam];
                let Some((start, end)) = definition.opening else {
                    return refuse(
                        format!("the work is turned through seam \"{seam}\", which has no opening"),
                        "give the seam an opening, such as opening = (30 * pct, 70 * pct)",
                    );
                };
                if !self.sewn.contains(seam.as_str()) {
                    return refuse(
                        format!(
                            "the work is turned through seam \"{seam}\" before that seam is sewn"
                        ),
                        "sew the seam first, or turn through the open edge",
                    );
                }
                if self.closed.contains(seam.as_str()) {
                    return refuse(
                        format!(
                            "the work is turned through seam \"{seam}\" after its opening is closed"
                        ),
                        "turn before close()",
                    );
                }
                let layer = &definition.layers[0];
                let gap = (end - start) * paths(self.design, definition)[0].length_mm;
                (
                    layer.runs[0].piece.as_str(),
                    gap,
                    format!("seam \"{seam}\""),
                )
            }
            Target::Edges { edges } => {
                let open = |e: &EdgeName| open_length(self.design, &e.piece, &e.edge, &self.sewn);
                let gap = edges.iter().map(open).sum();
                let name = edge_names(self.design, edges).join(" + ");
                if gap < 0.5 {
                    return refuse(
                        format!("the work is turned through {name}, which is already sewn shut"),
                        "turn before that seam, or leave an opening in it",
                    );
                }
                (edges[0].piece.as_str(), gap, name)
            }
            Target::Piece { piece } => {
                return refuse(
                    format!("the work is turned through piece \"{piece}\""),
                    "name a seam with an opening, or an edge that is still open",
                );
            }
        };
        let joined = self.joined_to(piece);
        self.turned.extend(joined);
        if gap < HAND_MM {
            let message = format!("the gap in {place} is {gap:.0} mm, narrower than a hand");
            return vec![
                Diagnostic::warning(Code::SmallOpening, message)
                    .with_help(format!("{HAND_MM:.0} mm or more is easier to turn through")),
            ];
        }
        Vec::new()
    }

    fn leftovers(&self) -> Vec<Diagnostic> {
        let mut found = Vec::new();
        for (name, seam) in &self.design.seams {
            let at = self.design.source(Kind::Seam, name);
            if !self.sewn.contains(name.as_str()) {
                found.push(out_of_order(format!("no step sews seam \"{name}\"")).at(at));
            } else if seam.opening.is_some() && !self.closed.contains(name.as_str()) {
                let message = format!("no step closes the opening of seam \"{name}\"");
                found.push(Diagnostic::warning(Code::StepOrder, message).at(at));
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
