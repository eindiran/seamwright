//! What a small child must not get at, as far as a design shows it by itself: small parts, long cords, and
//! padding in the bed of a baby. What is sold has to be tested.

use std::collections::{BTreeMap, BTreeSet};

use seamwright_model::{Attached, Code, Construction, Design, Diagnostic, Kind, Made, Operation};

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
const SOFT: [&str; 11] = [
    "batting",
    "elastic",
    "fabric",
    "felt",
    "floss",
    "interfacing",
    "label",
    "ribbon",
    "tape",
    "thread",
    "yarn",
];
/// With one of these they are, also when they are covered with fabric or sit on a tape. What is sold as
/// a thread is meant for them, such as button thread.
const HARD: [&str; 19] = [
    "bead",
    "bell",
    "buckle",
    "button",
    "charm",
    "eyelet",
    "magnet",
    "marble",
    "pellet",
    "pom",
    "pompom",
    "pompon",
    "popper",
    "rhinestone",
    "rivet",
    "sequin",
    "snap",
    "stud",
    "toggle",
];
/// Small things of soft material, where they are bought one by one.
const SMALL: [&str; 4] = ["ball", "flower", "roses", "rosette"];
/// Stuffing that stays in one piece. Everything else that a toy is filled with is in grains or crumbs.
const FIBERS: [&str; 15] = [
    "batting",
    "cotton",
    "fiber",
    "fiberfill",
    "fibre",
    "fibrefill",
    "fil",
    "fluff",
    "kapok",
    "polyester",
    "polyfill",
    "roving",
    "stuffing",
    "wadding",
    "wool",
];
/// Grains, also next to one of those words, as in "polyester pellets".
const GRAINS: [&str; 10] = [
    "ball", "bead", "bean", "glass", "grain", "lentil", "pellet", "rice", "sand", "seed",
];
/// What makes a thing padded, whatever it is made of.
const PADDING: [&str; 10] = [
    "batting",
    "cushion",
    "down",
    "feather",
    "fiberfill",
    "foam",
    "pad",
    "padding",
    "pillow",
    "wadding",
];

fn words(what: &str) -> Vec<String> {
    let what = what.to_lowercase();
    let parts = what.split(|c: char| !c.is_alphanumeric());
    parts.filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

/// Whether a word is a form of another, as "beads", "beaded", and "beading" are of "bead".
fn is_form(word: &str, of: &str) -> bool {
    let rest = word.strip_prefix(of);
    rest.is_some_and(|end| ["", "s", "ed", "ded", "ped", "ing"].contains(&end))
}

fn has_word(what: &str, wanted: &[&str]) -> bool {
    let words = words(what);
    words.iter().any(|w| wanted.iter().any(|of| is_form(w, of)))
}

/// Whether a child can swallow a part of something that is bought.
fn has_small_parts(what: &str, is_length: bool) -> bool {
    let is_thread = has_word(what, &["thread", "yarn"]);
    if has_word(what, &HARD) || (!is_length && has_word(what, &SMALL)) {
        return !is_thread;
    }
    let is_soft = {
        let what = what.to_lowercase();
        SOFT.iter().any(|soft| what.contains(soft))
    };
    !is_length && !is_soft && !has_word(what, &PADDING)
}

/// Whether a material is called felt, which is cloth as often as it is padding.
#[must_use]
pub fn is_felt(material: &str) -> bool {
    has_word(material, &["felt"])
}

/// Whether stuffing is of small pieces. "sand-colored fiberfill" is not.
#[must_use]
pub fn is_grainy(what: &str) -> bool {
    let words = words(what);
    let grains = words.iter().enumerate().any(|(i, word)| {
        let is_color = words
            .get(i + 1)
            .is_some_and(|next| next.starts_with("colo"));
        !is_color && GRAINS.iter().any(|of| is_form(word, of))
    });
    grains || !has_word(what, &FIBERS)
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
    let grains = design.fillings.keys().filter(|name| is_grainy(name));
    found.extend(grains.map(|name| {
        hazard(format!(
            "a child under 3 can swallow \"{name}\" when a seam opens"
        ))
        .with_help("take fiberfill, which is in one piece")
    }));
    found
}

/// The two longest ties whose free ends can be tied together: each is held at one end, and both on one
/// piece.
fn longest_pair(design: &Design) -> Option<([&str; 2], f64)> {
    let mut held: BTreeMap<&str, Vec<BTreeSet<&str>>> = BTreeMap::new();
    for seam in design.seams.values() {
        let runs = seam.layers.iter().flat_map(|l| &l.runs);
        let pieces: BTreeSet<&str> = runs.map(|r| r.piece.as_str()).collect();
        for caught in &seam.caught {
            held.entry(&caught.trim).or_default().push(pieces.clone());
        }
    }
    for step in &design.steps {
        if let Operation::Attach { what, piece, .. } = &step.operation
            && let Attached::Trim { trim, end: Some(_) } = what
        {
            let place = BTreeSet::from([piece.as_str()]);
            held.entry(trim).or_default().push(place);
        }
    }
    let ties = held.iter().filter(|(_, places)| places.len() == 1);
    let ties = ties
        .filter_map(|(name, places)| Some((*name, &places[0], design.trims.get(*name)?.length_mm)));
    let ties: Vec<_> = ties.collect();
    let pairs = ties.iter().enumerate().flat_map(|(i, a)| {
        let others = ties[i + 1..].iter();
        others
            .filter(|b| !a.1.is_disjoint(b.1))
            .map(|b| ([a.0, b.0], a.2 + b.2))
    });
    pairs.max_by(|a, b| a.1.total_cmp(&b.1))
}

fn long_cords(design: &Design) -> Vec<Diagnostic> {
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
    let mut found: Vec<Diagnostic> = long
        .map(move |(name, trim)| {
            hazard(format!(
                "\"{name}\" is {:.0} mm long, and can go around the neck of {whose}",
                trim.length_mm
            ))
            .with_help("make it shorter than 300 mm, or sew it down along its length")
        })
        .collect();
    if found.is_empty()
        && let Some(([a, b], length)) = longest_pair(design)
        && length >= LONGEST_CORD_MM
    {
        let message = format!(
            "\"{a}\" and \"{b}\" are {length:.0} mm long when they are tied together, and can go around the neck of {whose}"
        );
        found.push(hazard(message).with_help(
            "close it with hook-and-loop tape that opens under a pull, or make the two shorter than 300 mm together",
        ));
    }
    found
}

/// Whether there is batting, foam, or stuffing in it. What is not known to be thin counts as padding.
fn is_padded(design: &Design) -> bool {
    /// Interfacing and felt are thinner.
    const BATTING_MM: f64 = 1.5;
    let is_batting = |name: &String| {
        design.materials.get(name).is_some_and(|m| {
            let thick = m.thickness_mm.as_ref().map(|t| t.value);
            let is_thin = thick.map_or_else(
                || has_word(name, &["felt", "interfacing", "stabilizer"]),
                |mm| mm <= BATTING_MM,
            );
            has_word(name, &PADDING) || (m.construction == Construction::Nonwoven && !is_thin)
        })
    };
    if design.purchases.iter().any(|p| has_word(&p.what, &PADDING)) {
        return true;
    }
    let is_stuffed = |s: &seamwright_model::Step| {
        matches!(
            s.operation,
            Operation::Stuff { .. } | Operation::InsertPad { .. }
        )
    };
    let mut used = design.pieces.keys().filter_map(|p| design.panel_of(p));
    used.any(|panel| is_batting(&panel.material)) || design.steps.iter().any(is_stuffed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_parts_are_known_by_their_words() {
        for what in [
            "beaded trim",
            "pompom trim",
            "popper tape",
            "studded ribbon",
        ] {
            assert!(has_small_parts(what, true), "{what} by length");
        }
        for what in ["felt balls", "ribbon roses", "KAM snaps", "googly eyes"] {
            assert!(has_small_parts(what, false), "{what}");
        }
        for what in ["lace", "bell-shaped fringe thread", "rose ribbon"] {
            assert!(!has_small_parts(what, true), "{what} by length");
        }
        for what in [
            "button thread",
            "ball of yarn",
            "foam pad 40 x 30 cm",
            "elastic",
        ] {
            assert!(!has_small_parts(what, false), "{what}");
        }
    }

    #[test]
    fn only_fibers_stay_in_one_piece() {
        for what in [
            "polyester fiberfill",
            "sand-colored fiberfill",
            "Poly-Fil",
            "wool",
        ] {
            assert!(!is_grainy(what), "{what}");
        }
        for what in [
            "cherry pits",
            "flaxseed",
            "polystyrene balls",
            "polyester pellets",
            "fiberfill with glass beads",
        ] {
            assert!(is_grainy(what), "{what}");
        }
    }
}
