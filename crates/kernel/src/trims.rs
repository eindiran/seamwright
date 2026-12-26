//! Straps, cords, and stuffing: where they go, whether they fit, and how much is needed.

use std::collections::BTreeMap;

use seamwright_model::{
    Caught, Code, Design, Diagnostic, EdgeName, Finish, Kind, Made, Operation, Seam, Trim, TrimEnd,
};

use crate::outline::{EdgeShape, sewing_line, signed_area};
use crate::path::{edge_names, paths};

/// The allowance that an end of a trim gets from the seam that it is caught in.
pub(crate) fn caught_allowance(seam: &Seam) -> f64 {
    seam.layers
        .iter()
        .map(|l| l.allowance_mm)
        .fold(0.0, f64::max)
}

/// The seams that catch a trim, with the end that each one catches.
pub fn catching<'a>(
    design: &'a Design,
    trim: &'a str,
) -> impl Iterator<Item = (&'a str, &'a Seam, &'a Caught)> {
    let seams = design.seams.iter();
    seams.flat_map(move |(name, seam)| {
        let caught = seam.caught.iter().filter(move |c| c.trim == trim);
        caught.map(move |c| (name.as_str(), seam, c))
    })
}

/// The length of a trim before it is sewn in.
#[must_use]
pub fn uncut_length_mm(design: &Design, name: &str) -> f64 {
    let length = design.trims.get(name).map_or(0.0, |t| t.length_mm);
    length
        + catching(design, name)
            .map(|(_, seam, _)| caught_allowance(seam))
            .sum::<f64>()
}

/// A rough volume of a stuffed body, from the fabric around it. `None` without any fabric.
///
/// No body holds more than a ball with the same surface. A square cushion holds 0.7 of that, a
/// box or a long roll about half.
pub(crate) fn volume_mm3<'a>(
    design: &Design,
    pieces: impl IntoIterator<Item = &'a str>,
) -> Option<f64> {
    const SHARE_OF_BALL: f64 = 0.6;
    let outer = pieces
        .into_iter()
        .filter(|p| !design.trims.contains_key(*p));
    let panels = outer.filter_map(|p| design.panel_of(p));
    let surface: f64 = panels.map(|p| signed_area(&sewing_line(p))).sum();
    let ball = surface.max(0.0).powf(1.5) / (6.0 * std::f64::consts::PI.sqrt());
    (ball > 0.0).then_some(SHARE_OF_BALL * ball)
}

fn end_name(caught: &Caught) -> String {
    format!("{}.{}", caught.trim, caught.end.edge())
}

pub(crate) fn check(design: &Design) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for (name, seam) in &design.seams {
        let at = design.source(Kind::Seam, name);
        let errors = misplaced(design, name, seam).into_iter();
        found.extend(errors.map(|m| Diagnostic::error(Code::TrimPlace, m).at(at.clone())));
    }
    for (name, trim) in &design.trims {
        let at = design.source(Kind::Trim, name);
        for end in [TrimEnd::Start, TrimEnd::End] {
            let seams: Vec<&str> = catching(design, name)
                .filter(|(_, _, c)| c.end == end)
                .map(|(s, _, _)| s)
                .collect();
            if let [first, second, ..] = seams[..] {
                let message = format!(
                    "{name}.{} is caught in seam \"{first}\" and again in seam \"{second}\"",
                    end.edge()
                );
                found.push(Diagnostic::error(Code::EdgeUsedTwice, message).at(at.clone()));
            }
            let is_closed =
                matches!(trim.made, Made::Fabric { closed, .. } if closed[end as usize]);
            if is_closed && let Some(seam) = seams.first() {
                let message = format!(
                    "{name}.{} is sewn shut, and is caught in seam \"{seam}\" as well",
                    end.edge()
                );
                found.push(
                    Diagnostic::warning(Code::TrimPlace, message)
                        .with_help("an end that disappears in a seam can stay \"open\"")
                        .at(at.clone()),
                );
            }
        }
    }
    for (i, step) in design.steps.iter().enumerate() {
        if let Operation::Thread { trim, through } = &step.operation {
            let at = design.source(Kind::Step, &i.to_string());
            let errors = threading(design, trim, &design.trims[trim], through).into_iter();
            found.extend(errors.map(|d| d.at(at.clone())));
        }
    }
    found
}

/// Ends that hang over their seam, lie in its opening, or lie on each other.
fn misplaced(design: &Design, name: &str, seam: &Seam) -> Vec<String> {
    /// What nobody would see.
    const SLACK_MM: f64 = 0.5;
    let total = paths(design, seam).first().map_or(0.0, |p| p.length_mm);
    let span = |caught: &Caught| {
        let (middle, half) = (caught.at * total, design.trims[&caught.trim].width_mm / 2.0);
        (middle - half, middle + half)
    };
    let mut found = Vec::new();
    for (i, caught) in seam.caught.iter().enumerate() {
        let ((low, high), end) = (span(caught), end_name(caught));
        let width = high - low;
        let middle = f64::midpoint(low, high);
        if low < -SLACK_MM || high > total + SLACK_MM {
            found.push(format!(
                "{end} is {width:.0} mm wide, and hangs over an end of seam \"{name}\", which is {total:.0} mm long, when its middle is at {middle:.0} mm"
            ));
        }
        let overlaps = |from: f64, to: f64| low + SLACK_MM < to && from + SLACK_MM < high;
        if seam
            .opening
            .is_some_and(|(from, to)| overlaps(from * total, to * total))
        {
            found.push(format!(
                "{end} lies in the opening of seam \"{name}\", where nothing holds it"
            ));
        }
        for other in &seam.caught[i + 1..] {
            let (from, to) = span(other);
            if overlaps(from, to) {
                found.push(format!(
                    "{end} and {} lie on each other in seam \"{name}\"",
                    end_name(other)
                ));
            }
        }
    }
    found
}

/// The length of some edges.
#[must_use]
pub fn edges_length_mm(design: &Design, edges: &[EdgeName]) -> f64 {
    let length = |e: &EdgeName| {
        let panel = design.panel_of(&e.piece)?;
        Some(EdgeShape::new(panel, panel.edges.get(&e.edge)?)?.length_mm)
    };
    edges.iter().filter_map(length).sum()
}

fn threading(design: &Design, name: &str, trim: &Trim, through: &[EdgeName]) -> Vec<Diagnostic> {
    /// Room to pull it through.
    const EASE_MM: f64 = 3.0;
    let is_round = matches!(trim.made, Made::Bought { is_round: true, .. });
    // Pressed flat, a hem around a cord is half of its circumference wide.
    let flat = trim.width_mm
        * if is_round {
            std::f64::consts::FRAC_PI_2
        } else {
            1.0
        };
    let needed = flat + EASE_MM;
    let mut found = Vec::new();
    for edge in through {
        let edges = edge_names(design, std::slice::from_ref(edge)).join("");
        match design.pieces[&edge.piece].finishes.get(&edge.edge) {
            Some(Finish::Hem { depth_mm, .. }) if *depth_mm + 1e-6 >= needed => {}
            Some(Finish::Hem { depth_mm, .. }) => found.push(
                Diagnostic::error(
                    Code::TrimPlace,
                    format!(
                        "\"{name}\" needs a hem {needed:.0} mm deep to go through, but the one at {edges} is {depth_mm:.0} mm"
                    ),
                )
                .with_help("make the hem deeper, or the cord thinner"),
            ),
            _ => found.push(
                Diagnostic::error(
                    Code::TrimPlace,
                    format!("\"{name}\" goes through {edges}, which has no hem"),
                )
                .with_help("give the edge a hem(), which is the tunnel for the cord"),
            ),
        }
    }
    let tunnel = edges_length_mm(design, through);
    if is_round && trim.length_mm < tunnel {
        let message = format!(
            "\"{name}\" is {:.0} mm long, but its hem is {tunnel:.0} mm around, so its ends are lost inside",
            trim.length_mm
        );
        found.push(Diagnostic::warning(Code::TrimPlace, message));
    }
    found
}

/// Something to buy by length.
#[derive(Debug, Clone, PartialEq)]
pub struct Bought {
    pub what: String,
    pub width_mm: f64,
    pub is_round: bool,
    /// The length of each piece, with what is caught in seams.
    pub lengths_mm: Vec<f64>,
}

/// Every bought strap and cord, with pieces of the same kind together.
#[must_use]
pub fn bought(design: &Design) -> Vec<Bought> {
    let mut out: BTreeMap<(String, String), Bought> = BTreeMap::new();
    for (name, trim) in &design.trims {
        let Made::Bought { what, is_round } = &trim.made else {
            continue;
        };
        let key = (what.clone(), format!("{:.2}", trim.width_mm));
        let entry = out.entry(key).or_insert_with(|| Bought {
            what: what.clone(),
            width_mm: trim.width_mm,
            is_round: *is_round,
            lengths_mm: Vec::new(),
        });
        entry.lengths_mm.push(uncut_length_mm(design, name));
    }
    out.into_values().collect()
}
