//! Units, and arithmetic on numbers with units.

use anyhow::bail;
use starlark::environment::GlobalsBuilder;
use starlark::starlark_module;
use starlark::values::list_or_tuple::UnpackListOrTuple;
use starlark::values::{Heap, Value};

use crate::args::{one_or_many, wrong};
use crate::number::{Dimension, Number};
use crate::value::{Item, ItemValue};

fn sin_cos_input(angle: Value<'_>) -> anyhow::Result<f64> {
    Ok(Number::expect(angle, Dimension::ANGLE, "the argument")?.to_radians())
}

#[starlark_module]
pub(crate) fn functions(builder: &mut GlobalsBuilder) {
    const mm: Number = Number::new(1.0, Dimension::LENGTH);
    const cm: Number = Number::new(10.0, Dimension::LENGTH);
    const m: Number = Number::new(1000.0, Dimension::LENGTH);
    const inch: Number = Number::new(25.4, Dimension::LENGTH);
    const deg: Number = Number::new(1.0, Dimension::ANGLE);
    const pct: f64 = 0.01;
    const pi: f64 = std::f64::consts::PI;

    /// The combined length of edges.
    fn total_length<'v>(edges: Value<'v>) -> anyhow::Result<Number> {
        let mut total = 0.0;
        for value in one_or_many(edges) {
            match ItemValue::of(value).as_deref() {
                Some(Item::Edge(edge)) => total += edge.length_mm(),
                Some(Item::Rim(rim)) => {
                    total += rim.iter().map(|one| one.edge.length_mm()).sum::<f64>();
                }
                _ => return Err(wrong(value, "an edge")),
            }
        }
        Ok(Number::new(total, Dimension::LENGTH))
    }

    fn sum<'v>(numbers: UnpackListOrTuple<Value<'v>>, heap: Heap<'v>) -> anyhow::Result<Value<'v>> {
        let mut numbers = numbers.items.into_iter().map(Number::read);
        let Some(first) = numbers.next() else {
            return Ok(heap.alloc(0));
        };
        let mut total = first?;
        for number in numbers {
            let number = number?;
            if number.dimension != total.dimension {
                bail!("sum() needs numbers with one unit, but got {total} and {number}");
            }
            total.value += number.value;
        }
        Ok(total.alloc(heap))
    }

    fn abs<'v>(value: Value<'v>, heap: Heap<'v>) -> anyhow::Result<Value<'v>> {
        if let Some(count) = value.unpack_i32() {
            return Ok(heap.alloc(count.abs()));
        }
        let number = Number::read(value)?;
        Ok(Number::new(number.value.abs(), number.dimension).alloc(heap))
    }

    fn sqrt<'v>(value: Value<'v>, heap: Heap<'v>) -> anyhow::Result<Value<'v>> {
        let number = Number::read(value)?;
        let Dimension(length, angle) = number.dimension;
        if number.value < 0.0 || length % 2 != 0 || angle % 2 != 0 {
            bail!("sqrt() needs a plain number or an area that is not negative, but got {number}");
        }
        let dimension = Dimension(length / 2, angle / 2);
        Ok(Number::new(number.value.sqrt(), dimension).alloc(heap))
    }

    fn hypot<'v>(a: Value<'v>, b: Value<'v>, heap: Heap<'v>) -> anyhow::Result<Value<'v>> {
        let first = Number::read(a)?;
        let second = Number::expect(b, first.dimension, "the second number")?;
        Ok(Number::new(first.value.hypot(second), first.dimension).alloc(heap))
    }

    fn sin<'v>(angle: Value<'v>) -> anyhow::Result<f64> {
        Ok(sin_cos_input(angle)?.sin())
    }

    fn cos<'v>(angle: Value<'v>) -> anyhow::Result<f64> {
        Ok(sin_cos_input(angle)?.cos())
    }

    fn tan<'v>(angle: Value<'v>) -> anyhow::Result<f64> {
        Ok(sin_cos_input(angle)?.tan())
    }

    /// The angle of the direction (x, y), as an angle quantity.
    fn atan2<'v>(y: Value<'v>, x: Value<'v>) -> anyhow::Result<Number> {
        let rise = Number::read(y)?;
        let run = Number::expect(x, rise.dimension, "x")?;
        Ok(Number::new(
            rise.value.atan2(run).to_degrees(),
            Dimension::ANGLE,
        ))
    }
}
