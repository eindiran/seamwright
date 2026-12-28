//! Runs the command, and reads its files back with crates that did not write them.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use lopdf::Document;
use lopdf::content::Content;

const POINTS_PER_MM: f64 = 72.0 / 25.4;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn seamwright(args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_seamwright"));
    command
        .args(args)
        .current_dir(root())
        .output()
        .expect("the command runs")
}

fn export(paper: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let to = dir.path().to_str().expect("a plain path");
    let out = seamwright(&["export", "examples/pouch.star", "-o", to, "--paper", paper]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    dir
}

/// A PDF's coordinate system: what x and y are multiplied by, and what is added.
type Place = ((f64, f64), (f64, f64));

/// The lines on each page of a PDF in millimeters from the lower left, before clipping.
fn pdf_paths(file: &Path) -> Vec<Vec<Vec<(f64, f64)>>> {
    let document = Document::load(file).expect("a readable PDF");
    let page = |id| {
        let bytes = document.get_page_content(id);
        let mut paths: Vec<Vec<(f64, f64)>> = Vec::new();
        let mut place: Place = ((1.0, 1.0), (0.0, 0.0));
        let mut saved: Vec<Place> = Vec::new();
        for op in Content::decode(&bytes).expect("valid operators").operations {
            let number = |i: usize| f64::from(op.operands[i].as_float().expect("a number"));
            let at = |(scale, by): Place| {
                let (x, y) = (number(0) * scale.0 + by.0, number(1) * scale.1 + by.1);
                (x / POINTS_PER_MM, y / POINTS_PER_MM)
            };
            match op.operator.as_str() {
                "q" => saved.push(place),
                "Q" => place = saved.pop().expect("as many ends as starts"),
                // Turned text is of no interest here, so only scale and shift are followed.
                "cm" => {
                    let (scale, by) = place;
                    place = (
                        (scale.0 * number(0), scale.1 * number(3)),
                        (by.0 + scale.0 * number(4), by.1 + scale.1 * number(5)),
                    );
                }
                "m" => paths.push(vec![at(place)]),
                "l" => paths.last_mut().expect("a path has begun").push(at(place)),
                _ => {}
            }
        }
        paths
    };
    document.get_pages().into_values().map(page).collect()
}

fn size(path: &[(f64, f64)]) -> (f64, f64) {
    let span = |pick: fn(&(f64, f64)) -> f64| {
        let values = || path.iter().map(pick);
        values().fold(f64::NEG_INFINITY, f64::max) - values().fold(f64::INFINITY, f64::min)
    };
    (span(|p| p.0), span(|p| p.1))
}

fn assert_near(actual: (f64, f64), wanted: (f64, f64)) {
    let miss = (actual.0 - wanted.0).abs().max((actual.1 - wanted.1).abs());
    assert!(miss < 0.01, "{actual:?} is not {wanted:?}");
}

#[test]
fn the_pdf_is_at_true_size_on_both_papers() {
    for (paper, step_mm) in [("a4", 180.0), ("letter", 185.9)] {
        let dir = export(paper);
        let pages = pdf_paths(&dir.path().join(format!("pouch-{paper}.pdf")));
        let of_size = |page: &[Vec<(f64, f64)>], wanted: (f64, f64)| {
            let is_near = |a: f64, b: f64| (a - b).abs() < 0.01;
            let found = page.iter().find(|path| {
                let (width, height) = size(path);
                is_near(width, wanted.0) && is_near(height, wanted.1)
            });
            found.cloned()
        };
        assert!(
            of_size(&pages[0], (100.0, 100.0)).is_some(),
            "the square to measure"
        );
        // The bag's cut line, whole on every page before it is clipped.
        let cuts = pages.iter().map(|page| of_size(page, (300.0, 200.0)));
        let tiles: Vec<_> = pages
            .iter()
            .zip(cuts)
            .filter_map(|(p, cut)| Some((p, cut?)))
            .collect();
        assert_eq!(
            tiles.len(),
            2,
            "one pattern for both fabrics, on two {paper} pages"
        );
        // The pattern moves left by one step from a page to its neighbor, and the crosses stay.
        for pair in tiles.chunks(2) {
            let (left, right) = (pair[0].1[0], pair[1].1[0]);
            assert_near((left.0 - right.0, left.1 - right.1), (step_mm, 0.0));
            let crosses = |page: &[Vec<(f64, f64)>]| -> Vec<_> {
                let arm = |path: &&Vec<(f64, f64)>| {
                    path.len() == 2 && {
                        let (width, height) = size(path);
                        (width + height - 8.0).abs() < 0.01 && width.min(height) < 0.01
                    }
                };
                page.iter().filter(arm).cloned().collect()
            };
            assert_eq!(crosses(pair[0].0).len(), 8);
            assert_eq!(crosses(pair[0].0), crosses(pair[1].0));
        }
    }
}

/// Exports the pouch in a style, and returns the SVG.
fn svg_in_style(style: &str) -> String {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let file = dir.path().join("own.toml");
    std::fs::write(&file, style).expect("a writable directory");
    let (file, to) = (
        file.to_str().expect("a plain path"),
        dir.path().to_str().expect("a plain path"),
    );
    let out = seamwright(&["export", "examples/pouch.star", "-o", to, "--style", file]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::read_to_string(dir.path().join("pouch.svg")).expect("the SVG was written")
}

#[test]
fn a_style_file_changes_colors_fonts_and_boxes() {
    let svg = svg_in_style(
        r##"
[lines.cut]
color = "#123456"
[text.title]
font = "Arial"
case = "upper"
[boxes.title]
fill = "#abcdef"
[materials.cotton]
color = "#fedcba"
[title]
lines = ["name", "text"]
text = "Fern & Thread"
[svg]
text = "text"
"##,
    );
    assert!(
        svg.contains("class=\"cut\" fill=\"none\" stroke=\"#123456\""),
        "{svg}"
    );
    assert!(svg.contains("class=\"title\" fill=\"#abcdef\""), "{svg}");
    assert!(svg.contains("class=\"piece\" fill=\"#fedcba\""), "{svg}");
    let title = svg
        .lines()
        .find(|l| l.contains(">LINING<"))
        .expect("the name in capitals");
    assert!(
        title.contains("font-family=\"'Arial', sans-serif\""),
        "{title}"
    );
    assert!(!svg.contains("Cut 2"), "{svg}");
    assert!(svg.contains(">Fern &amp; Thread<"), "{svg}");
}

/// What the command prints is a style file as it stands.
#[test]
fn a_printed_style_can_be_used_as_a_file() {
    let printed = seamwright(&["style"]);
    let own = svg_in_style(&String::from_utf8(printed.stdout).expect("text"));
    let dir = export("a4");
    assert_eq!(
        own,
        std::fs::read_to_string(dir.path().join("pouch.svg")).unwrap()
    );
}

/// The lines change only on purpose. To accept a change, run the test with `UPDATE_GOLDEN=1` and
/// look at the difference. Texts are left out, because they depend on the fonts that are there.
#[test]
fn the_svg_is_the_stored_one_and_at_true_size() {
    let svg = svg_in_style("[header]\nshow = false\n[show]\ngrain = false\nnotes = false\n");
    let classes = ["cut", "sew", "notch", "piece", "allowance"];
    let is_kept = |line: &&str| {
        line.starts_with("<svg")
            || classes
                .iter()
                .any(|class| line.contains(&format!("class=\"{class}\"")))
    };
    let lines: Vec<&str> = svg.lines().filter(is_kept).collect();
    let lines = lines.join("\n") + "\n";
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/pouch.txt");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&golden, &lines).unwrap();
    }
    assert_eq!(lines, std::fs::read_to_string(&golden).unwrap());

    let document = roxmltree::Document::parse(&svg).unwrap();
    let page = document.root_element();
    // One unit of the drawing is one millimeter on paper.
    let mm = |name| page.attribute(name).unwrap().strip_suffix("mm").unwrap();
    assert_eq!(
        page.attribute("viewBox").unwrap(),
        format!("0 0 {} {}", mm("width"), mm("height"))
    );
    let cuts: Vec<Vec<(f64, f64)>> = document
        .descendants()
        .filter(|n| n.tag_name().name() == "polygon")
        .filter(|n| n.attribute("class") == Some("cut"))
        .map(|n| {
            let pairs = n.attribute("points").unwrap().split(' ');
            pairs
                .map(|p| {
                    let (x, y) = p.split_once(',').unwrap();
                    (x.parse().unwrap(), y.parse().unwrap())
                })
                .collect()
        })
        .collect();
    assert_eq!(cuts.len(), 2);
    for cut in &cuts {
        assert_near(size(cut), (300.0, 200.0));
    }
}

/// The bag is the same left and right, so every notch has a mirror image on its pattern.
#[test]
fn the_pouchs_notches_are_symmetric() {
    let dir = export("a4");
    let svg = std::fs::read_to_string(dir.path().join("pouch.svg")).unwrap();
    let points = |line: &str| -> Vec<(f64, f64)> {
        let list = line
            .split("points=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        list.split(' ')
            .map(|p| {
                p.split_once(',')
                    .map(|(x, y)| (x.parse().unwrap(), y.parse().unwrap()))
                    .unwrap()
            })
            .collect()
    };
    let mut patterns: Vec<(f64, Vec<(f64, f64)>)> = Vec::new();
    for line in svg.lines() {
        if line.starts_with("<polygon class=\"cut\"") {
            let cut = points(line);
            let low = cut.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
            patterns.push((low + size(&cut).0 / 2.0, Vec::new()));
        } else if line.starts_with("<polygon class=\"notch\"") {
            // The tip of the triangle.
            patterns.last_mut().unwrap().1.push(points(line)[1]);
        }
    }
    // The lining has two marks at its opening instead of one in the middle of the base. The first pattern is
    // for both, and has all three.
    assert_eq!(
        patterns.iter().map(|p| p.1.len()).collect::<Vec<_>>(),
        [6, 4]
    );
    for (center, notches) in &patterns {
        for (x, y) in notches {
            let image = 2.0 * center - x;
            assert!(
                notches
                    .iter()
                    .any(|n| (n.0 - image).abs() < 0.01 && (n.1 - y).abs() < 0.01)
            );
        }
    }
}

/// Runs a design made of rectangles and returns the text of the report with its lists.
fn check_rectangles(source: &str) -> String {
    let out = run_rectangles(source, &["--lists", "always"]);
    String::from_utf8(out.stdout).expect("text")
}

fn run_rectangles(source: &str, more: &[&str]) -> Output {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let file = dir.path().join("test.star");
    let head = r#"
canvas = material("canvas", construction = "woven", usable_width = 140 * cm, origin = given_by("test"))
def rectangle(name, w, h):
    return piece(name, panel(name, fabric = canvas,
        points = {"a": (0 * mm, 0 * mm), "b": (w, 0 * mm), "c": (w, h), "d": (0 * mm, h)},
        edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")}))
"#;
    std::fs::write(&file, head.to_owned() + source).expect("a writable directory");
    let mut args = vec!["check", file.to_str().expect("a plain path")];
    args.extend(more);
    seamwright(&args)
}

#[test]
fn instructions_have_the_numbers_that_a_sewer_needs() {
    let text = check_rectangles(
        r#"
skirt = rectangle("skirt", 60 * cm, 30 * cm)
ruffle = rectangle("ruffle", 90 * cm, 10 * cm)
band = rectangle("band", 60 * cm, 5 * cm)
seam("ruffle", skirt.bottom, layer(ruffle.top, ease = 50 * pct), allowance = 10 * mm)
seam("band", skirt.top, band.bottom, allowance = 10 * mm, kind = "lapped", opening = (20 * pct, 40 * pct))
steps([sew("ruffle"), sew("band")])
"#,
    );
    assert!(
        text.contains("Gather 900 mm of the top edge of ruffle to 600 mm."),
        "{text}"
    );
    assert!(
        text.contains("lay the top edge of skirt under the bottom edge of band, right sides up, overlapping by 20 mm"),
        "{text}"
    );
    let gap = "Leave it open between the notches at 120 mm and 240 mm from the right end of the top edge of skirt.";
    assert!(text.contains(gap), "{text}");
}

#[test]
fn the_shopping_list_adds_up() {
    let text = check_rectangles(
        r#"
box = rectangle("box", 40 * cm, 30 * cm)
lid = rectangle("lid", 40 * cm, 30 * cm)
ties = [cord("tie_%s" % i, "satin cord", diameter = 4 * mm, length = 30 * cm) for i in range(2)]
seam("side", box.right, lid.left, allowance = 15 * mm, caught = [(tie.start, (i + 1) * 10 * cm) for i, tie in enumerate(ties)])
finish([box.top, box.left], "bound")
fluff = filling("wool", firmness = "soft")
buy("snap", count = 2)
steps([sew("side"), stuff(through = box.bottom, filling = fluff, volume = 10 * cm * 20 * cm * 30 * cm)])
"#,
    );
    // Each cord is cut longer by the allowance of its seam.
    assert!(
        text.contains("satin cord, 4 mm thick: 64 cm, cut into 32 cm + 32 cm"),
        "{text}"
    );
    assert!(
        text.contains("wool: about 90 g for 6.0 liters, at 15 g per liter\n"),
        "{text}"
    );
    assert!(text.contains("Binding: 70 cm"), "{text}");
    assert!(text.contains("2 x snap"), "{text}");
}

const COVER: &str = r#"
cotton = material("cotton", construction = "woven", usable_width = WIDE * cm, origin = given_by("test"))
def rectangle(name, w, h):
    return panel(name, fabric = cotton,
        points = {"a": (0 * mm, 0 * mm), "b": (w, 0 * mm), "c": (w, h), "d": (0 * mm, h)},
        edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")},
        marks = {"spot": (20 * cm, 20 * cm)})
p = piece("cover", rectangle("cover", 40 * cm, LONG * cm))
finish([p.bottom, p.right, p.top, p.left], "raw", allowance = 0 * mm)
tie = strap("tie", bought = "cotton tape", width = 1 * cm, length = 20 * cm)
buy("snap", count = 3)
steps([attach(tie, to = p, at = "spot"), manual("Attach the snaps")])
"#;

fn cover(folder: &Path, name: &str, design: &str, wide: &str, long: &str) -> String {
    let source = format!("design({design})\n{COVER}");
    let source = source.replace("WIDE", wide).replace("LONG", long);
    let file = folder.join(name);
    std::fs::write(&file, source).expect("a writable directory");
    file.to_str().expect("a plain path").to_owned()
}

/// One long cover, and two short ones that fit beside it on the same fabric.
#[test]
fn several_designs_are_bought_and_cut_together() {
    let folder = tempfile::tempdir().expect("a temporary directory");
    let long = cover(folder.path(), "long.star", "\"long one\"", "90", "190");
    let short = cover(
        folder.path(),
        "short.star",
        "\"short one\", make = 2",
        "90",
        "90",
    );
    let alone = seamwright(&["check", &short]);
    let alone = String::from_utf8(alone.stdout).expect("text");
    for part in [
        "cotton: 90 cm of fabric that is 90 cm wide",
        "1. cotton tape, 10 mm wide: 40 cm, cut into 20 cm + 20 cm\n",
        "2. 6 x snap\n",
        "1. cover: cut 2 from cotton, 1 for each (400 mm",
        "Sew both, each like this:\n",
    ] {
        assert!(alone.contains(part), "{part}: {alone}");
    }

    let to = folder.path().join("out");
    let to = to.to_str().expect("a plain path");
    let out = seamwright(&["shop", &long, &short, "-o", to, "--paper", "letter"]);
    let text = String::from_utf8(out.stdout).expect("text");
    assert!(out.status.success(), "{text}");
    for part in [
        "1. long one\n  2. 2 x short one\n",
        "1. cotton: 190 cm of fabric",
        "1. cotton tape, 10 mm wide: 60 cm, cut into 20 cm + 20 cm + 20 cm\n",
        "2. 9 x snap\n",
        "2. short one, cover: cut 2 from cotton, 1 for each",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    let pdf = folder.path().join("out/cutting-layout-letter.pdf");
    let pages = Document::load(pdf)
        .expect("a readable PDF")
        .get_pages()
        .len();
    assert_eq!(pages, 2);

    // One name for two fabrics, a design with an error, and a file that is not there.
    let other = cover(folder.path(), "other.star", "\"other\"", "140", "50");
    let out = seamwright(&["shop", &long, &other]);
    assert_eq!(out.status.code(), Some(2));
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        said.contains("\"cotton\" is not the same fabric in \"long one\" and \"other\""),
        "{said}"
    );
    let none = cover(folder.path(), "none.star", "\"none\", make = 0", "90", "50");
    let out = seamwright(&["shop", &long, &none]);
    assert_eq!(out.status.code(), Some(1));
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(said.contains("make says how many"), "{said}");
}

/// Batting without a seam has no pages, and tape is bought by its length. One of the halves is cut turned
/// over.
#[test]
fn what_is_easier_to_measure_has_no_pages() {
    let text = check_rectangles(
        r#"
shape = panel("half", fabric = canvas,
    points = {"a": (0 * mm, 0 * mm), "b": (30 * cm, 0 * mm), "c": (30 * cm, 50 * cm), "d": (0 * mm, 50 * cm)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")},
    marks = {"closing": [(3 * cm, 3 * cm), (3 * cm, 47 * cm)]})
def around(p):
    return [p.bottom, p.right, p.top, p.left]
top, back, pad = piece("top", shape), piece("back", shape, mirrored = True), rectangle("pad", 30 * cm, 50 * cm)
finish(around(pad), "raw", allowance = 0 * mm)
hook = strap("hook", bought = "hook tape", width = 20 * mm, length = 44 * cm)
seam("around", around(top), around(back), allowance = 1 * cm, opening = (5 * pct, 20 * pct))
steps([attach(hook, to = back, at = "closing"), stack([pad, top]), sew("around"), turn(through = "around"), close("around")])
"#,
    );
    for part in [
        "half: cut 2 from canvas, 1 of them with the pattern turned over (back) (320 mm",
        "(300 mm across the grain, 500 mm along it): pad. Measure it on the fabric. The PDF has no pages",
        "hook tape, 20 mm wide: 44 cm\n",
        "Stitch hook onto back along the mark \"closing\"",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert_eq!(text.matches("Measure it").count(), 1, "{text}");
}

/// Its thread is on the list once, and its place is on the pattern, by a mark or by its own name.
#[test]
fn embroidery_has_a_place_and_a_thread() {
    let source = r#"
face = piece("face", panel("face", fabric = canvas, points = {"a": (0 * cm, 0 * cm), "b": (20 * cm, 0 * cm), "c": (10 * cm, 20 * cm)},
    edges = {"x": line("a", "b"), "y": line("b", "c"), "z": line("c", "a")}, marks = {"nose": (10 * cm, 5 * cm)}))
finish([face.x, face.y, face.z], "raw", allowance = 0 * mm)
steps([
    embroider("a heart", on = face, at = "nose", thread = "red thread"),
    embroider("a dot", on = face, at = (5 * cm, 3 * cm), thread = "red thread", note = "in satin stitch"),
])
"#;
    let text = check_rectangles(source);
    let first = "1. Embroider a heart on face with red thread, at the mark \"nose\".";
    let second =
        "2. Embroider a dot on face with red thread, at the mark \"a dot\". In satin stitch.";
    assert!(text.contains(first) && text.contains(second), "{text}");
    let buy = text
        .split("Buy, besides the fabric:\n")
        .nth(1)
        .expect("a list");
    assert!(buy.starts_with("  1. red thread\nCut:"), "{text}");
    assert!(
        text.contains("t: ok") || text.contains("test: ok"),
        "{text}"
    );
}

#[test]
fn a_pile_has_to_lie_one_way() {
    let source = "a = rectangle('a', 20 * cm, 20 * cm)\nvelvet = material('velvet', construction = 'woven', usable_width = 1 * m, one_way = True, origin = assumed_from('a test'))\nb = piece('b', panel('b', fabric = velvet, points = {'a': (0 * mm, 0 * mm), 'b': (1 * cm, 0 * mm), 'c': (0 * mm, 1 * cm)}, edges = {'x': line('a', 'b'), 'y': line('b', 'c'), 'z': line('c', 'a')}))\n";
    let text = check_rectangles(source);
    let lines = text.lines().filter(|l| l.contains("runs one way"));
    let lines: Vec<&str> = lines.collect();
    assert_eq!(lines.len(), 1, "{text}");
    assert!(lines[0].contains("velvet: "), "{text}");
}

/// Bound layers take one binding, and a zip is as long as its opening.
#[test]
fn bindings_and_zips_are_counted_once() {
    let text = check_rectangles(
        r#"
layers = [rectangle(name, 20 * cm, 20 * cm) for name in ["back", "batting", "front"]]
def around(p):
    return [p.bottom, p.right, p.top, p.left]
seam("edge", around(layers[0]), layer(around(layers[1]), face = "up"), layer(around(layers[2]), face = "up"), kind = "bound", allowance = 0 * mm)
bag = [rectangle(name, 30 * cm, 20 * cm) for name in ["one", "two"]]
seam("top", bag[0].top, bag[1].top, allowance = 1 * cm, opening = (10 * pct, 90 * pct))
steps([stack(layers), sew("edge"), sew("top"), insert_zip("top", what = "metal zip")])
"#,
    );
    assert!(text.contains("Binding: 80 cm"), "{text}");
    assert!(text.contains("metal zip, 24 cm long"), "{text}");
    assert!(
        text.contains("Bind all layers together in one go: 800 mm of binding"),
        "{text}"
    );
    // All of it fits side by side on 140 cm, and the bag is 21 cm high with its allowance.
    assert!(
        text.contains("canvas: 25 cm of fabric that is 140 cm wide"),
        "{text}"
    );
}

/// A reader such as `head` closes the pipe before everything is printed.
#[test]
fn a_reader_that_stops_early_is_no_failure() {
    use std::process::Stdio;
    let mut command = Command::new(env!("CARGO_BIN_EXE_seamwright"));
    let command = command.arg("guide").stdout(Stdio::piped());
    let mut child = command
        .stderr(Stdio::piped())
        .spawn()
        .expect("the command runs");
    drop(child.stdout.take());
    let out = child.wait_with_output().expect("the command ends");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A place in a seam is told from the edge that it lies on, and what goes through a hem before that
/// hem is sewn shut.
#[test]
fn places_and_gaps_are_told_where_they_are_needed() {
    let text = check_rectangles(
        r#"
backing, outer = [rectangle(n, 20 * cm, 20 * cm) for n in ["backing", "outer"]]
loop = strap("loop", fabric = canvas, width = 1 * cm, length = 10 * cm)
seam("edge", [backing.bottom, backing.left, backing.top, backing.right], [outer.bottom, outer.right, outer.top, outer.left],
     kind = "bound", allowance = 0 * mm, caught = [(loop.start, 43 * cm), (loop.end, 43 * cm)])
skirt = rectangle("skirt", 60 * cm, 30 * cm)
seam("back", skirt.left, skirt.right, allowance = 1 * cm)
hem([skirt.top, skirt.bottom], depth = 2 * cm)
band = elastic("band", width = 1 * cm, length = 50 * cm)
steps(loop.steps + [sew("edge"), sew("back"), turn(through = skirt.top), work([skirt.top]), work([skirt.bottom]),
      thread(band, through = skirt.top, note = "through a gap of 4 cm")])
"#,
    );
    assert!(text.contains("wrong sides together"), "{text}");
    assert!(text.contains("with its middle 30 mm from the "), "{text}");
    let on = "Catch both ends of loop, folded in half as a loop, on outer, with its middle";
    assert!(text.contains(on), "{text}");
    let end = " end of the top edge of backing and the rest of it lying inward. Once bound, fold it outward";
    assert!(text.contains(end), "{text}");
    assert!(
        text.contains("Step 7 pulls band through it, through a gap of 4 cm"),
        "{text}"
    );
    assert!(
        text.contains("7. Cut band 520 mm long. Pull band"),
        "{text}"
    );
    assert!(
        text.contains("20 mm over each other, sew them together"),
        "{text}"
    );
}

/// The other end of a pleat has a name that no author wrote.
#[test]
fn messages_use_the_names_of_the_author() {
    let source = r#"
shape = panel("shape", fabric = canvas, pleats = {"tuck": pleat("right", at = 8 * cm, depth = 1 * cm, to = "left", toward = "down")},
    points = {"a": (0 * cm, 0 * cm), "b": (18 * cm, 0 * cm), "c": (18 * cm, 17 * cm), "d": (0 * cm, 17 * cm)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")})
one = piece("one", shape)
two = rectangle("two", 18 * cm, 15 * cm)
seam("left", one.left, two.right, allowance = 1 * cm)
steps([sew("left"), turn(through = one.top)])
"#;
    let text = check_rectangles(source);
    assert!(text.contains("before \"one.tuck\" joins them"), "{text}");
    assert!(!text.contains("tuck_end"), "{text}");
    let quoted = check_rectangles(&source.replace("one.top)", "\"one.top\")"));
    assert!(quoted.contains("leave out the quotes"), "{quoted}");
}

/// Exports the skirt in some sizes, or in all of them, and returns the files' names and the SVG.
fn export_skirt(sizes: Option<&str>) -> (Vec<String>, String, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let to = dir.path().to_str().expect("a plain path");
    let mut args = vec!["export", "examples/skirt.star", "-o", to];
    args.extend(sizes.map(|s| ["--sizes", s]).into_iter().flatten());
    let out = seamwright(&args);
    let text = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{text}");
    let files = std::fs::read_dir(dir.path()).expect("the directory exists");
    let name = |f: std::io::Result<std::fs::DirEntry>| {
        f.expect("a file")
            .file_name()
            .to_string_lossy()
            .into_owned()
    };
    let mut names: Vec<String> = files.map(name).collect();
    names.sort();
    let is_svg = |n: &&String| Path::new(n).extension().is_some_and(|e| e == "svg");
    let svg = names.iter().find(is_svg).expect("an SVG");
    let svg = std::fs::read_to_string(dir.path().join(svg)).expect("a readable SVG");
    (names, svg, dir)
}

/// The width and height of each cut line of an SVG, in millimeters.
fn cut_sizes(svg: &str) -> Vec<(f64, f64)> {
    let document = roxmltree::Document::parse(svg).expect("valid XML");
    let cut = document
        .descendants()
        .filter(|n| n.attribute("class") == Some("cut") && n.has_attribute("points"));
    let size = |node: roxmltree::Node| {
        let points = node.attribute("points").expect("points").split_whitespace();
        let points: Vec<(f64, f64)> = points
            .map(|p| {
                let (x, y) = p.split_once(',').expect("x,y");
                (x.parse().expect("a number"), y.parse().expect("a number"))
            })
            .collect();
        let range = |of: fn(&(f64, f64)) -> f64| {
            let all = || points.iter().map(of);
            all().fold(f64::MIN, f64::max) - all().fold(f64::MAX, f64::min)
        };
        (range(|p| p.0), range(|p| p.1))
    };
    cut.map(size).collect()
}

/// Nested or alone, a size has the same cut lines.
#[test]
fn sizes_are_nested_or_drawn_alone() {
    let (names, nested, _dir) = export_skirt(None);
    assert_eq!(names, ["skirt-a4.pdf", "skirt.json", "skirt.svg"]);
    let (names, alone, _dir) = export_skirt(Some("42"));
    assert_eq!(names, ["skirt-42-a4.pdf", "skirt-42.json", "skirt-42.svg"]);
    let nested = cut_sizes(&nested);
    let alone = cut_sizes(&alone);
    // The key to the lines has a sample for each size, which is no pattern.
    let is_pattern = |s: &&(f64, f64)| s.1 > 1.0;
    assert_eq!(nested.iter().filter(is_pattern).count(), 6 * 3);
    let patterns: Vec<_> = alone.iter().filter(is_pattern).collect();
    assert_eq!(patterns.len(), 3);
    for (width, height) in patterns {
        let same = |s: &&(f64, f64)| (s.0 - width).abs() < 0.01 && (s.1 - height).abs() < 0.01;
        assert!(nested.iter().any(|s| same(&s)), "{width} x {height}");
    }
}

#[test]
fn a_report_has_every_size() {
    let out = seamwright(&["check", "examples/skirt.star", "--json"]);
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid JSON");
    let sizes = report["sizes"].as_array().expect("a list of sizes");
    assert_eq!(sizes.len(), 6);
    assert_eq!(sizes[4]["name"], "42");
    assert_eq!(sizes[4]["measurements"][1]["value"]["value"], 1070.0);
    assert_eq!(sizes[2]["is_base"], true);
    let cut = report["cutting_list"][0].as_str().expect("a text");
    assert!(
        cut.contains("265 / 275 / 285 / 295 / 308 / 320 mm across"),
        "{cut}"
    );

    let some = seamwright(&["check", "examples/skirt.star", "--sizes", "36,44"]);
    let text = String::from_utf8(some.stdout).expect("text");
    assert!(text.contains("for the sizes 36 / 44"), "{text}");
    assert!(text.contains("in 2 of 2 sizes"), "{text}");

    for (file, says) in [
        ("examples/skirt.star", "There are 34, 36, 38"),
        ("examples/pouch.star", "the design has no sizes()"),
    ] {
        let wrong = seamwright(&["check", file, "--sizes", "XXL"]);
        assert_eq!(wrong.status.code(), Some(2));
        let text = String::from_utf8_lossy(&wrong.stderr).into_owned();
        assert!(text.contains(says), "{text}");
    }
}

#[test]
fn a_title_stands_for_the_names_of_edges() {
    let text = check_rectangles(
        r#"
one, two = [rectangle(n, 9 * cm, 20 * cm) for n in ["one", "two"]]
seam("around", [one.left, one.bottom, one.right], [two.right, two.bottom, two.left], allowance = 1 * cm, title = "the sides and the bottom")
finish([one.top, two.top], "raw", allowance = 5 * mm)
steps([sew("around"), press("around"), turn(through = one.top)])
"#,
    );
    let sewn = "Sew seam A (the sides and the bottom): one to two, right sides together";
    assert!(text.contains(sewn), "{text}");
    assert!(
        text.contains("Press seam A (the sides and the bottom)."),
        "{text}"
    );
}

/// The lists say nothing about an error. The findings and the solved values are always there.
#[test]
fn lists_wait_until_there_are_no_errors() {
    let source = r#"
one, two = [rectangle(n, 9 * cm, 20 * cm) for n in ["one", "two"]]
seam("left", one.left, two.right, allowance = 1 * cm)
steps([sew("left")])
"#;
    let check = |source: &str, lists: &str| {
        let out = run_rectangles(source, &["--lists", lists]);
        String::from_utf8(out.stdout).expect("text")
    };
    let edges = "[one.top, one.right, one.bottom, two.top, two.left, two.bottom]";
    let good = format!("{source}finish({edges}, 'raw', allowance = 5 * mm)\n");
    let broken = format!("{good}require('width', 3 * cm, equals = 4 * cm)\n");
    let (cut, wait) = ("Cut:\n", "come once the errors are fixed");
    for (source, lists, has_lists, says_so) in [
        (&good, "auto", true, false),
        (&good, "never", false, false),
        (&broken, "auto", false, true),
        (&broken, "never", false, false),
        (&broken, "always", true, false),
    ] {
        let text = check(source, lists);
        assert_eq!(text.contains(cut), has_lists, "{lists}: {text}");
        assert_eq!(text.contains("Sew:\n"), has_lists, "{lists}: {text}");
        assert_eq!(text.contains(wait), says_so, "{lists}: {text}");
        assert_eq!(text.contains("error["), *source == broken, "{text}");
    }
    let not_run = check("nonsense()", "auto");
    assert!(!not_run.contains(wait), "{not_run}");

    let solved = |lists| {
        let out = seamwright(&["check", "examples/top.star", "--lists", lists]);
        String::from_utf8(out.stdout).expect("text")
    };
    let (all, few) = (solved("auto"), solved("never"));
    assert!(few.contains("Solved, or the best attempt:"), "{few}");
    assert!(few.lines().all(|line| all.contains(line)), "{few}");
    assert!(2 * few.len() < all.len(), "{few}");
}

/// Advice for one step stands below it, and advice for several after all of them.
#[test]
fn advice_for_several_steps_is_told_once() {
    let text = check_rectangles(
        r#"
load("@blocks/shapes.star", "circle")
face = rectangle("face", 20 * cm, 20 * cm)
eye = circle("eye", canvas, 9 * mm)
eyes = [piece(n, eye) for n in ["eye_1", "eye_2", "eye_3"]]
steps([sew_on(eye, onto = face, at = (5 * (i + 1) * cm, 10 * cm), edges = [eye.ne, eye.nw, eye.sw, eye.se]) for i, eye in enumerate(eyes)])
"#,
    );
    let rated = text.split("Difficult to sew").nth(1).expect(&text);
    assert_eq!(rated.matches("radius of only 9 mm").count(), 3, "{text}");
    let shared = "  Instead, at steps 1, 2, and 3: sew it on by hand, or embroider it\n";
    assert!(rated.contains(shared), "{text}");
    assert!(!rated.contains("    instead:"), "{text}");
}

/// A mistake in a loop has a finding for every turn, and a print in one has a line.
#[test]
fn long_answers_are_cut_and_say_so() {
    let out = run_rectangles(
        r#"
for i in range(60):
    print("line", i)
    require("width %d" % i, 3 * cm, equals = 4 * cm)
print("x" * 2000)
"#,
        &[],
    );
    let (found, printed) = (
        String::from_utf8(out.stdout).expect("text"),
        String::from_utf8(out.stderr).expect("text"),
    );
    let shown = found.lines().filter(|l| l.starts_with("error[")).count();
    assert_eq!(shown, 20, "{found}");
    // The design has no pieces, which is an error too.
    let more = "\nand 41 more, which the JSON has: 41 unmet-requirement\n";
    assert!(found.contains(more), "{found}");
    assert!(
        printed.contains("line 49\n... and 11 more lines"),
        "{printed}"
    );
    let wide = run_rectangles("print('x' * 2000)\n", &[]);
    let wide = String::from_utf8(wide.stderr).expect("text");
    assert!(
        wide.ends_with("xxx... and 1500 more characters\n"),
        "{wide}"
    );
}

#[test]
fn a_design_that_fails_shows_what_it_printed_before() {
    let out = run_rectangles("print('width', 3 * cm)\nwidth = 3 * cm + 1\n", &[]);
    assert_eq!(String::from_utf8_lossy(&out.stderr), "width 30 mm\n");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("test.star:8:9: "), "{said}");
}

/// What cannot be sewn is a warning at its step, and what is difficult is listed with another way.
#[test]
fn steps_are_rated_for_a_machine() {
    let cuff = r#"
a, b = [rectangle(n, 9 * cm, 20 * cm) for n in ["a", "b"]]
seam("one", a.right, b.left, allowance = 5 * mm)
seam("two", a.left, b.right, allowance = 5 * mm)
hem([a.top, b.top], depth = 1 * cm)
finish([a.bottom, b.bottom], "raw", allowance = 5 * mm)
steps([sew("one"), sew("two"), turn(through = a.top), work([a.top, b.top])])
"#;
    let text = check_rectangles(cuff);
    assert!(
        text.contains("Difficult to sew on the home machine:"),
        "{text}"
    );
    assert!(
        text.contains("Step 4: a.top + b.top is a ring of 180 mm"),
        "{text}"
    );
    assert!(text.contains("\n    instead: do it before seam"), "{text}");
    let tiny = check_rectangles(&cuff.replace("9 * cm", "4 * cm"));
    assert!(tiny.contains("warning[cannot-sew]"), "{tiny}");
    assert!(tiny.contains("step 4 cannot be sewn like this"), "{tiny}");

    let out = seamwright(&["check", "examples/shirt.star", "--json"]);
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid JSON");
    assert_eq!(report["machine"], "home");
    assert_eq!(report["handling"][0]["ease"], "difficult");
    assert_eq!(report["handling"][0]["sizes"], serde_json::json!(["XS"]));
    let other = seamwright(&["check", "examples/shirt.star", "--machine", "none.toml"]);
    assert_eq!(other.status.code(), Some(2));
    let printed = seamwright(&["machine"]);
    assert!(String::from_utf8_lossy(&printed.stdout).contains("arm_around = 330.0"));
}

#[test]
fn accents_survive_in_the_pdf() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("bag.star");
    let good = std::fs::read_to_string(root().join("examples/pouch.star")).unwrap();
    let title = "Täschchen für Zoë \u{2013} ½";
    std::fs::write(
        &file,
        good.replace("design(\"pouch\")", &format!("design(\"{title}\")")),
    )
    .unwrap();
    let to = dir.path().to_str().unwrap();
    assert!(
        seamwright(&["export", file.to_str().unwrap(), "-o", to])
            .status
            .success()
    );
    let pdf = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().path());
    let pdf = pdf
        .into_iter()
        .find(|p| p.extension().is_some_and(|e| e == "pdf"))
        .unwrap();
    let text = Document::load(pdf).unwrap().extract_text(&[1]).unwrap();
    assert!(text.contains(title), "{text}");
}

#[test]
fn a_design_with_errors_exits_1_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("broken.star");
    let good = std::fs::read_to_string(root().join("examples/pouch.star")).unwrap();
    std::fs::write(
        &file,
        good.replace("equals = height)", "equals = height + 1 * cm)"),
    )
    .unwrap();
    let (file, to) = (file.to_str().unwrap(), dir.path().join("out"));
    let out = seamwright(&["export", file, "-o", to.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(!to.exists());

    let out = seamwright(&["check", file, "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["ok"], false);
    assert_eq!(report["diagnostics"][0]["code"], "unmet-requirement");
    assert_eq!(
        report["assumptions"][0],
        "base depth is 60 mm: no depth was given"
    );
}

/// The two passes of a French seam lie the other way around, and a stack names every side.
#[test]
fn instructions_say_how_the_layers_lie() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("cushion.star");
    let good = std::fs::read_to_string(root().join("examples/cushion.star")).unwrap();
    let french = good.replace(
        "upper.top, allowance = sa)",
        "upper.top, allowance = sa, kind = \"french\")",
    );
    assert_ne!(good, french);
    std::fs::write(&file, french).unwrap();
    let out = seamwright(&["check", file.to_str().unwrap()]);
    let text = String::from_utf8(out.stdout).unwrap();
    let line = |part: &str| text.lines().find(|l| l.contains(part)).unwrap();
    assert!(
        line("(top)").contains("wrong sides together, trim, turn"),
        "{}",
        line("(top)")
    );
    assert!(!line("(top)").contains("back_upper, right sides together"));
    let lower = "the left edge of back_lower (0 to 42 percent) (right side down)";
    assert!(line("(right_middle)").contains(lower));
}

/// The solver runs a file many times. Only the last run prints, with the values it settled on.
/// Loose batting lies against a wrong side. What a later seam holds lies as that seam says.
#[test]
fn a_stack_says_which_side_of_each_layer_is_up() {
    let source = r#"
wool = material("wool", construction = "nonwoven", usable_width = 1 * m, thickness = 3 * mm, origin = given_by("test"))
twill = material("twill", construction = "woven", usable_width = 1 * m, thickness = 0.3 * mm, origin = given_by("test"))
def square(name, fabric):
    return piece(name, panel(name, fabric = fabric,
        points = {"a": (0 * mm, 0 * mm), "b": (9 * cm, 0 * mm), "c": (9 * cm, 9 * cm), "d": (0 * mm, 9 * cm)},
        edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")}))
def around(p):
    return [p.bottom, p.right, p.top, p.left]
front, back, pad, loose = square("front", twill), square("back", twill), square("pad", wool), square("loose", wool)
finish(around(loose), "raw", allowance = 0 * mm)
seam("edge", [back.bottom, back.left, back.top, back.right], around(pad), around(front), kind = "bound", allowance = 0 * mm)
steps([STEPS, sew("edge")])
"#;
    let told = |steps: &str| check_rectangles(&source.replace("STEPS", steps));
    let quilt = told("stack([back, pad, loose, front], note = \"quilt it\")");
    let layers = "from the bottom: back (right side down), pad, loose, front (right side up). ";
    assert!(quilt.contains(layers), "{quilt}");
    let upside_down = told("stack([front, loose, pad, back])");
    let layers = "from the bottom: front (right side down), loose, pad, back (right side up). ";
    assert!(upside_down.contains(layers), "{upside_down}");
    let alone = told("stack([front, loose])");
    assert!(
        alone.contains("from the bottom: front (right side down), loose. "),
        "{alone}"
    );
    // 2.1 mm of batting under the foot, and two layers of the fabric. The machine sews 4 mm easily.
    assert!(!quilt.contains("quilted. "), "{quilt}");
    let thick = source.replace("thickness = 3 * mm", "thickness = 9 * mm");
    let thick = thick.replace(
        "STEPS",
        "stack([back, pad, loose, front], note = \"quilt it\")",
    );
    let thick = check_rectangles(&thick);
    assert!(
        thick.contains("lie on each other in what is quilted"),
        "{thick}"
    );
}

#[test]
fn a_solved_design_prints_once() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("line.star");
    let source = "a = free('a', start = 1 * cm)\nrequire('a', 2 * a, equals = 7 * cm)\nprint('a is', fmt(a, 'mm'))\n";
    std::fs::write(&file, source).unwrap();
    let out = seamwright(&["check", file.to_str().unwrap(), "--json"]);
    assert_eq!(String::from_utf8_lossy(&out.stderr), "a is 35.0 mm\n");
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["unknowns"][0]["name"], "a");
}

#[test]
fn a_zip_is_bought_and_its_place_is_told() {
    let out = seamwright(&["check", "examples/pencil_case.star"]);
    let text = String::from_utf8(out.stdout).expect("text");
    // 21 cm of seam, and 2 cm more at each end.
    let bought = "nylon zip, number 3, 24 mm wide with its tape: 25 cm or longer, for \"closure\"";
    assert!(text.contains(bought), "{text}");
    assert!(!text.contains("closure: cut"), "{text}");
    let line = |name: &str| {
        let line = text.lines().find(|l| l.contains(name));
        line.unwrap_or_else(|| panic!("{name}: {text}")).to_owned()
    };
    let layers = "the top edge of front (right side up), then closure.left (right side down), then the top edge of lining_front (right side down), 7 mm allowance";
    assert!(line("Sew seam A (zip_front)").contains(layers), "{text}");
    assert!(
        line("(around)").contains("At both ends it crosses closure"),
        "{text}"
    );
    assert!(
        !line("Sew seam D (lining)").contains("crosses closure"),
        "{text}"
    );
}

/// The sides of a box meet at the corners of its base, where nothing has to be clipped.
#[test]
fn a_joint_at_a_corner_is_opened_on_both_sides() {
    let text = check_rectangles(
        r#"
base = rectangle("base", 30 * cm, 20 * cm)
near, far = [rectangle(n, 30 * cm, 10 * cm) for n in ["near", "far"]]
east, west = [rectangle(n, 20 * cm, 10 * cm) for n in ["east", "west"]]
ring = [near, west, far, east]
for i in range(4):
    seam("edge" + str(i), ring[i].right, ring[(i + 1) % 4].left, allowance = 1 * cm)
seam("around", [base.bottom, base.left, base.top, base.right], [p.bottom for p in ring], allowance = 1 * cm)
finish([p.top for p in ring], "raw", allowance = 1 * cm)
steps([sew("edge" + str(i)) for i in range(4)] + [sew("around"), turn(through = near.top)])
"#,
    );
    let line = text
        .lines()
        .find(|l| l.contains("(around)"))
        .expect("the seam");
    assert!(!line.contains("Clip into"), "{line}");
    for joint in [
        "near and west",
        "far and west",
        "east and far",
        "east and near",
    ] {
        assert!(line.contains(joint), "{joint}: {line}");
    }
}

/// Each design in the examples folder can be printed, and so can each that a page names.
#[test]
fn every_example_comes_with_the_program() {
    let list = seamwright(&["examples"]);
    let list = String::from_utf8(list.stdout).expect("text");
    let designs = std::fs::read_dir(root().join("examples")).expect("a folder");
    let designs = designs.filter_map(|entry| {
        let name = entry.expect("a file").file_name().into_string().ok()?;
        name.strip_suffix(".star").map(str::to_owned)
    });
    let mut names: Vec<String> = designs.collect();
    for name in &names {
        assert!(list.contains(&format!("{name}: ")), "{name}: {list}");
    }
    for page in ["design", "trims", "sizes", "blocks", "making"] {
        let page = seamwright(&["guide", page]);
        let page = String::from_utf8(page.stdout).expect("text");
        let told = page.split("`seamwright examples ").skip(1);
        names.extend(told.filter_map(|rest| Some(rest.split_once('`')?.0.to_owned())));
    }
    assert!(names.len() > 12, "{names:?}");
    for name in names {
        assert!(seamwright(&["examples", &name]).status.success(), "{name}");
    }
}

#[test]
fn a_missing_file_exits_2() {
    assert_eq!(
        seamwright(&["check", "no-such-file.star"]).status.code(),
        Some(2)
    );
}

#[test]
fn render_draws_a_png_of_the_asked_size() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a new folder/pouch.png");
    let out = seamwright(&[
        "render",
        "examples/pouch.star",
        "-o",
        file.to_str().unwrap(),
        "--pixels",
        "800",
    ]);
    assert!(out.status.success());
    let bytes = std::fs::read(&file).unwrap();
    assert_eq!(&bytes[1..4], b"PNG");
    let pixels = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
    let longer = pixels(16).max(pixels(20));
    assert!((790..=810).contains(&longer), "{longer}");
}

#[test]
fn the_pdf_rates_the_steps_and_says_what_comes_out() {
    let dir = tempfile::tempdir().unwrap();
    let to = dir.path().to_str().unwrap();
    let out = seamwright(&["export", "examples/pencil_case.star", "-o", to]);
    assert!(out.status.success());
    let file = dir.path().join("pencil-case-a4.pdf");
    let pdf = Document::load(&file).unwrap();
    let text = |page: u32| pdf.extract_text(&[page]).unwrap().replace('\n', " ");
    let before = text(2);
    assert!(before.contains("finished length: 210 mm"), "{before}");
    let layout = text(3);
    let cut = layout.contains("canvas: 10 cm of a width of 145 cm");
    let named = ["back", "front", "lining_back", "lining_front"];
    assert!(cut && named.iter().all(|n| layout.contains(n)), "{layout}");
    let guide = text(4) + &text(5);
    let after = |start: &str| guide.split_once(start).expect(start).1;
    assert!(after("Sew seam C (around)").contains("Take care: 5.6 mm of fabric"));
    let next = after("Take care: 5.6 mm").find("Sew seam D (lining)");
    assert!(next.is_some(), "the rating stands at its step: {guide}");
    assert!(guide.contains("leave open"), "a word in a drawing");
}

/// The pad is on the shopping list, and goes in after turning and before the opening is closed.
#[test]
fn a_bought_pad_is_pushed_in() {
    let cushion = r#"
def around(p):
    return [p.bottom, p.right, p.top, p.left]
front, back = rectangle("front", 40 * cm, 40 * cm), rectangle("back", 40 * cm, 40 * cm)
seam("around", around(front), [back.bottom, back.left, back.top, back.right], allowance = 1 * cm, opening = (5 * pct, 20 * pct))
steps([sew("around"), turn(through = "around"), insert_pad("cushion pad 40 x 40 cm", through = "around"), close("around")])
"#;
    let text = check_rectangles(cushion);
    for part in [
        "1 x cushion pad 40 x 40 cm",
        "Push the cushion pad 40 x 40 cm into the work through seam A (around)",
        ": ok",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    let early = cushion.replace("turn(through = \"around\"), insert_pad", "insert_pad");
    let early = early.replace(
        "close(\"around\")]",
        "turn(through = \"around\"), close(\"around\")]",
    );
    let text = check_rectangles(&early);
    assert!(
        text.contains("the work is filled while its right sides are inside"),
        "{text}"
    );
}

/// A lining that was drawn a second time needs no pages of its own.
#[test]
fn a_second_panel_of_one_outline_is_named() {
    let mat = r#"
def shape(name, high = 12 * cm, marks = {}):
    return panel(name, fabric = canvas,
        points = {"a": (0 * cm, 0 * cm), "b": (30 * cm, 0 * cm), "c": (30 * cm, high), "d": (0 * cm, 20 * cm)},
        edges = {"bottom": line("a", "b"), "right": line("b", "c"), "slope": line("c", "d"), "left": line("d", "a")}, marks = marks)
names = ["bottom", "right", "slope", "left"]
outer, lining = piece("outer", shape("outer", marks = {"label": (5 * cm, 5 * cm)})), piece("lining", shape("lining"), mirrored = True)
seam("around", [outer.edge(n) for n in names], [lining.edge(n) for n in names], allowance = 1 * cm, opening = (5 * pct, 20 * pct))
steps([sew("around"), turn(through = "around"), close("around")])
"#;
    let text = check_rectangles(mat);
    for part in [
        "lining: cut 1 from canvas, with the pattern turned over (",
        "outer. It has the same shape as lining: use that pattern",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    let other = mat.replace("shape(\"lining\")", "shape(\"lining\", high = 13 * cm)");
    assert!(!check_rectangles(&other).contains("It has the same shape as"));
}

/// A script finds each pattern by its name in the SVG, and its lines in the JSON.
#[test]
fn an_export_can_be_read_by_a_script() {
    let dir = export("a4");
    let svg = std::fs::read_to_string(dir.path().join("pouch.svg")).expect("the drawing");
    let read = std::fs::read(dir.path().join("pouch.json")).expect("the outlines");
    let outlines: serde_json::Value = serde_json::from_slice(&read).expect("JSON");
    assert_eq!(outlines["unit"], "mm");
    let size = &outlines["sizes"][0];
    let patterns = size["patterns"].as_array().expect("patterns");
    assert_ne!(patterns.len(), 0);
    for pattern in patterns {
        let name = pattern["name"].as_str().expect("a name");
        assert!(
            svg.contains(&format!("<g id=\"{name}\" data-pieces=")),
            "{name}"
        );
        let line = |points: &serde_json::Value| -> Vec<Vec<f64>> {
            serde_json::from_value(points.clone()).expect("points")
        };
        // Every edge ends where another one starts, and lies on the sewing line's box.
        let edges = pattern["edges"].as_object().expect("edges");
        let ends: Vec<_> = edges.values().map(|e| line(e).pop().unwrap()).collect();
        let starts = edges.values().map(|e| line(e).swap_remove(0));
        assert!(
            starts.into_iter().all(|start| ends.contains(&start)),
            "{name}"
        );
        assert!(line(&pattern["cut_line"]).len() >= 3, "{name}");
        let fabric = &size["materials"][pattern["material"].as_str().expect("a fabric")];
        assert!(fabric["construction"].is_string(), "{fabric}");
    }
    assert_eq!(svg.matches("<g ").count(), svg.matches("</g>").count());
}

/// The group codes and values of a DXF file.
fn dxf(path: &Path) -> Vec<(u16, String)> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let lines: Vec<&str> = text.split("\r\n").collect();
    let pairs = lines.as_chunks::<2>().0.iter();
    pairs
        .map(|[code, value]| (code.trim().parse().expect("a code"), (*value).to_owned()))
        .collect()
}

/// The entities of one kind on a layer, each with its pairs up to the next one.
fn entities<'a>(pairs: &'a [(u16, String)], kind: &str, layer: &str) -> Vec<&'a [(u16, String)]> {
    let starts: Vec<usize> = (0..pairs.len()).filter(|i| pairs[*i].0 == 0).collect();
    let each = starts.windows(2).map(|w| &pairs[w[0]..w[1]]);
    each.filter(|e| e[0].1 == kind && e.iter().any(|(code, value)| *code == 8 && value == layer))
        .collect()
}

fn export_dxf(design: &str, kind: &str, more: &[&str]) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let to = dir.path().to_str().expect("a plain path");
    let out = seamwright(&[&["export", design, "-o", to, "--dxf", kind], more].concat());
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{said}");
    (dir, said)
}

/// A cutter cuts all that it finds in a file. The front of the skirt is drawn as a half on a fold, and the
/// halves of the back are mirror images.
#[test]
fn a_cutting_service_gets_one_whole_outline_in_each_file() {
    let (dir, said) = export_dxf("examples/skirt.star", "parts", &["--sizes", "38"]);
    let folder = dir.path().join("skirt-38-parts");
    let list = std::fs::read_to_string(folder.join("parts.csv")).expect("the list");
    let rows: Vec<&str> = list.lines().skip(1).collect();
    assert_eq!(rows.len(), 4, "{list}");
    let mut widths = std::collections::BTreeMap::new();
    for row in rows {
        let fields: Vec<&str> = row.split(',').map(|f| f.trim_matches('"')).collect();
        let pairs = dxf(&folder.join(fields[0]));
        let version = pairs.iter().position(|(_, value)| value == "$ACADVER");
        assert_eq!(pairs[version.expect("a version") + 1].1, "AC1009");
        let drawn = |kind: &str| entities(&pairs, kind, "CUT");
        let [outline] = drawn("POLYLINE")[..] else {
            panic!("{}: one outline", fields[0]);
        };
        assert!(
            outline.contains(&(70, "1".to_owned())),
            "{}: closed",
            fields[0]
        );
        for other in ["LINE", "POINT", "TEXT", "INSERT"] {
            assert_eq!(drawn(other).len(), 0, "{}: {other}", fields[0]);
        }
        let reach = |code: u16| {
            let corners = drawn("VERTEX");
            let values = corners.iter().map(|corner| {
                let value = corner.iter().find(|(c, _)| *c == code);
                value.expect("a place").1.parse::<f64>().expect("a number")
            });
            values.fold(f64::NEG_INFINITY, f64::max)
        };
        for (code, field) in [(10, 4), (20, 5)] {
            let size: f64 = fields[field].parse().expect("a size");
            assert!((reach(code) - size).abs() < 0.06, "{}: {size}", fields[0]);
        }
        widths.insert(fields[0].to_owned(), (reach(10), fields[3].to_owned()));
    }
    let (front, count) = &widths["skirt-38-front-twill-cut-1.dxf"];
    let (back, _) = &widths["skirt-38-back-twill-cut-1.dxf"];
    assert!(*front > 1.8 * back, "{front} and {back}");
    assert_eq!(count, "1");
    assert!(
        widths.contains_key("skirt-38-back-turned-over-twill-cut-1.dxf"),
        "{list}"
    );
    assert!(!said.contains("washed"), "{said}");
}

/// What is cut before the fabric is washed shrinks. The parts of an earlier export go away.
#[test]
fn parts_say_that_their_fabric_shrinks() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let file = dir.path().join("mat.star");
    let to = dir.path().join("out");
    let export = |make: usize| {
        let source = format!(
            r#"
load("@blocks/shapes.star", "rectangle")
design("mat", make = {make})
linen = material("linen", construction = "woven", usable_width = 140 * cm, shrinkage = (5 * pct, 3 * pct), origin = given_by("test"))
mat = piece("mat", rectangle("mat", linen, 40 * cm, 30 * cm))
hem([mat.bottom, mat.right, mat.top, mat.left], depth = 1 * cm)
steps([work([mat.bottom, mat.right, mat.top, mat.left])])
"#
        );
        std::fs::write(&file, source).expect("a writable directory");
        let paths = [&file, &to].map(|p| p.to_str().expect("a plain path"));
        let out = seamwright(&["export", paths[0], "-o", paths[1], "--dxf", "parts"]);
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "{said}");
        said
    };
    let said = export(1);
    assert!(
        said.contains("linen shrinks by 5 percent along and 3 percent across"),
        "{said}"
    );
    export(3);
    let parts = std::fs::read_dir(to.join("mat-parts")).expect("the parts");
    let mut names: Vec<String> = parts
        .map(|f| {
            f.expect("a file")
                .file_name()
                .into_string()
                .expect("a name")
        })
        .collect();
    names.sort();
    assert_eq!(names, ["mat-mat-linen-cut-3.dxf", "parts.csv"]);
}

/// One block for each piece in each size, with its lines on their layers.
#[test]
fn a_garment_program_gets_all_sizes_in_layers() {
    let (dir, _) = export_dxf("examples/skirt.star", "garment", &[]);
    let pairs = dxf(&dir.path().join("skirt-garment.dxf"));
    let count = |kind: &str, layer: &str| entities(&pairs, kind, layer).len();
    let blocks = 3 * 6;
    assert_eq!(count("BLOCK", "1"), blocks);
    assert_eq!(count("INSERT", "1"), blocks);
    assert_eq!(count("POLYLINE", "1"), blocks);
    assert_eq!(count("POLYLINE", "14"), blocks);
    assert_eq!(count("LINE", "7"), blocks);
    let texts: Vec<&str> = entities(&pairs, "TEXT", "1")
        .iter()
        .filter_map(|e| e.iter().find(|(code, _)| *code == 1))
        .map(|(_, text)| text.as_str())
        .collect();
    let times = |text: &str| texts.iter().filter(|t| **t == text).count();
    assert_eq!(times("Piece Name: front"), 6);
    assert_eq!(times("Size: 44"), 3);
    assert_eq!(times("Quantity: 1,1"), 6, "the halves of the back");
    assert_eq!(times("Style Name: skirt"), 1);
    // The sizes of a piece are compared at one line.
    let lines = entities(&pairs, "LINE", "5");
    let mut kinds: Vec<_> = lines.iter().map(|line| &line[2..]).collect();
    assert_eq!(kinds.len(), blocks);
    kinds.sort();
    kinds.dedup();
    assert_eq!(kinds.len(), 3);
    // A notch is a point with its depth and direction, only in the sample size, and a line in each.
    let notches = entities(&pairs, "POINT", "4");
    assert!(
        notches
            .iter()
            .all(|n| n.iter().any(|(code, _)| *code == 50))
    );
    assert!(count("LINE", "8") > 5 * notches.len());
}

/// A service gets the files without their folder, so all sizes have names of their own. Two shapes with the
/// same corners in another order are both cut.
#[test]
fn every_shape_and_size_has_its_own_file() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let export = |name: &str, source: &str| -> (Vec<String>, String) {
        let file = dir.path().join(format!("{name}.star"));
        std::fs::write(&file, source).expect("a writable directory");
        let paths = [&file, &dir.path().join(name)].map(|p| p.to_str().unwrap().to_owned());
        let out = seamwright(&["export", &paths[0], "-o", &paths[1], "--dxf", "parts"]);
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "{said}");
        let folder = dir.path().join(name).join(format!("{name}-parts"));
        let files = std::fs::read_dir(&folder).expect("the parts");
        let mut files: Vec<String> = files
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .filter(|f| f != "parts.csv")
            .collect();
        files.sort();
        let list = std::fs::read_to_string(folder.join("parts.csv")).expect("the list");
        (files, list)
    };
    let sizes = r#"
load("@blocks/shapes.star", "rectangle")
design("bag")
t = sizes(["S", "S+", "S++"], base = "S", origin = given_by("test"), width = [10 * cm, 12 * cm, 14 * cm])
felt = material("felt", construction = "nonwoven", usable_width = 1 * m, thickness = 1 * mm, origin = given_by("test"))
p = piece("bag", rectangle("bag", felt, t.width, 20 * cm))
finish([p.bottom, p.right, p.top, p.left], "raw", allowance = 0 * mm)
"#;
    let (files, list) = export("bag", sizes);
    let names = ["bag-s-bag", "bag-splus-bag", "bag-splusplus-bag"];
    assert_eq!(files, names.map(|n| format!("{n}-felt-cut-1.dxf")));
    assert_eq!(list.lines().count(), 4, "{list}");
    let flags = r#"
design("flags")
felt = material("felt", construction = "nonwoven", usable_width = 1 * m, thickness = 1 * mm, origin = given_by("test"))
corners = {"a": (0 * cm, 0 * cm), "b": (20 * cm, 0 * cm), "c": (20 * cm, 20 * cm), "d": (0 * cm, 20 * cm), "m": (10 * cm, 10 * cm)}
def flag(name, order):
    names = ["e%d" % i for i in range(len(order))]
    p = piece(name, panel(name, fabric = felt, points = corners,
        edges = {n: line(order[i], order[(i + 1) % len(order)]) for i, n in enumerate(names)}))
    finish([p.edge(n) for n in names], "raw", allowance = 0 * mm)
flag("top", ["a", "b", "c", "m", "d"])
flag("right", ["a", "b", "m", "c", "d"])
"#;
    let (files, list) = export("flags", flags);
    // One is the other one turned by a quarter, which is another shape on the grain.
    assert_eq!(files.len(), 2, "{list}");
}

/// Each size is bought and cut. Without a choice, the answer says which ones are not in it.
#[test]
fn the_sizes_of_a_kit_are_added_up() {
    let skirt = "examples/skirt.star";
    let shop = |more: &[&str]| {
        let out = seamwright(&[&["shop", skirt, "examples/pouch.star"], more].concat());
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        (
            out.status.success(),
            said + &String::from_utf8_lossy(&out.stderr),
        )
    };
    let (is_ok, one) = shop(&[]);
    assert!(is_ok, "{one}");
    assert!(
        one.contains("skirt, size 38. Not counted: size 34, 36, 40, 42, 44"),
        "{one}"
    );
    let (is_ok, three) = shop(&["--sizes", "34,38,44"]);
    assert!(is_ok, "{three}");
    assert!(
        three.contains("skirt, size 44. Not counted: size 36, 40, 42"),
        "{three}"
    );
    for size in ["34", "38", "44"] {
        assert!(
            three.contains(&format!("skirt {size}, front: cut 1")),
            "{size}: {three}"
        );
    }
    let twill = |said: &str| -> f64 {
        let line = said
            .lines()
            .find(|l| l.contains("twill: "))
            .expect("the twill");
        let amount = line
            .split("twill: ")
            .nth(1)
            .and_then(|l| l.split(' ').next());
        amount.expect("an amount").parse().expect("a number")
    };
    assert!(twill(&three) > 1.8 * twill(&one), "{three}\n{one}");
    let (is_ok, unknown) = shop(&["--sizes", "38,XXL"]);
    assert!(
        !is_ok && unknown.contains("none of these designs has a size \"XXL\""),
        "{unknown}"
    );
}

/// Fiber is bought by weight. What else a toy is filled with weighs something else.
#[test]
fn only_fiber_has_a_weight() {
    let toy = |filling: &str| {
        check_rectangles(&format!(
            r#"
a, b = rectangle("a", 20 * cm, 20 * cm), rectangle("b", 20 * cm, 20 * cm)
seam("around", [a.bottom, a.right, a.top, a.left], [b.bottom, b.left, b.top, b.right], allowance = 5 * mm, opening = (5 * pct, 20 * pct))
steps([sew("around"), turn(through = "around"), stuff(through = "around", filling = filling("{filling}")), close("around")])
"#
        ))
    };
    assert!(toy("wool").contains("at 25 g per liter"));
    let rice = toy("rice");
    assert!(
        rice.contains("rice: about ") && rice.contains(" liters. A rough guess"),
        "{rice}"
    );
    assert!(!rice.contains(" g for ") && !rice.contains(" g."), "{rice}");
}

/// A cuff and the batting behind it, or a shell and the lining in it, are bound at once. A front and a back
/// that meet at both ends of a neck are not on each other.
#[test]
fn a_binding_goes_around_layers_once() {
    let bound = |source: &str| -> Vec<String> {
        let said = check_rectangles(source);
        let lines = said
            .lines()
            .filter(|l| l.contains("of binding") || l.contains("Binding: "));
        lines.map(str::to_owned).collect()
    };
    let mitt = r#"
f, b, p, q = [rectangle(n, 20 * cm, 30 * cm) for n in ("front", "back", "pad_front", "pad_back")]
def around(x):
    return [x.right, x.top, x.left]
seam("around", around(p), around(f), layer(around(b)[::-1], face = "down"), layer(around(q)[::-1], face = "down"), allowance = 1 * cm)
cuff = [f.bottom, b.bottom, p.bottom, q.bottom]
finish(cuff, "bound", allowance = 0 * mm)
steps([sew("around"), turn(through = f.bottom), work(cuff)])
"#;
    let lines = bound(mitt);
    assert!(lines[0].contains("Binding: 40 cm of edges"), "{lines:?}");
    assert!(
        lines[1].contains("in one go: 400 mm of binding"),
        "{lines:?}"
    );
    let bag = r#"
def bag(name):
    f, b = rectangle(name + "_front", 20 * cm, 30 * cm), rectangle(name + "_back", 20 * cm, 30 * cm)
    seam(name, [f.left, f.bottom, f.right], [b.right, b.bottom, b.left], allowance = 1 * cm)
    finish([f.top, b.top], "bound", allowance = 0 * mm)
    return f, b
shell, lining = bag("shell"), bag("lining")
rim = [p.top for p in shell + lining]
steps([sew("shell"), sew("lining"), turn(through = shell[0].top), insert(lining[0], into = shell[0]), work(rim)])
"#;
    let lines = bound(bag);
    assert!(lines[0].contains("Binding: 40 cm of edges"), "{lines:?}");
    assert!(
        lines[1].contains("in one go: 400 mm of binding"),
        "{lines:?}"
    );
}

/// A bag is turned and put into its lining before the rim is sewn, and the lining is pushed into the bag at
/// the end.
#[test]
fn the_steps_say_which_sides_meet() {
    let source = r#"
def bag(name, opening):
    f, b = rectangle(name + "_front", 20 * cm, 30 * cm), rectangle(name + "_back", 20 * cm, 30 * cm)
    seam(name, [f.left, f.bottom, f.right], [b.right, b.bottom, b.left], allowance = 1 * cm, opening = opening)
    return f, b
s, l = bag("shell", None), bag("lining", (40 * pct, 60 * pct))
seam("rim", [s[0].top, s[1].top], [l[0].top, l[1].top], allowance = 1 * cm)
steps([sew("shell"), sew("lining"), sew("rim"), turn(through = "lining"), close("lining"), insert(l[0], into = s[0])])
"#;
    let (shell, lining) = ("shell_front + shell_back", "lining_front + lining_back");
    let both = check_rectangles(source);
    let before = format!(
        "Turn {shell} right side out and put it into {lining}, right sides together. Sew seam C"
    );
    assert!(both.contains(&before), "{both}");
    let after = format!("Push {lining} into {shell}, wrong sides together.");
    assert!(both.contains(&after), "{both}");
    let turned = source.replace(
        "sew(\"rim\"), ",
        "turn(through = s[0].top), insert(s[0], into = l[0]), sew(\"rim\"), ",
    );
    let said = check_rectangles(&turned);
    let put = format!("Put {shell} into {lining}, right sides together.");
    assert!(
        said.contains(&put) && !said.contains("together. Sew"),
        "{said}"
    );
}

/// Instructions are read by a person, who does not know the names in the file by heart.
#[test]
fn steps_read_like_instructions() {
    let text = check_rectangles(
        r#"
front, back = rectangle("front", 40 * cm, 40 * cm), rectangle("back", 40 * cm, 40 * cm)
pocket = rectangle("pocket", 12 * cm, 14 * cm)
hem(pocket.top, depth = 2 * cm, folds = 2)
sewn = [pocket.left, pocket.bottom, pocket.right]
hem(sewn, depth = 1 * cm, folds = 1)
seam("side", front.right, back.left, allowance = 1 * cm, opening = (0.955, 0.995), open_for = "the cord")
finish([front.left, front.bottom, back.right, back.bottom], "bound", allowance = 0 * mm)
hem([front.top, back.top], depth = 2 * cm, folds = 2)
steps([work(pocket.top), work(sewn), sew_on(pocket, onto = front, at = (4 * cm, 4 * cm), edges = sewn), sew("side"),
       work([front.left, front.bottom, back.right, back.bottom]), work([front.top, back.top])])
"#,
    );
    for part in [
        "Hem the top edge of pocket: fold 20 mm to the wrong side twice, and stitch.",
        // The pocket is stitched down when it is sewn on.
        "Fold 10 mm to the wrong side once at the left, bottom, and right edges of pocket, and press. Step 3 stitches it down.",
        "Bind the left and bottom edges of front and the right and bottom edges of back in one go: 1600 mm of binding",
        "Hem the top edges of front and back: fold",
        // The cord goes in below the hem, and the hem is 40 mm of cloth.
        ", which is 42 mm and 58 mm from the cut edge",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
}

/// On its right side, the left end of a mirrored piece is on the right of its panel. Batting is not what the
/// ends are named by.
#[test]
fn ends_are_named_as_they_are_seen() {
    let text = |mirrored: &str| {
        check_rectangles(&format!(
            r#"
shape = panel("shape", fabric = canvas, points = {{"a": (0 * mm, 0 * mm), "b": (30 * cm, 0 * mm), "c": (30 * cm, 20 * cm), "d": (0 * mm, 20 * cm)}},
    edges = {{"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")}})
front, back = piece("front", shape, mirrored = {mirrored}), rectangle("back", 30 * cm, 20 * cm)
seam("top", front.top, back.top, allowance = 1 * cm, opening = (10 * pct, 30 * pct))
finish([front.left, front.bottom, front.right, back.left, back.bottom, back.right], "raw", allowance = 5 * mm)
steps([sew("top")])
"#
        ))
    };
    let (plain, turned) = (text("False"), text("True"));
    let ends = [
        "left end of the top edge of front",
        "right end of the top edge of front",
    ];
    assert!(ends.iter().any(|e| plain.contains(e)), "{plain}");
    for end in ends {
        assert_ne!(plain.contains(end), turned.contains(end), "{end}: {turned}");
    }
}

/// The gap for a cord is somewhere else in each size, and is marked in each. The letters on the patterns
/// have a key.
#[test]
fn every_size_has_its_gap_and_every_letter_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sack.star");
    let source = r#"
design("sack")
t = sizes(["S", "L"], base = "S", origin = given_by("test"), height = [20 * cm, 30 * cm])
cloth = material("cloth", construction = "woven", usable_width = 140 * cm, origin = given_by("test"))
side = panel("side", fabric = cloth,
    points = {"a": (0 * mm, 0 * mm), "b": (18 * cm, 0 * mm), "c": (18 * cm, t.height), "d": (0 * mm, t.height)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")})
front, back = piece("front", side), piece("back", side)
gap = 1 - 2 * cm / t.height
seam("cord side", front.right, back.left, allowance = 1 * cm, opening = (gap, gap + 1.5 * cm / t.height), open_for = "the cord")
seam("rest", [front.left, front.bottom], [back.right, back.bottom], allowance = 1 * cm)
hem([front.top, back.top], depth = 2 * cm, folds = 2)
steps([sew("cord side"), sew("rest"), turn(through = front.top), work([front.top, back.top])])
"#;
    std::fs::write(&file, source).unwrap();
    let out = dir.path().join("out");
    let paths = [&file, &out].map(|p| p.to_str().unwrap().to_owned());
    let run = seamwright(&["export", &paths[0], "-o", &paths[1]]);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let svg = std::fs::read_to_string(out.join("sack.svg")).unwrap();
    assert_eq!(svg.matches("aria-label=\"leave open").count(), 2);
    let pdf = Document::load(out.join("sack-a4.pdf")).unwrap();
    let lists = pdf.extract_text(&[2]).unwrap().replace('\n', " ");
    assert!(
        lists.contains("A cord side (step 1); B rest (step 2)"),
        "{lists}"
    );
}

/// Stitches along a mark are a step of their own: in the instructions, and rated.
#[test]
fn a_marked_line_is_stitched() {
    let source = |thickness: &str, along: &str| {
        format!(
            r#"
load("@blocks/shapes.star", "rectangle")
design("apron")
canvas = material("canvas", construction = "woven", usable_width = 140 * cm, thickness = {thickness} * mm, origin = given_by("test"))
front = piece("front", rectangle("front", canvas, 60 * cm, 70 * cm))
lines = {{"divider": [(16 * cm, 0 * cm), (16 * cm, 20 * cm)], "dot": (5 * cm, 5 * cm)}}
pocket = piece("pocket", rectangle("pocket", canvas, 32 * cm, 20 * cm, marks = lines))
sides = edges(pocket, but = "top")
hem([front.bottom, front.right, front.top, front.left, pocket.top], depth = 1 * cm, folds = 2)
hem(sides, depth = 1 * cm, folds = 1)
steps([work(edges(front)), work(pocket.top), work(sides),
       sew_on(pocket, onto = front, at = (14 * cm, 30 * cm), edges = sides),
       stitch(pocket, along = "{along}")])
"#
        )
    };
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("apron.star");
    let checked = |thickness: &str, along: &str| {
        std::fs::write(&file, source(thickness, along)).unwrap();
        let run = seamwright(&["check", file.to_str().unwrap()]);
        String::from_utf8(run.stdout).unwrap()
    };
    let told = checked("0.6", "divider");
    assert!(
        told.contains("5. Stitch along the line \"divider\" of pocket, through all layers."),
        "{told}"
    );
    assert!(!told.contains("cannot-sew"), "{told}");
    let thick = checked("5", "divider");
    assert!(
        thick.contains("the stitching along the line \"divider\""),
        "{thick}"
    );
    assert!(checked("0.6", "dot").contains("the mark \"dot\" of pocket is a point"));
    let unknown = checked("0.6", "dividr");
    assert!(
        unknown.contains("did you mean \"pocket.divider\"?"),
        "{unknown}"
    );
}
