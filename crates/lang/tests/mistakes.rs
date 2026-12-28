//! Mistakes that people make with real products, and the right version of each next to it.

use seamwright_kernel::{check, cut_patterns, fabric_layouts};
use seamwright_lang::evaluate;
use seamwright_model::{Code, Diagnostic};

const START: &str = r#"
canvas = material("canvas", construction = "woven", usable_width = 140 * cm, stretch = (0 * pct, 5 * pct), origin = given_by("test"))
def rectangle(name, w, h):
    return panel(name, fabric = canvas,
        points = {"a": (0 * mm, 0 * mm), "b": (w, 0 * mm), "c": (w, h), "d": (0 * mm, h)},
        edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")})
square = rectangle("square", 40 * cm, 40 * cm)
def plain(edges):
    finish(edges, "raw", allowance = 5 * mm)
"#;

/// The problems of a design, each kind once.
fn found(source: &str) -> Vec<Code> {
    let source = START.to_owned() + source;
    let mut codes: Vec<Code> = match evaluate("test.star", &source) {
        Ok(design) => check(&design).iter().map(|d| d.code).collect(),
        Err(error) => vec![error.code],
    };
    codes.dedup();
    codes
}

/// Checks a design as it should be, and with one part replaced by a mistake.
fn mistake(source: &str, right: &str, wrong: &str, code: Code) {
    assert_eq!(found(source), [], "as it should be");
    assert!(source.contains(right), "{right}");
    let codes = found(&source.replace(right, wrong));
    assert!(codes.contains(&code), "{wrong}: {codes:?}");
}

/// Both halves of a mitt have the thumb on the same side unless one is cut turned over.
#[test]
fn a_half_that_is_not_mirrored() {
    let mitt = r#"
half = panel("half", fabric = canvas,
    points = {"a": (0 * cm, 0 * cm), "b": (10 * cm, 0 * cm), "p": (14 * cm, 8 * cm), "c": (10 * cm, 20 * cm), "d": (0 * cm, 20 * cm)},
    edges = {"cuff": line("a", "b"), "low": line("b", "p"), "high": line("p", "c"), "top": line("c", "d"), "side": line("d", "a")})
f = piece("f", half)
b = piece("b", half, mirrored = True)
def around(p):
    return [p.low, p.high, p.top, p.side]
seam("around", around(f), around(b), allowance = 1 * cm)
hem([f.cuff, b.cuff], depth = 1 * cm)
steps([sew("around"), turn(through = f.cuff), work([f.cuff, b.cuff])])
"#;
    mistake(mitt, ", mirrored = True", "", Code::LooseJoint);
    let followed = mitt
        .replace(", mirrored = True", "")
        .replace("around(b)", "around(b)[::-1]");
    assert!(found(&followed).contains(&Code::CornersApart));
    mistake(mitt, "turn(through = f.cuff), ", "", Code::NoWayToTurn);
}

#[test]
fn edges_that_bring_the_wrong_corners_together() {
    let cushion = r#"
a = piece("a", square)
b = piece("b", square)
seam("low", a.bottom, b.bottom, allowance = 1 * cm, opening = (30 * pct, 70 * pct))
seam("one", a.right, b.left, allowance = 1 * cm)
seam("two", a.top, b.top, allowance = 1 * cm)
seam("three", a.left, b.right, allowance = 1 * cm)
fluff = filling("fluff")
steps([sew("low"), sew("one"), sew("two"), sew("three"), turn(through = "low"), stuff(through = "low", filling = fluff), close("low")])
"#;
    let swapped = cushion
        .replace("a.right, b.left", "a.right, b.top")
        .replace("a.top, b.top", "a.top, b.left");
    assert_eq!(found(cushion), []);
    assert!(found(&swapped).contains(&Code::CornersApart));
    // Sewn after the turn and the stuffing, a seam has no way back.
    let late = cushion
        .replace("sew(\"two\"), ", "")
        .replace("close(\"low\")]", "close(\"low\"), sew(\"two\")]");
    let codes = found(&late);
    assert!(
        codes.contains(&Code::Stuffing) && codes.contains(&Code::NoWayToTurn),
        "{codes:?}"
    );
    // An edge that is only finished lets the stuffing out.
    let open = cushion
        .replace(
            "seam(\"two\", a.top, b.top, allowance = 1 * cm)",
            "plain([a.top, b.top])",
        )
        .replace("sew(\"two\"), ", "");
    assert_eq!(found(&open), [Code::Stuffing]);
}

/// A box cushion whose strip is joined in the middle of a side.
#[test]
fn a_box_that_is_twisted() {
    let boxed = r#"
top = piece("top", rectangle("lid", 60 * cm, 40 * cm))
base = piece("base", rectangle("floor", 60 * cm, 40 * cm))
strip = piece("strip", rectangle("strip", 8 * cm, 200 * cm))
seam("join", strip.top, strip.bottom, allowance = 1 * cm)
seam("upper", [top.bottom.part(0.5, 1), top.right, top.top, top.left, top.bottom.part(0, 0.5)], strip.left, allowance = 1 * cm)
seam("lower", [base.bottom.part(0, 0.5), base.left, base.top, base.right, base.bottom.part(0.5, 1)], strip.right, allowance = 1 * cm, opening = (5 * pct, 15 * pct))
steps([sew("join"), sew("upper"), sew("lower"), turn(through = "lower"), insert_zip("lower")])
"#;
    mistake(
        boxed,
        "[base.bottom.part(0, 0.5), base.left, base.top, base.right, base.bottom.part(0.5, 1)]",
        "[base.left, base.top, base.right, base.bottom]",
        Code::CornersApart,
    );
    mistake(
        boxed,
        "sew(\"join\"), sew(\"upper\"), ",
        "sew(\"upper\"), sew(\"join\"), ",
        Code::StepOrder,
    );
}

/// A hemmed flap in a seam does not leave a bag open.
#[test]
fn a_flap_is_no_way_out() {
    let bag = r#"
front = piece("front", square)
back = piece("back", square)
flap = piece("flap", rectangle("flap", 40 * cm, 10 * cm))
seam("top", back.top, layer(flap.top, face = "up"), front.top, allowance = 1 * cm)
seam("around", [back.left, back.bottom, back.right], [front.right, front.bottom, front.left], allowance = 1 * cm, opening = (40 * pct, 60 * pct))
hem([flap.left, flap.bottom, flap.right], depth = 1 * cm)
steps([work([flap.left, flap.bottom, flap.right]), sew("top"), sew("around"), turn(through = "around"), close("around")])
"#;
    mistake(bag, "turn(through = \"around\"), ", "", Code::NoWayToTurn);
}

#[test]
fn a_lining_that_nothing_holds() {
    let tubes = r#"
shell = piece("shell", square)
lining = piece("lining", rectangle("inside", 40 * cm, 40 * cm))
seam("outer", shell.right, shell.left, allowance = 1 * cm)
seam("inner", lining.right, lining.left, allowance = 1 * cm)
plain([shell.top, shell.bottom, lining.top, lining.bottom])
steps([sew("outer"), turn(through = shell.top), sew("inner"), insert(lining, into = shell)])
"#;
    mistake(
        tubes,
        ", insert(lining, into = shell)",
        "",
        Code::SeparateParts,
    );
    let quilt = r#"
layers = [piece(name, rectangle(name, 20 * cm, 20 * cm)) for name in ["back", "batting", "front"]]
for p in layers:
    plain([p.bottom, p.right, p.top, p.left])
steps([stack(layers, note = "quilt in lines 3 cm apart")])
"#;
    mistake(
        quilt,
        "stack(layers, note = \"quilt in lines 3 cm apart\")",
        "manual(\"Quilt\")",
        Code::SeparateParts,
    );
}

#[test]
fn elastic_and_cords_in_their_tunnels() {
    let skirt = r#"
tube = piece("tube", rectangle("tube", 80 * cm, 30 * cm))
waist = elastic("waist", width = 20 * mm, length = 65 * cm)
seam("side", tube.right, tube.left, allowance = 1 * cm)
hem(tube.top, depth = 25 * mm, folds = 1)
plain(tube.bottom)
steps([sew("side"), turn(through = tube.bottom), work(tube.top), thread(waist, through = tube.top, note = "through a gap of 5 cm in the hem")])
"#;
    mistake(
        skirt,
        "length = 65 * cm",
        "length = 85 * cm",
        Code::TrimPlace,
    );
    mistake(
        skirt,
        "length = 65 * cm",
        "length = 30 * cm",
        Code::TrimPlace,
    );
    mistake(skirt, "width = 20 * mm", "width = 24 * mm", Code::TrimPlace);
    mistake(
        skirt,
        ", note = \"through a gap of 5 cm in the hem\"",
        "",
        Code::TrimPlace,
    );
    mistake(
        skirt,
        ", thread(waist, through = tube.top, note = \"through a gap of 5 cm in the hem\")",
        "",
        Code::TrimPlace,
    );
}

#[test]
fn straps_that_cannot_work() {
    let bag = r#"
front = piece("front", square)
back = piece("back", square)
loop = strap("loop", fabric = canvas, width = 1 * cm, length = 12 * cm)
seam("side", front.right, back.left, allowance = 1 * cm, caught = [(loop.start, 5 * cm), (loop.end, 5 * cm)])
plain([front.top, front.left, front.bottom, back.top, back.right, back.bottom])
steps(loop.steps + [sew("side")])
"#;
    // Both ends in one place are a loop. With one end only, the other one frays.
    mistake(bag, ", (loop.end, 5 * cm)", ", ", Code::UnfinishedEdge);
    mistake(
        bag,
        "(loop.end, 5 * cm)",
        "(loop.end, 25 * cm)",
        Code::TrimPlace,
    );
    mistake(bag, "strap(\"loop\"", "strap(\"front\"", Code::Evaluation);
}

#[test]
fn sizes_and_units_that_cannot_be_meant() {
    let sheet = "p = piece('p', rectangle('p', 20 * cm, 30 * cm))\nq = piece('q', rectangle('q', 20 * cm, 30 * cm))\nseam('s', p.right, q.left, allowance = 15 * mm)\nplain([p.top, p.left, p.bottom, q.top, q.right, q.bottom])\nsteps([sew('s')])\n";
    mistake(
        sheet,
        "rectangle('q', 20 * cm",
        "rectangle('q', 7 * mm",
        Code::TooSmall,
    );
    mistake(
        sheet,
        "rectangle('q', 20 * cm",
        "rectangle('q', 0 * mm",
        Code::TooSmall,
    );
    mistake(
        sheet,
        "allowance = 15 * mm",
        "allowance = 15 * mm, opening = (0, 1.4)",
        Code::Evaluation,
    );
    let bare = evaluate("test.star", "x = 18 - 2 * cm\n").unwrap_err();
    assert!(bare.help.unwrap().contains("a unit"));
    let far = evaluate(
        "test.star",
        &(START.to_owned()
            + "material('m', construction = 'knit', stretch = (50, 60), origin = given_by('x'))\n"),
    );
    assert!(far.unwrap_err().message.contains("50 * pct"));
}

/// A design can calculate with what it knows about a fabric.
#[test]
fn stretch_can_be_read() {
    let source = "print(canvas.stretch)\nrequire('goes over the hip', 70 * cm * (1 + canvas.stretch[1]), at_least = 73 * cm)\np = piece('p', square)\nplain([p.top, p.left, p.bottom, p.right])\nsteps([manual('Look at it')])\n";
    assert_eq!(found(source), []);
}

/// Every length matches when both side seams cross from the left to the right. Only the crotch
/// shows that the back is upside down at the sides.
#[test]
fn side_seams_that_cross() {
    let brief = r#"
shape = panel("shape", fabric = canvas,
    points = {"a": (14 * cm, 0 * cm), "b": (22 * cm, 0 * cm), "c": (36 * cm, 14 * cm), "d": (36 * cm, 24 * cm), "e": (0 * cm, 24 * cm), "f": (0 * cm, 14 * cm)},
    edges = {"crotch": line("a", "b"), "leg_r": line("b", "c"), "side_r": line("c", "d"), "waist": line("d", "e"), "side_l": line("e", "f"), "leg_l": line("f", "a")})
front = piece("front", shape)
back = piece("back", shape)
seam("crotch", front.crotch, back.crotch, allowance = 1 * cm)
seam("one", front.side_r, back.side_l, allowance = 1 * cm)
seam("two", front.side_l, back.side_r, allowance = 1 * cm)
rims = [front.waist, back.waist, front.leg_r, front.leg_l, back.leg_r, back.leg_l]
hem(rims, depth = 1 * cm)
steps([sew("crotch"), sew("one"), sew("two"), turn(through = front.waist), work(rims)])
"#;
    assert_eq!(found(brief), []);
    let crossed = brief
        .replace("front.side_r, back.side_l", "front.side_r, back.side_r")
        .replace("front.side_l, back.side_r", "front.side_l, back.side_l");
    assert_eq!(found(&crossed), [Code::CornersApart]);
}

/// Two sides of a triangle turn by less than those of a square, and make a pocket all the same.
#[test]
fn a_triangle_that_is_never_turned() {
    let cup = r#"
cup = panel("cup", fabric = canvas,
    points = {"a": (0 * cm, 0 * cm), "b": (18 * cm, 0 * cm), "c": (9 * cm, 16 * cm)},
    edges = {"low": line("a", "b"), "outer": line("b", "c"), "inner": line("c", "a")})
shell = piece("shell", cup)
lining = piece("lining", cup, mirrored = True)
seam("outer", shell.outer, lining.outer, allowance = 1 * cm)
seam("inner", shell.inner, lining.inner, allowance = 1 * cm)
hem([shell.low, lining.low], depth = 2 * cm, folds = 1)
steps([sew("outer"), sew("inner"), turn(through = shell.low), work([shell.low, lining.low])])
"#;
    mistake(cup, "turn(through = shell.low), ", "", Code::NoWayToTurn);
}

/// The waist of a shell and of its lining lie in each other. The elastic goes around once.
#[test]
fn one_elastic_in_a_shell_and_its_lining() {
    let waist = r#"
names = ["front", "back", "front_lining", "back_lining"]
f, b, fl, bl = [piece(n, square) for n in names]
for n, p, q in [("shell", f, b), ("lining", fl, bl)]:
    seam(n + "_1", p.right, q.left, allowance = 1 * cm)
    seam(n + "_2", p.left, q.right, allowance = 1 * cm)
    plain([p.bottom, q.bottom])
rim = [f.top, b.top, fl.top, bl.top]
hem(rim, depth = 2 * cm, folds = 1)
band = elastic("band", width = 1 * cm, length = 70 * cm)
steps([sew(n + i) for n in ["shell", "lining"] for i in ["_1", "_2"]])
steps([turn(through = f.top), insert(fl, into = f), work(rim), thread(band, through = rim, note = "through a gap in the hem")])
"#;
    mistake(waist, "70 * cm", "150 * cm", Code::TrimPlace);
    mistake(waist, "70 * cm", "40 * cm", Code::TrimPlace);
}

const PLEATED: &str = r#"
folds = {"p" + str(i): pleat("right", at = (5 + 4 * i) * cm, depth = 12.5 * mm, to = "left", toward = "down") for i in range(3)}
shape = panel("shape", fabric = canvas, pleats = folds,
    points = {"a": (0 * cm, 0 * cm), "b": (18 * cm, 0 * cm), "c": (18 * cm, 17 * cm), "d": (0 * cm, 17 * cm)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")})
outer = piece("outer", shape)
inner = piece("inner", shape)
ear = elastic("ear", width = 6 * mm, length = 14 * cm)
seam("top", outer.top, inner.top, allowance = 1 * cm)
seam("bottom", outer.bottom, inner.bottom, allowance = 1 * cm, opening = (25 * pct, 75 * pct))
seam("right", outer.right, inner.left, allowance = 1 * cm, caught = [(ear.start, 1 * cm), (ear.end, 8.5 * cm)])
seam("left", outer.left, inner.right, allowance = 1 * cm)
rows = [sew(p) for p in outer.pleats] + [sew(p) for p in inner.pleats]
around = [sew("top"), sew("bottom"), sew("right"), sew("left"), turn(through = "bottom"), close("bottom")]
"#;

/// Two layers with the same pleats lie on each other, and an elastic is as long as it is between
/// folded pleats. Layers can be pleated one by one, or as one after they are sewn together.
#[test]
fn pleats_before_and_after_the_seams_across_them() {
    let before = PLEATED.to_owned() + "steps(rows + around)";
    assert_eq!(found(&before), []);
    assert_eq!(found(&(PLEATED.to_owned() + "steps(around + rows)")), []);
    mistake(&before, "14 * cm", "7 * cm", Code::TrimPlace);
}

/// A dart takes its seam along, so it cannot wait like a pleat.
#[test]
fn a_dart_after_the_seam_across_it() {
    let lined = r#"
shape = panel("shape", fabric = canvas, darts = {"tuck": dart("bottom", at = 50 * pct, width = 3 * cm, depth = 7 * cm)},
    points = {"a": (0 * cm, 0 * cm), "b": (18 * cm, 0 * cm), "c": (18 * cm, 17 * cm), "d": (0 * cm, 17 * cm)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")})
outer = piece("outer", shape)
inner = piece("inner", shape)
for p in [outer, inner]:
    plain([p.right, p.top, p.left])
seam("low", outer.bottom, inner.bottom, allowance = 1 * cm)
darts = [sew(d) for d in outer.darts] + [sew(d) for d in inner.darts]
steps(darts + [sew("low")])
"#;
    mistake(
        lined,
        "darts + [sew(\"low\")]",
        "[sew(\"low\")] + darts",
        Code::StepOrder,
    );
}

/// A gap for a cord stays open on purpose, and helps only where the hem is.
#[test]
fn a_gap_for_a_cord() {
    let bag = r#"
one, two = [piece(n, square) for n in ["one", "two"]]
string = cord("string", "cotton cord", diameter = 4 * mm, length = 110 * cm)
seam("low", one.bottom, two.bottom, allowance = 1 * cm)
seam("side", one.right, two.left, allowance = 1 * cm, opening = (96 * pct, 99 * pct), open_for = "the cord")
seam("other", one.left, two.right, allowance = 1 * cm)
rim = [one.top, two.top]
hem(rim, depth = 2 * cm)
steps([sew("low"), sew("side"), sew("other"), turn(through = one.top), work(rim), thread(string, through = rim)])
"#;
    mistake(bag, ", open_for = \"the cord\"", "", Code::StepOrder);
    mistake(
        bag,
        "(96 * pct, 99 * pct)",
        "(80 * pct, 83 * pct)",
        Code::TrimPlace,
    );
    mistake(
        bag,
        "work(rim),",
        "work(rim), close(\"side\"),",
        Code::StepOrder,
    );
}

/// The backing of a quilt shows its right side, so its edges run the other way around.
#[test]
fn a_bound_quilt_with_its_backing_down() {
    let holder = r#"
backing, middle, outer = [piece(n, square) for n in ["backing", "middle", "outer"]]
loop = strap("loop", fabric = canvas, width = 1 * cm, length = 10 * cm)
def around(p):
    return [p.bottom, p.right, p.top, p.left]
seam("edge", [backing.bottom, backing.left, backing.top, backing.right], around(middle), around(outer), kind = "bound", allowance = 0 * mm,
     caught = [(loop.start, 80 * cm), (loop.end, 80 * cm)])
steps(loop.steps + [stack([backing, middle, outer]), sew("edge")])
"#;
    mistake(
        holder,
        "[backing.bottom, backing.left, backing.top, backing.right]",
        "around(backing)",
        Code::LooseJoint,
    );
}

/// The strip of a piping reaches around its cord, and as far as the seam's allowance on both sides.
#[test]
fn a_piping_as_the_guide_says() {
    let design = evaluate(
        "test.star",
        &(START.to_owned()
            + r#"
wide = 3.1416 * 5 * mm + 10 * mm
top, base = [piece(n, square) for n in ["top", "base"]]
piping = piece("piping", rectangle("piping", 40 * cm, wide))
plain([e for p in [top, base] for e in [p.right, p.top, p.left]] + [piping.left, piping.right])
finish(piping.top, "raw", allowance = 0 * mm)
seam("edge", top.bottom, layer(piping.bottom, face = "up"), base.bottom, allowance = 10 * mm)
steps([manual("Fold the strip around the cord, and baste close to it"), sew("edge")])
"#),
    )
    .expect("the design runs");
    assert_eq!(check(&design), []);
    let patterns = cut_patterns(&design);
    let strip = patterns.iter().find(|p| p.panel == "piping");
    let height = strip.expect("the strip has a pattern").size_mm().1;
    // Around the cord, and two allowances.
    let wanted = std::f64::consts::PI * 5.0 + 20.0;
    assert!((height - wanted).abs() < 0.1, "{height}");
}

/// Strips on the bias lie beside each other, and take less than a square each.
#[test]
fn bias_strips_are_laid_close_together() {
    let strips = r#"
def bias(name):
    return panel(name, fabric = canvas,
        points = {"a": (0 * cm, 0 * cm), "b": (60 * cm, 60 * cm), "c": (57 * cm, 63 * cm), "d": (-3 * cm, 3 * cm)},
        edges = {"low": line("a", "b"), "end": line("b", "c"), "high": line("c", "d"), "start": line("d", "a")})
for i in range(4):
    p = piece("strip" + str(i), bias("strip" + str(i)))
    finish([p.low, p.end, p.high, p.start], "raw", allowance = 0 * mm)
"#;
    let design = evaluate("test.star", &(START.to_owned() + strips)).expect("the design runs");
    let needs = fabric_layouts(&[(&design, &cut_patterns(&design))]);
    // One row of 63 cm. Squares would take two.
    assert!((needs[0].length_mm - 630.0).abs() < 1.0, "{needs:?}");
}

/// Two pieces that were turned have their wrong sides against each other, so that one of them lies
/// face up in the next seam and one face down.
#[test]
fn a_turned_flap_lies_with_one_side_up() {
    let flap = r#"
body, facing, over, under = [piece(n, square) for n in ["body", "facing", "over", "under"]]
def around(p):
    return [p.right, p.top, p.left]
seam("flap", around(over), [under.left, under.top, under.right], allowance = 1 * cm)
seam("join", body.top, layer(over.bottom, face = "down"), layer(under.bottom, face = "up"), facing.top, allowance = 1 * cm)
plain([body.left, body.right, body.bottom, facing.left, facing.right, facing.bottom])
steps([sew("flap"), turn(through = over.bottom), sew("join")])
"#;
    let wrong = flap.replace("face = \"up\"", "face = \"down\"");
    let of = |source: &str| {
        let found = found(source);
        found.contains(&Code::StepOrder)
    };
    assert!(!of(flap), "{:?}", found(flap));
    assert!(of(&wrong), "{:?}", found(&wrong));
}

/// A cushion with an arm in its right side. The arm is two layers, sewn around and open at its top.
const DOLL: &str = r#"
fluff = filling("polyester fiberfill", firmness = "medium")
arm_shape = rectangle("arm_shape", 6 * cm, 10 * cm)
arm_a, arm_b = [piece(n, arm_shape) for n in ["arm_a", "arm_b"]]
front, back = [piece(n, square) for n in ["front", "back"]]
seam("arm", [arm_a.left, arm_a.bottom, arm_a.right], [arm_b.right, arm_b.bottom, arm_b.left], allowance = 7 * mm)
seam("low", front.right.part(0, 0.4), back.left.part(0.6, 1), allowance = 1 * cm)
seam("shoulder", front.right.part(0.4, 0.55), layer(arm_a.top, face = "down"), layer(arm_b.top, face = "up"),
     back.left.part(0.45, 0.6), allowance = 1 * cm)
seam("high", front.right.part(0.55, 1), back.left.part(0, 0.45), allowance = 1 * cm)
seam("rest", [front.top, front.left, front.bottom], [back.top, back.right, back.bottom], allowance = 1 * cm,
     opening = (40 * pct, 55 * pct))
steps([sew("arm"), turn(through = arm_a.top), stuff(through = arm_a.top, filling = fluff)])
steps([sew("low"), sew("shoulder"), sew("high"), sew("rest")])
steps([turn(through = "rest"), stuff(through = "rest", filling = fluff), close("rest")])
"#;

/// The body is turned through its own opening, and a limb that hangs in its seam is not.
#[test]
fn a_limb_is_turned_before_a_seam_catches_it() {
    let turned =
        "sew(\"arm\"), turn(through = arm_a.top), stuff(through = arm_a.top, filling = fluff)";
    mistake(DOLL, turned, "sew(\"arm\")", Code::NoWayToTurn);
    mistake(DOLL, "turn(through = arm_a.top), ", "", Code::Stuffing);
    // Its right sides go back inside with a second turn, and outside with a third.
    let turn = "turn(through = arm_a.top)";
    mistake(DOLL, turn, &[turn; 2].join(", "), Code::NoWayToTurn);
    assert_eq!(found(&DOLL.replace(turn, &[turn; 3].join(", "))), []);
    let turn = "turn(through = \"rest\")";
    mistake(DOLL, turn, &[turn; 2].join(", "), Code::NoWayToTurn);
}

/// Only what lies between two other layers is held flat while its stuffing lies beside the needle.
#[test]
fn a_stuffed_body_is_not_sewn_on() {
    let close = "stuff(through = \"rest\", filling = fluff), close(\"rest\")])";
    let early = "stuff(through = \"rest\", filling = fluff), sew(\"high\"), close(\"rest\")])";
    let source = DOLL.replace("sew(\"high\"), ", "").replace(close, early);
    assert!(
        found(&source).contains(&Code::Stuffing),
        "{:?}",
        found(&source)
    );
}

#[test]
fn a_limb_that_is_sewn_on_by_hand() {
    let doll = r#"
fluff = filling("polyester fiberfill", firmness = "medium")
arm_shape = rectangle("arm_shape", 6 * cm, 10 * cm)
arm_a, arm_b = [piece(n, arm_shape) for n in ["arm_a", "arm_b"]]
seam("arm", [arm_a.left, arm_a.bottom, arm_a.right], [arm_b.right, arm_b.bottom, arm_b.left], allowance = 7 * mm)
plain([arm_a.top, arm_b.top])
body = panel("body", fabric = canvas,
    points = {"a": (0 * cm, 0 * cm), "b": (30 * cm, 0 * cm), "c": (30 * cm, 30 * cm), "d": (0 * cm, 30 * cm)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")},
    marks = {"shoulder": (5 * cm, 25 * cm)})
front, back = [piece(n, body) for n in ["front", "back"]]
seam("around", [front.bottom, front.right, front.top, front.left], [back.bottom, back.left, back.top, back.right],
     allowance = 1 * cm, opening = (5 * pct, 15 * pct))
steps([sew("arm"), turn(through = arm_a.top), stuff(through = arm_a.top, filling = fluff)])
steps([sew("around"), turn(through = "around"), stuff(through = "around", filling = fluff), close("around")])
steps([attach([arm_a.top, arm_b.top], to = front, at = "shoulder")])
"#;
    mistake(
        doll,
        "[arm_a.top, arm_b.top], to",
        "[arm_a.top, arm_b.left], to",
        Code::StepOrder,
    );
    mistake(
        doll,
        "[arm_a.top, arm_b.top], to",
        "arm_a.top, to",
        Code::Stuffing,
    );
    let attach = "steps([attach([arm_a.top, arm_b.top], to = front, at = \"shoulder\")])";
    mistake(doll, attach, "", Code::SeparateParts);
    let made = "turn(through = arm_a.top), stuff(through = arm_a.top, filling = fluff)";
    mistake(doll, made, "press(\"arm\")", Code::NoWayToTurn);
    mistake(doll, "at = \"shoulder\"", "at = \"hip\"", Code::UnknownName);
}

/// A flap of two layers hangs in the seam at the top of the back.
#[test]
fn batting_is_turned_with_its_shell_and_a_flap_is_not() {
    let padded = r#"
shell_a, shell_b, pad_a, pad_b = [piece(n, square) for n in ["shell_a", "shell_b", "pad_a", "pad_b"]]
for i, (a, b) in enumerate([("left", "right"), ("bottom", "bottom"), ("right", "left")]):
    seam("side" + str(i), layer(pad_a.edge(a), face = "up"), layer(shell_a.edge(a), face = "up"),
         layer(shell_b.edge(b), face = "down"), layer(pad_b.edge(b), face = "down"), allowance = 1 * cm)
plain([p.top for p in [shell_a, shell_b, pad_a, pad_b]])
steps([sew("side" + str(i)) for i in range(3)] + [turn(through = shell_a.top)])
"#;
    mistake(
        padded,
        " + [turn(through = shell_a.top)]",
        "",
        Code::NoWayToTurn,
    );
}

#[test]
fn a_design_that_cuts_nothing() {
    assert_eq!(found("design(\"nothing\")"), [Code::NoPieces]);
}

#[test]
fn an_allowance_that_does_not_hold() {
    let bag = r#"
front, back = [piece(n, square) for n in ["front", "back"]]
seam("around", [front.left, front.bottom, front.right], [back.right, back.bottom, back.left], allowance = 1 * cm)
plain([front.top, back.top])
steps([sew("around"), turn(through = front.top)])
"#;
    mistake(
        bag,
        "allowance = 1 * cm",
        "allowance = 1 * mm",
        Code::NoAllowance,
    );
}

/// A lined case with a zip. The zip is opened before the seams that close the case.
const CASE: &str = r#"
closure = zipper("closure")
front, back, lining_front, lining_back = [piece(n, square) for n in ["front", "back", "lining_front", "lining_back"]]
seam("zip_front", front.top, closure.left, lining_front.top)
seam("zip_back", back.top, closure.right, lining_back.top)
seam("around", [front.left, front.bottom, front.right], [back.right, back.bottom, back.left], allowance = 1 * cm)
seam("lining", [lining_front.left, lining_front.bottom, lining_front.right],
     [lining_back.right, lining_back.bottom, lining_back.left], allowance = 1 * cm, opening = (40 * pct, 60 * pct))
steps([sew("zip_front"), sew("zip_back"), open_zip(closure), sew("around"), sew("lining"),
       turn(through = "lining"), close("lining")])
"#;

#[test]
fn a_zip_is_open_when_the_work_is_turned_through_it() {
    mistake(CASE, "open_zip(closure), ", "", Code::NoWayToTurn);
    // Turned through its own open edge, the case does not have to pass the zip.
    let open = CASE
        .replace(
            "[front.left, front.bottom, front.right], [back.right, back.bottom, back.left]",
            "front.left, back.right",
        )
        .replace("open_zip(closure), ", "")
        .replace("turn(through = \"lining\")", "turn(through = front.bottom)");
    assert!(
        !found(&open).contains(&Code::NoWayToTurn),
        "{:?}",
        found(&open)
    );
}

#[test]
fn a_zip_is_held_by_both_sides_the_same_way() {
    mistake(CASE, "closure.right", "closure.left", Code::TrimPlace);
    let twisted = "lining_back.top, closure.right, back.top";
    mistake(
        CASE,
        "back.top, closure.right, lining_back.top",
        twisted,
        Code::TrimPlace,
    );
    let short = "zipper(\"closure\", length = 40 * cm)";
    mistake(CASE, "zipper(\"closure\")", short, Code::TrimPlace);
    let narrow = "zipper(\"closure\", width = 20 * mm)";
    mistake(CASE, "zipper(\"closure\")", narrow, Code::TrimPlace);
}

#[test]
fn a_zip_that_a_seam_cannot_hold() {
    let layers = "front.top, closure.left, lining_front.top)";
    for wrong in [
        "front.top, closure.left)",
        "front.top, lining_front.top, closure.left)",
        "front.top, closure.left, closure.right, lining_front.top)",
        "front.top, closure.left, lining_front.top, allowance = 1 * cm)",
    ] {
        mistake(CASE, layers, wrong, Code::Evaluation);
    }
    mistake(
        CASE,
        "open_zip(closure)",
        "open_zip(front)",
        Code::Evaluation,
    );
    mistake(
        CASE,
        "zipper(\"closure\")",
        "zipper(\"closure\", width = 14 * mm)",
        Code::Evaluation,
    );
}

#[test]
fn a_color_is_six_digits() {
    let felt = |color: &str| {
        let source = format!(
            "felt = material(\"felt\", color = \"{color}\", construction = \"nonwoven\", \
             usable_width = 90 * cm, origin = given_by(\"test\"))\n"
        );
        evaluate("test.star", &(START.to_owned() + &source))
    };
    let design = felt("#4F7f3a").expect("a color");
    assert_eq!(design.materials["felt"].color, Some([0x4f, 0x7f, 0x3a]));
    assert_eq!(design.materials["canvas"].color, None);
    for wrong in ["green", "#4f7", "4f7f3a", "#+f+f+f", "#4f7f3a80"] {
        let error = felt(wrong).expect_err(wrong);
        assert!(
            error.message.contains("has to be like"),
            "{}",
            error.message
        );
    }
}

/// A snap and a long cord are for older children, also when the snap sits on a tape. Thread and what is sold
/// by its length do no harm.
#[test]
fn small_children_get_no_small_parts_and_long_cords() {
    let found = |more: &str| {
        let toy = format!(
            r#"
design("toy", {more})
body = piece("body", square)
plain([body.top, body.right, body.bottom, body.left])
buy("snap tape", length = 1 * m)
buy("button thread")
buy("lace", length = 1 * m)
tie, short = [cord(n, "cord", diameter = 3 * mm, length = l) for n, l in [("tie", 40 * cm), ("short", 10 * cm)]]
grains = filling("plastic pellets", firmness = "soft")
steps([manual("Fill the toy")])
"#
        );
        let design = evaluate("test.star", &(START.to_owned() + &toy))?;
        let found = check(&design).into_iter();
        let found = found.filter(|d| d.code == Code::ToySafety);
        Ok::<_, Diagnostic>(found.map(|d| d.message).collect::<Vec<_>>().join("\n"))
    };
    let told = |more: &str| found(more).expect("the design runs");
    assert_eq!(told("for_age = 5"), "");
    let two = told("for_age = 2");
    assert!(
        two.contains("\"snap tape\"") && two.contains("\"plastic pellets\""),
        "{two}"
    );
    assert_eq!(two.lines().count(), 2, "{two}");
    for (more, whose) in [
        ("for_age = 0.5", "a child under 18 months"),
        ("for_age = 2, in_bed = True", "a child under 3 in bed"),
    ] {
        let more = told(more);
        let long = format!("\"tie\" is 400 mm long, and can go around the neck of {whose}");
        assert!(more.contains(&long), "{more}");
        assert_eq!(more.lines().count(), 3, "{more}");
    }
    let months = found("for_age = 24").expect_err("24 years").message;
    assert!(months.contains("24 months are for_age = 2"), "{months}");
    assert!(found("in_bed = True").is_err());
}

/// Two short ties make one long loop when they are tied.
#[test]
fn ties_count_together() {
    let bib = r#"
design("bib", for_age = 1)
front, back = piece("front", square), piece("back", square)
a, b = [strap(n, fabric = canvas, width = 1 * cm, length = 14 * cm, ends = ("open", "square")) for n in ["a", "b"]]
def around(p, names):
    return [p.edge(n) for n in names]
seam("around", around(front, ["top", "left", "bottom", "right"]), around(back, ["top", "right", "bottom", "left"]),
     allowance = 1 * cm, opening = (55 * pct, 65 * pct), caught = [(a.start, 5 * cm), (b.start, 35 * cm)])
steps(a.steps + b.steps + [sew("around"), turn(through = "around"), close("around")])
"#;
    mistake(bib, "14 * cm", "16 * cm", Code::ToySafety);
}

/// The bed of a baby has nothing soft in it.
#[test]
fn padding_is_not_for_the_bed_of_a_baby() {
    let found = |age: &str, material: &str| {
        let cover = format!(
            r#"
design("cover", for_age = {age}, in_bed = True)
batting = material({material}, usable_width = 100 * cm, origin = given_by("test"))
pad = piece("pad", panel("pad", fabric = batting,
    points = {{"a": (0 * mm, 0 * mm), "b": (40 * cm, 0 * mm), "c": (0 * mm, 40 * cm)}},
    edges = {{"ab": line("a", "b"), "bc": line("b", "c"), "ca": line("c", "a")}}))
finish([pad.ab, pad.bc, pad.ca], "raw", allowance = 0 * mm)
"#
        );
        let mut codes = found(&cover);
        codes.retain(|code| *code == Code::ToySafety);
        codes
    };
    let batting = r#""filling", construction = "nonwoven", thickness = 3 * mm"#;
    assert_eq!(found("0.5", batting), [Code::ToySafety]);
    assert_eq!(found("2", batting), []);
    for padded in [
        r#""filling", construction = "nonwoven""#,
        r#""quilted wadding", construction = "knit""#,
    ] {
        assert_eq!(found("0.5", padded), [Code::ToySafety], "{padded}");
    }
    for thin in [
        r#""wool felt", construction = "nonwoven""#,
        r#""cotton", construction = "woven""#,
    ] {
        assert_eq!(found("0.5", thin), [], "{thin}");
    }
}

/// Batting of the finished size goes under the wrong side of a cover before the cover is closed.
#[test]
fn batting_that_does_not_belong_where_it_is_laid() {
    let mat = r#"
batting = material("batting", construction = "nonwoven", usable_width = 100 * cm, thickness = 3 * mm, origin = given_by("test"))
pad_shape = panel("pad", fabric = batting,
    points = {"a": (0 * mm, 0 * mm), "b": (40 * cm, 0 * mm), "c": (40 * cm, 40 * cm), "d": (0 * mm, 40 * cm)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")})
top, back, pad = piece("top", square), piece("back", square, mirrored = True), piece("pad", pad_shape)
def around(p):
    return [p.bottom, p.right, p.top, p.left]
finish(around(pad), "raw", allowance = 0 * mm)
seam("around", around(top), around(back), allowance = 1 * cm, opening = (5 * pct, 20 * pct))
steps([stack([pad, top]), sew("around"), turn(through = "around"), close("around")])
"#;
    let steps = r#"stack([pad, top]), sew("around"), turn(through = "around"), close("around")"#;
    // Below the wrong side of a piece, and above it when that is the lowest.
    let above = mat.replace("[pad, top]", "[top, pad]");
    assert_eq!(found(&above), []);
    // Through the opening, before it is closed.
    let pushed = r#"sew("around"), turn(through = "around"), stack([pad, top]), close("around")"#;
    assert_eq!(found(&mat.replace(steps, pushed)), []);
    mistake(mat, "[pad, top]", "[top, pad, back]", Code::Stacking);
    let shut = r#"sew("around"), turn(through = "around"), close("around"), stack([pad, top])"#;
    mistake(mat, steps, shut, Code::StepOrder);
    let larger = mat.replace("40 * cm", "60 * cm");
    assert_eq!(found(&larger), [Code::Stacking]);
    let tiny = mat.replace("40 * cm", "4 * cm");
    assert_eq!(found(&tiny), [Code::Stacking]);
    // Batting is cut to the size of the work, or the step says what stays without it.
    let short = mat.replacen("(40 * cm", "(34 * cm", 2);
    assert_eq!(found(&short), [Code::Stacking]);
    let on_purpose = short.replace(
        "stack([pad, top])",
        "stack([pad, top], bare_for = \"the flap\")",
    );
    assert_eq!(found(&on_purpose), []);
    let slightly = mat.replacen("(40 * cm", "(39 * cm", 2);
    assert_eq!(found(&slightly), []);
    let wide = mat.replacen("(40 * cm", "(50 * cm", 2);
    let turned = wide.replace(
        "(40 * cm, 40 * cm), \"d\": (0 * mm, 40 * cm)",
        "(40 * cm, 50 * cm), \"d\": (0 * mm, 50 * cm)",
    );
    assert_eq!(found(&turned), [Code::Stacking]);
    // The other way is to catch it in the seam, between the two halves of the pair or under them.
    let caught = mat.replace("finish(around(pad), \"raw\", allowance = 0 * mm)\n", "");
    let caught = caught.replace("stack([pad, top]), ", "");
    let caught = caught.replace(
        "seam(\"around\", around(top)",
        "seam(\"around\", layer(around(pad), face = \"up\"), layer(around(top), face = \"up\")",
    );
    assert_eq!(found(&caught), []);
}

/// A mat with batting that its seam holds. `{seam}` is the seam's list of layers.
const PADDED: &str = r#"
batting = material("batting", construction = "nonwoven", usable_width = 100 * cm, thickness = 3 * mm, origin = given_by("test"))
def mat(name, fabric):
    return panel(name, fabric = fabric,
        points = {"a": (0 * cm, 0 * cm), "b": (40 * cm, 0 * cm), "c": (40 * cm, 15 * cm), "d": (0 * cm, 30 * cm)},
        edges = {"bottom": line("a", "b"), "right": line("b", "c"), "slope": line("c", "d"), "left": line("d", "a")})
front, pad = piece("front", mat("front", canvas)), piece("pad", mat("pad", batting))
back = piece("back", mat("back", canvas), mirrored = True)
def edges(p):
    return [p.bottom, p.right, p.slope, p.left]
seam("around", {seam}, allowance = 1 * cm, opening = (5 * pct, 20 * pct))
steps([sew("around"), turn(through = "around"), close("around")])
"#;

/// Batting has no right side, so the fabrics lie right sides together wherever it is in the list.
#[test]
fn batting_in_a_seam_is_the_first_or_the_last_layer() {
    let mat = |seam: &str| PADDED.replace("{seam}", seam);
    let first = "edges(pad), edges(front), edges(back)";
    assert_eq!(found(&mat(first)), []);
    assert_eq!(found(&mat("edges(front), edges(back), edges(pad)")), []);
    mistake(
        &mat(first),
        first,
        "edges(front), edges(pad), edges(back)",
        Code::Stacking,
    );
    let sides = r#"layer(edges(front), face = "down"), layer(edges(back), face = "up")"#;
    mistake(
        &mat(first),
        "edges(front), edges(back)",
        sides,
        Code::NoWayToTurn,
    );
}

/// Felt that stands out of a seam is no batting, and is seen outside.
#[test]
fn felt_spikes_go_between_the_right_sides() {
    let source = r#"
felt = material("felt", construction = "nonwoven", usable_width = 90 * cm, thickness = 1 * mm, origin = given_by("test"))
spikes = piece("spikes", panel("spikes", fabric = felt,
    points = {"a": (0 * cm, 0 * cm), "b": (40 * cm, 0 * cm), "p": (30 * cm, 5 * cm), "q": (10 * cm, 5 * cm)},
    edges = {"base": line("a", "b"), "low": line("b", "p"), "tip": line("p", "q"), "high": line("q", "a")}))
front, back = piece("front", square), piece("back", square)
finish([spikes.low, spikes.tip, spikes.high], "raw", allowance = 0 * mm)
plain([p.edge(e) for p in [front, back] for e in ["right", "bottom", "left"]])
seam("ridge", front.top, spikes.base, back.top, allowance = 1 * cm)
steps([sew("ridge")])
"#;
    assert_eq!(found(source), []);
}

/// Tape along a line keeps out of the seam, and is as long as its line.
#[test]
fn tape_that_does_not_fit_its_line() {
    let cover = r#"
shape = panel("shape", fabric = canvas,
    points = {"a": (0 * mm, 0 * mm), "b": (20 * cm, 0 * mm), "c": (20 * cm, 40 * cm), "d": (0 * mm, 40 * cm)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")},
    marks = {"closing": [(12 * mm, 2 * cm), (12 * mm, 38 * cm)]})
body = piece("body", shape)
plain([body.bottom, body.right, body.top, body.left])
hook = strap("hook", bought = "hook tape", width = 20 * mm, length = 36 * cm)
steps([attach(hook, to = body, at = "closing")])
"#;
    mistake(cover, "12 * mm", "5 * mm", Code::TrimPlace);
    mistake(
        cover,
        "length = 36 * cm",
        "length = 30 * cm",
        Code::TrimPlace,
    );
}

/// Nothing holds a pad in a front that has no back yet.
#[test]
fn a_pad_goes_into_a_cover_that_is_sewn_up() {
    let cushion = r#"
front, back = piece("front", square), piece("back", square, mirrored = True)
plain([front.top, back.top])
seam("around", [front.left, front.bottom, front.right], [back.left, back.bottom, back.right], allowance = 1 * cm)
steps([sew("around"), turn(through = front.top), insert_pad("pad", through = front.top)])
"#;
    mistake(
        cushion,
        r#"sew("around"), turn(through = front.top), insert_pad("pad", through = front.top)"#,
        r#"insert_pad("pad", through = front.top), sew("around"), turn(through = front.top)"#,
        Code::Stuffing,
    );
}

/// A cuff can be one ring that is folded, or two rings that are sewn along their rims. The work stays open
/// through both.
#[test]
fn a_cuff_of_two_rings_keeps_the_work_open() {
    let bag = r#"
front, back = piece("front", square), piece("back", square, mirrored = True)
band = rectangle("cuff", 80 * cm, 10 * cm)
out, lining = piece("cuff_out", band), piece("cuff_in", band)
seam("bag", [front.left, front.bottom, front.right], [back.left, back.bottom, back.right], allowance = 1 * cm)
seam("ring", out.left, out.right, allowance = 1 * cm)
seam("ring_in", lining.left, lining.right, allowance = 1 * cm)
seam("rim", out.top, lining.top, allowance = 1 * cm)
seam("join", [front.top, back.top], layer(out.bottom, face = "down"), layer(lining.bottom, face = "up"), allowance = 1 * cm)
steps([sew("bag"), turn(through = front.top), sew("ring"), sew("ring_in"), sew("rim"), turn(through = out.bottom), sew("join")])
"#;
    mistake(
        bag,
        r#"turn(through = front.top), sew("ring")"#,
        r#"sew("ring")"#,
        Code::NoWayToTurn,
    );
}

/// A lining that is inside out in a turned bag has its wrong side against the bag's.
#[test]
fn the_rim_seam_needs_the_sides_that_meet() {
    let bag = r#"
def bag(name, opening):
    f, b = piece(name + "_front", square), piece(name + "_back", square)
    seam(name, [f.left, f.bottom, f.right], [b.right, b.bottom, b.left], allowance = 1 * cm, opening = opening)
    return f, b
s, l = bag("shell", None), bag("lining", (40 * pct, 60 * pct))
seam("rim", [s[0].top, s[1].top], [l[0].top, l[1].top], allowance = 1 * cm)
steps([sew("shell"), sew("lining"), turn(through = s[0].top), insert(s[0], into = l[0]), sew("rim"), turn(through = "lining"), close("lining")])
"#;
    mistake(
        bag,
        "insert(s[0], into = l[0])",
        "insert(l[0], into = s[0])",
        Code::StepOrder,
    );
}

/// Two layers of batting go along in the seam around a mitt and in the one at its wrist, where a single edge
/// says nothing about their side. Felt is the cloth where batting pads it.
#[test]
fn batting_lies_like_the_cloth_that_it_pads() {
    let mitt = r#"
batting = material("batting", construction = "nonwoven", usable_width = 1 * m, thickness = 3 * mm, origin = given_by("test"))
felt = material("felt", construction = "nonwoven", usable_width = 1 * m, thickness = 2 * mm, origin = given_by("test"))
def shape(name, fabric):
    return panel(name, fabric = fabric,
        points = {"a": (0 * cm, 0 * cm), "b": (17 * cm, 0 * cm), "c": (22 * cm, 20 * cm), "d": (3 * cm, 24 * cm)},
        edges = {"wrist": line("a", "b"), "side": line("b", "c"), "top": line("c", "d"), "outer": line("d", "a")})
cloth, lining, pad = shape("cloth", canvas), shape("lining", canvas), shape("pad", batting)
palm, back = piece("palm", cloth), piece("back", cloth, mirrored = True)
lp, lb = piece("lining_palm", lining, mirrored = True), piece("lining_back", lining)
pads = [piece("pad_%d" % i, pad) for i in (1, 2)]
def around(p):
    return [p.side, p.top, p.outer]
seam("around", around(pads[1]), around(pads[0]), around(palm), around(back), allowance = 1 * cm)
seam("lining", around(lp), around(lb), allowance = 1 * cm, opening = (40 * pct, 60 * pct))
seam("wrist_palm", pads[1].wrist, pads[0].wrist, palm.wrist, lp.wrist, allowance = 1 * cm)
seam("wrist_back", back.wrist, lb.wrist, allowance = 1 * cm)
steps([sew("wrist_palm"), sew("wrist_back"), sew("around"), sew("lining"), turn(through = "lining"), close("lining"), insert(lp, into = palm)])
"#;
    assert_eq!(found(mitt), []);
    let felt = mitt.replace("shape(\"cloth\", canvas)", "shape(\"cloth\", felt)");
    assert_eq!(found(&felt), [], "batting on felt");
    let wrong = mitt.replace(
        "pads[0].wrist, palm",
        "layer(pads[0].wrist, face = \"down\"), palm",
    );
    assert!(found(&wrong).contains(&Code::CornersApart));
}

/// Two right sides up in one seam bring a wrong side out where it opens.
#[test]
fn a_seam_with_all_layers_one_way_up() {
    let cover = r#"
front, back = piece("front", square), piece("back", square, mirrored = True)
def around(p):
    return [p.bottom, p.right, p.top, p.left]
seam("around", around(front), around(back), allowance = 1 * cm, opening = (5 * pct, 15 * pct))
steps([sew("around"), turn(through = "around"), close("around")])
"#;
    let list = "around(back), allowance";
    mistake(
        cover,
        list,
        "layer(around(back)[::-1], face = \"up\"), allowance",
        Code::Stacking,
    );
}

/// A cover with batting that no seam holds. `{pads}` are panels with edges in `line()` or `arc()`, and
/// `{stack}` is the first step.
#[test]
fn batting_has_the_outline_of_the_work() {
    let cover = |pads: &str, stack: &str| {
        found(&format!(
            r#"
batting = material("batting", construction = "nonwoven", usable_width = 1 * m, thickness = 3 * mm, origin = given_by("test"))
def pad(name, w, h, x = 0 * cm):
    p = piece(name, panel(name, fabric = batting,
        points = {{"a": (x, 0 * cm), "b": (x + w, 0 * cm), "c": (x + w, h), "d": (x, h)}},
        edges = {{"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")}}))
    finish([p.bottom, p.right, p.top, p.left], "raw", allowance = 0 * mm)
    return p
def round(name, r):
    p = piece(name, panel(name, fabric = batting,
        points = {{"e": (r, 0 * cm), "n": (0 * cm, r), "w": (-r, 0 * cm), "s": (0 * cm, -r)}},
        edges = {{"ne": arc("e", "n", radius = r), "nw": arc("n", "w", radius = r), "sw": arc("w", "s", radius = r), "se": arc("s", "e", radius = r)}}))
    finish([p.ne, p.nw, p.sw, p.se], "raw", allowance = 0 * mm)
    return p
front, back = piece("front", square), piece("back", square, mirrored = True)
def around(p):
    return [p.bottom, p.right, p.top, p.left]
seam("around", around(front), around(back), allowance = 1 * cm, opening = (5 * pct, 15 * pct))
{pads}
steps([{stack}, sew("around"), turn(through = "around"), close("around")])
"#
        ))
    };
    assert_eq!(
        cover("p = pad(\"p\", 40 * cm, 40 * cm)", "stack([p, front])"),
        []
    );
    let round = cover("p = round(\"p\", 20 * cm)", "stack([p, front])");
    assert_eq!(round, [Code::Stacking]);
    let halves = "p, q = pad(\"p\", 20 * cm, 40 * cm), pad(\"q\", 20 * cm, 40 * cm)";
    assert_eq!(cover(halves, "stack([p, q, front])"), [], "side by side");
    let half = cover(halves, "stack([p, front])");
    assert!(half.contains(&Code::Stacking), "{half:?}");
}

/// Velvet has its pile going down. A back that is sewn in upside down shades otherwise than the front.
#[test]
fn one_way_fabric_has_one_way_up() {
    let cushion = r#"
velvet = material("velvet", construction = "woven", usable_width = 140 * cm, one_way = True, origin = given_by("test"))
shape = panel("shape", fabric = velvet,
    points = {"a": (0 * cm, 0 * cm), "b": (40 * cm, 0 * cm), "c": (40 * cm, 40 * cm), "d": (0 * cm, 40 * cm)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")})
front, back = piece("front", shape), piece("back", shape)
def seams(top, left, bottom, right):
    seam("top", front.top, top, allowance = 1 * cm)
    seam("right", front.right, right, allowance = 1 * cm)
    seam("bottom", front.bottom, bottom, allowance = 1 * cm, opening = (20 * pct, 80 * pct))
    seam("left", front.left, left, allowance = 1 * cm)
seams(back.top, back.right, back.bottom, back.left)
steps([sew("top"), sew("right"), sew("left"), sew("bottom"), turn(through = "bottom"), close("bottom")])
"#;
    let right = "seams(back.top, back.right, back.bottom, back.left)";
    let wrong = "seams(back.bottom, back.left, back.top, back.right)";
    mistake(cushion, right, wrong, Code::CornersApart);
    let plain = cushion.replace("one_way = True", "one_way = False");
    assert_eq!(found(&plain.replace(right, wrong)), []);
}

/// What passed without a word: seams without room for their stitches, a cord with nothing left to tie, and
/// a strap end at the very edge.
#[test]
fn too_little_to_hold_or_to_tie() {
    let sheet = r#"
front, back = piece("front", square), piece("back", square, mirrored = True)
seam("side", front.right, back.right, allowance = 12 * mm, kind = "french")
plain([front.top, front.bottom, front.left, back.top, back.bottom, back.left])
steps([sew("side")])
"#;
    mistake(
        sheet,
        "allowance = 12 * mm",
        "allowance = 6 * mm",
        Code::NoAllowance,
    );
    let plain = sheet.replace(", kind = \"french\"", "");
    mistake(
        &plain,
        "allowance = 12 * mm",
        "allowance = 3 * mm",
        Code::NoAllowance,
    );
    let bag = r#"
front, back = piece("front", square), piece("back", square, mirrored = True)
seam("bag", [front.left, front.bottom, front.right.part(0, 0.9)], [back.left, back.bottom, back.right.part(0, 0.9)], allowance = 1 * cm)
finish([front.right, back.right], "serged", allowance = 1 * cm)
hem([front.top, back.top], depth = 2 * cm, folds = 1)
string = cord("string", bought = "cotton cord", diameter = 4 * mm, length = 1 * m)
steps([sew("bag"), work([front.right, back.right]), work([front.top, back.top]), turn(through = front.top), thread(string, through = [front.top, back.top], note = "through the gap at the side")])
"#;
    mistake(bag, "length = 1 * m", "length = 82 * cm", Code::TrimPlace);
    let tab = r#"
base = panel("base", fabric = canvas, marks = {"m": (20 * cm, 35 * cm)},
    points = {"a": (0 * cm, 0 * cm), "b": (40 * cm, 0 * cm), "c": (40 * cm, 40 * cm), "d": (0 * cm, 40 * cm)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")})
p = piece("p", base)
plain([p.bottom, p.right, p.top, p.left])
tape = strap("tape", bought = "webbing", width = 3 * cm, length = 20 * cm)
steps([attach(tape.start, to = p, at = "m")])
"#;
    mistake(
        tab,
        "(20 * cm, 35 * cm)",
        "(20 * cm, 39.8 * cm)",
        Code::TrimPlace,
    );
}

/// A bag with a wing at one side. Its rim is as long either way, and only the outline says that the lining
/// was cut the wrong way around. `{sides}` are the things to make.
#[test]
fn a_lining_goes_into_its_shell_one_way_around() {
    let mitts = |sides: &str, lining_is_mirrored: &str, inserted: &str| {
        found(&format!(
            r#"
shape = panel("shape", fabric = canvas,
    points = {{"a": (0 * cm, 0 * cm), "b": (16 * cm, 0 * cm), "c": (16 * cm, 10 * cm), "d": (22 * cm, 18 * cm), "e": (16 * cm, 24 * cm), "f": (0 * cm, 24 * cm)}},
    edges = {{"wrist": line("a", "b"), "low": line("b", "c"), "wing": line("c", "d"), "over": line("d", "e"), "top": line("e", "f"), "side": line("f", "a")}})
def around(p):
    return [p.low, p.wing, p.over, p.top, p.side]
def mitt(side, mirrored):
    lining_is_mirrored = {lining_is_mirrored}
    f, b = piece(side + "_f", shape, mirrored = mirrored), piece(side + "_b", shape, mirrored = not mirrored)
    lf, lb = piece(side + "_lf", shape, mirrored = lining_is_mirrored), piece(side + "_lb", shape, mirrored = not lining_is_mirrored)
    seam(side + "_shell", around(f), around(b), allowance = 1 * cm)
    seam(side + "_lining", around(lf), around(lb), allowance = 1 * cm, opening = (80 * pct, 95 * pct))
    seam(side + "_front", f.wrist, lf.wrist, allowance = 1 * cm)
    seam(side + "_back", b.wrist, lb.wrist, allowance = 1 * cm)
    tubes, rims = [sew(side + "_shell"), sew(side + "_lining")], [sew(side + "_front"), sew(side + "_back")]
    steps({inserted} + [turn(through = side + "_lining"), close(side + "_lining"), insert(lf, into = f)])
for side, mirrored in {sides}:
    mitt(side, mirrored)
"#
        ))
    };
    let both = r#"[("left", False), ("right", True)]"#;
    for order in ["tubes + rims", "rims + tubes"] {
        assert_eq!(mitts(both, "not mirrored", order), [], "a pair, {order}");
        let wrong = mitts(r#"[("left", False)]"#, "mirrored", order);
        assert!(wrong.contains(&Code::CornersApart), "{order}: {wrong:?}");
    }
    // Two pieces that no seam joins are alike as well, and were forgotten.
    let loose = "a, b = piece('a', square), piece('b', square, mirrored = True)\nplain([a.bottom, a.right, a.top, a.left, b.bottom, b.right, b.top, b.left])\nsteps([manual('Look at them')])\n";
    assert_eq!(found(loose), [Code::SeparateParts]);
}

/// Two ears on one edge of a head each turn their corners where they are. That is no twist.
#[test]
fn two_limbs_beside_each_other_are_not_twisted() {
    let ears = r#"
head = panel("head", fabric = canvas,
    points = {"a": (0 * cm, 0 * cm), "b": (20 * cm, 0 * cm), "c": (20 * cm, 20 * cm), "e": (12 * cm, 20 * cm), "f": (8 * cm, 20 * cm), "d": (0 * cm, 20 * cm)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "seat_r": line("c", "e"), "mid": line("e", "f"), "seat_l": line("f", "d"), "left": line("d", "a")})
front, back = piece("front", head), piece("back", head, mirrored = True)
def ear(side):
    shape = panel("ear_" + side, fabric = canvas, points = {"a": (0 * cm, 0 * cm), "b": (8 * cm, 0 * cm), "t": (4 * cm, 9 * cm)},
        edges = {"base": line("a", "b"), "r": line("b", "t"), "l": line("t", "a")})
    o, i = piece(side + "_o", shape), piece(side + "_i", shape, mirrored = True)
    seam(side, [o.r, o.l], [i.r, i.l], allowance = 1 * cm)
    seam("seat_" + side, front.edge("seat_" + side), o.base, layer(i.base, face = "up"), back.edge("seat_" + side), allowance = 1 * cm)
    return [sew(side), turn(through = o.base)]
steps(ear("l") + ear("r"))
seam("mid", front.mid, back.mid, allowance = 1 * cm)
seam("sides", [front.left, front.bottom, front.right], [back.left, back.bottom, back.right], allowance = 1 * cm, opening = (35 * pct, 65 * pct))
steps([sew("seat_l"), sew("mid"), sew("seat_r"), sew("sides"), turn(through = "sides"), close("sides")])
"#;
    assert_eq!(found(ears), []);
}

/// A strap that is never made is told once, and so is one that is made too late.
#[test]
fn a_loop_without_its_steps_is_told_once() {
    let loops = r#"
front, back = piece("front", square), piece("back", square, mirrored = True)
loop = strap("loop", fabric = canvas, width = 2 * cm, length = 10 * cm)
seam("side", front.right, back.right, allowance = 1 * cm, caught = [(loop.start, 5 * cm), (loop.end, 5 * cm)])
plain([front.top, front.bottom, front.left, back.top, back.bottom, back.left])
steps(loop.steps + [sew("side")])
"#;
    assert_eq!(found(loops), []);
    assert_eq!(
        found(&loops.replace("loop.steps + ", "")),
        [Code::StepOrder]
    );
    let late = loops.replace(
        "loop.steps + [sew(\"side\")]",
        "[sew(\"side\")] + loop.steps",
    );
    assert_eq!(found(&late), [Code::StepOrder]);
}

/// All that is wrong in the same way is in one message.
#[test]
fn a_message_names_every_piece_and_every_seam() {
    let source = r#"
load("@blocks/shapes.star", "rectangle")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, origin = given_by("test"))
cotton = material("cotton", construction = "woven", usable_width = 60 * cm, origin = given_by("test"))
outer = rectangle("outer", canvas, 70 * cm, 70 * cm)
lining = rectangle("lining", cotton, 70 * cm, 70 * cm)
a, b, c, d = piece("a", outer), piece("b", outer), piece("c", lining), piece("d", lining)
for name, x, y in [("shell", a, b), ("inside", c, d)]:
    seam(name, edges(x), edges(y, backward = True), allowance = 1 * cm, opening = (0.05, 0.1), open_for = "a test")
steps([sew("shell"), sew("inside")])
"#;
    let found = check(&evaluate("test.star", source).expect("the design runs"));
    let messages: Vec<&str> = found.iter().map(|d| d.message.as_str()).collect();
    let is_there = |text: &str| messages.iter().any(|m| m.contains(text));
    assert!(
        is_there(
            "pieces \"c\" and \"d\" are 720 mm across the grain, but \"cotton\" is 600 mm wide"
        ),
        "{messages:?}"
    );
    assert!(
        is_there("no step turns it after seams \"inside\" and \"shell\""),
        "{messages:?}"
    );
}
