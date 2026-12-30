//! The examples, and ways to break a pouch whose pattern is drawn by hand.

mod common;

use common::{evaluate, example};
use seamwright_core::{Code, Diagnostic, EdgeShape, Notch, Severity, check, patterns};
use seamwright_lang::compile;

const POUCH: &str = include_str!("designs/pouch.star");

fn problems(source: &str) -> Vec<Diagnostic> {
    match evaluate("pouch.star", source) {
        Ok(design) => {
            let found = check(&design).into_iter();
            found.filter(|d| d.severity != Severity::Note).collect()
        }
        Err(diagnostic) => vec![diagnostic],
    }
}

#[test]
fn the_examples_have_no_problems() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let files = std::fs::read_dir(folder).expect("the examples");
    let mut count = 0;
    for file in files {
        let path = file.expect("a file").path();
        let source = std::fs::read_to_string(&path).expect("a design");
        for run in compile(path.to_str().expect("a plain path"), &source) {
            let design = run.design.expect("the example runs");
            let mut found = check(&design);
            found.retain(|d| d.severity != Severity::Note);
            assert_eq!(found, [], "{} {:?}", path.display(), design.size);
            count += 1;
        }
    }
    assert!(count > 5, "one design for each, and for each size");
}

/// The lengths match in each of these, but the wrong parts of the edges meet.
#[test]
fn wrong_joins_with_right_lengths_are_reported() {
    let swapped = POUCH.replace(
        "[back.box_l_side, front.box_r_side]",
        "[front.box_r_side, back.box_l_side]",
    );
    let found = problems(&swapped);
    let loose = found.iter().filter(|d| d.code == Code::LooseJoint).count();
    assert_eq!(loose, 2, "once for the shell and once for the lining");
    let expected = [Code::LooseJoint, Code::CornersApart, Code::CannotSew];
    let is_expected = |d: &Diagnostic| expected.contains(&d.code);
    assert!(found.iter().all(is_expected), "{found:#?}");

    let reversed = example("cushion")
        .replace("lower.left.part(both, 1)", "lower.left.part(0, 1 - both)")
        .replace("lower.left.part(0, both)", "lower.left.part(1 - both, 1)");
    let found = problems(&reversed);
    let is_expected = |d: &Diagnostic| [Code::SeamJump, Code::CornersApart].contains(&d.code);
    assert!(found.iter().all(is_expected), "{found:#?}");
    let jump = "back_lower.left jumps from 0 to 100";
    assert!(found.iter().any(|d| d.message.contains(jump)), "{found:#?}");
}

#[test]
fn an_arc_is_round_and_no_longer_than_a_quarter_circle() {
    let circle = |radius: &str| {
        let source = format!(
            r#"
f = material("f", construction = "woven", usable_width = 1 * m)
panel("disk", fabric = f, points = {{"a": (0 * mm, 0 * mm), "b": (30 * mm, 30 * mm), "c": (0 * mm, 30 * mm)}},
    edges = {{"round": arc("a", "b", radius = {radius}), "top": line("b", "c"), "left": line("c", "a")}})
"#
        );
        evaluate("disk.star", &source)
    };
    let design = circle("30 * mm").expect("a quarter circle");
    let panel = &design.panels["disk"];
    let round = EdgeShape::new(panel, &panel.edges["round"]).expect("an edge");
    assert!((round.length_mm - 30.0 * std::f64::consts::FRAC_PI_2).abs() < 0.02);
    let (middle, _) = round.at(0.5);
    // Around a center 30 mm above its start.
    let from_center = middle.x.hypot(middle.y - 30.0);
    assert!((from_center - 30.0).abs() < 0.02, "{from_center}");

    let short = circle("2 * cm").expect_err("the ends are too far apart");
    assert!(short.message.contains("round"), "{}", short.message);
}

/// The front's sides are sewn in three parts, and a mark shows where each one starts.
#[test]
fn partial_seams_are_marked_where_they_start() {
    let design = evaluate("cushion.star", &example("cushion")).expect("the example runs");
    let all = patterns(&design);
    let front = all.iter().find(|p| p.name == "front").expect("the front");
    // The back pieces are 285 mm high, so they end 165 mm from the far side.
    for height in [165.0, 285.0] {
        for x in [-15.0, 465.0] {
            let at = |n: &&Notch| (n.outer.x - x).abs() < 0.01 && (n.outer.y - height).abs() < 0.01;
            let count = front.notches.iter().filter(at).count();
            assert_eq!(count, 1, "{x} {height}");
        }
    }
}

/// The shell and the lining have one outline, so one pattern serves for all four pieces.
#[test]
fn one_outline_is_one_pattern() {
    let design = evaluate("pouch.star", POUCH).expect("the pouch runs");
    let [pattern] = &patterns(&design)[..] else {
        panic!("one pattern");
    };
    // 28 x 18 cm on the sewing line, with 1 cm on every side.
    let (width, height) = pattern.size_mm();
    assert!((width - 300.0).abs() < 1e-6 && (height - 200.0).abs() < 1e-6);
    assert_eq!(pattern.name, "lining + shell");
    let cuts: Vec<(&str, &str, usize)> = pattern
        .cuts
        .iter()
        .map(|c| (c.name.as_str(), c.material.as_str(), c.pieces.len()))
        .collect();
    assert_eq!(cuts, [("lining", "cotton", 2), ("shell", "canvas", 2)]);
}

/// Each edit breaks the pouch in one way, and only the code for that way may come back.
#[test]
fn each_mistake_is_reported_as_itself() {
    let cases: &[(&str, &str, &[Code])] = &[
        // Changes nothing that a check can see, and shows that an edit alone causes no report.
        (
            "fabric = fabric,\n        points",
            "fabric = canvas,\n        points",
            &[],
        ),
        (
            "line(\"top_r\", \"top_l\")",
            "line(\"top_r\", \"side_l\")",
            &[Code::OpenOutline],
        ),
        (
            "line(\"base_l\", \"base_r\")",
            "line(\"base_l\", \"base_x\")",
            &[Code::OpenOutline],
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
        ("width = 22 * cm", "width = 22", &[Code::Evaluation]),
        (
            "front.base, back.base,",
            "shape.base, back.base,",
            &[Code::Evaluation],
        ),
    ];
    for (from, to, expected) in cases {
        assert!(POUCH.contains(from), "the pouch no longer has {from:?}");
        let found = problems(&POUCH.replacen(from, to, 1));
        let mut codes: Vec<Code> = found.iter().map(|d| d.code).collect();
        codes.dedup();
        assert_eq!(codes, *expected, "{from:?} -> {to:?}\n{found:#?}");
    }
}

#[test]
fn every_problem_has_a_position() {
    let broken = POUCH.replace("equals = depth", "equals = 2 * depth");
    let found = problems(&broken);
    assert_eq!(found.len(), 1);
    let line = found[0].source.as_ref().expect("a place").line;
    let line = broken.lines().nth(line - 1).expect("a line");
    assert!(line.contains("finished depth"), "{line}");
}

/// The curves were measured again by a separate script, which gave these values.
#[test]
fn the_top_is_solved() {
    let design = evaluate("top.star", &example("top")).expect("the example runs");
    let solution = design.solution.as_ref().expect("a solution");
    assert!(solution.met && solution.undetermined.is_empty());
    let values: Vec<f64> = design.unknowns.iter().map(|u| u.value.value).collect();
    for (value, wanted) in values.iter().zip([141.93, 140.0, 143.05, -4.38]) {
        assert!((value - wanted).abs() < 0.01, "{values:?}");
    }
}

#[test]
fn a_solve_that_fails_says_what_is_in_the_way() {
    let good = example("top");
    let limit = good
        .replace(
            "between = (8 * cm, 20 * cm)",
            "between = (8 * cm, 14.5 * cm)",
        )
        .replace("between = (4 * cm, 24 * cm)", "between = (4 * cm, 12 * cm)");
    let found = problems(&limit);
    let message = &found[0].message;
    assert_eq!(found[0].code, Code::Unsolved);
    assert!(
        message.contains("\"sleeve cap height\" stops at its limit of 145 mm"),
        "{message}"
    );

    let conflict = good.clone()
        + "require(\"low cap\", cap, at_most = 12 * cm)\nrequire(\"slim sleeve\", sleeve_ease, at_most = 12 * cm)\n";
    let found = problems(&conflict);
    let message = &found[0].message;
    assert_eq!(found[0].code, Code::Unsolved);
    assert!(message.contains("\"low cap\""), "{message}");
    assert!(
        !message.contains("the head"),
        "the neckline has no part in it: {message}"
    );

    let loose = good + "spare = free(\"spare\", start = 1 * cm)\n";
    let codes: Vec<_> = problems(&loose).iter().map(|d| d.code).collect();
    assert_eq!(codes, [Code::Undetermined]);
}

/// The shoulder seam shows where the peak of the sleeve goes. Only the sleeve needs a mark.
#[test]
fn the_peak_of_a_sleeve_is_marked_and_the_shoulder_is_not() {
    let design = evaluate("top.star", &example("top")).expect("the example runs");
    let all = patterns(&design);
    let near = |name: &str, point: &str| {
        let at = design.panels[name].points[point];
        let pattern = all.iter().find(|p| p.name == name).expect("a pattern");
        let is_near = |n: &&Notch| n.outer.distance(at) < 14.0;
        pattern.notches.iter().filter(is_near).count()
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
