//! Designs that agents wrote in trial projects, each with the results that it has to have.
//!
//! `trials/products` has the finished ones. `trials/cases` has small ones with one mistake each, and right
//! ones that are easily taken for wrong. The comment at the top of a file says what has to come out:
//!
//! ```text
//! # expect: ok                                   no error and no warning
//! # expect: warning stacking "leaves up to"      or `error`: its code, and a part of its message
//! # expect: says "cut 2 from canvas"             a part of the printed report
//! ```
//!
//! A finding that no line expects fails the test, and so does a line that nothing meets. For a wrong answer
//! from practice, add the design with the right answer.

mod common;

use std::path::{Path, PathBuf};

use common::{designs, each, plain, seamwright};
use serde_json::Value;

#[derive(Debug)]
enum Expected {
    Nothing,
    Finding {
        severity: String,
        code: String,
        part: String,
    },
    Said(String),
}

/// The lines `# expect:` before the first line that is no comment.
fn expected(source: &str) -> Vec<Expected> {
    let comments = source.lines().take_while(|line| line.starts_with('#'));
    let lines = comments.filter_map(|line| line.strip_prefix("# expect: "));
    let one = |line: &str| {
        if line == "ok" {
            return Expected::Nothing;
        }
        let (kind, quoted) = line.split_once('"').expect("a text in quotes");
        let part = quoted
            .strip_suffix('"')
            .expect("quotes at the end")
            .to_owned();
        match kind.split_whitespace().collect::<Vec<_>>()[..] {
            ["says"] => Expected::Said(part),
            [severity @ ("error" | "warning"), code] => Expected::Finding {
                severity: severity.to_owned(),
                code: code.to_owned(),
                part,
            },
            _ => panic!("cannot read \"{line}\""),
        }
    };
    lines.map(one).collect()
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).expect("text")
}

/// What is wrong with the results of a design.
fn compare(design: &Path) -> Vec<String> {
    let source = std::fs::read_to_string(design).expect("a design");
    let expected = expected(&source);
    let run = seamwright(&["check", plain(design), "--json"]);
    let Ok(report) = serde_json::from_slice::<Value>(&run.stdout) else {
        return vec![format!("no report: {}", text(run.stderr))];
    };
    let printed = text(seamwright(&["check", plain(design)]).stdout);
    let field = |finding: &Value, name: &str| finding[name].as_str().unwrap_or_default().to_owned();
    let found: Vec<[String; 3]> = report["diagnostics"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| ["severity", "code", "message"].map(|name| field(f, name)))
        .collect();

    let mut wrong = Vec::new();
    let is_right = expected.iter().any(|e| matches!(e, Expected::Nothing));
    let meets = |[severity, code, message]: &[String; 3], line: &Expected| {
        matches!(line, Expected::Finding { severity: s, code: c, part }
            if s == severity && c == code && message.contains(part))
    };
    for finding in &found {
        if !expected.iter().any(|line| meets(finding, line)) {
            wrong.push(format!("not expected: {}", finding.join(" ")));
        }
    }
    for line in &expected {
        let is_met = match line {
            Expected::Nothing => found.is_empty(),
            Expected::Finding { .. } => found.iter().any(|finding| meets(finding, line)),
            Expected::Said(part) => printed.contains(part),
        };
        if !is_met {
            wrong.push(format!("missing: {line:?}"));
        }
    }
    let findings = expected
        .iter()
        .filter(|e| matches!(e, Expected::Finding { .. }));
    if is_right == (findings.count() > 0) {
        wrong.push("says neither that it is ok nor what is wrong, or both".to_owned());
    }
    let has_errors = found.iter().any(|[severity, ..]| severity == "error");
    if run.status.code() != Some(i32::from(has_errors)) {
        wrong.push(format!("ended with {}", run.status));
    }
    wrong
}

#[test]
fn products_come_out_as_they_say() {
    each(&designs("tests/trials/products"), 8, compare);
}

#[test]
fn mistakes_are_found_and_right_designs_are_not_blamed() {
    each(&designs("tests/trials/cases"), 8, compare);
}

fn product(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/trials/products");
    folder.join(format!("{name}.star"))
}

fn shop(names: &[&str], more: &[&str]) -> String {
    let files: Vec<PathBuf> = names.iter().map(|name| product(name)).collect();
    let files = files.iter().map(|file| plain(file));
    let arguments: Vec<&str> = ["shop"]
        .into_iter()
        .chain(files)
        .chain(more.iter().copied())
        .collect();
    let out = seamwright(&arguments);
    assert!(out.status.success(), "{}", text(out.stderr));
    text(out.stdout)
}

/// Three designs share their fabrics from one file, and the arched one is made twice.
#[test]
fn the_covers_of_one_bed_are_bought_together() {
    let said = shop(
        &["guard_rail_cover", "back_rail_cover", "arched_rail_cover"],
        &[],
    );
    for part in [
        "3. 2 x arched rail cover\n",
        // 108 cm for the guard, twice 91 cm beside the support at the back, and 95 cm for each arch.
        "19 mm wide: 480 cm, cut into 108 cm + 91 cm + 91 cm + 95 cm + 95 cm\n",
        "arched rail cover, padding_inside: cut 4 from cotton batting, 2 for each",
        // The two straight covers have pieces of one name and of different sizes.
        "guard rail cover, outer: cut 1 from quilting cotton (240 mm across the grain, 1119 mm along it)",
        "back rail cover, outer: cut 1 from quilting cotton (245 mm across the grain, 1926 mm along it)",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }
}

#[test]
fn a_kit_keeps_its_sizes_and_shapes_apart() {
    let said = shop(
        &["camp_cushion", "stuff_sack", "sit_pad"],
        &["--sizes", "S,L"],
    );
    for part in [
        "2. stuff sack, size S\n  3. stuff sack, size L. Not counted: size M\n",
        "nylon cord, 3 mm thick: 164 cm, cut into 69 cm + 95 cm\n",
        "2 x cord lock for a 3 mm cord\n",
        "stuff sack S, base: cut 1 from ripstop nylon (160 mm across the grain, 160 mm along it)",
        "stuff sack L, base: cut 1 from ripstop nylon (240 mm across the grain, 240 mm along it)",
        // The cushion and the sit pad are of the same canvas, and share its length.
        "cotton canvas: 75 cm of fabric that is 145 cm wide",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }
}

/// Sixteen pieces of one outline, in three fabrics and half of them turned over, need one printed pattern.
#[test]
fn a_pair_of_mitts_has_one_printed_outline() {
    let folder = tempfile::tempdir().expect("a directory");
    let mitts = product("quilted_mitts");
    let to = plain(folder.path());
    let out = seamwright(&["export", plain(&mitts), "-o", to, "--dxf", "parts"]);
    assert!(out.status.success(), "{}", text(out.stderr));
    let pdf = lopdf::Document::load(folder.path().join("mitts-a4.pdf")).expect("a PDF");
    let pages: Vec<u32> = pdf.get_pages().into_keys().collect();
    let words = pdf.extract_text(&pages).expect("the text of the pages");
    assert!(words.contains("mitt A1: column 1"), "{words}");
    for same in ["mitt_lining A1", "mitt_batting A1"] {
        assert!(!words.contains(same), "{same}: {words}");
    }

    // A cutting service needs a file for each fabric and each way up, named after what is in it.
    let list = folder.path().join("mitts-parts/parts.csv");
    let list = std::fs::read_to_string(list).expect("the list");
    let row = |line: &str| -> [String; 2] {
        let fields: Vec<&str> = line.split(',').map(|f| f.trim_matches('"')).collect();
        [fields[0], fields[6]].map(str::to_owned)
    };
    let rows: Vec<[String; 2]> = list.lines().skip(1).map(row).collect();
    let pads = "left_pad_back_1 left_pad_back_2 right_pad_palm_1 right_pad_palm_2";
    let turned = "right_pad_back_1 right_pad_back_2 left_pad_palm_1 left_pad_palm_2";
    for (file, pieces) in [
        ("mitt-canvas-cut-2", "left_back right_palm"),
        ("mitt-turned-over-canvas-cut-2", "right_back left_palm"),
        ("grip-canvas-cut-2", "left_grip right_grip"),
        (
            "mitt-lining-cotton-cut-2",
            "right_lining_back left_lining_palm",
        ),
        (
            "mitt-lining-turned-over-cotton-cut-2",
            "left_lining_back right_lining_palm",
        ),
        ("left-loop-right-loop-canvas-cut-2", "left_loop right_loop"),
        ("mitt-batting-cotton-batting-cut-4", pads),
        ("mitt-batting-turned-over-cotton-batting-cut-4", turned),
    ] {
        let wanted = [format!("mitts-{file}.dxf"), pieces.to_owned()];
        assert!(rows.contains(&wanted), "{wanted:?}: {list}");
    }
    assert_eq!(rows.len(), 8, "{list}");
}
