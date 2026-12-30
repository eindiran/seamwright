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

use std::collections::BTreeSet;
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
            [severity @ ("error" | "warning" | "note"), code] => Expected::Finding {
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
    let listed = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let designs = listed(&report["designs"]);
    let findings = designs.iter().flat_map(|d| listed(&d["findings"]));
    let all = findings.map(|f| ["severity", "code", "message"].map(|name| field(&f, name)));
    // A note is no blame.
    let (notes, found): (BTreeSet<[String; 3]>, BTreeSet<[String; 3]>) =
        all.partition(|[severity, ..]| severity == "note");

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
            Expected::Finding { .. } => {
                let mut all = found.iter().chain(&notes);
                all.any(|finding| meets(finding, line))
            }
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

/// Sixteen pieces of one outline, in three fabrics and half of them turned over, need one printed pattern. A
/// cutting service needs a file for each fabric and each way up.
#[test]
fn a_pair_of_mitts_has_one_printed_outline() {
    let folder = tempfile::tempdir().expect("a directory");
    let mitts = product("quilted_mitts");
    let out = seamwright(&["export", plain(&mitts), "-o", plain(folder.path())]);
    assert!(out.status.success(), "{}", text(out.stderr));
    let pdf = lopdf::Document::load(folder.path().join("mitts.pdf")).expect("a PDF");
    let pages: Vec<u32> = pdf.get_pages().into_keys().collect();
    let words = pdf.extract_text(&pages).expect("the text of the pages");
    let words = words.replace('\n', "");
    let names = words.matches("mitt + mitt_batting + mitt_lining").count();
    // One on the first page, and one where it is printed.
    assert_eq!(names, 2, "{words}");

    let files = std::fs::read_dir(folder.path().join("mitts-dxf")).expect("the parts");
    let files: BTreeSet<String> = files
        .map(|f| {
            f.expect("a file")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    let wanted = [
        "grip-canvas-cut-2.dxf",
        "left-loop-right-loop-canvas-cut-2.dxf",
        "mitt-batting-cotton-batting-cut-4.dxf",
        "mitt-batting-turned-over-cotton-batting-cut-4.dxf",
        "mitt-canvas-cut-2.dxf",
        "mitt-lining-cotton-cut-2.dxf",
        "mitt-lining-turned-over-cotton-cut-2.dxf",
        "mitt-turned-over-canvas-cut-2.dxf",
    ];
    assert_eq!(files, wanted.map(str::to_owned).into());
}
