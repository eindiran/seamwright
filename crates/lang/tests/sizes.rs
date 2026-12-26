//! Designs in several sizes.

use std::path::Path;
use std::sync::OnceLock;

use seamwright_kernel::{check, check_sizes, cut_patterns};
use seamwright_lang::{evaluate, evaluate_sizes};
use seamwright_model::{Code, Design};

fn example(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name);
    std::fs::read_to_string(path).expect("the example exists")
}

/// The top in five sizes, with the measurements of the example as the base.
fn top() -> String {
    let source = example("top.star");
    let start = source
        .find("chest = measured")
        .expect("the top has a chest");
    let end = source
        .find("head = assumed")
        .expect("the top has a head opening");
    let table = r#"size = sizes(
    ["XS", "S", "M", "L", "XL"],
    base = "M",
    origin = given_by("test"),
    chest = [80, 88, 96, 104, 112] * cm,
    bicep = grade(30 * cm, by = 1.5 * cm),
    shoulders = grade(40 * cm, by = [1, 1, 1.5, 1.5] * cm),
)
chest, bicep, shoulders = size.chest, size.bicep, size.shoulders
"#;
    format!("{}{table}{}", &source[..start], &source[end..])
}

/// Every size of a design, from small to large.
fn all_sizes(source: &str) -> Vec<Design> {
    let base = evaluate("test.star", source).expect("the base size runs");
    let count = base
        .sizes
        .as_ref()
        .expect("the design has sizes")
        .names
        .len();
    let others: Vec<usize> = (0..count).collect();
    let mut out: Vec<Design> = evaluate_sizes("test.star", source, &base, &others)
        .into_iter()
        .map(|(_, design)| design.expect("every size runs"))
        .collect();
    out.push(base);
    out.sort_by_key(|d| d.sizes.as_ref().map(|t| t.current));
    out
}

/// The top as it should be, solved once for all tests.
fn good_top() -> &'static [Design] {
    static SIZES: OnceLock<Vec<Design>> = OnceLock::new();
    SIZES.get_or_init(|| all_sizes(&top()))
}

/// What the checks across sizes find, each kind once.
fn found(source: &str) -> Vec<Code> {
    across(&all_sizes(source))
}

fn across(sizes: &[Design]) -> Vec<Code> {
    let sizes: Vec<Option<&Design>> = sizes.iter().map(Some).collect();
    let mut codes: Vec<Code> = check_sizes(&sizes).iter().map(|d| d.code).collect();
    codes.dedup();
    codes
}

fn error(source: &str) -> String {
    evaluate("test.star", source)
        .expect_err("the table is wrong")
        .message
}

fn input(design: &Design, name: &str) -> f64 {
    design.inputs[name].value.value
}

#[test]
fn every_size_has_its_own_measurements() {
    let sizes = good_top();
    let of = |name: &str| sizes.iter().map(|d| input(d, name)).collect::<Vec<_>>();
    assert_eq!(of("chest"), [800.0, 880.0, 960.0, 1040.0, 1120.0]);
    assert_eq!(of("bicep"), [270.0, 285.0, 300.0, 315.0, 330.0]);
    // The steps of a list are between neighbors, so two of them lie below the base.
    assert_eq!(of("shoulders"), [380.0, 390.0, 400.0, 415.0, 430.0]);
}

/// Each size has all the checks of a design in one size, and passes them.
#[test]
fn every_size_of_the_garments_is_good() {
    let skirt = all_sizes(&example("skirt.star"));
    for sizes in [good_top(), &skirt] {
        for design in sizes {
            let table = design.sizes.as_ref().expect("the design has sizes");
            let size = &table.names[table.current];
            assert_eq!(check(design), [], "{} {size}", design.name);
        }
        assert_eq!(across(sizes), []);
    }
}

/// A size from a table is the garment that someone gets who writes its measurements down.
#[test]
fn a_size_is_the_same_as_its_measurements_written_out() {
    let sizes = good_top();
    let plain = example("top.star")
        .replace("96 * cm", "112 * cm")
        .replace("30 * cm", "33 * cm")
        .replace(
            "\"shoulder to shoulder\", 40 * cm",
            "\"shoulder to shoulder\", 43 * cm",
        );
    let plain = evaluate("test.star", &plain).expect("the design runs");
    let (from_table, written) = (cut_patterns(&sizes[4]), cut_patterns(&plain));
    assert_eq!(from_table.len(), written.len());
    for (a, b) in from_table.iter().zip(&written) {
        assert_eq!(a.pieces, b.pieces);
        assert_eq!(a.cut_line.len(), b.cut_line.len());
        // The two start from different values, and stop within what the solver allows.
        let miss = a
            .cut_line
            .iter()
            .zip(&b.cut_line)
            .map(|(p, q)| p.distance(*q));
        let widest = miss.fold(0.0, f64::max);
        assert!(widest < 0.5, "{}: {widest} mm apart", a.title);
    }
}

/// One size alone is solved through its neighbors, so that it is the same as in the whole range.
#[test]
fn a_size_does_not_depend_on_what_else_was_asked_for() {
    let source = top();
    let base = evaluate("test.star", &source).expect("the base size runs");
    let alone = evaluate_sizes("test.star", &source, &base, &[4]);
    assert_eq!(alone.len(), 1);
    let alone = alone
        .into_iter()
        .next()
        .expect("one size")
        .1
        .expect("it runs");
    assert_eq!(alone, good_top()[4]);
}

/// The left and the right sleeve share a pattern in every size. Rounding decides on which side of
/// the peak the solver's answer puts its notch.
#[test]
fn a_mirrored_pair_shares_its_pattern_in_every_size() {
    for design in good_top() {
        let patterns = cut_patterns(design);
        let sleeve = patterns.iter().find(|p| p.panel == "sleeve");
        assert_eq!(sleeve.expect("a sleeve").pieces.len(), 2);
    }
}

#[test]
fn mistakes_in_a_table_are_explained() {
    let source = top();
    for (right, wrong, says) in [
        (
            "[80, 88, 96, 104, 112]",
            "[80, 88, 96, 104]",
            "there are 4 values for 5 sizes",
        ),
        (
            "base = \"M\"",
            "base = \"Medium\"",
            "not one of XS, S, M, L, XL",
        ),
        (
            "[\"XS\", \"S\"",
            "[\"S\", \"S\"",
            "size \"S\" is listed twice",
        ),
        (
            "[1, 1, 1.5, 1.5] * cm",
            "[1, 1, 1.5] * cm",
            "grade() has 3 steps, but there are 4",
        ),
        ("by = 1.5 * cm", "by = 1.5", "another unit"),
        (
            "[80, 88, 96, 104, 112] * cm",
            "96 * cm",
            "a list with one number for each size",
        ),
    ] {
        assert!(source.contains(right), "{right}");
        let message = error(&source.replace(right, wrong));
        assert!(message.contains(says), "{message}");
    }
}

/// A cloth with a length that grows, and nothing to solve.
const CLOTH: &str = r#"
size = sizes([1, 2, 3, 4], base = 2, origin = given_by("test"), long = [40, 50, 60, 70] * cm)
linen = material("linen", construction = "woven", usable_width = 140 * cm, origin = given_by("test"))
shape = panel("shape", fabric = linen,
    points = {"a": (0 * cm, 0 * cm), "b": (30 * cm, 0 * cm), "c": (30 * cm, size.long), "d": (0 * cm, size.long)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")})
cloth = piece("cloth", shape)
rims = [cloth.bottom, cloth.right, cloth.top, cloth.left]
hem(rims, depth = 1 * cm)
steps([work(rims)])
"#;

#[test]
fn a_typing_error_and_a_piece_of_one_size_are_found() {
    assert_eq!(found(CLOTH), []);
    let typo = CLOTH.replace("[40, 50, 60, 70]", "[40, 50, 6, 70]");
    assert!(found(&typo).contains(&Code::SizeTable));
    let extra = CLOTH.to_owned()
        + r#"
if size.name == "4":
    finish(piece("patch", shape).top, "raw", allowance = 5 * mm)
"#;
    assert_eq!(found(&extra), [Code::SizesDiffer]);
}

/// One number that is off in an even column, a column that was typed from large to small, and sizes
/// in the wrong order.
#[test]
fn tables_that_cannot_be_meant_are_found() {
    let long = "[1, 2, 3, 4], base = 2";
    let more = CLOTH
        .replace(long, "[1, 2, 3, 4, 5, 6], base = 2")
        .replace("[40, 50, 60, 70]", "[40, 50, 60, 70, 80, 90]");
    assert_eq!(found(&more), []);
    let typo = more.replace("60, 70, 80", "60, 77, 80");
    assert!(found(&typo).contains(&Code::SizeTable));
    // Larger steps at the end are as usual as even ones.
    let uneven = more.replace("80, 90]", "85, 100]");
    assert_eq!(found(&uneven), []);
    let shrinking = more.replace("long = ", "wide = [90, 80, 70, 60, 50, 40] * cm, long = ");
    assert_eq!(found(&shrinking), [Code::SizeTable]);
    for (names, is_found) in [
        ("[\"XL\", \"L\", \"M\", \"S\"], base = \"M\"", true),
        ("[\"XS\", \"S\", \"M\", \"2XL\"], base = \"M\"", false),
        ("[\"XXS\", \"XS\", \"L\", \"XXL\"], base = \"L\"", false),
        ("[\"Ann\", \"Bo\", \"Cy\", \"Al\"], base = \"Bo\"", false),
        ("[116, 110, 104, 98], base = 104", true),
    ] {
        let codes = found(&CLOTH.replace(long, names));
        assert_eq!(codes == [Code::SizeTable], is_found, "{names}: {codes:?}");
    }
}

/// A wrong number fails where it is used. The error leads back to the table.
#[test]
fn errors_lead_back_to_the_table() {
    let help = |source: &str| {
        let error = evaluate("test.star", source).expect_err("the table is wrong");
        error.help.expect("a hint")
    };
    let no_unit = CLOTH.replace("size.long), \"d\"", "size.long + 1 * cm), \"d\"");
    let no_unit = no_unit.replace("70] * cm", "70]");
    assert!(help(&no_unit).contains("\"long\" in sizes() has no unit"));
    let dart = CLOTH.replace(
        "    edges",
        "    darts = {\"d\": dart(\"right\", at = 50 * pct, width = 6 * cm, depth = 9 * cm)},\n    edges",
    );
    let too_small = dart.replace("70] * cm", "70] * mm");
    assert!(
        help(&too_small).contains("this is size 2, with long 50 mm"),
        "{}",
        help(&too_small)
    );
}

#[test]
fn a_formula_that_switches_between_sizes_is_found() {
    let long = "(30 * cm, size.long), \"d\": (0 * cm, size.long)";
    assert!(CLOTH.contains(long));
    let step = long.replace(
        "size.long",
        "size.long + (8 * cm if size.name in [\"3\", \"4\"] else 0 * cm)",
    );
    // 18 cm instead of 10 is within what a curve can do.
    assert_eq!(found(&CLOTH.replace(long, &step)), []);
    let step = step.replace("8 * cm", "25 * cm");
    assert_eq!(found(&CLOTH.replace(long, &step)), [Code::UnevenGrade]);
}

/// The ease of the sleeve stops at its limit, and the cap has to give way from there on.
#[test]
fn an_unknown_that_stops_at_its_limit_is_found() {
    let source = top();
    let limits = "between = (4 * cm, 24 * cm)";
    assert!(source.contains(limits));
    let tight = source.replace(limits, "between = (4 * cm, 16 * cm)");
    assert_eq!(found(&tight), [Code::UnevenGrade]);
}

/// A table with uneven steps, as most have at their ends, is no reason to call a pattern uneven.
#[test]
fn a_pattern_may_follow_an_uneven_table() {
    let uneven = top().replace("[80, 88, 96, 104, 112]", "[92, 94, 96, 102, 110]");
    assert_eq!(found(&uneven), []);
}
