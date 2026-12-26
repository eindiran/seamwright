//! What the command line does with a checked design: draw it, print it, and report on it.

mod describe;
mod drawing;
mod pdf;
mod report;
mod svg;

pub use describe::{cutting_list, instructions};
pub use drawing::{Drawing, sheet};
pub use pdf::{Paper, pdf};
pub use report::Report;
pub use svg::{png, svg};
