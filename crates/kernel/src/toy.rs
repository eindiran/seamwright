//! What a small child must not get at, as far as a design shows it by itself: small parts, long cords, and
//! padding in the bed of a baby. What is sold has to be tested.

use seamwright_model::{Code, Construction, Design, Diagnostic, Kind, Made, Operation};

use crate::trims::strap_on_line;

/// Under this age, nothing that comes off may be small enough to swallow. Fabric, yarn, elastic, and
/// string are exempt: <https://www.law.cornell.edu/cfr/text/16/1501.4>.
const SMALL_PARTS_YEARS: f64 = 3.0;
/// Under this age, a cord or strap must not be long enough to go around a neck: ASTM F963, 4.14.1, as in
/// <https://www.cpsc.gov/s3fs-public/ProposedRevisionofASTMF963MandatoryToyStandard.pdf>.
const CORDS_YEARS: f64 = 1.5;
/// The same in a bed, where nobody looks on. A choice of this program, and in no standard.
const CORDS_IN_BED_YEARS: f64 = 3.0;
const LONGEST_CORD_MM: f64 = 12.0 * 25.4;
/// Until this age, soft and padded things stay out of the bed:
/// <https://www.healthychildren.org/English/ages-stages/baby/sleep/Pages/a-parents-guide-to-safe-sleep.aspx>.
const PADDING_IN_BED_YEARS: f64 = 1.0;

/// Bought things with one of these words are no small parts.
const SOFT: [&str; 10] = [
    "batting",
    "elastic",
    "fabric",
    "felt",
    "floss",
    "interfacing",
    "ribbon",
    "tape",
    "thread",
    "yarn",
];
/// With one of these they are, also when they are covered with fabric or sit on a tape. What is sold as
/// a thread is meant for them, such as button thread.
const HARD: [&str; 11] = [
    "bead", "bell", "buckle", "button", "eyelet", "magnet", "pellet", "rivet", "sequin", "snap",
    "stud",
];
/// Small grains that fill a toy instead of fiber.
const GRAINS: [&str; 9] = [
    "bead", "bean", "glass", "grain", "lentil", "pellet", "rice", "sand", "seed",
];

fn has_word(what: &str, words: &[&str]) -> bool {
    let what = what.to_lowercase();
    let mut parts = what.split(|c: char| !c.is_alphanumeric());
    parts.any(|part| {
        words
            .iter()
            .any(|w| part == *w || part.strip_suffix('s') == Some(w))
    })
}

/// Whether a child can swallow a part of something that is bought.
fn has_small_parts(what: &str, is_length: bool) -> bool {
    if has_word(what, &HARD) {
        return !has_word(what, &["thread"]);
    }
    let what = what.to_lowercase();
    !is_length && !SOFT.iter().any(|soft| what.contains(soft))
}

pub(crate) fn toy(design: &Design) -> Vec<Diagnostic> {
    let Some(age) = design.for_age_years else {
        return Vec::new();
    };
    let mut found = Vec::new();
    if age < SMALL_PARTS_YEARS {
        found.extend(small_parts(design));
    }
    let is_long_allowed = if design.is_for_bed {
        age >= CORDS_IN_BED_YEARS
    } else {
        age >= CORDS_YEARS
    };
    if !is_long_allowed {
        found.extend(long_cords(design));
    }
    if design.is_for_bed && age < PADDING_IN_BED_YEARS && is_padded(design) {
        let message = "it is padded, and the American Academy of Pediatrics advises to keep soft and padded things out of the bed of a baby up to 1 year";
        found.push(
            hazard(message.to_owned())
                .with_help("advise against it, and tell the user about the danger of suffocation"),
        );
    }
    found
}

fn hazard(message: String) -> Diagnostic {
    Diagnostic::warning(Code::ToySafety, message)
}

fn small_parts(design: &Design) -> Vec<Diagnostic> {
    let small = |what: &str| {
        hazard(format!(
            "a child under 3 can swallow \"{what}\" when it comes off"
        ))
        .with_help("embroider it, or make it of fabric")
    };
    let bought = design.purchases.iter();
    let bought = bought.filter(|p| has_small_parts(&p.what, p.length_mm.is_some()));
    let mut found: Vec<Diagnostic> = bought.map(|p| small(&p.what)).collect();
    let straps = design.trims.values().filter_map(|trim| match &trim.made {
        Made::Bought { what, .. } if has_small_parts(what, true) => Some(small(what)),
        _ => None,
    });
    found.extend(straps);
    for (i, step) in design.steps.iter().enumerate() {
        if let Operation::Zip { what, .. } = &step.operation {
            let at = design.source(Kind::Step, &i.to_string());
            found.push(small(&format!("the pull of the {what}")).at(at));
        }
    }
    let pulls = design.zippers.values();
    found.extend(pulls.map(|zip| small(&format!("the pull of the {}", zip.what))));
    let grains = design
        .fillings
        .keys()
        .filter(|name| has_word(name, &GRAINS));
    found.extend(grains.map(|name| {
        hazard(format!(
            "a child under 3 can swallow \"{name}\" when a seam opens"
        ))
        .with_help("take fiberfill, which is in one piece")
    }));
    found
}

fn long_cords(design: &Design) -> impl Iterator<Item = Diagnostic> {
    let whose = if design.is_for_bed {
        "a child under 3 in bed"
    } else {
        "a child under 18 months"
    };
    let trims = design.trims.iter();
    let long = trims.filter(|(_, t)| t.length_mm >= LONGEST_CORD_MM);
    // What is stitched down along a line is no loose strap.
    let is_loose = |name: &str| {
        !design
            .steps
            .iter()
            .any(|s| strap_on_line(design, &s.operation) == Some(name))
    };
    let long = long.filter(move |(name, _)| is_loose(name));
    long.map(move |(name, trim)| {
        hazard(format!(
            "\"{name}\" is {:.0} mm long, and can go around the neck of {whose}",
            trim.length_mm
        ))
        .with_help("make it shorter than 300 mm, or sew it down along its length")
    })
}

/// Whether there is batting or stuffing in it.
fn is_padded(design: &Design) -> bool {
    /// Interfacing and felt are thinner.
    const BATTING_MM: f64 = 1.5;
    let is_batting = |name: &String| {
        design.materials.get(name).is_some_and(|m| {
            let thick = m.thickness_mm.as_ref().map_or(0.0, |t| t.value);
            m.construction == Construction::Nonwoven && thick > BATTING_MM
        })
    };
    let is_stuffed = |s: &seamwright_model::Step| matches!(s.operation, Operation::Stuff { .. });
    let mut used = design.pieces.keys().filter_map(|p| design.panel_of(p));
    used.any(|panel| is_batting(&panel.material)) || design.steps.iter().any(is_stuffed)
}
