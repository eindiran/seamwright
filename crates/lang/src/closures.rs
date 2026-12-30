//! Snaps, buttons, and tapes: what holds the finished work closed.
#![expect(clippy::too_many_arguments, reason = "authors pass long lists by name")]

use anyhow::{Context, bail};
use seamwright_core::{Closure, Design, Half, Kind, Lying, Meet};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::none::NoneOr;
use starlark::values::{UnpackValue, Value};

use crate::args::{Pair, edit, insert, length, piece_name, point, positive, whole_edges, wrong};
use crate::scope::named;
use crate::steps::place_on;
use crate::value::{Item, ItemValue};

/// A place on a piece: `from_edge()` of one of its edges, or the piece with a mark or a place.
fn half(value: Value<'_>, eval: &Evaluator<'_, '_, '_>) -> anyhow::Result<Half> {
    let wanted = "a place on a piece, such as from_edge(front.top, 5 * cm) or (front, \"snap\")";
    if let Some(Item::FromEdge(place)) = ItemValue::of(value).as_deref() {
        let piece = place.spot.edge.piece.as_ref();
        let piece = piece
            .context("that is an edge of a panel. Use the same edge of a piece() cut from it")?;
        let at = eval_design(eval, |design| place.point(design, &piece.name))?;
        return Ok(Half {
            piece: piece.name.clone(),
            at,
        });
    }
    let pair = Pair::unpack_value(value).ok().flatten();
    let pair = pair.ok_or_else(|| wrong(value, wanted))?;
    let piece = piece_name(pair.0).map_err(|_| wrong(value, wanted))?;
    let at = place_on(pair.1, &piece, eval)?;
    Ok(Half { piece, at })
}

fn eval_design<T>(
    eval: &Evaluator<'_, '_, '_>,
    ask: impl FnOnce(&Design) -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    edit(eval, |design, _| ask(design))
}

#[starlark_module]
pub(crate) fn functions(builder: &mut GlobalsBuilder) {
    /// Two halves on two pieces that hold each other when the work is closed.
    fn closure<'v>(
        name: &str,
        what: String,
        one: Value<'v>,
        other: Value<'v>,
        #[starlark(require = named, default = NoneOr::None)] meet: NoneOr<Pair<'v>>,
        #[starlark(require = named)] apart: Option<Value<'v>>,
        #[starlark(require = named)] lap: Option<Value<'v>>,
        #[starlark(require = named, default = NoneOr::None)] size: NoneOr<Pair<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        /// Closer than that is one place.
        const SAME_MM: f64 = 1.0;
        let name = &named(eval, name);
        let halves = [half(one, eval)?, half(other, eval)?];
        if halves[0].piece == halves[1].piece && halves[0].at.distance(halves[1].at) < SAME_MM {
            bail!(
                "both halves are at the same place on \"{}\"",
                halves[0].piece
            );
        }
        let meet = meet.into_option();
        if meet.is_none() && (apart.is_some() || lap.is_some()) {
            bail!(
                "apart and lap say how the two edges lie that meet. Give these as well: meet = (flap.hinge, front.top)"
            );
        }
        let meet = meet.map(|(one, other)| -> anyhow::Result<Meet> {
            let edges = [whole_edges(one)?, whole_edges(other)?];
            for (edge, half) in edges.iter().zip(&halves) {
                let owner = edge.first().map(|e| &e.piece).context("meet needs an edge of each piece")?;
                if *owner != half.piece {
                    bail!(
                        "meet has an edge of \"{owner}\" where the half on \"{}\" needs one of its own piece, in the same order",
                        half.piece
                    );
                }
            }
            let lying = match (apart, lap) {
                (Some(_), Some(_)) => bail!("give apart for right sides that face each other, or lap for one piece on the other"),
                (_, Some(lap)) => Lying::Lapped {
                    by_mm: positive(lap, "the lap")?,
                },
                (apart, None) => Lying::Facing {
                    apart_mm: apart.map_or(Ok(0.0), |mm| length(mm, "how far the edges stay apart"))?,
                },
            };
            Ok(Meet { edges, lying })
        });
        let size = size
            .into_option()
            .map(|size| point(size, "the size"))
            .transpose()?;
        if size.is_some_and(|size| size.x.min(size.y) <= 0.0) {
            bail!("the size has to be more than 0");
        }
        let closure = Closure {
            what,
            size_mm: size.map(|size| [size.x, size.y]),
            halves,
            meet: meet.transpose()?,
        };
        edit(eval, |design, at| {
            let first = design.source(Kind::Closure, name);
            insert(&mut design.closures, "closure", name, closure, first)?;
            design.set_source(Kind::Closure, name, at);
            Ok(ItemValue::new(Item::Closure {
                name: name.to_owned(),
                half: None,
            }))
        })
    }
}
