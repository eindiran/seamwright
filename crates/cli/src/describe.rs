//! The design in words: what to cut, and how to sew it.

use std::collections::BTreeMap;

use seamwright_kernel::{CutPattern, LayerLength, layer_lengths, seam_letters, seam_start};
use seamwright_model::{
    Design, EdgeRun, Face, Finish, Operation, Quantity, Seam, SeamKind, Target,
};

fn length(value: f64) -> String {
    Quantity::mm(value).to_string()
}

#[must_use]
pub fn cutting_list(patterns: &[CutPattern]) -> Vec<String> {
    let line = |p: &CutPattern| {
        let (width, height) = p.size_mm();
        let turned = match p.mirrored {
            0 => String::new(),
            m => format!(", {m} with the pattern turned over"),
        };
        format!(
            "{}: cut {} from {}{turned} ({} across the grain, {} along it): {}",
            p.panel,
            p.pieces.len(),
            p.material,
            length(width),
            length(height),
            p.pieces.join(", ")
        )
    };
    patterns.iter().map(line).collect()
}

fn run(run: &EdgeRun) -> String {
    #[expect(clippy::float_cmp, reason = "a whole edge has exactly these ends")]
    let whole = run.start == 0.0 && run.end == 1.0;
    let part = if whole {
        String::new()
    } else {
        format!(
            " ({:.0} to {:.0} percent)",
            run.start * 100.0,
            run.end * 100.0
        )
    };
    format!("{}.{}{part}", run.piece, run.edge)
}

fn sew(design: &Design, name: &str, letter: &str, seam: &Seam) -> String {
    let layers: Vec<String> = seam
        .layers
        .iter()
        .map(|l| l.runs.iter().map(run).collect::<Vec<_>>().join(" + "))
        .collect();
    let faces: Vec<Face> = seam.layers.iter().map(|l| l.face).collect();
    let mut widths: Vec<String> = seam.layers.iter().map(|l| length(l.allowance_mm)).collect();
    widths.dedup();
    let width = widths.join(" and ");
    let what = match faces[..] {
        _ if seam.kind == SeamKind::Lapped => {
            let overlap = seam.layers.iter().take(2).map(|l| l.allowance_mm).sum();
            let side = if faces.iter().all(|f| *f == Face::Up) {
                ", right sides up"
            } else {
                ""
            };
            format!(
                "lay {}{side}, overlapping by {}",
                layers.join(" under "),
                length(overlap)
            )
        }
        // A French seam changes sides on the way, and says so itself.
        [Face::Up, Face::Down] if seam.kind == SeamKind::French => layers.join(" to "),
        [Face::Up, Face::Down] => format!("{}, right sides together", layers.join(" to ")),
        [Face::Up, Face::Up] => format!("{}, both right sides up", layers.join(" to ")),
        _ => {
            let side = |face: &Face| match face {
                Face::Up => "right side up",
                Face::Down => "right side down",
            };
            let stack = layers
                .iter()
                .zip(&faces)
                .map(|(l, f)| format!("{l} ({})", side(f)));
            format!(
                "stack from the bottom {}",
                stack.collect::<Vec<_>>().join(", then ")
            )
        }
    };
    let how = match seam.kind {
        SeamKind::French => format!(
            "as a French seam. Sew with wrong sides together, trim, turn, and sew again with right sides together. The two rows take up {width} in all"
        ),
        SeamKind::FlatFelled => {
            format!(
                "{width} allowance. Trim one allowance, fold the other around it, and stitch it down"
            )
        }
        SeamKind::Lapped => "and stitch where the sewing lines meet".to_owned(),
        SeamKind::Bound => format!("{width} allowance. Bind the edges of the allowance together"),
        _ => format!("{width} allowance"),
    };
    let mut sentences = vec![format!("Sew seam {letter} ({name}): {what}, {how}")];
    for LayerLength {
        layer,
        actual_mm,
        first_mm,
        ..
    } in layer_lengths(design, seam)
    {
        let ease = seam.layers[layer].ease_ratio - 1.0;
        let verb = match ease {
            // About as much as can be eased in without folds that show.
            e if e > 0.1 => "Gather",
            e if e > 0.0 => "Ease",
            e if e < 0.0 => "Stretch",
            _ => continue,
        };
        sentences.push(format!(
            "{verb} {} of {} to {}",
            rounded(actual_mm),
            layers[layer],
            rounded(first_mm)
        ));
    }
    if let Some((start, end)) = seam.opening {
        let total = layer_lengths(design, seam)
            .first()
            .map_or(0.0, |l| l.first_mm);
        let (from, to) = (rounded(start * total), rounded(end * total));
        let origin = match seam_start(design, seam) {
            Some((edge, point)) => format!(" from the {point} end of {edge}"),
            None => " from the start of the seam".to_owned(),
        };
        sentences.push(format!(
            "Leave it open between the notches at {from} and {to}{origin}"
        ));
    }
    sentences.join(". ")
}

/// A length to measure with a tape, in whole millimeters.
fn rounded(value: f64) -> String {
    format!("{value:.0} mm")
}

fn target(letters: &BTreeMap<String, String>, on: &Target) -> String {
    match on {
        Target::Seam { seam } => format!("seam {} ({seam})", letters[seam]),
        Target::Edge { piece, edge } => format!("{piece}.{edge}"),
        Target::Piece { piece } => piece.clone(),
    }
}

/// One sentence for each step. The design must have no structure errors.
#[must_use]
pub fn instructions(design: &Design) -> Vec<String> {
    let letters = seam_letters(design);
    let describe = |operation: &Operation| match operation {
        Operation::Sew { seam } => sew(design, seam, &letters[seam], &design.seams[seam]),
        Operation::Close { seam } => {
            format!("Sew the opening of seam {} ({seam}) shut", letters[seam])
        }
        Operation::Turn { through } => {
            format!(
                "Turn the work right side out through {}",
                target(&letters, through)
            )
        }
        Operation::Press { target: on } => format!("Press {}", target(&letters, on)),
        Operation::Topstitch { target: on } => format!("Topstitch {}", target(&letters, on)),
        Operation::Fuse { piece, onto } => format!("Fuse {piece} to the wrong side of {onto}"),
        Operation::Finish { piece, edge } => match design.pieces[piece].finishes.get(edge) {
            Some(Finish::Hem { depth_mm, folds }) => {
                format!(
                    "Hem {piece}.{edge}: fold {} to the wrong side, {folds} times, and stitch",
                    length(*depth_mm)
                )
            }
            Some(Finish::Serged { .. }) => format!("Serge {piece}.{edge}"),
            Some(Finish::Bound) => format!("Bind {piece}.{edge}"),
            _ => format!("Leave {piece}.{edge} as cut"),
        },
        _ => String::new(),
    };
    let line = |(operation, note): (&Operation, &Option<String>)| {
        let text = describe(operation);
        match note {
            Some(note) if text.is_empty() => format!("{note}."),
            Some(note) => format!("{text}: {note}."),
            None => format!("{text}."),
        }
    };
    design
        .steps
        .iter()
        .map(|s| line((&s.operation, &s.note)))
        .collect()
}
