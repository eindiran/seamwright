//! Conditions on the finished product, the numbers that are left to the solver, and how it ended.

use super::Units;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Millimeter,
    /// A length in millimeters like the others, which is told in inches.
    Inch,
    Degree,
    /// A plain number: a count, or a ratio where 0.04 is 4 percent.
    One,
}

#[derive(Debug, Clone, Copy, PartialEq)]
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

    /// The same quantity, with a length told in these units.
    #[must_use]
    pub fn told_in(self, units: Units) -> Self {
        let unit = match (self.unit, units) {
            (Unit::Millimeter | Unit::Inch, Units::Millimeters) => Unit::Millimeter,
            (Unit::Millimeter | Unit::Inch, Units::Inches) => Unit::Inch,
            (other, _) => other,
        };
        Self { unit, ..self }
    }
}

impl std::fmt::Display for Quantity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let unit = match self.unit {
            Unit::Millimeter => return f.write_str(&Units::Millimeters.tell_exact(self.value)),
            Unit::Inch => return f.write_str(&Units::Inches.tell_exact(self.value)),
            Unit::Degree => " deg",
            Unit::One => "",
        };
        // Two decimals, without trailing zeros. Adding 0.0 turns -0 into 0.
        let rounded = (self.value * 100.0).round() / 100.0 + 0.0;
        write!(f, "{rounded}{unit}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    Equals,
    AtLeast,
    AtMost,
}

/// A condition on a measured number, in the unit of `actual`.
#[derive(Debug, Clone, PartialEq)]
pub struct Requirement {
    pub name: String,
    pub actual: Quantity,
    pub relation: Relation,
    pub target: Quantity,
    /// The allowed miss.
    pub within: f64,
}

impl Requirement {
    /// See [`Quantity::told_in`].
    #[must_use]
    pub fn told_in(self, units: Units) -> Self {
        Self {
            actual: self.actual.told_in(units),
            target: self.target.told_in(units),
            ..self
        }
    }

    /// How far the actual number is on the wrong side of the target. Negative when it is too small.
    #[must_use]
    pub fn miss(&self) -> f64 {
        let excess = self.actual.value - self.target.value;
        match self.relation {
            Relation::Equals => excess,
            Relation::AtLeast => excess.min(0.0),
            Relation::AtMost => excess.max(0.0),
        }
    }

    #[must_use]
    pub fn is_met(&self) -> bool {
        self.miss().abs() <= self.within
    }
}

/// A number that the requirements and the seams decide.
#[derive(Debug, Clone, PartialEq)]
pub struct Unknown {
    pub name: String,
    pub value: Quantity,
    /// The author's guess, in the unit of `value`. So are the limits.
    pub start: f64,
    pub low: Option<f64>,
    pub high: Option<f64>,
}

/// An unknown that is held back by one of its limits.
#[derive(Debug, Clone, PartialEq)]
pub struct LimitHit {
    pub unknown: String,
    pub limit: Quantity,
    /// The value that would meet every condition, when there is one past the limit.
    pub wanted: Option<Quantity>,
}

/// How a solve ended. The design holds the best values found either way.
#[derive(Debug, Clone, Default, PartialEq)]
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
