//! Reads design files. A design file is Starlark: Python syntax, with no imports and no file or
//! network access. Evaluation stops at fixed limits on work, memory, and call depth.
//!
//! The limits catch a runaway design. They are not a sandbox for hostile code: starlark checks
//! them only from time to time, so a string that doubles in a loop can still take gigabytes.

mod api;
mod draft;
mod item;
mod number;
mod seams;
mod trims;

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use seamwright_kernel::solve;
use seamwright_model::{Code, Design, Diagnostic, SourceSpan};
use starlark::environment::{Globals, GlobalsBuilder, LibraryExtension, Module};
use starlark::eval::Evaluator;
use starlark::syntax::{AstModule, Dialect};

use crate::draft::Draft;

/// Function calls plus loop turns. The largest design here uses a few hundred.
const MAX_TICKS: u64 = 200_000;
const MAX_HEAP_BYTES: usize = 64 << 20;
const MAX_CALL_DEPTH: usize = 100;

/// Starlark plus what authors used to Python scripts expect: loops outside functions and
/// f-strings.
fn dialect() -> Dialect {
    Dialect {
        enable_top_level_stmt: true,
        enable_f_strings: true,
        ..Dialect::Standard
    }
}

fn globals() -> Globals {
    let extensions = [LibraryExtension::StructType, LibraryExtension::Print];
    GlobalsBuilder::extended_by(&extensions)
        .with(api::functions)
        .with(trims::functions)
        .build()
}

fn parse(file: &str, source: &str) -> Result<AstModule, Diagnostic> {
    AstModule::parse(file, source.to_owned(), &dialect()).map_err(|e| diagnostic(Code::Syntax, &e))
}

/// Checks a design file's syntax. `file` is the name that a diagnostic reports.
pub fn check_syntax(file: &str, source: &str) -> Result<(), Diagnostic> {
    parse(file, source).map(|_| ())
}

/// Runs a design file, and solves for its unknowns. The design it returns may still have errors
/// that a check finds.
pub fn evaluate(file: &str, source: &str) -> Result<Design, Diagnostic> {
    let globals = globals();
    let printed = RefCell::new(Vec::new());
    let run = |trial| {
        let (design, lines) = run(file, source, &globals, trial)?;
        printed.replace(lines);
        Ok(design)
    };
    let first = run(None)?;
    let names: Vec<String> = first.unknowns.iter().map(|u| u.name.clone()).collect();
    let try_values = |values: &[f64]| {
        run(Some(
            names.iter().cloned().zip(values.iter().copied()).collect(),
        ))
    };
    let mut design = solve(&try_values, first)?;
    for line in printed.take() {
        eprintln!("{line}");
    }
    if design.name.is_empty() {
        let stem = Path::new(file).file_stem();
        design.name = stem.map_or_else(|| "design".into(), |s| s.to_string_lossy().into_owned());
    }
    Ok(design)
}

/// Runs a design file once. Returns the design, and the lines it printed.
fn run(
    file: &str,
    source: &str,
    globals: &Globals,
    trial: Option<Vec<(String, f64)>>,
) -> Result<(Design, Vec<String>), Diagnostic> {
    let ast = parse(file, source)?;
    let draft = Draft {
        trial,
        ..Draft::default()
    };
    let run = || {
        Module::with_temp_heap(|module| -> starlark::Result<()> {
            let mut evaluator = Evaluator::new(&module);
            evaluator.set_max_tick_count(MAX_TICKS)?;
            evaluator.set_max_heap_size(MAX_HEAP_BYTES)?;
            evaluator.set_max_callstack_size(MAX_CALL_DEPTH)?;
            evaluator.set_print_handler(&draft);
            evaluator.extra = Some(&draft);
            evaluator.eval_module(ast, globals).map(|_| ())
        })
    };
    // starlark panics when a string outgrows its length field. The half-built design is dropped
    // with the error, so no broken state is seen.
    let Ok(result) = catch_unwind(AssertUnwindSafe(run)) else {
        let message = "the design file made a value that is too large to hold";
        return Err(Diagnostic::error(Code::Evaluation, message));
    };
    result.map_err(|e| diagnostic(Code::Evaluation, &e))?;
    Ok((draft.design.into_inner(), draft.printed.into_inner()))
}

fn diagnostic(code: Code, error: &starlark::Error) -> Diagnostic {
    // With every cause, such as the seam that a wrong opening is in.
    let message = format!("{:#}", error.without_diagnostic());
    let is_bare_number =
        message.contains("not supported for types") && message.contains("quantity");
    let mut found = Diagnostic::error(code, message);
    if is_bare_number {
        found = found.with_help("give the plain number a unit, such as 18 * cm");
    }
    found.at(error.span().map(source_span))
}

fn source_span(span: &starlark::codemap::FileSpan) -> SourceSpan {
    let begin = span.resolve_span().begin;
    SourceSpan {
        file: span.filename().to_owned(),
        line: begin.line + 1,
        column: begin.column + 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(source: &str) -> Diagnostic {
        evaluate("bag.star", source).unwrap_err()
    }

    #[test]
    fn a_syntax_error_points_at_its_line() {
        let found = error("width = 1\nimport os\n");
        assert_eq!(found.code, Code::Syntax);
        let source = found.source.unwrap();
        assert_eq!(
            (source.file.as_str(), source.line, source.column),
            ("bag.star", 2, 1)
        );
    }

    #[test]
    fn a_number_without_a_unit_is_an_error_at_its_line() {
        let found = error("a = 10 * mm\nb = a + 5\n");
        assert!(
            found.message.contains("give the plain number a unit"),
            "{}",
            found.message
        );
        assert_eq!(found.source.unwrap().line, 2);
    }

    #[test]
    fn units_convert_and_cancel() {
        let source = "
def expect(ok):
    if not ok:
        fail('wrong')
expect(2 * cm == 20 * mm)
expect(-(1 * cm) + 3 * cm == 20 * mm)
expect(1 * inch / (1 * mm) == 25.4)
expect(max(1 * cm, 2 * mm) == 1 * cm)
expect(sum([1 * cm, 2 * cm]) == 30 * mm)
expect(fmt(123.4 * mm, 'cm', 1) == '12.3 cm')
expect(hypot(3 * mm, 4 * mm) == 5 * mm)
expect(1 * mm != 1)
";
        evaluate("t.star", source).unwrap();
    }

    #[test]
    fn runaway_designs_are_stopped() {
        for source in [
            "def f():\n    for i in range(2000000000):\n        pass\nf()",
            "def f(n):\n    return 1 if n == 0 else f(n - 1) + f(n - 1)\nf(60)",
            "def f(n):\n    return f(n + 1)\nf(0)",
            "def f():\n    x = []\n    for i in range(100000):\n        x.append('a' * 10000)\nf()",
        ] {
            assert_eq!(error(source).code, Code::Evaluation, "{source}");
        }
    }
}
