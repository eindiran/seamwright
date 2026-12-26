//! The design under construction, which the design functions add to.
#![expect(
    unsafe_code,
    reason = "starlark's ProvidesStaticType derive writes an unsafe impl, and nothing here adds one"
)]

use std::cell::RefCell;

use seamwright_model::Design;
use starlark::any::ProvidesStaticType;

#[derive(Default, ProvidesStaticType)]
pub(crate) struct Draft(pub RefCell<Design>);
