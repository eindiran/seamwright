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
            "210 mm does not lie on edge front.top, which is 200.0 mm long",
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

#[test]
fn a_narrow_opening_stays_as_narrow() {
    let around = r#"seam("around", front, back, but = "top", allowance = 1 * cm, opening = (front.bottom.middle, 1 * mm))"#;
    let (from, to) = design(around).seams["around"].opening.expect("an opening");
    assert!(is_near((to - from) * 400.0, 1.0));
}

#[test]
fn a_place_counts_the_end_of_a_zip() {
    // Two pieces that zips join to a tube around a base. Each zip is 10 mm wide between its sides.
    let source = |at: &str| {
        format!(
            r#"load("@blocks/shapes.star", "rectangle")
canvas = material("canvas", construction = "woven")
panel_a = rectangle("half", canvas, 30 * cm, 20 * cm)
a, b, la, lb = [piece(n, panel_a) for n in ["a", "b", "lining_a", "lining_b"]]
one, two = zipper("one"), zipper("two")
seam("one_a", a.right, one.left, la.left)
seam("one_b", b.left, one.right, lb.right)
seam("two_b", b.right, two.left, lb.left)
seam("two_a", a.left, two.right, la.right)
base = piece("base", rectangle("base", canvas, 21 * cm, 10 * cm))
tab = strap("tab", bought = "tape", width = 2 * cm, length = 8 * cm)
seam("low", [a.bottom, b.bottom], edges(base, backward = True), allowance = 1 * cm, caught = [(tab.start, {at})])
"#
        )
    };
    let caught = |at: &str| {
        let design = evaluate("test.star", &source(at)).unwrap_or_else(|e| panic!("{at}: {e:?}"));
        design.seams["low"].caught[0].at * 620.0
    };
    for (at, wanted) in [
        ("a.bottom.at(5 * cm)", 50.0),
        ("b.bottom.at(5 * cm)", 360.0),
        ("36 * cm", 360.0),
    ] {
        let found = caught(at);
        assert!((found - wanted).abs() < 1e-6, "{at}: {found}");
    }
}

#[test]
fn a_place_can_be_past_its_edge_until_the_size_is_solved() {
    let source = |wide: u32, opening: &str| {
        format!(
            r#"load("@blocks/shapes.star", "rectangle")
canvas = material("canvas", construction = "woven")
wide = free("wide", start = 10 * cm)
shape = rectangle("shape", canvas, wide, 20 * cm)
a, b = piece("a", shape), piece("b", shape)
seam("around", a, b, but = "top", allowance = 1 * cm, opening = {opening})
require("width", a.top.length, equals = {wide} * cm)
"#
        )
    };
    let mistakes = |wide, opening| {
        let design = evaluate("test.star", &source(wide, opening)).expect("a design");
        let mistakes = design.mistakes.into_iter().map(|m| m.message);
        mistakes.collect::<Vec<_>>()
    };
    let far = "(a.bottom.at(30 * cm), 6 * cm)";
    let wider = "(a.bottom.middle, 60 * cm)";
    assert_eq!(mistakes(40, far), [""; 0]);
    assert_eq!(mistakes(40, wider), [""; 0]);
    let found = mistakes(25, far);
    assert!(
        found[0].contains("300 mm does not lie on edge a.bottom"),
        "{found:?}"
    );
    let found = mistakes(12, wider);
    assert!(
        found[0].contains("in seam \"around\": the opening goes from"),
        "{found:?}"
    );
}
