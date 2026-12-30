//! Proposes an order for the steps of a design, with those that it lacks.

use std::collections::{BTreeMap, BTreeSet};

use crate::geometry::mouth::pleat_name;
use crate::geometry::path::edge_names;
use crate::work::Work;
use crate::work::rim::rim;
use crate::work::search::{ordered, touched, trouble};
use crate::{
    Attached, Code, Design, Diagnostic, EdgeName, Finish, Operation, Severity, Smocking, Step,
    Target,
};

/// A step with its number in the design, or `None` for one that the design lacks.
#[derive(Debug, Clone, PartialEq)]
pub struct Proposed {
    pub step: Step,
    pub was: Option<usize>,
}

/// An order of steps, with what a check of the design finds then.
#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    pub steps: Vec<Proposed>,
    pub findings: Vec<Diagnostic>,
}

/// More take too long, such as those of a quilt.
const MOST_STEPS: usize = 80;

/// The steps of a design in an order with as few errors, warnings, and notes as possible. Those that the design lacks are
/// added: seams that nothing sews, hems that nothing works, and openings that nothing closes.
///
/// # Errors
///
/// Says why there is no proposal.
pub fn plan(design: &Design) -> Result<Proposal, String> {
    let is_wrong = |d: &Diagnostic| {
        d.severity == Severity::Error
            && !matches!(d.code, Code::StepOrder | Code::NoWayToTurn | Code::Stuffing)
    };
    if let Some(wrong) = crate::check(design).into_iter().find(is_wrong) {
        return Err(format!("fix this first: {}", wrong.message));
    }
    let mut all: Vec<Proposed> = design
        .steps
        .iter()
        .zip(1..)
        .map(|(step, number)| Proposed {
            step: step.clone(),
            was: Some(number),
        })
        .collect();
    let new = |operation| Proposed {
        step: Step {
            operation,
            note: None,
        },
        was: None,
    };
    all.extend(missing(design).into_iter().map(new));
    if all.len() > MOST_STEPS {
        return Err(format!(
            "the design has {} steps, and an order is proposed for {MOST_STEPS} at most",
            all.len()
        ));
    }
    let mut best = ordered(design, all.clone());
    // Work that ends inside out, or is filled like that, lacks a turn.
    let lacks_turn = |proposal: &Proposal| {
        let mut found = proposal.findings.iter();
        found.any(is_unturned)
    };
    for _ in 0..3 {
        if !lacks_turn(&best) {
            break;
        }
        let ways = ways_out(design, &best).into_iter().map(|ways| {
            let mut more = all.clone();
            let turns = ways.into_iter().map(|through| Operation::Turn { through });
            more.extend(turns.map(new));
            more
        });
        let ways: Vec<Vec<Proposed>> = ways.collect();
        // Each search is long, and none needs another one.
        let found: Vec<(Proposal, Vec<Proposed>)> = std::thread::scope(|scope| {
            let run = |more: Vec<Proposed>| scope.spawn(|| (ordered(design, more.clone()), more));
            let running: Vec<_> = ways.into_iter().map(run).collect();
            let done = running.into_iter().filter_map(|search| search.join().ok());
            done.collect()
        });
        let found = found
            .into_iter()
            .min_by(|a, b| trouble(&a.0.findings).total_cmp(&trouble(&b.0.findings)));
        match found {
            Some((proposal, more)) if trouble(&proposal.findings) < trouble(&best.findings) => {
                (best, all) = (proposal, more);
            }
            _ => break,
        }
    }
    let mut done = design.clone();
    done.steps = best.steps.iter().map(|one| one.step.clone()).collect();
    best.findings = crate::check(&done);
    Ok(best)
}

/// Whether a finding can come from work that no step turns. The sides of what is put together in the wrong order can be
/// wrong for the same reason.
fn is_unturned(found: &Diagnostic) -> bool {
    match found.code {
        Code::NoWayToTurn | Code::Stuffing => true,
        Code::StepOrder => found.severity == Severity::Error,
        _ => false,
    }
}

/// What the design needs and has no step for.
fn missing(design: &Design) -> Vec<Operation> {
    let has =
        |is_it: &dyn Fn(&Operation) -> bool| design.steps.iter().any(|step| is_it(&step.operation));
    let mut out = Vec::new();
    for (name, seam) in &design.seams {
        let is_other_end = pleat_name(design, name) != name;
        if !is_other_end && !has(&|o| matches!(o, Operation::Sew { seam } if seam == name)) {
            out.push(Operation::Sew { seam: name.clone() });
        }
        let is_closed = |o: &Operation| matches!(o, Operation::Close { seam } | Operation::Zip { seam, .. } if seam == name);
        if seam.opening.is_some() && seam.open_for.is_none() && !has(&is_closed) {
            out.push(Operation::Close { seam: name.clone() });
        }
    }
    for (name, closure) in &design.closures {
        let is_set = |half: usize| {
            has(
                &|o| matches!(o, Operation::Set { closure, half: set } if closure == name && set.is_none_or(|set| set == half)),
            )
        };
        let left: Vec<usize> = (0..closure.halves.len())
            .filter(|half| !is_set(*half))
            .collect();
        match left[..] {
            [] => {}
            [half] => out.push(Operation::Set {
                closure: name.clone(),
                half: Some(half),
            }),
            // One half can need its second layer, or its hem, before it is set.
            _ => out.extend([0, 1].map(|half| Operation::Set {
                closure: name.clone(),
                half: Some(half),
            })),
        }
    }
    let smocked = design.smocked.iter().cloned().map(Operation::Smock);
    out.extend(smocked.filter(|smock| !has(&|o| o == smock)));
    out.extend(
        unworked(design)
            .into_iter()
            .map(|edges| Operation::Finish { edges }),
    );
    out
}

/// Edges whose finish no step works, those of one rim or of one piece together.
fn unworked(design: &Design) -> Vec<Vec<EdgeName>> {
    let worked = design
        .steps
        .iter()
        .filter_map(|step| match &step.operation {
            Operation::Finish { edges } => Some(edges),
            _ => None,
        });
    let worked: BTreeSet<&EdgeName> = worked.flatten().collect();
    let mut left: BTreeMap<EdgeName, Finish> = BTreeMap::new();
    for (name, piece) in design
        .pieces
        .iter()
        .filter(|(name, _)| !design.is_strap(name))
    {
        for (edge, finish) in &piece.finishes {
            let edge = EdgeName {
                piece: name.clone(),
                edge: edge.clone(),
            };
            if !finish.is_left_alone() && !worked.contains(&edge) {
                left.insert(edge, *finish);
            }
        }
    }
    let mut out = Vec::new();
    while let Some((first, finish)) = left.iter().next().map(|(e, f)| (e.clone(), *f)) {
        let around = rim(design, &first).unwrap_or_default();
        let around: Vec<EdgeName> = around
            .into_iter()
            .map(|run| EdgeName {
                piece: run.piece,
                edge: run.edge,
            })
            .collect();
        let is_like = |edge: &EdgeName| left.get(edge) == Some(&finish);
        let edges: Vec<EdgeName> = if !around.is_empty() && around.iter().all(is_like) {
            around
        } else {
            left.keys()
                .filter(|edge| edge.piece == first.piece && is_like(edge))
                .cloned()
                .collect()
        };
        for edge in &edges {
            left.remove(edge);
        }
        out.push(edges);
    }
    out
}

/// Where work that ends inside out could be turned: through its gaps, its rims, and the edges that a later seam holds, as a
/// flap is before it is sewn on. With several parts, such as a pair of gloves, a way for each of them together comes
/// first.
fn ways_out(design: &Design, proposal: &Proposal) -> Vec<Vec<Target>> {
    /// Each one takes a search of its own.
    const MOST: usize = 8;
    let mut done = design.clone();
    done.steps = proposal.steps.iter().map(|one| one.step.clone()).collect();
    let mut work = Work::new(&done);
    let mut parts: Vec<(BTreeSet<String>, Vec<Target>)> = Vec::new();
    let mut add = |work: &Work, touched: &BTreeSet<String>| {
        for part in inside_out(work) {
            let is_near = touched.is_empty() || !part.is_disjoint(touched);
            if is_near && parts.iter().all(|(known, _)| *known != part) {
                let ways = ways_out_of(design, work, &part);
                parts.push((part, ways));
            }
        }
    };
    for step in &done.steps {
        let before = work.clone();
        let found = work.apply(step);
        let touched = touched(design, &step.operation);
        let mut parts = inside_out(&before);
        parts.retain(|part| !part.is_disjoint(&touched));
        // Something is not turned that this step holds, shuts, or fills. Or it joins two such parts, after which only both
        // together have a way out.
        if found.iter().any(is_unturned) || parts.len() > 1 {
            add(&before, &touched);
        }
    }
    add(&work, &BTreeSet::new());
    // Parts that do not hold each other can all be turned.
    let mut each: Vec<Target> = Vec::new();
    let mut taken: BTreeSet<String> = BTreeSet::new();
    for (part, ways) in &parts {
        if part.is_disjoint(&taken) {
            taken.extend(part.iter().cloned());
            each.extend(ways.first().cloned());
        }
    }
    let longest = parts.iter().map(|(_, ways)| ways.len()).max().unwrap_or(0);
    let in_turns = (0..longest).flat_map(|k| parts.iter().filter_map(move |(_, ways)| ways.get(k)));
    let single = in_turns.map(|way| vec![way.clone()]).take(MOST);
    let together = Some(each).filter(|ways| ways.len() > 1);
    together.into_iter().chain(single).collect()
}

/// Pieces that hang together with their right sides inside, apart from other such work.
fn inside_out(work: &Work) -> Vec<BTreeSet<String>> {
    let mut parts: Vec<BTreeSet<String>> = Vec::new();
    for seam in &work.inside_out {
        let pieces = work.pieces_of(seam).into_iter();
        let mut part: BTreeSet<String> = pieces.map(str::to_owned).collect();
        parts.retain(|other| {
            let is_apart = other.is_disjoint(&part);
            if !is_apart {
                part.extend(other.iter().cloned());
            }
            is_apart
        });
        parts.push(part);
    }
    parts
}

/// The ways out of one part, the likely ones first.
fn ways_out_of(design: &Design, work: &Work, part: &BTreeSet<String>) -> Vec<Target> {
    let gaps = design.seams.iter().filter(|(name, seam)| {
        let is_own = || work.pieces_of(name).iter().any(|p| part.contains(*p));
        seam.opening.is_some() && seam.open_for.is_none() && is_own()
    });
    let mut out: Vec<Target> = gaps
        .map(|(name, _)| Target::Seam { seam: name.clone() })
        .collect();
    // Edges of the part that none of its own seams hold. A seam that turns none of its sides out comes after the turn.
    let edges = part.iter().flat_map(|piece| {
        let outline = design.panel_of(piece).into_iter().flat_map(|p| &p.outline);
        outline.map(|edge| EdgeName {
            piece: piece.clone(),
            edge: edge.clone(),
        })
    });
    let is_held = |edge: &EdgeName| {
        let own = work
            .inside_out
            .iter()
            .filter(|seam| work.pieces_of(seam).iter().all(|p| part.contains(*p)));
        own.into_iter().any(|seam| {
            let mut runs = design.seams[*seam].layers.iter().flat_map(|l| &l.runs);
            runs.any(|run| (&run.piece, &run.edge) == (&edge.piece, &edge.edge))
        })
    };
    let mut seen: BTreeSet<EdgeName> = BTreeSet::new();
    for edge in edges.filter(|edge| !is_held(edge)) {
        if seen.contains(&edge) {
            continue;
        }
        let around = rim(design, &edge).unwrap_or_default().into_iter();
        let mut edges: Vec<EdgeName> = around
            .map(|run| EdgeName {
                piece: run.piece,
                edge: run.edge,
            })
            .collect();
        edges.dedup();
        if edges.is_empty() {
            // Where backs overlap, or a later seam holds the edge, there is no rim to follow.
            edges.push(edge);
        }
        seen.extend(edges.iter().cloned());
        out.push(Target::Edges { edges });
    }
    out
}

impl Proposed {
    /// The step as it is written in a design file. Pieces are told by their names, and an ellipsis stands for what does not
    /// change.
    #[must_use]
    pub fn written(&self, design: &Design) -> String {
        let edges = |edges: &[EdgeName]| {
            let names = edge_names(design, edges);
            if let [only] = &names[..] {
                only.clone()
            } else {
                format!("[{}]", names.join(", "))
            }
        };
        let target = |target: &Target| match target {
            Target::Seam { seam } => format!("\"{seam}\""),
            Target::Edges { edges: on } => edges(on),
            Target::Piece { piece } => piece.clone(),
            Target::Zip { zipper } => zipper.clone(),
        };
        match &self.step.operation {
            Operation::Sew { seam } => format!("sew(\"{seam}\")"),
            Operation::Close { seam } => format!("close(\"{seam}\")"),
            Operation::Zip { seam, .. } => format!("insert_zip(\"{seam}\")"),
            Operation::Turn { through } => format!("turn(through = {})", target(through)),
            Operation::Finish { edges: on } => format!("work({})", edges(on)),
            Operation::Press { target: on } => format!("press({})", target(on)),
            Operation::Topstitch { target: on } => format!("topstitch({})", target(on)),
            Operation::Attach { what, piece, mark } => {
                let what = match what {
                    Attached::Trim { trim, end: None } => trim.clone(),
                    Attached::Trim {
                        trim,
                        end: Some(end),
                    } => format!("{trim}.{}", end.edge()),
                    Attached::Form { piece, .. } => piece.clone(),
                    Attached::Hardware { what } => format!("\"{what}\""),
                };
                format!("attach({what}, to = {piece}, at = \"{mark}\")")
            }
            Operation::Set { closure, half } => match half {
                None => format!("attach({closure})"),
                Some(0) => format!("attach({closure}.one)"),
                Some(_) => format!("attach({closure}.other)"),
            },
            Operation::Stitch { piece, .. } => format!("stitch({piece}, ...)"),
            Operation::Smock(Smocking { piece, .. }) => format!("smock({piece}, ...)"),
            Operation::SewOn { piece, onto, .. } => format!("sew_on({piece}, onto = {onto}, ...)"),
            Operation::Stack { pieces } => format!("stack([{}])", pieces.join(", ")),
            Operation::Insert { piece, into } => format!("insert({piece}, into = {into})"),
            Operation::Thread { trim, through } => {
                format!("thread({trim}, through = {})", edges(through))
            }
            Operation::Stuff { what, through, .. } => {
                format!("stuff({}, \"{what}\")", target(through))
            }
            Operation::Manual => format!(
                "manual(\"{}\")",
                self.step.note.as_deref().unwrap_or_default()
            ),
        }
    }
}
