//! Small designs whose patterns are worked out by hand.

use std::path::Path;

use kurbo::{Affine, Point};
use seamwright_kernel::{CutPattern, EdgeShape, check, cut_patterns, rings, stops};
use seamwright_lang::evaluate;
use seamwright_model::{Code, Design, Severity};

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
            + "seam('sleeve_l', left.under_front, left.under_back, allowance = 10 * mm)\n";
    let closed = closed.replace(
        "    sew(\"armhole_right\"",
        "    sew('sleeve_r'),\n    sew('sleeve_l'),\n    sew(\"armhole_right\"",
    );
    let codes = |source: &str| -> Vec<Code> {
        check(&evaluate("top.star", source).unwrap())
            .iter()
            .map(|d| d.code)
            .collect()
    };
    assert_eq!(codes(&closed), []);
    let order = "[back.armhole_r, front.armhole_l],";
    assert!(closed.contains(order));
    let wrong = codes(&closed.replace(order, "[front.armhole_l, back.armhole_r],"));
    assert!(wrong.contains(&Code::UnevenPair), "{wrong:?}");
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

/// Half a front with a slanted dart from the side seam and an upright one from the waist.
const BODICE: &str = r#"
w = 24 * cm
half = dict(
    fabric = canvas,
    points = {"waist_c": (0 * cm, 0 * cm), "waist_s": (w - 1 * cm, 1 * cm), "under": (w, 22 * cm), "tip": (18 * cm, 38 * cm), "neck_s": (8 * cm, 41 * cm), "neck_c": (0 * cm, 32 * cm)},
    edges = {
        "waist": line("waist_c", "waist_s"),
        "side": line("waist_s", "under"),
        "armhole": curve("under", (17 * cm, 22 * cm), (16 * cm, 30 * cm), "tip"),
        "shoulder": line("tip", "neck_s"),
        "neck": curve("neck_s", (7 * cm, 34 * cm), (4 * cm, 32 * cm), "neck_c"),
        "center": line("neck_c", "waist_c"),
    },
    darts = {
        "bust": dart("side", at = 14 * cm, width = 3 * cm, tip = (12 * cm, 22 * cm)),
        "waist_dart": dart("waist", at = 40 * pct, width = 3 * cm, depth = 12 * cm),
    },
)
"#;

fn mirrored(p: Point, on: Point, along: Point) -> Point {
    let axis = (along - on) / (along - on).hypot();
    on + axis * (2.0 * (p - on).dot(axis)) - (p - on)
}

/// How far a point is from a line through many points.
fn distance(p: Point, line: &[Point]) -> f64 {
    let to_side = |w: &[Point]| {
        let along = w[1] - w[0];
        let share = ((p - w[0]).dot(along) / along.hypot2()).clamp(0.0, 1.0);
        p.distance(w[0] + along * share)
    };
    line.windows(2).map(to_side).fold(f64::INFINITY, f64::min)
}

/// Folds each dart shut as it is sewn and pressed. The fabric of the dart has to end where the
/// piece under it ends.
#[test]
fn a_dart_that_is_folded_shut_ends_flush_with_the_piece() {
    let slanted = "tip = (12 * cm, 22 * cm)";
    let straight = BODICE.replace(slanted, &format!("{slanted}, straight = True"));
    assert_ne!(straight, BODICE);
    for bodice in [BODICE, &straight] {
        ends_flush(bodice);
    }
}

fn ends_flush(bodice: &str) {
    let design = design(&format!(
        "{bodice}
f = piece('front', panel('front', **half))
finish([f.waist, f.side, f.armhole, f.shoulder, f.neck, f.center], 'raw', allowance = 1 * cm)
"
    ));
    assert_eq!(codes(&design), []);
    let panel = &design.panels["front"];
    let at = |name: &str| Point::new(panel.points[name].x_mm, panel.points[name].y_mm);
    let patterns = cut_patterns(&design);
    let cut = &patterns[0].cut_line;
    for dart in ["bust", "waist_dart"] {
        let [a, b, tip] = ["a", "b", "tip"].map(|p| at(&format!("{dart}_{p}")));
        assert!(
            (a.distance(tip) - b.distance(tip)).abs() < 1e-6,
            "{dart}: the legs are equal"
        );
        let middle = tip + ((a - tip) + (b - tip)) / 2.0;
        let (low, high) = if a.y <= b.y { (a, b) } else { (b, a) };
        let inside = |p: &&Point| {
            let (from, to, p) = (a - tip, b - tip, **p - tip);
            from.cross(p) >= -1e-6 && p.cross(to) >= -1e-6 && p.dot(from) > 0.0
        };
        let on_dart: Vec<Point> = cut.iter().filter(inside).copied().collect();
        assert!(!on_dart.is_empty(), "{dart}: the cut line crosses the dart");
        for p in on_dart {
            let is_far_half =
                (p - tip).cross(middle - tip) * (low - tip).cross(middle - tip) < -1e-9;
            let folded = if is_far_half {
                mirrored(p, tip, middle)
            } else {
                p
            };
            let pressed = mirrored(folded, tip, low);
            let off = distance(pressed, cut);
            assert!(
                off < 0.6,
                "{dart}: {p:?} ends {off:.2} mm off the edge, with {high:?} above"
            );
        }
    }
}

/// The parts of an edge beside a dart meet without a corner once the dart is sewn, and the dart's
/// width is gone from the edge's length.
#[test]
fn an_edge_runs_on_smoothly_over_a_dart() {
    let design = design(&format!(
        "{BODICE}
p = panel('front', **half)
f = piece('front', p, mirrored = True)
finish([f.waist, f.side, f.armhole, f.shoulder, f.neck, f.center], 'raw', allowance = 1 * cm)
for name in ['bust', 'waist_dart']:
    require(name, p.corner(name + '_a') + p.corner(name + '_b'), equals = 180 * deg, within = 0.01 * deg)
require('side', p.side.length, equals = hypot(1 * cm, 21 * cm) - 3 * cm, within = 0.01 * mm)
require('waist', p.waist.length, equals = hypot(1 * cm, 23 * cm) - 3 * cm, within = 0.01 * mm)
"
    ));
    assert_eq!(codes(&design), []);
}

/// The sewing line of the side of a panel, 20 cm wide and 30 cm high, with its dart folded shut.
fn sewn_side(dart: &str) -> [Vec<Point>; 2] {
    let design = design(&format!(
        r#"
p = panel("p", fabric = canvas,
    points = {{"a": (0 * mm, 0 * mm), "b": (20 * cm, 0 * mm), "c": (20 * cm, 30 * cm), "d": (0 * mm, 30 * cm)}},
    edges = {{"bottom": line("a", "b"), "side": line("b", "c"), "top": line("c", "d"), "center": line("d", "a")}},
    darts = {{"x": dart("side", {dart})}})
f = piece("f", p)
plain([f.bottom, f.side, f.top, f.center])
"#
    ));
    assert_eq!(codes(&design), [], "{dart}");
    let panel = &design.panels["p"];
    let part = |name: &str| {
        let shape = EdgeShape::new(panel, &panel.edges[name]);
        shape.expect("the points of the edge exist").points
    };
    let (below, above) = (part("side_1"), part("side_2"));
    let tip = panel.points["x_tip"];
    let tip = Point::new(tip.x_mm, tip.y_mm);
    let legs = [below[below.len() - 1] - tip, above[0] - tip];
    assert!((legs[0].hypot() - legs[1].hypot()).abs() < 1e-6, "{dart}");
    let turn = Affine::rotate_about(legs[0].atan2() - legs[1].atan2(), tip);
    let above: Vec<Point> = above.into_iter().map(|p| turn * p).collect();
    assert!(below[below.len() - 1].distance(above[0]) < 1e-6, "{dart}");
    [below, above]
}

/// How far a line through many points strays from the straight one between its ends.
fn hollow(line: &[Point]) -> f64 {
    let ends = [line[0], line[line.len() - 1]];
    line.iter().map(|p| distance(*p, &ends)).fold(0.0, f64::max)
}

/// Sewn shut, a dart turns the edge that it sits on. A side seam is sewn to a straight one.
#[test]
fn a_side_is_straight_when_sewn_if_its_dart_says_so() {
    for (dart, wanted) in [
        (
            "at = 15 * cm, width = 3 * cm, tip = (10 * cm, 17 * cm)",
            [135.0, 135.0],
        ),
        (
            "at = 22 * cm, width = 3 * cm, tip = (9 * cm, 21 * cm)",
            [205.0, 65.0],
        ),
        (
            "at = 40 * pct, width = 2 * cm, depth = 9 * cm",
            [110.0, 170.0],
        ),
    ] {
        let bent = sewn_side(dart).concat();
        assert!(hollow(&bent) > 8.0, "{dart}: {:.1} mm", hollow(&bent));

        let parts = sewn_side(&format!("{dart}, straight = True"));
        let lengths = parts.each_ref().map(|p| p[0].distance(p[p.len() - 1]));
        for (length, wanted) in lengths.iter().zip(wanted) {
            assert!((length - wanted).abs() < 1e-6, "{dart}: {lengths:?}");
        }
        let off = hollow(&parts.concat());
        assert!(off < 1e-6, "{dart}: {off} mm");
    }
}

/// A band is sewn to a waist with darts from either side of the fabric, as drawn and turned over.
/// The joints at the darts are notched on the band, so their places show the order.
#[test]
fn a_seam_passes_the_parts_of_an_edge_in_order() {
    for (mirrored, from_end) in [("False", "115"), ("True", "315")] {
        let design = design(&format!(
            r#"
p = panel("skirt", fabric = canvas,
    points = {{"a": (0 * mm, 0 * mm), "b": (45 * cm, 0 * mm), "c": (45 * cm, 40 * cm), "d": (0 * mm, 40 * cm)}},
    edges = {{"bottom": line("a", "b"), "right": line("b", "c"), "waist": line("c", "d"), "left": line("d", "a")}},
    darts = {{"dart": dart("waist", at = 325 * mm, width = 2 * cm, depth = 9 * cm)}})
skirt = piece("skirt", p, mirrored = {mirrored})
band = piece("band", rectangle("band", skirt.waist.length, 5 * cm))
seam("waist", band.bottom, skirt.waist, allowance = 1 * cm)
plain([skirt.left, skirt.right, skirt.bottom, band.left, band.right, band.top])
"#
        ));
        assert_eq!(codes(&design), [], "{mirrored}");
        let patterns = cut_patterns(&design);
        let at_dart = notches_at(pattern(&patterns, "band"), -10.0);
        // The dart is 32.5 cm from the skirt's right end, and takes a centimeter on each side.
        assert!(
            at_dart.contains(&from_end.to_owned()),
            "{mirrored}: {at_dart:?}"
        );
    }
}

/// A half on a fold is the same garment as the whole piece drawn out by hand.
#[test]
fn a_half_on_a_fold_is_the_whole_piece() {
    let ends = "finish([f.waist, f.side_r, f.side_l, f.armhole_r, f.armhole_l, f.shoulder_r, f.shoulder_l, f.neck], 'raw', allowance = 1 * cm)";
    let folded = design(&format!(
        "{BODICE}\nf = piece('front', panel('front', fold = 'center', **half))\n{ends}\n"
    ));
    assert_eq!(codes(&folded), []);
    let on_fold = pattern(&cut_patterns(&folded), "front").clone();
    let [low, high] = on_fold.fold.expect("the two halves are alike");
    assert_eq!((low.x, high.x), (0.0, 0.0));
    assert!(on_fold.cut_line.iter().all(|p| p.x >= 0.0));

    // Another allowance on one side makes the halves differ, so the whole piece is printed.
    let uneven = ends.replace("f.side_l, ", "") + "\nfinish(f.side_l, 'raw', allowance = 2 * cm)";
    let uneven = design(&format!(
        "{BODICE}\nf = piece('front', panel('front', fold = 'center', **half))\n{uneven}\n"
    ));
    assert_eq!(codes(&uneven), []);
    let whole = pattern(&cut_patterns(&uneven), "front").clone();
    assert!(whole.fold.is_none());
    // The even half is the same line as before.
    for p in on_fold.cut_line.iter().filter(|p| p.x > 1.0) {
        assert!(distance(*p, &whole.cut_line) < 0.01, "{p:?}");
    }
    assert!(whole.size_mm().0 > on_fold.fabric_width_mm() + 5.0);
}

#[test]
fn darts_and_folds_that_cannot_be_are_explained() {
    let square = |extra: &str| {
        format!(
            r#"{RECTANGLES}
p = panel("p", fabric = canvas,
    points = {{"a": (0 * mm, 0 * mm), "b": (20 * cm, 0 * mm), "c": (20 * cm, 30 * cm), "d": (0 * mm, 30 * cm)}},
    edges = {{"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")}},
    {extra})
"#
        )
    };
    for (extra, wanted) in [
        (
            "darts = {'x': dart('top', at = 1 * cm, width = 4 * cm, depth = 9 * cm)}",
            "over an end",
        ),
        (
            "darts = {'x': dart('top', at = 50 * pct, width = 4 * cm, tip = (10 * cm, 40 * cm))}",
            "inside the panel",
        ),
        (
            "darts = {'x': dart('neck', at = 50 * pct, width = 4 * cm, depth = 9 * cm)}",
            "no edge \"neck\"",
        ),
        (
            "darts = {'x': dart('top', at = 50 * pct, width = 0 * cm, depth = 9 * cm)}",
            "more than 0",
        ),
        (
            "darts = {'x': dart('top', at = 50 * pct, width = 1 * cm)}",
            "either a depth or a tip",
        ),
        (
            "darts = {'x': dart('top', at = 5 * cm, width = 1 * cm, depth = 9 * cm, straight = True), 'y': dart('top', at = 15 * cm, width = 1 * cm, depth = 9 * cm)}",
            "the only dart or pleat on edge \"top\"",
        ),
        (
            "darts = {'x': dart('top', at = 1 * cm, width = 4 * cm, depth = 9 * cm, straight = True)}",
            "over an end",
        ),
        (
            "darts = {'x': dart('top', at = 50 * pct, width = 4 * cm, tip = (10 * cm, 40 * cm), straight = True)}",
            "inside the panel",
        ),
        (
            "darts = {'x': dart('top', at = 15 * cm, width = 9 * cm, tip = (1 * cm, 29 * cm), straight = True)}",
            "cannot take 90 mm",
        ),
        ("fold = 'middle'", "no edge \"middle\""),
        ("fold = 'top'", "along the grain"),
        (
            "fold = 'left', marks = {'x': (30 * cm, 1 * cm)}, darts = {'x': dart('left', at = 9 * cm, width = 1 * cm, depth = 3 * cm)}",
            "no edge \"left\"",
        ),
    ] {
        let error = evaluate("test.star", &square(extra)).unwrap_err();
        assert!(error.message.contains(wanted), "{extra}: {}", error.message);
    }
    let on_a_curve = BODICE.replace(
        "\"side\", at = 14 * cm",
        "\"armhole\", straight = True, at = 9 * cm",
    );
    let source = format!("{RECTANGLES}{on_a_curve}\npanel('front', **half)\n");
    let error = evaluate("test.star", &source).unwrap_err();
    let wanted = "edge \"armhole\" is not a line()";
    assert!(error.message.contains(wanted), "{}", error.message);
}

/// Both layers of a side seam are listed from the hem, on the left half and on the right one. A
/// seam is the same from either end, with its opening mirrored.
#[test]
fn a_seam_can_be_listed_from_either_end() {
    let skirt = |right: [&str; 2]| {
        let [front, back] = right;
        design(&format!(
            r#"
def half(name, fold = None):
    return panel(name, fabric = canvas,
        points = {{"a": (0 * mm, 0 * mm), "b": (25 * cm, 0 * mm), "hip": (24 * cm, 40 * cm), "c": (18 * cm, 60 * cm), "d": (0 * mm, 60 * cm)}},
        edges = {{"hem": line("a", "b"), "low": line("b", "hip"), "high": line("hip", "c"), "waist": line("c", "d"), "center": line("d", "a")}},
        fold = fold)
front = piece("front", half("front", fold = "center"))
back = piece("back", half("back", fold = "center"))
seam("left", [front.low_r, front.high_r], [back.low_l, back.high_l], allowance = 1 * cm)
seam("right", {front}, {back}, allowance = 1 * cm, opening = (10 * pct, 40 * pct))
plain([front.hem, back.hem, front.waist, back.waist])
"#
        ))
    };
    let from_hem = skirt(["[front.low_l, front.high_l]", "[back.low_r, back.high_r]"]);
    assert_eq!(codes(&from_hem), []);
    let from_waist = skirt(["[front.high_l, front.low_l]", "[back.high_r, back.low_r]"]);
    let runs = |design: &Design| design.seams["right"].layers.clone();
    assert_eq!(runs(&from_hem), runs(&from_waist));
    let (start, end) = from_hem.seams["right"].opening.unwrap();
    assert!((start - 0.6).abs() < 1e-9 && (end - 0.9).abs() < 1e-9);
}

/// Two squares, joined on three sides, with straps caught in the fourth seam.
fn bag(straps: &str, seam: &str, steps: &str) -> Design {
    design(&format!(
        r#"
front = piece("front", rectangle("front", 40 * cm, 30 * cm))
back = piece("back", rectangle("back", 40 * cm, 30 * cm))
{straps}
seam("top", front.top, back.top, allowance = 1 * cm, {seam})
plain([front.left, front.right, front.bottom, back.left, back.right, back.bottom])
steps([{steps}])
"#
    ))
}

#[test]
fn a_strap_is_cut_for_its_folds_and_its_seams() {
    let handle = "handle = strap('handle', fabric = canvas, width = 3 * cm, length = 50 * cm)";
    let caught = "caught = [(handle.start, 10 * cm), (handle.end, 75 * pct)]";
    let good = bag(handle, caught, "make(handle), sew('top')");
    assert_eq!(check(&good), []);
    let patterns = cut_patterns(&good);
    let strip = pattern(&patterns, "handle");
    let (width, length) = strip.size_mm();
    // Four layers of 3 cm, and a centimeter at both ends for the seam.
    assert!(
        (width - 120.0).abs() < 1e-6 && (length - 520.0).abs() < 1e-6,
        "{width} {length}"
    );
    assert!(strip.is_strip);
    // The seam runs from the right end of the front, and 3 cm are marked for each end.
    assert_eq!(
        notches_at(pattern(&patterns, "front"), 310.0),
        ["85", "115", "200", "285", "315"]
    );

    let belt = design(
        "belt = strap('belt', fabric = canvas, width = 4 * cm, length = 90 * cm, ends = ('square', 'pointed'))\nsteps(belt.steps)\n",
    );
    assert_eq!(check(&belt), []);
    let (width, length) = pattern(&cut_patterns(&belt), "belt").size_mm();
    assert!(
        (width - 100.0).abs() < 1e-6,
        "two layers and two allowances: {width}"
    );
    // The points are cut a little higher than a straight end.
    assert!((length - 924.14).abs() < 0.01, "{length}");
}

#[test]
fn straps_in_the_wrong_place_or_order_are_errors() {
    let handle = "handle = strap('handle', fabric = canvas, width = 3 * cm, length = 50 * cm)\nraw = finish(handle.end, 'raw')";
    let make = "make(handle), sew('top')";
    for (seam, steps, wanted) in [
        ("caught = [(handle.start, 1 * cm)]", make, Code::TrimPlace),
        (
            "caught = [(handle.start, 20 * cm)], opening = (45 * pct, 70 * pct)",
            "make(handle), sew('top'), close('top')",
            Code::TrimPlace,
        ),
        (
            "caught = [(handle.start, 20 * cm)]",
            "sew('top'), make(handle)",
            Code::StepOrder,
        ),
        (
            "caught = [(handle.start, 20 * cm)]",
            "sew('top')",
            Code::StepOrder,
        ),
        (
            "caught = [(handle.start, 20 * cm), (handle.start, 30 * cm)]",
            make,
            Code::EdgeUsedTwice,
        ),
    ] {
        let found = check(&bag(handle, seam, steps));
        // Some of these leave the other end loose as well, which is a warning.
        let found: Vec<_> = found
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert!(!found.is_empty(), "{seam} {steps}");
        assert!(
            found.iter().all(|d| d.code == wanted),
            "{seam} {steps}: {found:?}"
        );
    }
}

#[test]
fn a_cord_needs_a_hem_that_it_fits_through() {
    let tunnel = |depth: &str, diameter: &str, steps: &str| {
        let bag = design(&format!(
            r#"
sheet = piece("sheet", rectangle("sheet", 40 * cm, 30 * cm))
string = cord("string", "cotton cord", diameter = {diameter}, length = 60 * cm)
hem(sheet.top, depth = {depth})
plain([sheet.left, sheet.right, sheet.bottom])
steps([{steps}])
"#
        ));
        check(&bag).iter().map(|d| d.code).collect::<Vec<_>>()
    };
    let in_order = "work(sheet.top), thread(string, through = sheet.top)";
    assert_eq!(tunnel("15 * mm", "5 * mm", in_order), []);
    assert_eq!(tunnel("15 * mm", "9 * mm", in_order), [Code::TrimPlace]);
    let too_early = "thread(string, through = sheet.top), work(sheet.top)";
    assert_eq!(tunnel("15 * mm", "5 * mm", too_early), [Code::StepOrder]);
    let no_hem = "work(sheet.top), thread(string, through = sheet.left)";
    assert!(tunnel("15 * mm", "5 * mm", no_hem).contains(&Code::TrimPlace));
}

#[test]
fn work_is_turned_before_it_is_stuffed() {
    let cushion = |steps: &str| {
        let cushion = design(&format!(
            r#"
a = piece("a", rectangle("a", 40 * cm, 40 * cm))
b = piece("b", rectangle("b", 40 * cm, 40 * cm))
seam("around", [a.bottom, a.right, a.top, a.left], [b.bottom, b.left, b.top, b.right], allowance = 1 * cm, opening = (5 * pct, 15 * pct))
fluff = filling("fluff")
steps([sew("around"), {steps}])
"#
        ));
        check(&cushion).iter().map(|d| d.code).collect::<Vec<_>>()
    };
    let (turn, stuff, close) = (
        "turn(through = 'around')",
        "stuff(through = 'around', filling = fluff)",
        "close('around')",
    );
    assert_eq!(cushion(&[turn, stuff, close].join(", ")), []);
    assert_eq!(cushion(&[stuff, turn, close].join(", ")), [Code::Stuffing]);
    assert!(cushion(&[turn, close, stuff].join(", ")).contains(&Code::NoWayToTurn));
}

/// Folded up, a hem lies on the piece itself. The dart through it is as wide as the dart under it.
#[test]
fn a_dart_narrows_again_in_the_hem_below_it() {
    let skirt = design(
        r#"
p = panel("p", fabric = canvas,
    points = {"a": (0 * mm, 0 * mm), "b": (40 * cm, 0 * mm), "c": (40 * cm, 30 * cm), "d": (0 * mm, 30 * cm)},
    edges = {"hem": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")},
    darts = {"x": dart("hem", at = 50 * pct, width = 3 * cm, depth = 8 * cm)})
f = piece("f", p)
hem(f.hem, depth = 2 * cm, folds = 2)
plain([f.right, f.top, f.left])
steps([sew(f.darts[0]), work(f.hem)])
"#,
    );
    assert_eq!(check(&skirt), []);
    let patterns = cut_patterns(&skirt);
    let [first, second] = &patterns[0].dart_hems[..] else {
        panic!("one line for each leg")
    };
    let widths: Vec<f64> = first
        .iter()
        .zip(second)
        .map(|(a, b)| a.distance(*b))
        .collect();
    let mouth = widths[0];
    assert_eq!(widths.len(), 3, "at the edge, and after each fold");
    // 2 cm above the edge, a dart of 8 cm has a quarter less than its mouth.
    assert!((widths[1] - 0.75 * mouth).abs() < 0.5, "{widths:?}");
    assert!((widths[2] - mouth).abs() < 0.5, "{widths:?}");
}

#[test]
fn darts_on_one_edge_keep_their_own_widths() {
    let mouths = |darts: &str| -> Vec<f64> {
        let shape = design(&format!(
            r#"
p = panel("p", fabric = canvas,
    points = {{"a": (0 * mm, 0 * mm), "b": (40 * cm, 0 * mm), "c": (40 * cm, 30 * cm), "d": (0 * mm, 30 * cm)}},
    edges = {{"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")}},
    darts = {{{darts}}})
f = piece("f", p)
"#
        ));
        let darts = &cut_patterns(&shape)[0].darts;
        let mut widths: Vec<f64> = darts.iter().map(|[a, _, b]| a.distance(*b)).collect();
        widths.sort_by(f64::total_cmp);
        widths
    };
    let straight = "'x': dart('top', at = 10 * cm, width = 3 * cm, depth = 8 * cm)";
    let slanted = "'y': dart('top', at = 28 * cm, width = 3 * cm, tip = (17 * cm, 22 * cm))";
    let alone = [mouths(straight)[0], mouths(slanted)[0]];
    let together = mouths(&format!("{straight}, {slanted}"));
    for (alone, together) in alone.iter().zip(&together) {
        assert!((alone - together).abs() < 0.2, "{alone} and {together}");
    }
}

/// Pleats at both sides take up their depth twice, and their folds run straight across.
#[test]
fn pleats_run_from_edge_to_edge() {
    let sheet = |extra: &str, more: &str| {
        design(&format!(
            r#"
p = panel("p", fabric = canvas,
    points = {{"a": (0 * mm, 0 * mm), "b": (20 * cm, 0 * mm), "c": (20 * cm, 30 * cm), "d": (0 * mm, 30 * cm)}},
    edges = {{"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")}},
    pleats = {{"one": pleat("right", at = 10 * cm, depth = 15 * mm, to = "left")}}{extra})
f = piece("f", p)
{more}
steps([sew(x) for x in f.pleats])
require("bottom", f.bottom.length, equals = 20 * cm {})
"#,
            if extra.is_empty() { "" } else { "* 2" }
        ))
    };
    let whole = sheet(
        "",
        "plain([f.bottom, f.right, f.top, f.left])\nrequire('left', f.left.length, equals = 27 * cm)",
    );
    assert_eq!(check(&whole), [], "one step folds both ends");
    let patterns = cut_patterns(&whole);
    let [pleat] = &patterns[0].pleats[..] else {
        panic!("one pleat")
    };
    // The upper line is folded and laid onto the lower one.
    assert!(
        pleat.fold.iter().all(|p| (p.y - 115.0).abs() < 1e-6),
        "{pleat:?}"
    );
    assert!(
        pleat.onto.iter().all(|p| (p.y - 85.0).abs() < 1e-6),
        "{pleat:?}"
    );
    // Folded flat, the allowance runs straight on past a pleat.
    let widest = patterns[0].cut_line.iter().map(|p| p.x).fold(0.0, f64::max);
    assert!((widest - 205.0).abs() < 1e-6);

    let folded = sheet(
        ", fold = 'left'",
        "plain([f.bottom, f.right_r, f.right_l, f.top])",
    );
    assert_eq!(check(&folded), []);
    let half = &cut_patterns(&folded)[0];
    assert!(half.fold.is_some());
    assert!(
        half.pleats[0].fold.iter().all(|p| p.x >= 0.0),
        "{:?}",
        half.pleats
    );
}

/// A seam can start where two edges run on into each other. Nothing shows there, so it is marked.
#[test]
fn a_seam_that_starts_on_a_straight_side_is_marked() {
    let pair = design(
        r#"
p = panel("side", fabric = canvas,
    points = {"a": (0 * mm, 0 * mm), "b": (30 * cm, 0 * mm), "m": (30 * cm, 20 * cm), "c": (30 * cm, 60 * cm), "d": (0 * mm, 60 * cm)},
    edges = {"bottom": line("a", "b"), "low": line("b", "m"), "high": line("m", "c"), "top": line("c", "d"), "left": line("d", "a")})
a = piece("a", p)
b = piece("b", rectangle("other", 30 * cm, 60 * cm))
seam("low", a.low, b.left.part(2 / 3, 1), allowance = 1 * cm)
seam("high", a.high, b.left.part(0, 2 / 3), allowance = 1 * cm)
plain([a.bottom, a.top, a.left, b.bottom, b.top, b.right])
"#,
    );
    let patterns = cut_patterns(&pair);
    let heights = |piece: &str| -> Vec<i64> {
        let mut found: Vec<i64> = pattern(&patterns, piece)
            .notches
            .iter()
            .map(|n| format!("{:.0}", n.outer.y).parse().unwrap())
            .collect();
        found.sort_unstable();
        found
    };
    assert_eq!(heights("a"), heights("b"));
    assert!(heights("a").contains(&200));
}

/// A cuff that is folded double leaves its sleeve open, though both of its edges are sewn.
#[test]
fn a_folded_band_is_a_way_out() {
    let sleeve = |steps: &str| {
        let sleeve = design(&format!(
            r#"
sleeve = piece("sleeve", rectangle("sleeve", 18 * cm, 20 * cm))
low, high = [piece(n, rectangle(n, 18 * cm, 10 * cm)) for n in ["low", "high"]]
seam("under", sleeve.right, sleeve.left, allowance = 5 * mm)
for band, edge in [(low, sleeve.bottom), (high, sleeve.top)]:
    seam(band.name + "_ends", band.right, band.left, allowance = 5 * mm)
    seam(band.name + "_on", edge, layer(band.bottom, face = "down"), layer(band.top, face = "up"), allowance = 5 * mm)
steps([sew("under"), sew("low_ends"), sew("low_on"), sew("high_ends"), {steps}])
"#
        ));
        codes(&sleeve)
    };
    let on = "sew('high_on')";
    assert_eq!(sleeve(&format!("turn(through = sleeve.top), {on}")), []);
    assert_eq!(sleeve(&format!("{on}, turn(through = low.top)")), []);
    assert_eq!(sleeve(on), [Code::NoWayToTurn]);
}

/// The seams of a pieced top have their right sides together, and nothing is inside them.
#[test]
fn a_pieced_quilt_has_nothing_to_turn() {
    let quilt = design(
        r#"
left, right = [piece(n, rectangle(n, 20 * cm, 40 * cm)) for n in ["left", "right"]]
back = piece("back", rectangle("back", 40 * cm, 40 * cm))
seam("center", left.right, right.left, allowance = 7 * mm)
seam("edge", [back.bottom, back.left, back.top, back.right], [left.bottom, right.bottom, right.right, right.top, left.top, left.left], kind = "bound", allowance = 0 * mm)
steps([sew("center"), stack([back, left, right]), sew("edge")])
"#,
    );
    assert_eq!(codes(&quilt), []);
}

/// Three squares that meet in a corner, and four that meet in a plane.
#[test]
fn seams_stop_where_three_of_them_end() {
    let squares = |seams: &str| {
        design(&format!(
            r#"load("@blocks/shapes.star", "rectangle")
f = material("f", construction = "woven", usable_width = 1 * m, origin = assumed_from("a test"))
a, b, c, d = [piece(n, rectangle(n, f, 10 * cm, 10 * cm)) for n in "abcd".elems()]
{seams}
"#
        ))
    };
    let corner = squares(
        "seam('ab', a.right, b.left, allowance = 1 * cm)
seam('bc', b.bottom, c.right, allowance = 1 * cm)
seam('ca', c.top, a.bottom, allowance = 1 * cm)",
    );
    // Each seam ends in the corner with one of its ends only.
    let ends: Vec<(&str, [bool; 2])> = stops(&corner).into_iter().collect();
    assert_eq!(ends.len(), 3, "{ends:?}");
    assert!(ends.iter().all(|(_, e)| e[0] != e[1]), "{ends:?}");
    let patterns = cut_patterns(&corner);
    let dots = |piece: &str| {
        let dots = pattern(&patterns, piece).dots.iter();
        dots.map(|p| (p.x.round(), p.y.round())).collect::<Vec<_>>()
    };
    assert_eq!(dots("a"), [(100.0, 0.0)]);
    assert_eq!(dots("b"), [(0.0, 0.0)]);
    assert_eq!(dots("c"), [(100.0, 100.0)]);
    assert_eq!(dots("d"), []);

    let flat = squares(
        "seam('ab', a.right, b.left, allowance = 1 * cm)
seam('cd', c.right, d.left, allowance = 1 * cm)
seam('ac', a.bottom, c.top, allowance = 1 * cm)
seam('bd', b.bottom, d.top, allowance = 1 * cm)",
    );
    let none = stops(&flat);
    assert_eq!(none.len(), 0, "{none:?}");
}

/// Far smaller than the distance between points, and still round: on its own, and in a seam.
#[test]
fn a_small_circle_has_enough_points_for_whoever_draws_it() {
    let design = design(
        r#"
load("@blocks/shapes.star", "circle")
eye, lid, base = [piece(n, circle(n, canvas, radius = 4 * mm)) for n in ["eye", "lid", "base"]]
plain([eye.ne, eye.nw, eye.sw, eye.se])
seam("rim", [lid.ne, lid.nw, lid.sw, lid.se], [base.ne, base.se, base.sw, base.nw], allowance = 5 * mm)
"#,
    );
    let (rings, seams) = rings(&design, 20.0);
    for ring in &rings {
        assert!(
            ring.points.len() >= 12,
            "{}: {}",
            ring.piece,
            ring.points.len()
        );
        let radius = |p: &seamwright_model::Point| p.x_mm.hypot(p.y_mm);
        assert!(ring.points.iter().all(|p| (radius(p) - 4.0).abs() < 0.05));
    }
    assert!(seams["rim"].places.len() >= 12);
}

/// The first piece is called the outer side, and the second the lining. Each has a tape of its own.
#[test]
fn a_mark_of_one_piece_says_so_on_a_shared_pattern() {
    let design = design(
        r#"
shape, tape = rectangle("shape", 30 * cm, 10 * cm), rectangle("tape", 20 * cm, 2 * cm)
def around(p):
    return [p.bottom, p.right, p.top, p.left]
outer, lining, middle = [piece(n, shape) for n in ["outer", "lining", "middle"]]
hook, loop, label = [piece(n, tape) for n in ["hook", "loop", "label"]]
plain([e for p in [outer, lining, middle, hook, loop, label] for e in around(p)])
steps([
    sew_on(loop, onto = outer, at = (5 * cm, 1 * cm), edges = around(loop)),
    sew_on(hook, onto = lining, at = (5 * cm, 7 * cm), edges = around(hook)),
    sew_on(label, onto = middle, at = (5 * cm, 1 * cm), edges = around(label)),
])
"#,
    );
    let patterns = cut_patterns(&design);
    let shape = patterns
        .iter()
        .find(|p| p.panel == "shape")
        .expect("a pattern");
    assert_eq!(shape.pieces, ["lining", "middle", "outer"]);
    let mut names: Vec<&str> = shape.marks.iter().map(|(name, _)| name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "hook, on lining only",
            "label / loop, on middle and outer only"
        ]
    );
}

/// The small arcs at the corners of a large piece lie between two points of the seam.
#[test]
fn every_point_in_a_seam_has_a_partner() {
    let design = design(
        r#"
r = 8 * mm
shape = panel("shape", fabric = canvas,
    points = {"a": (r, 0 * mm), "b": (90 * cm - r, 0 * mm), "c": (90 * cm, r), "d": (90 * cm, 20 * cm), "e": (0 * mm, 20 * cm), "f": (0 * mm, r)},
    edges = {"low": line("a", "b"), "round_r": arc("b", "c", radius = r), "right": line("c", "d"),
             "high": line("d", "e"), "left": line("e", "f"), "round_l": arc("f", "a", radius = r)})
top, back = piece("top", shape), piece("back", shape, mirrored = True)
def around(p):
    return [p.low, p.round_r, p.right, p.high, p.left, p.round_l]
seam("around", around(top), around(back), allowance = 5 * mm)
"#,
    );
    let (rings, seams) = rings(&design, 20.0);
    for (i, ring) in rings.iter().enumerate() {
        let sewn = |point: &usize| {
            let places = seams["around"].places.iter().flatten();
            places.into_iter().any(|place| *place == (i, *point))
        };
        let free: Vec<usize> = (0..ring.points.len()).filter(|p| !sewn(p)).collect();
        assert_eq!(free, [] as [usize; 0], "{}", ring.piece);
    }
}

/// The pattern says where a seam stays open, and names the edges that a step can name.
#[test]
fn a_pattern_shows_its_opening_and_its_edges() {
    let source = r#"
load("@blocks/shapes.star", "rectangle")
f = material("f", construction = "woven", usable_width = 1 * m, origin = assumed_from("a test"))
shape = rectangle("shape", f, 20 * cm, 10 * cm)
a, b = piece("a", shape), piece("b", shape, mirrored = True)
def around(p):
    return [p.bottom, p.right, p.top, p.left]
seam("around", around(a), around(b), allowance = 1 * cm, opening = (4 * cm / (60 * cm), 8 * cm / (60 * cm)))
pad = piece("pad", rectangle("pad", f, 20 * cm, 10 * cm))
finish(around(pad), "raw", allowance = 0 * mm)
"#;
    let patterns = cut_patterns(&evaluate("test.star", source).expect("it runs"));
    let of = |name: &str| {
        patterns
            .iter()
            .find(|p| p.panel == name)
            .expect("a pattern")
    };
    let [opening] = &of("shape").openings[..] else {
        panic!("{:?}", of("shape").openings);
    };
    assert_eq!(opening.names, ["a", "b"]);
    assert!(
        opening.at.distance(kurbo::Point::new(60.0, 0.0)) < 0.01,
        "{opening:?}"
    );
    assert!(opening.inward.y > 0.99, "{opening:?}");
    let names = |name: &str| -> Vec<String> {
        let edges = of(name).edges.iter();
        edges.map(|e| e.names[0].clone()).collect()
    };
    assert_eq!(names("shape"), ["bottom", "right", "top", "left"]);
    assert_eq!(names("pad"), [""; 0]);
}
