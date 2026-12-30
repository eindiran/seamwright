//! Proposes an order for the steps of a design, with those that it lacks.

use std::collections::{BTreeMap, BTreeSet};

use crate::geometry::mouth::pleat_name;
use crate::geometry::path::edge_names;
use crate::work::Work;
use crate::work::rim::rim;
use crate::work::search::{ordered, trouble};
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
        found.any(|d| matches!(d.code, Code::NoWayToTurn | Code::Stuffing))
    };
    for _ in 0..3 {
        if !lacks_turn(&best) {
            break;
        }
        let ways = ways_out(design, &best).into_iter().map(|ways| {
            let mut more = all.clone();
            let turns = ways.into_iter().map(|through| Operation::Turn { through });
            more.extend(turns.map(new));
            (ordered(design, more.clone()), more)
        });
        let found = ways.min_by(|a, b| trouble(&a.0.findings).total_cmp(&trouble(&b.0.findings)));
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
            _ => out.push(Operation::Set {
                closure: name.clone(),
                half: None,
            }),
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

/// Where work that ends inside out could be turned: through its gaps, and through its rims. With several parts, such as a
/// pair of gloves, a way for each of them together comes first.
fn ways_out(design: &Design, proposal: &Proposal) -> Vec<Vec<Target>> {
    /// Each one takes a search of its own.
    const MOST: usize = 5;
    let mut done = design.clone();
    done.steps = proposal.steps.iter().map(|one| one.step.clone()).collect();
    let mut work = Work::new(&done);
    for step in &done.steps {
        work.apply(step);
    }
    let inside_out = work.inside_out.iter().flat_map(|seam| work.pieces_of(seam));
    let pieces: BTreeSet<&str> = inside_out.flat_map(|piece| work.joined_to(piece)).collect();
    let gaps = design.seams.iter().filter(|(name, seam)| {
        let is_own = || work.pieces_of(name).iter().any(|p| pieces.contains(p));
        seam.opening.is_some() && seam.open_for.is_none() && is_own()
    });
    let mut out: Vec<Target> = gaps
        .map(|(name, _)| Target::Seam { seam: name.clone() })
        .collect();
    let mut seen: BTreeSet<EdgeName> = BTreeSet::new();
    let own = design
        .pieces
        .iter()
        .filter(|(name, _)| pieces.contains(name.as_str()));
    for edge in own.flat_map(|(name, piece)| {
        let edges = piece.finishes.keys();
        edges.map(|edge| EdgeName {
            piece: name.clone(),
            edge: edge.clone(),
        })
    }) {
        if seen.contains(&edge) {
            continue;
        }
        let around = rim(design, &edge).unwrap_or_default();
        let mut edges: Vec<EdgeName> = around
            .into_iter()
            .map(|run| EdgeName {
                piece: run.piece,
                edge: run.edge,
            })
            .collect();
        edges.dedup();
        if edges.is_empty() {
            // The rim cannot be followed where backs overlap, and the work is turned between them.
            edges.push(edge);
        }
        seen.extend(edges.iter().cloned());
        out.push(Target::Edges { edges });
    }
    let part = |target: &Target| {
        let piece = match target {
            Target::Seam { seam } => work.pieces_of(seam).first().copied(),
            Target::Edges { edges } => edges.first().map(|e| e.piece.as_str()),
            _ => None,
        };
        piece.and_then(|piece| work.group.get(piece))
    };
    let mut parts = BTreeSet::new();
    let of_each: Vec<Target> = out
        .iter()
        .filter(|way| parts.insert(part(way)))
        .cloned()
        .collect();
    let single = out.into_iter().map(|way| vec![way]).take(MOST);
    let both = Some(of_each).filter(|ways| ways.len() > 1);
    both.into_iter().chain(single).collect()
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
