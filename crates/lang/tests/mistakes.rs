//! Mistakes that people make with real products, and the right version of each next to it.

use seamwright_kernel::check;
use seamwright_lang::evaluate;
use seamwright_model::Code;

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
