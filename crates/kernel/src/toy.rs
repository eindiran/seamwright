//! What a small child must not get at. Two hazards that a design shows by itself: small parts, and long
//! cords. A toy that is sold has to be tested.

use seamwright_model::{Code, Design, Diagnostic, Kind, Operation};

/// Under this age, nothing that comes off may be small enough to swallow. Fabric, yarn, elastic, and
/// string are exempt: <https://www.law.cornell.edu/cfr/text/16/1501.4>.
const SMALL_PARTS_YEARS: f64 = 3.0;
/// Under this age, a cord or strap must not be long enough to go around a neck: ASTM F963, 4.14.1, as in
/// <https://www.cpsc.gov/s3fs-public/ProposedRevisionofASTMF963MandatoryToyStandard.pdf>.
const CORDS_YEARS: f64 = 1.5;
const LONGEST_CORD_MM: f64 = 12.0 * 25.4;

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

pub(crate) fn toy(design: &Design) -> Vec<Diagnostic> {
    let Some(age) = design.for_age_years else {
        return Vec::new();
    };
    let hazard = |message: String| Diagnostic::warning(Code::ToySafety, message);
    let mut found = Vec::new();
    if age < SMALL_PARTS_YEARS {
        let small = |what: &str| {
            hazard(format!(
                "a child under 3 can swallow \"{what}\" when it comes off"
            ))
            .with_help("embroider it, or make it of fabric")
        };
        let is_hard = |what: &str| {
            let what = what.to_lowercase();
            !SOFT.iter().any(|soft| what.contains(soft))
        };
        let bought = design.purchases.iter();
        let bought = bought.filter(|p| p.length_mm.is_none() && is_hard(&p.what));
        found.extend(bought.map(|p| small(&p.what)));
        for (i, step) in design.steps.iter().enumerate() {
            if let Operation::Zip { what, .. } = &step.operation {
                let at = design.source(Kind::Step, &i.to_string());
                found.push(small(&format!("the pull of the {what}")).at(at));
            }
        }
        let pulls = design.zippers.values();
        found.extend(pulls.map(|zip| small(&format!("the pull of the {}", zip.what))));
    }
    if age < CORDS_YEARS {
        let long = design
            .trims
            .iter()
            .filter(|(_, t)| t.length_mm >= LONGEST_CORD_MM);
        found.extend(long.map(|(name, trim)| {
            hazard(format!(
                "\"{name}\" is {:.0} mm long, and can go around the neck of a child under 18 months",
                trim.length_mm
            ))
            .with_help("make it shorter than 300 mm, or sew it down along its length")
        }));
    }
    found
}
