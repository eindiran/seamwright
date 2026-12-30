//! Searches for an order of steps. The work is played through, as it is for a check, and of all orders that are followed at
//! a time only those with the fewest troubles go on.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use crate::sewability::rate_quickly;
use crate::sewability::spread::Outlines;
use crate::work::Work;
use crate::work::order::check;
use crate::work::plan::{Proposal, Proposed};
use crate::{Attached, Design, Diagnostic, Operation, Severity, Smocking, Target};

/// How bad some findings are together.
pub(super) fn trouble(findings: &[Diagnostic]) -> f64 {
    let of = |d: &Diagnostic| match d.severity {
        Severity::Error => 1000.0,
        Severity::Warning => 100.0,
        Severity::Note => 4.0,
    };
    findings.iter().map(of).sum()
}

/// Some steps in the best order that is found.
pub(super) fn ordered(design: &Design, all: Vec<Proposed>) -> Proposal {
    /// So many orders are followed at a time, and so many more that keep the author's own order. With those, a proposal is
    /// not worse than what the design has.
    const WAYS: usize = 7;
    const OWN: usize = 3;
    // Words belong to what comes before them.
    let mut units: Vec<Vec<Proposed>> = Vec::new();
    for one in all {
        match units.last_mut() {
            Some(unit) if one.step.operation == Operation::Manual => unit.push(one),
            _ => units.push(vec![one]),
        }
    }
    let count = units.len();
    let outlines = Outlines::new(design);
    let waiting = waiting(&units);
    let mut ways: Vec<(Vec<usize>, f64)> = vec![(Vec::new(), 0.0)];
    for _ in 0..count {
        // The best way to each set of steps that are done, and the best one that keeps the author's order.
        let mut next: BTreeMap<(bool, Vec<usize>), (Vec<usize>, f64)> = BTreeMap::new();
        for (done, cost) in &ways {
            for (unit, more) in after(design, &outlines, &units, &waiting, done) {
                let mut order = done.clone();
                order.push(unit);
                let mut set = order.clone();
                set.sort_unstable();
                let key = (is_own(&units, &order), set);
                let cost = cost + more;
                let known = next.get(&key).map_or(f64::INFINITY, |(_, cost)| *cost);
                if cost < known {
                    next.insert(key, (order, cost));
                }
            }
        }
        let mut found: Vec<_> = next.into_iter().collect();
        found.sort_by(|a, b| a.1.1.total_cmp(&b.1.1));
        let rest = found.split_off(found.len().min(WAYS));
        let own = rest.into_iter().filter(|((is_own, _), _)| *is_own);
        let kept = found.into_iter().chain(own.take(OWN));
        ways = kept.map(|(_, way)| way).collect();
    }
    let proposals = ways.into_iter().map(|(order, cost)| {
        let steps: Vec<Proposed> = order.iter().flat_map(|unit| units[*unit].clone()).collect();
        let mut done = design.clone();
        done.steps = steps.iter().map(|one| one.step.clone()).collect();
        let findings = check(&done, true);
        (trouble(&findings), cost, Proposal { steps, findings })
    });
    let best = proposals.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    best.map_or_else(
        || Proposal {
            steps: Vec::new(),
            findings: Vec::new(),
        },
        |(.., proposal)| proposal,
    )
}

/// Whether the author's steps come in the author's order, wherever new ones come between them.
fn is_own(units: &[Vec<Proposed>], order: &[usize]) -> bool {
    let given = order.iter().filter(|unit| units[**unit][0].was.is_some());
    given.zip(0..).all(|(unit, place)| *unit == place)
}

/// The units of steps that each one has to wait for, whatever the design is.
fn waiting(units: &[Vec<Proposed>]) -> Vec<Vec<usize>> {
    let operations: Vec<&Operation> = units.iter().map(|unit| operation(unit)).collect();
    let holds =
        |target: &Target, name: &str| matches!(target, Target::Seam { seam } if seam == name);
    let waits = |later: &Operation, first: &Operation| match (later, first) {
        // A seam is sewn before anything else is done with it, and its gap is used before it is closed.
        (
            Operation::Close { seam } | Operation::Zip { seam, .. },
            Operation::Sew { seam: sewn },
        ) => seam == sewn,
        (
            Operation::Turn { through: on }
            | Operation::Stuff { through: on, .. }
            | Operation::Press { target: on }
            | Operation::Topstitch { target: on },
            Operation::Sew { seam },
        ) => holds(on, seam),
        (
            Operation::Close { seam },
            Operation::Turn { through } | Operation::Stuff { through, .. },
        ) => holds(through, seam),
        // A pocket is hemmed, sewn on, and then divided. A cord goes through a hem that is there.
        (Operation::SewOn { piece, .. }, Operation::Finish { edges }) => {
            edges.iter().any(|e| e.piece == *piece)
        }
        (Operation::Stitch { piece, .. }, Operation::SewOn { piece: on, .. }) => piece == on,
        (Operation::Stitch { piece, .. }, Operation::Stack { pieces }) => pieces.contains(piece),
        (Operation::Thread { through, .. }, Operation::Finish { edges }) => {
            edges.iter().any(|e| through.contains(e))
        }
        (Operation::Stuff { .. }, Operation::Turn { through }) => {
            matches!(later, Operation::Stuff { through: gap, .. } if gap == through)
        }
        _ => false,
    };
    let of = |(i, later): (usize, &&Operation)| {
        let first = operations
            .iter()
            .enumerate()
            .filter(|(j, first)| *j != i && waits(later, first));
        first.map(|(j, _)| j).collect()
    };
    operations.iter().enumerate().map(of).collect()
}

/// The seams that would still be sewn on work that is turned or filled already, and so should come first.
fn too_soon(work: &Work, operation: &Operation, left: &[&Operation]) -> usize {
    let through = match operation {
        Operation::Turn { through } | Operation::Stuff { through, .. } => through,
        // A seam closes the edges that the work is to be turned through.
        Operation::Sew { seam } => {
            let runs = work.design.seams[seam].layers.iter().flat_map(|l| &l.runs);
            let is_way_in = |other: &&&Operation| match other {
                Operation::Turn {
                    through: Target::Edges { edges },
                }
                | Operation::Stuff {
                    through: Target::Edges { edges },
                    ..
                } => runs.clone().any(|run| {
                    edges
                        .iter()
                        .any(|e| (&e.piece, &e.edge) == (&run.piece, &run.edge))
                }),
                _ => false,
            };
            return left.iter().filter(is_way_in).count();
        }
        _ => return 0,
    };
    let piece = match through {
        Target::Seam { seam } => work
            .design
            .seams
            .get(seam)
            .and_then(|s| s.layers.first())
            .and_then(|l| l.runs.first())
            .map(|run| &run.piece),
        Target::Edges { edges } => edges.first().map(|e| &e.piece),
        _ => None,
    };
    let Some(piece) = piece else {
        return 0;
    };
    let form = work.joined_to(piece);
    let is_alone = |piece: &&&String| work.joined_to(piece).len() == 1;
    let is_of_form = |other: &&&Operation| {
        let Operation::Sew { seam } = other else {
            return false;
        };
        let runs = work.design.seams[seam].layers.iter().flat_map(|l| &l.runs);
        let pieces: BTreeSet<&String> = runs.map(|run| &run.piece).collect();
        let (own, others): (Vec<&&String>, Vec<&&String>) =
            pieces.iter().partition(|p| form.contains(&p.as_str()));
        own.len() > 1 || (own.len() == 1 && others.iter().all(is_alone))
    };
    let later = left.iter().filter(is_of_form).count();
    // Flat work has nothing to turn. That is as bad as a few seams that come too late.
    let is_flat =
        matches!(operation, Operation::Turn { .. }) && work.has_right_side_in(piece) != Some(true);
    later + if is_flat { 3 } else { 0 }
}

/// What each step that is left would cost next.
fn after(
    design: &Design,
    outlines: &Outlines,
    units: &[Vec<Proposed>],
    waiting: &[Vec<usize>],
    done: &[usize],
) -> Vec<(usize, f64)> {
    /// Between a note and a warning: it can be right to turn a part first.
    const SOON: f64 = 30.0;
    let is_done = |unit: &usize| done.contains(unit);
    let mut left: Vec<usize> = (0..units.len()).filter(|unit| !is_done(unit)).collect();
    // Some checks look at the steps that come later, so those that wait for others are asked first.
    left.sort_by_key(|unit| match operation(&units[*unit]) {
        Operation::Stitch { .. } | Operation::Set { .. } => 0,
        Operation::Finish { .. } => 1,
        _ => 2,
    });
    let mut trial = design.clone();
    let steps = done.iter().chain(&left).flat_map(|unit| &units[*unit]);
    trial.steps = steps.map(|one| one.step.clone()).collect();
    let trial = trial;
    let mut work = Work::new(&trial);
    let mut at = 0;
    for unit in done {
        for _ in &units[*unit] {
            work.apply(&trial.steps[at]);
            at += 1;
        }
    }
    let before = done
        .last()
        .map(|unit| touched(design, operation(&units[*unit])));
    // The author's own order is followed to its end, also where it is wrong.
    let given = left.iter().filter(|unit| units[**unit][0].was.is_some());
    let next_own = given.min().filter(|_| is_own(units, done));
    let is_free = |unit: &usize| Some(unit) == next_own || waiting[*unit].iter().all(is_done);
    let is_stuck = !left.iter().any(is_free);
    let operations: Vec<&Operation> = left.iter().map(|unit| operation(&units[*unit])).collect();
    let mut out = Vec::new();
    for unit in &left {
        let start = at;
        at += units[*unit].len();
        if !is_free(unit) && !is_stuck {
            continue;
        }
        let own = operation(&units[*unit]);
        let found = findings(&work, outlines, start..at);
        let soon = too_soon(&work, own, &operations);
        let is_near = before
            .as_ref()
            .is_none_or(|before| !before.is_disjoint(&touched(design, own)));
        // Where it makes no difference to a check, the author's own order stays. Steps that are new come where such a
        // step usually does, with what belongs together side by side.
        let is_first = |other: &&usize| match (units[*unit][0].was, units[**other][0].was) {
            (Some(own), Some(other)) => other < own,
            _ => rank(operation(&units[**other])) < rank(own),
        };
        let passed = left.iter().filter(is_first).count();
        let usual = 0.02 * number(passed) + if is_near { 0.0 } else { 0.01 };
        out.push((*unit, trouble(&found) + SOON * number(soon) + usual));
    }
    out
}

/// What is wrong with some steps that come next.
fn findings(work: &Work, outlines: &Outlines, steps: Range<usize>) -> Vec<Diagnostic> {
    let mut now = work.clone();
    let mut found = Vec::new();
    for index in steps {
        let mut then = now.clone();
        let applied = then.apply(&work.design().steps[index]);
        // What does not work at all needs no rating, which takes most of the time.
        if applied.iter().all(|d| d.severity != Severity::Error) {
            found.extend(rate_quickly(&now, outlines, index));
        }
        found.extend(applied);
        found.extend(then.comes_too_early(index));
        now = then;
    }
    found
}

fn operation(unit: &[Proposed]) -> &Operation {
    &unit[0].step.operation
}

fn number(count: usize) -> f64 {
    u32::try_from(count).map_or(f64::INFINITY, f64::from)
}

/// How late a step usually comes: flat work first, then the seams, and what needs the right side outside at the end.
fn rank(operation: &Operation) -> u32 {
    match operation {
        Operation::Smock(_) | Operation::Manual => 0,
        Operation::Set { .. } | Operation::Finish { .. } => 1,
        Operation::SewOn { .. } | Operation::Stack { .. } => 2,
        Operation::Attach { what, .. } => match what {
            Attached::Form { .. } => 9,
            Attached::Trim { .. } | Attached::Hardware { .. } => 2,
        },
        Operation::Stitch { .. } => 3,
        Operation::Sew { .. } | Operation::Zip { .. } => 4,
        Operation::Press { .. } => 5,
        Operation::Turn { .. } => 6,
        Operation::Stuff { .. } | Operation::Thread { .. } => 7,
        Operation::Close { .. } => 8,
        Operation::Insert { .. } => 9,
        Operation::Topstitch { .. } => 10,
    }
}

/// The pieces that a step works on.
pub(super) fn touched(design: &Design, operation: &Operation) -> BTreeSet<String> {
    let of_seam = |name: &String| -> BTreeSet<String> {
        let layers = design
            .seams
            .get(name)
            .into_iter()
            .flat_map(|seam| &seam.layers);
        layers
            .flat_map(|l| &l.runs)
            .map(|run| run.piece.clone())
            .collect()
    };
    let of_target = |target: &Target| match target {
        Target::Seam { seam } => of_seam(seam),
        Target::Edges { edges } => edges.iter().map(|e| e.piece.clone()).collect(),
        Target::Piece { piece } => BTreeSet::from([piece.clone()]),
        Target::Zip { .. } => BTreeSet::new(),
    };
    match operation {
        Operation::Sew { seam } | Operation::Close { seam } | Operation::Zip { seam, .. } => {
            of_seam(seam)
        }
        Operation::Turn { through: target }
        | Operation::Stuff {
            through: target, ..
        }
        | Operation::Press { target }
        | Operation::Topstitch { target } => of_target(target),
        Operation::Finish { edges } | Operation::Thread { through: edges, .. } => {
            edges.iter().map(|e| e.piece.clone()).collect()
        }
        Operation::Attach { piece, .. }
        | Operation::Stitch { piece, .. }
        | Operation::Smock(Smocking { piece, .. }) => BTreeSet::from([piece.clone()]),
        Operation::SewOn {
            piece, onto: other, ..
        }
        | Operation::Insert { piece, into: other } => {
            BTreeSet::from([piece.clone(), other.clone()])
        }
        Operation::Stack { pieces } => pieces.iter().cloned().collect(),
        Operation::Set { closure, half } => {
            let halves = design
                .closures
                .get(closure)
                .into_iter()
                .flat_map(|c| c.halves.iter().enumerate());
            halves
                .filter(|(i, _)| half.is_none_or(|half| half == *i))
                .map(|(_, half)| half.piece.clone())
                .collect()
        }
        Operation::Manual => BTreeSet::new(),
    }
}
