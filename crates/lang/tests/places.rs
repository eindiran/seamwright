//! Places that are named by the edge that they lie on.

mod common;

use common::evaluate;
use seamwright_core::{Design, Operation, Point, SourceSpan};

const START: &str = r#"
load("@blocks/shapes.star", "rectangle")
canvas = material("canvas", construction = "woven", usable_width = 140 * cm)
sheet = rectangle("sheet", canvas, 20 * cm, 10 * cm, marks = {"low": (3 * cm, 3 * cm)})
front, back = piece("front", sheet), piece("back", sheet)
tape = strap("tape", bought = "tape", width = 2 * cm, length = 12 * cm)
"#;

fn design(source: &str) -> Design {
    let source = START.to_owned() + source;
    evaluate("test.star", &source).unwrap_or_else(|e| panic!("{source}\n{e:?}"))
}

fn error(source: &str) -> String {
    let source = START.to_owned() + source;
    let found = evaluate("test.star", &source).expect_err("a mistake");
    assert!(matches!(found.source, Some(SourceSpan { line, .. }) if line > 6));
    found.message
}

fn is_near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// The seam goes down the left side of the front, along its bottom, and up its right side: 40 cm.
#[test]
fn an_opening_is_named_by_its_place() {
    for layers in [
        "front, back, but = \"top\"",
        "[front.left, front.bottom, front.right], [back.right, back.bottom, back.left]",
        "[front.right, front.bottom, front.left], [back.left, back.bottom, back.right]",
    ] {
        for (opening, from, to) in [
            ("front.bottom.middle, 6 * cm", 17.0, 23.0),
            ("back.bottom.middle, 6 * cm", 17.0, 23.0),
            (
                "front.bottom.at(5 * cm), front.bottom.at(-4 * cm)",
                15.0,
                26.0,
            ),
            (
                "front.bottom.at(-4 * cm), front.bottom.at(5 * cm)",
                15.0,
                26.0,
            ),
            ("back.bottom.at(25 * pct), 2 * cm", 24.0, 26.0),
            ("front.left.middle, 4 * cm", 3.0, 7.0),
            ("back.right.middle, 4 * cm", 3.0, 7.0),
        ] {
            let source =
                format!("seam(\"s\", {layers}, allowance = 1 * cm, opening = ({opening}))");
            let found = design(&source).seams["s"].opening.unwrap();
            assert!(
                is_near(found.0 * 40.0, from) && is_near(found.1 * 40.0, to),
                "{source}: {found:?}"
            );
        }
    }
}

#[test]
fn a_strap_is_caught_at_a_named_place() {
    let seam = |ends: &str| {
        let source = format!(
            "seam(\"s\", front, back, but = \"top\", allowance = 1 * cm, caught = [{ends}])"
        );
        let seam = design(&source).seams["s"].clone();
        seam.caught.iter().map(|c| c.at * 40.0).collect::<Vec<_>>()
    };
    let named = seam("(tape.start, front.left.at(2 * cm)), (tape.end, back.left.at(-2 * cm))");
    assert!(
        is_near(named[0], 2.0) && is_near(named[1], 32.0),
        "{named:?}"
    );
    let both = seam("(tape.start, 5 * cm), (tape.end, front.bottom.middle)");
    assert!(is_near(both[0], 5.0) && is_near(both[1], 20.0), "{both:?}");
}

/// Where the lower left corner of a pocket of 6 x 4 cm lies.
#[test]
fn a_pocket_lies_at_a_distance_from_an_edge() {
    for (place, x, y) in [
        ("front.top, 1 * cm", 7.0, 5.0),
        ("front.bottom, 1 * cm", 7.0, 1.0),
        ("front.left, 2 * cm", 2.0, 3.0),
        ("front.right, 2 * cm", 12.0, 3.0),
        ("front.bottom.at(5 * cm), 1 * cm", 2.0, 1.0),
    ] {
        let source = format!(
            r#"pocket = piece("pocket", rectangle("pocket", canvas, 6 * cm, 4 * cm))
steps([sew_on(pocket, onto = front, at = from_edge({place}), edges = edges(pocket))])"#
        );
        let Operation::SewOn { at, .. } = design(&source).steps[0].operation else {
            panic!("a pocket");
        };
        let wanted = Point::new(x * 10.0, y * 10.0);
        assert!(at.distance(wanted) < 1e-6, "{place}: {at:?}");
    }
}

#[test]
fn a_strap_is_stitched_to_a_place_that_gets_a_mark() {
    let source = r"steps([
    attach(tape.start, to = front, at = from_edge(front.top.at(-3 * cm), 2 * cm)),
    attach(tape.end, to = front, at = (4 * cm, 5 * cm)),
])";
    let design = design(source);
    let marks = &design.panels["sheet"].marks;
    let at = |name: &str| marks[name][0];
    // The upper edge runs from right to left.
    assert!(at("tape start").distance(Point::new(30.0, 80.0)) < 1e-6);
    assert!(at("tape end").distance(Point::new(40.0, 50.0)) < 1e-6);
}

#[test]
fn places_that_cannot_be_are_explained() {
    let seam =
        |rest: &str| format!("seam(\"s\", front, back, but = \"top\", allowance = 1 * cm, {rest})");
    for (source, says) in [
        (
            "x = front.top.at(21 * cm)".to_owned(),
            "210 mm does not lie on the edge, which is 200.0 mm long",
        ),
        (
            seam("opening = (front.top.middle, 5 * cm)"),
            "does not lie on this seam",
        ),
        (
            seam("opening = (5 * cm, front.bottom.middle)"),
            "a place and its width",
        ),
        (
            seam("opening = (sheet.bottom.middle, 5 * cm)"),
            "is on a panel",
        ),
        (
            seam("opening = (front.left.middle, 40 * cm)"),
            "Is it longer than the seam?",
        ),
        (
            "attach(tape, to = front, at = from_edge(front.top, 1 * cm))".to_owned(),
            "goes along a line",
        ),
        (
            "attach(tape.start, to = back, at = from_edge(front.top, 1 * cm))".to_owned(),
            "an edge of \"front\", and not of \"back\"",
        ),
        (
            "from_edge(front, 1 * cm)".to_owned(),
            "an edge, or a place on one",
        ),
    ] {
        let found = error(&source);
        assert!(found.contains(says), "{source}: {found}");
    }
}
