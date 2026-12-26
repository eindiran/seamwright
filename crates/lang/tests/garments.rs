//! Small designs whose patterns are worked out by hand.

use std::path::Path;

use seamwright_kernel::{CutPattern, check, cut_patterns};
use seamwright_lang::evaluate;
use seamwright_model::{Code, Design};

/// A canvas and a function for rectangles, which every design here starts with.
const RECTANGLES: &str = r#"
canvas = material("canvas", construction = "woven", usable_width = 140 * cm, origin = given_by("test"))
def rectangle(name, w, h):
    return panel(name, fabric = canvas,
        points = {"a": (0 * mm, 0 * mm), "b": (w, 0 * mm), "c": (w, h), "d": (0 * mm, h)},
        edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")})
def plain(edges):
    finish(edges, "raw", allowance = 5 * mm)
"#;

fn design(source: &str) -> Design {
    let source = RECTANGLES.to_owned() + source;
    evaluate("test.star", &source).unwrap_or_else(|e| panic!("{e:?}"))
}

fn codes(design: &Design) -> Vec<Code> {
    check(design)
        .iter()
        .map(|d| d.code)
        .filter(|c| *c != Code::StepOrder)
        .collect()
}

fn pattern<'a>(patterns: &'a [CutPattern], piece: &str) -> &'a CutPattern {
    let found = patterns
        .iter()
        .find(|p| p.pieces.iter().any(|n| n == piece));
    found.expect("the piece has a pattern")
}

/// The x of the notches at the top or bottom of a piece, in whole millimeters.
fn notches_at(pattern: &CutPattern, y: f64) -> Vec<String> {
    let at = pattern
        .notches
        .iter()
        .filter(|n| (n.outer.y - y).abs() < 1e-6);
    at.map(|n| format!("{:.0}", n.outer.x)).collect()
}

/// The upper part of the side is sewn, and the slit below it is hemmed.
#[test]
fn a_slit_is_cut_for_its_hem_and_the_seam_above_it_is_not() {
    let shirt = |below: &str| {
        design(&format!(
            r#"
front = piece("front", rectangle("front", 40 * cm, 60 * cm))
back = piece("back", rectangle("back", 40 * cm, 60 * cm))
{below}
seam("left", front.left, back.right, allowance = 15 * mm)
plain([front.top, back.top, front.bottom, back.bottom])
"#
        ))
    };
    let slit = shirt(
        r#"seam("right", front.right.part(0.25, 1), back.left.part(0, 0.75), allowance = 15 * mm)
hem([front.right, back.left], depth = 10 * mm, folds = 2)"#,
    );
    assert_eq!(codes(&slit), []);
    let patterns = cut_patterns(&slit);
    let front = pattern(&patterns, "front");
    let corners: Vec<String> = front
        .cut_line
        .iter()
        .filter(|p| p.x > 200.0)
        .map(|p| format!("{:.0} {:.0}", p.x, p.y))
        .collect();
    assert_eq!(corners, ["420 -5", "420 150", "415 150", "415 605"]);
    let hem = front
        .labels
        .iter()
        .find(|l| l.texts[0].starts_with("hem"))
        .unwrap();
    assert!(hem.at.y < 150.0, "the label is on the part that is hemmed");
}

#[test]
fn a_finish_that_a_seam_covers_is_an_error() {
    let both = design(
        r#"
a = piece("a", rectangle("a", 10 * cm, 10 * cm))
b = piece("b", rectangle("b", 10 * cm, 10 * cm))
seam("top", a.top, b.top, allowance = 1 * cm)
hem([a.top], depth = 2 * cm)
plain([a.left, a.right, a.bottom, b.left, b.right, b.bottom])
"#,
    );
    assert_eq!(codes(&both), [Code::UnusedFinish]);
    let negative = RECTANGLES.to_owned()
        + "a = piece('a', rectangle('a', 1 * cm, 1 * cm))\nhem(a.top, depth = -2 * cm)\n";
    assert_eq!(
        evaluate("test.star", &negative).unwrap_err().code,
        Code::Evaluation
    );
}

/// A yoke of 60 cm lies over panels of 20 and 40 cm. It is marked at every quarter and at the joint.
/// The mark at 15 cm is on the first panel, and those at 30 and 45 cm are 10 and 25 cm into the
/// second one, however the seam is sewn.
#[test]
fn a_lapped_seam_meets_the_same_places_as_a_plain_one() {
    for kind in ["plain", "lapped", "flat_felled"] {
        let design = design(&format!(
            r#"
yoke = piece("yoke", rectangle("yoke", 60 * cm, 10 * cm))
left = piece("left", rectangle("left", 20 * cm, 30 * cm))
right = piece("right", rectangle("right", 40 * cm, 30 * cm))
seam("join", left.right, right.left, allowance = 1 * cm)
seam("yoke", yoke.bottom, [left.top, right.top], allowance = 1 * cm, kind = "{kind}")
plain([yoke.left, yoke.right, yoke.top, left.left, left.bottom, right.right, right.bottom])
"#
        ));
        assert_eq!(codes(&design), [], "{kind}");
        let patterns = cut_patterns(&design);
        assert_eq!(
            notches_at(pattern(&patterns, "yoke"), -10.0),
            ["150", "200", "300", "450"],
            "{kind}"
        );
        assert_eq!(
            notches_at(pattern(&patterns, "left"), 310.0),
            ["150"],
            "{kind}"
        );
        assert_eq!(
            notches_at(pattern(&patterns, "right"), 310.0),
            ["100", "250"],
            "{kind}"
        );
    }
}

/// The sleeve of the example, closed before it is set in. Nothing about the right sleeve alone
/// shows that its peak is at the underarm.
#[test]
fn a_sleeve_that_is_set_in_upside_down_differs_from_the_other_one() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/top.star");
    let top = std::fs::read_to_string(path).expect("the example exists");
    let closed =
        top.replace(
            "[right.under_front, front.side_l], [right.under_back, back.side_r],",
            "front.side_l, back.side_r,",
        )
        .replace(
            "[front.side_r, left.under_front], [back.side_l, left.under_back],",
            "front.side_r, back.side_l,",
        ) + "seam('sleeve_r', right.under_front, right.under_back, allowance = 10 * mm)\n"
            + "seam('sleeve_l', left.under_front, left.under_back, allowance = 10 * mm)\n"
            + "steps([sew('sleeve_r'), sew('sleeve_l')])\n";
    let codes = |source: &str| -> Vec<Code> {
        check(&evaluate("top.star", source).unwrap())
            .iter()
            .map(|d| d.code)
            .collect()
    };
    assert_eq!(codes(&closed), []);
    let order = "[back.armhole_r, front.armhole_l],";
    assert!(closed.contains(order));
    assert_eq!(
        codes(&closed.replace(order, "[front.armhole_l, back.armhole_r],")),
        [Code::UnevenPair]
    );
}

/// The unknown ends at a limit that also makes the outline cross itself. The cause comes first.
#[test]
fn a_failed_solve_is_reported_before_the_outline_it_ruins() {
    let kite = design(
        r#"
inset = free("inset", start = 2 * cm, between = (0 * cm, 12 * cm))
kite = piece("kite", panel("kite", fabric = canvas,
    points = {"a": (0 * mm, 0 * mm), "b": (20 * cm, 0 * mm), "c": (20 * cm - inset, 20 * cm), "d": (inset, 20 * cm)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")}))
plain([kite.bottom, kite.right, kite.top, kite.left])
require("side", kite.right.length, equals = 30 * cm)
"#,
    );
    assert_eq!(codes(&kite), [Code::Unsolved, Code::CrossedOutline]);
}

#[test]
fn distances_between_points_can_be_required() {
    let sheet = design(
        "p = piece('p', rectangle('p', 30 * cm, 40 * cm))\nplain([p.top, p.left, p.right, p.bottom])\nrequire('diagonal', p.distance('a', 'c'), equals = 50 * cm)\n",
    );
    assert_eq!(codes(&sheet), []);
}
