//! The design in words: what to cut, and how to sew it.

use std::collections::BTreeMap;

use seamwright_kernel::{
    CutPattern, EdgeShape, LayerLength, bought, edge_names, edges_length_mm, layer_lengths,
    run_names, seam_letters, seam_start, stuffed_volume_mm3,
};
use seamwright_model::{
    Attached, Bow, Design, EdgeName, Face, Finish, Made, Operation, Quantity, Seam, SeamKind, Step,
    StripFold, Target, Trim,
};

fn length(value: f64) -> String {
    Quantity::mm(value).to_string()
}

#[must_use]
pub fn cutting_list(patterns: &[CutPattern]) -> Vec<String> {
    let line = |p: &CutPattern| {
        let (width, height) = (p.fabric_width_mm(), p.size_mm().1);
        let on_fold = if p.fold.is_some() { " on the fold" } else { "" };
        let across = if p.fold.is_some() {
            "across the grain when unfolded"
        } else {
            "across the grain"
        };
        let turned = match p.mirrored {
            0 => String::new(),
            m => format!(", {m} with the pattern turned over"),
        };
        let whole = if p.is_strip {
            ". Measure this strip on the fabric. The PDF has no pages for it"
        } else if p.is_uneven {
            ". It is printed whole, because its two sides differ in allowance or notches"
        } else {
            ""
        };
        format!(
            "{}: cut {}{on_fold} from {}{turned} ({} {across}, {} along it): {}{whole}",
            p.panel,
            p.pieces.len(),
            p.material,
            rounded(width),
            rounded(height),
            p.pieces.join(", ")
        )
    };
    patterns.iter().map(line).collect()
}

/// Sewing a dart shut. Which way it is pressed decides the shape of the cut line across it.
fn sew_dart(design: &Design, name: &str, letter: &str, seam: &Seam) -> String {
    let run = &seam.layers[0].runs[0];
    let length = layer_lengths(design, seam)
        .first()
        .map_or(0.0, |l| l.first_mm);
    let panel = design.panel_of(&run.piece);
    let mouth = panel.and_then(|p| {
        let end = |layer: usize| {
            let edge = p.edges.get(&seam.layers[layer].runs[0].edge)?;
            p.points.get(if layer == 0 { &edge.from } else { &edge.to })
        };
        Some((end(0)?, end(1)?))
    });
    let is_upright = mouth.is_some_and(|(a, b)| (a.y_mm - b.y_mm).abs() > (a.x_mm - b.x_mm).abs());
    let toward = if is_upright {
        "down"
    } else {
        "toward the center"
    };
    format!(
        "Sew dart {letter} ({name}): fold {} right sides together so that the two lines of the dart meet, and stitch {} from the edge to the tip. Press the dart {toward}",
        run.piece,
        rounded(length)
    )
}

fn sew(design: &Design, name: &str, letter: &str, seam: &Seam) -> String {
    if seam.kind == SeamKind::Dart {
        return sew_dart(design, name, letter, seam);
    }
    let layers = seam.layers.iter();
    let layers: Vec<String> = layers
        .map(|l| run_names(design, &l.runs).join(" + "))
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
    let total = layer_lengths(design, seam)
        .first()
        .map_or(0.0, |l| l.first_mm);
    let origin = match seam_start(design, seam) {
        Some((edge, point)) => format!(" from the {point} end of {edge}"),
        None => " from the start of the seam".to_owned(),
    };
    for caught in &seam.caught {
        sentences.push(format!(
            "Catch the {} of {} between the layers, with its middle {}{origin}",
            caught.end.edge(),
            caught.trim,
            rounded(caught.at * total)
        ));
    }
    if let Some((start, end)) = seam.opening {
        let (from, to) = (rounded(start * total), rounded(end * total));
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

fn target(design: &Design, letters: &BTreeMap<String, String>, on: &Target) -> String {
    match on {
        Target::Seam { seam } => format!("seam {} ({seam})", letters[seam]),
        Target::Edges { edges } => edge_names(design, edges).join(" + "),
        Target::Piece { piece } => piece.clone(),
    }
}

/// How a strap is made of its strip.
fn make(trim: &Trim, name: &str) -> String {
    let Made::Fabric {
        fold,
        closed,
        allowance_mm,
    } = &trim.made
    else {
        return format!("Take {name}");
    };
    let width = length(trim.width_mm);
    if *fold == StripFold::InFour {
        let ends = match closed {
            [true, true] => "fold 10 mm in at both ends, ",
            [true, false] => "fold 10 mm in at the start, ",
            [false, true] => "fold 10 mm in at the end, ",
            [false, false] => "",
        };
        return format!(
            "Make {name}: {ends}press both long edges to the middle with wrong sides together, fold the strip in half along the middle, and stitch along both long sides. It is {width} wide then"
        );
    }
    let (ends, gap) = match closed {
        [true, true] => (
            " and both ends",
            ". Leave a gap of 80 mm in the long side to turn it through, and sew the gap shut afterward",
        ),
        [false, false] => ("", ""),
        _ => (" and the closed end", ""),
    };
    format!(
        "Make {name}: fold the strip in half along its length with right sides together, and sew the long side{ends} with {} allowance{gap}. Trim the corners, turn it right side out, and press. It is {width} wide then",
        length(*allowance_mm)
    )
}

fn make_bow(name: &str, bow: &Bow) -> String {
    let Bow { loops, knot, .. } = bow;
    let tails = bow.tails.as_ref().map_or(String::new(), |tails| {
        format!("Fold {tails} at its middle and lay it behind the loops. ")
    });
    format!(
        "Make {name}: bring the ends of {loops} to its middle, one 20 mm over the other, and stitch through all layers there. Gather the middle by hand to about a third of its height. {tails}Wrap {knot} around the middle, and sew its ends together at the back. The bow is {} wide and {} high then",
        length(bow.width_mm),
        length(bow.height_mm)
    )
}

/// What a step stuffs in, as a weight in grams and a volume in liters.
fn stuffing(design: &Design, step: usize) -> Option<(&str, f64, f64)> {
    let Operation::Stuff {
        filling,
        volume_mm3,
        ..
    } = &design.steps[step].operation
    else {
        return None;
    };
    let liters = volume_mm3.or_else(|| stuffed_volume_mm3(design, step))? / 1e6;
    Some((
        filling,
        design.fillings[filling].grams_per_liter * liters,
        liters,
    ))
}

/// Two digits are more than a rough volume deserves.
fn about(value: f64) -> String {
    let step = 10_f64.powf((value.max(1e-9).log10().floor() - 1.0).max(-1.0));
    let rounded = (value / step).round() * step;
    if step < 1.0 {
        format!("{rounded:.1}")
    } else {
        format!("{rounded:.0}")
    }
}

fn centimeters(mm: f64) -> String {
    // Rounding up, but not for the last bit of a length that was added up.
    format!("{:.0} cm", (mm / 10.0 - 1e-6).ceil())
}

/// What to buy besides fabric. The design must have no structure errors.
#[must_use]
pub fn shopping_list(design: &Design) -> Vec<String> {
    let mut out = Vec::new();
    for strip in bought(design) {
        let total: f64 = strip.lengths_mm.iter().sum();
        let thick = if strip.is_round { "thick" } else { "wide" };
        let pieces: Vec<String> = strip.lengths_mm.iter().map(|l| centimeters(*l)).collect();
        let cut = if pieces.len() > 1 {
            format!(", cut into {}", pieces.join(" + "))
        } else {
            String::new()
        };
        out.push(format!(
            "{}, {} {thick}: {}{cut}",
            strip.what,
            length(strip.width_mm),
            centimeters(total)
        ));
    }
    let mut fillings: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    for step in 0..design.steps.len() {
        if let Some((name, grams, liters)) = stuffing(design, step) {
            let sum = fillings.entry(name).or_default();
            *sum = (sum.0 + grams, sum.1 + liters);
        }
    }
    let is_guess = design.steps.iter().any(|s| {
        matches!(
            s.operation,
            Operation::Stuff {
                volume_mm3: None,
                ..
            }
        )
    });
    for (name, (grams, liters)) in fillings {
        let guess = if is_guess {
            ". A rough guess from the size of the pieces"
        } else {
            ""
        };
        out.push(format!(
            "{name}: about {} g for {} liters{guess}",
            about(grams),
            about(liters)
        ));
    }
    let mut binding = 0.0;
    for (name, piece) in &design.pieces {
        let bound = piece.finishes.iter().filter(|(_, f)| **f == Finish::Bound);
        let edges: Vec<EdgeName> = bound
            .map(|(edge, _)| EdgeName {
                piece: name.clone(),
                edge: edge.clone(),
            })
            .collect();
        binding += edges_length_mm(design, &edges);
    }
    let seams = design.seams.values().filter(|s| s.kind == SeamKind::Bound);
    let seams = seams.filter_map(|s| layer_lengths(design, s).first().map(|l| l.first_mm));
    binding += seams.sum::<f64>();
    if binding > 0.0 {
        out.push(format!(
            "Binding: {} of edges to bind, and some more for the joins",
            centimeters(binding)
        ));
    }
    for item in &design.purchases {
        let count = item.count.map_or(String::new(), |n| format!("{n} x "));
        let long = item
            .length_mm
            .map_or(String::new(), |mm| format!(", {}", centimeters(mm)));
        out.push(format!("{count}{}{long}", item.what));
    }
    out
}

/// One sentence for each step. The design must have no structure errors.
#[must_use]
pub fn instructions(design: &Design) -> Vec<String> {
    let letters = seam_letters(design);
    let describe = |(i, operation): (usize, &Operation)| match operation {
        Operation::Make { trim } => make(&design.trims[trim], trim),
        Operation::MakeBow { bow } => make_bow(bow, &design.bows[bow]),
        Operation::Attach { what, piece, mark } => {
            let what = match what {
                Attached::Trim { trim, end: None } => trim.clone(),
                Attached::Trim {
                    trim,
                    end: Some(end),
                } => format!("the {} of {trim}", end.edge()),
                Attached::Bow { bow } => bow.clone(),
            };
            format!("Stitch {what} onto {piece} at the mark \"{mark}\"")
        }
        Operation::Thread { trim, through } => {
            let name = edge_names(design, through).join(" + ");
            let (tunnel, trim_mm) = (
                edges_length_mm(design, through),
                design.trims[trim].length_mm,
            );
            let gathers = if trim_mm < tunnel {
                format!(
                    ", which gathers {} to {}",
                    rounded(tunnel),
                    rounded(trim_mm)
                )
            } else {
                String::new()
            };
            format!("Pull {trim} through the hem of {name}{gathers}")
        }
        Operation::Stuff { through, .. } => {
            let how_much = stuffing(design, i).map_or(String::new(), |(name, grams, _)| {
                format!(" with {name}, about {} g", about(grams))
            });
            format!(
                "Stuff the work through {}{how_much}",
                target(design, &letters, through)
            )
        }
        Operation::Sew { seam } => sew(design, seam, &letters[seam], &design.seams[seam]),
        Operation::Close { seam } => {
            format!("Sew the opening of seam {} ({seam}) shut", letters[seam])
        }
        Operation::Turn { through } => {
            format!(
                "Turn the work right side out through {}",
                target(design, &letters, through)
            )
        }
        Operation::Press { target: on } => format!("Press {}", target(design, &letters, on)),
        Operation::Topstitch { target: on } => {
            format!("Topstitch {}", target(design, &letters, on))
        }
        Operation::Fuse { piece, onto } => format!("Fuse {piece} to the wrong side of {onto}"),
        Operation::Finish { edges } => {
            let name = edge_names(design, edges).join(" + ");
            let finish = |e: &EdgeName| design.pieces[&e.piece].finishes.get(&e.edge);
            match edges.first().and_then(finish) {
                Some(Finish::Hem { depth_mm, folds }) => format!(
                    "Hem {name}: fold {} to the wrong side, {folds} times, and stitch",
                    length(*depth_mm)
                ),
                Some(Finish::Serged { .. }) => format!("Serge {name}"),
                Some(Finish::Bound) => {
                    let shape = |e: &EdgeName| {
                        let panel = design.panel_of(&e.piece)?;
                        EdgeShape::new(panel, panel.edges.get(&e.edge)?)
                    };
                    let total = edges.iter().filter_map(shape).map(|s| s.length_mm).sum();
                    format!("Bind {name}, which is {} long", rounded(total))
                }
                _ => format!("Leave {name} as cut"),
            }
        }
        _ => String::new(),
    };
    let line = |(i, step): (usize, &Step)| {
        let (text, note) = (describe((i, &step.operation)), &step.note);
        match note {
            Some(note) if text.is_empty() => format!("{note}."),
            Some(note) => format!("{text}: {note}."),
            None => format!("{text}."),
        }
    };
    design.steps.iter().enumerate().map(line).collect()
}
