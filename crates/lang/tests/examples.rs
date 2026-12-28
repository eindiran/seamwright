//! The examples, and ways to break one of them.

use std::path::Path;

use kurbo::{Point, Rect};
use seamwright_kernel::{
    EdgeShape, Notch, check, cut_patterns, fabric_layouts, layer_lengths, rings, seam_letters,
    signed_area,
};
use seamwright_lang::evaluate;
use seamwright_model::{Code, Diagnostic, Origin};

fn example(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name);
    std::fs::read_to_string(path).expect("the example exists")
}

fn problems(source: &str) -> Vec<Diagnostic> {
    match evaluate("pouch.star", source) {
        Ok(design) => check(&design),
        Err(diagnostic) => vec![diagnostic],
    }
}

#[test]
fn the_examples_have_no_problems() {
    for name in [
        "pouch.star",
        "cushion.star",
        "glasses_case.star",
        "top.star",
        "skirt.star",
        "shirt.star",
        "tote.star",
        "bunny.star",
        "dinosaur.star",
        "mask.star",
        "pencil_case.star",
    ] {
        assert_eq!(problems(&example(name)), [], "{name}");
    }
}

/// The lengths match in each of these, but the wrong parts of the edges meet.
#[test]
fn wrong_joins_with_right_lengths_are_reported() {
    let swapped = example("pouch.star").replace(
        "[back.box_l_side, front.box_r_side]",
        "[front.box_r_side, back.box_l_side]",
    );
    let found = problems(&swapped);
    let loose = found.iter().filter(|d| d.code == Code::LooseJoint).count();
    assert_eq!(loose, 2, "once for the shell and once for the lining");
    let is_expected = |d: &Diagnostic| [Code::LooseJoint, Code::CornersApart].contains(&d.code);
    assert!(found.iter().all(is_expected), "{found:#?}");

    let reversed = example("cushion.star")
        .replace("lower.left.part(both, 1)", "lower.left.part(0, 1 - both)")
        .replace("lower.left.part(0, both)", "lower.left.part(1 - both, 1)");
    let found = problems(&reversed);
    assert!(
        found.iter().any(|d| d.code == Code::SeamJump)
            && found
                .iter()
                .all(|d| [Code::SeamJump, Code::CornersApart].contains(&d.code)),
        "{found:#?}"
    );
    assert!(
        found
            .iter()
            .any(|d| d.message.contains("back_lower.left jumps from 0 to 100"))
    );
}

#[test]
fn marks_have_to_lie_on_their_panel() {
    let broken = example("glasses_case.star").replace("height - 2 * cm)}", "height + 2 * cm)}");
    let codes: Vec<_> = problems(&broken).iter().map(|d| d.code).collect();
    assert_eq!(codes, [Code::MarkOutside]);
}

#[test]
fn an_arc_is_round_and_no_longer_than_a_quarter_circle() {
    let design = evaluate("case.star", &example("glasses_case.star")).unwrap();
    let panel = &design.panels["outer"];
    let corner = EdgeShape::new(panel, &panel.edges["corner_r"]).unwrap();
    // A quarter of a circle with a radius of 30 mm, around a center 30 mm in and up.
    assert!((corner.length_mm - 30.0 * std::f64::consts::FRAC_PI_2).abs() < 0.02);
    let (middle, _) = corner.at(0.5);
    let from_center = (middle.x - (110.0 - 30.0)).hypot(middle.y - 30.0);
    assert!((from_center - 30.0).abs() < 0.02, "{from_center}");

    let short = example("glasses_case.star").replace(
        "\"side_r\", radius = radius)",
        "\"side_r\", radius = 2 * cm)",
    );
    let found = problems(&short);
    assert_eq!(found[0].code, Code::Evaluation);
    assert!(
        found[0].message.contains("corner_r"),
        "{}",
        found[0].message
    );
}

/// The front and back of the case differ only in the seams they meet, so they share a pattern.
#[test]
fn a_seam_across_side_seams_does_not_split_a_pattern() {
    let design = evaluate("case.star", &example("glasses_case.star")).unwrap();
    let patterns = cut_patterns(&design);
    let outer = patterns.iter().find(|p| p.panel == "outer").unwrap();
    assert_eq!(outer.pieces, ["outer_back", "outer_front"]);
}

/// The front's sides are sewn in three parts, and a mark shows where each one starts.
#[test]
fn partial_seams_are_marked_where_they_start() {
    let design = evaluate("cushion.star", &example("cushion.star")).unwrap();
    let front = cut_patterns(&design)
        .into_iter()
        .find(|p| p.panel == "front")
        .unwrap();
    // The back pieces are 285 mm high, so they end 165 mm from the far side.
    for height in [165.0, 285.0] {
        for x in [-15.0, 465.0] {
            let at = |n: &Notch| (n.outer.x - x).abs() < 0.01 && (n.outer.y - height).abs() < 0.01;
            assert_eq!(
                front.notches.iter().filter(|n| at(n)).count(),
                1,
                "{x} {height}"
            );
        }
    }
}

#[test]
fn the_pouch_prints_two_patterns_for_four_pieces() {
    let design = evaluate("pouch.star", &example("pouch.star")).unwrap();
    let patterns = cut_patterns(&design);
    let pieces: Vec<_> = patterns.iter().map(|p| p.pieces.join(" ")).collect();
    assert_eq!(
        pieces,
        ["lining_back lining_front", "shell_back shell_front"]
    );
    for pattern in &patterns {
        // 28 x 18 cm on the sewing line, with 1 cm on every side.
        let (width, height) = pattern.size_mm();
        assert!(
            (width - 300.0).abs() < 1e-6 && (height - 200.0).abs() < 1e-6,
            "{width} {height}"
        );
    }
}

#[test]
fn assumptions_are_kept_for_the_user() {
    let design = evaluate("pouch.star", &example("pouch.star")).unwrap();
    let assumed: Vec<_> = design
        .inputs
        .iter()
        .filter(|(_, input)| matches!(input.origin, Origin::Assumed { .. }))
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(assumed, ["base depth"]);
}

/// Each edit breaks the pouch in one way, and only the code for that way may come back.
#[test]
fn each_mistake_is_reported_as_itself() {
    let good = example("pouch.star");
    let cases: &[(&str, &str, &[Code])] = &[
        (
            "line(\"top_r\", \"top_l\")",
            "line(\"top_r\", \"side_l\")",
            &[Code::OpenOutline],
        ),
        (
            "fabric = fabric,\n        points",
            "fabric = canvas,\n        points",
            &[],
        ),
        (
            "line(\"base_l\", \"base_r\")",
            "line(\"base_l\", \"base_x\")",
            &[Code::UnknownName],
        ),
        (
            "equals = height)",
            "equals = height + 1 * cm)",
            &[Code::UnmetRequirement],
        ),
        (
            "usable_width = 145 * cm",
            "usable_width = 29 * cm",
            &[Code::WiderThanFabric],
        ),
        (
            "    usable_width = 145 * cm,\n",
            "",
            &[Code::UnknownProperty],
        ),
        (
            "base_opening = (30 * pct, 70 * pct)",
            "base_opening = (70 * pct, 30 * pct)",
            &[Code::Evaluation],
        ),
        ("    sew(\"top_back\"),\n", "", &[Code::StepOrder]),
        ("    close(\"lining_base\"),\n", "", &[Code::StepOrder]),
        (
            "    press(\"top_back\"),\n",
            "    press(\"top_bakc\"),\n",
            &[Code::UnknownName],
        ),
        (
            "    turn(through = \"lining_base\"),\n    close(\"lining_base\"),\n",
            "    close(\"lining_base\"),\n    turn(through = \"lining_base\"),\n",
            &[Code::NoWayToTurn; 2],
        ),
        (
            "    turn(through = \"lining_base\"),\n",
            "",
            &[Code::NoWayToTurn],
        ),
        (
            "shell_back.top, lining_back.top,",
            "shell_back.top, lining_front.top,",
            &[
                Code::CornersApart,
                Code::UnfinishedEdge,
                Code::EdgeUsedTwice,
            ],
        ),
        (
            "seam(\"top_front\", shell_front.top, lining_front.top,",
            "seam(\"top_front\", shell_front.top, layer(lining_front.top, ease = 5 * pct),",
            &[Code::SeamLength],
        ),
        (
            "width = given(\"finished width\", 22 * cm",
            "width = given(\"finished width\", 22",
            &[Code::Evaluation],
        ),
        (
            "front.base, back.base,",
            "shape.base, back.base,",
            &[Code::Evaluation],
        ),
    ];
    for (from, to, expected) in cases {
        assert!(good.contains(from), "the pouch no longer has {from:?}");
        // `fabric = canvas` changes nothing that a check can see, and shows that an edit alone
        // does not cause a report.
        let broken = good.replacen(from, to, 1);
        let mut codes: Vec<_> = problems(&broken).iter().map(|d| d.code).collect();
        codes.dedup();
        let mut expected = expected.to_vec();
        expected.dedup();
        assert_eq!(
            codes,
            expected,
            "{from:?} -> {to:?}\n{:#?}",
            problems(&broken)
        );
    }
}

#[test]
fn every_problem_has_a_position() {
    let broken = example("pouch.star").replace("equals = depth", "equals = 2 * depth");
    let found = problems(&broken);
    assert_eq!(found.len(), 1);
    let line = found[0].source.as_ref().unwrap().line;
    assert!(
        broken
            .lines()
            .nth(line - 1)
            .unwrap()
            .contains("finished depth")
    );
}

/// The curves were measured again by a separate script, which gave these values.
#[test]
fn the_top_is_solved() {
    let design = evaluate("top.star", &example("top.star")).unwrap();
    let solution = design.solution.as_ref().unwrap();
    assert!(solution.met && solution.undetermined.is_empty());
    let values: Vec<f64> = design.unknowns.iter().map(|u| u.value.value).collect();
    for (value, wanted) in values.iter().zip([156.12, 140.0, 145.00, -5.24]) {
        assert!((value - wanted).abs() < 0.01, "{values:?}");
    }
}

#[test]
fn a_solve_that_fails_says_what_is_in_the_way() {
    let good = example("top.star");
    let limit = good
        .replace(
            "between = (8 * cm, 20 * cm)",
            "between = (8 * cm, 14.5 * cm)",
        )
        .replace("between = (4 * cm, 24 * cm)", "between = (4 * cm, 12 * cm)");
    let found = problems(&limit);
    assert_eq!(found[0].code, Code::Unsolved);
    let message = &found[0].message;
    assert!(
        message.contains("\"sleeve cap height\" stops at its limit of 145 mm"),
        "{message}"
    );

    let conflict = good.clone()
        + "require(\"low cap\", cap, at_most = 12 * cm)\nrequire(\"slim sleeve\", sleeve_ease, at_most = 12 * cm)\n";
    let found = problems(&conflict);
    assert_eq!(found[0].code, Code::Unsolved);
    assert!(
        found[0].message.contains("\"low cap\""),
        "{}",
        found[0].message
    );
    assert!(
        !found[0].message.contains("the head"),
        "the neckline has no part in it: {}",
        found[0].message
    );

    let loose = good + "spare = free(\"spare\", start = 1 * cm)\n";
    let codes: Vec<_> = problems(&loose).iter().map(|d| d.code).collect();
    assert_eq!(codes, [Code::Undetermined]);
}

/// The shoulder seam shows where the peak of the sleeve goes. Only the sleeve needs a mark.
#[test]
fn the_peak_of_a_sleeve_is_marked_and_the_shoulder_is_not() {
    let design = evaluate("top.star", &example("top.star")).unwrap();
    let patterns = cut_patterns(&design);
    let near = |panel: &str, point: &str| {
        let at = design.panels[panel].points[point];
        let pattern = patterns.iter().find(|p| p.panel == panel).unwrap();
        let distance = |n: &&Notch| (n.outer.x - at.x_mm).hypot(n.outer.y - at.y_mm);
        pattern
            .notches
            .iter()
            .filter(|n| distance(n) < 14.0)
            .count()
    };
    assert_eq!(near("sleeve", "peak"), 1);
    assert_eq!((near("front", "tip_l"), near("back", "tip_r")), (0, 0));
}

#[test]
fn an_unknown_starts_between_its_limits() {
    let found = problems("a = free(\"a\", start = 3 * cm, between = (4 * cm, 5 * cm))\n");
    assert!(
        found[0].message.contains("between its limits"),
        "{}",
        found[0].message
    );
}

/// The points that a seam brings together lie along the whole of each layer, in its order. Mirrored
/// pieces are turned over, so every ring runs counterclockwise.
#[test]
fn rings_have_points_along_every_seam() {
    for name in ["pouch.star", "top.star", "skirt.star", "mask.star"] {
        let design = evaluate(name, &example(name)).expect("the example runs");
        let (all, seams) = rings(&design, 10.0);
        for ring in &all {
            let points = ring.points.iter();
            let points: Vec<_> = points.map(|p| kurbo::Point::new(p.x_mm, p.y_mm)).collect();
            assert!(signed_area(&points) > 0.0, "{name}: {}", ring.piece);
            assert_eq!(ring.points.len(), ring.edges.len());
        }
        assert_eq!(seams.len(), design.seams.len());
        for (seam, along) in &seams {
            let others = layer_lengths(&design, &design.seams[seam]);
            let first = others.first().map(|l| (0, l.first_mm));
            let others = others.iter().map(|l| (l.layer, l.actual_mm));
            for (layer, known) in first.into_iter().chain(others) {
                let places: Vec<(usize, usize)> =
                    along.places.iter().map(|row| row[layer]).collect();
                // A seam goes on over a joint between two pieces, and over the mouth of a dart.
                let is_along = |pair: &&[(usize, usize)]| {
                    let (ring, count) = (&all[pair[0].0], all[pair[0].0].points.len());
                    let (from, to) = (pair[0].1, pair[1].1);
                    let ahead = (to + count - from) % count;
                    let (from, steps) = if ahead <= count / 2 {
                        (from, ahead)
                    } else {
                        (to, count - ahead)
                    };
                    let mut edges = (0..steps).map(|k| &ring.edges[(from + k) % count]);
                    pair[0].0 == pair[1].0 && edges.all(|e| *e == ring.edges[from])
                };
                let step = |pair: &[(usize, usize)]| {
                    let [a, b] = [pair[0], pair[1]].map(|(ring, i)| all[ring].points[i]);
                    (a.x_mm - b.x_mm).hypot(a.y_mm - b.y_mm)
                };
                let steps = || places.windows(2);
                let length: f64 = steps().filter(is_along).map(step).sum();
                let joints = steps().filter(|pair| !is_along(pair));
                let short = joints.map(|_| 14.0).sum::<f64>() + 0.01 * known + 1.0;
                let off = known - length;
                assert!(
                    (-1.0..=short).contains(&off),
                    "{name}: {seam} is off by {off} mm"
                );
            }
        }
    }
}

/// The gap to turn the toy through is in the left side only. Both sides have one pattern, and the
/// notches that they do not share have the letter of their seam.
#[test]
fn a_mirrored_pair_is_printed_once() {
    let design = evaluate("test.star", &example("dinosaur.star")).expect("it runs");
    let patterns = cut_patterns(&design);
    let side = patterns.iter().find(|p| p.title == "side").expect("a side");
    assert_eq!((side.pieces.len(), side.mirrored.len()), (2, 1));
    let letters = seam_letters(&design);
    let (left, right) = (
        &letters["belly_under_tail_left"],
        &letters["belly_under_tail_right"],
    );
    let mut own: Vec<&String> = side.own_notches.iter().map(|(letter, _)| letter).collect();
    own.sort_unstable();
    assert_eq!(own, [left, left, right]);
    let marks: Vec<&str> = side.marks.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(marks, ["eye", "nostril", "eye_left / eye_right"]);
}

/// Every piece is on its fabric, and none lies on another.
#[test]
fn pieces_lie_side_by_side_on_the_fabric() {
    for name in ["dinosaur.star", "shirt.star", "tote.star", "skirt.star"] {
        let design = evaluate("test.star", &example(name)).expect("it runs");
        let layouts = fabric_layouts(&[(&design, &cut_patterns(&design))]);
        let count: usize = layouts.iter().map(|l| l.pieces.len()).sum();
        assert_eq!(count, design.pieces.len(), "{name}");
        for layout in &layouts {
            let boxes: Vec<Rect> = layout.pieces.iter().map(|p| around(&p.cut_line)).collect();
            for (i, a) in boxes.iter().enumerate() {
                let is_inside = a.x0 > -1e-6
                    && a.y0 > -1e-6
                    && a.x1 < layout.washed_mm.x + 1e-6
                    && a.y1 < layout.washed_mm.y + 1e-6;
                assert!(is_inside, "{name}: {a:?} on {layout:?}");
                let is_clear = |b: &Rect| a.intersect(*b).area() < 1e-6;
                assert!(boxes[i + 1..].iter().all(is_clear), "{name}: {a:?}");
            }
        }
    }
}

fn around(points: &[Point]) -> Rect {
    let first = Rect::from_points(points[0], points[0]);
    points.iter().fold(first, |all, p| all.union_pt(*p))
}

/// Canvas, lining, and batting of one outline are cut by one pattern, which has the notches and the letters
/// of all. A pocket across the fold does not make the halves differ.
#[test]
fn one_outline_is_one_pattern() {
    let design = evaluate("test.star", r#"
def cloth(name):
    return material(name, construction = "woven", usable_width = 1 * m, origin = given_by("test"))
canvas, cotton = cloth("canvas"), cloth("cotton")
def shape(name, fabric):
    return panel(name, fabric = fabric, fold = "center",
        points = {"a": (0 * cm, 0 * cm), "b": (12 * cm, 0 * cm), "c": (16 * cm, 30 * cm), "d": (0 * cm, 30 * cm)},
        edges = {"bottom": line("a", "b"), "side": line("b", "c"), "top": line("c", "d"), "center": line("d", "a")})
outer, inner = shape("outer", canvas), shape("inner", cotton)
front, back = piece("front", outer), piece("back", outer)
lf, lb = piece("lining_front", inner), piece("lining_back", inner)
pocket = piece("pocket", panel("pocket", fabric = cotton,
    points = {"a": (0 * cm, 0 * cm), "b": (10 * cm, 0 * cm), "c": (10 * cm, 10 * cm), "d": (0 * cm, 10 * cm)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")}))
hem([pocket.bottom, pocket.right, pocket.top, pocket.left], depth = 1 * cm, folds = 1)
for f, b, gap, name in [(front, back, None, "shell"), (lf, lb, (30 * pct, 70 * pct), "lining")]:
    seam(name + "_r", f.side_r, b.side_l, allowance = 1 * cm)
    seam(name + "_l", f.side_l, b.side_r, allowance = 1 * cm)
    seam(name + "_base", f.bottom, b.bottom, allowance = 1 * cm, opening = gap)
seam("rim_front", front.top, lf.top, allowance = 1 * cm)
seam("rim_back", back.top, lb.top, allowance = 1 * cm)
steps([work([pocket.bottom, pocket.right, pocket.top, pocket.left]),
    sew_on(pocket, onto = front, at = (-5 * cm, 10 * cm), edges = [pocket.left, pocket.bottom, pocket.right])])
"#).expect("it runs");
    let patterns = cut_patterns(&design);
    let find = |title: &str| {
        patterns
            .iter()
            .find(|p| p.title == title)
            .expect("a pattern")
    };
    let (outer, inner) = (find("outer"), find("inner"));
    assert_eq!((patterns.len(), outer.pieces.len()), (3, 2));
    assert!(outer.fold.is_some(), "{outer:?}");
    assert_eq!(inner.same_as.as_deref(), Some("outer"));
    assert_eq!(outer.twins[0].material, "cotton");
    assert_eq!(
        outer.all_pieces(),
        ["back", "front", "lining_back", "lining_front"]
    );
    // The gap is in the lining only.
    let letters = seam_letters(&design);
    assert_eq!(outer.openings[0].letters, [letters["lining_base"].clone()]);
    let gap = &letters["lining_base"];
    assert!(outer.own_notches.iter().any(|(letter, _)| letter == gap));
    let marks: Vec<&str> = outer.marks.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(marks, ["pocket, on front only"]);
}

/// A piece that is drawn as a half and printed whole has one letter and one name at the edge across the fold.
#[test]
fn an_edge_across_the_fold_is_named_once() {
    let design = evaluate("test.star", r#"
canvas = material("canvas", construction = "woven", usable_width = 1 * m, origin = given_by("test"))
half = panel("half", fabric = canvas, fold = "center",
    points = {"a": (0 * cm, 0 * cm), "b": (12 * cm, 0 * cm), "c": (16 * cm, 30 * cm), "d": (0 * cm, 30 * cm)},
    edges = {"bottom": line("a", "b"), "side": line("b", "c"), "top": line("c", "d"), "center": line("d", "a")})
front, back = piece("front", half), piece("back", half)
seam("base", front.bottom, back.bottom, allowance = 1 * cm)
finish([front.side_l, back.side_l, back.side_r, back.top, front.top], "serged")
hem(front.side_r, depth = 3 * cm)
"#).expect("it runs");
    let patterns = cut_patterns(&design);
    let front = patterns
        .iter()
        .find(|p| p.title == "front")
        .expect("a front");
    assert!(front.fold.is_none() && front.is_uneven, "{front:?}");
    let letter = &seam_letters(&design)["base"];
    let base = front.labels.iter().filter(|l| l.texts[0] == *letter);
    assert_eq!(base.count(), 1);
    let mut names: Vec<&str> = front.edges.iter().map(|e| e.names[0].as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["bottom", "side_l", "side_r", "top"]);
}
