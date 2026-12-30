//! Blocks: the built-in ones, and those of a project.

mod common;

use std::path::Path;

use common::evaluate;
use seamwright_core::{Code, Design, Diagnostic, Severity, check, patterns};
use seamwright_lang::compile;

fn design(source: &str) -> Design {
    evaluate("test.star", source).expect("the design runs")
}

/// The bag of the library is the pouch that is drawn by hand.
#[test]
fn the_bag_blocks_make_the_pouch() {
    let ours = design(&common::example("pouch"));
    let theirs = design(include_str!("designs/pouch.star"));
    let (ours, theirs) = (patterns(&ours), patterns(&theirs));
    assert_eq!((ours.len(), theirs.len()), (1, 1));
    assert_eq!(ours[0].cut_line, theirs[0].cut_line);
}

/// Every function that a design can call says what it takes and returns.
#[test]
fn every_built_in_block_is_explained() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/blocks");
    for file in std::fs::read_dir(folder).expect("the blocks") {
        let file = file.expect("a file").path();
        let source = std::fs::read_to_string(&file).expect("a block file");
        assert!(source.starts_with("\"\"\""), "{}", file.display());
        let lines: Vec<&str> = source.lines().collect();
        for pair in lines.windows(2).filter(|w| w[0].starts_with("def ")) {
            assert!(pair[1].starts_with("    \"\"\""), "{}", pair[0]);
        }
    }
}

const PAD: &str = r#"
load("@blocks/shapes.star", "rectangle")
def pad(fabric, size):
    shape = rectangle("shape", fabric, size, size)
    front, back = piece("front", shape), piece("back", shape)
    seam("sides", [front.right, front.top, front.left], [back.left, back.top, back.right], allowance = 1 * cm)
    seam("base", front.bottom, back.bottom, allowance = 1 * cm, opening = (25 * pct, 75 * pct))
    require("size of the pad", front.right.length, equals = size)
    return struct(front = front, steps = [sew("sides"), sew("base"), turn(through = "base"), close("base")])
"#;

const PADS: &str = r#"
load("parts/pad.star", "pad")
canvas = material("canvas", construction = "woven", usable_width = 140 * cm)
small = block("small", pad, fabric = canvas, size = 20 * cm)
large = block("large", pad, fabric = canvas, size = 30 * cm)
steps(small.steps + large.steps + [insert(small.front, into = large.front), press("large_base")])
"#;

/// Runs a design from a folder with block files in it.
fn in_folder(source: &str, files: &[(&str, &str)]) -> Result<Design, Diagnostic> {
    let dir = tempfile::tempdir().expect("a temporary directory");
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("a writable directory");
        std::fs::write(path, text).expect("a writable directory");
    }
    let file = dir.path().join("design.star");
    evaluate(file.to_str().expect("a plain path"), source)
}

/// Each use has names of its own, and finds its own seams by the names that the block knows.
#[test]
fn a_block_can_be_used_twice() {
    let design = in_folder(PADS, &[("parts/pad.star", PAD)]).expect("the design runs");
    assert_eq!(check(&design), []);
    let pieces: Vec<&str> = design.pieces.keys().map(String::as_str).collect();
    assert_eq!(
        pieces,
        ["large_back", "large_front", "small_back", "small_front"]
    );
    let names: Vec<&str> = design
        .requirements
        .iter()
        .map(|r| r.name.as_str())
        .collect();
    assert_eq!(names, ["small size of the pad", "large size of the pad"]);
}

#[test]
fn errors_in_blocks_point_at_what_an_author_can_change() {
    let line = |source: &str, files: &[(&str, &str)]| {
        let found = in_folder(source, files).expect_err("the design is wrong");
        let at = found.source.clone().expect("a place");
        let file = Path::new(&at.file)
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        (file, at.line, found)
    };
    // In a file of the project, the line in it.
    let files = [("parts/pad.star", PAD)];
    let (file, at, found) = line(&PADS.replace("30 * cm", "30"), &files);
    assert_eq!((file.as_str(), at), ("pad.star", 4));
    assert!(
        found.message.contains("(in @blocks/shapes.star"),
        "{}",
        found.message
    );
    // In a built-in one, the line that calls it.
    let own =
        "load(\"@blocks/shapes.star\", \"rectangle\")\nr = rectangle(\"r\", 5, 3 * cm, 4 * cm)\n";
    let (file, at, _) = line(own, &[]);
    assert_eq!((file.as_str(), at), ("design.star", 2));

    // A shape is made once for all its pieces, and a block has a name for each use.
    let twice = |call: &str, load: &str| {
        let head = "f = material('f', construction = 'woven', usable_width = 1 * m, assumed = 't')";
        let source = format!("load(\"@blocks/{load}\")\n{head}\n[{call} for i in range(2)]\n");
        line(&source, &[]).2.help.expect("a help")
    };
    let shape = twice("circle('dot', f, 2 * cm)", "shapes.star\", \"circle");
    assert!(shape.contains("from one panel"), "{shape}");
}

#[test]
fn files_that_cannot_be_loaded_are_explained() {
    let load = |path: &str| format!("load(\"{path}\", \"x\")");
    let circle = [("a.star", load("b.star")), ("b.star", load("a.star"))];
    let circle: Vec<(&str, &str)> = circle.iter().map(|(n, t)| (*n, t.as_str())).collect();
    let makes = "x = material(\"m\", construction = \"woven\")";
    for (path, files, says) in [
        (
            "../secret.star",
            &[][..],
            "outside the folder of the design",
        ),
        ("/etc/hosts", &[], "outside the folder of the design"),
        ("none.star", &[], "none.star"),
        ("@blocks/none.star", &[], "The built-in ones are"),
        ("a.star", &circle, "load each other in a circle"),
        ("m.star", &[("m.star", makes)], "Put them into a function"),
    ] {
        let found = in_folder(&load(path), files).expect_err("the file cannot be loaded");
        assert_eq!(found.code, Code::Evaluation);
        assert!(found.message.contains(says), "{path}: {}", found.message);
    }
}

const POCKETS: &str = r#"
load("@blocks/bag.star", "bag", "line_with")
load("@blocks/pocket.star", "flap", "patch_pocket")
canvas = material("canvas", construction = "woven", usable_width = 140 * cm)
inside = dict(fabric = canvas, width = 30 * cm, height = 30 * cm, depth = 10 * cm)
shell = block("shell", bag, **inside)
lining = block("lining", bag, opening = (30 * pct, 70 * pct), **inside)
pocket = block("a", patch_pocket, fabric = canvas, onto = shell.front, at = (12 * cm, 10 * cm), width = 16 * cm, height = 14 * cm)
cover = block("a", flap, fabric = canvas, onto = shell.front, at = (11.7 * cm, 19 * cm), width = 16.6 * cm, height = 6 * cm)
first = pocket.steps + cover.steps
steps(first + line_with(shell, lining))
"#;

fn codes(source: &str) -> Vec<Code> {
    let mut codes: Vec<Code> = match evaluate("test.star", source) {
        Ok(design) => {
            let found = check(&design).into_iter();
            let blamed = found.filter(|d| d.severity != Severity::Note);
            blamed.map(|d| d.code).collect()
        }
        Err(error) => vec![error.code],
    };
    codes.dedup();
    codes
}

/// A pocket lies on its panel, is finished before it is sewn on, and is sewn on before the lining
/// is behind it.
#[test]
fn a_pocket_is_sewn_on_at_the_right_place_and_time() {
    assert_eq!(codes(POCKETS), []);
    for (right, wrong, code) in [
        (
            "at = (12 * cm, 10 * cm)",
            "at = (30 * cm, 10 * cm)",
            Code::TrimPlace,
        ),
        (
            "width = 16 * cm, height = 14 * cm",
            "width = 60 * cm, height = 14 * cm",
            Code::TrimPlace,
        ),
        (
            "first + line_with(shell, lining)",
            "line_with(shell, lining) + first",
            Code::StepOrder,
        ),
        (
            "pocket.steps + cover.steps",
            "pocket.steps[2:] + pocket.steps[:2] + cover.steps",
            Code::StepOrder,
        ),
        (
            "pocket.steps + cover.steps",
            "pocket.steps + cover.steps[4:] + cover.steps[:4]",
            Code::StepOrder,
        ),
        (
            "line_with(shell, lining)",
            "line_with(lining, shell)",
            Code::Evaluation,
        ),
    ] {
        assert!(POCKETS.contains(right), "{right}");
        let found = codes(&POCKETS.replace(right, wrong));
        assert!(found.contains(&code), "{wrong}: {found:?}");
    }
    let short = POCKETS.replace("opening = (30 * pct, 70 * pct), **inside", "opening = (30 * pct, 70 * pct), fabric = canvas, width = 30 * cm, height = 22 * cm, depth = 10 * cm");
    assert!(codes(&short).contains(&Code::UnmetRequirement));
}

#[test]
fn a_patch_can_lie_at_a_mark() {
    let sewn = |at: &str| {
        let source = format!(
            r#"load("@blocks/shapes.star", "circle", "rectangle")
felt = material("felt", construction = "nonwoven", usable_width = 1 * m, assumed = "a test")
face = piece("face", rectangle("face", felt, 20 * cm, 20 * cm, marks = {{"eye": (7 * cm, 12 * cm), "smile": [(5 * cm, 5 * cm), (9 * cm, 5 * cm)]}}))
eye = piece("eye", circle("eye", felt, 2 * cm))
steps([sew_on(eye, onto = face, at = {at}, edges = [eye.ne, eye.nw, eye.sw, eye.se])])
"#
        );
        in_folder(&source, &[]).map(|design| design.steps)
    };
    let steps = sewn("\"eye\"").expect("a mark is a place");
    assert_eq!(steps, sewn("(7 * cm, 12 * cm)").expect("a place"));
    for (at, why) in [
        ("\"eey\"", "face has no mark \"eey\", did you mean \"eye\"?"),
        ("\"smile\"", "is a line"),
        ("7 * cm", "or the name of a mark"),
    ] {
        let found = sewn(at).expect_err("a wrong place").message;
        assert!(found.contains(why), "{found}");
    }
}

#[test]
fn a_block_without_a_name_is_used_once() {
    let twice = "load(\"@blocks/bag.star\", \"bag\")\nm = material(\"m\", construction = \"woven\")\nfor i in range(2):\n    bag(m, 20 * cm, 20 * cm, 5 * cm)\n";
    let found = evaluate("test.star", twice).expect_err("two panels have one name");
    assert_eq!(found.source.expect("a place").line, 4);
    assert!(found.help.expect("a hint").contains("block(\"left\", bag"));
}

/// The help names the function that ran twice, whichever built-in one it uses for its shape.
#[test]
fn the_help_for_a_name_given_twice_names_the_function() {
    let start = r#"
load("@blocks/pocket.star", "patch_pocket")
load("@blocks/shapes.star", "rectangle")
canvas = material("canvas", construction = "woven")
front = piece("front", rectangle("front", canvas, 60 * cm, 70 * cm))
def side(name):
    return piece(name, rectangle("side", canvas, 10 * cm, 10 * cm))
def pocket(x):
    return patch_pocket(canvas, front, (x, 20 * cm), 18 * cm, 18 * cm)
"#;
    let help = |twice: &str| {
        let found =
            evaluate("test.star", &format!("{start}{twice}\n")).expect_err("a repeated name");
        found.help.expect("a hint")
    };
    let built_in = "patch_pocket(canvas, front, (5 * cm, 20 * cm), 18 * cm, 18 * cm)";
    let hint = help(&format!("a = {built_in}\nb = {built_in}"));
    assert!(hint.starts_with("to use patch_pocket() twice"), "{hint}");
    // One shape for both pieces is the better way in a function that only cuts them.
    let hint = help("a, b = side(\"a\"), side(\"b\")");
    assert!(
        hint.starts_with("cut all pieces of one shape") && hint.contains("block(\"left\", side, ")
    );
    let hint = help("a, b = [rectangle(\"side\", canvas, 1 * cm, 1 * cm) for i in range(2)]");
    assert!(hint.starts_with("cut all pieces of one shape") && !hint.contains("block("));
    assert!(help("a, b = pocket(5 * cm), pocket(35 * cm)").contains("block(\"left\", pocket, "));
}

#[test]
fn the_edges_of_a_piece_are_listed_in_order() {
    let source = r#"
load("@blocks/shapes.star", "rectangle")
canvas = material("canvas", construction = "woven")
plain = piece("plain", rectangle("plain", canvas, 60 * cm, 70 * cm))
folded = piece("folded", panel("folded", fabric = canvas, fold = "center",
    points = {"a": (0 * cm, 0 * cm), "b": (30 * cm, 0 * cm), "c": (30 * cm, 40 * cm), "d": (0 * cm, 40 * cm)},
    edges = {"low": line("a", "b"), "side": line("b", "c"), "top": line("c", "d"), "center": line("d", "a")},
    darts = {"d1": dart("top", at = 15 * cm, width = 2 * cm, depth = 9 * cm)}))
def told(list):
    return " ".join([str(e).split(" ")[1] for e in list])
"#;
    let told = |list: &str| {
        let run = compile("test.star", &format!("{source}print(told({list}))\n")).remove(0);
        run.printed.join("\n")
    };
    for (list, edges) in [
        (
            "edges(plain)",
            "plain.bottom plain.right plain.top plain.left",
        ),
        (
            "edges(plain, backward = True)",
            "plain.bottom plain.left plain.top plain.right",
        ),
        (
            "edges(plain, but = \"right\")",
            "plain.top plain.left plain.bottom",
        ),
        (
            "edges(plain, but = \"right\", backward = True)",
            "plain.bottom plain.left plain.top",
        ),
        (
            "edges(plain, but = [\"right\", \"top\"])",
            "plain.left plain.bottom",
        ),
        // Parts at a fold and at a dart are one edge.
        (
            "edges(folded, but = \"low\")",
            "folded.side_r folded.top folded.side_l",
        ),
    ] {
        assert_eq!(told(list), edges, "{list}");
    }
    let wrong = format!("{source}edges(plain, but = \"hem\")\n");
    let found = evaluate("test.star", &wrong).expect_err("no such edge");
    assert!(
        found
            .message
            .contains("has no edge \"hem\". It has bottom, right, top, left")
    );
}

/// What a check finds in a built-in block is reported at the line that made the block.
#[test]
fn findings_in_blocks_point_at_the_line_that_made_them() {
    let forgotten = POCKETS.replace("steps(first + line_with(shell, lining))", "steps(first)");
    let found = check(&design(&forgotten));
    assert_ne!(found, []);
    let files = found
        .iter()
        .filter_map(|d| d.source.as_ref())
        .map(|s| s.file.as_str());
    assert!(
        files.clone().all(|f| f == "test.star"),
        "{:?}",
        files.collect::<Vec<_>>()
    );
}

/// The findings of a design that uses blocks, apart from notes.
fn mistakes(source: &str) -> Vec<String> {
    let design = in_folder(source, &[]).unwrap_or_else(|e| panic!("{source}\n{e:?}"));
    let found = check(&design).into_iter();
    let found = found.filter(|d| d.severity != Severity::Note);
    found.map(|d| d.message).collect()
}

const CLOTH: &str = r#"
load("@blocks/shapes.star", "circle", "rectangle")
design("made of blocks")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.5 * mm)
"#;

#[test]
fn copies_are_sewn_in_rows_rings_and_grids() {
    let parasol = r#"load("@blocks/copies.star", "ring")
gore = outline("gore", [go("hem", right = 20 * cm), go("side", to = (0 * cm, 50 * cm)), go("center")], fabric = canvas, fold = "center")
gores = [piece("gore_%d" % i, gore) for i in range(6)]
canopy = ring("rib", gores, "side_r", "side_l")
rim = rim_of(gores[0].hem)
hem(rim, depth = 1 * cm)
require("around", rim.length, equals = 240 * cm)
steps(canopy.steps + [work(rim), turn(through = rim)])
"#;
    assert_eq!(mistakes(&(CLOTH.to_owned() + parasol)), [""; 0]);
    let quilt = r#"load("@blocks/copies.star", "grid")
square = rectangle("square", canvas, 3 * inch, 3 * inch)
rows = [[piece("s%d%d" % (r, c), square) for c in range(4)] for r in range(3)]
top = grid("top", rows)
around = rim_of(rows[0][0].bottom)
finish(around, "raw", allowance = 0.25 * inch)
require("around", around.length, equals = 42 * inch)
require("seams", len(top.seams), equals = 11)
steps(top.steps)
"#;
    assert_eq!(mistakes(&(CLOTH.to_owned() + quilt)), [""; 0]);
    let sleeves = r#"load("@blocks/copies.star", "pair", "ring")
shape = outline("sleeve", [go("cuff", right = 24 * cm), go("seam_a", to = (30 * cm, 40 * cm)), go("cap", to = (2 * cm, 44 * cm), leave = "up", arrive = "down"), go("seam_b")], fabric = canvas)
left, right = pair("sleeve", shape)
order = []
for side in [left, right]:
    closed = ring(side.name, [side], "seam_a", "seam_b")
    order += closed.steps
"#;
    let made = in_folder(&(CLOTH.to_owned() + sleeves), &[]).expect("a pair of sleeves");
    let mirrored = made
        .pieces
        .iter()
        .map(|(name, p)| (name.as_str(), p.mirrored));
    let wanted = [("left_sleeve", false), ("right_sleeve", true)];
    assert_eq!(mirrored.collect::<Vec<_>>(), wanted);
    assert_eq!(made.seams.len(), 2);
}

/// Each part of a strip is as long as its edge, and both sides of it are alike.
#[test]
fn a_strip_follows_edges() {
    let source = r#"load("@blocks/strips.star", "strip")
body = outline("body", [
    go("belly", to = (30 * cm, 0 * cm), leave = -20 * deg, arrive = 25 * deg),
    go("chest", to = (34 * cm, 12 * cm), leave = "smooth", arrive = "up"),
    go("back", to = (0 * cm, 12 * cm), leave = "up", arrive = "down", full = 0.3),
    go("rump"),
], fabric = canvas)
a, b = piece("a", body), piece("b", body, mirrored = True)
under = [a.belly, a.chest]
belly = strip("strip", under, [0 * cm, 9 * cm, 0 * cm], canvas)
one = seam("one", under, belly.near, allowance = 1 * cm)
two = seam("two", edges(b, like = under), belly.far, allowance = 1 * cm)
spine = seam("spine", [a.back, a.rump], edges(b, like = [a.back, a.rump]), allowance = 1 * cm, opening = (a.back.middle, 8 * cm))
for i, own in enumerate(under):
    require("part %d" % i, belly.near[i].length, equals = own.length, within = 0.01 * mm)
require("no ends", len([e for e in [belly.start, belly.end] if e]), equals = 0)
steps([sew(one), sew(two), sew(spine), turn(through = spine), stuff(spine, "fiberfill"), close(spine)])
"#;
    assert_eq!(mistakes(&(CLOTH.to_owned() + source)), [""; 0]);
}

#[test]
fn a_gusset_goes_between_two_like_pieces() {
    let tote = |back: &str, but: &str, width: &str| {
        format!(
            r#"{CLOTH}load("@blocks/strips.star", "gusset")
side = outline("side", [go("base", right = 30 * cm, round = 6 * cm), go("right", to = (34 * cm, 30 * cm)), go("top", left = 34 * cm), go("left", round = 4 * cm)], fabric = canvas)
front, back = piece("front", side), piece("back", side{back})
around = gusset("gusset", front, back, width = {width}, but = {but}, fabric = canvas)
rim = rim_of(front.top)
hem(rim, depth = 1 * cm)
steps(around.steps + [work(rim), turn(through = rim)])
"#
        )
    };
    let good = tote(", mirrored = True", "\"top\"", "8 * cm");
    assert_eq!(mistakes(&good), [""; 0]);
    for (source, says) in [
        (tote("", "\"top\"", "8 * cm"), "the wrong way around"),
        (
            tote(", mirrored = True", "\"top\"", "[8 * cm, 9 * cm]"),
            "needs 6 widths, but has 2",
        ),
        (
            tote(
                ", mirrored = True",
                "\"top\"",
                "[1, 1, 60, 60, 60, 60] * cm",
            ),
            "cannot go from a width of 10 mm to one of 600 mm",
        ),
    ] {
        let found = in_folder(&source, &[]).expect_err(says).message;
        assert!(found.contains(says), "{found}");
    }
}

#[test]
fn solids_have_their_sizes() {
    let source = r#"load("@blocks/solids.star", "ball", "box", "cone", "tray")
sheet = block("sheet", tray, canvas, 70 * cm, 120 * cm, 25 * cm)
require("around the tray", sheet.rim.length, equals = 380 * cm)
require("its height", sheet.tray.front_right_1.length, equals = 25 * cm)
hat = block("hat", cone, canvas, 18 * cm, 30 * cm)
require("around the hat", hat.rim.length, equals = pi * 18 * cm, within = 0.5 * mm)
require("its side", hat.cone.right.length, equals = hypot(9 * cm, 30 * cm))
require("no upper rim", 1 if hat.upper_rim else 0, equals = 0)
for name, high, count in [("steep", 25 * cm, 1), ("low", 8 * cm, 3), ("flat", 1 * cm, 4)]:
    shade = block(name, cone, canvas, 40 * cm, high, top = 20 * cm)
    require("around the %s one" % name, shade.rim.length, equals = pi * 40 * cm, within = 0.5 * mm)
    require("above the %s one" % name, shade.upper_rim.length, equals = pi * 20 * cm, within = 0.5 * mm)
    require("arcs of the %s one" % name, len(shade.rim.edges), at_least = count)
for n in [4, 6, 12]:
    toy = block("ball_%d" % n, ball, canvas, 20 * cm, gores = n)
    require("widest of %d" % n, toy.gores[0].distance("right_left", "left_right"), equals = pi * 10 * cm)
can = block("can", box, canvas, circle("round", canvas, 10 * cm), 18 * cm, parts = 3)
require("around the can", can.rim.length, equals = pi * 20 * cm, within = 0.5 * mm)
require("its parts", len(can.walls), equals = 3)
"#;
    let made = in_folder(&(CLOTH.to_owned() + source), &[]).unwrap_or_else(|e| panic!("{e:?}"));
    let missed = made.requirements.iter().filter(|r| r.miss() > r.within);
    let missed: Vec<_> = missed.map(|r| (&r.name, r.miss())).collect();
    assert!(missed.is_empty(), "{missed:?}");
}

/// The lid lies over the base, however unlike its two sides are, and wherever the wall is joined.
#[test]
fn a_box_is_not_twisted() {
    for parts in 1..=4 {
        for shape in [
            "rectangle(\"r\", canvas, 40 * cm, 25 * cm)",
            "circle(\"c\", canvas, 15 * cm)",
            "outline(\"o\", [go(\"low\", right = 40 * cm, round = 5 * cm), go(\"side\", up = 20 * cm), go(\"slope\", to = (0 * cm, 35 * cm)), go(\"back\")])",
        ] {
            let source = format!(
                r#"{CLOTH}load("@blocks/solids.star", "box")
made = box(canvas, {shape}, 8 * cm, lid = True, parts = {parts}, opening = 12 * cm)
steps(made.steps + [turn(through = made.last), stuff(made.last, "fiberfill"), close(made.last)])
"#
            );
            let found = mistakes(&source);
            let found: Vec<_> = found.iter().filter(|m| !m.contains("wide")).collect();
            assert!(found.is_empty(), "{parts} parts of {shape}: {found:?}");
        }
    }
}

#[test]
fn slips_with_solids_and_copies_are_explained() {
    for (source, says) in [
        (
            "load(\"@blocks/solids.star\", \"box\")\nbox(canvas, circle(\"c\", canvas, 5 * cm), 5 * cm, opening = (10 * pct, 20 * pct))",
            "the width of a gap",
        ),
        (
            "load(\"@blocks/solids.star\", \"cone\")\ncone(canvas, 10 * cm, 20 * cm, top = 12 * cm)",
            "wider at its lower end",
        ),
        (
            "load(\"@blocks/copies.star\", \"grid\")\ngrid(\"g\", [piece(\"a\", rectangle(\"r\", canvas, 5 * cm, 5 * cm))])",
            "a list of rows",
        ),
        (
            "load(\"@blocks/copies.star\", \"grid\")\ngrid(\"g\", [])",
            "a list of rows",
        ),
        (
            "load(\"@blocks/solids.star\", \"box\")\nbox(canvas, circle(\"c\", canvas, 5 * cm), 5 * cm, parts = 0)",
            "parts is a whole number from 1 on, but is 0",
        ),
        (
            "load(\"@blocks/solids.star\", \"ball\")\nball(canvas, 20 * cm, gores = 2)",
            "gores is a whole number from 3 on, but is 2",
        ),
        (
            "load(\"@blocks/strips.star\", \"strip\")\nstrip(\"s\", piece(\"a\", rectangle(\"r\", canvas, 5 * cm, 5 * cm)).top, 0 * cm, canvas)",
            "a width of more than 0",
        ),
        (
            "a, b = [piece(n, rectangle(\"r\" + n, canvas, 5 * cm, 5 * cm)) for n in [\"a\", \"b\"]]\nclosing = zipper(\"closing\")\nseam(\"s\", a.top, [closing.left, a.left], b.top, allowance = 1 * cm)",
            "a side of a zip is a layer of its own",
        ),
        (
            "a, b = [piece(n, rectangle(\"r\" + n, canvas, 5 * cm, 5 * cm)) for n in [\"a\", \"b\"]]\nseam(\"s\", a.top, b.top, allowance = 1 * cm)\nseam(\"s\", a.left, b.right, allowance = 1 * cm)",
            "there already is a seam named \"s\", from line",
        ),
        (
            "a = piece(\"a\", rectangle(\"r\", canvas, 5 * cm, 5 * cm))\nclosure(\"s\", \"snap\", (a, (1 * cm, 1 * cm)), (a, (1 * cm, 1 * cm)))",
            "both halves are at the same place on \"a\"",
        ),
    ] {
        let found = in_folder(&(CLOTH.to_owned() + source + "\n"), &[])
            .expect_err(says)
            .message;
        assert!(found.contains(says), "{found}");
    }
    let one = "load(\"@blocks/strips.star\", \"strip\")\na = piece(\"a\", rectangle(\"r\", canvas, 30 * cm, 5 * cm))\ns = strip(\"s\", a.top, 4 * cm, canvas)\nrequire(\"long\", s.near[0].length, equals = 30 * cm)\n";
    let made = in_folder(&(CLOTH.to_owned() + one), &[]).expect("a strip along one edge");
    assert!(made.requirements[0].miss().abs() < 1e-9);
}
