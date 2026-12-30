//! Steps whose difficulty is known from sewing books and from practice, against their ratings.
//!
//! The expected ratings are for a typical home machine: a free arm that is 330 mm around, 170 mm from
//! the needle to the pillar, and 8 mm under the lifted foot.

mod common;

use common::{evaluate, example};
use seamwright_core::{Code, Design, Diagnostic, Severity, check, instructions};

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
enum Ease {
    Natural,
    Difficult,
    Impossible,
}

const START: &str = r#"
load("@blocks/shapes.star", "circle", "rectangle")
load("@blocks/bag.star", "bag")
load("@blocks/pocket.star", "patch_pocket")
def cloth(name, thickness):
    return material(name, construction = "woven", usable_width = 140 * cm, thickness = thickness)
canvas = cloth("canvas", 0.5 * mm)
def raw(edges):
    finish(edges, "raw", allowance = 5 * mm)
"#;

fn design(source: &str) -> Design {
    let design = evaluate("test.star", source).unwrap_or_else(|e| panic!("{e:?}"));
    let errors: Vec<_> = check(&design)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(errors, [], "a design that can be rated");
    design
}

/// How one step is rated, which is counted from 1 as in the instructions, and why. Step 0 is the making of the
/// straps.
fn rating(design: &Design, step: usize) -> (Ease, Vec<Diagnostic>) {
    let what = if step == 0 {
        "strap ".into()
    } else {
        format!("step {step}")
    };
    let is_it = |d: &Diagnostic| {
        let rest = d.message.strip_prefix(&what);
        rest.is_some_and(|rest| step == 0 || !rest.starts_with(|c: char| c.is_ascii_digit()))
    };
    let found = check(design).into_iter().filter(is_it);
    let found: Vec<Diagnostic> = found
        .filter(|d| matches!(d.code, Code::HardToSew | Code::CannotSew))
        .collect();
    let ease = match found.iter().any(|d| d.code == Code::CannotSew) {
        true => Ease::Impossible,
        false if found.is_empty() => Ease::Natural,
        false => Ease::Difficult,
    };
    (ease, found)
}

/// A tube of two rectangles, `around` wide in all and `long` high, with a hem at its upper end. The
/// hem is step 4.
fn tube(around: &str, long: &str, hem_depth: &str) -> String {
    format!(
        r#"{START}
a, b = [piece(n, rectangle(n, canvas, {around} / 2, {long})) for n in ["a", "b"]]
seam("one", a.right, b.left, allowance = 5 * mm)
seam("two", a.left, b.right, allowance = 5 * mm)
rim = [a.top, b.top]
hem(rim, depth = {hem_depth}, folds = 1)
raw([a.bottom, b.bottom])
steps([sew("one"), sew("two"), turn(through = a.top), work(rim)])
"#
    )
}

/// The top with its sleeves set into closed armholes, which is step 8 and 9.
fn closed_sleeves() -> String {
    let source = example("top");
    let start = source.find("seam(\"side_right\"").expect("the side seams");
    let end = source[start..].find("require(").expect("what follows them") + start;
    let split = r#"
for s, sleeve, f, b in [("right", right, front.side_l, back.side_r), ("left", left, front.side_r, back.side_l)]:
    seam("side_" + s, f, b, allowance = 10 * mm)
    seam("under_" + s, sleeve.under_front, sleeve.under_back, allowance = 10 * mm)
"#;
    let source = format!("{}{split}{}", &source[..start], &source[end..]);
    let start = source.find("steps([").expect("the steps");
    let end = source[start..].find("\n])").expect("their end") + start + 3;
    let order = r#"steps([sew("shoulder_right"), sew("shoulder_left"), work([front.neck, back.neck])])
steps([sew("side_right"), sew("side_left"), sew("under_right"), sew("under_left")])
steps([sew("armhole_right"), sew("armhole_left"), turn(through = front.hem), work(right.cuff), work(left.cuff), work([front.hem, back.hem])])
"#;
    format!("{}{order}{}", &source[..start], &source[end..])
}

#[test]
#[expect(clippy::too_many_lines, reason = "one table of cases")]
fn steps_are_rated_as_sewers_know_them() {
    use Ease::{Difficult, Impossible, Natural};
    let two = |more: &str| {
        format!(
            "{START}\na, b = [piece(n, rectangle(n, canvas, 30 * cm, 30 * cm)) for n in [\"a\", \"b\"]]\n{more}"
        )
    };
    let hemmed = |shape: &str, edges: &str, depth: &str| {
        format!("{START}\np = piece(\"p\", {shape})\nhem([{edges}], depth = {depth}, folds = 1)\nraw([e for e in [{{}}] if False])\nsteps([work([{edges}])])\n").replace("raw([e for e in [{}] if False])\n", "")
    };
    let v_neck = r#"
p = piece("p", panel("p", fabric = canvas,
    points = {"a": (0 * cm, 0 * cm), "b": (40 * cm, 0 * cm), "c": (40 * cm, 40 * cm), "r": (28 * cm, 40 * cm), "v": (20 * cm, 26 * cm), "l": (12 * cm, 40 * cm), "d": (0 * cm, 40 * cm)},
    edges = {"low": line("a", "b"), "right": line("b", "c"), "sr": line("c", "r"), "nr": line("r", "v"), "nl": line("v", "l"), "sl": line("l", "d"), "left": line("d", "a")}))
raw([p.low, p.right, p.sr, p.sl, p.left])
hem([p.nr, p.nl], depth = 1 * cm)
steps([work([p.nr, p.nl])])
"#;
    let bag = |at: &str, height: &str| {
        format!(
            r#"{START}
shell = block("shell", bag, fabric = canvas, width = 30 * cm, height = {height}, depth = 10 * cm)
hem([shell.front.top, shell.back.top], depth = 2 * cm)
pocket = block("a", patch_pocket, fabric = canvas, onto = shell.front, at = (12 * cm, {at}), width = 14 * cm, height = 12 * cm)
steps(pocket.steps[:2] + shell.steps + [turn(through = shell.front.top)] + pocket.steps[2:] + [work([shell.front.top, shell.back.top])])
"#
        )
    };
    let strap = |width: &str, fold: &str, thickness: &str| {
        format!(
            "{START}\nfelt = cloth(\"felt\", {thickness})\ns = strap(\"s\", fabric = felt, width = {width}, length = 40 * cm, fold = \"{fold}\", ends = \"closed\")\np = piece(\"p\", rectangle(\"p\", canvas, 10 * cm, 10 * cm))\nraw(edges(p))\nsteps([manual(\"nothing\")])\n"
        )
    };
    let cases: Vec<(&str, String, usize, Ease, &str)> = vec![
        (
            "a straight seam",
            two(
                "seam(\"s\", a.right, b.left, allowance = 1 * cm)\nraw([a.top, a.left, a.bottom, b.top, b.right, b.bottom])\nsteps([sew(\"s\")])",
            ),
            1,
            Natural,
            "",
        ),
        (
            "two squares sewn all around",
            two(
                "seam(\"s\", [a.bottom, a.right, a.top, a.left], [b.bottom, b.left, b.top, b.right], allowance = 1 * cm, opening = (5 * pct, 20 * pct))\nsteps([sew(\"s\"), turn(through = \"s\"), close(\"s\")])",
            ),
            1,
            Natural,
            "",
        ),
        (
            "the hem of a napkin",
            hemmed(
                "rectangle(\"p\", canvas, 40 * cm, 40 * cm)",
                "p.bottom, p.right, p.top, p.left",
                "1 * cm",
            ),
            1,
            Natural,
            "",
        ),
        (
            "a sleeve that is sewn in flat",
            example("top"),
            4,
            Natural,
            "",
        ),
        (
            "a sleeve in a closed armhole",
            closed_sleeves(),
            8,
            Difficult,
            "curve against each other",
        ),
        (
            "the hem of a wide skirt",
            tube("90 * cm", "50 * cm", "2 * cm"),
            4,
            Natural,
            "",
        ),
        (
            "the hem of a child's sleeve",
            tube("22 * cm", "20 * cm", "1.5 * cm"),
            4,
            Difficult,
            "ring of 220 mm",
        ),
        (
            "the cuff of a doll",
            tube("9 * cm", "8 * cm", "0.5 * cm"),
            4,
            Impossible,
            "ring of 90 mm",
        ),
        (
            "a round tablecloth with a narrow hem",
            hemmed(
                "circle(\"p\", canvas, 60 * cm)",
                "p.ne, p.nw, p.sw, p.se",
                "1 * cm",
            ),
            1,
            Natural,
            "",
        ),
        (
            "a round cloth with a deep hem",
            hemmed(
                "circle(\"p\", canvas, 60 * cm)",
                "p.ne, p.nw, p.sw, p.se",
                "3 * cm",
            ),
            1,
            Difficult,
            "bunch up",
        ),
        (
            "a small round neckline with a hem",
            example_neck(),
            1,
            Impossible,
            "stretch",
        ),
        (
            "a hem into a V-neck",
            format!("{START}{v_neck}"),
            1,
            Impossible,
            "points inward",
        ),
        ("a pocket on a flat panel", example_pocket(), 3, Natural, ""),
        (
            "a pocket near the top of a closed bag",
            bag("18 * cm", "30 * cm"),
            9,
            Difficult,
            "inside a tube",
        ),
        (
            "a pocket at the bottom of a deep closed bag",
            bag("8 * cm", "45 * cm"),
            9,
            Difficult,
            "inside a tube of 800 mm around",
        ),
        (
            "a pocket on the closed body of a shirt",
            patch_in_a_tube("104 * cm", "65 * cm", "40 * cm"),
            4,
            Natural,
            "",
        ),
        (
            "a pocket low on a closed trouser leg",
            patch_in_a_tube("45 * cm", "90 * cm", "35 * cm"),
            4,
            Difficult,
            "inside a tube of 450 mm around, 550 mm from its opening",
        ),
        (
            "a patch on the knee of a closed child's leg",
            patch_in_a_tube("24 * cm", "50 * cm", "20 * cm"),
            4,
            Impossible,
            "inside a tube of 240 mm around",
        ),
        (
            "a label deep in a closed bottle bag",
            patch_in_a_tube("30 * cm", "35 * cm", "10 * cm"),
            4,
            Impossible,
            "inside a tube of 300 mm around",
        ),
        (
            "topstitching down the closed leg of trousers",
            topstitched_leg("57 * cm", "100 * cm"),
            3,
            Difficult,
            "inside a tube of 570 mm around",
        ),
        (
            "a round base of 9 cm across",
            round_base("4.5 * cm"),
            2,
            Difficult,
            "is a ring of 283 mm",
        ),
        (
            "a round base of 3 cm across",
            round_base("1.5 * cm"),
            2,
            Impossible,
            "is a ring of 94 mm",
        ),
        (
            "a round base of 40 cm across",
            round_base("20 * cm"),
            2,
            Natural,
            "",
        ),
        (
            "a closed cuff on a closed sleeve",
            closed_cuff(),
            3,
            Difficult,
            "is a ring of 180 mm",
        ),
        (
            "a zip in a small pouch that is closed already",
            zip_last("10 * cm"),
            4,
            Difficult,
            "a gap of 80 mm",
        ),
        (
            "a zip in a cushion that is closed already",
            zip_last("40 * cm"),
            4,
            Natural,
            "",
        ),
        (
            "a zip in a pencil case that is closed already",
            zip_last("25 * cm"),
            4,
            Difficult,
            "a gap of 200 mm",
        ),
        (
            "a label on a closed box bag with a gusset",
            label_on_a_box("5 * cm"),
            4,
            Difficult,
            "inside a tube of 380 mm around",
        ),
        (
            "a label at the top of a closed box bag",
            label_on_a_box("16 * cm"),
            4,
            Natural,
            "",
        ),
        (
            "a card pocket in a wallet that is sewn all around",
            wallet(),
            2,
            Impossible,
            "closed form with no opening",
        ),
        (
            "a patch on a finished cap",
            cap(),
            4,
            Difficult,
            "inside a tube of 523 mm",
        ),
        (
            "a rib neckband on a shirt",
            neckband("(10 * pct, 60 * pct)"),
            3,
            Natural,
            "",
        ),
        (
            "a woven band on a small round neckline",
            neckband("(0 * pct, 0 * pct)"),
            3,
            Difficult,
            "is a ring of 314 mm",
        ),
        (
            "a belt of two layers of thick leather",
            belt("3.5 * mm"),
            1,
            Impossible,
            "leather counts double",
        ),
        (
            "two layers of thin leather",
            belt("0.9 * mm"),
            1,
            Natural,
            "",
        ),
        (
            "a French seam in leather",
            belt("1.6 * mm").replace(
                "allowance = 3 * mm",
                "allowance = 12 * mm, kind = \"french\"",
            ),
            1,
            Impossible,
            "6.4 mm of fabric lie on each other",
        ),
        (
            "a line of quilting through a baby quilt",
            quilt("90 * cm", "2 * mm"),
            3,
            Natural,
            "",
        ),
        (
            "a line of quilting through the middle of a bed quilt",
            quilt("160 * cm", "4 * mm"),
            3,
            Difficult,
            "800 mm of the work lie to the right",
        ),
        (
            "a line of quilting through the middle of a comforter",
            quilt("260 * cm", "20 * mm"),
            3,
            Impossible,
            "the opening of the machine is 120 mm high",
        ),
        (
            "a patch in the middle of a tablecloth",
            patch_on_a_cloth("200 * cm", "0.3 * mm"),
            2,
            Natural,
            "",
        ),
        (
            "a patch in the middle of a fleece blanket",
            patch_on_a_cloth("200 * cm", "3 * mm"),
            2,
            Difficult,
            "to the right of the needle",
        ),
        (
            "a base with corners in a tall body",
            base_in_a_body("35 * cm"),
            2,
            Difficult,
            "350 mm of the work stand up",
        ),
        (
            "the side of a box cushion around its top",
            base_in_a_body("8 * cm"),
            2,
            Natural,
            "",
        ),
        (
            "the front of a cushion on a back with a zip in it",
            cushion_with_a_split_back(),
            2,
            Natural,
            "",
        ),
        (
            "a band low on a stiff basket",
            patch_in_a_tube("110 * cm", "50 * cm", "10 * cm").replace("0.5 * mm", "3 * mm"),
            4,
            Impossible,
            "of 3.0 mm fabric have to be pushed together",
        ),
        (
            "a pocket low on a closed coat",
            patch_in_a_tube("170 * cm", "100 * cm", "50 * cm").replace("0.5 * mm", "2 * mm"),
            4,
            Difficult,
            "of 2.0 mm fabric have to be pushed together",
        ),
        (
            "turning a fleece cushion through a gap of 10 cm",
            cushion("1.8 * mm", 100.0),
            2,
            Natural,
            "",
        ),
        (
            "turning a fleece cushion through a gap of 4 cm",
            cushion("1.8 * mm", 40.0),
            2,
            Difficult,
            "through 40 mm at seam \"around\"",
        ),
        (
            "turning a fleece cushion through a gap of 1 mm",
            cushion("1.8 * mm", 1.0),
            2,
            Impossible,
            "a bundle about",
        ),
        (
            "turning a cotton cushion through a gap of 4 cm",
            cushion("0.25 * mm", 40.0),
            2,
            Natural,
            "",
        ),
        (
            "stuffing a small cushion through a gap of 4 cm",
            cushion("0.25 * mm", 40.0),
            3,
            Natural,
            "",
        ),
        (
            "stuffing a cushion through a gap of 2 cm",
            cushion("0.25 * mm", 20.0),
            3,
            Difficult,
            "goes through 20 mm",
        ),
        (
            "turning the arm of a fleece toy",
            arm_in_a_seam("5 * cm", "1.8 * mm"),
            2,
            Natural,
            "",
        ),
        (
            "turning a finger of fleece",
            arm_in_a_seam("6 * mm", "1.8 * mm"),
            2,
            Impossible,
            "a bundle about 10 mm",
        ),
        (
            "a seam that catches a stuffed arm",
            arm_in_a_seam("5 * cm", "1.8 * mm"),
            5,
            Difficult,
            "is stuffed, and lies beside the needle",
        ),
        (
            "a body with stuffed arms turned through a wide gap",
            arm_in_a_seam("5 * cm", "1.8 * mm"),
            8,
            Natural,
            "",
        ),
        (
            "a tube of four narrow pieces, open all around",
            narrow_ring("6 * mm"),
            5,
            Difficult,
            "through 12 mm",
        ),
        (
            "an eye of felt with a radius of 9 mm",
            eye("9 * mm"),
            1,
            Difficult,
            "a radius of only 9 mm",
        ),
        (
            "an eye of felt with a radius of 2 mm",
            eye("2 * mm"),
            1,
            Impossible,
            "a radius of only 2 mm",
        ),
        ("a round patch of 8 cm", eye("4 * cm"), 1, Natural, ""),
        (
            "a zip between canvas and lining",
            example("pencil_case"),
            1,
            Natural,
            "",
        ),
        (
            "the side of a canvas case, over the end of its zip",
            example("pencil_case"),
            7,
            Difficult,
            "the folded end of \"closure\"",
        ),
        (
            "the side of the lining, beside the zip",
            example("pencil_case"),
            8,
            Natural,
            "",
        ),
        (
            "a hem over the felled seams of heavy jeans",
            tube("42 * cm", "50 * cm", "2 * cm")
                .replace("0.5 * mm", "0.85 * mm")
                .replace("folds = 1", "folds = 2")
                .replace(
                    "allowance = 5 * mm)\nseam",
                    "allowance = 10 * mm, kind = \"flat_felled\")\nseam",
                ),
            4,
            Difficult,
            "7.6 mm of fabric",
        ),
        (
            "a strap of heavy canvas on the hem of a bag",
            strap_on_a_hem("1.1 * mm"),
            4,
            Impossible,
            "12.1 mm of fabric",
        ),
        (
            "a strap of light canvas on the hem of a bag",
            strap_on_a_hem("0.5 * mm"),
            4,
            Difficult,
            "5.5 mm of fabric",
        ),
        (
            "a strap of cotton poplin on the hem of a bag",
            strap_on_a_hem("0.25 * mm"),
            4,
            Natural,
            "",
        ),
        (
            "a hem over the seams of a pair of jeans",
            tube("42 * cm", "50 * cm", "2 * cm").replace("0.5 * mm", "0.9 * mm"),
            4,
            Natural,
            "",
        ),
        (
            "the rim of a mat of two padded halves, which lie beside each other",
            padded_halves(4),
            8,
            Difficult,
            "5.2 mm of fabric",
        ),
        (
            "the same with half of the padding",
            padded_halves(2),
            8,
            Natural,
            "",
        ),
        (
            "an opening in the middle of one side",
            mat("30 * pct, 45 * pct"),
            3,
            Natural,
            "",
        ),
        (
            "an opening from one side into the next",
            mat("20 * pct, 35 * pct"),
            3,
            Difficult,
            "goes around a corner",
        ),
        (
            "a strap that is folded in four",
            strap("3 * cm", "in_four", "0.5 * mm"),
            0,
            Natural,
            "",
        ),
        (
            "a tube of 8 mm to turn",
            strap("8 * mm", "tube", "0.3 * mm"),
            0,
            Difficult,
            "right side out",
        ),
        (
            "a tube of 4 mm to turn",
            strap("4 * mm", "tube", "0.3 * mm"),
            0,
            Impossible,
            "right side out",
        ),
        (
            "four straps along one seam",
            straps_in_a_seam("[8, 16, 24, 32]"),
            1,
            Natural,
            "",
        ),
        (
            "four straps in one place",
            straps_in_a_seam("[18.5, 19, 19.5, 20]"),
            1,
            Impossible,
            "mm of fabric",
        ),
        (
            "two layers of batting between two of cotton",
            quilted(),
            1,
            Natural,
            "",
        ),
        (
            "a strap of thick felt in four",
            strap("4 * cm", "in_four", "3 * mm"),
            0,
            Impossible,
            "12.0 mm",
        ),
    ];
    let mut wrong = Vec::new();
    for (name, source, step, expected, says) in &cases {
        let (ease, why) = rating(&design(source), *step);
        let reasons: Vec<&str> = why.iter().map(|o| o.message.as_str()).collect();
        if ease != *expected || !(says.is_empty() || reasons.iter().any(|r| r.contains(says))) {
            wrong.push(format!(
                "{name}: {ease:?}, expected {expected:?} ({says}): {reasons:?}"
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} are rated otherwise:\n{}",
        wrong.len(),
        cases.len(),
        wrong.join("\n")
    );
}

/// A square of 12 cm on a closed tube, `up` from its lower end, which is sewn shut like a bag.
fn patch_in_a_tube(around: &str, long: &str, up: &str) -> String {
    format!(
        r#"{START}
a, b = [piece(n, rectangle(n, canvas, {around} / 2, {long})) for n in ["a", "b"]]
seam("around", [a.left, a.bottom, a.right], [b.right, b.bottom, b.left], allowance = 1 * cm)
patch = piece("patch", rectangle("patch", canvas, 8 * cm, 12 * cm))
raw([a.top, b.top, patch.left, patch.bottom, patch.right, patch.top])
steps([sew("around"), turn(through = a.top), work([patch.left, patch.bottom, patch.right, patch.top])])
steps([sew_on(patch, onto = a, at = ({around} / 4 - 4 * cm, {up}), edges = [patch.left, patch.bottom, patch.right, patch.top])])
"#
    )
}

fn topstitched_leg(around: &str, long: &str) -> String {
    format!(
        r#"{START}
a, b = [piece(n, rectangle(n, canvas, {around} / 2, {long})) for n in ["a", "b"]]
seam("inseam", a.left, b.right, allowance = 1 * cm)
seam("side", a.right, b.left, allowance = 1 * cm)
raw([a.top, b.top, a.bottom, b.bottom])
steps([sew("inseam"), sew("side"), topstitch("side"), turn(through = a.top)])
"#
    )
}

fn round_base(radius: &str) -> String {
    format!(
        r#"{START}
body = piece("body", rectangle("body", canvas, {radius} * 6.283185307, 15 * cm))
base = piece("base", circle("base", canvas, {radius}))
seam("tube", body.right, body.left, allowance = 5 * mm)
seam("base", body.bottom, [base.se, base.sw, base.nw, base.ne], allowance = 5 * mm)
raw(body.top)
steps([sew("tube"), sew("base"), turn(through = body.top)])
"#
    )
}

fn closed_cuff() -> String {
    format!(
        r#"{START}
sleeve = piece("sleeve", rectangle("sleeve", canvas, 18 * cm, 20 * cm))
cuff = piece("cuff", rectangle("cuff", canvas, 18 * cm, 5 * cm))
seam("under", sleeve.right, sleeve.left, allowance = 5 * mm)
seam("cuff_ring", cuff.right, cuff.left, allowance = 5 * mm)
seam("wrist", sleeve.bottom, cuff.top, allowance = 5 * mm)
raw([sleeve.top, cuff.bottom])
steps([sew("under"), sew("cuff_ring"), sew("wrist"), turn(through = sleeve.top)])
"#
    )
}

fn zip_last(width: &str) -> String {
    format!(
        r#"{START}
a, b = [piece(n, rectangle(n, canvas, {width}, {width})) for n in ["a", "b"]]
seam("top", a.top, b.top, allowance = 1 * cm, opening = (10 * pct, 90 * pct))
seam("around", [a.left, a.bottom, a.right], [b.right, b.bottom, b.left], allowance = 1 * cm)
steps([sew("top"), sew("around"), turn(through = "top"), insert_zip("top")])
"#
    )
}

/// A bag of 12 by 7 by 20 cm, whose sides and base are one strip.
fn label_on_a_box(up: &str) -> String {
    format!(
        r#"{START}
front, back = [piece(n, rectangle(n, canvas, 12 * cm, 20 * cm)) for n in ["front", "back"]]
strip = piece("strip", panel("strip", fabric = canvas,
    points = {{"a": (0 * cm, 0 * cm), "b": (7 * cm, 0 * cm), "b1": (7 * cm, 20 * cm), "b2": (7 * cm, 32 * cm), "c": (7 * cm, 52 * cm), "d": (0 * cm, 52 * cm), "a2": (0 * cm, 32 * cm), "a1": (0 * cm, 20 * cm)}},
    edges = {{"end_1": line("a", "b"), "f1": line("b", "b1"), "f2": line("b1", "b2"), "f3": line("b2", "c"), "end_2": line("c", "d"), "k3": line("d", "a2"), "k2": line("a2", "a1"), "k1": line("a1", "a")}}))
seam("one", [front.left, front.bottom, front.right], [strip.f3, strip.f2, strip.f1], allowance = 1 * cm)
seam("two", [back.left, back.bottom, back.right], [strip.k1, strip.k2, strip.k3], allowance = 1 * cm)
label = piece("label", rectangle("label", canvas, 4 * cm, 2 * cm))
raw([front.top, back.top, strip.end_1, strip.end_2, label.left, label.bottom, label.right, label.top])
steps([sew("one"), sew("two"), turn(through = front.top), sew_on(label, onto = back, at = (4 * cm, {up}), edges = [label.left, label.bottom, label.right, label.top])])
"#
    )
}

/// The two sides lie with their wrong sides together.
fn wallet() -> String {
    format!(
        r#"{START}
outer, inner = [piece(n, rectangle(n, canvas, 22 * cm, 9 * cm)) for n in ["outer", "inner"]]
seam("around", layer([outer.bottom, outer.right, outer.top, outer.left], face = "down"), layer([inner.bottom, inner.left, inner.top, inner.right], face = "up"), allowance = 3 * mm)
card = piece("card", rectangle("card", canvas, 10 * cm, 6 * cm))
raw([card.left, card.right, card.bottom, card.top])
steps([sew("around"), sew_on(card, onto = inner, at = (5 * mm, 10 * mm), edges = [card.left, card.bottom, card.right])])
"#
    )
}

/// Four gores that meet at the crown.
fn cap() -> String {
    format!(
        r#"{START}
gore = panel("gore", fabric = canvas,
    points = {{"l": (0 * cm, 0 * cm), "r": (14.5 * cm, 0 * cm), "tip": (7.25 * cm, 16.5 * cm)}},
    edges = {{"base": line("l", "r"), "right": curve("r", (14.5 * cm, 7 * cm), (11.75 * cm, 13 * cm), "tip"), "left": curve("tip", (2.75 * cm, 13 * cm), (0 * cm, 7 * cm), "l")}})
f, l, b, r = [piece(n, gore) for n in ["front", "left", "back", "right"]]
seam("g1", f.right, l.left, allowance = 8 * mm)
seam("g2", b.right, r.left, allowance = 8 * mm)
seam("g3", [l.right, f.left], [b.left, r.right], allowance = 8 * mm)
patch = piece("patch", rectangle("patch", canvas, 6 * cm, 5 * cm))
raw([f.base, l.base, b.base, r.base, patch.left, patch.right, patch.top, patch.bottom])
steps([sew("g1"), sew("g2"), sew("g3"), sew_on(patch, onto = f, at = (4.25 * cm, 2.5 * cm), edges = [patch.left, patch.bottom, patch.right, patch.top]), turn(through = l.base)])
"#
    )
}

/// A band of two layers around the inner edge of a ring, 5 cm from its middle.
fn neckband(stretch: &str) -> String {
    format!(
        r#"{START}
soft = material("soft", construction = "knit", usable_width = 140 * cm, thickness = 0.4 * mm, stretch = {stretch})
half = panel("half", fabric = soft,
    points = {{"a": (-20 * cm, 0 * cm), "b": (20 * cm, 0 * cm), "c": (20 * cm, 20 * cm), "tip_r": (5 * cm, 20 * cm), "low": (0 * cm, 15 * cm), "tip_l": (-5 * cm, 20 * cm), "d": (-20 * cm, 20 * cm)}},
    edges = {{"low": line("a", "b"), "right": line("b", "c"), "sr": line("c", "tip_r"), "neck_r": arc("tip_r", "low", radius = -5 * cm), "neck_l": arc("low", "tip_l", radius = -5 * cm), "sl": line("tip_l", "d"), "left": line("d", "a")}})
f, b = piece("front", half), piece("back", half)
seam("shoulder_r", f.sr, b.sl, allowance = 5 * mm)
seam("shoulder_l", f.sl, b.sr, allowance = 5 * mm)
band = piece("band", rectangle("band", soft, 314.159265 * mm, 3 * cm))
seam("neck", [f.neck_r, f.neck_l, b.neck_r, b.neck_l], band.top, allowance = 5 * mm)
raw([f.low, f.left, f.right, b.low, b.left, b.right, band.left, band.right, band.bottom])
steps([sew("shoulder_r"), sew("shoulder_l"), sew("neck")])
"#
    )
}

fn belt(thickness: &str) -> String {
    format!(
        r#"{START}
hide = material("hide", construction = "leather", usable_width = 140 * cm, thickness = {thickness})
a, b = [piece(n, rectangle(n, hide, 100 * cm, 4 * cm)) for n in ["a", "b"]]
seam("edge", layer(a.top, face = "down"), layer(b.top, face = "up"), allowance = 3 * mm)
raw([a.left, a.right, a.bottom, b.left, b.right, b.bottom])
steps([sew("edge")])
"#
    )
}

/// The strap is step 1, and its end is stitched on in step 4.
fn strap_on_a_hem(thickness: &str) -> String {
    format!(
        r#"{START}
cloth_ = cloth("strong", {thickness})
a, b = [piece(n, rectangle(n, cloth_, 38 * cm, 40 * cm, marks = {{"end": (10 * cm, 38.5 * cm)}})) for n in ["a", "b"]]
seam("around", [a.left, a.bottom, a.right], [b.right, b.bottom, b.left], allowance = 1 * cm)
hem([a.top, b.top], depth = 3 * cm, folds = 2)
handle = strap("handle", fabric = cloth_, width = 3 * cm, length = 40 * cm, fold = "in_four", ends = "closed")
steps([sew("around"), work([a.top, b.top]), attach(handle.start, to = a, at = "end"), attach(handle.end, to = b, at = "end"), turn(through = a.top)])
"#
    )
}

/// A square of 20 cm. It is turned in step 2, and stuffed in step 3.
fn cushion(thickness: &str, gap_mm: f64) -> String {
    let end = 0.05 + gap_mm / 800.0;
    format!(
        r#"{START}
soft = cloth("soft", {thickness})
fluff = "polyester fiberfill"
front, back = [piece(n, rectangle(n, soft, 20 * cm, 20 * cm)) for n in ["front", "back"]]
seam("around", [front.bottom, front.right, front.top, front.left], [back.bottom, back.left, back.top, back.right], allowance = 7 * mm, opening = (0.05, {end}))
steps([sew("around"), turn(through = "around"), stuff(through = "around", what = fluff), close("around")])
"#
    )
}

/// An arm of 10 cm in the side of a cushion. It is turned in step 2, and stuffed before step 4.
fn arm_in_a_seam(width: &str, thickness: &str) -> String {
    format!(
        r#"{START}
soft = cloth("soft", {thickness})
fluff = "polyester fiberfill"
share = {width} / (20 * cm)
arm_a, arm_b = [piece(n, rectangle(n, soft, {width}, 10 * cm)) for n in ["arm_a", "arm_b"]]
front, back = [piece(n, rectangle(n, soft, 20 * cm, 20 * cm)) for n in ["front", "back"]]
seam("arm", [arm_a.left, arm_a.bottom, arm_a.right], [arm_b.right, arm_b.bottom, arm_b.left], allowance = 2 * mm if share < 0.1 else 7 * mm)
seam("low", front.right.part(0, 0.4), back.left.part(0.6, 1), allowance = 7 * mm)
seam("shoulder", front.right.part(0.4, 0.4 + share), layer(arm_a.top, face = "down"), layer(arm_b.top, face = "up"), back.left.part(0.6 - share, 0.6), allowance = 7 * mm)
seam("high", front.right.part(0.4 + share, 1), back.left.part(0, 0.6 - share), allowance = 7 * mm)
seam("rest", [front.top, front.left, front.bottom], [back.top, back.right, back.bottom], allowance = 7 * mm, opening = (0.4, 0.57))
steps([sew("arm"), turn(through = arm_a.top), stuff(through = arm_a.top, what = fluff)])
steps([sew("low"), sew("shoulder"), sew("high"), sew("rest"), turn(through = "rest"), stuff(through = "rest", what = fluff), close("rest")])
"#
    )
}

/// It is turned in step 5.
fn narrow_ring(width: &str) -> String {
    format!(
        r#"{START}
a, b, c, d = [piece(n, rectangle(n, canvas, {width}, 20 * cm)) for n in ["a", "b", "c", "d"]]
for i, (p, q) in enumerate([(a, b), (b, c), (c, d), (d, a)]):
    seam("side" + str(i), p.right, q.left, allowance = 3 * mm)
raw([p.top for p in [a, b, c, d]] + [p.bottom for p in [a, b, c, d]])
steps([sew("side" + str(i)) for i in range(4)] + [turn(through = a.top)])
"#
    )
}

/// It is topstitched onto a flat square in step 1.
fn eye(radius: &str) -> String {
    format!(
        r#"{START}
face = piece("face", rectangle("face", canvas, 20 * cm, 20 * cm))
eye = piece("eye", circle("eye", canvas, {radius}))
around = [eye.ne, eye.nw, eye.sw, eye.se]
finish(around, "raw", allowance = 0 * mm)
raw([face.left, face.right, face.bottom, face.top])
steps([sew_on(eye, onto = face, at = (10 * cm, 10 * cm), edges = around)])
"#
    )
}

/// A top of two halves on batting and a back. The line of quilting is step 3.
fn quilt(width: &str, loft: &str) -> String {
    format!(
        r#"{START}
cotton = material("cotton", construction = "woven", usable_width = 300 * cm, thickness = 0.25 * mm)
batting = material("batting", construction = "nonwoven", usable_width = 300 * cm, thickness = {loft})
left, right = [piece(n, rectangle(n, cotton, {width} / 2, {width})) for n in ["left", "right"]]
middle = piece("middle", rectangle("middle", batting, {width}, {width}))
back = piece("back", rectangle("back", cotton, {width}, {width}))
seam("center", left.right, right.left, allowance = 7 * mm)
raw([e for p in [left, right, middle, back] for e in [p.bottom, p.top]] + [left.left, right.right, middle.left, middle.right, back.left, back.right])
steps([sew("center"), stack([back, middle, left, right]), topstitch("center")])
"#
    )
}

/// The patch is 20 cm wide, and is sewn on in step 2.
fn patch_on_a_cloth(width: &str, thickness: &str) -> String {
    format!(
        r#"{START}
soft = material("soft", construction = "woven", usable_width = 300 * cm, thickness = {thickness})
sheet = piece("sheet", rectangle("sheet", soft, {width}, {width}))
patch = piece("patch", rectangle("patch", canvas, 20 * cm, 20 * cm))
around = [patch.left, patch.bottom, patch.right, patch.top]
raw([sheet.left, sheet.bottom, sheet.right, sheet.top] + around)
steps([work(around), sew_on(patch, onto = sheet, at = ({width} / 2 - 10 * cm, {width} / 2 - 10 * cm), edges = around)])
"#
    )
}

/// A strip that is closed to a ring, and then sewn around a panel of 40 by 16 cm.
fn base_in_a_body(high: &str) -> String {
    format!(
        r#"{START}
body = piece("body", rectangle("body", canvas, 112 * cm, {high}))
base = piece("base", rectangle("base", canvas, 40 * cm, 16 * cm))
seam("close", body.right, body.left, allowance = 1 * cm)
seam("around", body.bottom, [base.left, base.top, base.right, base.bottom], allowance = 1 * cm)
raw(body.top)
steps([sew("close"), sew("around"), turn(through = body.top)])
"#
    )
}

fn cushion_with_a_split_back() -> String {
    format!(
        r#"{START}
front = piece("front", rectangle("front", canvas, 40 * cm, 40 * cm))
low, high = [piece(n, rectangle(n, canvas, 40 * cm, 20 * cm)) for n in ["low", "high"]]
seam("split", low.top, high.bottom, allowance = 1 * cm, opening = (10 * pct, 90 * pct))
seam("around", [front.bottom, front.right, front.top, front.left], [low.bottom, low.left, high.left, high.top, high.right, low.right], allowance = 1 * cm)
steps([sew("split"), sew("around"), turn(through = "split"), insert_zip("split")])
"#
    )
}

/// Four straps of 2 mm in all, between two layers of canvas.
fn straps_in_a_seam(places: &str) -> String {
    format!(
        r#"{START}
a, b = [piece(n, rectangle(n, canvas, 40 * cm, 20 * cm)) for n in ["a", "b"]]
straps = [strap("s" + str(i), fabric = canvas, width = 4 * mm, length = 20 * cm, ends = ("open", "closed")) for i in range(4)]
seam("top", a.top, b.top, allowance = 1 * cm, caught = [(s.start, x * cm) for s, x in zip(straps, {places})])
raw([a.bottom, a.left, a.right, b.bottom, b.left, b.right])
steps([sew("top")])
"#
    )
}

/// The halves of a mat, each with some layers of batting, are joined before the lining is sewn to them.
fn padded_halves(layers: u32) -> String {
    format!(
        r#"{START}
batting = material("batting", construction = "nonwoven", usable_width = 140 * cm, thickness = 3 * mm)
square, pad = rectangle("square", canvas, 40 * cm, 40 * cm), rectangle("pad", batting, 40 * cm, 40 * cm)
low, high, low_lining, high_lining = [piece(n, square) for n in ["low", "high", "low_lining", "high_lining"]]
pads = [[piece("%s_pad_%d" % (n, i), pad) for i in range({layers})] for n in ["low", "high"]]
for p in pads[0] + pads[1]:
    finish(edges(p), "raw")
seam("shell", low.top, high.bottom, allowance = 1 * cm)
seam("lining", low_lining.top, high_lining.bottom, allowance = 1 * cm)
seam("rim", edges(low, but = "top") + edges(high, but = "bottom"),
    edges(low_lining, but = "top", backward = True) + edges(high_lining, but = "bottom", backward = True),
    allowance = 1 * cm, opening = (20 * pct, 30 * pct))
steps([stack(pads[0] + [low]), stack(pads[1] + [high]), sew("shell"), sew("lining"), sew("rim"),
    turn(through = "rim"), close("rim"), topstitch("rim")])
"#
    )
}

/// Two squares, whose corners are at each quarter of the seam.
fn mat(opening: &str) -> String {
    format!(
        r#"{START}
front, back = [piece(n, rectangle(n, canvas, 40 * cm, 40 * cm)) for n in ["front", "back"]]
seam("around", edges(front), edges(back, backward = True), allowance = 1 * cm, opening = ({opening}))
steps([sew("around"), turn(through = "around"), close("around")])
"#
    )
}

fn quilted() -> String {
    format!(
        r#"{START}
batting = material("batting", construction = "nonwoven", usable_width = 140 * cm, thickness = 4 * mm)
layers = [piece(n, rectangle(n, m, 20 * cm, 20 * cm)) for n, m in [("back", canvas), ("one", batting), ("two", batting), ("front", canvas)]]
one, two, top = [layer(p.right, face = "up") for p in layers[1:]]
seam("side", layers[0].left, one, two, top, allowance = 1 * cm)
for p in layers:
    raw([p.bottom, p.top, p.left if p.name != "back" else p.right])
steps([sew("side")])
"#
    )
}

/// A hem of 1 cm around a neckline that bends with a radius of 8 cm.
fn example_neck() -> String {
    format!(
        r#"{START}
p = piece("p", panel("p", fabric = canvas,
    points = {{"a": (0 * cm, 0 * cm), "b": (40 * cm, 0 * cm), "c": (40 * cm, 40 * cm), "r": (28 * cm, 40 * cm), "l": (12 * cm, 40 * cm), "d": (0 * cm, 40 * cm)}},
    edges = {{"low": line("a", "b"), "right": line("b", "c"), "sr": line("c", "r"), "neck": curve("r", (28 * cm, 29.4 * cm), (12 * cm, 29.4 * cm), "l"), "sl": line("l", "d"), "left": line("d", "a")}}))
raw([p.low, p.right, p.sr, p.sl, p.left])
hem(p.neck, depth = 1 * cm)
steps([work(p.neck)])
"#
    )
}

fn example_pocket() -> String {
    format!(
        r#"{START}
front = piece("front", rectangle("front", canvas, 40 * cm, 40 * cm))
raw([front.bottom, front.right, front.top, front.left])
steps(block("a", patch_pocket, fabric = canvas, onto = front, at = (12 * cm, 10 * cm), width = 14 * cm, height = 14 * cm).steps)
"#
    )
}

/// Every tube has to be open for work to lie flat, so another way names what closed each of them.
#[test]
fn what_is_suggested_instead_opens_every_tube() {
    let cases = [
        (closed_sleeves(), 8, ["\"side_right\"", "\"under_right\""]),
        (closed_cuff(), 3, ["\"under\"", "\"cuff_ring\""]),
    ];
    for (source, step, seams) in cases {
        let (ease, why) = rating(&design(&source), step);
        assert_eq!(ease, Ease::Difficult);
        let instead = why[0].help.as_ref().expect("another way");
        assert!(seams.iter().all(|s| instead.contains(s)), "{instead}");
    }
    // A cuff that is folded double can be sewn on flat, and its ends after it.
    let folded = r#"
cuff = piece("cuff", rectangle("cuff", canvas, 18 * cm, 10 * cm))
sleeve = piece("sleeve", rectangle("sleeve", canvas, 18 * cm, 20 * cm))
seam("under", sleeve.right, sleeve.left, allowance = 5 * mm)
seam("ends", cuff.right, cuff.left, allowance = 5 * mm)
seam("wrist", sleeve.bottom, layer(cuff.bottom, face = "down"), layer(cuff.top, face = "up"), allowance = 5 * mm)
raw(sleeve.top)
steps([sew("wrist"), sew("under"), sew("ends"), turn(through = sleeve.top)])
"#;
    let flat = design(&format!("{START}{folded}"));
    assert_eq!(check(&flat), []);
    // The base of a tube lies flat in no order.
    let (_, why) = rating(&design(&round_base("4.5 * cm")), 2);
    let instead = why[0].help.as_ref().expect("another way");
    assert!(instead.starts_with("clip the allowance"), "{instead}");
}

/// A cover of 190 cm and a small mat, both turned through a gap that their fabric slips through.
#[test]
fn a_hand_has_to_reach_the_far_end_of_long_work() {
    let of = |fabric: &str, long: &str, gap: &str| {
        let design = design(&format!(
            r#"{START}
plain = material("plain", construction = "woven", usable_width = 300 * cm)
shape = rectangle("shape", {fabric}, 20 * cm, {long})
a, b = piece("a", shape), piece("b", shape, mirrored = True)
def around(p):
    return [p.right, p.top, p.left, p.bottom]
whole = 2 * (20 * cm + {long})
seam("around", around(a), around(b), allowance = 5 * mm, opening = (1 * pct, 0.01 + {gap} / whole))
steps([sew("around"), turn(through = "around"), close("around")])
"#
        ));
        rating(&design, 2)
    };
    let turned = |long: &str, gap: &str| of("canvas", long, gap);
    let (ease, why) = turned("190 * cm", "60 * mm");
    assert_eq!(ease, Ease::Difficult);
    assert!(why[0].message.contains("no hand reaches in"), "{why:?}");
    assert_eq!(turned("190 * cm", "100 * mm").0, Ease::Natural);
    assert_eq!(turned("30 * cm", "60 * mm").0, Ease::Natural);
    // The thickness does not have to be known, and the advice is enough at once.
    for (fabric, gap) in [
        ("plain", "34 * mm"),
        ("plain", "20 * mm"),
        ("canvas", "34 * mm"),
    ] {
        let (ease, why) = of(fabric, "190 * cm", gap);
        assert_eq!(ease, Ease::Difficult, "{fabric}, {gap}");
        let instead = why[0].help.as_ref().expect("another way");
        assert!(
            instead.contains("80 to 150 mm"),
            "{fabric}, {gap}: {instead}"
        );
    }
    assert_eq!(of("plain", "30 * cm", "34 * mm").0, Ease::Natural);
}

/// The author names the edge that the gap is on, where the seam is meant.
#[test]
fn an_edge_with_a_gap_in_its_seam_names_the_seam() {
    let source = format!(
        r#"{START}
a, b = [piece(n, rectangle(n, canvas, 20 * cm, 20 * cm)) for n in ["a", "b"]]
seam("around", [a.right, a.top, a.left, a.bottom], [b.left, b.top, b.right, b.bottom], allowance = 5 * mm, opening = (5 * pct, 20 * pct))
steps([sew("around"), turn(through = a.right), close("around")])
"#
    );
    let design = evaluate("test.star", &source).expect("it runs");
    let found = check(&design);
    let help = found[0].help.as_deref().unwrap_or_default();
    assert!(help.contains("through = \"around\""), "{found:?}");
}

/// A pad of 40 cm in a cover that is as large. A gap of a third of it is a squeeze, and a hand's width is not
/// enough.
#[test]
fn a_pad_needs_a_way_in() {
    let filled = |gap: &str, size: &str| {
        let design = design(&format!(
            r#"{START}
shape = rectangle("shape", canvas, 40 * cm, 40 * cm)
a, b = piece("a", shape), piece("b", shape, mirrored = True)
def around(p):
    return [p.bottom, p.right, p.top, p.left]
seam("around", around(a), around(b), allowance = 5 * mm, opening = (2 * pct, 0.02 + {gap} / (160 * cm)))
steps([sew("around"), turn(through = "around"), stuff(through = "around"{size}, what = "pad"), close("around")])
"#
        ));
        rating(&design, 3)
    };
    let whole = ", size = (40 * cm, 40 * cm)";
    assert_eq!(filled("26 * cm", whole).0, Ease::Natural);
    let (ease, why) = filled("14 * cm", whole);
    assert_eq!(ease, Ease::Difficult);
    let instead = why[0].help.as_ref().expect("another way");
    assert!(instead.contains("leave 240 mm open"), "{instead}");
    assert_eq!(filled("8 * cm", whole).0, Ease::Impossible);
    assert_eq!(
        filled("14 * cm", ", size = (20 * cm, 30 * cm)").0,
        Ease::Natural
    );
}

/// Four layers of a strap are eight where its end is folded in.
#[test]
fn a_shut_end_of_a_strap_is_twice_as_thick() {
    let attached = |ends: &str, finish: &str| {
        let design = design(&format!(
            r#"{START}
base = panel("base", fabric = canvas, marks = {{"m": (20 * cm, 20 * cm)}},
    points = {{"a": (0 * cm, 0 * cm), "b": (40 * cm, 0 * cm), "c": (40 * cm, 40 * cm), "d": (0 * cm, 40 * cm)}},
    edges = {{"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")}})
p = piece("p", base)
finish([p.bottom, p.right, p.top, p.left], "raw", allowance = 5 * mm)
tie = strap("tie", fabric = canvas, width = 2 * cm, length = 30 * cm, ends = ("{ends}", "closed"))
{finish}
steps([attach(tie.start, to = p, at = "m")])
"#
        ));
        rating(&design, design.steps.len())
    };
    let (open, shut) = (
        attached("open", "finish(tie.start, \"raw\", allowance = 0 * mm)"),
        attached("closed", ""),
    );
    assert_ne!(open.0, Ease::Impossible);
    assert!(shut.0 > open.0, "{open:?} {shut:?}");
}

/// A strip that is sewn around three sides of a square, whose upper corners are cut off by `corner`, a function
/// of the two points.
fn strip_around(stretch: &str, radius: &str, corner: &str) -> Vec<String> {
    let source = format!(
        r#"
load("@blocks/shapes.star", "rectangle")
cloth = material("cloth", construction = "knit", usable_width = 140 * cm, stretch = {stretch})
wide, r = 20 * cm, {radius}
corner = {corner}
points = {{"a": (0 * cm, 0 * cm), "b": (wide, 0 * cm), "c": (wide, wide - r), "d": (wide - r, wide), "e": (r, wide), "f": (0 * cm, wide - r)}}
edges = {{"low": line("a", "b"), "right": line("b", "c"), "corner_r": corner("c", "d"), "top": line("d", "e"), "corner_l": corner("e", "f"), "left": line("f", "a")}}
if r == 0 * cm:
    points = {{"a": points["a"], "b": points["b"], "c": points["c"], "e": points["e"]}}
    edges = {{"low": line("a", "b"), "right": line("b", "c"), "top": line("c", "e"), "left": line("e", "a")}}
side = piece("side", panel("side", fabric = cloth, points = points, edges = edges))
around = [side.edge(e) for e in ["left", "corner_l", "top", "corner_r", "right"] if e in edges]
strip = piece("strip", rectangle("strip", cloth, 8 * cm, total_length(around)))
seam("around", strip.right, around, allowance = 1 * cm)
finish([side.low, strip.bottom, strip.top, strip.left], "raw", allowance = 5 * mm)
steps([sew("around")])
"#
    );
    let steps = instructions(&design(&source));
    let hints = steps
        .iter()
        .filter_map(|step| step.text.split_once(" Clip "));
    hints.map(|(_, hint)| hint.to_owned()).collect()
}

#[test]
fn an_allowance_is_clipped_where_the_other_piece_turns() {
    let bulging = "lambda a, b: arc(a, b, radius = r)";
    let hollow = "lambda a, b: arc(a, b, radius = -r)";
    let clipped = |stretch, radius, corner| strip_around(stretch, radius, corner).join("|");
    let (firm, stretchy) = ("0 * pct", "40 * pct");
    assert_eq!(
        clipped(firm, "3 * cm", bulging),
        "the allowance of strip every centimeter around the curves of side."
    );
    assert_eq!(clipped(firm, "9 * cm", bulging), "", "a wide curve");
    assert_eq!(clipped(stretchy, "3 * cm", bulging), "", "it stretches");
    assert_eq!(
        clipped(firm, "0 * cm", bulging),
        "the allowance of strip at the corners of side."
    );
    let inward = clipped(firm, "3 * cm", hollow);
    assert!(
        inward.contains("the allowance of side every centimeter where it curves inward."),
        "{inward}"
    );
}

/// Between two fingers, a seam turns by half a circle within 13 mm. The strip that is sewn to it is straight.
#[test]
fn the_tight_curve_is_clipped_and_not_the_strip() {
    let source = format!(
        r#"{START}
r = 4 * mm
hand = piece("hand", panel("hand", fabric = canvas,
    points = {{"a": (0 * mm, 0 * mm), "b": (68 * mm, 0 * mm), "c": (68 * mm, 90 * mm), "d": (38 * mm, 90 * mm), "e": (38 * mm, 34 * mm), "f": (34 * mm, 30 * mm), "g": (30 * mm, 34 * mm), "h": (30 * mm, 90 * mm), "i": (0 * mm, 90 * mm)}},
    edges = {{"low": line("a", "b"), "right": line("b", "c"), "tip_1": line("c", "d"), "in_1": line("d", "e"), "bow_1": arc("e", "f", radius = -r), "bow_2": arc("f", "g", radius = -r), "in_2": line("g", "h"), "tip_2": line("h", "i"), "left": line("i", "a")}}))
way = [hand.in_1, hand.bow_1, hand.bow_2, hand.in_2]
strip = piece("strip", rectangle("strip", canvas, 2 * cm, total_length(way)))
seam("wall", way, strip.right, allowance = 3 * mm)
raw(edges(strip, but = "right") + [hand.edge(e) for e in ["low", "right", "tip_1", "tip_2", "left"]])
steps([sew("wall")])
"#
    );
    let told = instructions(&design(&source)).remove(0).text;
    assert!(
        told.ends_with("Clip the allowance of hand every 3 mm where it curves inward."),
        "{told}"
    );
    assert!(!told.contains("allowance of strip"), "{told}");
}

/// A tape is sewn to one side of the fabric, and its outline is printed as it is seen from the right side.
#[test]
fn a_tape_goes_on_the_side_that_meets_the_other() {
    let set = |meet: &str| {
        let source = format!(
            r#"{START}
over, under, body = [piece(n, rectangle(n, canvas, 30 * cm, 20 * cm)) for n in ["over", "under", "body"]]
tape = closure("tape", "hook and loop tape", from_edge(over.bottom, 2 * cm), from_edge({meet}, size = (20 * cm, 2 * cm))
seam("sides", body, over, but = "bottom", allowance = 1 * cm)
raw([body.bottom, over.bottom] + edges(under))
steps([attach(tape), sew("sides")])
"#
        );
        instructions(&design(&source)).remove(0).text
    };
    for (meet, told) in [
        (
            "under.top, 2 * cm), meet = (over.bottom, under.top), lap = 4 * cm",
            "the hook side on the wrong side of over, and the loop side on the right side of under",
        ),
        (
            "under.bottom, 2 * cm), meet = (over.bottom, under.bottom)",
            "the hook side on the right side of over, and the loop side on the right side of under",
        ),
        // Whether these are turned decides it.
        (
            "body.bottom, 2 * cm), meet = (over.bottom, body.bottom)",
            "the hook side on over, and the loop side on body",
        ),
    ] {
        assert!(set(meet).contains(told), "{}", set(meet));
    }
}

/// Marks that run on from each other are one line, which can close to a round.
#[test]
fn a_round_is_stitched_in_one_go() {
    let told = |marks: &str| {
        let source = format!(
            r#"{START}
pad = piece("pad", rectangle("pad", canvas, 20 * cm, 20 * cm, marks = {{
    "low": [(5 * cm, 5 * cm), (15 * cm, 5 * cm)],
    "side": [(15 * cm, 15 * cm), (15 * cm, 5 * cm)],
    "back": [(15 * cm, 15 * cm), (5 * cm, 5 * cm)],
}}))
raw(edges(pad))
steps([stitch(pad, [{marks}])])
"#
        );
        instructions(&design(&source)).remove(0).text
    };
    assert_eq!(
        told(r#""low", "side""#),
        r#"Stitch through pad along the line "low" + "side", and back and forth at the ends."#
    );
    assert_eq!(
        told(r#""low", "side", "back""#),
        r#"Stitch through pad along the line "low" + "side" + "back", and a few stitches over the start of each round."#
    );
}

/// What is told where the work is turned.
fn turned(source: &str) -> Vec<String> {
    let done = instructions(&design(&(START.to_owned() + source)));
    let turns = done.into_iter().map(|step| step.text);
    turns
        .filter(|text| text.contains("right side out through"))
        .collect()
}

/// Corners that point outward are cut off before the work is turned: those of the shell and of the lining, and not
/// where a side seam ends at the rim.
#[test]
fn outer_corners_are_cut_off_before_turning() {
    let bag = r#"
front, back, lining_front, lining_back = [
    piece(n, rectangle(n, canvas, 24 * cm, 16 * cm)) for n in ["front", "back", "lining_front", "lining_back"]
]
seam("shell", front, back, but = "top", allowance = 1 * cm)
seam("inner", lining_front, lining_back, but = "top", allowance = 1 * cm, opening = (lining_front.bottom.middle, 10 * cm))
seam("rim", rim_of(front.top), rim_of(lining_front.top), allowance = 1 * cm)
steps([sew("shell"), sew("inner"), sew("rim"), turn(through = "inner"), close("inner")])
"#;
    assert_eq!(
        turned(bag),
        [
            "Cut the allowances off at a slant at the 4 outer corners, 3 mm from the stitching. Turn the work right side out through B (inner)."
        ]
    );
    let inches = bag.replace("* cm", "* inch");
    assert!(turned(&inches)[0].contains(", 1/8 in from the stitching"));

    // A top and its backing go around the corners of a base together.
    let quilted = r#"
base, backing = [piece(n, rectangle(n, canvas, 30 * cm, 30 * cm)) for n in ["base", "backing"]]
wall = piece("wall", rectangle("wall", canvas, 120 * cm, 10 * cm))
seam("join", wall.left, wall.right, allowance = 1 * cm)
raw([wall.top])
seam("edge", rim_of(wall.bottom), base, layer(backing, face = "up"), allowance = 1 * cm)
steps([stack([backing, base]), sew("join"), sew("edge"), turn(through = wall.top)])
"#;
    assert_eq!(
        turned(quilted),
        ["Turn the work right side out through wall.top."]
    );

    // A round pad has no corner.
    let round = r#"
a, b = [piece(n, circle(n, canvas, 30 * cm)) for n in ["a", "b"]]
seam("around", a, b, allowance = 1 * cm, opening = (0 * pct, 25 * pct))
steps([sew("around"), turn(through = "around"), close("around")])
"#;
    assert_eq!(
        turned(round),
        ["Turn the work right side out through A (around)."]
    );
}

/// The wall of a low box is a ring beside a wide base, and no tube to be pulled through itself. Two straight edges with a zip
/// between them do not curve.
#[test]
fn a_ring_and_a_zip_are_not_taken_for_something_else() {
    let low = r#"
load("@blocks/solids.star", "box")
round = circle("round", canvas, 20 * cm)
shell, lining = block("shell", box, canvas, round, 4 * cm), block("lining", box, canvas, round, 4 * cm, opening = 9 * cm)
seam("rim", shell.rim, lining.rim, allowance = 1 * cm)
steps(shell.steps + lining.steps + [sew("rim"), turn(through = lining.last), close(lining.last), insert(lining.base, into = shell.base)])
"#;
    let crossed = r#"
closing = zipper("closing")
half = rectangle("half", canvas, 20 * cm, 5 * cm)
front, back, under_front, under_back = [piece(n, half) for n in ["front", "back", "under_front", "under_back"]]
tab = piece("tab", rectangle("tab", canvas, 6 * cm, 10 * cm + closing.visible))
seam("zip_front", front.top, closing.left, under_front.top)
seam("zip_back", back.top, closing.right, under_back.top)
seam("across", [front.right, back.left], tab.left, allowance = 1 * cm)
raw([tab.top, tab.right, tab.bottom, front.left, front.bottom, back.right, back.bottom])
raw(edges(under_front, but = "top") + edges(under_back, but = "top"))
steps([sew("zip_front"), sew("zip_back"), sew("across")])
"#;
    for (source, step) in [(low, 6), (crossed, 3)] {
        let (_, found) = rating(&design(&(START.to_owned() + source)), step);
        let wrong = found
            .iter()
            .any(|d| d.message.contains("a tube") || d.message.contains("curve"));
        assert!(!wrong, "{found:?}");
    }
}

/// Batting goes around every corner with its own layer. It makes no corner of a place where a lining joins at the wrist.
#[test]
fn a_lining_at_the_wrist_makes_no_corner() {
    let mitt = r#"
wool = material("wool", construction = "nonwoven", usable_width = 140 * cm, thickness = 3 * mm)
def layer_of(name, fabric):
    return piece(name, rectangle(name, fabric, 17 * cm, 30 * cm))
palm, back, in_palm, in_back = [layer_of(n, canvas) for n in ["palm", "back", "in_palm", "in_back"]]
pad_palm, pad_back = layer_of("pad_palm", wool), layer_of("pad_back", wool)
up = lambda edge: layer(edge, face = "up")
seam("wrist_palm", up(pad_palm.bottom), up(palm.bottom), in_palm.bottom, allowance = 1 * cm)
seam("wrist_back", up(pad_back.bottom), up(back.bottom), in_back.bottom, allowance = 1 * cm)
seam("around", up(pad_palm), up(palm), back, pad_back, but = "bottom", allowance = 1 * cm)
seam("lining", in_palm, in_back, but = "bottom", allowance = 1 * cm, opening = (in_palm.top.middle, 10 * cm))
steps([
    stack([pad_palm, palm]), stack([pad_back, back]), sew("wrist_palm"), sew("wrist_back"),
    sew("around"), sew("lining"), turn(through = "lining"), close("lining"), insert(in_palm, into = palm),
])
"#;
    assert!(
        turned(mitt)[0].contains("at the 4 outer corners"),
        "{:?}",
        turned(mitt)
    );
}

/// A layer of `more` times the length on a band of rib, which stretches by 80 percent across its grain.
fn on_a_band(more: &str) -> String {
    let source = format!(
        r#"{START}
rib = material("rib", construction = "knit", usable_width = 70 * cm, stretch = (20 * pct, 80 * pct))
band, body = piece("band", rectangle("band", rib, 30 * cm, 4 * cm)), piece("body", rectangle("body", canvas, 30 * cm * (1 + {more}), 40 * cm))
seam("neck", band.bottom, layer(body.top, face = "down", ease = {more}), allowance = 7 * mm)
raw(edges(band, but = "bottom") + edges(body, but = "top"))
steps([sew("neck")])
"#
    );
    instructions(&design(&source)).remove(0).text
}

/// A neckband that is listed first is stretched to the neckline. A skirt is gathered onto its waistband.
#[test]
fn a_band_is_stretched_and_a_skirt_is_gathered() {
    let neck = on_a_band("18 * pct");
    assert!(
        neck.contains("body.top is 18 percent longer: stretch band.bottom to fit"),
        "{neck}"
    );
    let waist = on_a_band("100 * pct");
    assert!(
        waist.contains("body.top is 100 percent longer: gather it"),
        "{waist}"
    );
    let sleeve = on_a_band("4 * pct");
    assert!(
        sleeve.contains("body.top is 4 percent longer: ease it in"),
        "{sleeve}"
    );
}

/// A bag that is folded at its base has the two halves of one side in a seam, and is not folded along its length.
#[test]
fn only_a_band_is_folded_along_its_length() {
    let source = format!(
        r#"{START}
def long(name):
    return panel(name, fabric = canvas,
        points = {{"a": (0 * cm, 0 * cm), "b": (30 * cm, 0 * cm), "m": (30 * cm, 35 * cm), "c": (30 * cm, 70 * cm), "d": (0 * cm, 70 * cm), "n": (0 * cm, 35 * cm)}},
        edges = {{"low": line("a", "b"), "r1": line("b", "m"), "r2": line("m", "c"), "high": line("c", "d"), "l1": line("d", "n"), "l2": line("n", "a")}})
outer, inner = piece("outer", long("outer")), piece("inner", long("inner"), mirrored = True)
seam("right", layer(inner.l1, face = "down"), layer(outer.r1, face = "up"), layer(outer.r2, face = "down"), layer(inner.l2, face = "up"), allowance = 1 * cm)
seam("left", layer(inner.r2, face = "down"), layer(outer.l2, face = "up"), layer(outer.l1, face = "down"), layer(inner.r1, face = "up"), allowance = 1 * cm)
raw([outer.low, outer.high, inner.low, inner.high])
steps([sew("right"), sew("left"), turn(through = [outer.low, outer.high])])
"#
    );
    for one in instructions(&design(&source)) {
        assert!(
            !one.text.contains("in half along its length"),
            "{}",
            one.text
        );
    }
}
