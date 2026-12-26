//! What the command line does with a checked design: draw it, print it, and report on it.

mod cover;
mod describe;
mod drawing;
mod font;
mod pdf;
mod report;
mod room;
mod sheet;
mod style;
mod svg;

pub use describe::{cutting_list, instructions, shopping_list};
pub use drawing::{Drawing, Look};
pub use pdf::{Paper, pdf};
pub use report::Report;
pub use sheet::{picture, sheet};
pub use style::{built_in, built_in_names};
pub use svg::{png, svg};
