//! A range of sizes. A design file runs once for each, with that size's measurements.

use serde::{Deserialize, Serialize};

use crate::Quantity;

/// The sizes of a design, from the smallest to the largest, and what is measured for each.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SizeTable {
    pub names: Vec<String>,
    /// The size that is solved first. The others start from the answer of their neighbor.
    pub base: usize,
    /// The size that this design has.
    pub current: usize,
    pub columns: Vec<SizeColumn>,
}

/// One measurement in every size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SizeColumn {
    pub name: String,
    pub values: Vec<Quantity>,
}
