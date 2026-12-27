//! The design under construction, which the design functions add to.
#![expect(
    unsafe_code,
    reason = "starlark's ProvidesStaticType derive writes an unsafe impl, and nothing here adds one"
)]

use std::cell::RefCell;

use seamwright_model::Design;
use starlark::PrintHandler;
use starlark::any::ProvidesStaticType;

#[derive(Default, ProvidesStaticType)]
pub(crate) struct Draft {
    pub design: RefCell<Design>,
    /// Names and values of the unknowns, while the solver is at work.
    pub trial: Option<Vec<(String, f64)>>,
    /// The place in the size table that the file runs for. `None` is the base size.
    pub size: Option<usize>,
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
