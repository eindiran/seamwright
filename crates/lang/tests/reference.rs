//! The documentation, held against the language.

mod common;

use common::evaluate;
use seamwright_core::{Diagnostic, check};

const REFERENCE: &str = include_str!("../../../docs/language.md");
const README: &str = include_str!("../../../README.md");

/// The code blocks of a page that are marked with a language.
fn blocks<'a>(page: &'a str, language: &str) -> Vec<&'a str> {
    let fence = format!("```{language}\n");
    let after = page.split(fence.as_str()).skip(1);
    after
        .map(|rest| rest.split("```").next().expect("a block"))
        .collect()
}

fn found(source: &str) -> Vec<Diagnostic> {
    match evaluate("reference.star", source) {
        Ok(design) => check(&design),
        Err(error) => vec![error],
    }
}

/// The blocks marked `python` continue each other, and those marked `py` stand alone.
#[test]
fn every_example_runs() {
    let whole = blocks(REFERENCE, "python").concat();
    assert_eq!(found(&whole), []);
    for block in blocks(REFERENCE, "py") {
        assert!(
            evaluate("reference.star", block).is_ok(),
            "{:?}\n{block}",
            found(block)
        );
    }
    assert_eq!(found(blocks(README, "python")[0]), []);
}

#[test]
fn every_function_is_documented() {
    let modules = [
        include_str!("../src/conditions.rs"),
        include_str!("../src/math.rs"),
        include_str!("../src/outline.rs"),
        include_str!("../src/panels.rs"),
        include_str!("../src/places.rs"),
        include_str!("../src/closures.rs"),
        include_str!("../src/reshape.rs"),
        include_str!("../src/rims.rs"),
        include_str!("../src/scope.rs"),
        include_str!("../src/seams.rs"),
        include_str!("../src/steps.rs"),
        include_str!("../src/trims.rs"),
        include_str!("../blocks/bag.star"),
        include_str!("../blocks/pocket.star"),
        include_str!("../blocks/shapes.star"),
    ];
    let mut count = 0;
    for module in modules {
        let functions = module
            .split_once("#[starlark_module]")
            .map_or(module, |(_, m)| m);
        for line in functions.lines() {
            let start = line
                .strip_prefix("    fn ")
                .or_else(|| line.strip_prefix("def "));
            let Some(name) = start.and_then(|s| s.split(['<', '(']).next()) else {
                continue;
            };
            assert!(
                REFERENCE.contains(&format!("`{name}(")),
                "{name}() is not in the reference"
            );
            count += 1;
        }
    }
    assert!(count > 40, "{count} functions");
}
