//! Rims: edges that run on from each other around an opening, and seams of them.

mod common;

use common::evaluate;
use seamwright_core::{Code, Design, EdgeShape, check};

const START: &str = r#"load("@blocks/shapes.star", "circle", "rectangle")
canvas = material("canvas", construction = "woven", usable_width = 140 * cm)
cotton = material("cotton", construction = "woven", usable_width = 140 * cm)
"#;

fn design(source: &str) -> Design {
    let source = START.to_owned() + source;
    evaluate("test.star", &source).unwrap_or_else(|e| panic!("{source}\n{e:?}"))
}

fn error(source: &str) -> String {
    let source = START.to_owned() + source;
    evaluate("test.star", &source)
        .expect_err("a mistake")
        .message
}

/// The edges of each layer of a seam, in their order.
fn layers(design: &Design, seam: &str) -> Vec<Vec<String>> {
    let layers = design.seams[seam].layers.iter();
    let names = layers.map(|l| l.runs.iter().map(|r| format!("{}.{}", r.piece, r.edge)));
    names.map(Iterator::collect).collect()
}

/// Whether every seam joins places that belong together.
fn assert_joined(design: &Design) {
    let wrong = [
        Code::SeamLength,
        Code::LooseJoint,
        Code::CornersApart,
        Code::SeamJump,
    ];
    let found = check(design);
    let found: Vec<_> = found.iter().filter(|d| wrong.contains(&d.code)).collect();
    assert!(found.is_empty(), "{found:#?}");
}

const TUBE: &str = r#"
def tube(name, fabric):
    front, back = [piece(name + n, rectangle(name + n, fabric, w, 20 * cm)) for n, w in [("_front", 30 * cm), ("_back", 34 * cm)]]
    seam(name + "_right", front.right, back.left, allowance = 1 * cm)
    seam(name + "_left", front.left, back.right, allowance = 1 * cm)
    return struct(front = front, back = back)
shell, lining = tube("shell", canvas), tube("lining", cotton)
"#;

#[test]
fn a_rim_goes_on_over_the_seams() {
    let source = r#"
rim = rim_of(shell.front.top)
require("around", rim.length, equals = 64 * cm)
require("the same", total_length(rim), equals = 64 * cm)
hem(rim, depth = 1 * cm)
finish(rim_of(shell.back.bottom), "raw")
steps([work(rim), turn(through = rim_of(shell.front.bottom)), topstitch(rim.edges)])
"#;
    let made = design(&(TUBE.to_owned() + source));
    let finishes = |piece: &str| made.pieces[piece].finishes.keys().cloned();
    assert_eq!(
        finishes("shell_front").collect::<Vec<_>>(),
        ["bottom", "top"]
    );
    assert_eq!(
        finishes("shell_back").collect::<Vec<_>>(),
        ["bottom", "top"]
    );
    assert!(made.requirements.iter().all(|r| r.miss().abs() < 1e-9));
}

#[test]
fn rims_are_sewn_to_each_other() {
    let by_rims =
        "\nseam(\"top\", rim_of(shell.front.top), rim_of(lining.front.top), allowance = 1 * cm)\n";
    let made = design(&(TUBE.to_owned() + by_rims));
    assert_eq!(
        layers(&made, "top"),
        [
            ["shell_front.top", "shell_back.top"],
            ["lining_front.top", "lining_back.top"]
        ]
    );
    assert_joined(&made);
    // Whichever edge names it.
    let other = by_rims.replace("lining.front.top", "lining.back.top");
    assert_eq!(
        layers(&design(&(TUBE.to_owned() + &other)), "top"),
        layers(&made, "top")
    );
}

/// The hem of a cover: two like sides that are higher at the back, and a strip from one hem to the other one.
#[test]
fn the_left_side_of_a_lining_lies_on_the_right_side_of_the_shell() {
    let made = design(
        r#"
side = panel("side", points = {"a": (0 * cm, 0 * cm), "b": (30 * cm, 0 * cm), "c": (30 * cm, 20 * cm), "d": (0 * cm, 26 * cm)},
    edges = {"hem": line("a", "b"), "front": line("b", "c"), "top": line("c", "d"), "back": line("d", "a")})
def cover(name, fabric):
    right, left = piece(name + "_right", side, fabric), piece(name + "_left", side, fabric, mirrored = True)
    long = right.front.length + right.top.length + right.back.length
    strip = piece(name + "_strip", rectangle(name + "_strip", fabric, 12 * cm, long))
    names = ["front", "top", "back"]
    seam(name + "_r", [right.edge(n) for n in names], strip.right, allowance = 1 * cm)
    seam(name + "_l", [left.edge(n) for n in names], strip.left, allowance = 1 * cm)
    return struct(right = right, left = left, strip = strip)
shell, lining = cover("shell", canvas), cover("lining", cotton)
seam("hem", rim_of(shell.right.hem), rim_of(lining.right.hem), allowance = 1 * cm)
"#,
    );
    let layers = layers(&made, "hem");
    let mut pairs: Vec<_> = layers[0].iter().zip(&layers[1]).collect();
    pairs.sort();
    let wanted = [
        ("shell_left.hem", "lining_right.hem"),
        ("shell_right.hem", "lining_left.hem"),
        ("shell_strip.bottom", "lining_strip.bottom"),
        ("shell_strip.top", "lining_strip.top"),
    ];
    let pairs: Vec<_> = pairs
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    assert_eq!(pairs, wanted);
    assert_joined(&made);
}

#[test]
fn a_piece_can_be_sewn_into_a_rim() {
    let made = design(
        r#"
walls = [piece(n, rectangle(n, canvas, w * cm, 25 * cm)) for n, w in [("front", 30), ("right", 12), ("back", 30), ("left", 12)]]
for i in range(4):
    seam("side_%d" % i, walls[i].right, walls[(i + 1) % 4].left, allowance = 1 * cm)
base = piece("base", rectangle("base", canvas, 12 * cm, 30 * cm))
seam("base", rim_of(walls[0].bottom), base, allowance = 1 * cm)
"#,
    );
    let found = layers(&made, "base");
    assert_eq!(found[0][0], "front.bottom");
    assert!(
        ["base.left", "base.right"].contains(&found[1][0].as_str()),
        "{found:?}"
    );
    assert_joined(&made);
    let round = design(
        r#"
wall = piece("wall", rectangle("wall", canvas, pi * 20 * cm, 25 * cm))
seam("side", wall.right, wall.left, allowance = 1 * cm)
base = piece("base", circle("base", canvas, 10 * cm))
seam("base", rim_of(wall.bottom), base, allowance = 1 * cm)
"#,
    );
    assert_eq!(layers(&round, "base")[1].len(), 4);
    assert_joined(&round);
}

/// Unlike rims are not twisted against each other, whichever of their edges name them.
#[test]
fn the_corners_of_rims_meet() {
    let quilt = |top: &str, back: &str| {
        format!(
            r#"load("@blocks/copies.star", "grid")
square = rectangle("square", canvas, 10 * cm, 10 * cm)
rows = [[piece("s%d%d" % (r, c), square) for c in range(4)] for r in range(4)]
grid("top", rows)
half = rectangle("half", cotton, 20 * cm, 40 * cm)
left, right = piece("left", half), piece("right", half)
seam("middle", left.right, right.left, allowance = 1 * cm)
whole = piece("whole", rectangle("whole", cotton, 40 * cm, 40 * cm))
seam("edge", rim_of({top}), whole, rim_of({back}), allowance = 1 * cm)
"#
        )
    };
    for top in ["rows[0][0].bottom", "rows[0][2].bottom", "rows[2][3].right"] {
        for back in ["left.bottom", "right.bottom", "right.right"] {
            let made = design(&quilt(top, back));
            // Where the edges of each layer start that begin a side, along the seam.
            let sides: Vec<Vec<f64>> = made.seams["edge"]
                .layers
                .iter()
                .map(|layer| {
                    let mut walked = 0.0;
                    let mut out = Vec::new();
                    let mut last = String::new();
                    for run in &layer.runs {
                        if run.edge != last {
                            out.push(walked);
                        }
                        last.clone_from(&run.edge);
                        let panel = made.panel_of(&run.piece).expect("a panel");
                        walked += EdgeShape::new(panel, &panel.edges[&run.edge])
                            .expect("an edge")
                            .length_mm;
                    }
                    out
                })
                .collect();
            let is_met =
                |at: &f64, layer: &[f64]| layer.iter().any(|other| (at - other).abs() < 1.0);
            let whole = &sides[1];
            for layer in [&sides[0], &sides[2]] {
                let is_straight = whole.iter().all(|at| is_met(at, layer));
                assert!(is_straight, "{top}, {back}: {layer:?} {whole:?}");
            }
        }
    }
}

#[test]
fn a_rim_goes_on_over_darts_and_zips() {
    let made = design(
        r#"
cloth = panel("back", fabric = canvas, points = {"a": (0 * cm, 0 * cm), "b": (40 * cm, 0 * cm), "c": (40 * cm, 50 * cm), "d": (0 * cm, 50 * cm)},
    edges = {"hem": line("a", "b"), "right": line("b", "c"), "waist": line("c", "d"), "left": line("d", "a")},
    darts = {"dart": dart("waist", at = 10 * cm, width = 3 * cm, depth = 12 * cm)})
back, inside = piece("back", cloth), piece("inside", cloth, cotton)
one = zipper("one")
seam("zip_right", back.right, one.left, inside.left)
seam("zip_left", back.left, one.right, inside.right)
waist = rim_of(back.waist)
require("the waist", waist.length, equals = back.waist.length)
print(waist, rim_of(inside.hem))
"#,
    );
    assert!(made.requirements[0].miss().abs() < 1e-9);
}

#[test]
fn rims_that_cannot_be_are_explained() {
    for (source, says) in [
        (
            "rim_of(shell.front.right)",
            "sewn all along, so it lies on no rim",
        ),
        ("rim_of(shell.front)", "expected an edge of a piece"),
        (
            "rim_of([shell.front.top, shell.back.top])",
            "one edge of a piece",
        ),
        (
            "seam(\"x\", rim_of(shell.front.top), [lining.front.top, lining.back.top], allowance = 1 * cm)",
            "some layers are rims, and others lists of edges",
        ),
        (
            "seam(\"x\", rim_of(shell.front.top), rim_of(lining.front.top), but = \"top\", allowance = 1 * cm)",
            "a rim goes all around",
        ),
    ] {
        let found = error(&format!("{TUBE}\n{source}\n"));
        assert!(found.contains(says), "{source}: {found}");
    }
    let quilted = r#"
square = rectangle("square", canvas, 20 * cm, 20 * cm)
batting = material("batting", construction = "nonwoven", thickness = 4 * mm)
a, b, soft = piece("a", square), piece("b", square), piece("soft", square, batting)
seam("around", a, soft, b, but = "top", allowance = 1 * cm)
rim_of(soft.top)
"#;
    let found = error(quilted);
    assert!(found.contains("lies on or between the layers"), "{found}");
}

const PATCHWORK: &str = r#"load("@blocks/copies.star", "grid")
rows = [[piece("p%d%d" % (r, c), rectangle("p%d%d" % (r, c), cotton, 10 * cm, 10 * cm)) for c in range(3)] for r in range(3)]
grid("top", rows)
backing = piece("backing", rectangle("backing", cotton, 30 * cm, 30 * cm))
"#;

/// That each edge of the backing lies on the same side of the patchwork. One of them is turned over, so left is on right.
fn assert_square(design: &Design, layers_at: [usize; 2]) {
    let layers = layers(design, "edge");
    let [top, backing] = layers_at.map(|i| &layers[i]);
    for (i, edge) in backing.iter().enumerate() {
        let side = match edge.rsplit('.').next().expect("an edge") {
            "left" => "right",
            "right" => "left",
            other => other,
        };
        assert!(top[3 * i].ends_with(side), "{} on {edge}", top[3 * i]);
    }
}

/// A wall without corners is the first layer, and the two others still lie on each other.
#[test]
fn rims_meet_when_the_first_one_has_no_corners() {
    let made = design(
        &(PATCHWORK.to_owned()
            + r#"
wall = piece("wall", rectangle("wall", canvas, 120 * cm, 10 * cm))
seam("join", wall.left, wall.right, allowance = 1 * cm)
seam("edge", rim_of(wall.bottom), rim_of(rows[0][0].bottom), layer(backing, face = "up"), allowance = 1 * cm)
"#),
    );
    assert_square(&made, [1, 2]);
}

/// Whichever patch names the rim, the lower edge of the backing lies on that of the patchwork.
#[test]
fn rims_lie_with_their_grain() {
    for patch in [
        "rows[0][0].bottom",
        "rows[0][1].bottom",
        "rows[1][2].right",
        "rows[2][1].top",
    ] {
        let source =
            format!("{PATCHWORK}seam(\"edge\", rim_of({patch}), backing, allowance = 1 * cm)\n");
        assert_square(&design(&source), [0, 1]);
    }
}
