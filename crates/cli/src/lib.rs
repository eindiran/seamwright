//! What the command line does with a checked design: draw it, print it, and report on it.

mod cover;
mod describe;
mod drawing;
mod film;
mod font;
mod lists;
mod machine;
mod merge;
mod nested;
mod pdf;
mod range;
mod report;
mod room;
mod scene;
mod sheet;
mod style;
mod svg;

pub use describe::instructions;
pub use drawing::{Drawing, Look};
pub use film::{Doubt, Film};
pub use lists::{cutting_list, fabric_list, shopping_list};
pub use machine::{built_in_machine, load_machine};
pub use pdf::{Paper, pdf};
pub use range::{Nest, SizeRange, Sized};
pub use report::Report;
pub use scene::scene;
pub use sheet::{picture, sheet};
pub use style::{built_in, built_in_names};
pub use svg::{png, svg};
