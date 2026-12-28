//! Reads design files. A design file is Starlark: Python syntax, with no network access, and no file
//! access but for `load()` from its own folder. Evaluation stops at fixed limits on work, memory, and call depth.
//!
//! The limits catch a runaway design. They are not a sandbox for hostile code: starlark checks
//! them only from time to time, so a string that doubles in a loop can still take gigabytes.

mod api;
mod draft;
mod item;
mod load;
mod number;
mod scope;
mod seams;
mod sizes;
mod trims;

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use seamwright_kernel::solve;
use seamwright_model::{Code, Design, Diagnostic, SizeColumn, SourceSpan, Unit};
use starlark::environment::{Globals, GlobalsBuilder, LibraryExtension, Module};
use starlark::eval::Evaluator;
use starlark::syntax::{AstModule, Dialect};

use crate::draft::Draft;
use crate::load::{LIBRARY, Loader, SHAPES};
use starlark::errors::Frame;

pub use crate::load::library;

/// Function calls plus loop turns. The largest design here uses a few hundred.
const MAX_TICKS: u64 = 200_000;
const MAX_HEAP_BYTES: usize = 64 << 20;
const MAX_CALL_DEPTH: usize = 100;

/// Values for the unknowns, by name.
type Trial = Vec<(String, f64)>;

/// Starlark plus what authors used to Python scripts expect: loops outside functions and
/// f-strings.
fn dialect() -> Dialect {
    Dialect {
        enable_top_level_stmt: true,
        enable_f_strings: true,
        ..Dialect::Standard
    }
}

/// Stops a runaway file, see the head of this module.
fn limit(evaluator: &mut Evaluator) -> starlark::Result<()> {
    evaluator.set_max_tick_count(MAX_TICKS)?;
    evaluator.set_max_heap_size(MAX_HEAP_BYTES)?;
    evaluator.set_max_callstack_size(MAX_CALL_DEPTH)?;
    Ok(())
}

fn globals() -> Globals {
    let extensions = [LibraryExtension::StructType, LibraryExtension::Print];
    GlobalsBuilder::extended_by(&extensions)
        .with(api::functions)
        .with(trims::functions)
        .with(sizes::functions)
        .with(scope::functions)
        .build()
}

/// Reads the syntax of a file. Some editors put a byte order mark at its start, which is no part of it.
fn syntax(file: &str, source: &str) -> starlark::Result<AstModule> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    AstModule::parse(file, source.to_owned(), &dialect())
}

fn parse(file: &str, source: &str) -> Result<AstModule, Diagnostic> {
    syntax(file, source).map_err(|e| diagnostic(Code::Syntax, &e))
}

/// Checks a design file's syntax. `file` is the name that a diagnostic reports.
pub fn check_syntax(file: &str, source: &str) -> Result<(), Diagnostic> {
    parse(file, source).map(|_| ())
}

/// Runs a design file, and solves for its unknowns. A design with sizes runs for its base size. The
/// design it returns may still have errors that a check finds.
pub fn evaluate(file: &str, source: &str) -> Result<Design, Diagnostic> {
    evaluate_fully(file, source).design
}

/// What came of a design file.
#[derive(Debug)]
pub struct Evaluated {
    pub design: Result<Design, Diagnostic>,
    /// The lines that it printed, also before it failed.
    pub printed: Vec<String>,
    /// The block files of the project that it loaded, with their contents. The design depends on them,
    /// on its own source, and on nothing else.
    pub loaded: Vec<(PathBuf, String)>,
}

/// Like [`evaluate`], with what else is known of the run.
#[must_use]
pub fn evaluate_fully(file: &str, source: &str) -> Evaluated {
    evaluate_for(file, source, None, None)
}

/// Runs a design file for the other sizes of its table, by their places in it. `base` is what
/// [`evaluate`] returned.
///
/// Each size starts from the answer of its neighbor toward the base, so that all of them have the
/// same kind of answer. The sizes on the way to a wanted one are solved as well.
#[must_use]
pub fn evaluate_sizes(
    file: &str,
    source: &str,
    base: &Design,
    wanted: &[usize],
) -> Vec<(usize, Result<Design, Diagnostic>)> {
    let Some(table) = &base.sizes else {
        return Vec::new();
    };
    let (Some(first), Some(last)) = (wanted.iter().min(), wanted.iter().max()) else {
        return Vec::new();
    };
    let chain = |places: Vec<usize>| {
        let mut near = answer(base);
        let mut out = Vec::new();
        for place in places {
            let design = evaluate_for(file, source, Some(place), near.as_deref()).design;
            if let Ok(solved) = &design {
                near = answer(solved).or(near);
            }
            out.push((place, design));
        }
        out
    };
    let smaller: Vec<usize> = (*first..table.base).rev().collect();
    let larger: Vec<usize> = (table.base + 1..=*last).collect();
    let mut all = std::thread::scope(|scope| {
        let smaller = scope.spawn(|| chain(smaller));
        let mut all = chain(larger);
        all.extend(smaller.join().expect("a design that fails is an error"));
        all
    });
    all.retain(|(place, _)| wanted.contains(place));
    all.sort_by_key(|(place, _)| *place);
    all
}

/// The values of the unknowns, when they meet every condition.
fn answer(design: &Design) -> Option<Vec<f64>> {
    let is_met = design.solution.as_ref().is_some_and(|s| s.met);
    is_met.then(|| design.unknowns.iter().map(|u| u.value.value).collect())
}

/// Runs a design file for one size, and solves for its unknowns from a neighbor's answer.
fn evaluate_for(file: &str, source: &str, size: Option<usize>, near: Option<&[f64]>) -> Evaluated {
    let globals = globals();
    let loader = Loader::new(&globals, file);
    let printed = RefCell::new(Vec::new());
    let run = |trial| {
        let (design, lines) = run(file, source, &globals, &loader, size, trial);
        printed.replace(lines);
        design
    };
    let design = solve_file(file, near, &run);
    Evaluated {
        design,
        printed: printed.take(),
        loaded: loader.loaded.take(),
    }
}

/// Runs a design file, and again with trial values until its unknowns are solved.
fn solve_file(
    file: &str,
    near: Option<&[f64]>,
    run: &impl Fn(Option<Trial>) -> Result<Design, Diagnostic>,
) -> Result<Design, Diagnostic> {
    let first = run(None)?;
    let names: Vec<String> = first.unknowns.iter().map(|u| u.name.clone()).collect();
    let try_values = |values: &[f64]| {
        run(Some(
            names.iter().cloned().zip(values.iter().copied()).collect(),
        ))
    };
    let mut design = solve(&try_values, first, near)?;
    if design.name.is_empty() {
        let stem = Path::new(file).file_stem();
        design.name = stem.map_or_else(|| "design".into(), |s| s.to_string_lossy().into_owned());
    }
    Ok(design)
}

/// Runs a design file once. Returns the design, and the lines that the file printed.
fn run(
    file: &str,
    source: &str,
    globals: &Globals,
    loader: &Loader,
    size: Option<usize>,
    trial: Option<Trial>,
) -> (Result<Design, Diagnostic>, Vec<String>) {
    let ast = match parse(file, source) {
        Ok(ast) => ast,
        Err(error) => return (Err(error), Vec::new()),
    };
    let draft = Draft {
        trial,
        size,
        ..Draft::default()
    };
    let run = || {
        Module::with_temp_heap(|module| -> starlark::Result<()> {
            let mut evaluator = Evaluator::new(&module);
            limit(&mut evaluator)?;
            evaluator.set_print_handler(&draft);
            evaluator.set_loader(loader);
            evaluator.extra = Some(&draft);
            evaluator.eval_module(ast, globals).map(|_| ())
        })
    };
    // starlark panics when a string outgrows its length field. The half-built design is dropped
    // with the error, so no broken state is seen.
    let error = match catch_unwind(AssertUnwindSafe(run)) {
        Ok(Ok(())) => None,
        Ok(Err(e)) => {
            let error = diagnostic(Code::Evaluation, &e);
            Some(match table_hint(&draft.design.borrow(), &error.message) {
                Some(hint) if error.help.is_none() || hint.contains("no unit") => {
                    error.with_help(hint)
                }
                _ => error,
            })
        }
        Err(_) => {
            let message = "the design file made a value that is too large to hold";
            Some(Diagnostic::error(Code::Evaluation, message))
        }
    };
    let design = error.map_or_else(|| Ok(draft.design.into_inner()), Err);
    (design, draft.printed.into_inner())
}

/// What the size table has to do with an error. A wrong number fails where it is used, far from the
/// table.
fn table_hint(design: &Design, message: &str) -> Option<String> {
    let table = design.sizes.as_ref()?;
    let value = |c: &SizeColumn| c.values[table.current];
    let is_plain = |c: &&SizeColumn| value(c).unit == Unit::One && message.contains("plain number");
    if let Some(plain) = table.columns.iter().find(is_plain) {
        return Some(format!(
            "\"{}\" in sizes() has no unit. Write its list as [80, 88] * cm",
            plain.name
        ));
    }
    let list = table
        .columns
        .iter()
        .map(|c| format!("{} {}", c.name, value(c)));
    Some(format!(
        "this is size {}, with {}",
        table.names[table.current],
        list.collect::<Vec<_>>().join(", ")
    ))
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
    if found.message.contains("there already is a")
        && let Some(help) = repeated(&found.message, error)
    {
        found = found.with_help(help);
    }
    let span = error.span();
    let Some(inside) = span.filter(|at| at.filename().starts_with(LIBRARY)) else {
        return found.at(span.map(source_span));
    };
    // An author can change the call, and not the built-in block that it leads into.
    let calls = error.call_stack().frames.iter().rev();
    let mut calls = calls.filter_map(|frame| frame.location.as_ref());
    let own = calls.find(|at| !at.filename().starts_with(LIBRARY));
    found.message = format!("{} (in {inside})", found.message);
    found.at(own.or(span).map(source_span))
}

/// What to do about a name that is given twice. A function that names things can run again in a block.
fn repeated(message: &str, error: &starlark::Error) -> Option<String> {
    let frames = &error.call_stack().frames;
    // What a function calls lies in the file that it is written in. A shape takes its name from the
    // caller.
    let written_in = |inner: &Frame| {
        let at = inner.location.as_ref();
        at.map(|at| at.filename().to_owned())
    };
    let calls = frames.iter().zip(frames.iter().skip(1));
    let mut calls = calls.filter(|(f, inner)| {
        !matches!(f.name.as_str(), "block" | "None") && written_in(inner).as_deref() != Some(SHAPES)
    });
    let (twice, file) = calls
        .next()
        .map(|(f, inner)| (f.name.as_str(), written_in(inner)))
        .unzip();
    let is_builtin = file.flatten().is_some_and(|f| f.starts_with(LIBRARY));
    let twice = twice.map(|name| {
        format!("to use {name}() twice, give each a name of its own: block(\"left\", {name}, ...) and block(\"right\", {name}, ...)")
    });
    if is_builtin || !message.contains("a panel named") {
        return twice;
    }
    let one = "cut all pieces of one shape from one panel: piece(\"left\", shape) and piece(\"right\", shape). Another shape needs another name";
    Some(match twice {
        Some(twice) => format!("{one}. Or, {twice}"),
        None => one.to_owned(),
    })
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
    fn a_byte_order_mark_is_skipped() {
        evaluate("t.star", "\u{feff}width = 1 * cm\n").unwrap();
        let found = error("\u{feff}width = nothing\n");
        assert_eq!(found.source.unwrap().column, 9);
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
