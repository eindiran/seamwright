//! Whole designs go through every command. The results are only looked at from outside: files that open and
//! are not empty, and no answer that contradicts another one. `trials.rs` and `outputs.rs` have the details.

#[path = "common/blender.rs"]
mod blender;
mod common;

use std::path::{Path, PathBuf};
use std::process::Output;

use common::{designs, each, plain, seamwright};
use lopdf::Document;
use serde_json::Value;

/// The finished designs of the trials, and the examples.
fn whole_designs() -> Vec<PathBuf> {
    let mut all = designs("tests/trials/products");
    all.extend(designs("../../examples"));
    all
}

/// Collects what is not as it should be, so that one run shows all of it.
#[derive(Default)]
struct Wrong(Vec<String>);

impl Wrong {
    fn unless(&mut self, is_right: bool, what: impl FnOnce() -> String) {
        if !is_right {
            self.0.push(what());
        }
    }

    /// Whether a command succeeded.
    fn ran(&mut self, command: &str, out: &Output) -> bool {
        let is_right = out.status.success();
        self.unless(is_right, || {
            let said = String::from_utf8_lossy(&out.stderr);
            format!("{command} ended with {}: {said}", out.status)
        });
        is_right
    }
}

fn report(design: &Path) -> Option<Value> {
    let out = seamwright(&["check", plain(design), "--json"]);
    serde_json::from_slice(&out.stdout).ok()
}

fn count(value: &Value) -> usize {
    value.as_array().map_or(0, Vec::len)
}

/// The files that a command says it wrote.
fn written(out: &Output) -> Vec<PathBuf> {
    let said = [&out.stdout, &out.stderr].map(|bytes| String::from_utf8_lossy(bytes).into_owned());
    let lines = said.iter().flat_map(|text| text.lines());
    lines
        .filter_map(|line| line.strip_prefix("wrote ").map(PathBuf::from))
        .collect()
}

fn with_ending<'a>(files: &'a [PathBuf], ending: &str) -> Vec<&'a PathBuf> {
    let fits = |file: &&PathBuf| file.extension().is_some_and(|e| e == ending);
    files.iter().filter(fits).collect()
}

/// A PDF whose pages are all of one paper, given in points. Its text has the last step's number.
fn look_at_pdf(file: &Path, size: [f32; 2], steps: usize, wrong: &mut Wrong) {
    let Ok(pdf) = Document::load(file) else {
        wrong.unless(false, || format!("{} cannot be read", file.display()));
        return;
    };
    let pages = pdf.get_pages();
    wrong.unless(pages.len() >= 3, || format!("{} pages", pages.len()));
    for (number, id) in &pages {
        let page = pdf.get_dictionary(*id).expect("a page");
        let media = page.get(b"MediaBox").and_then(|b| b.as_array());
        let media: Vec<f32> = media.map_or(Vec::new(), |sides| {
            sides.iter().filter_map(|s| s.as_float().ok()).collect()
        });
        // A wide piece takes fewer sheets when they lie on their side.
        let is_near = |a: f32, b: f32| (a - b).abs() < 1.0;
        let is_right = matches!(media[..], [_, _, x, y]
            if is_near(x.min(y), size[0]) && is_near(x.max(y), size[1]));
        wrong.unless(is_right, || format!("page {number} is {media:?}"));
    }
    let numbers: Vec<u32> = pages.into_keys().collect();
    let words = pdf.extract_text(&numbers).unwrap_or_default();
    let is_told = words.split_whitespace().any(|w| w == steps.to_string());
    wrong.unless(is_told, || format!("step {steps} is not in the PDF"));
}

/// Each file of `parts.csv` has one closed outline and nothing else.
fn look_at_parts(files: &[PathBuf], wrong: &mut Wrong) {
    let lists = with_ending(files, "csv");
    let [list] = lists[..] else {
        wrong.unless(false, || format!("{} lists of parts", lists.len()));
        return;
    };
    let rows = std::fs::read_to_string(list).expect("the list");
    let names: Vec<&str> = rows
        .lines()
        .skip(1)
        .filter_map(|row| row.split(',').next())
        .map(|name| name.trim_matches('"'))
        .collect();
    let drawings = with_ending(files, "dxf");
    wrong.unless(names.len() == drawings.len() && !names.is_empty(), || {
        format!(
            "{} parts are listed, and {} written",
            names.len(),
            drawings.len()
        )
    });
    for name in names {
        let drawing = std::fs::read_to_string(list.with_file_name(name)).unwrap_or_default();
        let outlines = drawing.matches("\r\nPOLYLINE\r\n").count();
        let is_whole = outlines == 1 && drawing.trim_end().ends_with("EOF");
        wrong.unless(is_whole, || format!("{name} has {outlines} outlines"));
    }
}

fn look_at_commands(design: &Path) -> Vec<String> {
    const A4: [f32; 2] = [595.3, 841.9];
    const LETTER: [f32; 2] = [612.0, 792.0];
    /// The first bytes of every PNG.
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
    let mut wrong = Wrong::default();
    let folder = tempfile::tempdir().expect("a directory");
    let path = |name: &str| plain(&folder.path().join(name)).to_owned();
    let design = plain(design);

    let out = seamwright(&["check", design]);
    wrong.ran("check", &out);
    let Some(report) = report(Path::new(design)) else {
        wrong.unless(false, || "check --json prints no JSON".to_owned());
        return wrong.0;
    };
    let steps = count(&report["instructions"]);
    wrong.unless(report["ok"] == true, || "has errors".to_owned());
    for list in ["instructions", "cutting_list", "fabric_list"] {
        wrong.unless(count(&report[list]) > 0, || format!("{list} is empty"));
    }

    let picture = path("pattern.png");
    let out = seamwright(&["render", design, "-o", &picture, "--pixels", "500"]);
    if wrong.ran("render", &out) {
        let bytes = std::fs::read(&picture).unwrap_or_default();
        let is_drawn = bytes.starts_with(PNG) && bytes.len() > 2_000;
        wrong.unless(is_drawn, || format!("a picture of {} bytes", bytes.len()));
    }

    let to = path("a4");
    let out = seamwright(&["export", design, "-o", &to, "--dxf", "parts"]);
    if wrong.ran("export", &out) {
        let files = written(&out);
        let is_there = |file: &PathBuf| file.metadata().is_ok_and(|m| m.len() > 0);
        wrong.unless(files.iter().all(is_there), || "a file is missing".into());
        for file in with_ending(&files, "svg") {
            let drawing = std::fs::read_to_string(file).expect("the drawing");
            let parsed = roxmltree::Document::parse(&drawing);
            wrong.unless(parsed.is_ok(), || format!("the SVG: {parsed:?}"));
        }
        for file in with_ending(&files, "json") {
            let outlines = std::fs::read(file).expect("the outlines");
            let outlines: Value = serde_json::from_slice(&outlines).unwrap_or_default();
            // A design without a size table has one entry without a name.
            let sizes = count(&report["sizes"]).max(1);
            let has_all = count(&outlines["sizes"]) == sizes;
            wrong.unless(has_all, || format!("not {sizes} sizes in the JSON"));
        }
        let documents = with_ending(&files, "pdf");
        wrong.unless(documents.len() == 1, || "not one PDF".to_owned());
        for file in documents {
            look_at_pdf(file, A4, steps, &mut wrong);
        }
        look_at_parts(&files, &mut wrong);
    }

    let to = path("letter");
    let more = [
        "--paper",
        "letter",
        "--style",
        "blueprint",
        "--dxf",
        "garment",
    ];
    let out = seamwright(&[&["export", design, "-o", &to], &more[..]].concat());
    if wrong.ran("export for Letter paper", &out) {
        let files = written(&out);
        for file in with_ending(&files, "pdf") {
            look_at_pdf(file, LETTER, steps, &mut wrong);
        }
        for file in with_ending(&files, "dxf") {
            let drawing = std::fs::read_to_string(file).expect("the drawing");
            let blocks = drawing.matches("\r\nBLOCK\r\n").count();
            wrong.unless(blocks > 0, || "a garment DXF without blocks".to_owned());
        }
    }
    wrong.0
}

#[test]
fn every_design_goes_through_every_command() {
    each(&whole_designs(), 8, look_at_commands);
}

/// Every step has a picture, and the film scripts have no doubt about any of them.
fn look_at_pictures(design: &Path) -> Vec<String> {
    let mut wrong = Wrong::default();
    let folder = tempfile::tempdir().expect("a directory");
    let to = plain(folder.path());
    let out = seamwright(&["film", plain(design), "--no-film", "-o", to]);
    if !wrong.ran("film", &out) {
        return wrong.0;
    }
    let said = String::from_utf8_lossy(&out.stderr);
    wrong.unless(!said.contains("may be wrong"), || said.clone().into_owned());
    let steps = report(design).map_or(0, |r| count(&r["instructions"]));
    let steps = (1..=steps).map(|step| format!("{step:02}.png"));
    for name in steps.chain(["finished.png".to_owned()]) {
        let size = folder.path().join(&name).metadata().map_or(0, |m| m.len());
        wrong.unless(size > 20_000, || format!("{name} has {size} bytes"));
    }
    wrong.0
}

/// Those that take a few seconds: a bound pad, a round sack with a cord, an apron, and a bag with a lining.
const QUICK: [&str; 4] = ["sit_pad", "stuff_sack", "pocket_apron", "laptop_tote"];

fn products(is_quick: bool) -> Vec<PathBuf> {
    let name = |file: &PathBuf| {
        file.file_stem()
            .expect("a name")
            .to_string_lossy()
            .into_owned()
    };
    let mut found = designs("tests/trials/products");
    found.retain(|file| QUICK.contains(&&*name(file)) == is_quick);
    found
}

#[test]
fn products_have_a_picture_of_each_step() {
    if blender::find().is_some() {
        each(&products(true), 4, look_at_pictures);
    }
}

#[test]
#[ignore = "takes minutes. `make smoke` runs it"]
fn the_other_products_have_a_picture_of_each_step() {
    if blender::find().is_some() {
        each(&products(false), 3, look_at_pictures);
    }
}

#[test]
fn every_text_is_printed() {
    let printed = |arguments: &[&str]| {
        let out = seamwright(arguments);
        assert!(out.status.success(), "{arguments:?}");
        let text = String::from_utf8(out.stdout).expect("text");
        assert!(text.len() > 100, "{arguments:?} prints \"{text}\"");
        text
    };
    for page in ["design", "trims", "sizes", "blocks", "making"] {
        printed(&["guide", page]);
    }
    for command in ["style", "machine", "--help"] {
        printed(&[command]);
    }
    for list in ["blocks", "examples"] {
        let names = printed(&[list]);
        let names = names.lines().filter(|line| !line.starts_with(' '));
        let names = names.filter_map(|line| line.split(": ").next());
        for name in names {
            printed(&[list, name]);
        }
    }
}
