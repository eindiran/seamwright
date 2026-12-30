//! Small designs whose patterns are worked out by hand.

mod common;

use common::{evaluate, example};
use kurbo::{Affine, Point, Vec2};
use seamwright_core::{
    Code, Design, EdgeShape, Instruction, Pattern, Severity, check, instructions, layouts,
    patterns, signed_area, worked_lines,
};

/// A canvas and a function for rectangles, which every design here starts with.
const RECTANGLES: &str = r#"
canvas = material("canvas", construction = "woven", usable_width = 140 * cm)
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
        .filter(|c| !matches!(c, Code::StepOrder | Code::HardToSew))
        .collect()
}

fn pattern<'a>(patterns: &'a [Pattern], piece: &str) -> &'a Pattern {
    let found = patterns.iter().find(|p| {
        p.cuts
            .iter()
            .flat_map(|c| c.pieces.iter().chain(&c.turned))
            .any(|n| n == piece)
    });
    found.expect("the piece has a pattern")
}

/// The x of the notches at the top or bottom of a piece, in whole millimeters.
fn notches_at(pattern: &Pattern, y: f64) -> Vec<String> {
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
    let patterns = patterns(&slit);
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
        .find(|l| l.text.starts_with("hem"))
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
        let patterns = patterns(&design);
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
    let top = example("top");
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
            .filter(|c| *c != Code::HardToSew)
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
    let at = |name: &str| Point::new(panel.points[name].x, panel.points[name].y);
    let patterns = patterns(&design);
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
    let tip = Point::new(tip.x, tip.y);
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
        let patterns = patterns(&design);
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
    let on_fold = pattern(&patterns(&folded), "front").clone();
    for p in &on_fold.cut_line {
        let other = Point::new(-p.x, p.y);
        assert!(distance(other, &on_fold.cut_line) < 0.01, "{p:?}");
    }

    // Another allowance on one side changes that side only.
    let uneven = ends.replace("f.side_l, ", "") + "\nfinish(f.side_l, 'raw', allowance = 2 * cm)";
    let uneven = design(&format!(
        "{BODICE}\nf = piece('front', panel('front', fold = 'center', **half))\n{uneven}\n"
    ));
    assert_eq!(codes(&uneven), []);
    let whole = pattern(&patterns(&uneven), "front").clone();
    for p in on_fold.cut_line.iter().filter(|p| p.x > 1.0) {
        assert!(distance(*p, &whole.cut_line) < 0.01, "{p:?}");
    }
    assert!(whole.size_mm().0 > on_fold.size_mm().0 + 5.0);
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
            "darts = {'x': dart('top', at = 1.5, width = 4 * cm, depth = 9 * cm)}",
            "it reaches from 280.0 to 320.0 mm of 200.0 mm",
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
    let good = bag(handle, caught, "sew('top')");
    assert_eq!(check(&good), []);
    let all = patterns(&good);
    let strip = pattern(&all, "handle");
    let (width, length) = strip.size_mm();
    // Four layers of 3 cm, and a centimeter at both ends for the seam.
    assert!(
        (width - 120.0).abs() < 1e-6 && (length - 520.0).abs() < 1e-6,
        "{width} {length}"
    );
    assert!(strip.is_strip);
    // The seam runs from the right end of the front, and 3 cm are marked for each end.
    assert_eq!(
        notches_at(pattern(&all, "front"), 310.0),
        ["85", "115", "200", "285", "315"]
    );

    let belt = design(
        "belt = strap('belt', fabric = canvas, width = 4 * cm, length = 90 * cm, fold = 'tube', ends = 'closed')\n",
    );
    let (width, length) = pattern(&patterns(&belt), "belt").size_mm();
    assert!(
        (width - 100.0).abs() < 1e-6,
        "two layers and two allowances: {width}"
    );
    assert!((length - 920.0).abs() < 0.01, "{length}");
}

#[test]
fn straps_in_the_wrong_place_are_errors() {
    let handle = "handle = strap('handle', fabric = canvas, width = 3 * cm, length = 50 * cm)\nraw = finish(handle.end, 'raw')";
    let make = "sew('top')";
    for (seam, steps, wanted) in [
        ("caught = [(handle.start, 1 * cm)]", make, Code::TrimPlace),
        (
            "caught = [(handle.start, 20 * cm)], opening = (45 * pct, 70 * pct)",
            "sew('top'), close('top')",
            Code::TrimPlace,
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
fluff = "fluff"
steps([sew("around"), {steps}])
"#
        ));
        check(&cushion).iter().map(|d| d.code).collect::<Vec<_>>()
    };
    let (turn, stuff, close) = (
        "turn(through = 'around')",
        "stuff(through = 'around', what = fluff)",
        "close('around')",
    );
    assert_eq!(cushion(&[turn, stuff, close].join(", ")), []);
    assert_eq!(cushion(&[stuff, turn, close].join(", ")), [Code::Stuffing]);
    assert!(cushion(&[turn, close, stuff].join(", ")).contains(&Code::NoWayToTurn));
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
        let darts = &patterns(&shape)[0].marks;
        let mut widths: Vec<f64> = darts.iter().map(|(_, l)| l[0].distance(l[2])).collect();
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
    let all = patterns(&whole);
    let [(first, fold), (second, onto)] = &all[0].marks[..] else {
        panic!("one pleat")
    };
    assert_eq!([first, second], ["fold line", "placement line"]);
    // The upper line is folded and laid onto the lower one.
    assert!(fold.iter().all(|p| (p.y - 115.0).abs() < 1e-6), "{fold:?}");
    assert!(onto.iter().all(|p| (p.y - 85.0).abs() < 1e-6), "{onto:?}");
    let step = &instructions(&whole)[0].text;
    assert!(
        step.contains("lay the fold 30 mm down, seen from the right side"),
        "{step}"
    );
    // Folded flat, the allowance runs straight on past a pleat.
    let widest = all[0].cut_line.iter().map(|p| p.x).fold(0.0, f64::max);
    assert!((widest - 205.0).abs() < 1e-6);

    let folded = sheet(
        ", fold = 'left'",
        "plain([f.bottom, f.right_r, f.right_l, f.top])",
    );
    assert_eq!(check(&folded), []);
}

/// A pleat hides the seam at a corner when it starts there. Pleats side by side leave no edge between them, and one at
/// the fold is an inverted pleat with its image.
#[test]
fn pleats_reach_to_the_ends_of_their_edge() {
    let skirt = |pleats: &str, more: &str, top: u32| {
        design(&format!(
            r#"
p = panel("p", fabric = canvas, {more}
    points = {{"a": (0 * mm, 0 * mm), "b": (30 * cm, 0 * mm), "c": (30 * cm, 20 * cm), "d": (0 * mm, 20 * cm)}},
    edges = {{"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")}},
    pleats = {{{pleats}}})
f = piece("f", p)
plain(edges(f))
steps([sew(x) for x in f.pleats])
require("top", f.top.length, equals = {top} * cm)
"#
        ))
    };
    let at =
        |at: &str| format!("pleat(\"top\", at = {at} * cm, depth = 3 * cm, toward = \"left\")");
    let both_ends = skirt(&format!("'one': {}, 'two': {}", at("3"), at("27")), "", 18);
    let side_by_side = skirt(&format!("'one': {}, 'two': {}", at("9"), at("15")), "", 18);
    let on_the_fold = skirt(&format!("'one': {}", at("27")), "fold = 'left',", 48);
    for whole in [both_ends, side_by_side, on_the_fold] {
        assert_eq!(check(&whole), []);
        assert_eq!(whole.panels["p"].darts.len(), 2);
        // The cut line runs straight on past the pleats.
        let line = &patterns(&whole)[0].cut_line;
        let area = signed_area(line);
        let width = if whole.panels["p"].fold_x_mm.is_some() {
            610.0
        } else {
            310.0
        };
        assert!((area - width * 210.0).abs() < 1e-3, "{area}: {line:?}");
    }
}

/// The other half of a pair is folded the other way.
#[test]
fn a_mirrored_pleat_is_folded_the_other_way() {
    let pair = design(
        r#"
p = panel("p", fabric = canvas,
    points = {"a": (0 * mm, 0 * mm), "b": (40 * cm, 0 * mm), "c": (40 * cm, 30 * cm), "d": (0 * mm, 30 * cm)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")},
    pleats = {"one": pleat("top", at = 10 * cm, depth = 15 * mm, toward = "left")})
a, b = piece("a", p), piece("b", p, mirrored = True)
plain([a.bottom, a.right, a.top, a.left, b.bottom, b.right, b.top, b.left])
steps([sew(x) for x in a.pleats + b.pleats])
"#,
    );
    let ways: Vec<bool> = instructions(&pair)
        .iter()
        .map(|step| step.text.contains("30 mm to the left"))
        .collect();
    assert_eq!(ways, [true, false], "{:?}", instructions(&pair));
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
    let patterns = patterns(&pair);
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

/// The pattern has the letter of its seam at each edge, and says where the seam stays open.
#[test]
fn a_pattern_shows_its_seams_and_its_opening() {
    let source = r#"
load("@blocks/shapes.star", "rectangle")
f = material("f", construction = "woven", usable_width = 1 * m, assumed = "a test")
shape = rectangle("shape", f, 20 * cm, 10 * cm)
a, b = piece("a", shape), piece("b", shape, mirrored = True)
def around(p):
    return [p.bottom, p.right, p.top, p.left]
seam("around", around(a), around(b), allowance = 1 * cm, opening = (4 * cm / (60 * cm), 8 * cm / (60 * cm)))
pad = piece("pad", rectangle("pad", f, 20 * cm, 10 * cm))
finish(around(pad), "raw", allowance = 0 * mm)
"#;
    let patterns = patterns(&evaluate("test.star", source).expect("it runs"));
    let shape = pattern(&patterns, "a");
    assert_eq!(shape.cuts[0].turned, ["b"]);
    let told: Vec<&str> = shape.labels.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(told, ["A", "A", "A", "A", "leave A open"]);
    let opening = &shape.labels[4];
    assert!(
        opening.at.distance(Point::new(60.0, 0.0)) < 0.01,
        "{opening:?}"
    );
    assert!(opening.inward.y > 0.99, "{opening:?}");
    assert_eq!(pattern(&patterns, "pad").labels, []);
}

/// A pair of slanted pockets on a pair of fronts has one place on the shared pattern. A pocket that is cut the
/// other way around than its front is mirrored where it lies.
#[test]
fn a_patch_lies_the_way_that_it_is_cut() {
    let design = design(
        r#"
front = rectangle("front", 40 * cm, 60 * cm)
slanted = panel("pocket", fabric = canvas,
    points = {"a": (0 * cm, 0 * cm), "b": (12 * cm, 0 * cm), "c": (12 * cm, 16 * cm), "d": (0 * cm, 10 * cm)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")})
for side, is_turned in [("left", False), ("right", True)]:
    below = piece(side, front, mirrored = is_turned)
    pair, odd = piece(side + "_pair", slanted, mirrored = is_turned), piece(side + "_odd", slanted, mirrored = not is_turned)
    for p in [below, pair, odd]:
        plain([p.bottom, p.right, p.top, p.left])
    steps([sew_on(pair, onto = below, at = (4 * cm, 5 * cm), edges = pair.bottom), sew_on(odd, onto = below, at = (22 * cm, 5 * cm), edges = odd.bottom)])
"#,
    );
    let patterns = patterns(&design);
    let marks = &pattern(&patterns, "left").marks;
    let names: Vec<&str> = marks.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "left_pair (left) / right_pair (right)",
            "left_odd (left) / right_odd (right)"
        ]
    );
    let highest = |line: &[Point]| line.iter().copied().max_by(|a, b| a.y.total_cmp(&b.y));
    assert_eq!(highest(&marks[0].1), Some(Point::new(160.0, 210.0)));
    assert_eq!(highest(&marks[1].1), Some(Point::new(220.0, 210.0)));
}

/// The shell of a bag has a notch in the middle of its base, where the lining stays open.
#[test]
fn an_opening_has_a_notch_at_each_end_and_none_between() {
    let design = design(
        r#"
shape = rectangle("shape", 40 * cm, 30 * cm)
shell_a, shell_b, inner_a, inner_b = [piece(n, shape) for n in ["shell_a", "shell_b", "inner_a", "inner_b"]]
seam("shell", shell_a.bottom, shell_b.bottom, allowance = 1 * cm)
seam("inner", inner_a.bottom, inner_b.bottom, allowance = 1 * cm, opening = (30 * pct, 70 * pct))
for p in [shell_a, shell_b, inner_a, inner_b]:
    plain([p.right, p.top, p.left])
"#,
    );
    let patterns = patterns(&design);
    assert_eq!(patterns.len(), 1);
    // The outer two match the layers up.
    let notches = notches_at(&patterns[0], -10.0);
    assert_eq!(notches, ["100", "120", "280", "300"]);
    let told = patterns[0].labels.iter().map(|l| l.text.as_str());
    assert!(
        told.clone()
            .any(|text| text == "leave A open (inner_a, inner_b)"),
        "{:?}",
        told.collect::<Vec<_>>()
    );
}

/// The front and the back of a mat are cut by one pattern, but the seam starts at opposite ends of their edges.
#[test]
fn a_shared_pattern_says_whose_opening_it_shows() {
    let design = design(
        r#"
shape = rectangle("shape", 40 * cm, 20 * cm)
front, back = piece("front", shape), piece("back", shape)
seam("around", edges(front), edges(back, backward = True), allowance = 1 * cm, opening = (4 * cm / (120 * cm), 12 * cm / (120 * cm)))
"#,
    );
    let labels = &patterns(&design)[0].labels;
    let open = labels.iter().filter(|l| !l.is_letter());
    let mut told: Vec<String> = open
        .map(|l| format!("{} at {:.0} {:.0}", l.text, l.at.x, l.at.y))
        .collect();
    told.sort();
    assert_eq!(
        told,
        [
            "leave A open (back) at 320 0",
            "leave A open (front) at 80 0"
        ]
    );
    let letters = labels.iter().filter(|l| l.is_letter());
    assert!(letters.map(|l| l.text.as_str()).eq(["A"; 4]));
}

/// What is sewn in a step, and what is left for the step that closes the opening, make the whole seam.
#[test]
fn the_lines_of_a_step_leave_the_opening_out() {
    let design = design(
        r#"
shape = rectangle("shape", 40 * cm, 20 * cm)
front, back = piece("front", shape), piece("back", shape)
seam("around", edges(front), edges(back, backward = True), allowance = 1 * cm, opening = (4 * cm / (120 * cm), 12 * cm / (120 * cm)))
steps([sew("around"), turn(through = "around"), close("around"), topstitch("around")])
"#,
    );
    let length = |line: &Vec<Point>| -> f64 { line.windows(2).map(|w| w[0].distance(w[1])).sum() };
    let lengths = design.steps.iter().map(|step| {
        let worked = worked_lines(&design, &step.operation);
        let of = |(piece, lines): &(String, Vec<Vec<Point>>)| {
            format!("{piece} {:.0}", lines.iter().map(length).sum::<f64>())
        };
        worked.iter().map(of).collect::<Vec<_>>().join(", ")
    });
    assert_eq!(
        lengths.collect::<Vec<_>>(),
        [
            "front 1120, back 1120",
            "front 80, back 80",
            "front 80, back 80",
            "front 1200, back 1200"
        ]
    );
}

/// A pad without allowance has the shape of the seam around its cover.
#[test]
fn what_is_easier_to_measure_is_not_printed() {
    let design = design(
        r#"
def arched(name, reach):
    return panel(name, fabric = canvas,
        points = {"a": (0 * cm, 0 * cm), "b": (60 * cm, 0 * cm), "c": (60 * cm, 10 * cm), "d": (0 * cm, 10 * cm)},
        edges = {"bottom": line("a", "b"), "right": line("b", "c"), "arch": curve("c", (40 * cm, 10 * cm + reach), (20 * cm, 10 * cm + reach), "d"), "left": line("d", "a")})
cover, pad, other = [piece(n, arched(n, reach)) for n, reach in [("cover", 6 * cm), ("pad", 6 * cm), ("other", 5 * cm)]]
large, small = piece("large", rectangle("large", 60 * cm, 30 * cm)), piece("small", rectangle("small", 20 * cm, 10 * cm))
plain(edges(cover))
for p in [pad, other, large, small]:
    finish(edges(p), "raw")
"#,
    );
    let all = patterns(&design);
    let how = |piece: &str| pattern(&all, piece).instead.as_deref();
    assert_eq!(
        how("large"),
        Some("measured on the fabric with the second length along the grain")
    );
    assert_eq!(how("pad"), Some("cut by the dashed line of cover"));
    assert_eq!([how("cover"), how("other"), how("small")], [None; 3]);
}

/// Pleats, and corners that are cut out, are told by distances too, and on each half of a pair as it lies.
#[test]
fn a_rectangle_is_measured_with_its_pleats_and_cut_outs() {
    let design = design(
        r#"
def stepped(name, side):
    x, y = side, 1.5 * side
    return panel(name, fabric = canvas,
        points = {"a": (0 * cm, 0 * cm), "b": (x - 5 * cm, 0 * cm), "c": (x - 5 * cm, 8 * cm), "d": (x, 8 * cm), "e": (x, y), "f": (0 * cm, y)},
        edges = {"bottom": line("a", "b"), "up": line("b", "c"), "step": line("c", "d"), "right": line("d", "e"), "top": line("e", "f"), "left": line("f", "a")})
large = stepped("large", 60 * cm)
one, other = piece("one", large), piece("other", large, mirrored = True)
small = piece("small", stepped("small", 30 * cm))
pleated = piece("pleated", panel("pleated", fabric = canvas,
    points = {"a": (0 * cm, 0 * cm), "b": (60 * cm, 0 * cm), "c": (60 * cm, 30 * cm), "d": (0 * cm, 30 * cm)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")},
    pleats = {"p": pleat("top", at = 10 * cm, depth = 3 * cm, toward = "left")}))
for p in [one, other, small, pleated]:
    finish(edges(p), "raw", allowance = 1 * cm)
steps([sew(p) for p in pleated.pleats])
"#,
    );
    let all = patterns(&design);
    let told = |piece: &str| {
        let how = pattern(&all, piece).measured.get(piece);
        how.map(|m| [m.cut_out.as_str(), m.notches.as_str()])
    };
    assert_eq!(told("one"), Some(["50 x 80 mm at the bottom right", ""]));
    assert_eq!(told("other"), Some(["50 x 80 mm at the bottom left", ""]));
    assert_eq!(told("small"), None);
    let fold = "the top edge at 540 mm from the left for the fold line of A, and at 480 mm for its placement line";
    assert_eq!(told("pleated"), Some(["", fold]));
}

/// Straps with one strip are made in different ways when their ends differ.
#[test]
fn straps_that_are_made_differently_have_patterns_of_their_own() {
    let design = design(
        r#"
one = strap("one", fabric = canvas, width = 2 * cm, length = 32 * cm, ends = "closed")
two = strap("two", fabric = canvas, width = 2 * cm, length = 32 * cm, ends = "closed")
third = strap("third", fabric = canvas, width = 2 * cm, length = 34 * cm)
finish([third.start, third.end], "raw")
"#,
    );
    let patterns = patterns(&design);
    let names: Vec<&str> = patterns.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["one + two", "third"]);
}

/// Many pieces share the pattern of a patchwork, whose seams are too many to name at its edges.
#[test]
fn a_patchwork_has_a_layout() {
    let design = design(
        r#"
count, side = 5, 10 * cm
tile = rectangle("tile", side, side)
top = [[piece("s%d_%d" % (r, c), tile) for c in range(count)] for r in range(count)]
columns = [seam("row%d_%d" % (r, c), top[r][c].right, top[r][c + 1].left, allowance = 5 * mm) for r in range(count) for c in range(count - 1)]
rows = [seam("rows%d" % r, [p.top for p in reversed(top[r])], [p.bottom for p in reversed(top[r + 1])], allowance = 5 * mm) for r in range(count - 1)]
plain([p.bottom for p in top[0]] + [p.top for p in top[-1]] + [row[0].left for row in top] + [row[-1].right for row in top])
steps([sew(s) for s in columns + rows])
"#,
    );
    let [layout] = &layouts(&design)[..] else {
        panic!("one layout");
    };
    assert_eq!(layout.pieces.len(), 25);
    let corner = |piece: &str| {
        let (_, line) = layout
            .pieces
            .iter()
            .find(|(name, _)| name == piece)
            .expect(piece);
        let low = |of: fn(&Point) -> f64| line.iter().map(of).fold(f64::INFINITY, f64::min);
        Point::new(low(|p| p.x), low(|p| p.y))
    };
    let away = corner("s3_1") - corner("s0_0");
    assert!((away - Vec2::new(100.0, 300.0)).hypot() < 0.01, "{away:?}");

    let all = patterns(&design);
    let labels = &pattern(&all, "s0_0").labels;
    let texts: Vec<&str> = labels.iter().map(|l| l.text.as_str()).collect();
    assert!(texts.iter().all(|text| text.len() < 20), "{texts:?}");
    let steps: Vec<String> = instructions(&design)
        .iter()
        .map(Instruction::number)
        .collect();
    assert_eq!(steps[..3], ["1 to 4", "5 to 8", "9 to 12"]);
    assert_eq!(steps.len(), 5 + 4);

    let bag = evaluate("tote.star", &example("tote")).expect("the example runs");
    assert!(layouts(&bag).is_empty());
}
