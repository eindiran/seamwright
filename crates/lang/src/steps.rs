//! The steps of the work.
#![expect(
    clippy::too_many_arguments,
    clippy::unnecessary_wraps,
    reason = "starlark_module needs fallible functions, and authors pass long lists by name"
)]

use anyhow::{anyhow, bail};
use seamwright_core::{
    Attached, Design, Kind, Operation, Point, Smocking, Step, Stitching, Target, nearest,
};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::list_or_tuple::UnpackListOrTuple;
use starlark::values::none::{NoneOr, NoneType};
use starlark::values::{UnpackValue, Value};

use crate::args::{
    Pair, edges_or_target, edit, one_or_many, piece_name, point, positive, seam_name, trim_name,
    way_in, whole_edges, wrong,
};
use crate::number::{Dimension, Number};
use crate::scope::draft;
use crate::smocking::Pattern;
use crate::value::{Item, ItemValue};

/// A place on the panel of a piece: a point, or the name of a mark.
pub(crate) fn place_on(
    at: Value<'_>,
    piece: &str,
    eval: &Evaluator<'_, '_, '_>,
) -> anyhow::Result<Point> {
    if let Some(mark) = at.unpack_str() {
        return marked(&draft(eval).design.borrow(), piece, mark);
    }
    let pair = <(Value, Value)>::unpack_value(at).ok().flatten();
    let pair = pair.ok_or_else(|| {
        wrong(
            at,
            "a place (x, y), from_edge(edge, distance), or the name of a mark",
        )
    })?;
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

/// Marks the place where something is stitched on, with its name, so that the pattern shows it.
fn marked_for(
    what: &Attached,
    piece: &str,
    at: Value<'_>,
    eval: &Evaluator<'_, '_, '_>,
) -> anyhow::Result<String> {
    let name = match what {
        Attached::Trim {
            trim,
            end: Some(end),
        } => format!("{trim} {}", end.edge()),
        Attached::Trim { trim, end: None } => {
            bail!(
                "all of \"{trim}\" goes along a line: give the name of a mark that is one. Its ends can go to a place"
            )
        }
        Attached::Form { piece, .. } => piece.clone(),
        Attached::Hardware { what } => what.clone(),
    };
    let place = match ItemValue::of(at).as_deref() {
        Some(Item::FromEdge(place)) => place.point(&draft(eval).design.borrow(), piece)?,
        _ => place_on(at, piece, eval)?,
    };
    edit(eval, |design, _| {
        let panel = design.pieces.get(piece).map(|p| p.panel.clone());
        let panel = panel.and_then(|name| design.panels.get_mut(&name));
        let marks = &mut panel
            .ok_or_else(|| anyhow!("there is no piece \"{piece}\""))?
            .marks;
        let is_here = |name: &String| {
            let mark = marks.get(name).map(Vec::as_slice);
            matches!(mark, Some([known]) if known.distance(place) < 1e-6)
        };
        if matches!(what, Attached::Hardware { .. }) {
            // There can be several rivets.
            let numbered = (2..).map(|i| format!("{name} {i}"));
            let mut names = std::iter::once(name.clone()).chain(numbered);
            let free = names.find(|name| is_here(name) || !marks.contains_key(name));
            let name = free.unwrap_or(name);
            marks.insert(name.clone(), vec![place]);
            return Ok(name);
        }
        if !is_here(&name) {
            if marks.contains_key(&name) {
                bail!("there already is a mark \"{name}\" at another place");
            }
            marks.insert(name.clone(), vec![place]);
        }
        Ok(name)
    })
}

#[starlark_module]
pub(crate) fn functions(builder: &mut GlobalsBuilder) {
    /// Adds to the order of work. A second call continues where the first one stopped.
    fn steps<'v>(
        list: UnpackListOrTuple<Value<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        // `sew()` of several seams is a list in the list.
        for value in list.items.into_iter().flat_map(one_or_many) {
            let item = ItemValue::of(value);
            let Some(Item::Step(step) | Item::Smocked { step, .. }) = item.as_deref() else {
                return Err(wrong(value, "a step, such as sew(\"base\")"));
            };
            edit(eval, |design, at| {
                let index = design.steps.len().to_string();
                design.set_source(Kind::Step, &index, at);
                design.steps.push(step.clone());
                Ok(())
            })?;
        }
        Ok(NoneType)
    }

    /// One step for a seam, and a list of steps for a list of seams.
    fn sew<'v>(
        seam: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Value<'v>> {
        let step = |value: Value<'v>| {
            let seam = seam_name(value, eval)?;
            Ok(ItemValue::step(Operation::Sew { seam }, note.clone()))
        };
        if UnpackListOrTuple::<Value>::unpack_value(seam).is_ok_and(|l| l.is_some()) {
            let steps = one_or_many(seam).into_iter().map(step);
            let steps: Vec<ItemValue> = steps.collect::<anyhow::Result<_>>()?;
            return Ok(eval.heap().alloc(steps));
        }
        let step = step(seam)?;
        Ok(eval.heap().alloc(step))
    }

    fn close<'v>(
        seam: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        Ok(ItemValue::step(
            Operation::Close {
                seam: seam_name(seam, eval)?,
            },
            note,
        ))
    }

    fn turn<'v>(
        through: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        Ok(ItemValue::step(
            Operation::Turn {
                through: way_in(through, eval)?,
            },
            note,
        ))
    }

    fn press<'v>(
        on: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        Ok(ItemValue::step(
            Operation::Press {
                target: edges_or_target(on, eval)?,
            },
            note,
        ))
    }

    fn topstitch<'v>(
        on: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        Ok(ItemValue::step(
            Operation::Topstitch {
                target: edges_or_target(on, eval)?,
            },
            note,
        ))
    }

    /// Works the finish that edges have, in one go.
    fn work<'v>(
        edges: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        match edges_or_target(edges, eval)? {
            Target::Edges { edges } => Ok(ItemValue::step(Operation::Finish { edges }, note)),
            _ => Err(wrong(edges, "edges of pieces")),
        }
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
        let at = match ItemValue::of(at).as_deref() {
            Some(Item::FromEdge(place)) => {
                place.origin_of(&draft(eval).design.borrow(), &onto, &piece)?
            }
            _ => place_on(at, &onto, eval)?,
        };
        let operation = Operation::SewOn {
            piece,
            onto,
            at,
            edges,
        };
        Ok(ItemValue::step(operation, note))
    }

    /// Lays pieces on each other, the first at the bottom, and bastes or quilts them together.
    fn stack<'v>(
        pieces: UnpackListOrTuple<Value<'v>>,
        #[starlark(require = named)] note: Option<String>,
    ) -> anyhow::Result<ItemValue> {
        let names = pieces.items.into_iter().map(piece_name);
        let pieces: Vec<String> = names.collect::<anyhow::Result<_>>()?;
        if pieces.len() < 2 {
            bail!("stack() needs at least two pieces");
        }
        Ok(ItemValue::step(Operation::Stack { pieces }, note))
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

    /// Sews a zip into the opening of a seam.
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

    /// Stitches a strap, one end of it, or the end of a limb onto a mark of a piece.
    fn attach<'v>(
        what: Value<'v>,
        #[starlark(require = named)] to: Option<Value<'v>>,
        #[starlark(require = named)] at: Option<Value<'v>>,
        #[starlark(require = named)] note: Option<String>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        if let Some(Item::Closure { name, half }) = ItemValue::of(what).as_deref() {
            if to.is_some() || at.is_some() {
                bail!("a closure() knows where its halves go, so leave out to and at");
            }
            let closure = name.clone();
            let half = *half;
            return Ok(ItemValue::step(Operation::Set { closure, half }, note));
        }
        let (Some(to), Some(at)) = (to, at) else {
            bail!("say where it goes: to = front, at = from_edge(front.top, 5 * cm)");
        };
        let attached = match ItemValue::of(what).as_deref() {
            Some(Item::Trim { name, .. }) => Attached::Trim {
                trim: name.clone(),
                end: None,
            },
            Some(Item::TrimEnd { trim, end }) => Attached::Trim {
                trim: trim.clone(),
                end: Some(*end),
            },
            Some(Item::Piece { .. }) => Attached::Form {
                piece: piece_name(what)?,
                edges: Vec::new(),
            },
            None if what.unpack_str().is_some() => Attached::Hardware {
                what: what.unpack_str().unwrap_or_default().to_owned(),
            },
            _ => {
                let end = whole_edges(what).ok().filter(|e| !e.is_empty());
                let edges = end.ok_or_else(|| {
                    wrong(
                        what,
                        "a strap, an end of one, a piece, or the edges at the open end of a limb",
                    )
                })?;
                Attached::Form {
                    piece: edges[0].piece.clone(),
                    edges,
                }
            }
        };
        let piece = piece_name(to)?;
        let mark = match at.unpack_str() {
            Some(mark) => mark.to_owned(),
            None => marked_for(&attached, &piece, at, eval)?,
        };
        let operation = Operation::Attach {
            what: attached,
            piece,
            mark,
        };
        Ok(ItemValue::step(operation, note))
    }

    /// Stitches along lines of a piece, through all that lies there.
    fn stitch<'v>(
        piece: Value<'v>,
        along: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
    ) -> anyhow::Result<ItemValue> {
        let one = |value: Value<'v>| {
            if let Some(name) = value.unpack_str() {
                return Ok(Stitching::Mark(name.to_owned()));
            }
            match ItemValue::of(value).as_deref() {
                Some(Item::Rows(rows)) => Ok(rows.clone()),
                _ => Err(wrong(
                    value,
                    "the name of a mark that is a line, or parallel(4 * cm)",
                )),
            }
        };
        let along = one_or_many(along).into_iter().map(one);
        let along: Vec<Stitching> = along.collect::<anyhow::Result<_>>()?;
        if along.is_empty() {
            bail!("stitch() needs a line to go along");
        }
        let piece = piece_name(piece)?;
        Ok(ItemValue::step(Operation::Stitch { piece, along }, note))
    }

    /// Rows of stitching over the whole work, for quilting.
    fn parallel<'v>(
        apart: Value<'v>,
        #[starlark(default = NoneOr::None)] angle: NoneOr<Value<'v>>,
    ) -> anyhow::Result<ItemValue> {
        let angle = angle.into_option();
        let angle = angle.map(|a| Number::expect(a, Dimension::ANGLE, "the angle of the rows"));
        Ok(ItemValue::new(Item::Rows(Stitching::Rows {
            apart_mm: positive(apart, "how far the rows are apart")?,
            angle_deg: angle.transpose()?.unwrap_or(0.0),
        })))
    }

    /// Draws points of a piece together, in a pattern of lines that repeats. Without `lines`, it is a honeycomb.
    fn smock<'v>(
        piece: Value<'v>,
        grid: Value<'v>,
        count: Pair<'v>,
        #[starlark(require = named)] at: Option<Pair<'v>>,
        #[starlark(require = named)] lines: Option<UnpackListOrTuple<Value<'v>>>,
        #[starlark(require = named)] repeat: Option<Pair<'v>>,
        #[starlark(require = named)] note: Option<String>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let grid_mm = positive(grid, "the grid")?;
        let whole = |value: Value<'v>, what: &str| match value.unpack_i32() {
            Some(count @ 1..=200) => Ok(count),
            _ => Err(wrong(
                value,
                &format!("{what}: a whole number from 1 to 200"),
            )),
        };
        let pair = |pair: Pair<'v>, what: &str| {
            Ok::<_, anyhow::Error>([whole(pair.0, what)?, whole(pair.1, what)?])
        };
        let count = pair(count, "how often the pattern repeats across and up")?;
        let pattern = match (lines, repeat) {
            (None, None) => Pattern::honeycomb(),
            (Some(lines), Some(repeat)) => Pattern::new(
                lines.items,
                pair(repeat, "how many squares of the grid the pattern takes")?,
            )?,
            _ => bail!(
                "lines and repeat go together: the lines of one repeat of the pattern, and how many squares of the grid that takes"
            ),
        };
        let piece = piece_name(piece)?;
        let at = at
            .map(|at| point(at, "the place of the smocking"))
            .transpose()?;
        let made = pattern.on(grid_mm, count);
        let lines = edit(eval, |design, _| {
            let panel = design
                .panel_of(&piece)
                .ok_or_else(|| anyhow!("there is no piece \"{piece}\""))?;
            let corner = at.unwrap_or_else(|| {
                // In the middle of the piece.
                let [wide, high] = made.flat_mm;
                let x = panel.points.values().map(|p| p.x);
                let y = panel.points.values().map(|p| p.y);
                let middle = |all: Vec<f64>| {
                    let ends = [f64::min, f64::max]
                        .map(|pick| all.iter().copied().reduce(pick).unwrap_or(0.0));
                    f64::midpoint(ends[0], ends[1])
                };
                Point::new(
                    middle(x.collect()) - wide / 2.0,
                    middle(y.collect()) - high / 2.0,
                )
            });
            let lines = made.lines.into_iter();
            Ok(lines
                .map(|line| line.into_iter().map(|p| corner + p.to_vec2()).collect())
                .collect())
        })?;
        let (flat_mm, finished_mm) = (made.flat_mm, made.finished_mm);
        let smocking = Smocking {
            piece,
            lines,
            flat_mm,
            finished_mm,
        };
        edit(eval, |design, at| {
            let index = design.smocked.len().to_string();
            design.set_source(Kind::Smocking, &index, at);
            design.smocked.push(smocking.clone());
            Ok(())
        })?;
        let operation = Operation::Smock(smocking);
        Ok(ItemValue::new(Item::Smocked {
            step: Step { operation, note },
            flat_mm,
            finished_mm,
        }))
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

    /// Fills the work with fiber, or with something that has a form of its own, such as a cushion pad.
    fn stuff<'v>(
        through: Value<'v>,
        what: String,
        #[starlark(require = named, default = NoneOr::None)] size: NoneOr<Pair<'v>>,
        #[starlark(require = named)] note: Option<String>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let size = size.into_option();
        let size = size.map(|s| point(s, "the size")).transpose()?;
        if size.is_some_and(|s| s.x.min(s.y) <= 0.0) {
            bail!("the size has to be more than 0");
        }
        let operation = Operation::Stuff {
            what,
            through: way_in(through, eval)?,
            size_mm: size.map(|s| [s.x, s.y]),
        };
        Ok(ItemValue::step(operation, note))
    }

    fn manual(text: String) -> anyhow::Result<ItemValue> {
        Ok(ItemValue::step(Operation::Manual, Some(text)))
    }
}
