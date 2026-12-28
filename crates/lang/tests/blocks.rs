//! Blocks: the built-in ones, and those of a project.

use std::path::Path;

use seamwright_kernel::{CutPattern, check, cut_parts, cut_patterns, layer_lengths};
use seamwright_lang::{evaluate, evaluate_fully, library};
use seamwright_model::{Code, Design, Diagnostic};

fn example(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name);
    std::fs::read_to_string(path).expect("the example exists")
}

fn design(source: &str) -> Design {
    evaluate("test.star", source).expect("the design runs")
}

/// Compares two designs, by the cut lines of their patterns in the order of `pieces`.
fn assert_same_cut(ours: &Design, theirs: &Design, pieces: &[(&str, &str)]) {
    let (ours, theirs) = (cut_patterns(ours), cut_patterns(theirs));
    let of = |all: &[CutPattern], piece: &str| {
        let found = all.iter().find(|p| p.pieces.iter().any(|n| n == piece));
        found
            .unwrap_or_else(|| panic!("no pattern for {piece}"))
            .cut_line
            .clone()
    };
    for (a, b) in pieces {
        let (p, q) = (of(&ours, a), of(&theirs, b));
        assert_eq!(p.len(), q.len(), "{a}");
        let widest = p
            .iter()
            .zip(&q)
            .map(|(p, q)| p.distance(*q))
            .fold(0.0, f64::max);
        assert!(widest < 1e-6, "{a}: {widest} mm apart");
    }
}

/// The part of an example up to a text, with what a block makes of the rest.
fn rest_from_blocks(name: &str, up_to: &str, load: &str, rest: &str) -> Design {
    let source = example(name);
    let head = &source[..source.find(up_to).expect("the example has this line")];
    let design = design(&format!("{load}\n{head}\n{rest}"));
    assert_eq!(check(&design), [], "{name}");
    design
}

#[test]
fn the_skirt_blocks_make_the_skirt() {
    let ours = rest_from_blocks(
        "skirt.star",
        "waist_quarter = (waist",
        "load(\"@blocks/skirt.star\", \"skirt\", \"waistband\")",
        r"
s = skirt(twill, waist = waist + waist_ease, hip = hip + hip_ease, length = length, hip_depth = hip_depth)
b = waistband(twill, s.waist)
hem(s.hems, depth = 2 * cm)
steps(s.steps + b.steps + [turn(through = s.front.hem), work(s.hems)])
",
    );
    let theirs = design(&example("skirt.star"));
    let pieces = ["front", "back_right", "waistband"].map(|p| (p, p));
    assert_same_cut(&ours, &theirs, &pieces);
}

#[test]
fn the_bag_blocks_make_the_pouch() {
    let ours = rest_from_blocks(
        "pouch.star",
        "# One side of the bag.",
        "load(\"@blocks/bag.star\", \"bag\", \"line_with\")",
        r#"
finished = dict(width = width, height = height, depth = depth)
shell = block("shell", bag, fabric = canvas, **finished)
lining = block("lining", bag, fabric = cotton, opening = (30 * pct, 70 * pct), **finished)
steps(line_with(shell, lining))
"#,
    );
    let theirs = design(&example("pouch.star"));
    let pieces = ["shell_front", "lining_back"].map(|p| (p, p));
    assert_same_cut(&ours, &theirs, &pieces);
}

#[test]
fn the_top_blocks_make_the_top() {
    let shirt = example("shirt.star");
    let sleeve = ", under = 20 * cm";
    assert!(shirt.contains(sleeve));
    let ours = design(&shirt.replace(sleeve, ""));
    let theirs = design(&example("top.star"));
    let pieces = ["front", "back", "sleeve_left"].map(|p| (p, p));
    assert_same_cut(&ours, &theirs, &pieces);
}

/// Each part of the belly is as long as the edge that it is sewn to, and nothing was solved for that.
#[test]
fn a_gusset_is_as_long_as_the_sides() {
    let toy = design(&example("dinosaur.star"));
    assert!(toy.unknowns.is_empty(), "{:?}", toy.unknowns);
    let mut parts = 0;
    for (name, seam) in toy
        .seams
        .iter()
        .filter(|(name, _)| name.starts_with("belly_"))
    {
        let last = seam.layers.len() - 1;
        let lengths = layer_lengths(&toy, seam);
        let length = lengths.iter().find(|l| l.layer == last).expect("a belly");
        let miss = (length.actual_mm - length.first_mm).abs();
        assert!(miss < 0.05, "{name} misses by {miss} mm");
        parts += 1;
    }
    assert_eq!(parts, 10);
}

/// Ends that are not points are edges, and a wrong number of widths is told.
#[test]
fn a_gusset_can_have_blunt_ends() {
    let strip = |widths: &str| {
        in_folder(
            &format!(
                r#"load("@blocks/shapes.star", "rectangle")
load("@blocks/toy.star", "gusset")
f = material("f", construction = "woven", usable_width = 1 * m, origin = assumed_from("a test"))
side = piece("side", rectangle("side", f, 10 * cm, 30 * cm))
belly = gusset(f, along = [side.right.part(0, 0.4), side.right.part(0.4, 1)], widths = {widths})
print(belly.strip.last.length, belly.strip.first.length)
"#
            ),
            &[],
        )
    };
    let blunt = strip("[4 * cm, 8 * cm, 6 * cm]").expect("it runs");
    // It leans outward and back in, so it is a little less high than the 300 mm of its sides.
    let height = blunt.panels["strip"].points["side_2_r"].y_mm;
    assert!((290.0..300.0).contains(&height), "{height}");
    assert!(
        strip("[0 * cm, 8 * cm, 6 * cm]").is_err(),
        "a point is no edge"
    );
    let wrong = strip("[4 * cm, 8 * cm]").expect_err("a width is missing");
    assert!(
        wrong.message.contains("needs 3 widths, and has 2"),
        "{}",
        wrong.message
    );
    let wide = strip("[4 * cm, 60 * cm, 6 * cm]").expect_err("too wide");
    assert!(
        wide.message.contains("cannot go 280.0 mm to the side"),
        "{}",
        wide.message
    );
}

/// Every built-in file says what it is for, and every function that a design can call says what it
/// takes and returns.
#[test]
fn every_built_in_block_is_explained() {
    for (file, source) in library() {
        assert!(source.starts_with("\"\"\""), "{file}");
        let lines: Vec<&str> = source.lines().collect();
        for (i, line) in lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.starts_with("def "))
        {
            assert!(lines[i + 1].starts_with("    \"\"\""), "{file}: {line}");
        }
        design(&format!(
            "load(\"@blocks/{file}\", \"{}\")",
            first_function(source)
        ));
    }
}

fn first_function(source: &str) -> &str {
    let start = source.find("\ndef ").expect("a function") + 5;
    let end = source[start..].find('(').expect("its arguments");
    &source[start..start + end]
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
canvas = material("canvas", construction = "woven", usable_width = 140 * cm, origin = given_by("test"))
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
        let head = "f = material('f', construction = 'woven', usable_width = 1 * m, origin = assumed_from('t'))";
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
    let makes = "x = material(\"m\", construction = \"woven\", origin = given_by(\"t\"))";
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
canvas = material("canvas", construction = "woven", usable_width = 140 * cm, origin = given_by("test"))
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
        Ok(design) => check(&design).iter().map(|d| d.code).collect(),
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

/// The pattern shows where a pocket goes: on a half for a pair of them, and on the whole for one.
#[test]
fn a_patch_can_lie_at_a_mark() {
    let sewn = |at: &str| {
        let source = format!(
            r#"load("@blocks/shapes.star", "circle", "rectangle")
felt = material("felt", construction = "nonwoven", usable_width = 1 * m, origin = assumed_from("a test"))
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
        ("7 * cm", "a place (x, y), or the name of a mark"),
    ] {
        let found = sewn(at).expect_err("a wrong place").message;
        assert!(found.contains(why), "{found}");
    }
}

#[test]
fn pockets_are_marked_on_the_pattern() {
    let front = |pockets: &str| {
        let source = r#"
load("@blocks/pocket.star", "patch_pocket")
canvas = material("canvas", construction = "woven", usable_width = 140 * cm, origin = given_by("test"))
front = piece("front", panel("front", fabric = canvas, fold = "center",
    points = {"a": (0 * cm, 0 * cm), "b": (30 * cm, 0 * cm), "c": (30 * cm, 40 * cm), "d": (0 * cm, 40 * cm)},
    edges = {"low": line("a", "b"), "side": line("b", "c"), "top": line("c", "d"), "center": line("d", "a")}))
def pocket(name, x):
    return block(name, patch_pocket, fabric = canvas, onto = front, at = (x, 5 * cm), width = 12 * cm, height = 12 * cm).steps
"#;
        let design = design(&format!("{source}\nsteps({pockets})"));
        let patterns = cut_patterns(&design);
        patterns
            .into_iter()
            .find(|p| p.panel == "front")
            .expect("the front")
    };
    let pair = front("pocket(\"right\", 6 * cm) + pocket(\"left\", -18 * cm)");
    assert!(pair.fold.is_some());
    let names: Vec<&str> = pair.marks.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["right_pocket / left_pocket"]);
    // One in the middle is cut in two by the fold, and one at the side needs the whole pattern.
    for (one, is_halved) in [
        ("pocket(\"right\", 6 * cm)", false),
        ("pocket(\"middle\", -6 * cm)", true),
    ] {
        let one = front(one);
        assert_eq!(one.fold.is_some(), is_halved);
        assert_eq!(one.marks.len(), 1);
    }
}

#[test]
fn a_block_without_a_name_is_used_once() {
    let twice = "load(\"@blocks/bag.star\", \"bag\")\nm = material(\"m\", construction = \"woven\", origin = given_by(\"t\"))\nfor i in range(2):\n    bag(m, 20 * cm, 20 * cm, 5 * cm)\n";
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
canvas = material("canvas", construction = "woven", origin = given_by("test"))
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
canvas = material("canvas", construction = "woven", origin = given_by("test"))
plain = piece("plain", rectangle("plain", canvas, 60 * cm, 70 * cm))
folded = piece("folded", panel("folded", fabric = canvas, fold = "center",
    points = {"a": (0 * cm, 0 * cm), "b": (30 * cm, 0 * cm), "c": (30 * cm, 40 * cm), "d": (0 * cm, 40 * cm)},
    edges = {"low": line("a", "b"), "side": line("b", "c"), "top": line("c", "d"), "center": line("d", "a")},
    darts = {"d1": dart("top", at = 15 * cm, width = 2 * cm, depth = 9 * cm)}))
def told(list):
    return " ".join([str(e).split(" ")[1] for e in list])
"#;
    let told = |list: &str| {
        let run = evaluate_fully("test.star", &format!("{source}print(told({list}))\n"));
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

/// Its only piece, the panel that is cut in one shape, or the pieces that happen to have one shape.
#[test]
fn a_part_is_named_after_what_it_holds() {
    let named = |pieces: &str| {
        let source = format!(
            r#"
load("@blocks/shapes.star", "rectangle")
felt = material("felt", construction = "nonwoven", origin = given_by("test"))
def raw(*pieces):
    for p in pieces:
        finish([p.bottom, p.right, p.top, p.left], "raw", allowance = 0 * mm)
def slanted(name):
    return panel(name, fabric = felt, points = {{"a": (0 * cm, 0 * cm), "b": (9 * cm, 0 * cm), "c": (7 * cm, 5 * cm), "d": (0 * cm, 5 * cm)}},
        edges = {{"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")}})
square, tile, wing = rectangle("square", felt, 4 * cm, 4 * cm), rectangle("tile", felt, 4 * cm, 4 * cm), slanted("wing")
raw({pieces})
"#
        );
        let parts = cut_parts(&design(&source));
        let names: Vec<String> = parts.into_iter().map(|p| p.name).collect();
        names.join(", ")
    };
    for (pieces, names) in [
        ("piece(\"one\", square)", "one"),
        ("piece(\"one\", square), piece(\"two\", square)", "square"),
        ("piece(\"one\", square), piece(\"two\", tile)", "one two"),
        (
            "piece(\"a\", square), piece(\"b\", tile), piece(\"c\", tile), piece(\"d\", tile)",
            "a and 3 more",
        ),
        (
            "piece(\"left\", wing), piece(\"right\", wing, mirrored = True)",
            "left, right",
        ),
        (
            "piece(\"a\", wing), piece(\"b\", wing), piece(\"c\", wing, mirrored = True), piece(\"d\", wing, mirrored = True)",
            "wing, wing turned over",
        ),
        // One shape of a panel that is cut in two shapes: the second one has an allowance.
        (
            "piece(\"a\", square), piece(\"b\", square))\nother = piece(\"c\", square)\nfinish([other.bottom, other.right, other.top, other.left], \"raw\", allowance = 5 * mm",
            "a b, c",
        ),
    ] {
        assert_eq!(named(pieces), names, "{pieces}");
    }
}
