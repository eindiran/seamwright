//! New panels from others: cut in two, moved outward or inward, a band along some edges, and wider at one end.

use anyhow::{Context, bail};
use seamwright_core::{Panel, facing, offset, split, spread};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;

use crate::args::{Pair, length, one_or_many, positive, wrong};
use crate::number::Number;
use crate::panels::add_panel;
use crate::places::spot;
use crate::scope::{draft, named};
use crate::value::{EdgeRef, Item, ItemValue};

/// Makes a panel from another one, with the same fabric.
fn made_from(
    name: &str,
    from: &str,
    eval: &Evaluator<'_, '_, '_>,
    make: impl FnOnce(&Panel) -> Result<Panel, String>,
) -> anyhow::Result<ItemValue> {
    let panel = {
        let design = draft(eval).design.borrow();
        let old = design.panels.get(from);
        let old = old.with_context(|| format!("there is no panel \"{from}\""))?;
        make(old).map_err(|why| anyhow::anyhow!("panel \"{from}\": {why}"))?
    };
    let material = draft(eval).fabrics.borrow().get(from).cloned();
    add_panel(&named(eval, name), panel, material, eval)
}

/// Edges of one panel, or of a piece that is cut from it, with the name of the panel.
fn edges_of(value: Value<'_>) -> anyhow::Result<(String, Vec<String>)> {
    let edge = |value: Value<'_>| {
        let item = ItemValue::of(value).map(ItemValue);
        let edge = item.and_then(|item| item.as_edge());
        edge.ok_or_else(|| wrong(value, "an edge of a panel"))
    };
    let edges = one_or_many(value).into_iter().map(edge);
    let edges: Vec<EdgeRef> = edges.collect::<anyhow::Result<_>>()?;
    let first = edges.first().context("give at least one edge")?;
    if let Some(other) = edges.iter().find(|e| e.panel != first.panel) {
        bail!(
            "the edges are of two panels, \"{}\" and \"{}\"",
            first.panel,
            other.panel
        );
    }
    let panel = first.panel.clone();
    let parts = edges.into_iter().flat_map(|e| e.parts);
    Ok((panel, parts.map(|part| part.edge).collect()))
}

#[starlark_module]
pub(crate) fn functions(builder: &mut GlobalsBuilder) {
    /// Cuts a panel in two along the line between two places on its edges.
    fn split<'v>(
        names: Pair<'v>,
        start: Value<'v>,
        end: Value<'v>,
        #[starlark(require = named, default = "cut")] cut: &str,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Vec<ItemValue>> {
        let name = |value: Value<'v>| {
            let text = value.unpack_str().map(str::to_owned);
            text.ok_or_else(|| wrong(value, "the name of a part"))
        };
        let names = [name(names.0)?, name(names.1)?];
        let place = |value: Value<'v>| -> anyhow::Result<(String, String, f64)> {
            let spot = spot(value).ok_or_else(|| {
                wrong(value, "a place on an edge, such as shape.side.at(10 * cm)")
            })?;
            let (edge, at) = spot.on_part().context("the edge has no parts")?;
            Ok((spot.edge.panel.clone(), edge.to_owned(), at))
        };
        let (a, b) = (place(start)?, place(end)?);
        if a.0 != b.0 {
            bail!("the places lie on two panels, \"{}\" and \"{}\"", a.0, b.0);
        }
        let parts = {
            let design = draft(eval).design.borrow();
            let panel = design.panels.get(&a.0).context("there is no such panel")?;
            let places = [(a.1.as_str(), a.2), (b.1.as_str(), b.2)];
            split(panel, places, cut).map_err(|why| anyhow::anyhow!("panel \"{}\": {why}", a.0))?
        };
        let material = draft(eval).fabrics.borrow().get(&a.0).cloned();
        let parts = names.iter().zip(parts);
        parts
            .map(|(name, part)| add_panel(&named(eval, name), part, material.clone(), eval))
            .collect()
    }

    /// The same shape with its outline moved outward, or inward with a negative distance.
    fn offset<'v>(
        name: &str,
        panel: Value<'v>,
        by: Value<'v>,
        #[starlark(require = named)] but: Option<Value<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let item = ItemValue::of(panel);
        let Some(Item::Panel { name: from, .. }) = item.as_deref() else {
            return Err(wrong(panel, "a panel()"));
        };
        let by_mm = length(by, "the distance")?;
        let fixed = but.into_iter().flat_map(one_or_many);
        let fixed = fixed.map(|value| {
            // An edge by its name, as everywhere else.
            let edge = value.unpack_str().map(|name| {
                let panel = ItemValue::of(panel).map(ItemValue);
                panel.context("offset() needs a panel")?.known_edge(name)
            });
            let (owner, edges) = match edge {
                Some(edge) => {
                    let edge = edge?.as_edge().context("an edge without a panel")?;
                    let names = edge.parts.into_iter().map(|part| part.edge);
                    (edge.panel, names.collect())
                }
                None => edges_of(value)?,
            };
            if owner != *from {
                bail!("but has an edge of panel \"{owner}\", and not of \"{from}\"");
            }
            Ok(edges)
        });
        let fixed = fixed
            .collect::<anyhow::Result<Vec<Vec<String>>>>()?
            .concat();
        made_from(name, from, eval, |panel| offset(panel, by_mm, &fixed))
    }

    /// A band inside a panel along one or several of its edges, to be sewn onto them.
    fn facing_of<'v>(
        name: &str,
        edges: Value<'v>,
        depth: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let depth_mm = positive(depth, "the depth of a facing")?;
        let (from, edges) = edges_of(edges)?;
        made_from(name, &from, eval, |panel| facing(panel, &edges, depth_mm))
    }

    /// A shape that is wider along an edge, and along the one across from it by a second length.
    fn spread<'v>(
        name: &str,
        edge: Value<'v>,
        opposite: Value<'v>,
        #[starlark(require = named)] by: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let what = "how much wider it gets";
        let by_mm = match one_or_many(by)[..] {
            [one] if Number::read(one).is_ok() => [length(one, what)?, 0.0],
            [one, other] => [length(one, what)?, length(other, what)?],
            _ => return Err(wrong(by, "a length, or one for each of the two edges")),
        };
        let ((from, wide), (owner, other)) = (edges_of(edge)?, edges_of(opposite)?);
        if from != owner {
            bail!("the edges are of two panels, \"{from}\" and \"{owner}\"");
        }
        made_from(name, &from, eval, |panel| {
            spread(panel, [&wide, &other], by_mm)
        })
    }
}
