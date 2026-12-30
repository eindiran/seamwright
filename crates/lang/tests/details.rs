//! Stitching along lines.

mod common;

use common::evaluate;
use seamwright_core::{Code, Design, Diagnostic, Severity, check, layouts, patterns, worked_lines};

const START: &str = r#"load("@blocks/shapes.star", "rectangle")
load("@blocks/copies.star", "grid")
design("details")
canvas = material("canvas", construction = "woven", usable_width = 200 * cm, thickness = 0.5 * mm)
batting = material("batting", construction = "nonwoven", usable_width = 200 * cm, thickness = 3 * mm)
"#;

fn design(source: &str) -> Design {
    let source = START.to_owned() + source;
    evaluate("test.star", &source).unwrap_or_else(|e| panic!("{source}\n{e:?}"))
}

/// Without the notes.
fn findings(design: &Design) -> Vec<Diagnostic> {
    let found = check(design).into_iter();
    found.filter(|d| d.severity != Severity::Note).collect()
}

/// The rows go on over the patches of a quilt, as far apart as they should be, one through the middle.
#[test]
fn rows_go_over_all_that_lies_flat() {
    let made = design(
        r#"
rows = [[piece("s%d%d" % (r, c), rectangle("p%d%d" % (r, c), canvas, 10 * cm, 10 * cm)) for c in range(3)] for r in range(3)]
top = grid("top", rows)
whole = rectangle("whole", canvas, 30 * cm, 30 * cm)
back, pad = piece("back", whole), piece("pad", whole, batting)
edge = seam("edge", back, pad, rim_of(rows[0][0].bottom), kind = "bound", allowance = 0 * mm)
steps(top.steps + [stack([back, pad, rows[0][0]]), stitch(rows[0][0], parallel(5 * cm, 45 * deg)), sew(edge)])
"#,
    );
    assert_eq!(findings(&made), []);
    let layout = layouts(&made).remove(0);
    assert_eq!(layout.pieces.len(), 9);
    // How far each line is from the middle, across the rows.
    let all = layout.pieces.iter().flat_map(|(_, line)| line);
    let (mut low, mut high) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    for p in all {
        low = (low.0.min(p.x), low.1.min(p.y));
        high = (high.0.max(p.x), high.1.max(p.y));
    }
    let middle = (f64::midpoint(low.0, high.0), f64::midpoint(low.1, high.1));
    let mut long = 0.0;
    for line in &layout.stitching {
        for p in line {
            let away = ((p.x - middle.0) - (p.y - middle.1)).abs() / std::f64::consts::SQRT_2;
            let missed = (away / 50.0 - (away / 50.0).round()).abs();
            assert!(missed < 1e-6, "{away}");
        }
        long += line[0].distance(line[1]);
    }
    // The middle row is a diagonal of the square, and each next one 10 cm shorter.
    let diagonal = 300.0 * std::f64::consts::SQRT_2;
    let rows = (1..)
        .map(|i| diagonal - 100.0 * f64::from(i))
        .take_while(|row| *row > 0.0);
    let wanted = diagonal + 2.0 * rows.sum::<f64>();
    assert!((long - wanted).abs() < 0.5, "{long} {wanted}");
    let step = made.steps.iter().rev().nth(1).expect("the quilting");
    assert!(worked_lines(&made, &step.operation).len() >= 7);
    // The small patches are not cluttered with them.
    assert!(patterns(&made).iter().all(|p| p.marks.is_empty()));
}

/// Over a seam between a piece and its mirror image, each row goes on where it left off.
#[test]
fn rows_go_on_over_a_seam() {
    let made = design(
        r#"
half = outline("half", [go("low", right = 20 * cm), go("side", to = (15 * cm, 30 * cm)), go("top", x = 0 * cm), go("center")], fabric = canvas)
right, left = piece("right", half), piece("left", half, mirrored = True)
steps([sew(seam("center", right.center, left.center, allowance = 1 * cm)), stitch(right, parallel(4 * cm, 30 * deg))])
"#,
    );
    let lines = worked_lines(&made, &made.steps[1].operation);
    let at_seam = |piece: &str| -> Vec<f64> {
        let own = lines.iter().filter(|(on, _)| on == piece);
        let points = own.flat_map(|(_, lines)| lines.iter().flatten());
        let mut high: Vec<f64> = points.filter(|p| p.x.abs() < 1e-6).map(|p| p.y).collect();
        high.sort_by(f64::total_cmp);
        high
    };
    let (right, left) = (at_seam("right"), at_seam("left"));
    assert!(
        right.len() >= 6 && right.len() == left.len(),
        "{right:?} {left:?}"
    );
    assert!(
        right.iter().zip(&left).all(|(a, b)| (a - b).abs() < 1e-6),
        "{right:?} {left:?}"
    );
}

#[test]
fn stitching_waits_for_what_it_goes_through() {
    let source = |steps: &str| {
        format!(
            r#"
front = piece("front", rectangle("front", canvas, 60 * cm, 50 * cm))
pocket = piece("pocket", rectangle("pocket", canvas, 30 * cm, 18 * cm, marks = {{"divider": [(15 * cm, 0 * cm), (15 * cm, 18 * cm)], "dot": (3 * cm, 3 * cm)}}))
sides = edges(pocket, but = "top")
hem([pocket.top], depth = 2 * cm)
hem(sides, depth = 1 * cm, folds = 1)
hem(edges(front), depth = 1 * cm)
on = sew_on(pocket, onto = front, at = from_edge(front.bottom, 20 * cm), edges = sides)
ready, last = [work(pocket.top), work(sides)], [work(edges(front))]
steps({steps})
"#
        )
    };
    let found = |steps: &str| findings(&design(&source(steps)));
    assert_eq!(
        found("ready + [on, stitch(pocket, \"divider\")] + last"),
        []
    );
    for (steps, code, says) in [
        (
            "ready + [stitch(pocket, \"divider\"), on] + last",
            Code::StepOrder,
            "before step 4 sews it onto \"front\"",
        ),
        (
            "ready + [on, stitch(pocket, \"dot\")] + last",
            Code::StepOrder,
            "is a place",
        ),
        (
            "ready + [on, stitch(pocket, \"divide\")] + last",
            Code::UnknownName,
            "pocket.divide",
        ),
    ] {
        let found = found(steps);
        assert!(
            found[0].code == code && found[0].message.contains(says),
            "{found:?}"
        );
    }
    let noted = "ready + [stitch(pocket, \"divider\", note = \"for decoration\"), on] + last";
    assert_eq!(found(noted), []);
}

/// Quilting a closed cushion is not possible, and a tube is hard to reach into.
#[test]
fn stitching_needs_flat_work() {
    let made = design(
        r#"
square = rectangle("square", canvas, 40 * cm, 40 * cm)
a, b = piece("a", square), piece("b", square)
around = seam("around", a, b, allowance = 1 * cm, opening = (a.bottom.middle, 15 * cm))
steps([sew(around), turn(through = around), close(around), stitch(a, parallel(8 * cm))])
"#,
    );
    let found = findings(&made);
    assert!(
        found
            .iter()
            .any(|d| d.code == Code::CannotSew && d.message.contains("closed form")),
        "{found:?}"
    );
}
