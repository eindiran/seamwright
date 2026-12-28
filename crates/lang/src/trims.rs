//! The functions for straps, cords, bows, stuffing, and things to buy. docs/trims.md describes
//! them to authors.
#![expect(clippy::too_many_arguments, reason = "authors pass long lists by name")]

use std::collections::BTreeMap;

use anyhow::{anyhow, bail};
use seamwright_kernel::is_grainy;
use seamwright_model::{
    Attached, BoughtKind, Bow, Curve, Design, Edge, Filling, Finish, Kind, Made, Operation, Panel,
    Piece, Point, Purchase, SourceSpan, Step, StripFold, Trim, Zipper, nearest,
};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::list_or_tuple::UnpackListOrTuple;
use starlark::values::none::NoneType;
use starlark::values::{UnpackValue, Value};

use crate::api::{
    Pair, allowance, edges_or_target, edit, insert as add_named, length, one_or_many, point,
    seam_name, whole_edges, wrong,
};
use crate::item::{Item, ItemValue, TrimRef};
use crate::number::{Dimension, Number};
use crate::scope::{draft, named};

/// How far each closed end of a strap in four layers is turned in.
const TURNED_IN_MM: f64 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EndShape {
    Open,
    Square,
    Pointed,
    Slanted,
}

impl EndShape {
    fn read(name: &str) -> anyhow::Result<Self> {
        Ok(match name {
            "open" => Self::Open,
            "square" => Self::Square,
            "pointed" => Self::Pointed,
            "slanted" => Self::Slanted,
            other => {
                bail!("an end is \"{other}\", but has to be open, square, pointed, or slanted")
            }
        })
    }
}

/// A strap to be made of fabric.
struct Strip {
    material: String,
    fold: StripFold,
    width_mm: f64,
    length_mm: f64,
    ends: [EndShape; 2],
    allowance_mm: f64,
    /// Cut with its length across the fabric, from selvage to selvage.
    is_across: bool,
}

impl Strip {
    /// The flat strip on its sewing line, with its length along the grain. The long edges are
    /// `right` and `left`.
    fn panel(&self) -> anyhow::Result<Panel> {
        let layers = match self.fold {
            StripFold::InFour => 4.0,
            StripFold::Tube => 2.0,
        };
        let is_plain = |end: &EndShape| matches!(end, EndShape::Open | EndShape::Square);
        if self.fold == StripFold::InFour && !self.ends.iter().all(is_plain) {
            bail!("a strap with a pointed or slanted end has to be fold = \"tube\"");
        }
        let (w, total) = (self.width_mm, layers * self.width_mm);
        // Across the strip from left to right, with how far each point is short of the full
        // length. Folded along its middle, both halves have the same end.
        let profile = |end: EndShape| match end {
            EndShape::Open | EndShape::Square => vec![(0.0, 0.0), (total, 0.0)],
            EndShape::Pointed => {
                vec![
                    (0.0, w / 2.0),
                    (w / 2.0, 0.0),
                    (w, w / 2.0),
                    (1.5 * w, 0.0),
                    (total, w / 2.0),
                ]
            }
            EndShape::Slanted => vec![(0.0, w), (w, 0.0), (total, w)],
        };
        if self.length_mm <= 2.0 * w && !self.ends.iter().all(is_plain) {
            bail!("the strap is too short for its shaped ends");
        }
        let mut panel = Panel {
            material: self.material.clone(),
            points: BTreeMap::new(),
            edges: BTreeMap::new(),
            outline: Vec::new(),
            marks: BTreeMap::new(),
            darts: BTreeMap::new(),
            fold_x_mm: None,
            chains: BTreeMap::new(),
        };
        let start: Vec<Point> = profile(self.ends[0])
            .into_iter()
            .map(|(x_mm, y_mm)| Point { x_mm, y_mm })
            .collect();
        let end = profile(self.ends[1]).into_iter().rev();
        let end: Vec<Point> = end
            .map(|(x_mm, short)| Point {
                x_mm,
                y_mm: self.length_mm - short,
            })
            .collect();
        let mut names: Vec<String> = Vec::new();
        for (side, points) in [("start", start), ("end", end)] {
            let sides = points.len() - 1;
            for (i, point) in points.into_iter().enumerate() {
                let corner = format!("{side}_{}", i + 1);
                panel.points.insert(corner.clone(), point);
                names.push(corner);
                if i < sides {
                    let edge = if sides == 1 {
                        side.to_owned()
                    } else {
                        format!("{side}_{}", i + 1)
                    };
                    panel.outline.push(edge);
                }
            }
            panel
                .outline
                .push(if side == "start" { "right" } else { "left" }.to_owned());
        }
        for (i, edge) in panel.outline.iter().enumerate() {
            let line = Edge {
                from: names[i].clone(),
                to: names[(i + 1) % names.len()].clone(),
                curve: Curve::Line,
            };
            panel.edges.insert(edge.clone(), line);
        }
        let folds: &[(&str, f64)] = match self.fold {
            StripFold::InFour => &[("press left", 1.0), ("fold", 2.0), ("press right", 3.0)],
            StripFold::Tube => &[("fold", 1.0)],
        };
        for (name, widths) in folds {
            // A point is folded in half, so its middle line ends in the corner between two tips.
            let short = self
                .ends
                .map(|e| if e == EndShape::Pointed { w / 2.0 } else { 0.0 });
            let ends = [short[0], self.length_mm - short[1]].map(|y_mm| Point {
                x_mm: widths * w,
                y_mm,
            });
            panel.marks.insert((*name).to_owned(), ends.to_vec());
        }
        if self.is_across {
            // A quarter turn, which keeps the outline counterclockwise.
            let points = panel.points.values_mut();
            for p in points.chain(panel.marks.values_mut().flatten()) {
                *p = Point {
                    x_mm: self.length_mm - p.y_mm,
                    y_mm: p.x_mm,
                };
            }
        }
        Ok(panel)
    }

    /// Edges that end up inside need no other finish. An open end is left for the author.
    fn finishes(&self, panel: &Panel) -> BTreeMap<String, Finish> {
        let is_open = |edge: &String| {
            (edge == "start" && self.ends[0] == EndShape::Open)
                || (edge == "end" && self.ends[1] == EndShape::Open)
        };
        let inside = |edge: &String| {
            let is_long = edge == "left" || edge == "right";
            let allowance_mm = match self.fold {
                StripFold::Tube => self.allowance_mm,
                StripFold::InFour if is_long => 0.0,
                StripFold::InFour => TURNED_IN_MM,
            };
            (edge.clone(), Finish::Inside { allowance_mm })
        };
        panel
            .outline
            .iter()
            .filter(|e| !is_open(e))
            .map(inside)
            .collect()
    }

    fn add(
        self,
        design: &mut Design,
        name: &str,
        at: Option<&SourceSpan>,
    ) -> anyhow::Result<TrimRef> {
        refuse_piece(design, name)?;
        let panel = self.panel()?;
        let finishes = self.finishes(&panel);
        let trim = Trim {
            made: Made::Fabric {
                fold: self.fold,
                closed: self.ends.map(|end| end != EndShape::Open),
                allowance_mm: self.allowance_mm,
            },
            width_mm: self.width_mm,
            length_mm: self.length_mm,
        };
        add_named(&mut design.trims, "strap or cord", name, trim)?;
        add_named(&mut design.panels, "panel", name, panel)?;
        let piece = Piece {
            panel: name.to_owned(),
            mirrored: false,
            finishes,
        };
        add_named(&mut design.pieces, "piece", name, piece)?;
        for kind in [Kind::Trim, Kind::Panel, Kind::Piece] {
            design.set_source(kind, name, at.cloned());
        }
        let make = Operation::Make {
            trim: name.to_owned(),
        };
        Ok(TrimRef {
            name: name.to_owned(),
            width_mm: self.width_mm,
            length_mm: self.length_mm,
            steps: vec![step(make, None)],
        })
    }
}

/// A strap and a piece of the same name could not be told apart in a report.
fn refuse_piece(design: &Design, name: &str) -> anyhow::Result<()> {
    if design.pieces.contains_key(name) {
        bail!("there already is a piece named \"{name}\"");
    }
    Ok(())
}

fn step(operation: Operation, note: Option<String>) -> Step {
    Step { operation, note }
}

fn positive(value: Value<'_>, what: &str) -> anyhow::Result<f64> {
    match length(value, what)? {
        mm if mm > 0.0 => Ok(mm),
        mm => bail!("{what} is {mm} mm, but has to be more than 0"),
    }
}

fn material_name(value: Value<'_>) -> anyhow::Result<String> {
    match ItemValue::of(value).as_deref() {
        Some(Item::Material { name, .. }) => Ok(name.clone()),
        _ => Err(wrong(value, "a material() as the fabric")),
    }
}

fn trim_name(value: Value<'_>) -> anyhow::Result<String> {
    match ItemValue::of(value).as_deref() {
        Some(Item::Trim(trim)) => Ok(trim.name.clone()),
        _ => Err(wrong(value, "a strap() or cord()")),
    }
}

fn piece_name(value: Value<'_>) -> anyhow::Result<String> {
    match ItemValue::of(value).as_deref() {
        Some(Item::Piece { piece, .. }) => Ok(piece.name.clone()),
        _ => Err(wrong(value, "a piece()")),
    }
}

/// A place on the panel of a piece: a point, or the name of a mark.
fn place_on(at: Value<'_>, piece: &str, eval: &Evaluator<'_, '_, '_>) -> anyhow::Result<Point> {
    if let Some(mark) = at.unpack_str() {
        return marked(&draft(eval).design.borrow(), piece, mark);
    }
    let pair = <(Value, Value)>::unpack_value(at).ok().flatten();
    let pair = pair.ok_or_else(|| wrong(at, "a place (x, y), or the name of a mark"))?;
    point(pair, "the place")
}

/// A marked place of a piece, on its panel.
fn marked(design: &Design, piece: &str, mark: &str) -> anyhow::Result<Point> {
    let panel = design.pieces.get(piece);
    let panel = panel.and_then(|p| design.panels.get(&p.panel));
    let marks = &panel
        .ok_or_else(|| anyhow!("there is no piece \"{piece}\""))?
        .marks;
    match marks.get(mark).map(Vec::as_slice) {
        Some([place]) => Ok(*place),
        Some(_) => bail!("the mark \"{mark}\" of {piece} is a line. Give a place on it as (x, y)"),
        None => {
            let known: Vec<&str> = marks.keys().map(String::as_str).collect();
            let hint = match nearest(mark, marks.keys()) {
                Some(near) => format!(", did you mean \"{near}\"?"),
                None if known.is_empty() => String::new(),
                None => format!(". Its marks are: {}", known.join(", ")),
            };
            bail!("{piece} has no mark \"{mark}\"{hint}")
        }
    }
}

/// One word for both ends, or a pair for the first and the last.
fn end_shapes(value: Value<'_>) -> anyhow::Result<[EndShape; 2]> {
    let word = |value: Value<'_>| {
        let word = value
            .unpack_str()
            .ok_or_else(|| wrong(value, "the shape of an end"))?;
        EndShape::read(word)
    };
    match one_or_many(value)[..] {
        [both] => Ok([word(both)?; 2]),
        [first, last] => Ok([word(first)?, word(last)?]),
        _ => bail!("ends takes one shape, or a pair of them"),
    }
}

fn add_bought(
    eval: &Evaluator<'_, '_, '_>,
    name: &str,
    what: &str,
    (width_mm, length_mm): (f64, f64),
    kind: BoughtKind,
) -> anyhow::Result<ItemValue> {
    let trim = Trim {
        made: Made::Bought {
            what: what.to_owned(),
            kind,
        },
        width_mm,
        length_mm,
    };
    edit(eval, |design, at| {
        refuse_piece(design, name)?;
        add_named(&mut design.trims, "strap or cord", name, trim)?;
        design.set_source(Kind::Trim, name, at);
        Ok(ItemValue::new(Item::Trim(TrimRef {
            name: name.to_owned(),
            width_mm,
            length_mm,
            steps: Vec::new(),
        })))
    })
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
        #[starlark(require = named, default = false)] across: bool,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let name = &named(eval, name);
        let size = (
            positive(width, "the width")?,
            positive(length, "the length")?,
        );
        let fabric = match (fabric, bought) {
            (Some(fabric), None) => material_name(fabric)?,
            (None, Some(what)) if fold.is_none() && ends.is_none() => {
                return add_bought(eval, name, what, size, BoughtKind::Flat);
            }
            (None, Some(_)) => bail!("a bought strap has no fold and no ends to make"),
            _ => bail!("give a strap either a fabric, or what is bought for it"),
        };
        let ends = ends.map_or(Ok([EndShape::Open; 2]), end_shapes)?;
        let is_shaped = |e: &EndShape| matches!(e, EndShape::Pointed | EndShape::Slanted);
        let strip = Strip {
            material: fabric,
            fold: match fold {
                Some("tube") => StripFold::Tube,
                None if ends.iter().any(is_shaped) => StripFold::Tube,
                Some("in_four") | None => StripFold::InFour,
                Some(other) => bail!("fold is \"{other}\", but has to be in_four or tube"),
            },
            width_mm: size.0,
            length_mm: size.1,
            ends,
            allowance_mm: allowance.map_or(Ok(10.0), self::allowance)?,
            is_across: across,
        };
        edit(eval, |design, at| {
            Ok(ItemValue::new(Item::Trim(strip.add(
                design,
                name,
                at.as_ref(),
            )?)))
        })
    }

    /// A bought cord.
    fn cord<'v>(
        name: &str,
        bought: &str,
        #[starlark(require = named)] diameter: Value<'v>,
        #[starlark(require = named)] length: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let name = &named(eval, name);
        let size = (
            positive(diameter, "the diameter")?,
            positive(length, "the length")?,
        );
        add_bought(eval, name, bought, size, BoughtKind::Cord)
    }

    /// A bought elastic, for a hem that it gathers.
    fn elastic<'v>(
        name: &str,
        #[starlark(default = "flat elastic")] bought: &str,
        #[starlark(require = named)] width: Value<'v>,
        #[starlark(require = named)] length: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let name = &named(eval, name);
        let size = (
            positive(width, "the width")?,
            positive(length, "the length")?,
        );
        add_bought(eval, name, bought, size, BoughtKind::Elastic)
    }

    /// A bow that is made up from a loop, a knot, and tails. Sizes are finished ones.
    fn bow<'v>(
        name: &str,
        #[starlark(require = named)] fabric: Value<'v>,
        #[starlark(require = named)] width: Value<'v>,
        #[starlark(require = named)] height: Value<'v>,
        #[starlark(require = named)] tails: Option<Value<'v>>,
        #[starlark(require = named)] knot: Option<Value<'v>>,
        #[starlark(require = named)] allowance: Option<Value<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        /// The ends of the loop lie over each other behind the knot.
        const OVERLAP_MM: f64 = 20.0;
        let name = &named(eval, name);
        let material = material_name(fabric)?;
        let width_mm = positive(width, "the width of the bow")?;
        let height_mm = positive(height, "the height of the bow")?;
        let knot_mm = knot.map_or(Ok(height_mm / 3.0), |k| {
            positive(k, "the width of the knot")
        })?;
        let tail_mm = tails
            .filter(|v| !v.is_none())
            .map(|t| positive(t, "the length of a tail"))
            .transpose()?;
        let allowance_mm = allowance.map_or(Ok(10.0), self::allowance)?;
        let strip = |fold, width_mm, length_mm, end| Strip {
            material: material.clone(),
            fold,
            width_mm,
            length_mm,
            ends: [end; 2],
            allowance_mm,
            is_across: false,
        };
        // Gathered, the middle is about a third as high, and the knot goes around it once.
        let around = 0.8 * height_mm + OVERLAP_MM;
        let tube = StripFold::Tube;
        let mut parts = vec![
            (
                "loop",
                strip(tube, height_mm, 2.0 * width_mm + OVERLAP_MM, EndShape::Open),
            ),
            (
                "knot",
                strip(StripFold::InFour, knot_mm, around, EndShape::Open),
            ),
        ];
        if let Some(tail_mm) = tail_mm {
            let length = 2.0 * tail_mm + knot_mm;
            parts.push((
                "tails",
                strip(tube, 0.6 * height_mm, length, EndShape::Slanted),
            ));
        }
        edit(eval, |design, at| {
            let mut steps = Vec::new();
            for (part, strip) in parts {
                let part = format!("{name}_{part}");
                steps.extend(strip.add(design, &part, at.as_ref())?.steps);
                // Open ends are hidden behind the knot.
                let raw = Finish::Raw { allowance_mm: 0.0 };
                let piece = design.pieces.get_mut(&part).expect("it was just added");
                for end in ["start", "end"] {
                    if design.panels[&part].edges.contains_key(end) {
                        piece.finishes.entry(end.to_owned()).or_insert(raw);
                    }
                }
            }
            let bow = Bow {
                loops: format!("{name}_loop"),
                knot: format!("{name}_knot"),
                tails: tail_mm.map(|_| format!("{name}_tails")),
                width_mm,
                height_mm,
            };
            add_named(&mut design.bows, "bow", name, bow)?;
            design.set_source(Kind::Trim, name, at);
            let make = Operation::MakeBow {
                bow: name.to_owned(),
            };
            steps.push(step(make, None));
            Ok(ItemValue::new(Item::Bow {
                name: name.to_owned(),
                steps,
            }))
        })
    }

    /// How much of a tie's length a bow takes that is tied in it, with both of its ends.
    fn tied_bow<'v>(
        #[starlark(require = named)] loops: Value<'v>,
        #[starlark(require = named)] tails: Value<'v>,
        #[starlark(require = named)] width: Value<'v>,
    ) -> anyhow::Result<Number> {
        let loops = positive(loops, "the length of a loop")?;
        let tails = positive(tails, "the length of a tail")?;
        // The knot takes about four widths of the tie.
        let knot = 4.0 * positive(width, "the width of the tie")?;
        Ok(Number::new(
            4.0 * loops + 2.0 * tails + knot,
            Dimension::LENGTH,
        ))
    }

    /// Loose stuffing. The weight comes from the volume that a `stuff()` step fills.
    fn filling(
        name: &str,
        #[starlark(require = named, default = "medium")] firmness: &str,
        eval: &mut Evaluator<'_, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let name = &named(eval, name);
        let fiber = match firmness {
            "soft" => 15.0,
            "medium" => 25.0,
            "firm" => 40.0,
            other => bail!("firmness is \"{other}\", but has to be soft, medium, or firm"),
        };
        edit(eval, |design, _| {
            let grams_per_liter = (!is_grainy(name)).then_some(fiber);
            let filling = Filling { grams_per_liter };
            add_named(&mut design.fillings, "filling", name, filling)?;
            Ok(ItemValue::new(Item::Filling(name.to_owned())))
        })
    }

    /// Puts something on the shopping list, such as a zip or two snaps.
    fn buy<'v>(
        what: String,
        #[starlark(require = named)] count: Option<u32>,
        #[starlark(require = named)] length: Option<Value<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        let length_mm = length
            .map(|v| positive(v, "the length to buy"))
            .transpose()?;
        edit(eval, |design, _| {
            design.purchases.push(Purchase {
                what,
                count,
                length_mm,
            });
            Ok(NoneType)
        })
    }

    /// Pushes something bought into the work, such as a cushion pad, and puts it on the shopping list.
    fn insert_pad<'v>(
        what: String,
        #[starlark(require = named)] through: Value<'v>,
        #[starlark(require = named)] size: Option<Pair<'v>>,
        #[starlark(require = named)] note: Option<String>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let through = edges_or_target(through, eval)?;
        let size = size.map(|s| point(s, "the size of the pad")).transpose()?;
        if size.is_some_and(|s| s.x_mm.min(s.y_mm) <= 0.0) {
            bail!("the size of the pad has to be more than 0");
        }
        let bought = Purchase {
            what: what.clone(),
            count: Some(1),
            length_mm: None,
        };
        edit(eval, |design, _| {
            design.purchases.push(bought);
            Ok(())
        })?;
        Ok(ItemValue::step(
            Operation::InsertPad {
                what,
                through,
                size_mm: size.map(|s| [s.x_mm, s.y_mm]),
            },
            note,
        ))
    }

    /// Stitches a finished piece flat onto another one, such as a patch pocket or a label.
    fn sew_on<'v>(
        piece: Value<'v>,
        #[starlark(require = named)] onto: Value<'v>,
        #[starlark(require = named)] at: Value<'v>,
        #[starlark(require = named)] edges: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let (piece, onto) = (piece_name(piece)?, piece_name(onto)?);
        let edges = whole_edges(edges)?;
        if let Some(other) = edges.iter().find(|e| e.piece != piece) {
            bail!(
                "{}.{} is no edge of \"{piece}\", which is sewn on",
                other.piece,
                other.edge
            );
        }
        let at = place_on(at, &onto, eval)?;
        let operation = Operation::SewOn {
            piece,
            onto,
            at,
            edges,
        };
        Ok(ItemValue::step(operation, note))
    }

    /// Embroiders something, such as "a nostril", at a place on a piece.
    fn embroider<'v>(
        what: String,
        #[starlark(require = named)] on: Value<'v>,
        #[starlark(require = named)] at: Value<'v>,
        #[starlark(require = named, default = "embroidery thread")] thread: &str,
        #[starlark(require = named)] note: Option<String>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let piece = piece_name(on)?;
        let operation = Operation::Embroider {
            at: place_on(at, &piece, eval)?,
            what,
            piece,
            thread: thread.to_owned(),
        };
        Ok(ItemValue::step(operation, note))
    }

    /// Stitches along marks of a piece that are lines, through all layers.
    fn stitch<'v>(
        piece: Value<'v>,
        #[starlark(require = named)] along: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let piece = piece_name(piece)?;
        let name = |value: Value| {
            let name = value.unpack_str().map(str::to_owned);
            name.ok_or_else(|| wrong(value, "the name of a mark"))
        };
        let marks = one_or_many(along).into_iter().map(name);
        let marks: Vec<String> = marks.collect::<anyhow::Result<_>>()?;
        edit(eval, |design, _| {
            let panel = design.pieces.get(&piece);
            let panel = panel.and_then(|p| design.panels.get(&p.panel));
            for mark in &marks {
                let line = panel.and_then(|p| p.marks.get(mark));
                if line.is_some_and(|line| line.len() < 2) {
                    bail!(
                        "the mark \"{mark}\" of {piece} is a point, and stitch() goes along a line: marks = {{\"{mark}\": [(x, y), (x, y)]}}"
                    );
                }
            }
            Ok(())
        })?;
        Ok(ItemValue::step(
            Operation::StitchLine { piece, marks },
            note,
        ))
    }

    /// Lays pieces on each other, the first at the bottom, and bastes or quilts them together.
    /// `bare_for` names what batting that is smaller than the work leaves free on purpose.
    fn stack<'v>(
        pieces: UnpackListOrTuple<Value<'v>>,
        #[starlark(require = named)] bare_for: Option<String>,
        #[starlark(require = named)] note: Option<String>,
    ) -> anyhow::Result<ItemValue> {
        let names = pieces.items.into_iter().map(piece_name);
        let pieces: Vec<String> = names.collect::<anyhow::Result<_>>()?;
        if pieces.len() < 2 {
            bail!("stack() needs at least two pieces");
        }
        Ok(ItemValue::step(Operation::Stack { pieces, bare_for }, note))
    }

    /// Puts finished work into other work, by one piece of each: a lining into its shell, or a
    /// pad into its cover.
    fn insert<'v>(
        piece: Value<'v>,
        #[starlark(require = named)] into: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
    ) -> anyhow::Result<ItemValue> {
        let operation = Operation::Insert {
            piece: piece_name(piece)?,
            into: piece_name(into)?,
        };
        Ok(ItemValue::step(operation, note))
    }

    /// A bought zip that two seams hold by its sides, each between a fabric and its lining.
    fn zipper<'v>(
        name: &str,
        #[starlark(default = "nylon zip, number 3")] bought: &str,
        #[starlark(require = named)] width: Option<Value<'v>>,
        #[starlark(require = named)] allowance: Option<Value<'v>>,
        #[starlark(require = named)] length: Option<Value<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        /// Number 3 with its tape.
        const WIDTH_MM: f64 = 24.0;
        /// A zip foot runs beside the teeth, and the slider has to pass.
        const ALLOWANCE_MM: f64 = 7.0;
        let name = &named(eval, name);
        let zipper = Zipper {
            what: bought.to_owned(),
            width_mm: width.map_or(Ok(WIDTH_MM), |w| positive(w, "the width"))?,
            allowance_mm: allowance.map_or(Ok(ALLOWANCE_MM), |a| positive(a, "the allowance"))?,
            length_mm: length.map(|l| positive(l, "the length")).transpose()?,
        };
        if zipper.visible_mm() <= 0.0 {
            bail!(
                "nothing of the zip shows: it is {:.0} mm wide, and {:.0} mm of it lie in a seam on each side",
                zipper.width_mm,
                zipper.allowance_mm
            );
        }
        edit(eval, |design, at| {
            add_named(&mut design.zippers, "zipper", name, zipper.clone())?;
            design.set_source(Kind::Zipper, name, at);
            Ok(ItemValue::new(Item::Zipper {
                name: name.to_owned(),
                zipper,
            }))
        })
    }

    /// Opens a zip halfway, for turning the work through it.
    fn open_zip<'v>(
        zip: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
    ) -> anyhow::Result<ItemValue> {
        let zipper = match ItemValue::of(zip).as_deref() {
            Some(Item::Zipper { name, .. }) => name.clone(),
            _ => return Err(wrong(zip, "a zipper()")),
        };
        Ok(ItemValue::step(Operation::OpenZip { zipper }, note))
    }

    /// Sews a zip into the opening of a seam. The zip goes on the shopping list.
    fn insert_zip<'v>(
        seam: Value<'v>,
        #[starlark(require = named, default = "zip")] what: &str,
        #[starlark(require = named)] note: Option<String>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let operation = Operation::Zip {
            seam: seam_name(seam, eval)?,
            what: what.to_owned(),
        };
        Ok(ItemValue::step(operation, note))
    }

    /// Folds, sews, and turns a strap of fabric.
    fn make<'v>(
        strap: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
    ) -> anyhow::Result<ItemValue> {
        let trim = trim_name(strap)?;
        Ok(ItemValue::step(Operation::Make { trim }, note))
    }

    /// Stitches a strap, one end of it, a bow, or the end of a limb onto a mark of a piece.
    fn attach<'v>(
        what: Value<'v>,
        #[starlark(require = named)] to: Value<'v>,
        #[starlark(require = named)] at: String,
        #[starlark(require = named)] note: Option<String>,
    ) -> anyhow::Result<ItemValue> {
        let attached = match ItemValue::of(what).as_deref() {
            Some(Item::Trim(trim)) => Attached::Trim {
                trim: trim.name.clone(),
                end: None,
            },
            Some(Item::TrimEnd { trim, end }) => Attached::Trim {
                trim: trim.clone(),
                end: Some(*end),
            },
            Some(Item::Bow { name, .. }) => Attached::Bow { bow: name.clone() },
            Some(Item::Piece { .. }) => Attached::Form {
                piece: piece_name(what)?,
                edges: Vec::new(),
            },
            _ => {
                let end = whole_edges(what).ok().filter(|e| !e.is_empty());
                let edges = end.ok_or_else(|| {
                    wrong(
                        what,
                        "a strap, an end of one, a bow, a piece, or the edges at the open end of a limb",
                    )
                })?;
                Attached::Form {
                    piece: edges[0].piece.clone(),
                    edges,
                }
            }
        };
        let operation = Operation::Attach {
            what: attached,
            piece: piece_name(to)?,
            mark: at,
        };
        Ok(ItemValue::step(operation, note))
    }

    /// Pulls a cord or a tape through hems.
    fn thread<'v>(
        what: Value<'v>,
        #[starlark(require = named)] through: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
    ) -> anyhow::Result<ItemValue> {
        let operation = Operation::Thread {
            trim: trim_name(what)?,
            through: whole_edges(through)?,
        };
        Ok(ItemValue::step(operation, note))
    }

    fn stuff<'v>(
        through: Value<'v>,
        #[starlark(require = named)] filling: Value<'v>,
        #[starlark(require = named)] volume: Option<Value<'v>>,
        #[starlark(require = named)] note: Option<String>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let item = ItemValue::of(filling);
        let Some(Item::Filling(filling)) = item.as_deref() else {
            return Err(wrong(filling, "a filling()"));
        };
        let more_than_0 = |v| match Number::expect(v, Dimension(3, 0, 0), "the volume")? {
            mm3 if mm3 > 0.0 => Ok(mm3),
            _ => Err(anyhow!("the volume has to be more than 0")),
        };
        let volume_mm3 = volume.map(more_than_0).transpose()?;
        let operation = Operation::Stuff {
            through: edges_or_target(through, eval)?,
            filling: filling.clone(),
            volume_mm3,
        };
        Ok(ItemValue::step(operation, note))
    }
}
