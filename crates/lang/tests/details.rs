//! Stitching along lines, and what holds the work closed.

mod common;

use common::evaluate;
use seamwright_core::{
    Code, Design, Diagnostic, Point, Severity, check, cut_list, instructions, layouts, patterns,
    plan, worked_lines,
};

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

/// Two layers that are turned are stitched through from outside, as a placemat is, and not once they are stuffed. A tube is
/// hard to reach into.
#[test]
fn stitching_needs_flat_work() {
    let closed = |filled: &str| {
        let made = design(&format!(
            r#"
square = rectangle("square", canvas, 40 * cm, 40 * cm)
a, b = piece("a", square), piece("b", square)
around = seam("around", a, b, allowance = 1 * cm, opening = (a.bottom.middle, 15 * cm))
steps([sew(around), turn(through = around), {filled}close(around), stitch(a, parallel(8 * cm))])
"#
        ));
        findings(&made)
    };
    assert_eq!(closed(""), []);
    let found = closed("stuff(around, \"wool\"), ");
    let is_told = |d: &Diagnostic| d.code == Code::CannotSew && d.message.contains("is stuffed");
    assert!(found.iter().any(is_told), "{found:?}");
}

const POUCH: &str = r#"
wide = 24 * cm
front, back = [piece(n, rectangle(n, canvas, wide, 16 * cm)) for n in ["front", "back"]]
shape = outline("flap", [go("tip", right = wide, round = 3 * cm), go("side", up = 11 * cm), go("hinge", left = wide), go("left", round = 3 * cm)], fabric = canvas)
flap, under = piece("flap", shape), piece("under", shape, mirrored = True)
seam("around_flap", flap, under, but = "hinge", allowance = 1 * cm)
seam("hinge", back.top, layer(flap.hinge, face = "down"), layer(under.hinge, face = "up"), allowance = 1 * cm)
seam("sides", front, back, but = "top", allowance = 1 * cm)
hem(front.top, depth = 1 * cm)
first = [sew("around_flap"), turn(through = flap.hinge)]
last = [sew("hinge"), work(front.top), sew("sides"), turn(through = front.top)]
"#;

fn pouch(closure: &str, set: &str) -> Vec<String> {
    let steps = format!("steps([{set}] + first + last)\n");
    let made = design(&format!("{POUCH}{closure}\n{steps}"));
    findings(&made).into_iter().map(|d| d.message).collect()
}

#[test]
fn the_halves_of_a_closure_meet() {
    let snap = |one: &str, other: &str, how: &str| {
        let closure = format!(
            "s = closure(\"snap\", \"snap\", {one}, {other}, meet = (under.hinge, front.top){how})"
        );
        pouch(&closure, "attach(s)")
    };
    // 5 cm from the left side of the front, where the right side of the flap is when it is turned over.
    let one = "(under, (5 * cm, 2 * cm))";
    assert_eq!(snap(one, "(front, (5 * cm, 7 * cm))", ""), [""; 0]);
    assert_eq!(
        snap(one, "from_edge(front.top.at(-5 * cm), 9 * cm)", ""),
        [""; 0]
    );
    // A bag that is 4 cm deep takes that much of the flap.
    assert_eq!(
        snap(one, "(front, (5 * cm, 11 * cm))", ", apart = 4 * cm"),
        [""; 0]
    );
    for (other, how, says) in [
        (
            "(front, (5 * cm, 4 * cm))",
            "",
            "lie 30 mm apart: one is 90 mm from under.hinge, and the other one 120 mm from front.top",
        ),
        (
            "(front, (19 * cm, 7 * cm))",
            "",
            "lie 140 mm apart along the edges that meet",
        ),
        (
            "(front, (5 * cm, 7 * cm))",
            ", apart = 4 * cm",
            "lie 40 mm apart",
        ),
        (
            "(front, (5 * cm, 7 * cm))",
            ", size = (12 * cm, 2 * cm)",
            "reaches 15 mm beyond the edge",
        ),
    ] {
        let found = snap(one, other, how);
        assert!(
            found.len() == 1 && found[0].contains(says),
            "{other}{how}: {found:?}"
        );
    }
    // A tape still holds with most of its width.
    let tape = |away: &str| {
        snap(
            "(under, (12 * cm, 3 * cm))",
            &format!("(front, (12 * cm, {away}))"),
            ", size = (8 * cm, 2 * cm)",
        )
    };
    assert_eq!(tape("84 * mm"), [""; 0]);
    assert_eq!(tape("90 * mm").len(), 1);
}

#[test]
fn both_halves_of_a_closure_are_set() {
    let snap = "s = closure(\"snap\", \"snap\", from_edge(under.tip, 2 * cm), from_edge(front.top, 9 * cm), meet = (under.hinge, front.top))";
    assert_eq!(pouch(snap, "attach(s.one), attach(s.other)"), [""; 0]);
    for (set, says) in [
        ("attach(s.one)", "no step sets \"snap\" on front"),
        ("", "no step sets \"snap\" on under and front"),
        (
            "attach(s), attach(s.one)",
            "on \"under\" is set a second time",
        ),
    ] {
        let found = pouch(snap, set);
        assert!(
            found.len() == 1 && found[0].contains(says),
            "{set}: {found:?}"
        );
    }
    // Not every closure is closed in a way that the design knows.
    let free = "s = closure(\"snap\", \"snap\", from_edge(under.tip, 2 * cm), from_edge(front.top, 1 * cm))";
    assert_eq!(pouch(free, "attach(s)"), [""; 0]);
}

/// The fronts of a coat lie on each other with their right sides up.
#[test]
fn fronts_are_buttoned_over_each_other() {
    let coat = |away: &str, up: &str| {
        let made = design(&format!(
            r#"
half = outline("half", [go("low", right = 26 * cm), go("side", up = 50 * cm), go("high", left = 26 * cm), go("opening")], fabric = canvas)
right, left = piece("right", half), piece("left", half, mirrored = True)
seam("back", right.side, left.side, allowance = 1 * cm)
hem([p.edge(n) for p in [right, left] for n in ["low", "high", "opening"]], depth = 1 * cm)
button = closure("button", "20 mm button", (right, (15 * mm, 20 * cm)), (left, ({away}, {up})), meet = (right.opening, left.opening), lap = 3 * cm)
steps([sew("back"), work([p.edge(n) for p in [right, left] for n in ["low", "high", "opening"]]), attach(button)])
"#
        ));
        let told = instructions(&made).pop().expect("a step").text;
        assert!(
            told.contains("the buttonhole on right, and the button on left, each at its mark"),
            "{told}"
        );
        findings(&made)
    };
    assert_eq!(coat("15 * mm", "20 * cm"), []);
    assert_eq!(coat("25 * mm", "20 * cm").len(), 1);
    assert_eq!(coat("15 * mm", "22 * cm").len(), 1);
}

#[test]
fn hardware_is_counted_and_marked() {
    let made = design(&format!(
        "{POUCH}steps([attach(\"rivet\", to = front, at = (x * cm, 2 * cm)) for x in [4, 12, 20]] + first + last)\n"
    ));
    assert_eq!(findings(&made), []);
    assert!(cut_list(&made).iter().any(|line| line == "3 x rivet"));
    let front = patterns(&made)
        .into_iter()
        .find(|p| p.name.contains("front"));
    assert_eq!(front.expect("the front").marks.len(), 3);
    // A rivet needs a tool on both sides.
    let closed = design(
        r#"
square = rectangle("square", canvas, 40 * cm, 40 * cm)
a, b = piece("a", square), piece("b", square)
around = seam("around", a, b, allowance = 1 * cm, opening = (a.bottom.middle, 15 * cm))
steps([sew(around), turn(through = around), close(around), attach("rivet", to = a, at = (20 * cm, 20 * cm))])
"#,
    );
    assert!(
        findings(&closed)
            .iter()
            .any(|d| d.message.contains("set from both sides"))
    );
}

#[test]
fn slips_with_closures_are_explained() {
    for (line, says) in [
        (
            "closure(\"s\", \"snap\", from_edge(under.tip, 2 * cm), from_edge(front.top, 9 * cm), meet = (front.top, under.hinge))",
            "in the same order",
        ),
        (
            "closure(\"s\", \"snap\", from_edge(under.tip, 2 * cm), from_edge(front.top, 9 * cm), apart = 2 * cm)",
            "Give these as well",
        ),
        (
            "closure(\"s\", \"snap\", under, front)",
            "a place on a piece",
        ),
        (
            "closure(\"s\", \"snap\", (under, \"snap\"), (front, \"snap\"))",
            "has no mark",
        ),
        (
            "attach(closure(\"s\", \"snap\", (under, (3 * cm, 3 * cm)), (front, (3 * cm, 3 * cm))), to = front, at = (1 * cm, 1 * cm))",
            "knows where its halves go",
        ),
        ("attach(\"rivet\", to = front)", "say where it goes"),
    ] {
        let source = format!("{START}{POUCH}{line}\n");
        let found = evaluate("test.star", &source).expect_err(says).message;
        assert!(found.contains(says), "{line}: {found}");
    }
}

const SMOCKED: &str = r#"
yoke = piece("yoke", rectangle("yoke", canvas, 30 * cm, 12 * cm))
skirt = piece("skirt", rectangle("skirt", canvas, WIDE, 60 * cm))
folds = smock(skirt, 2 * cm, (14, 3), at = (1 * cm, UP))
waist = seam("waist", yoke.bottom, layer(skirt.top, ease = EASE), allowance = 1 * cm)
around = edges(yoke, but = "bottom") + edges(skirt, but = "top")
hem(around, depth = 1 * cm)
steps([folds, sew(waist), work(around)])
"#;

/// The edge beside the smocking gets shorter, and one that is far away does not.
#[test]
fn smocking_takes_up_the_edge_beside_it() {
    let found = |wide: &str, up: &str, ease: &str| {
        let source = SMOCKED
            .replace("WIDE", wide)
            .replace("UP", up)
            .replace("EASE", ease);
        findings(&design(&source))
            .into_iter()
            .map(|d| d.message)
            .collect::<Vec<_>>()
    };
    assert_eq!(found("58 * cm", "47 * cm", "28 / 30"), [""; 0]);
    // Far below the waist, the smocking leaves the edge as it is, and it is gathered.
    assert_eq!(found("58 * cm", "5 * cm", "28 / 30"), [""; 0]);
    let short = SMOCKED
        .replace("WIDE", "58 * cm")
        .replace("UP", "47 * cm")
        .replace("EASE", "0 * pct");
    let short = short.replace("30 * cm, 12 * cm", "58 * cm, 12 * cm");
    let short = findings(&design(&short));
    assert!(
        short.len() == 1
            && short[0]
                .message
                .contains("takes up 280 mm of skirt.top, which leaves 300 mm"),
        "{short:?}"
    );
    let over = found("50 * cm", "47 * cm", "20 / 30");
    assert!(
        over.iter()
            .any(|m| m.contains("reaches 70 mm beyond the edge")),
        "{over:?}"
    );
}

#[test]
fn patterns_of_smocking_are_checked() {
    let start = "a = piece(\"a\", rectangle(\"r\", canvas, 60 * cm, 60 * cm))\n";
    let made = design(&format!(
        "{start}s = smock(a, 1 * cm, (10, 5), lines = [[(0, 0), (1, 1)], [(1, 2), (0, 3)]], repeat = (2, 4))\nrequire(\"wide\", s.flat_width, equals = 19 * cm)\nrequire(\"high\", s.flat_height, equals = 19 * cm)\nrequire(\"less\", s.width, at_most = 14 * cm)\nrequire(\"lower\", s.height, equals = 9 * cm)\nsteps([s])\n"
    ));
    let missed: Vec<_> = made
        .requirements
        .iter()
        .filter(|r| r.miss() > r.within)
        .map(|r| &r.name)
        .collect();
    assert!(missed.is_empty(), "{missed:?}");
    for (call, says) in [
        (
            "smock(a, 1 * cm, (10, 5), lines = [[(0, 0), (1, 1)], [(1, 1), (0, 2)]], repeat = (2, 2))",
            "two lines go through the place",
        ),
        (
            "smock(a, 1 * cm, (10, 5), lines = [[(0, 0), (2, 0)]], repeat = (2, 2))",
            "two lines go through the place",
        ),
        (
            "smock(a, 1 * cm, (10, 5), lines = [[(0, 0)]], repeat = (2, 2))",
            "a line as a list of places",
        ),
        ("smock(a, 1 * cm, (10, 5), repeat = (2, 2))", "go together"),
        ("smock(a, 1 * cm, (1.5, 5))", "a whole number from 1 to 200"),
    ] {
        let found = evaluate("test.star", &format!("{START}{start}{call}\n"))
            .expect_err(says)
            .message;
        assert!(found.contains(says), "{call}: {found}");
    }
}

/// The plain ends of an edge that is smocked in its middle keep their length, so its notches lie where the smocking begins
/// and ends. A seam beside the smocking loses nothing.
#[test]
fn notches_lie_beside_the_smocking() {
    let made = design(
        r#"
wide = piece("wide", rectangle("wide", canvas, 44 * cm, 9 * cm))
one, two, three = [piece(n, rectangle(n, canvas, w * cm, 15 * cm)) for n, w in [("one", 12), ("two", 10), ("three", 12)]]
seam("j1", one.right, two.left, allowance = 1 * cm)
seam("j2", two.right, three.left, allowance = 1 * cm)
folds = smock(wide, 1 * cm, (10, 4))
seam("long", [one.bottom, two.bottom, three.bottom], layer(wide.top, ease = folds.width / (34 * cm)), allowance = 1 * cm)
band = piece("band", rectangle("band", canvas, 12 * cm, 5 * cm))
seam("beside", band.top, wide.bottom.part(0, 12 / 44), allowance = 1 * cm)
finish([wide.left, wide.bottom, wide.right, one.left, one.top, two.top, three.top, three.right] + edges(band, but = "top"), "raw", allowance = 1 * cm)
steps([folds, sew("j1"), sew("j2"), sew("long"), sew("beside")])
"#,
    );
    assert_eq!(findings(&made), []);
    let all = patterns(&made);
    let wide = all
        .iter()
        .find(|p| p.cuts.iter().any(|c| c.pieces.contains(&"wide".to_owned())));
    let wide = wide.expect("the smocked piece");
    let top = wide
        .notches
        .iter()
        .filter(|n| n.at.y > 80.0)
        .map(|n| n.at.x);
    let mut top: Vec<f64> = top.collect();
    top.sort_by(f64::total_cmp);
    for joint in [120.0, 320.0] {
        assert!(
            top.iter().any(|x| (x - joint).abs() < 0.01),
            "{joint}: {top:?}"
        );
    }
}

/// Smocking is a step, which comes once, and before the seam that needs the shorter edge.
#[test]
fn smocking_is_not_forgotten() {
    let source = |steps: &str| {
        format!(
            r#"
yoke = piece("yoke", rectangle("yoke", canvas, 30 * cm, 12 * cm))
skirt = piece("skirt", rectangle("skirt", canvas, 58 * cm, 60 * cm))
folds = smock(skirt, 2 * cm, (14, 3), at = (1 * cm, 47 * cm))
seam("waist", yoke.bottom, layer(skirt.top, ease = (folds.flat_width - folds.width) / yoke.bottom.length), allowance = 1 * cm)
finish(edges(yoke, but = "bottom") + edges(skirt, but = "top"), "raw", allowance = 1 * cm)
steps([{steps}])
"#
        )
    };
    assert_eq!(findings(&design(&source("folds, sew(\"waist\")"))), []);
    for (steps, says) in [
        ("sew(\"waist\")", "no step smocks \"skirt\""),
        ("sew(\"waist\"), folds", "is smocked after seam \"waist\""),
        ("folds, folds, sew(\"waist\")", "a second time"),
    ] {
        let found = findings(&design(&source(steps)));
        assert!(
            found.len() == 1 && found[0].message.contains(says),
            "{found:?}"
        );
    }
    let forgotten = design(&source("sew(\"waist\")"));
    let planned = plan(&forgotten).unwrap();
    assert_eq!(planned.steps[0].written(&forgotten), "smock(skirt, ...)");
    assert_eq!(planned.findings, []);
}

/// A pocket lies on the front as wide as it is with its pleats folded, also when it is turned over.
#[test]
fn a_pleated_pocket_is_placed_folded() {
    for (at, mirrored, low) in [
        ("(10 * cm, 5 * cm)", "False", 100.0),
        ("(10 * cm, 5 * cm)", "True", 100.0),
        ("from_edge(front.bottom, 5 * cm)", "False", 100.0),
    ] {
        let made = design(&format!(
            r#"
front = piece("front", rectangle("front", canvas, 30 * cm, 30 * cm))
folds = {{
    "one": pleat("bottom", at = 2 * cm, depth = 2 * cm, toward = "left", to = "top"),
    "two": pleat("bottom", at = 16 * cm, depth = 2 * cm, toward = "right", to = "top"),
}}
shape = outline("pocket", [go("bottom", right = 18 * cm), go("right", up = 15 * cm), go("top", x = 0 * cm), go("left")], fabric = canvas, pleats = folds)
pocket = piece("pocket", shape, mirrored = {mirrored})
others = edges(pocket, but = "top")
hem(pocket.top, depth = 2 * cm)
hem(others, depth = 1 * cm, folds = 1)
hem(edges(front), depth = 1 * cm)
steps([work(pocket.top), sew(pocket.pleats), work(others), sew_on(pocket, onto = front, at = {at}, edges = others), work(edges(front))])
"#
        ));
        assert_eq!(findings(&made), []);
        let all = patterns(&made);
        let mut marks = all.iter().flat_map(|pattern| &pattern.marks);
        let (_, line) = marks.find(|(name, _)| name == "pocket").expect("its place");
        let ends = |of: fn(&Point) -> f64| {
            let all = line.iter().map(of);
            all.fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)))
        };
        assert_eq!(ends(|p| p.x), (low, low + 100.0), "{at}: {line:?}");
        assert_eq!(ends(|p| p.y), (50.0, 200.0), "{at}: {line:?}");
    }
}
