//! Pieces: the fabric that each is cut from.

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
