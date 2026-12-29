//! Numbers with a dimension, as design files see them.
#![expect(
    unsafe_code,
    reason = "starlark's ProvidesStaticType derive writes an unsafe impl, and nothing here adds one"
)]

use std::cmp::Ordering;
use std::fmt;

use allocative::Allocative;
use anyhow::{anyhow, bail};
use seamwright_core::{Quantity, Unit};
use starlark::any::ProvidesStaticType;
use starlark::starlark_simple_value;
use starlark::values::float::StarlarkFloat;
use starlark::values::list_or_tuple::UnpackListOrTuple;
use starlark::values::{
    Heap, NoSerialize, StarlarkValue, UnpackValue, Value, ValueLike, starlark_value,
};

/// Powers of length and angle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Allocative)]
pub(crate) struct Dimension(pub i8, pub i8);

impl Dimension {
    pub const NONE: Self = Self(0, 0);
    pub const LENGTH: Self = Self(1, 0);
    pub const ANGLE: Self = Self(0, 1);

    fn name(self) -> &'static str {
        match self {
            Self::NONE => "a plain number",
            Self::LENGTH => "a length",
            Self::ANGLE => "an angle",
            Self(2, 0) => "an area",
            _ => "a mixed quantity",
        }
    }
}

/// A number in millimeters and degrees, with its dimension. A number without a
/// dimension is a Starlark int or float instead.
#[derive(Debug, Clone, Copy, ProvidesStaticType, NoSerialize, Allocative)]
pub(crate) struct Number {
    pub value: f64,
    pub dimension: Dimension,
}
starlark_simple_value!(Number);

impl Number {
    pub const fn new(value: f64, dimension: Dimension) -> Self {
        Self { value, dimension }
    }

    /// Reads a quantity, an int, or a float.
    pub fn read(value: Value<'_>) -> anyhow::Result<Self> {
        if let Some(number) = value.downcast_ref::<Self>() {
            return Ok(*number);
        }
        let plain = value
            .unpack_i32()
            .map(f64::from)
            .or_else(|| value.downcast_ref::<StarlarkFloat>().map(|f| f.0))
            .ok_or_else(|| anyhow!("expected a number, but got {} ({value})", value.get_type()))?;
        Ok(Self::new(plain, Dimension::NONE))
    }

    /// Reads a number of the given dimension. `what` names it in the error.
    pub fn expect(value: Value<'_>, dimension: Dimension, what: &str) -> anyhow::Result<f64> {
        let number = Self::read(value)?;
        if number.dimension != dimension {
            let hint = match dimension {
                Dimension::LENGTH if number.dimension == Dimension::NONE => {
                    ": give it a unit, such as 10 * mm"
                }
                _ => "",
            };
            bail!(
                "{what} has to be {}, but got {}{hint}",
                dimension.name(),
                number.dimension.name()
            );
        }
        if !number.value.is_finite() {
            bail!("{what} is not a finite number");
        }
        Ok(number.value)
    }

    pub fn to_quantity(self) -> anyhow::Result<Quantity> {
        let (value, unit) = match self.dimension {
            Dimension::NONE => (self.value, Unit::One),
            Dimension::LENGTH => (self.value, Unit::Millimeter),
            Dimension::ANGLE => (self.value, Unit::Degree),
            other => bail!("{} cannot be used here", other.name()),
        };
        Ok(Quantity { value, unit })
    }

    pub fn alloc(self, heap: Heap<'_>) -> Value<'_> {
        if self.dimension == Dimension::NONE {
            heap.alloc(self.value)
        } else {
            heap.alloc(self)
        }
    }

    fn sum(self, other: Self, sign: f64) -> anyhow::Result<Self> {
        if self.dimension != other.dimension {
            let hint = if [self.dimension, other.dimension].contains(&Dimension::NONE) {
                ": give the plain number a unit, such as 10 * mm"
            } else {
                ""
            };
            bail!(
                "cannot combine {} and {}{hint}",
                self.dimension.name(),
                other.dimension.name()
            );
        }
        Ok(Self::new(self.value + sign * other.value, self.dimension))
    }

    fn product(self, other: Self, power: i8) -> anyhow::Result<Self> {
        if power < 0 && other.value == 0.0 {
            bail!("division by zero");
        }
        let (Dimension(l0, a0), Dimension(l1, a1)) = (self.dimension, other.dimension);
        let dimension = Dimension(l0 + power * l1, a0 + power * a1);
        let factor = if power < 0 {
            1.0 / other.value
        } else {
            other.value
        };
        Ok(Self::new(self.value * factor, dimension))
    }

    /// How many times `other` fits into this.
    fn fits(self, other: Self) -> anyhow::Result<i32> {
        /// 3 inches hold 3 times 1 inch, and a little less when calculated.
        const ROUNDING: f64 = 1e-9;
        if self.dimension != other.dimension {
            bail!(
                "// and % need two numbers of one kind, but got {} and {}: divide with /",
                self.dimension.name(),
                other.dimension.name()
            );
        }
        let times = self.product(other, -1)?.value;
        let count = (times + ROUNDING).floor();
        if !(0.0..=f64::from(i32::MAX)).contains(&count) {
            bail!("{self} cannot be counted out in parts of {other}");
        }
        #[expect(clippy::cast_possible_truncation, reason = "it is in the range")]
        Ok(count as i32)
    }
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.to_quantity() {
            Ok(quantity) => write!(f, "{quantity}"),
            Err(_) => write!(f, "{} ({})", self.value, self.dimension.name()),
        }
    }
}

pub(crate) fn error(error: anyhow::Error) -> starlark::Error {
    starlark::Error::new_other(error)
}

#[starlark_value(type = "quantity")]
impl<'v> StarlarkValue<'v> for Number {
    fn plus(&self, heap: Heap<'v>) -> starlark::Result<Value<'v>> {
        Ok(heap.alloc(*self))
    }

    fn minus(&self, heap: Heap<'v>) -> starlark::Result<Value<'v>> {
        Ok(heap.alloc(Self::new(-self.value, self.dimension)))
    }

    fn add(&self, other: Value<'v>, heap: Heap<'v>) -> Option<starlark::Result<Value<'v>>> {
        let sum = Self::read(other).and_then(|other| self.sum(other, 1.0));
        Some(sum.map(|n| n.alloc(heap)).map_err(error))
    }

    fn radd(&self, other: Value<'v>, heap: Heap<'v>) -> Option<starlark::Result<Value<'v>>> {
        self.add(other, heap)
    }

    fn sub(&self, other: Value<'v>, heap: Heap<'v>) -> starlark::Result<Value<'v>> {
        let difference = Self::read(other).and_then(|other| self.sum(other, -1.0));
        difference.map(|n| n.alloc(heap)).map_err(error)
    }

    fn mul(&self, other: Value<'v>, heap: Heap<'v>) -> Option<starlark::Result<Value<'v>>> {
        let product = Self::read(other).and_then(|other| self.product(other, 1));
        Some(product.map(|n| n.alloc(heap)).map_err(error))
    }

    /// `[80, 88, 96] * cm` gives every number of the list the unit.
    fn rmul(&self, other: Value<'v>, heap: Heap<'v>) -> Option<starlark::Result<Value<'v>>> {
        let Ok(Some(list)) = UnpackListOrTuple::<Value>::unpack_value(other) else {
            return self.mul(other, heap);
        };
        let product = |v: Value<'v>| Ok(Self::read(v)?.product(*self, 1)?.alloc(heap));
        let all: anyhow::Result<Vec<Value>> = list.items.into_iter().map(product).collect();
        Some(all.map(|all| heap.alloc(all)).map_err(error))
    }

    fn div(&self, other: Value<'v>, heap: Heap<'v>) -> starlark::Result<Value<'v>> {
        let quotient = Self::read(other).and_then(|other| self.product(other, -1));
        quotient.map(|n| n.alloc(heap)).map_err(error)
    }

    /// How often the other quantity fits into this one, as a whole number.
    fn floor_div(&self, other: Value<'v>, heap: Heap<'v>) -> starlark::Result<Value<'v>> {
        let count = Self::read(other).and_then(|other| self.fits(other));
        count.map(|count| heap.alloc(count)).map_err(error)
    }

    /// What is left then.
    fn percent(&self, other: Value<'v>, heap: Heap<'v>) -> starlark::Result<Value<'v>> {
        let rest = Self::read(other).and_then(|other| {
            let taken = f64::from(self.fits(other)?) * other.value;
            Ok(Self::new((self.value - taken).max(0.0), self.dimension))
        });
        rest.map(|rest| rest.alloc(heap)).map_err(error)
    }

    #[expect(
        clippy::float_cmp,
        reason = "`==` in a design file means the same number"
    )]
    fn equals(&self, other: Value<'v>) -> starlark::Result<bool> {
        Ok(Self::read(other).is_ok_and(|o| o.dimension == self.dimension && o.value == self.value))
    }

    fn compare(&self, other: Value<'v>) -> starlark::Result<Ordering> {
        let difference = Self::read(other).and_then(|other| self.sum(other, -1.0));
        difference.map(|d| d.value.total_cmp(&0.0)).map_err(error)
    }
}
