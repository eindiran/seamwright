//! Size tables: `sizes()`, and `grade()` for measurements that grow by steps.

use anyhow::{Context, bail};
use seamwright_model::{Origin, Quantity, SizeColumn, SizeTable, Sourced};
use starlark::collections::SmallMap;
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::list_or_tuple::UnpackListOrTuple;
use starlark::values::{UnpackValue, Value};

use crate::api::{edit, insert, one_or_many, origin, wrong};
use crate::draft::Draft;
use crate::item::{Item, ItemValue};
use crate::number::Number;

/// What `sizes()` returns has the name of its size beside the measurements.
const NAME: &str = "name";

/// One measurement in every size, with its own origin when it has one.
fn column(
    value: Value<'_>,
    count: usize,
    base: usize,
) -> anyhow::Result<(Vec<Number>, Option<Origin>)> {
    let item = ItemValue::of(value);
    let (numbers, origin) = match item.as_deref() {
        Some(Item::Sourced { values, origin }) => (values.clone(), Some(origin.clone())),
        Some(Item::Grade {
            at_base,
            by,
            origin,
        }) => {
            let steps = match &by[..] {
                [step] => vec![*step; count - 1],
                steps if steps.len() == count - 1 => steps.to_vec(),
                steps => bail!(
                    "grade() has {} steps, but there are {} from the first of {count} sizes to the last",
                    steps.len(),
                    count - 1
                ),
            };
            let at = |i: usize| {
                let (low, high) = (i.min(base), i.max(base));
                let way: f64 = steps[low..high].iter().map(|s| s.value).sum();
                let sign = if i < base { -1.0 } else { 1.0 };
                Number::new(at_base.value + sign * way, at_base.dimension)
            };
            ((0..count).map(at).collect(), origin.clone())
        }
        _ => {
            let list = UnpackListOrTuple::<Value>::unpack_value(value)
                .ok()
                .flatten();
            let Some(list) = list else {
                return Err(wrong(
                    value,
                    "a list with one number for each size, or grade()",
                ));
            };
            let numbers: anyhow::Result<Vec<Number>> =
                list.items.into_iter().map(Number::read).collect();
            (numbers?, None)
        }
    };
    if numbers.len() != count {
        bail!("there are {} values for {count} sizes", numbers.len());
    }
    if let Some(other) = numbers.iter().find(|n| n.dimension != numbers[0].dimension) {
        bail!("{} and {other} have different units", numbers[0]);
    }
    Ok((numbers, origin))
}

/// A size is written as a text or a whole number.
fn size_name(value: Value<'_>) -> anyhow::Result<String> {
    let name = match (value.unpack_str(), value.unpack_i32()) {
        (Some(text), _) => text.trim().to_owned(),
        (_, Some(number)) => number.to_string(),
        _ => return Err(wrong(value, "the name of a size, such as \"M\" or 38")),
    };
    if name.is_empty() || name.contains(',') {
        bail!("\"{name}\" cannot be the name of a size: it is empty or has a comma");
    }
    Ok(name)
}

#[starlark_module]
pub(crate) fn functions(builder: &mut GlobalsBuilder) {
    /// The sizes of a design. Returns the measurements of the size that the file runs for.
    fn sizes<'v>(
        names: UnpackListOrTuple<Value<'v>>,
        #[starlark(require = named)] base: Value<'v>,
        #[starlark(require = named)] origin: Value<'v>,
        #[starlark(kwargs)] measurements: SmallMap<String, Value<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let names: Vec<String> = names
            .items
            .into_iter()
            .map(size_name)
            .collect::<anyhow::Result<_>>()?;
        if names.len() < 2 {
            bail!("sizes() needs at least two sizes");
        }
        if let Some(i) = (1..names.len()).find(|i| names[..*i].contains(&names[*i])) {
            bail!("size \"{}\" is listed twice", names[i]);
        }
        let base = size_name(base)?;
        let base = names.iter().position(|n| *n == base).with_context(|| {
            format!(
                "the base size \"{base}\" is not one of {}",
                names.join(", ")
            )
        })?;
        let origin = self::origin(origin)?;
        if measurements.is_empty() {
            bail!("sizes() needs measurements, such as chest = [80, 88, 96] * cm");
        }
        let draft = eval
            .extra
            .and_then(|extra| extra.downcast_ref::<Draft>())
            .context("evaluate() sets the draft before it runs a file")?;
        let current = draft.size.unwrap_or(base);
        let (mut columns, mut values) = (Vec::new(), Vec::new());
        for (name, value) in measurements {
            if name == NAME {
                bail!("a measurement cannot be called \"name\", which is the name of the size");
            }
            let (numbers, own) = column(value, names.len(), base)
                .with_context(|| format!("in the measurement \"{name}\""))?;
            let quantities: Vec<Quantity> = numbers
                .iter()
                .map(|n| n.to_quantity())
                .collect::<anyhow::Result<_>>()?;
            // An argument has underscores where a reader expects spaces.
            let label = name.replace('_', " ");
            edit(eval, |design, _| {
                let input = Sourced {
                    value: quantities[current],
                    origin: own.unwrap_or_else(|| origin.clone()),
                };
                insert(&mut design.inputs, "input", &label, input)
            })?;
            values.push((name, numbers[current]));
            columns.push(SizeColumn {
                name: label,
                values: quantities,
            });
        }
        let name = names[current].clone();
        edit(eval, |design, at| {
            if design.sizes.is_some() {
                bail!("the design has its sizes already. Put every measurement into one sizes()");
            }
            design.set_source(seamwright_model::Kind::Sizes, "", at);
            design.sizes = Some(SizeTable {
                names,
                base,
                current,
                columns,
            });
            Ok(())
        })?;
        Ok(ItemValue::new(Item::Size { name, values }))
    }

    /// A measurement of the base size, and how much it grows from one size to the next.
    fn grade<'v>(
        at_base: Value<'v>,
        #[starlark(require = named)] by: Value<'v>,
    ) -> anyhow::Result<ItemValue> {
        let at_base = Number::read(at_base)?;
        let by: Vec<Number> = one_or_many(by)
            .into_iter()
            .map(Number::read)
            .collect::<anyhow::Result<_>>()?;
        if by.is_empty() {
            bail!("grade() needs a step, such as by = 4 * cm");
        }
        if let Some(step) = by.iter().find(|s| s.dimension != at_base.dimension) {
            bail!("the step {step} has another unit than {at_base}");
        }
        Ok(ItemValue::new(Item::Grade {
            at_base,
            by,
            origin: None,
        }))
    }
}
