//! What to cut, and what to buy.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use seamwright_kernel::{
    CutPattern, bought, fabric_layouts, finished_length_mm, layer_lengths, stuffed_volume_mm3,
    zip_length_mm,
};
use seamwright_model::{
    BoughtKind, Construction, Design, EdgeName, Finish, Operation, SeamKind, WarpWeft,
};

use crate::describe::{length, rounded};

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
        let whole = if let Some(other) = &p.same_as {
            &format!(". It has the same shape as {other}: use that pattern")
        } else if p.is_strip {
            ". Measure this strip on the fabric. The PDF has no pages for it"
        } else if p.is_uneven {
            ". It is printed whole, because its two sides differ in allowance, notches, or what is sewn on"
        } else {
            ""
        };
        format!(
            "{}: cut {}{on_fold} from {}{turned} ({} {across}, {} along it): {}{whole}",
            p.title,
            p.pieces.len(),
            p.material,
            rounded(width),
            rounded(height),
            p.pieces.join(", ")
        )
    };
    patterns.iter().map(line).collect()
}

/// What a step stuffs in, as a weight in grams and a volume in liters.
pub(crate) fn stuffing(design: &Design, step: usize) -> Option<(&str, f64, f64)> {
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
pub(crate) fn about(value: f64) -> String {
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

/// How much of each fabric to buy, and what to know before cutting it.
#[must_use]
pub fn fabric_list(design: &Design, patterns: &[CutPattern]) -> Vec<String> {
    let needs = fabric_layouts(design, patterns);
    let mut out = Vec::new();
    // Writing to a String cannot fail.
    for (name, material) in &design.materials {
        if patterns.iter().all(|p| p.material != *name) {
            continue;
        }
        let mut text = match needs.iter().find(|n| n.material == *name) {
            Some(need) => format!(
                "{name}: {} of fabric that is {} wide, with the pieces close together, as the PDF shows them",
                centimeters((need.length_mm / 50.0).ceil() * 50.0),
                centimeters(need.width_mm)
            ),
            None => format!("{name}: how much is not known, because its usable_width is not given"),
        };
        if let Some(WarpWeft { warp, weft }) = material.shrinkage.as_ref().map(|s| s.value)
            && warp.max(weft) > 0.0
        {
            let _ = write!(
                text,
                ". Wash it before cutting: it shrinks by {:.0} percent along and {:.0} percent across, which is included",
                warp * 100.0,
                weft * 100.0
            );
        }
        if let Some(WarpWeft { warp, weft }) = material.stretch.as_ref().map(|s| s.value)
            && warp.max(weft) > 0.05
        {
            let way = if weft >= warp { "across" } else { "along" };
            let _ = write!(
                text,
                ". It stretches most {way} the grain line of the pattern"
            );
        }
        if material.one_way {
            text += ". Its pile or print runs one way: lay every pattern with its top toward the same end";
        }
        if material.construction == Construction::Knit {
            text += ". Sew it with a stretch or zigzag stitch and a ballpoint or stretch needle";
        }
        out.push(text);
    }
    out
}

/// The zips that seams hold by their sides.
fn zips(design: &Design) -> impl Iterator<Item = String> {
    design.zippers.iter().map(|(name, zipper)| {
        let least = if zipper.length_mm.is_none() {
            " or longer"
        } else {
            ""
        };
        format!(
            "{}, {} wide with its tape: {}{least}, for \"{name}\"",
            zipper.what,
            length(zipper.width_mm),
            centimeters(zip_length_mm(design, name))
        )
    })
}

/// The length of all edges that a binding goes around.
fn binding_mm(design: &Design) -> f64 {
    let mut binding = 0.0;
    for (name, piece) in &design.pieces {
        let bound = piece.finishes.iter().filter(|(_, f)| **f == Finish::Bound);
        let edges: Vec<EdgeName> = bound
            .map(|(edge, _)| EdgeName {
                piece: name.clone(),
                edge: edge.clone(),
            })
            .collect();
        binding += finished_length_mm(design, &edges);
    }
    let seams = design.seams.values().filter(|s| s.kind == SeamKind::Bound);
    let seams = seams.filter_map(|s| layer_lengths(design, s).first().map(|l| l.first_mm));
    binding + seams.sum::<f64>()
}

/// What to buy besides fabric. The design must have no structure errors.
#[must_use]
pub fn shopping_list(design: &Design) -> Vec<String> {
    let mut out = Vec::new();
    for strip in bought(design) {
        // Each piece is cut to whole centimeters, so those are added up.
        let total: f64 = strip
            .lengths_mm
            .iter()
            .map(|l| (l / 10.0 - 1e-6).ceil() * 10.0)
            .sum();
        let thick = if strip.kind == BoughtKind::Cord {
            "thick"
        } else {
            "wide"
        };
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
    for step in &design.steps {
        if let Operation::Zip { seam, what } = &step.operation
            && let Some((from, to)) = design.seams[seam].opening
        {
            let total = layer_lengths(design, &design.seams[seam])
                .first()
                .map_or(0.0, |l| l.first_mm);
            out.push(format!(
                "{what}, {} long, for seam \"{seam}\"",
                centimeters((to - from) * total)
            ));
        }
    }
    out.extend(zips(design));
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
            "{name}: about {} g for {} liters, at {:.0} g per liter{guess}",
            about(grams),
            about(liters),
            design.fillings[name].grams_per_liter
        ));
    }
    let binding = binding_mm(design);
    if binding > 0.0 {
        out.push(format!(
            "Binding: {} of edges to bind, and some more for the joins",
            centimeters(binding)
        ));
    }
    let threads = design.steps.iter().filter_map(|s| match &s.operation {
        Operation::Embroider { thread, .. } => Some(thread),
        _ => None,
    });
    out.extend(threads.collect::<BTreeSet<_>>().into_iter().cloned());
    for item in &design.purchases {
        let count = item.count.map_or(String::new(), |n| format!("{n} x "));
        let long = item
            .length_mm
            .map_or(String::new(), |mm| format!(", {}", centimeters(mm)));
        out.push(format!("{count}{}{long}", item.what));
    }
    out
}
