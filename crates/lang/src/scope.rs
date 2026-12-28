//! Names inside a block. What `block("left", ...)` makes is called `left_sleeve`, so that a design can
//! make the same block twice.

use seamwright_core::SourceSpan;
use starlark::collections::SmallMap;
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::tuple::UnpackTuple;

use crate::draft::Draft;
use crate::load::LIBRARY;
use crate::source_span;

pub(crate) fn draft<'a>(eval: &Evaluator<'_, 'a, '_>) -> &'a Draft {
    eval.extra
        .and_then(|extra| extra.downcast_ref::<Draft>())
        .expect("evaluate() sets the draft before it runs a file")
}

fn joined(scope: &[String], between: &str, name: &str) -> String {
    let parts = scope.iter().map(String::as_str).chain([name]);
    parts.collect::<Vec<_>>().join(between)
}

/// The name of something that other names and texts refer to, such as a piece or a seam.
pub(crate) fn named(eval: &Evaluator<'_, '_, '_>, name: &str) -> String {
    joined(&draft(eval).scope.borrow(), "_", name)
}

/// The name of something that is only read, such as a requirement or an input.
pub(crate) fn told(eval: &Evaluator<'_, '_, '_>, name: &str) -> String {
    joined(&draft(eval).scope.borrow(), " ", name)
}

/// A seam by the name that a block knows it by: its own one first, then one around it.
pub(crate) fn known_seam(eval: &Evaluator<'_, '_, '_>, name: &str) -> String {
    let draft = draft(eval);
    let (scope, design) = (draft.scope.borrow(), draft.design.borrow());
    let around = (0..=scope.len())
        .rev()
        .map(|n| joined(&scope[..n], "_", name));
    let mut known = around.filter(|full| design.seams.contains_key(full));
    known.next().unwrap_or_else(|| joined(&scope, "_", name))
}

/// The call that an author can change: the innermost one that is not in a built-in block.
pub(crate) fn own_line(eval: &Evaluator<'_, '_, '_>) -> Option<SourceSpan> {
    // The call that block() makes has no place of its own.
    let calls = (0..eval.call_stack_count()).filter_map(|n| eval.call_stack_nth_location(n));
    let mut own = calls.filter(|at| !at.filename().starts_with(LIBRARY));
    let top = || eval.call_stack_top_location();
    own.next().or_else(top).as_ref().map(source_span)
}

#[starlark_module]
pub(crate) fn functions(builder: &mut GlobalsBuilder) {
    /// Calls a function with a name that goes before the names of all that it makes. Returns what
    /// the function returns.
    fn block<'v>(
        #[starlark(require = pos)] name: &str,
        #[starlark(require = pos)] make: Value<'v>,
        #[starlark(args)] arguments: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] values: SmallMap<String, Value<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let is_plain = |c: char| c.is_alphanumeric() || c == '_';
        if name.is_empty() || !name.chars().all(is_plain) {
            return Err(starlark::Error::new_other(anyhow::anyhow!(
                "\"{name}\" cannot be the name of a block. Use letters, digits, and _"
            )));
        }
        let draft = draft(eval);
        let depth = draft.scope.borrow().len();
        draft.scope.borrow_mut().push(name.to_owned());
        let values: Vec<(&str, Value)> = values.iter().map(|(n, v)| (n.as_str(), *v)).collect();
        let made = eval.eval_function(make, &arguments.items, &values);
        draft.scope.borrow_mut().truncate(depth);
        made
    }
}
