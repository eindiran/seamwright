//! The command from outside: what it writes, at which size, and how it ends.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{designs, each, plain, seamwright};
use kurbo::{Affine, Point, Rect};
use lopdf::Document;
use lopdf::content::{Content, Operation};
use resvg::tiny_skia::{Color, Pixmap, PremultipliedColorU8, Transform};
use resvg::usvg::{Options, Tree};
use serde_json::Value;

const POINTS_PER_MM: f64 = 72.0 / 25.4;

fn example(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../examples/{name}.star"))
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Writes a design to a folder of its own, and returns both.
fn written(source: &str) -> (tempfile::TempDir, String) {
    let folder = tempfile::tempdir().expect("a directory");
    let file = folder.path().join("design.star");
    std::fs::write(&file, source).expect("a writable directory");
    let file = plain(&file).to_owned();
    (folder, file)
}

/// The width and height of the box around each path of a page, in millimeters.
fn paths(pdf: &Document, page: u32) -> Vec<(f64, f64)> {
    let id = pdf.get_pages()[&page];
    let content = pdf.get_page_content(id);
    let content = Content::decode(&content).expect("its operations");
    let numbers = |o: &Operation| -> Vec<f64> {
        let numbers = o.operands.iter().filter_map(|n| n.as_float().ok());
        numbers.map(f64::from).collect()
    };
    let mut kept = Vec::new();
    let mut now = Affine::IDENTITY;
    let (mut path, mut out) = (Vec::new(), Vec::new());
    for operation in &content.operations {
        match (operation.operator.as_str(), &numbers(operation)[..]) {
            ("q", _) => kept.push(now),
            ("Q", _) => now = kept.pop().expect("a kept state"),
            ("cm", &[xx, yx, xy, yy, right, up]) => {
                now *= Affine::new([xx, yx, xy, yy, right, up]);
            }
            ("m" | "l", &[x, y]) => path.push(now * Point::new(x, y)),
            ("S" | "s" | "f" | "f*" | "n" | "B", _) => {
                if let Some(first) = path.first() {
                    let first = Rect::from_points(*first, *first);
                    let around = path.iter().fold(first, |all, p| all.union_pt(*p));
                    let size = around.size() / POINTS_PER_MM;
                    out.push((size.width, size.height));
                }
                path.clear();
            }
            _ => {}
        }
    }
    out
}

/// The points of the outline in a DXF, which has nothing else.
fn outline(file: &Path) -> Vec<(f64, f64)> {
    let drawing = std::fs::read_to_string(file).expect("the drawing");
    let lines: Vec<&str> = drawing.lines().map(str::trim).collect();
    let pairs: Vec<(&str, &str)> = lines.chunks(2).map(|p| (p[0], p[1])).collect();
    let start = pairs
        .iter()
        .position(|p| *p == ("2", "ENTITIES"))
        .expect("entities");
    let shapes: Vec<&str> = pairs[start..]
        .iter()
        .filter(|p| p.0 == "0")
        .map(|p| p.1)
        .collect();
    let is_known = |s: &&str| ["POLYLINE", "VERTEX", "SEQEND", "ENDSEC", "EOF"].contains(s);
    assert!(shapes.iter().all(is_known), "{shapes:?}");
    assert_eq!(shapes.iter().filter(|s| **s == "POLYLINE").count(), 1);
    assert!(pairs[start..].contains(&("70", "1")), "it is closed");
    let first = pairs.iter().position(|p| p.1 == "VERTEX").expect("a point");
    let along = |code: &str| -> Vec<f64> {
        let found = pairs[first..].iter().filter(|p| p.0 == code);
        found.map(|p| p.1.parse().expect("a number")).collect()
    };
    along("10").into_iter().zip(along("20")).collect()
}

/// Finished designs go through every command, and what it writes can be read.
#[test]
fn every_design_goes_through_every_command() {
    let mut all = designs("tests/trials/products");
    all.extend(designs("../../examples"));
    each(&all, 8, |design| {
        let mut wrong = Vec::new();
        let folder = tempfile::tempdir().expect("a directory");
        let design = plain(design);
        let report = seamwright(&["check", design, "--json"]);
        let report: Value = serde_json::from_slice(&report.stdout).unwrap_or_default();
        if report["ok"] != true {
            return vec![format!("not ok: {report}")];
        }
        let listed = report["designs"].as_array().expect("the designs");
        let steps = listed[0]["steps"].as_array().expect("the steps");
        let last = steps
            .last()
            .map_or("", |s| s["number"].as_str().unwrap_or_default());

        let picture = folder.path().join("pattern.png");
        let out = seamwright(&["render", design, "-o", plain(&picture), "--pixels", "500"]);
        let drawn = std::fs::read(&picture).unwrap_or_default();
        if !out.status.success() || !drawn.starts_with(b"\x89PNG") || drawn.len() < 2_000 {
            wrong.push(format!("render: {}", text(&out.stderr)));
        }

        let to = folder.path().join("out");
        let out = seamwright(&["export", design, "-o", plain(&to)]);
        let files: Vec<PathBuf> = text(&out.stdout)
            .lines()
            .filter_map(|line| line.strip_prefix("wrote ").map(PathBuf::from))
            .collect();
        let with = |ending: &str| {
            let fits = |f: &&PathBuf| f.extension().is_some_and(|e| e == ending);
            files.iter().filter(fits).cloned().collect::<Vec<_>>()
        };
        let (shop, home): (Vec<PathBuf>, Vec<PathBuf>) = with("pdf")
            .into_iter()
            .partition(|f| plain(f).ends_with("-print-shop.pdf"));
        // Nothing goes to the shop when all pieces are measured on the fabric.
        let is_whole = home.len() == listed.len()
            && shop.len() == with("svg").len()
            && [0, listed.len()].contains(&shop.len());
        if !is_whole || with("dxf").is_empty() {
            wrong.push(format!("export: {files:?} {}", text(&out.stderr)));
        }
        for file in with("dxf") {
            if outline(&file).len() < 3 {
                wrong.push(format!("{} has no outline", file.display()));
            }
        }
        for file in home {
            let pdf = Document::load(&file).expect("a PDF");
            let pages: Vec<u32> = pdf.get_pages().into_keys().collect();
            let words = pdf
                .extract_text(&pages)
                .unwrap_or_default()
                .replace('\n', "");
            if !(2..40).contains(&pages.len()) || !words.contains(last) {
                wrong.push(format!("{} pages, step {last}", pages.len()));
            }
        }
        wrong
    });
}

#[test]
fn everything_is_written_at_true_size() {
    let folder = tempfile::tempdir().expect("a directory");
    let has = |all: &[(f64, f64)], wanted: (f64, f64)| {
        let is_it = |p: &(f64, f64)| (p.0 - wanted.0).abs() < 0.1 && (p.1 - wanted.1).abs() < 0.1;
        all.iter().any(is_it)
    };
    // A coaster of 12 cm fits on a page.
    let (_kept, coaster) = written(
        "load(\"@blocks/shapes.star\", \"rectangle\")\nf = material(\"felt\", construction = \"nonwoven\", usable_width = 1 * m)\np = piece(\"coaster\", rectangle(\"coaster\", f, 12 * cm, 14 * cm))\nfinish(edges(p), \"raw\", allowance = 0 * mm)\nsteps([manual(\"Cut it out\")])\n",
    );
    for (paper, size) in [("a4", (210.0, 297.0)), ("letter", (215.9, 279.4))] {
        let to = folder.path().join(paper);
        let out = seamwright(&["export", &coaster, "-o", plain(&to), "--paper", paper]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        let pdf = Document::load(to.join("design.pdf")).expect("a PDF");
        for id in pdf.get_pages().values() {
            let page = pdf.get_dictionary(*id).expect("a page");
            let media = page
                .get(b"MediaBox")
                .and_then(|b| b.as_array())
                .expect("its size");
            let media: Vec<f64> = media
                .iter()
                .map(|n| f64::from(n.as_float().expect("a number")))
                .collect();
            assert!((media[2] / POINTS_PER_MM - size.0).abs() < 0.1, "{media:?}");
            assert!((media[3] / POINTS_PER_MM - size.1).abs() < 0.1, "{media:?}");
        }
        assert!(
            has(&paths(&pdf, 1), (100.0, 100.0)),
            "the square to measure"
        );
        let last = u32::try_from(pdf.get_pages().len()).expect("few pages");
        assert!(has(&paths(&pdf, last), (120.0, 140.0)), "the pattern");
        let points = outline(&to.join("design-dxf/coaster-felt-cut-1.dxf"));
        assert_eq!(
            points,
            [(0.0, 0.0), (120.0, 0.0), (120.0, 140.0), (0.0, 140.0)]
        );
    }
    let svg = folder.path().join("coaster.svg");
    let out = seamwright(&["render", &coaster, "-o", plain(&svg)]);
    assert!(out.status.success());
    let svg = std::fs::read_to_string(svg).expect("the drawing");
    let (_, width) = svg.split_once("width=\"").expect("a width");
    let (_, view) = svg.split_once("viewBox=\"0 0 ").expect("a view box");
    let number = |t: &str, end: &str| t.split(end).next().and_then(|n| n.parse::<f64>().ok());
    assert_eq!(
        number(width, "mm"),
        number(view, " "),
        "one unit is a millimeter"
    );
}

/// A piece starts at the edge of its drawing, and a line is drawn half to the outside of it.
#[test]
fn a_line_at_the_edge_keeps_its_width() {
    /// Pixels for each millimeter.
    const FINE: f32 = 10.0;
    let (folder, file) = written(
        "load(\"@blocks/shapes.star\", \"rectangle\")\nf = material(\"felt\", construction = \"nonwoven\", usable_width = 1 * m)\np = piece(\"coaster\", rectangle(\"coaster\", f, 12 * cm, 14 * cm))\nfinish(edges(p), \"raw\", allowance = 0 * mm)\nsteps([manual(\"Cut it out\")])\n",
    );
    let out = seamwright(&["export", &file, "-o", plain(folder.path())]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let screen = folder.path().join("screen.svg");
    let out = seamwright(&["render", &file, "-o", plain(&screen)]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    for (drawing, down) in [
        (screen, 20.0),
        (folder.path().join("design-print-shop.svg"), 30.0),
    ] {
        let svg = std::fs::read_to_string(&drawing).expect("the drawing");
        let tree = Tree::from_str(&svg, &Options::default()).expect("an SVG");
        // Its size is in pixels, of which an inch has 96.
        let scale = FINE * 25.4 / 96.0;
        let size = tree.size().to_int_size().scale_by(scale).expect("a size");
        let mut picture = Pixmap::new(size.width(), size.height()).expect("a picture");
        picture.fill(Color::WHITE);
        resvg::render(
            &tree,
            Transform::from_scale(scale, scale),
            &mut picture.as_mut(),
        );
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a row of a picture"
        )]
        let start = (down * FINE) as usize * size.width() as usize;
        let row = &picture.pixels()[start..start + size.width() as usize];
        let is_ink = |p: &PremultipliedColorU8| p.red() < 100;
        let lines = row
            .chunk_by(|a, b| is_ink(a) == is_ink(b))
            .filter(|run| is_ink(&run[0]));
        let widths: Vec<usize> = lines.map(<[_]>::len).collect();
        // The sides of the coaster, and of the square to measure.
        assert!(
            widths.len() >= 2 && widths.iter().all(|w| (4..=6).contains(w)),
            "{widths:?} in {}",
            drawing.display()
        );
    }
}

/// Small pieces have an arrow too. On velvet it has a head at the top alone.
#[test]
fn the_arrow_of_a_pile_points_to_the_top() {
    let arrows = |one_way: &str| {
        let (folder, file) = written(&format!(
            "load(\"@blocks/shapes.star\", \"rectangle\")\nf = material(\"velvet\", construction = \"woven\", usable_width = 1 * m, one_way = {one_way})\nback = piece(\"back\", rectangle(\"back\", f, 12 * cm, 14 * cm))\npaw = piece(\"paw\", rectangle(\"paw\", f, 5 * cm, 16 * mm))\nfinish(edges(back) + edges(paw), \"raw\", allowance = 5 * mm)\n"
        ));
        let drawing = folder.path().join("screen.svg");
        let out = seamwright(&["render", &file, "-o", plain(&drawing)]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        let svg = std::fs::read_to_string(&drawing).expect("the drawing");
        // A head is an open line of three points, and the second one is its tip.
        let head = |shape: &str| {
            let points: Vec<&str> = shape.strip_prefix('M')?.split('L').collect();
            let y = |at: usize| points[at].split_once(' ')?.1.parse::<f64>().ok();
            (points.len() == 3).then(|| Some(y(1)? < y(0)?)).flatten()
        };
        let shapes = svg.split("<path d=\"").skip(1);
        let shapes = shapes.filter_map(|s| Some(s.split_once('"')?.0));
        shapes.filter_map(head).collect::<Vec<bool>>()
    };
    assert_eq!(arrows("True"), [true, true]);
    assert_eq!(arrows("False"), [true, false, true, false]);
}

/// The side of an A0 sheet is 841 mm, and 821 mm of it are printed.
#[test]
fn a_print_shop_gets_large_sheets() {
    let sheets = |wide: u32, high: u32| {
        let (folder, file) = written(&format!(
            "f = material(\"f\", construction = \"woven\")\np = piece(\"p\", panel(\"p\", fabric = f, points = {{\"a\": (0 * mm, 0 * mm), \"b\": ({wide} * mm, 0 * mm), \"c\": (500 * mm, {high} * mm)}}, edges = {{\"low\": line(\"a\", \"b\"), \"right\": line(\"b\", \"c\"), \"left\": line(\"c\", \"a\")}}))\nfinish(edges(p), \"raw\")\nsteps([manual(\"Cut it out\")])\n"
        ));
        let out = seamwright(&["export", &file, "-o", plain(folder.path())]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        let pdf = Document::load(folder.path().join("design-print-shop.pdf")).expect("a PDF");
        let svg = std::fs::read_to_string(folder.path().join("design-print-shop.svg"));
        let count = pdf.get_pages().len();
        let page = pdf.get_pages()[&1];
        let media = pdf.get_dictionary(page).and_then(|p| p.get(b"MediaBox"));
        let media = media.and_then(|b| b.as_array()).expect("its size");
        let side = |i: usize| f64::from(media[i].as_float().expect("a number")) / POINTS_PER_MM;
        assert!((side(2) - 841.0).abs() < 0.1 && (side(3) - 1189.0).abs() < 0.1);
        (count, paths(&pdf, 1), svg.expect("the drawing"))
    };
    let has = |all: &[(f64, f64)], wanted: (f64, f64)| {
        let is_it = |p: &(f64, f64)| (p.0 - wanted.0).abs() < 0.1 && (p.1 - wanted.1).abs() < 0.1;
        all.iter().any(is_it)
    };
    let (count, drawn, _) = sheets(700, 300);
    assert!(
        count == 1 && has(&drawn, (700.0, 300.0)) && has(&drawn, (100.0, 100.0)),
        "{drawn:?}"
    );
    // Too wide for the sheet, so it lies on its side. With margins, the square is beside it.
    let (count, drawn, svg) = sheets(1000, 300);
    assert!(count == 1 && has(&drawn, (300.0, 1000.0)), "{drawn:?}");
    assert!(
        svg.contains("width=\"429mm\" height=\"1021mm\" viewBox=\"0 0 429 1021\""),
        "{svg}"
    );
    // It fits neither way, and goes on over the next sheets.
    assert!(sheets(1000, 1500).0 > 1);
}

/// 0 for a good design, 1 for one with errors, and 2 when the command could not work.
#[test]
fn the_exit_code_says_how_it_went() {
    let (folder, wrong) = written("print('width', 3)\nrequire('w', 3 * cm, equals = 4 * cm)\n");
    let out = seamwright(&["check", &wrong]);
    let said = text(&out.stdout);
    assert_eq!(out.status.code(), Some(1));
    assert!(said.starts_with("printed: width 3\nerror["), "{said}");
    assert!(said.contains("design.star:2:1: "), "{said}");

    let to = folder.path().join("out");
    let out = seamwright(&["export", &wrong, "-o", plain(&to)]);
    assert_eq!(out.status.code(), Some(1));
    assert!(!to.exists(), "a wrong pattern is not written");

    let skirt = example("skirt");
    let skirt = plain(&skirt);
    let under_a_file = format!("{skirt}/there.png");
    for arguments in [
        &["check", "none.star"][..],
        &["check", skirt, "--size", "39"],
        &["render", skirt, "-o", &under_a_file],
        &["render", skirt, "-o", "skirt.jpg"],
    ] {
        assert_eq!(
            seamwright(arguments).status.code(),
            Some(2),
            "{arguments:?}"
        );
    }
}

/// The proposal says where each step was.
#[test]
fn an_order_of_steps_is_proposed() {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/trials/cases/turned_before_the_sides.star"
    );
    let out = seamwright(&["plan", file]);
    let said = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{said}");
    let turn = said.lines().find(|line| line.contains("turn(through = "));
    let is_right = |line: &str| line.starts_with("   5. ") && line.ends_with("# step 2");
    assert!(turn.is_some_and(is_right), "{said}");
}

#[test]
fn a_size_can_be_asked_for() {
    let folder = tempfile::tempdir().expect("a directory");
    let skirt = example("skirt");
    let to = plain(folder.path());
    let out = seamwright(&["export", plain(&skirt), "-o", to, "--size", "36,44"]);
    let said = text(&out.stdout);
    assert_eq!(said.matches("-print-shop.pdf\n").count(), 2, "{said}");
    assert_eq!(said.matches(".pdf\n").count(), 4, "{said}");
    assert!(folder.path().join("skirt-36.pdf").exists());
    assert!(
        folder
            .path()
            .join("skirt-44-dxf/front-twill-cut-1.dxf")
            .exists()
    );
}

/// A size has the same files whichever sizes are asked for, also with a long name and with signs in it. An error in
/// one size does not keep the others from being written.
#[test]
fn a_size_keeps_its_files() {
    let (folder, file) = written(&format!(
        "load(\"@blocks/shapes.star\", \"rectangle\")\ndesign(\"{}\")\nsize = sizes([\"8\", \"8+\", \"10\"], base = \"8\", wide = [20, 22, 24] * cm)\nprint(size.wide)\nif size.name == \"10\":\n    fail(\"too large\")\nf = material(\"f\", construction = \"woven\", usable_width = 1 * m)\np = piece(\"p\", rectangle(\"p\", f, size.wide, 20 * cm))\nhem(edges(p), depth = 1 * cm, folds = 1)\nsteps([work(edges(p))])\n",
        "a long name ".repeat(9)
    ));
    let to = plain(folder.path()).to_owned();
    let export = |more: &[&str]| -> Vec<String> {
        let arguments = [&["export", &file, "-o", &to][..], more].concat();
        let out = seamwright(&arguments);
        let said = text(&out.stdout);
        said.lines().map(str::to_owned).collect()
    };
    let both = export(&["--size", "8,8+"]);
    let second = export(&["--size", "8+"]);
    assert_eq!((both.len(), second.len()), (12, 6), "{both:?} {second:?}");
    assert_eq!(both[6..], second[..]);
    assert!(
        export(&[])
            .iter()
            .any(|line| line.contains("too large (size 10)"))
    );
    let said = text(&seamwright(&["check", &file, "--size", "8+"]).stdout);
    assert!(
        said.starts_with("printed (size 8+): 220 mm\nCut (size 8+):"),
        "{said}"
    );
}

/// Texts that are too long for a line, in letters of another font, or with signs that no file format takes.
#[test]
fn every_text_is_whole_on_its_page() {
    let step = "\u{5e03}\u{3092}\u{88cf}\u{8fd4}\u{3057}\u{3066}".repeat(40);
    let (folder, file) = written(&format!(
        "load(\"@blocks/shapes.star\", \"rectangle\")\ndesign(\"{}the end\")\nf = material(\"cream cotton canvas\", construction = \"woven\", usable_width = 1 * m)\np = piece(\"p\\x01q\", rectangle(\"p\", f, 2 * cm, 3 * cm))\nfinish(edges(p), \"raw\")\nsteps([manual(\"{step}\"), manual(\"{} last\")])\n",
        "a long title ".repeat(8),
        "x".repeat(300)
    ));
    let out = seamwright(&["export", &file, "-o", plain(folder.path())]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let said = text(&out.stdout);
    let pdf = said
        .lines()
        .find_map(|l| l.strip_prefix("wrote ").filter(|l| l.ends_with("pdf")));
    let pdf = Document::load(pdf.expect("a PDF")).expect("it can be read");
    let count = format!("  {} pages", pdf.get_pages().len());
    assert!(said.lines().any(|line| line == count), "{said}");
    let words = |page: u32| {
        pdf.extract_text(&[page])
            .expect("its text")
            .replace('\n', "")
    };
    assert!(words(1).contains("the end"), "{}", words(1));
    assert!(words(2).contains("last"), "{}", words(2));
    assert_eq!(words(2).matches('x').count(), 300);
    // On a narrow piece, a line ends between two words.
    let on_piece = words(3).replace(' ', "");
    assert!(on_piece.contains("1ofcreamcottoncanvas"), "{on_piece}");
}

/// What is wrong in several sizes is told once, with the sizes.
#[test]
fn a_mistake_in_some_sizes_names_them() {
    let (_folder, file) = written(
        "load(\"@blocks/shapes.star\", \"rectangle\")\nsize = sizes([\"S\", \"M\", \"L\"], base = \"M\", wide = [60, 80, 100] * cm)\nf = material(\"f\", construction = \"woven\", usable_width = 70 * cm)\np = piece(\"p\", rectangle(\"p\", f, size.wide, 20 * cm))\nhem(edges(p), depth = 1 * cm)\nsteps([work(edges(p))])\n",
    );
    let said = text(&seamwright(&["check", &file]).stdout);
    let told: Vec<&str> = said
        .lines()
        .filter(|l| l.contains("wider-than-fabric"))
        .collect();
    assert_eq!(told.len(), 1, "{said}");
    assert!(told[0].ends_with("(size M, L)"), "{said}");
}

/// A slip in a loop is found at each piece that the loop makes.
#[test]
fn many_findings_of_one_kind_are_counted() {
    let (_folder, file) = written(
        "load(\"@blocks/shapes.star\", \"rectangle\")\nf = material(\"f\", construction = \"woven\")\nfor i in range(30):\n    piece(\"p%d\" % i, rectangle(\"p%d\" % i, f, 20 * cm, 20 * cm))\nsteps([manual(\"Cut them out\")])\n",
    );
    let said = text(&seamwright(&["check", &file]).stdout);
    let told = said
        .lines()
        .filter(|l| l.starts_with("error[unfinished-edge]"));
    let told: Vec<&str> = told.collect();
    assert_eq!(told.len(), 11, "{said}");
    assert!(
        told[10].starts_with("error[unfinished-edge]: and "),
        "{said}"
    );
    let all = text(&seamwright(&["check", &file, "--json"]).stdout);
    assert!(all.matches("unfinished-edge").count() >= 30);
}

/// Names that differ only in signs, and one that is longer than a file system takes.
#[test]
fn every_part_has_a_file_of_its_own() {
    let (folder, file) = written(
        "load(\"@blocks/shapes.star\", \"rectangle\")\nf = material(\"felt\", construction = \"nonwoven\", usable_width = 1 * m)\nfor i, name in enumerate([\"a b\", \"a-b\", \"A_B\", \"x\" * 300]):\n    p = piece(name, rectangle(name, f, (5 + i) * cm, 5 * cm))\n    finish(edges(p), \"raw\")\nsteps([manual(\"Cut them out\")])\n",
    );
    let out = seamwright(&["export", &file, "-o", plain(folder.path())]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let parts = std::fs::read_dir(folder.path().join("design-dxf")).expect("the parts");
    assert_eq!(parts.count(), 4);
}

/// An outline that is wrong can be looked at.
#[test]
fn a_design_with_errors_is_drawn() {
    let sheet = |edges: &str, seam: &str| {
        format!(
            "f = material(\"f\", construction = \"woven\")
s = panel(\"s\", fabric = f, points = {{\"a\": (0 * cm, 0 * cm), \"b\": (9 * cm, 0 * cm), \"c\": (9 * cm, 9 * cm)}}, edges = {{{edges}}})
p, q = piece(\"p\", s), piece(\"q\", s)
{seam}
"
        )
    };
    let whole = "\"x\": line(\"a\", \"b\"), \"y\": line(\"b\", \"c\"), \"z\": line(\"c\", \"a\")";
    for source in [
        sheet(&whole.replace("\"c\", \"a\"", "\"a\", \"c\""), ""),
        sheet(whole, "seam(\"s\", [], p.x, allowance = 1 * cm)"),
        sheet(
            whole,
            "u = free(\"u\", start = 0.2)\nseam(\"s\", p.x.part(0.5, u), q.x, allowance = 1 * cm)",
        ),
    ] {
        let (folder, file) = written(&source);
        let picture = folder.path().join("wrong.PNG");
        let out = seamwright(&["render", &file, "-o", plain(&picture)]);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
        let drawn = std::fs::read(picture).expect("a picture");
        assert!(drawn.starts_with(b"\x89PNG"));
    }
}

/// A part that the design no longer has could be cut by mistake.
#[test]
fn an_export_removes_the_parts_of_the_last_one() {
    let folder = tempfile::tempdir().expect("a directory");
    let old = folder.path().join("tote-dxf/old-part-cut-1.dxf");
    let own = folder.path().join("tote-dxf/nesting.dxf");
    std::fs::create_dir(old.parent().expect("a folder")).expect("a writable directory");
    for file in [&old, &own] {
        std::fs::write(file, "x").expect("a writable directory");
    }
    let tote = example("tote");
    let out = seamwright(&["export", plain(&tote), "-o", plain(folder.path())]);
    assert!(out.status.success());
    assert!(!old.exists() && own.exists());
}

#[test]
fn a_reader_that_stops_early_is_no_failure() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_seamwright"))
        .args(["check", plain(&example("skirt"))])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the command starts");
    drop(child.stdout.take());
    let out = child.wait_with_output().expect("it ends");
    assert!(out.status.success(), "{}", text(&out.stderr));
}
