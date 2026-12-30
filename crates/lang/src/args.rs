//! Reads what a design file passes to a function, and adds to the design under construction.

use std::collections::BTreeMap;

use anyhow::{anyhow, bail};
use seamwright_core::{Code, Design, Diagnostic, EdgeName, Point, SourceSpan, Target};
use starlark::eval::Evaluator;
use starlark::values::list_or_tuple::UnpackListOrTuple;
use starlark::values::{UnpackValue, Value};

use crate::number::{Dimension, Number};
use crate::scope::{draft, known_seam, own_line};
use crate::value::{EdgePart, EdgeRef, Item, ItemValue, PieceRef, Place};

pub(crate) type Pair<'v> = (Value<'v>, Value<'v>);

/// Changes the design under construction, with the position of the call being evaluated.
pub(crate) fn edit<T>(
    eval: &Evaluator<'_, '_, '_>,
    change: impl FnOnce(&mut Design, Option<SourceSpan>) -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    change(&mut draft(eval).design.borrow_mut(), own_line(eval))
}

/// Refuses what is wrong at the lengths that the design has now. While an unknown is not solved, its trial value can be
/// wrong and the final one not, so there the mistake is kept with the design, and the solved one tells it.
pub(crate) fn mistake(
    design: &mut Design,
    at: Option<SourceSpan>,
    message: String,
) -> anyhow::Result<()> {
    if design.unknowns.is_empty() {
        bail!(message);
    }
    let mistake = Diagnostic::error(Code::BadEdgeRun, message);
    design.mistakes.push(mistake.at(at));
    Ok(())
}

/// `first` is where the name is given already, when that is known.
pub(crate) fn insert<T>(
    map: &mut BTreeMap<String, T>,
    kind: &str,
    name: &str,
    value: T,
    first: Option<SourceSpan>,
) -> anyhow::Result<()> {
    if name.is_empty() {
        bail!("a {kind} needs a name");
    }
    if map.contains_key(name) {
        let line = first.map_or(String::new(), |at| format!(", from line {}", at.line));
        bail!("there already is a {kind} named \"{name}\"{line}");
    }
    map.insert(name.to_owned(), value);
    Ok(())
}

pub(crate) fn length(value: Value<'_>, what: &str) -> anyhow::Result<f64> {
    Number::expect(value, Dimension::LENGTH, what)
}

pub(crate) fn allowance(value: Value<'_>) -> anyhow::Result<f64> {
    let width = length(value, "an allowance")?;
    if width < 0.0 {
        bail!("an allowance cannot be negative");
    }
    Ok(width)
}

pub(crate) fn point(value: Pair<'_>, what: &str) -> anyhow::Result<Point> {
    Ok(Point {
        x: length(value.0, &format!("x of {what}"))?,
        y: length(value.1, &format!("y of {what}"))?,
    })
}

pub(crate) fn wrong(value: Value<'_>, wanted: &str) -> anyhow::Error {
    anyhow!("expected {wanted}, but got {value}")
}

/// One value, or the values of a list or tuple.
pub(crate) fn one_or_many(value: Value<'_>) -> Vec<Value<'_>> {
    UnpackListOrTuple::<Value>::unpack_value(value)
        .ok()
        .flatten()
        .map_or_else(|| vec![value], |l| l.items)
}

/// Edges of pieces, from one edge, a rim, or a list of them.
pub(crate) fn piece_edges(value: Value<'_>) -> anyhow::Result<Vec<(PieceRef, EdgeRef)>> {
    let mut edges = Vec::new();
    for value in one_or_many(value) {
        match ItemValue::of(value).as_deref() {
            Some(Item::Edge(edge)) => edges.push(edge.clone()),
            Some(Item::Rim(rim)) => edges.extend(rim.iter().map(|one| one.edge.clone())),
            _ => return Err(wrong(value, "an edge of a piece")),
        }
    }
    let mut out = Vec::new();
    for edge in edges {
        let Some(piece) = &edge.piece else {
            bail!(
                "{}.{} is an edge of a panel. Use the same edge of a piece() cut from it",
                edge.panel,
                edge.name
            );
        };
        out.push((piece.clone(), edge));
    }
    Ok(out)
}

pub(crate) fn edge_refs(value: Value<'_>) -> anyhow::Result<Vec<EdgeRef>> {
    Ok(piece_edges(value)?.into_iter().map(|(_, e)| e).collect())
}

/// Every part of some edges, by name.
pub(crate) fn whole_edges(value: Value<'_>) -> anyhow::Result<Vec<EdgeName>> {
    let ends: Option<Vec<EdgeName>> = one_or_many(value)
        .into_iter()
        .map(|value| match ItemValue::of(value).as_deref() {
            Some(Item::TrimEnd { trim, end }) => Some(EdgeName {
                piece: trim.clone(),
                edge: end.edge().to_owned(),
            }),
            _ => None,
        })
        .collect();
    if let Some(ends) = ends.filter(|e| !e.is_empty()) {
        return Ok(ends);
    }
    let edges = piece_edges(value)?;
    let is_part = |p: &EdgePart| p.start > 1e-9 || p.end < 1.0 - 1e-9;
    if let Some((piece, edge)) = edges.iter().find(|(_, e)| e.parts.iter().any(is_part)) {
        bail!(
            "this takes a whole edge: write {0}.{1} in place of its part. A finish is worked wherever no seam covers the edge",
            piece.name,
            edge.name
        );
    }
    let names = |(piece, edge): (PieceRef, EdgeRef)| {
        let name = move |part: EdgePart| EdgeName {
            piece: piece.name.clone(),
            edge: part.edge,
        };
        edge.parts.into_iter().map(name)
    };
    Ok(edges.into_iter().flat_map(names).collect())
}

pub(crate) fn seam_name(value: Value<'_>, eval: &Evaluator<'_, '_, '_>) -> anyhow::Result<String> {
    if let Some(name) = value.unpack_str() {
        return Ok(known_seam(eval, name));
    }
    match ItemValue::of(value).as_deref() {
        Some(Item::Seam(name)) => Ok(name.clone()),
        _ => Err(wrong(value, "a seam or the name of one")),
    }
}

/// A target, or a list of edges as one.
pub(crate) fn edges_or_target(
    value: Value<'_>,
    eval: &Evaluator<'_, '_, '_>,
) -> anyhow::Result<Target> {
    let is_list = UnpackListOrTuple::<Value>::unpack_value(value).is_ok_and(|l| l.is_some());
    if is_list {
        return Ok(Target::Edges {
            edges: whole_edges(value)?,
        });
    }
    target(value, eval)
}

/// Where work is turned or filled: as [`edges_or_target`], or a zip.
pub(crate) fn way_in(value: Value<'_>, eval: &Evaluator<'_, '_, '_>) -> anyhow::Result<Target> {
    match ItemValue::of(value).as_deref() {
        Some(Item::Zipper { name, .. }) => Ok(Target::Zip {
            zipper: name.clone(),
        }),
        _ => edges_or_target(value, eval),
    }
}

fn target(value: Value<'_>, eval: &Evaluator<'_, '_, '_>) -> anyhow::Result<Target> {
    if let Some(item) = ItemValue::of(value) {
        match &*item {
            Item::Piece { piece, .. } => {
                return Ok(Target::Piece {
                    piece: piece.name.clone(),
                });
            }
            Item::Edge(_) | Item::Rim(_) | Item::TrimEnd { .. } => {
                return Ok(Target::Edges {
                    edges: whole_edges(value)?,
                });
            }
            _ => {}
        }
    }
    let seam = seam_name(value, eval)
        .map_err(|_| wrong(value, "a seam, a piece, or an edge of a piece"))?;
    Ok(Target::Seam { seam })
}

/// A place as a length or as a fraction.
pub(crate) fn place(value: Value<'_>, what: &str) -> anyhow::Result<Place> {
    let number = Number::read(value)?;
    if number.dimension == Dimension::LENGTH {
        return Ok(Place::Millimeters(number.value));
    }
    Ok(Place::Fraction(Number::expect(
        value,
        Dimension::NONE,
        what,
    )?))
}

pub(crate) fn positive(value: Value<'_>, what: &str) -> anyhow::Result<f64> {
    match length(value, what)? {
        mm if mm > 0.0 => Ok(mm),
        mm => bail!("{what} is {mm} mm, but has to be more than 0"),
    }
}

pub(crate) fn material_name(value: Value<'_>) -> anyhow::Result<String> {
    match ItemValue::of(value).as_deref() {
        Some(Item::Material { name, .. }) => Ok(name.clone()),
        _ => Err(wrong(value, "a material() as the fabric")),
    }
}

pub(crate) fn trim_name(value: Value<'_>) -> anyhow::Result<String> {
    match ItemValue::of(value).as_deref() {
        Some(Item::Trim { name, .. }) => Ok(name.clone()),
        _ => Err(wrong(value, "a strap() or cord()")),
    }
}

pub(crate) fn piece_name(value: Value<'_>) -> anyhow::Result<String> {
    match ItemValue::of(value).as_deref() {
        Some(Item::Piece { piece, .. }) => Ok(piece.name.clone()),
        _ => Err(wrong(value, "a piece()")),
    }
}

/// The names in a list of texts, or a single one.
pub(crate) fn texts(value: Value<'_>, wanted: &str) -> anyhow::Result<Vec<String>> {
    let text = |value: Value| {
        let text = value.unpack_str().map(str::to_owned);
        text.ok_or_else(|| wrong(value, wanted))
    };
    one_or_many(value).into_iter().map(text).collect()
}
