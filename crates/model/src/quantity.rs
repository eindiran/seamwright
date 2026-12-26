//! Numbers with their units, and where each number came from.

use serde::{Deserialize, Serialize};

/// Where a number came from, so that a report can list what the user never confirmed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Origin {
    /// The user stated it.
    Given { source: String },
    /// Someone measured it, on a body, a sample, a photo with a scale, or a swatch.
    Measured { source: String },
    /// The author of the design file chose it.
    Assumed { reason: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Millimeter,
    Degree,
    GramPerSquareMeter,
    /// A plain number: a count, or a ratio where 0.04 is 4 percent.
    One,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Quantity {
    pub value: f64,
    pub unit: Unit,
}

impl Quantity {
    #[must_use]
    pub fn mm(value: f64) -> Self {
        Self {
            value,
            unit: Unit::Millimeter,
        }
    }
}

impl std::fmt::Display for Quantity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let unit = match self.unit {
            Unit::Millimeter => " mm",
            Unit::Degree => " deg",
            Unit::GramPerSquareMeter => " g/m2",
            Unit::One => "",
        };
        // Two decimals, without trailing zeros. Adding 0.0 turns -0 into 0.
        let rounded = (self.value * 100.0).round() / 100.0 + 0.0;
        write!(f, "{rounded}{unit}")
    }
}

/// A value together with its origin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sourced<T> {
    pub value: T,
    pub origin: Origin,
}
