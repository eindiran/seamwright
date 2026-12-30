//! Pieces: the fabric that each is cut from, and whole pieces as the layers of a seam.

mod common;

use common::evaluate;
use seamwright_core::{Code, check, cut_list};

const START: &str = r#"
load("@blocks/shapes.star", "rectangle")
canvas = material("canvas", construction = "woven", usable_width = 140 * cm)
cotton = material("cotton", construction = "woven", usable_width = 110 * cm)
batting = material("batting", construction = "nonwoven", usable_width = 110 * cm)
square = rectangle("square", canvas, 20 * cm, 20 * cm)
"#;

fn error(source: &str) -> String {
    let source = START.to_owned() + source;
    evaluate("test.star", &source)
        .expect_err("a mistake")
        .message
}

#[test]
fn one_shape_is_cut_from_several_fabrics() {
    let source = START.to_owned()
        + r#"
front, back = piece("front", square), piece("back", square)
lining = [piece(n, square, cotton) for n in ["lining_front", "lining_back"]]
pad = piece("pad", square, fabric = batting)
for p in [front, back] + lining:
    finish(edges(p), "raw")
steps([stack([pad, front, back] + lining)])
"#;
    let design = evaluate("test.star", &source).unwrap();
    let fabrics: Vec<&str> = design
        .pieces
        .values()
        .map(|p| p.material.as_str())
        .collect();
    assert_eq!(fabrics, ["canvas", "canvas", "cotton", "cotton", "batting"]);
    let told = cut_list(&design);
    for says in ["2 of canvas", "2 of cotton", "1 of batting"] {
        assert_eq!(
            told.iter().filter(|line| line.contains(says)).count(),
            1,
            "{told:?}"
        );
    }
}

#[test]
fn a_shape_without_a_fabric_needs_one_for_each_piece() {
    let shape = r#"bare = rectangle("bare", None, 20 * cm, 20 * cm)
"#;
    let found = error(&(shape.to_owned() + r#"piece("front", bare)"#));
    assert!(found.contains(r#"panel "bare" has no fabric"#), "{found}");
    let source = START.to_owned() + shape + r#"piece("front", bare, canvas)"#;
    assert!(evaluate("test.star", &source).is_ok());
    let found = error(r#"piece("front", square, "canvas")"#);
    assert!(found.contains("a material() as the fabric"), "{found}");
}

/// Batting that lies loose has nothing to finish. Where a seam holds a part of it, the rest may be forgotten.
#[test]
fn loose_batting_stays_as_it_is_cut() {
    let unfinished = |seams: &str| {
        let source = format!(
            r#"{START}
front, back, pad = piece("front", square), piece("back", square), piece("pad", square, batting)
for p in [front, back]:
    finish([p.left, p.top, p.right], "raw")
{seams}
"#
        );
        let found = check(&evaluate("test.star", &source).unwrap());
        found
            .iter()
            .filter(|d| d.code == Code::UnfinishedEdge)
            .count()
    };
    let front_and_back = "front.bottom, back.bottom, allowance = 1 * cm)";
    assert_eq!(unfinished(&format!(r#"seam("s", {front_and_back}"#)), 0);
    assert_eq!(
        unfinished(&format!(r#"seam("s", pad.bottom, {front_and_back}"#)),
        1
    );
}

const MITT: &str = r#"
mitt = panel("mitt", fabric = canvas,
    points = {"a": (0 * cm, 0 * cm), "b": (17 * cm, 0 * cm), "heel": (17 * cm, 8 * cm), "tip": (23 * cm, 17 * cm), "crotch": (17 * cm, 18 * cm), "top": (8 * cm, 31 * cm), "s": (0 * cm, 22 * cm)},
    edges = {"wrist": line("a", "b"), "side": line("b", "heel"), "out": line("heel", "tip"), "in": line("tip", "crotch"), "finger": line("crotch", "top"), "round": line("top", "s"), "outer": line("s", "a")})
"#;

const STAR: &str = r#"
points, outline = {}, {}
for i in range(5):
    a = 90 * deg + 72 * deg * i
    points["tip_%d" % i] = (20 * cm * cos(a), 20 * cm * sin(a))
    points["dip_%d" % i] = (8 * cm * cos(a + 36 * deg), 8 * cm * sin(a + 36 * deg))
for i in range(5):
    outline["a%d" % i] = line("tip_%d" % i, "dip_%d" % i)
    outline["b%d" % i] = line("dip_%d" % i, "tip_%d" % ((i + 1) % 5))
star = panel("star", fabric = canvas, points = points, edges = outline)
"#;

/// The edges of each layer, in the order in which the seam passes them.
fn layers(source: &str) -> Vec<Vec<String>> {
    let source = format!("{START}{MITT}{STAR}{source}");
    let design = evaluate("test.star", &source).unwrap_or_else(|e| panic!("{e:?}"));
    let layers = design.seams["s"].layers.iter();
    layers
        .map(|l| l.runs.iter().map(|r| r.edge.clone()).collect())
        .collect()
}

/// Seen from above, the right edge of one piece lies on the left edge of the one that is turned over on it.
#[test]
fn whole_pieces_are_paired_as_they_lie() {
    let found = layers(
        r#"x, y = piece("x", square), piece("y", square)
seam("s", x, y, but = "left", allowance = 1 * cm)"#,
    );
    assert_eq!(
        found,
        [["bottom", "right", "top"], ["bottom", "left", "top"]]
    );

    // No edge of a star lies on itself when the star is turned over.
    let found = layers(
        r#"x, y = piece("x", star), piece("y", star)
seam("s", x, y, allowance = 1 * cm)"#,
    );
    assert_eq!(found[0][..3], ["a0", "b0", "a1"]);
    assert_eq!(found[1][..3], ["b4", "a4", "b3"]);

    let mirrored = r#"x, y = piece("x", mitt), piece("y", mitt, mirrored = True)
"#;
    let found =
        layers(&(mirrored.to_owned() + r#"seam("s", x, y, but = "wrist", allowance = 1 * cm)"#));
    assert_eq!(found[0], ["side", "out", "in", "finger", "round", "outer"]);
    assert_eq!(found[0], found[1]);
}

/// What is written with whole pieces is the same seam as with lists of edges.
#[test]
fn whole_pieces_and_lists_of_edges_make_one_seam() {
    let start = r#"x, y = piece("x", mitt), piece("y", mitt, mirrored = True)
p, q = piece("p", mitt, batting), piece("q", mitt, batting, mirrored = True)
v, w = piece("v", square), piece("w", square)
flat = piece("flat", square, batting)
on = lambda p: edges(p, but = "wrist")
"#;
    let seam = |line: &str| {
        let source = format!("{START}{MITT}{start}{line}");
        let design = evaluate("test.star", &source).unwrap_or_else(|e| panic!("{line}: {e:?}"));
        design.seams["s"].clone()
    };
    for (whole, listed) in [
        (
            r#"seam("s", p, x, y, q, but = "wrist", allowance = 1 * cm)"#,
            r#"seam("s", on(p), on(x), on(y), on(q), allowance = 1 * cm)"#,
        ),
        (
            r#"seam("s", v, layer(w, face = "down", ease = 2 * pct), but = ["top"], allowance = 1 * cm)"#,
            r#"seam("s", edges(v, but = "top"), layer(edges(w, but = "top", backward = True), face = "down", ease = 2 * pct), allowance = 1 * cm)"#,
        ),
        (
            r#"seam("s", v, flat, w, kind = "bound", allowance = 0 * cm)"#,
            r#"seam("s", edges(v), edges(flat, backward = True), edges(w, backward = True), kind = "bound", allowance = 0 * cm)"#,
        ),
    ] {
        assert_eq!(seam(whole), seam(listed), "{whole}");
    }
}

#[test]
fn pieces_that_cannot_be_paired_are_explained() {
    let start = MITT.to_owned()
        + r#"x, y, other = piece("x", mitt), piece("y", mitt), piece("other", square)
long = piece("long", rectangle("long", canvas, 90 * cm, 5 * cm))
"#;
    for (seam, says) in [
        ("x, y", "\"y\" lies on piece \"x\" the wrong way around"),
        (
            "x, other",
            "piece \"x\" has 7 edges and piece \"other\" has 4",
        ),
        ("other, long", "drawn too differently"),
        ("other, long.top", "Give all of them in one of the two ways"),
        (
            "other, long, but = \"botom\"",
            "has no edge \"botom\". It has bottom,",
        ),
        (
            "other.top, long.top, but = \"top\"",
            "the layers here are lists of edges",
        ),
    ] {
        let found = error(&format!("{start}seam(\"s\", {seam}, allowance = 1 * cm)"));
        assert!(found.contains(says), "{seam}: {found}");
    }
}
