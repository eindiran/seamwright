//! What the tests of the language share.

use seamwright_core::{Design, Diagnostic};
use seamwright_lang::compile;

/// The first size of a design, or the only one.
pub fn evaluate(file: &str, source: &str) -> Result<Design, Diagnostic> {
    compile(file, source).remove(0).design
}

#[allow(dead_code, reason = "not every test file reads one")]
pub fn example(name: &str) -> String {
    let path = format!("{}/../../examples/{name}.star", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}
