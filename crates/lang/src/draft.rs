//! The design under construction, which the design functions add to.
#![expect(
    unsafe_code,
    reason = "starlark's ProvidesStaticType derive writes an unsafe impl, and nothing here adds one"
)]

use std::cell::RefCell;
use std::collections::BTreeMap;

use seamwright_core::Design;
use starlark::PrintHandler;
use starlark::any::ProvidesStaticType;

/// The sizes that a design comes in, and which one is solved first.
#[derive(Debug, Clone)]
pub(crate) struct Sizes {
    pub names: Vec<String>,
    pub base: usize,
}

#[derive(Default, ProvidesStaticType)]
pub(crate) struct Draft {
    pub design: RefCell<Design>,
    /// Names and values of the unknowns, while the solver is at work.
    pub trial: Option<Vec<(String, f64)>>,
    /// The size that the file runs for, by its place among the names. `None` is the base size.
    pub size: Option<usize>,
    pub sizes: RefCell<Option<Sizes>>,
    /// The fabric of each panel that has one, for panels that are made from it.
    pub fabrics: RefCell<BTreeMap<String, String>>,
    /// The names of the blocks that are being made, the outer one first. They go before the names of
    /// what is made in them.
    pub scope: RefCell<Vec<String>>,
    /// What the design file printed. The solver runs a file many times, and only the last run's
    /// lines are shown.
    pub printed: RefCell<Vec<String>>,
}

impl PrintHandler for Draft {
    fn println(&self, text: &str) -> starlark::Result<()> {
        self.printed.borrow_mut().push(text.to_owned());
        Ok(())
    }
}
