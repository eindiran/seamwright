//! Straps, cords, elastic, and zips.
#![expect(clippy::too_many_arguments, reason = "authors pass long lists by name")]

use std::collections::BTreeMap;

use anyhow::bail;
use seamwright_core::{
    BoughtKind, Construction, Curve, Design, Edge, Finish, Kind, Made, Panel, Piece, Point,
    SourceSpan, StripFold, Trim, Zipper,
};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::none::NoneOr;

use crate::args::{allowance, edit, insert, material_name, positive, texts, wrong};
use crate::scope::named;
use crate::value::{Item, ItemValue};

/// The flat strip of a strap on its sewing line, with its length along the grain.
fn strip(wide: f64, long: f64, fold: StripFold) -> Panel {
    let corners = [
        ("start_l", 0.0, 0.0),
        ("start_r", wide, 0.0),
        ("end_r", wide, long),
        ("end_l", 0.0, long),
    ];
    let sides = ["start", "right", "end", "left"];
    let edge = |i: usize| Edge {
        from: corners[i].0.to_owned(),
        to: corners[(i + 1) % 4].0.to_owned(),
        curve: Curve::Line,
    };
    let folds: &[f64] = match fold {
        StripFold::InFour => &[0.25, 0.5, 0.75],
        StripFold::Tube => &[0.5],
        StripFold::None => &[],
    };
    let line = |share: &f64| {
        let x = share * wide;
        let name = format!("fold {:.0}", 4.0 * share);
        (name, vec![Point::new(x, 0.0), Point::new(x, long)])
    };
    Panel {
        points: corners
            .map(|(name, x, y)| (name.to_owned(), Point::new(x, y)))
            .into(),
        edges: sides
            .into_iter()
            .enumerate()
            .map(|(i, side)| (side.to_owned(), edge(i)))
            .collect(),
        outline: sides.map(str::to_owned).to_vec(),
        marks: folds.iter().map(line).collect(),
        darts: BTreeMap::new(),
        fold_x_mm: None,
        chains: BTreeMap::new(),
    }
}

/// Adds a strap of fabric, whose strip is a piece with its name.
fn add_strip(
    design: &mut Design,
    name: &str,
    material: String,
    trim: &Trim,
    at: Option<&SourceSpan>,
) -> anyhow::Result<()> {
    /// How far each closed end of a strap in four layers is turned in.
    const TURNED_IN_MM: f64 = 10.0;
    let Made::Fabric {
        fold,
        closed,
        allowance_mm,
    } = trim.made
    else {
        return Ok(());
    };
    let layers = f64::from(fold.layers());
    let panel = strip(layers * trim.width_mm, trim.length_mm, fold);
    let (side, end) = match fold {
        StripFold::Tube => (allowance_mm, allowance_mm),
        StripFold::InFour => (0.0, TURNED_IN_MM),
        StripFold::None => (0.0, 0.0),
    };
    let is_done = |is_closed: bool| is_closed || fold == StripFold::None;
    let ends = [("start", is_done(closed[0])), ("end", is_done(closed[1]))];
    // What ends up inside needs no other finish. An open end is left for the author.
    let finishes = [("left", side), ("right", side)]
        .into_iter()
        .chain(
            ends.into_iter()
                .filter(|(_, is_done)| *is_done)
                .map(|(name, _)| (name, end)),
        )
        .map(|(edge, allowance_mm)| (edge.to_owned(), Finish::Inside { allowance_mm }));
    let piece = Piece {
        panel: name.to_owned(),
        material,
        mirrored: false,
        finishes: finishes.collect(),
    };
    let first = design.source(Kind::Panel, name);
    insert(&mut design.panels, "panel", name, panel, first)?;
    let first = design.source(Kind::Piece, name);
    insert(&mut design.pieces, "piece", name, piece, first)?;
    for kind in [Kind::Panel, Kind::Piece] {
        design.set_source(kind, name, at.cloned());
    }
    Ok(())
}

fn add(
    eval: &Evaluator<'_, '_, '_>,
    name: &str,
    fabric: Option<String>,
    trim: Trim,
) -> anyhow::Result<ItemValue> {
    let name = named(eval, name);
    edit(eval, |design, at| {
        if design.pieces.contains_key(&name) {
            bail!("there already is a piece named \"{name}\"");
        }
        if let Some(material) = fabric {
            add_strip(design, &name, material, &trim, at.as_ref())?;
        }
        insert(
            &mut design.trims,
            "strap or cord",
            &name,
            trim.clone(),
            None,
        )?;
        design.set_source(Kind::Trim, &name, at);
        Ok(ItemValue::new(Item::Trim { name, trim }))
    })
}

fn bought(what: &str, kind: BoughtKind) -> Made {
    let what = what.to_owned();
    Made::Bought { what, kind }
}

/// How a strip becomes a strap. Leather is used as it is cut, unless the author says otherwise.
fn folded(word: Option<&str>, fabric: Value<'_>) -> anyhow::Result<StripFold> {
    let item = ItemValue::of(fabric);
    let construction = match item.as_deref() {
        Some(Item::Material { material, .. }) => Some(material.construction),
        _ => None,
    };
    Ok(match word {
        None if construction == Some(Construction::Leather) => StripFold::None,
        None | Some("in_four") => StripFold::InFour,
        Some("tube") => StripFold::Tube,
        Some("none") => match construction {
            Some(Construction::Woven | Construction::Knit) => bail!(
                "the edges of a woven or knit strip do not hold as they are cut: fold it \"in_four\", or make a \"tube\""
            ),
            _ => StripFold::None,
        },
        Some(other) => bail!("fold is \"{other}\", but has to be in_four, tube, or none"),
    })
}

/// Which ends are sewn shut: one word for both, or a pair for the first and the last.
fn closed(value: Value<'_>) -> anyhow::Result<[bool; 2]> {
    let ends = texts(value, "how an end is made")?;
    let is_closed = |end: &String| match end.as_str() {
        "open" => Ok(false),
        "closed" => Ok(true),
        other => bail!("an end is \"{other}\", but has to be open or closed"),
    };
    match &ends[..] {
        [both] => Ok([is_closed(both)?; 2]),
        [start, end] => Ok([is_closed(start)?, is_closed(end)?]),
        _ => Err(wrong(value, "one word for both ends, or a pair of them")),
    }
}

#[starlark_module]
pub(crate) fn functions(builder: &mut GlobalsBuilder) {
    /// A strap, belt, or tie of fabric, or a bought tape or webbing. Sizes are finished ones.
    fn strap<'v>(
        name: &str,
        #[starlark(require = named)] fabric: Option<Value<'v>>,
        #[starlark(require = named)] bought: Option<&str>,
        #[starlark(require = named)] width: Value<'v>,
        #[starlark(require = named)] length: Value<'v>,
        #[starlark(require = named)] fold: Option<&str>,
        #[starlark(require = named)] ends: Option<Value<'v>>,
        #[starlark(require = named)] allowance: Option<Value<'v>>,
        #[starlark(require = named)] held_by: Option<String>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let made = match (fabric, bought) {
            (Some(fabric), None) => {
                let fold = folded(fold, fabric)?;
                if fold == StripFold::None && ends.is_some() {
                    bail!("a strap of one layer has no ends to close: leave out ends");
                }
                Made::Fabric {
                    fold,
                    closed: ends.map_or(Ok([false; 2]), closed)?,
                    allowance_mm: allowance.map_or(Ok(10.0), self::allowance)?,
                }
            }
            (None, Some(what)) if fold.is_none() && ends.is_none() => {
                self::bought(what, BoughtKind::Flat)
            }
            (None, Some(_)) => bail!("a bought strap has no fold and no ends to make"),
            _ => bail!("give a strap either a fabric, or what is bought for it"),
        };
        let trim = Trim {
            made,
            width_mm: positive(width, "the width")?,
            length_mm: positive(length, "the length")?,
            held_by,
        };
        add(eval, name, fabric.map(material_name).transpose()?, trim)
    }

    fn cord<'v>(
        name: &str,
        #[starlark(default = "cord")] bought: &str,
        #[starlark(require = named)] diameter: Value<'v>,
        #[starlark(require = named)] length: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let trim = Trim {
            made: self::bought(bought, BoughtKind::Cord),
            width_mm: positive(diameter, "the diameter")?,
            length_mm: positive(length, "the length")?,
            held_by: None,
        };
        add(eval, name, None, trim)
    }

    /// A bought elastic, for a hem that it gathers.
    fn elastic<'v>(
        name: &str,
        #[starlark(default = "elastic")] bought: &str,
        #[starlark(require = named)] width: Value<'v>,
        #[starlark(require = named)] length: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let trim = Trim {
            made: self::bought(bought, BoughtKind::Elastic),
            width_mm: positive(width, "the width")?,
            length_mm: positive(length, "the length")?,
            held_by: None,
        };
        add(eval, name, None, trim)
    }

    /// A zip that two seams hold by its sides, each between a fabric and its lining.
    fn zipper<'v>(
        name: &str,
        #[starlark(require = named)] width: Option<Value<'v>>,
        #[starlark(require = named)] allowance: Option<Value<'v>>,
        #[starlark(require = named, default = NoneOr::None)] length: NoneOr<Value<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        /// Number 3 with its tape.
        const WIDTH_MM: f64 = 24.0;
        /// A zip foot runs beside the teeth, and the slider has to pass.
        const ALLOWANCE_MM: f64 = 7.0;
        let name = &named(eval, name);
        let zipper = Zipper {
            width_mm: width.map_or(Ok(WIDTH_MM), |w| positive(w, "the width"))?,
            allowance_mm: allowance.map_or(Ok(ALLOWANCE_MM), |a| positive(a, "the allowance"))?,
            length_mm: length
                .into_option()
                .map(|l| positive(l, "the length"))
                .transpose()?,
        };
        if zipper.visible_mm() <= 0.0 {
            bail!(
                "nothing of the zip shows: it is {:.0} mm wide, and {:.0} mm of it lie in a seam on each side",
                zipper.width_mm,
                zipper.allowance_mm
            );
        }
        edit(eval, |design, at| {
            insert(&mut design.zippers, "zipper", name, zipper.clone(), None)?;
            design.set_source(Kind::Zipper, name, at);
            Ok(ItemValue::new(Item::Zipper {
                name: name.to_owned(),
                zipper,
            }))
        })
    }
}
