//! What to cut, and how much fabric to buy.

use std::collections::BTreeMap;
use std::fmt::Write;

use seamwright_kernel::{CutPattern, fabric_layouts, stuffed_volume_mm3};
use seamwright_model::{Construction, Design, Operation, WarpWeft};

use crate::describe::rounded;

/// Which of the pieces are cut turned over, in brackets, unless it is all of them or too many to name.
pub(crate) fn turned_names(pattern: &CutPattern) -> String {
    const MOST: usize = 3;
    let turned = &pattern.mirrored;
    if turned.len() == pattern.pieces.len() || turned.len() > MOST {
        String::new()
    } else {
        format!(" ({})", turned.join(", "))
    }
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
        let turned = match p.mirrored.len() {
            0 => String::new(),
            m if m == p.pieces.len() => ", with the pattern turned over".to_owned(),
            m => format!(
                ", {} of them with the pattern turned over{}",
                m * p.make,
                turned_names(p)
            ),
        };
        let each = if p.make > 1 {
            format!(", {} for each", p.pieces.len())
        } else {
            String::new()
        };
        let whole = if let Some(other) = &p.same_as {
            &format!(". It has the same shape as {other}: use that pattern")
        } else if p.is_strip {
            ". Measure it on the fabric. The PDF has no pages for it"
        } else if let Some((other, is_turned)) = &p.outline_of {
            let turned = if *is_turned { " turned over" } else { "" };
            let known = patterns.iter().find(|q| q.title == *other);
            let advice = if known.is_some_and(|q| q.material == p.material) {
                ". With one panel for both, the PDF has fewer pages"
            } else {
                ""
            };
            &format!(". Its outline is that of {other}{turned}{advice}")
        } else if p.is_uneven {
            ". It is printed whole, because its two sides differ in allowance, notches, or what is sewn on"
        } else {
            ""
        };
        format!(
            "{}: cut {}{on_fold} from {}{each}{turned} ({} {across}, {} along it): {}{whole}",
            p.title,
            p.pieces.len() * p.make,
            p.material,
            rounded(width),
            rounded(height),
            p.pieces.join(", ")
        )
    };
    patterns.iter().map(line).collect()
}

/// What a step stuffs in, as a weight in grams and a volume in liters.
pub(crate) fn stuffing(design: &Design, step: usize) -> Option<(&str, Option<f64>, f64)> {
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
        design.fillings[filling].grams_per_liter.map(|g| g * liters),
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

pub(crate) fn centimeters(mm: f64) -> String {
    // Rounding up, but not for the last bit of a length that was added up.
    format!("{:.0} cm", (mm / 10.0 - 1e-6).ceil())
}

/// How much of each fabric to buy for some designs, and what to know before cutting it.
#[must_use]
pub fn fabric_list(designs: &[(&Design, &[CutPattern])]) -> Vec<String> {
    let needs = fabric_layouts(designs);
    let mut out = Vec::new();
    let mut materials = BTreeMap::new();
    for (design, patterns) in designs {
        for name in patterns.iter().map(|p| &p.material) {
            materials.entry(name).or_insert(&design.materials[name]);
        }
    }
    // Writing to a String cannot fail.
    for (name, material) in materials {
        let mut text = match needs.iter().find(|n| n.material == *name) {
            Some(need) => format!(
                "{name}: {} of fabric that is {} wide",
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
                ". It shrinks by {:.0} percent along and {:.0} percent across. That much more is in this length, so buy it, wash it, and then cut the pieces as printed",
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
