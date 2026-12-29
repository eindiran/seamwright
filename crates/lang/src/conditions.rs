//! What the author assumes, what has to be true of the product, and what the solver is to find.

use anyhow::{Context, bail};
use seamwright_core::{Kind, Quantity, Relation, Requirement, Unit, Unknown};
use starlark::collections::SmallMap;
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::list_or_tuple::UnpackListOrTuple;
use starlark::values::none::{NoneOr, NoneType};
use starlark::values::{UnpackValue, Value};

use crate::args::{Pair, edit, wrong};
use crate::draft::Sizes;
use crate::number::{Dimension, Number};
use crate::scope::{draft, told};
use crate::value::{Item, ItemValue, Measure};

/// What `require` and `prefer` are given. `wanted` has the values for equals, at least, and at
/// most, of which one is there.
fn condition<'v>(
    name: &str,
    value: Value<'v>,
    wanted: [Option<Value<'v>>; 3],
    within: Option<Value<'v>>,
) -> anyhow::Result<Requirement> {
    let (relation, wanted) = match wanted {
        [Some(v), None, None] => (Relation::Equals, v),
        [None, Some(v), None] => (Relation::AtLeast, v),
        [None, None, Some(v)] => (Relation::AtMost, v),
        _ => bail!("give one of equals, at_least, or at_most"),
    };
    let number = Number::read(value)?;
    Number::expect(wanted, number.dimension, "the wanted value")?;
    let within = match within {
        Some(v) => Number::expect(v, number.dimension, "within")?,
        None if number.dimension == Dimension::LENGTH => 0.5,
        None if number.dimension == Dimension::ANGLE => 0.5,
        None => 1e-3,
    };
    if within <= 0.0 {
        bail!("within has to be more than 0");
    }
    Ok(Requirement {
        name: name.to_owned(),
        actual: number.to_quantity()?,
        relation,
        target: Number::read(wanted)?.to_quantity()?,
        within,
    })
}

/// The value that the solver is trying for an unknown. `None` when nothing is being solved.
fn trial_value(eval: &Evaluator<'_, '_, '_>, name: &str) -> anyhow::Result<Option<f64>> {
    let Some(trial) = draft(eval).trial.as_ref() else {
        return Ok(None);
    };
    let value = trial.iter().find(|(known, _)| known == name);
    let (_, value) = value.with_context(|| {
        format!("free(\"{name}\") is reached only for some values of another unknown")
    })?;
    Ok(Some(*value))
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

/// A measurement that grows and shrinks again along the sizes has a wrong number in it.
fn check_order(name: &str, sizes: &[String], values: &[Number]) -> anyhow::Result<()> {
    let steps = || values.windows(2).map(|w| w[1].value - w[0].value);
    if !steps().any(|step| step > 0.0) || !steps().any(|step| step < 0.0) {
        return Ok(());
    }
    let all: Vec<String> = sizes
        .iter()
        .zip(values)
        .map(|(size, value)| format!("{size} {value}"))
        .collect();
    bail!(
        "{name} goes up and down from size to size: {}",
        all.join(", ")
    )
}

#[starlark_module]
pub(crate) fn functions(builder: &mut GlobalsBuilder) {
    fn design<'v>(name: &str, eval: &mut Evaluator<'v, '_, '_>) -> anyhow::Result<NoneType> {
        edit(eval, |design, _| {
            name.clone_into(&mut design.name);
            Ok(NoneType)
        })
    }

    /// Returns a value that the author chose, and lists it for the user to confirm.
    fn assumed<'v>(
        name: &str,
        value: Value<'v>,
        #[starlark(require = named)] reason: &str,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Value<'v>> {
        let quantity = Number::read(value)?.to_quantity()?;
        let name = told(eval, name);
        edit(eval, |design, _| {
            let quantity = quantity.told_in(design.units);
            // Only a share is a plain number below 1.
            let told = if quantity.unit == Unit::One && quantity.value > 0.0 && quantity.value < 1.0
            {
                let percent = Quantity {
                    value: quantity.value * 100.0,
                    ..quantity
                };
                format!("{percent} percent")
            } else {
                quantity.to_string()
            };
            design
                .assumptions
                .push(format!("{name} is {told}: {reason}"));
            Ok(value)
        })
    }

    /// The sizes of a design, which runs once for each. Returns the measurements of the current one.
    fn sizes<'v>(
        names: UnpackListOrTuple<Value<'v>>,
        #[starlark(require = named)] base: Value<'v>,
        #[starlark(require = named)] assumed: Option<String>,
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
        let base = names.iter().position(|n| *n == base);
        let base =
            base.with_context(|| format!("the base size is not one of {}", names.join(", ")))?;
        let current = draft(eval).size.unwrap_or(base);
        let mut values = Vec::new();
        for (name, value) in measurements {
            let list = UnpackListOrTuple::<Value>::unpack_value(value)
                .ok()
                .flatten();
            let list = list.ok_or_else(|| wrong(value, "a list with one number for each size"));
            let list = list.with_context(|| format!("in {name}"))?.items;
            if list.len() != names.len() {
                bail!("{name} has {} values for {} sizes", list.len(), names.len());
            }
            let count = list[current].unpack_i32();
            let count = count.filter(|_| list.iter().all(|v| v.unpack_i32().is_some()));
            let list: Vec<Number> = list
                .into_iter()
                .map(Number::read)
                .collect::<anyhow::Result<_>>()?;
            check_order(&name, &names, &list)?;
            let value = count.map_or(Measure::Number(list[current]), Measure::Count);
            values.push((name, value));
        }
        let name = names[current].clone();
        let known = draft(eval).sizes.replace(Some(Sizes { names, base }));
        if known.is_some() {
            bail!("the design has its sizes already. Put every measurement into one sizes()");
        }
        edit(eval, |design, _| {
            design.size = Some(name.clone());
            let assumed = assumed.map(|text| format!("the sizes: {text}"));
            design.assumptions.extend(assumed);
            Ok(())
        })?;
        Ok(ItemValue::new(Item::Size { name, values }))
    }

    fn require<'v>(
        name: &str,
        value: Value<'v>,
        #[starlark(require = named)] equals: Option<Value<'v>>,
        #[starlark(require = named)] at_least: Option<Value<'v>>,
        #[starlark(require = named)] at_most: Option<Value<'v>>,
        #[starlark(require = named)] within: Option<Value<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        let name = &told(eval, name);
        let found = condition(name, value, [equals, at_least, at_most], within)?;
        edit(eval, |design, at| {
            if design.requirements.iter().any(|r| r.name == *name) {
                bail!("there already is a requirement named \"{name}\"");
            }
            design.set_source(Kind::Requirement, name, at);
            design.requirements.push(found.told_in(design.units));
            Ok(NoneType)
        })
    }

    /// Like `require`, but met only as closely as the requirements allow.
    fn prefer<'v>(
        name: &str,
        value: Value<'v>,
        #[starlark(require = named)] equals: Option<Value<'v>>,
        #[starlark(require = named)] at_least: Option<Value<'v>>,
        #[starlark(require = named)] at_most: Option<Value<'v>>,
        #[starlark(require = named)] within: Option<Value<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        let name = &told(eval, name);
        let found = condition(name, value, [equals, at_least, at_most], within)?;
        edit(eval, |design, at| {
            if design.preferences.iter().any(|r| r.name == *name) {
                bail!("there already is a preference named \"{name}\"");
            }
            design.set_source(Kind::Preference, name, at);
            design.preferences.push(found.told_in(design.units));
            Ok(NoneType)
        })
    }

    /// A number for the solver to find.
    fn free<'v>(
        name: &str,
        #[starlark(require = named)] start: Value<'v>,
        #[starlark(require = named, default = NoneOr::None)] between: NoneOr<Pair<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Value<'v>> {
        let name = &told(eval, name);
        let number = Number::read(start)?;
        let quantity = number.to_quantity()?;
        let limit = |value, what| -> anyhow::Result<f64> {
            Number::expect(value, number.dimension, what)?;
            Ok(Number::read(value)?.to_quantity()?.value)
        };
        let limits = match between.into_option() {
            Some((low, high)) => Some((
                limit(low, "the lower limit")?,
                limit(high, "the upper limit")?,
            )),
            None => None,
        };
        if let Some((low, high)) = limits
            && !(low <= quantity.value && quantity.value <= high && low < high)
        {
            bail!("the start of \"{name}\" has to lie between its limits");
        }
        let value = edit(eval, |design, at| {
            if design.unknowns.iter().any(|u| u.name == *name) {
                bail!("there already is an unknown named \"{name}\"");
            }
            let value = trial_value(eval, name)?.unwrap_or(quantity.value);
            design.set_source(Kind::Unknown, name, at);
            design.unknowns.push(Unknown {
                name: name.to_owned(),
                value: Quantity { value, ..quantity }.told_in(design.units),
                start: quantity.value,
                low: limits.map(|l| l.0),
                high: limits.map(|l| l.1),
            });
            Ok(value)
        })?;
        Ok(Number::new(value, number.dimension).alloc(eval.heap()))
    }
}
