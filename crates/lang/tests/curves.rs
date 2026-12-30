//! Curves that are drawn by the directions at their ends.

mod common;

use common::evaluate;
use seamwright_core::{Curve, Design, EdgeShape, Panel, corner_angles};

/// A sheet of 30 x 20 cm whose upper right corner is one edge, the bow, from the right side to the top.
fn source(bow: &str) -> String {
    format!(
        r#"canvas = material("canvas", construction = "woven", usable_width = 140 * cm)
sheet = panel("sheet", fabric = canvas,
    points = {{"a": (0 * cm, 0 * cm), "b": (30 * cm, 0 * cm), "c": (30 * cm, 10 * cm), "d": (20 * cm, 20 * cm), "e": (0 * cm, 20 * cm)}},
    edges = {{"low": line("a", "b"), "right": line("b", "c"), "bow": {bow}, "top": line("d", "e"), "left": line("e", "a")}})
"#
    )
}

fn sheet(corner: &str) -> Panel {
    let design = evaluate("test.star", &source(corner));
    let mut design: Design = design.unwrap_or_else(|e| panic!("{corner}: {e:?}"));
    design.panels.remove("sheet").expect("the sheet")
}

fn shape(panel: &Panel) -> EdgeShape {
    EdgeShape::new(panel, &panel.edges["bow"]).expect("an edge")
}

fn angle(panel: &Panel, point: &str) -> f64 {
    let all = corner_angles(panel);
    all.iter()
        .find(|(name, _)| name == point)
        .expect("a point")
        .1
}

#[test]
fn a_bend_runs_on_from_its_neighbors() {
    for corner in [
        r#"bend("c", "d")"#,
        r#"bend("c", "d", leave = "smooth", arrive = "left")"#,
        r#"bend("c", "d", leave = "up", arrive = 180 * deg, full = 0.4)"#,
        r#"bend("c", "d", full = (0.4, 0.4))"#,
    ] {
        let panel = sheet(corner);
        for point in ["c", "d"] {
            assert!((angle(&panel, point) - 180.0).abs() < 1e-6, "{corner}");
        }
        // It is nearly a quarter circle of 10 cm around (20, 10).
        for p in shape(&panel).points {
            let away = (p.x - 200.0).hypot(p.y - 100.0);
            assert!((away - 100.0).abs() < 1.5, "{corner}: {away}");
        }
    }
}

/// Of the two directions that are square to a neighbor, a curve takes the one that leads to its other end.
#[test]
fn a_bend_can_be_square_to_its_neighbors() {
    let panel = sheet(r#"bend("c", "d", leave = "square", arrive = "square")"#);
    for (point, inside) in [("c", 90.0), ("d", 90.0)] {
        assert!((angle(&panel, point) - inside).abs() < 1e-6, "{point}");
    }
}

#[test]
fn a_bend_is_as_long_as_it_is_asked_to_be() {
    for (rest, wanted) in [("", 157.0), ("", 200.0), (", leave = 60 * deg", 143.5)] {
        let panel = sheet(&format!(r#"bend("c", "d", length = {wanted} * mm{rest})"#));
        assert!((shape(&panel).length_mm - wanted).abs() < 1e-6, "{wanted}");
    }
}

/// The length of a curve can be that of another edge, which needs no unknown.
#[test]
fn a_bend_can_match_another_edge() {
    let source = source(r#"bend("c", "d")"#)
        + r#"
twin = panel("twin", fabric = canvas,
    points = {"a": (0 * cm, 0 * cm), "b": (12 * cm, 0 * cm), "c": (0 * cm, 9 * cm)},
    edges = {"low": line("a", "b"), "slope": bend("b", "c", leave = "up", arrive = "left", length = sheet.bow.length), "left": line("c", "a")})
require("alike", twin.slope.length, equals = sheet.bow.length, within = 0.001 * mm)
"#;
    let design = evaluate("test.star", &source).unwrap();
    assert!(design.requirements[0].is_met());
}

/// A circle of 10 cm rises by 2.93 cm over the 14.14 cm of a quarter of it.
#[test]
fn an_arc_is_drawn_by_its_bulge() {
    let control = |corner: &str| match sheet(corner).edges["bow"].curve {
        Curve::Cubic {
            control_1,
            control_2,
        } => [control_1, control_2],
        Curve::Line => panic!("a curve"),
    };
    let rise = 100.0 - 100.0 / 2.0_f64.sqrt();
    for (bulge, radius) in [(rise, 100.0), (-rise, -100.0)] {
        let bulged = control(&format!(r#"arc("c", "d", bulge = {bulge} * mm)"#));
        let round = control(&format!(r#"arc("c", "d", radius = {radius} * mm)"#));
        for (a, b) in bulged.iter().zip(&round) {
            assert!(a.distance(*b) < 1e-3, "{bulge}: {a:?} {b:?}");
        }
    }
}

#[test]
fn curves_that_cannot_be_are_explained() {
    for (corner, says) in [
        (
            r#"bend("c", "d", leave = "north")"#,
            "smooth, square, up, down",
        ),
        (r#"bend("c", "d", leave = 30)"#, "leave has to be an angle"),
        (
            r#"bend("c", "d", full = 40)"#,
            "full is 40, but has to be from 0 to 2",
        ),
        (
            r#"bend("c", "d", full = 0.4, length = 20 * cm)"#,
            "either full or a length",
        ),
        (
            r#"bend("c", "d", length = 10 * cm)"#,
            "straight, it is 141.4 mm",
        ),
        (r#"bend("c", "d", length = 90 * cm)"#, "mm long at most"),
        (r#"arc("c", "d")"#, "either a radius or a bulge"),
        (
            r#"arc("c", "d", bulge = 5 * cm)"#,
            "rises by 29.3 mm at most",
        ),
        (r#"arc("c", "d", bulge = 0 * cm)"#, "is a line()"),
    ] {
        let found = evaluate("test.star", &source(corner)).expect_err(corner);
        assert!(found.message.contains(says), "{corner}: {}", found.message);
    }
    let two = source(r#"bend("c", "d")"#).replace(r#"line("d", "e")"#, r#"bend("d", "e")"#);
    let found = evaluate("test.star", &two).expect_err("two curves");
    assert!(
        found
            .message
            .contains("take their direction from each other")
    );
}
