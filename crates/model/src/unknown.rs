//! Numbers that the solver finds, and what it can say about them.

use serde::{Deserialize, Serialize};

use crate::Quantity;

/// A number that the requirements and the seams decide.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Unknown {
    pub name: String,
    pub value: Quantity,
    /// The author's guess, in the unit of `value`. So are the limits.
    pub start: f64,
    pub low: Option<f64>,
    pub high: Option<f64>,
}

/// An unknown that is held back by one of its limits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LimitHit {
    pub unknown: String,
    pub limit: Quantity,
    /// The value that would meet every condition, when there is one past the limit.
    pub wanted: Option<Quantity>,
}

/// How a solve ended. The design holds the best values found either way.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Solution {
    /// True when every condition that depends on an unknown is met.
    pub met: bool,
    /// Unknowns that could have other values without breaking a condition.
    pub undetermined: Vec<String>,
    pub limits: Vec<LimitHit>,
    /// A smallest set of conditions that contradict each other. A single name is a condition that
    /// nothing can meet.
    pub conflict: Vec<String>,
    /// Conditions of which any one can be left out to meet the rest, when no smaller set of them
    /// is to blame.
    pub any_of: Vec<String>,
    /// Why some values could not be tried, for a solve that did not meet its conditions.
    pub trouble: Option<String>,
}
