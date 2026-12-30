//! Whether the parts of a design refer to each other rightly. The other checks rely on it.

use crate::{Attached, Code, Design, Diagnostic, Kind, Operation, Panel, Seam, Stitching, Target};

/// The names in the design file that are closest to a misspelled one. Only the part after a piece counts.
#[must_use]
pub fn nearest<'a>(name: &str, known: impl IntoIterator<Item = &'a String>) -> Option<&'a str> {
    let letters = |text: &str| text.rsplit('.').next().map_or(0, |own| own.chars().count());
    let most = (letters(name) / 3).max(1);
    let distance = |known: &&String| strsim::damerau_levenshtein(name, known);
    let near = known.into_iter().min_by_key(distance)?;
    (distance(&near) <= most && letters(name) > 1).then_some(near.as_str())
}

pub(crate) fn structure(design: &Design) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for (name, panel) in &design.panels {
        let at = design.source(Kind::Panel, name);
        found.extend(outline(name, panel).map(|d| d.at(at)));
    }
    for (name, seam) in &design.seams {
        let at = design.source(Kind::Seam, name);
        let errors = seam_errors(name, seam).into_iter();
        found.extend(errors.map(|d| d.at(at.clone())));
    }
    for (i, step) in design.steps.iter().enumerate() {
        let at = design.source(Kind::Step, &i.to_string());
        let wrong = unknown_name(design, &step.operation);
        let wrong = wrong.or_else(|| wrong_target(design, &step.operation));
        found.extend(wrong.map(|d| d.at(at)));
    }
    found
}

/// The first place where an outline does not go on.
fn outline(name: &str, panel: &Panel) -> Option<Diagnostic> {
    let count = panel.outline.len();
    if count < 2 {
        let message = format!("panel \"{name}\" needs at least two edges");
        return Some(Diagnostic::error(Code::OpenOutline, message));
    }
    (0..count).find_map(|i| {
        let (here, there) = (&panel.outline[i], &panel.outline[(i + 1) % count]);
        let (end, start) = (&panel.edges[here].to, &panel.edges[there].from);
        (end != start).then(|| {
            Diagnostic::error(
                Code::OpenOutline,
                format!("panel \"{name}\": edge \"{here}\" ends at \"{end}\", but \"{there}\" starts at \"{start}\""),
            )
            .with_help("list the edges in order, each starting where the last one ended")
        })
    })
}

fn seam_errors(name: &str, seam: &Seam) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    if seam.layers.len() < 2 || seam.layers.iter().any(|l| l.runs.is_empty()) {
        let message =
            format!("seam \"{name}\" needs at least two layers, each with at least one edge");
        found.push(Diagnostic::error(Code::IncompleteSeam, message));
    }
    let is_part = |start: f64, end: f64| 0.0 <= start && start < end && end <= 1.0;
    let fractions = |what: String, start: f64, end: f64| {
        Diagnostic::error(Code::BadEdgeRun, format!("{what} from {start} to {end}"))
            .with_help("give fractions with 0 <= start < end <= 1")
    };
    for run in seam.layers.iter().flat_map(|l| &l.runs) {
        if !is_part(run.start, run.end) {
            let what = format!("seam \"{name}\" uses {}.{}", run.piece, run.edge);
            found.push(fractions(what, run.start, run.end));
        }
    }
    if let Some((start, end)) = seam.opening
        && !is_part(start, end)
    {
        let what = format!("seam \"{name}\" has an opening");
        found.push(fractions(what, start, end));
    }
    for caught in &seam.caught {
        if !(0.0..=1.0).contains(&caught.at) {
            let message = format!(
                "seam \"{name}\" catches \"{}\" past one of its ends",
                caught.trim
            );
            found.push(Diagnostic::error(Code::TrimPlace, message));
        }
    }
    found
}

/// A step with things that it cannot work on.
fn wrong_target(design: &Design, operation: &Operation) -> Option<Diagnostic> {
    let wrong = |message: String| Some(Diagnostic::error(Code::StepOrder, message));
    let edges = match operation {
        Operation::Finish { edges }
        | Operation::Thread { through: edges, .. }
        | Operation::Turn {
            through: Target::Edges { edges },
        }
        | Operation::Stuff {
            through: Target::Edges { edges },
            ..
        }
        | Operation::Press {
            target: Target::Edges { edges },
        }
        | Operation::Topstitch {
            target: Target::Edges { edges },
        } => edges,
        Operation::Attach {
            what: Attached::Form { piece, .. },
            ..
        } if design.trims.contains_key(piece) => {
            return wrong(format!(
                "\"{piece}\" is a strap, whose ends are attached one at a time"
            ));
        }
        Operation::Insert { piece, into: other }
        | Operation::SewOn {
            piece, onto: other, ..
        } if piece == other => {
            return wrong(format!("\"{piece}\" cannot go into or onto itself"));
        }
        Operation::Stack { pieces } => {
            let twice = (1..pieces.len()).find(|i| pieces[..*i].contains(&pieces[*i]))?;
            return wrong(format!("\"{}\" is in the stack twice", pieces[twice]));
        }
        _ => return None,
    };
    if edges.is_empty() {
        return wrong("a step names no edges".into());
    }
    let bought = edges
        .iter()
        .find(|e| !design.pieces.contains_key(&e.piece))?;
    wrong(format!(
        "\"{}\" is bought, so its ends are no edges to work on",
        bought.piece
    ))
}

/// Steps name seams and marks by a text. Everything else is a value of the language.
fn unknown_name(design: &Design, operation: &Operation) -> Option<Diagnostic> {
    let unknown = |kind: &str, name: &str, known: &[String]| {
        let message = format!("a step uses {kind} \"{name}\", which is not defined");
        let error = Diagnostic::error(Code::UnknownName, message);
        match nearest(name, known) {
            Some(near) => error.with_help(format!("did you mean \"{near}\"?")),
            None => error,
        }
    };
    let seam = match operation {
        Operation::Sew { seam } | Operation::Close { seam } | Operation::Zip { seam, .. } => seam,
        Operation::Turn { through: on }
        | Operation::Stuff { through: on, .. }
        | Operation::Press { target: on }
        | Operation::Topstitch { target: on } => match on {
            Target::Seam { seam } => seam,
            _ => return None,
        },
        Operation::Attach { piece, mark, .. } => {
            let marks = &design.panel_of(piece)?.marks;
            let known: Vec<String> = marks.keys().map(|m| format!("{piece}.{m}")).collect();
            let is_known = marks.contains_key(mark);
            return (!is_known).then(|| unknown("mark", &format!("{piece}.{mark}"), &known));
        }
        Operation::Stitch { piece, along } => {
            let marks = &design.panel_of(piece)?.marks;
            return along.iter().find_map(|along| {
                let Stitching::Mark(mark) = along else {
                    return None;
                };
                let known: Vec<String> = marks.keys().map(|m| format!("{piece}.{m}")).collect();
                match marks.get(mark).map(Vec::len) {
                    None => Some(unknown("mark", &format!("{piece}.{mark}"), &known)),
                    Some(0 | 1) => {
                        let message = format!(
                            "the mark \"{mark}\" of \"{piece}\" is a place, and stitching goes along a line"
                        );
                        let line = "mark a line: marks = {\"divider\": [(9 * cm, 0 * cm), (9 * cm, 16 * cm)]}";
                        Some(Diagnostic::error(Code::StepOrder, message).with_help(line))
                    }
                    Some(_) => None,
                }
            });
        }
        _ => return None,
    };
    if design.seams.contains_key(seam) {
        return None;
    }
    let known: Vec<String> = design.seams.keys().cloned().collect();
    let error = unknown("seam", seam, &known);
    let is_edge = seam
        .split_once('.')
        .is_some_and(|(piece, _)| design.pieces.contains_key(piece));
    Some(if is_edge {
        error.with_help("a text names a seam. For an edge of a piece, leave out the quotes")
    } else {
        error
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_misspelled_name_gets_the_nearest_one() {
        let known = ["left_front_facing.top".to_owned()];
        assert_eq!(nearest("left_front_facing.rim", &known), None);
        assert_eq!(
            nearest("left_front_facing.tpo", &known),
            Some("left_front_facing.top")
        );
    }
}
