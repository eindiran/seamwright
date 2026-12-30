//! Reads design files. A design file is Starlark: Python syntax, with no network access, and no file
//! access but for `load()` from its own folder. Evaluation stops at fixed limits on work, memory, and call depth.
//!
//! The limits catch a runaway design. They are not a sandbox for hostile code: starlark checks
//! them only from time to time, so a string that doubles in a loop can still take gigabytes.

mod args;
mod bends;
mod closures;
mod conditions;
mod draft;
mod lay;
mod load;
mod loose;
mod math;
mod number;
mod outline;
mod panels;
mod places;
mod reshape;
mod rims;
mod scope;
mod seams;
mod smocking;
mod steps;
mod trims;
mod value;

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use seamwright_core::{Code, Design, Diagnostic, SourceSpan, Units, solve};
use starlark::environment::{Globals, GlobalsBuilder, LibraryExtension, Module};
use starlark::errors::Frame;
use starlark::eval::Evaluator;
use starlark::syntax::{AstModule, Dialect};

use crate::draft::{Draft, Sizes};
use crate::load::{LIBRARY, Loader, SHAPES};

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
        .with(math::functions)
        .with(panels::functions)
        .with(outline::functions)
        .with(reshape::functions)
        .with(places::functions)
        .with(rims::functions)
        .with(seams::functions)
        .with(trims::functions)
        .with(closures::functions)
        .with(steps::functions)
        .with(conditions::functions)
        .with(scope::functions)
        .build()
}

/// Reads the syntax of a file. Some editors put a byte order mark at its start, which is no part of it.
fn syntax(file: &str, source: &str) -> starlark::Result<AstModule> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    AstModule::parse(file, source.to_owned(), &dialect())
}

/// Inches for a file that gives more lengths in them than in centimeters and meters. Millimeters do not count: the
/// thickness of a fabric is given in them everywhere.
fn units(source: &str) -> Units {
    let mut counts = [0_usize; 2];
    for line in source.lines() {
        // What stands in a text, or in a comment, is no unit.
        let mut code = String::new();
        for part in line.split(['"', '\'']).step_by(2) {
            let (before, is_comment) = part
                .split_once('#')
                .map_or((part, false), |(b, _)| (b, true));
            code.push_str(before);
            if is_comment {
                break;
            }
        }
        for after in code.split('*').skip(1) {
            let after = after.trim_start();
            let end = after.find(|c: char| !c.is_alphanumeric() && c != '_');
            match &after[..end.unwrap_or(after.len())] {
                "inch" => counts[0] += 1,
                "cm" | "m" => counts[1] += 1,
                _ => {}
            }
        }
    }
    if counts[0] > counts[1] {
        Units::Inches
    } else {
        Units::Millimeters
    }
}

/// What a design file comes to in one of its sizes.
#[derive(Debug)]
pub struct Run {
    /// `None` for a design in one size, and for a file that fails as a whole.
    pub size: Option<String>,
    /// The checks are not run yet.
    pub design: Result<Design, Diagnostic>,
    /// The lines that it printed, also before it failed.
    pub printed: Vec<String>,
}

/// Runs a design file for each of its sizes, and solves for its unknowns. `file` is the name that a
/// diagnostic reports, and the folder that `load()` reads from. There is at least one run.
#[must_use]
pub fn compile(file: &str, source: &str) -> Vec<Run> {
    let globals = globals();
    let program = Program {
        file,
        source,
        globals: &globals,
        loader: Loader::new(&globals, file),
        printed: RefCell::default(),
        sizes: RefCell::default(),
    };
    let run = |size: Option<usize>, near: Option<&[f64]>| Run {
        size: None,
        design: program.solve(size, near),
        printed: program.printed.take(),
    };
    let first = run(None, None);
    let sizes = program.sizes.take();
    let (Ok(design), Some(Sizes { names, base })) = (&first.design, sizes) else {
        return vec![first];
    };
    // From the base outward, each from its neighbor's answer, so that all have one kind of answer.
    let start = answer(design);
    let outward = |places: &mut dyn Iterator<Item = usize>| -> Vec<Run> {
        let mut near = start.clone();
        let next = |place: usize| {
            let run = run(Some(place), near.as_deref());
            let found = run.design.as_ref().ok().and_then(answer);
            near = found.or(near.take());
            run
        };
        places.map(next).collect()
    };
    let mut runs = outward(&mut (0..base).rev());
    runs.reverse();
    runs.push(first);
    runs.extend(outward(&mut (base + 1..names.len())));
    for (run, name) in runs.iter_mut().zip(names) {
        run.size = Some(name);
    }
    runs
}

/// The values of the unknowns, when they meet every condition.
fn answer(design: &Design) -> Option<Vec<f64>> {
    let is_met = design.solution.as_ref().is_some_and(|s| s.met);
    is_met.then(|| design.unknowns.iter().map(|u| u.value.value).collect())
}

/// A design file with what it needs to run.
struct Program<'a> {
    file: &'a str,
    source: &'a str,
    globals: &'a Globals,
    loader: Loader<'a>,
    printed: RefCell<Vec<String>>,
    sizes: RefCell<Option<Sizes>>,
}

impl Program<'_> {
    /// Runs the file, and again with trial values until its unknowns are solved.
    fn solve(&self, size: Option<usize>, near: Option<&[f64]>) -> Result<Design, Diagnostic> {
        let first = self.run(size, None)?;
        let names: Vec<String> = first.unknowns.iter().map(|u| u.name.clone()).collect();
        let try_values = |values: &[f64]| {
            let trial = names.iter().cloned().zip(values.iter().copied());
            self.run(size, Some(trial.collect()))
        };
        let mut design = solve(&try_values, first, near)?;
        if design.name.is_empty() {
            let stem = Path::new(self.file).file_stem();
            design.name =
                stem.map_or_else(|| "design".into(), |s| s.to_string_lossy().into_owned());
        }
        Ok(design)
    }

    /// Runs the file once.
    fn run(&self, size: Option<usize>, trial: Option<Trial>) -> Result<Design, Diagnostic> {
        let ast = syntax(self.file, self.source).map_err(|e| diagnostic(Code::Syntax, &e))?;
        let mut design = Design::default();
        design.units = units(self.source);
        let draft = Draft {
            design: design.into(),
            trial,
            size,
            ..Draft::default()
        };
        let run = || {
            Module::with_temp_heap(|module| -> starlark::Result<()> {
                let mut evaluator = Evaluator::new(&module);
                limit(&mut evaluator)?;
                evaluator.set_print_handler(&draft);
                evaluator.set_loader(&self.loader);
                evaluator.extra = Some(&draft);
                evaluator.eval_module(ast, self.globals).map(|_| ())
            })
        };
        // starlark panics when a string outgrows its length field. The half-built design is dropped
        // with the error, so no broken state is seen.
        let result = catch_unwind(AssertUnwindSafe(run));
        self.printed.replace(draft.printed.take());
        self.sizes.replace(draft.sizes.take());
        match result {
            Ok(Ok(())) => {
                let mut design = draft.design.into_inner();
                loose::leave_raw(&mut design);
                Ok(design)
            }
            Ok(Err(error)) => Err(diagnostic(Code::Evaluation, &error)),
            Err(_) => {
                let message = "the design file made a value that is too large to hold";
                Err(Diagnostic::error(Code::Evaluation, message))
            }
        }
    }
}

fn diagnostic(code: Code, error: &starlark::Error) -> Diagnostic {
    // With every cause, such as the seam that a wrong opening is in.
    let message = format!("{:#}", error.without_diagnostic());
    let is_bare_number = message.contains("not supported for types")
        && message.contains("quantity")
        && ["`int`", "`float`"].iter().any(|t| message.contains(t));
    let missing = ["thickness", "usable_width", "stretch"];
    let missing = missing
        .iter()
        .find(|name| message.contains(&format!("has no attribute `{name}`")));
    let mut found = Diagnostic::error(code, message);
    if is_bare_number {
        found = found.with_help("give the plain number a unit, such as 18 * cm");
    }
    if let Some(name) = missing {
        found = found.with_help(format!("give the material its {name}"));
    }
    if found.message.contains("there already is a") {
        let help = repeated(&found.message, error).unwrap_or_else(|| {
            "give one of the two another name. What a function names, such as flap(), gets a name of its own in a block: block(\"left\", flap, ...)".to_owned()
        });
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
        let run = compile("bag.star", source).remove(0);
        run.design.expect_err("the design is wrong")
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
        assert!(
            compile("t.star", "\u{feff}width = 1 * cm\n")[0]
                .design
                .is_ok()
        );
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
expect(hypot(3 * mm, 4 * mm) == 5 * mm)
expect(1 * mm != 1)
expect(30 * cm // (4 * cm) == 7 and 30 * cm % (4 * cm) == 2 * cm)
expect(3 * inch // (1 * inch) == 3 and 3 * inch % (1 * inch) == 0 * mm)
expect([i for i in range(20 * cm // (10 * cm))] == [0, 1])
expect(abs(-3 * cm) == 3 * cm and abs(-2) == 2 and abs(-0.5) == 0.5)
";
        let run = compile("t.star", source).remove(0);
        assert_eq!(run.design.err(), None);
    }

    #[test]
    fn slips_with_numbers_and_edges_are_explained() {
        let start = "load(\"@blocks/shapes.star\", \"rectangle\")\nfelt = material(\"felt\", construction = \"nonwoven\")\na = piece(\"a\", rectangle(\"r\", felt, 20 * cm, 10 * cm))\n";
        for (line, says, help) in [
            (
                "1 - 2 * cm",
                "not supported",
                Some("give the plain number a unit"),
            ),
            ("30 * cm // 4", "a length and a plain number", None),
            ("-30 * cm // (4 * cm)", "cannot be counted out", None),
            (
                "felt.thickness",
                "no attribute",
                Some("give the material its thickness"),
            ),
            ("a.top.part(0.5, 1.2)", "from 0.5 to 1.2", None),
            ("a.top.part(0.8, 0.2).length", "from 0.8 to 0.2", None),
            ("layer(a.top, ease = -5)", "a share of the length", None),
            (
                "seam(\"s\", layer(a.top, ease = 5 * pct), a.bottom, allowance = 1 * cm)",
                "give the ease to them",
                None,
            ),
            (
                "strap(\"s\", fabric = material(\"w\", construction = \"woven\"), width = 1 * cm, length = 9 * cm, fold = \"none\")",
                "do not hold as they are cut",
                None,
            ),
            (
                "strap(\"s\", fabric = felt, width = 1 * cm, length = 9 * cm, fold = \"none\", ends = \"closed\")",
                "no ends to close",
                None,
            ),
        ] {
            let found = error(&format!("{start}x = {line}\n"));
            assert!(found.message.contains(says), "{line}: {}", found.message);
            let told = found.help.as_deref().unwrap_or_default();
            assert!(!told.contains("did you mean"), "{line}: {told}");
            assert_eq!(help.is_none(), told.is_empty(), "{line}: {told}");
            assert!(told.contains(help.unwrap_or_default()), "{line}: {told}");
        }
    }

    /// The start of an unknown can give a part outside of its edge, when its solved value does not.
    #[test]
    fn a_part_is_judged_by_the_solved_value() {
        let source = |start: f64, end: &str| {
            format!(
                "load(\"@blocks/shapes.star\", \"rectangle\")\nfelt = material(\"felt\", construction = \"nonwoven\")\na = piece(\"a\", rectangle(\"r\", felt, 20 * cm, 10 * cm))\nx = free(\"x\", start = {start})\nrequire(\"part\", a.top.part(0, x).length, equals = 12 * cm)\nfixed = a.top.part(0.5, {end})\n"
            )
        };
        let mistakes = |source: &str| {
            let run = compile("t.star", source).remove(0);
            run.design.expect("a design").mistakes
        };
        assert_eq!(mistakes(&source(1.3, "0.9")), []);
        let found = mistakes(&source(0.5, "1.2"));
        assert!(found[0].message.contains("from 0.5 to 1.2"), "{found:?}");
        assert_eq!(found[0].source.as_ref().map(|at| at.line), Some(6));
    }

    #[test]
    fn a_file_mostly_in_inches_is_told_in_inches() {
        for (source, is_it) in [
            ("a = 3 * inch\nb = 0.25 * mm\n", true),
            ("a = [3, 4] * inch + 1*inch\nb = 140 * cm\n", true),
            ("a = 3 * inch\nb = 4 * cm\n", false),
            ("a = 3 * mm\n", false),
            (
                "a = 3 * cm  # 4 * inch, 5 * inch\nprint(\"6 * inch # 7 * inch\", 1 * m)\n",
                false,
            ),
            ("color = \"#fff\"; a = 4 * inch\n", true),
        ] {
            let units = units(source);
            assert_eq!(units == Units::Inches, is_it, "{source}");
        }
        let source = "require(\"wide\", 88.9 * mm, equals = 3.5 * inch)\n";
        let design = compile("t.star", source).remove(0).design.unwrap();
        assert_eq!(design.requirements[0].actual.to_string(), "3 1/2 in");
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
