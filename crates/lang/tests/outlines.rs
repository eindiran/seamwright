//! Outlines that are drawn as a path of edges.

mod common;

use common::evaluate;
use seamwright_core::{Panel, Point, check, corner_angles, patterns};

fn source(path: &str, rest: &str) -> String {
    format!(
        r#"canvas = material("canvas", construction = "woven", usable_width = 140 * cm)
p = outline("p", [{path}], fabric = canvas{rest})
"#
    )
}

fn panel(path: &str, rest: &str) -> Panel {
    let design = evaluate("test.star", &source(path, rest));
    let mut design = design.unwrap_or_else(|e| panic!("{path}: {e:?}"));
    design.panels.remove("p").expect("the panel")
}

/// The edges in their order, with the place in centimeters where each starts.
fn outline(panel: &Panel) -> Vec<(&str, [i32; 2])> {
    let start = |name: &str| panel.points[&panel.edges[name].from];
    #[expect(clippy::cast_possible_truncation, reason = "small whole numbers")]
    let whole = |p: Point| [p.x, p.y].map(|v| (v / 10.0).round() as i32);
    let names = panel.outline.iter().map(String::as_str);
    names.map(|name| (name, whole(start(name)))).collect()
}

/// The ways to say where an edge ends, for one trapezoid.
#[test]
fn an_edge_ends_where_it_is_told_to() {
    let wanted = [
        ("low", [0, 0]),
        ("right", [30, 0]),
        ("top", [20, 10]),
        ("left", [0, 10]),
    ];
    for path in [
        r#"go("low", right = 30 * cm), go("right", left = 10 * cm, up = 10 * cm), go("top", x = 0 * cm), go("left")"#,
        r#"go("low", to = (30 * cm, 0 * cm)), go("right", to = (20 * cm, 10 * cm)), go("top", left = 20 * cm), go("left", down = 10 * cm)"#,
        r#"go("low", x = 30 * cm), go("right", angle = 135 * deg, y = 10 * cm), go("top", angle = 180 * deg, by = 20 * cm), go("left")"#,
        r#"go("low", angle = 0 * deg, by = 30 * cm), go("right", angle = 135 * deg, x = 20 * cm), go("top", x = 0 * cm), go("left", y = 0 * cm)"#,
    ] {
        assert_eq!(outline(&panel(path, "")), wanted, "{path}");
    }
    let moved = panel(
        r#"go("low", right = 30 * cm), go("right", up = 10 * cm), go("top", left = 30 * cm), go("left")"#,
        ", start = (-15 * cm, 5 * cm)",
    );
    assert_eq!(outline(&moved)[2], ("top", [15, 15]));
    assert_eq!(moved.edges["top"].from, "right_top");
    assert_eq!(moved.edges["low"].from, "left_low");
}

#[test]
fn corners_are_rounded() {
    let square = r#"go("low", right = 20 * cm, round = 5 * cm), go("right", up = 20 * cm, round = 10 * cm), go("top", left = 20 * cm, round = 10 * cm), go("left", round = 5 * cm)"#;
    let panel = panel(square, "");
    // Nothing is left of the top between its two corners.
    let names: Vec<&str> = panel.outline.iter().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "low",
            "low_right",
            "right",
            "right_top",
            "top_left",
            "left",
            "left_low"
        ]
    );
    for (point, angle) in corner_angles(&panel) {
        assert!((angle - 180.0).abs() < 1e-6, "{point}: {angle}");
    }
    let is_at = |name: &str, x, y| panel.points[name].distance(Point::new(x, y)) < 1e-9;
    assert!(is_at("low_right_1", 150.0, 0.0) && is_at("low_right_2", 200.0, 50.0));
}

/// A corner that is not square, and one that turns inward.
#[test]
fn slanted_and_inner_corners_are_rounded() {
    let path = r#"go("low", right = 40 * cm), go("a", up = 20 * cm, round = 3 * cm), go("b", left = 20 * cm, round = 2 * cm), go("c", up = 20 * cm), go("d", to = (0 * cm, 30 * cm), round = 4 * cm), go("e")"#;
    let panel = panel(path, "");
    let smooth = corner_angles(&panel);
    let rounded = |name: &str| {
        smooth
            .iter()
            .filter(|(p, _)| p.starts_with(name))
            .all(|(_, a)| (a - 180.0).abs() < 1e-6)
    };
    assert!(rounded("a_b_") && rounded("b_c_") && rounded("d_e_"));
    let design = evaluate(
        "test.star",
        &(source(path, "")
            + "q = piece(\"q\", p)\nfinish(edges(q), \"raw\", allowance = 1 * cm)\nsteps([press(q.low)])\n"),
    );
    assert_eq!(check(&design.unwrap()), []);
}

/// Where a curve meets a straight edge at an inner corner, the cut line has one corner, and nothing sticks out there.
#[test]
fn the_cut_line_of_an_inner_corner_has_no_spur() {
    let design = evaluate(
        "test.star",
        r#"
canvas = material("canvas", construction = "woven", usable_width = 140 * cm)
shape = panel("shape", fabric = canvas,
    points = {"a": (0 * cm, 0 * cm), "b": (17 * cm, 0 * cm), "h": (17 * cm, 8 * cm), "t": (23.5 * cm, 17 * cm), "d": (0 * cm, 17 * cm)},
    edges = {
        "low": line("a", "b"), "side": line("b", "h"),
        "out": curve("h", (20.5 * cm, 9.6 * cm), (24.5 * cm, 13.2 * cm), "t"),
        "top": line("t", "d"), "left": line("d", "a"),
    })
for name in ["there", "back"]:
    finish(edges(piece(name, shape, mirrored = name == "back")), "raw", allowance = 1 * cm)
"#,
    );
    let all = patterns(&design.unwrap());
    // One pattern for both, or one for each.
    assert!((1..=2).contains(&all.len()));
    for line in all.iter().map(|pattern| &pattern.cut_line) {
        let next = |i: usize| line[(i + 1) % line.len()] - line[i % line.len()];
        for i in 0..line.len() {
            let (before, after) = (next(i), next(i + 1));
            let turn = before.cross(after).atan2(before.dot(after)).to_degrees();
            assert!(
                turn.abs() < 100.0,
                "{turn} at {:?}",
                line[(i + 1) % line.len()]
            );
        }
    }
}

#[test]
fn corners_are_cut_out() {
    let path = r#"go("low", right = 30 * cm, cut = 5 * cm), go("right", up = 20 * cm, cut = (3 * cm, 8 * cm)), go("top", left = 30 * cm), go("left")"#;
    assert_eq!(
        outline(&panel(path, "")),
        [
            ("low", [0, 0]),
            ("low_right_1", [25, 0]),
            ("low_right_2", [25, 5]),
            ("right", [30, 5]),
            ("right_top_1", [30, 17]),
            ("right_top_2", [22, 17]),
            ("top", [22, 20]),
            ("left", [0, 20]),
        ]
    );
}

#[test]
fn edges_get_notches_and_tabs() {
    let path = r#"go("low", right = 30 * cm, notch = (50 * pct, 4 * cm, 3 * cm)), go("right", up = 20 * cm, notch = [(-5 * cm, 2 * cm, -4 * cm), (5 * cm, 2 * cm, 1 * cm)]), go("top", left = 30 * cm), go("left")"#;
    assert_eq!(
        outline(&panel(path, "")),
        [
            ("low_1", [0, 0]),
            ("low_in_1", [13, 0]),
            ("low_end_1", [13, 3]),
            ("low_out_1", [17, 3]),
            ("low_2", [17, 0]),
            ("right_1", [30, 0]),
            ("right_in_1", [30, 4]),
            ("right_end_1", [29, 4]),
            ("right_out_1", [29, 6]),
            ("right_2", [30, 6]),
            ("right_in_2", [30, 14]),
            ("right_end_2", [34, 14]),
            ("right_out_2", [34, 16]),
            ("right_3", [30, 16]),
            ("top", [30, 20]),
            ("left", [0, 20]),
        ]
    );
}

/// Curves, darts, and a fold work as on a panel.
#[test]
fn a_path_makes_any_panel() {
    let path = r#"go("hem", right = 12 * cm), go("side", to = (10 * cm, 30 * cm), leave = "square", arrive = "up"), go("waist", x = 0 * cm, bulge = -5 * mm), go("center")"#;
    let half = panel(
        path,
        r#", fold = "center", marks = {"low": (3 * cm, 3 * cm)}, darts = {"d": dart("waist", at = 50 * pct, width = 2 * cm, depth = 8 * cm)}"#,
    );
    assert!(half.edges.contains_key("side_r") && half.edges.contains_key("side_l"));
    assert_eq!(half.darts.len(), 2);
    assert!(half.marks.contains_key("low_l"));
}

#[test]
fn paths_that_cannot_be_are_explained() {
    let rest = r#"go("b", up = 20 * cm), go("c", left = 20 * cm), go("d")"#;
    for (first, says) in [
        (r#"go("a")"#, "go(\"a\") says nothing about its end"),
        (
            r#"go("a", right = 20 * cm, left = 2 * cm)"#,
            "goes right or left",
        ),
        (
            r#"go("a", right = 20 * cm, x = 2 * cm)"#,
            "give x as a place, or a way right or left",
        ),
        (
            r#"go("a", to = (20 * cm, 0 * cm), up = 2 * cm)"#,
            "needs nothing beside it",
        ),
        (
            r#"go("a", by = 20 * cm)"#,
            "how far an edge goes at an angle",
        ),
        (r#"go("a", angle = 0 * deg)"#, "give one of the three"),
        (
            r#"go("a", angle = 90 * deg, x = 20 * cm)"#,
            "its angle does not lead there",
        ),
        (
            r#"go("a", right = 20 * cm, round = 2 * cm, cut = 2 * cm)"#,
            "a corner is round, or cut out",
        ),
        (
            r#"go("a", right = 20 * cm, round = 25 * cm)"#,
            "\"a\" is 200.0 mm long, and its corners take 250.0 mm",
        ),
        (
            r#"go("a", right = 20 * cm, bulge = 2 * cm, round = 2 * cm)"#,
            "\"a\" is a curve there",
        ),
        (
            r#"go("a", right = 20 * cm, bulge = 2 * cm, full = 0.4)"#,
            "a bulge makes a part of a circle",
        ),
        (
            r#"go("a", right = 20 * cm, notch = (0.5, 30 * cm, 1 * cm))"#,
            "over a corner or into the next notch",
        ),
        (
            r#"go("a", right = 20 * cm, notch = 3 * cm)"#,
            "a notch as (place, width, depth)",
        ),
        (r#"go("b", right = 20 * cm)"#, "two edges are named \"b\""),
        (r#"line("a", "b")"#, "an edge of a path, such as go("),
    ] {
        let found =
            evaluate("test.star", &source(&format!("{first}, {rest}"), "")).expect_err(first);
        assert!(found.message.contains(says), "{first}: {}", found.message);
    }
    let notched = format!(r#"go("a", right = 20 * cm, notch = (0.5, 2 * cm, 1 * cm)), {rest}"#);
    let found = evaluate("test.star", &(source(&notched, "") + "p.edge(\"a\")\n"));
    let found = found.expect_err("a divided edge").message;
    assert!(
        found.contains("no edge \"a\". It has a_1, a_in_1"),
        "{found}"
    );
    let open = r#"go("a", right = 20 * cm), go("b", up = 20 * cm), go("c", left = 15 * cm, down = 20 * cm)"#;
    let found = evaluate("test.star", &source(open, ""))
        .unwrap_err()
        .message;
    assert!(found.contains("ends 50.0 mm from its start"), "{found}");
}
