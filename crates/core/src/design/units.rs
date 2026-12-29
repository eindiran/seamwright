//! What the lengths of a design are told in. All lengths are millimeters, and only the texts differ.

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Units {
    #[default]
    Millimeters,
    Inches,
}

impl Units {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Millimeters => "mm",
            Self::Inches => "in",
        }
    }

    /// A number for a length that is measured with a tape: whole millimeters, or sixteenths of an inch.
    #[must_use]
    pub fn about(self, mm: f64) -> String {
        match self {
            Self::Millimeters => format!("{mm:.0}"),
            Self::Inches => sixteenths(mm / 25.4),
        }
    }

    /// A number for a length to a hundredth. A fraction of an inch is written as one.
    #[must_use]
    pub fn exact(self, mm: f64) -> String {
        /// In inches.
        const SAME: f64 = 0.002;
        // Adding 0.0 turns -0 into 0.
        let rounded = |value: f64| ((value * 100.0).round() / 100.0 + 0.0).to_string();
        let inches = mm / 25.4;
        match self {
            Self::Millimeters => rounded(mm),
            Self::Inches if ((inches * 16.0).round() / 16.0 - inches).abs() < SAME => {
                sixteenths(inches)
            }
            Self::Inches => rounded(inches),
        }
    }

    /// See [`Self::about`], with the unit.
    #[must_use]
    pub fn tell(self, mm: f64) -> String {
        format!("{} {}", self.about(mm), self.name())
    }

    /// See [`Self::exact`], with the unit.
    #[must_use]
    pub fn tell_exact(self, mm: f64) -> String {
        format!("{} {}", self.exact(mm), self.name())
    }
}

/// 3.5 is "3 1/2".
fn sixteenths(inches: f64) -> String {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a length in sixteenths is far from the limits"
    )]
    let all = (inches.abs() * 16.0).round() as i64;
    let sign = if inches < 0.0 && all > 0 { "-" } else { "" };
    let (whole, mut part, mut of) = (all / 16, all % 16, 16);
    while part > 0 && part % 2 == 0 {
        (part, of) = (part / 2, of / 2);
    }
    match (whole, part) {
        (whole, 0) => format!("{sign}{whole}"),
        (0, part) => format!("{sign}{part}/{of}"),
        (whole, part) => format!("{sign}{whole} {part}/{of}"),
    }
}

#[cfg(test)]
mod tests {
    use super::Units::{Inches, Millimeters};

    #[test]
    fn an_inch_is_told_in_fractions() {
        let told = |mm: f64| (Inches.about(mm), Inches.exact(mm));
        let both = |text: &str| (text.to_owned(), text.to_owned());
        assert_eq!(told(88.9), both("3 1/2"));
        assert_eq!(told(6.35), both("1/4"));
        assert_eq!(told(1219.2), both("48"));
        assert_eq!(told(0.0), both("0"));
        assert_eq!(told(-12.7), both("-1/2"));
        assert_eq!(told(173.68), ("6 13/16".to_owned(), "6.84".to_owned()));
        assert_eq!(Millimeters.tell(173.68), "174 mm");
        assert_eq!(Millimeters.tell_exact(173.684), "173.68 mm");
    }
}
