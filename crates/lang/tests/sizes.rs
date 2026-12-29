//! Designs in several sizes.

mod common;

use common::{evaluate, example};
use seamwright_core::{Code, Design, Severity, check};
use seamwright_lang::compile;

const TABLE: &str = r#"size = sizes(
    ["XS", "S", "M", "L", "XL"],
    base = "M",
    chest = [80, 88, 96, 104, 112] * cm,
    bicep = [27, 28.5, 30, 31.5, 33] * cm,
    shoulders = [38, 39, 40, 41.5, 43] * cm,
)
chest, bicep, shoulders = size.chest, size.bicep, size.shoulders
"#;

/// The top of the examples, with a table in place of its measurements.
fn top(table: &str) -> String {
    let source = example("top");
    let start = source.find("chest = ").expect("the chest");
    let end = source.find("head = ").expect("the head opening");
    format!("{}{table}{}", &source[..start], &source[end..])
}

/// Every size of a design that has no errors.
fn sizes(source: &str) -> Vec<Design> {
    let runs = compile("top.star", source).into_iter();
    runs.map(|run| run.design.expect("every size runs"))
        .collect()
}

fn solved(design: &Design) -> Vec<f64> {
    design.unknowns.iter().map(|u| u.value.value).collect()
}

#[test]
fn every_size_is_a_good_design() {
    let designs = sizes(&top(TABLE));
    let names: Vec<_> = designs.iter().filter_map(|d| d.size.as_deref()).collect();
    assert_eq!(names, ["XS", "S", "M", "L", "XL"]);
    for design in &designs {
        let mut found = check(design);
        found.retain(|d| d.severity != Severity::Note);
        assert_eq!(found, [], "{:?}", design.size);
    }
    let wide = |d: &Design| d.panels["front"].points["hem_r"].x;
    let wide: Vec<f64> = designs.iter().map(wide).collect();
    assert_eq!(wide, [235.0, 255.0, 275.0, 295.0, 315.0]);
}

/// A size comes to the same as a design that has its measurements only.
#[test]
fn a_size_is_the_same_as_its_measurements_written_out() {
    let sized = sizes(&top(TABLE));
    let written = "chest, bicep, shoulders = 104 * cm, 31.5 * cm, 41.5 * cm\n";
    let alone = evaluate("top.star", &top(written)).expect("it runs");
    for (a, b) in solved(&sized[3]).iter().zip(solved(&alone)) {
        assert!((a - b).abs() < 0.01, "{a} {b}");
    }
}

#[test]
fn mistakes_in_a_table_are_explained() {
    let error = |table: &str| {
        let run = compile("t.star", table).remove(0);
        run.design.expect_err("the table is wrong").message
    };
    for (table, says) in [
        ("sizes(['S'], base = 'S')", "at least two sizes"),
        ("sizes(['S', 'S'], base = 'S')", "\"S\" is listed twice"),
        (
            "sizes(['S', 'M'], base = 'L')",
            "the base size is not one of S, M",
        ),
        ("sizes(['S,M', 'L'], base = 'L')", "or has a comma"),
        (
            "sizes(['S', 'M'], base = 'S', chest = [80] * cm)",
            "chest has 1 values for 2 sizes",
        ),
        ("sizes(['S', 'M'], base = 'S', chest = 80 * cm)", "in chest"),
        (
            "sizes([1, 2, 3], base = 1, chest = [80, 69, 96] * cm)",
            "chest goes up and down from size to size: 1 800 mm, 2 690 mm, 3 960 mm",
        ),
        (
            "sizes([1, 2], base = 1)\nsizes([1, 2], base = 1)",
            "has its sizes already",
        ),
    ] {
        let found = error(table);
        assert!(found.contains(says), "{table}: {found}");
    }
}

#[test]
fn a_number_of_things_stays_whole() {
    let source = "size = sizes([1, 2], base = 1, pleats = [2, 3], share = [1, 1.5])\nprint([i for i in range(size.pleats)], size.share)\n";
    let printed: Vec<_> = compile("t.star", source)
        .into_iter()
        .flat_map(|run| run.printed)
        .collect();
    assert_eq!(printed, ["[0, 1] 1.0", "[0, 1, 2] 1.5"]);
}

/// The other sizes are still there when one of them cannot be made, and each has what it printed.
#[test]
fn a_size_that_stops_with_an_error_is_named() {
    let source = "size = sizes([1, 2, 3], base = 2, wide = [10, 20, 30] * cm)\nprint(size.name)\nif size.wide > 25 * cm:\n    fail('too wide')\n";
    let runs = compile("t.star", source);
    let told: Vec<_> = runs
        .iter()
        .map(|run| (run.size.as_deref(), run.design.is_ok(), &run.printed[..]))
        .collect();
    let printed = ["1", "2", "3"].map(str::to_owned);
    assert_eq!(
        told,
        [
            (Some("1"), true, &printed[..1]),
            (Some("2"), true, &printed[1..2]),
            (Some("3"), false, &printed[2..]),
        ]
    );
}

#[test]
fn an_unknown_that_stops_at_its_limit_is_found_in_its_size() {
    let source = top(TABLE).replace("between = (8 * cm, 20 * cm)", "between = (8 * cm, 14 * cm)");
    let source = source.replace(
        "between = (4 * cm, 24 * cm)",
        "between = (4 * cm, 15.4 * cm)",
    );
    let designs = sizes(&source);
    let unsolved = |d: &&Design| check(d).iter().any(|f| f.code == Code::Unsolved);
    let failed = designs.iter().filter(unsolved).count();
    assert!((1..5).contains(&failed), "{failed} of 5 sizes fail");
}
