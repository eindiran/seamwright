//! The functions that a design file calls. docs/language.md describes them to authors.
#![expect(
    clippy::too_many_arguments,
    clippy::unnecessary_wraps,
    reason = "starlark_module needs fallible functions, and authors pass long lists by name"
)]

use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::{Context, anyhow, bail};
use seamwright_kernel::{DartPlan, DartTip, EdgeShape, corner_angles, insert_darts, unfold};
use seamwright_model::{
    Caught, Construction, Curve, Dart, Design, Edge, EdgeName, EdgeRun, Face, Finish, Kind, Layer,
    Material, Operation, Origin, Panel, Piece, Point, Quantity, Relation, Requirement, Seam,
    SeamKind, SourceSpan, Sourced, Target, Unknown, WarpWeft,
};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::dict::UnpackDictEntries;
use starlark::values::list_or_tuple::UnpackListOrTuple;
use starlark::values::none::{NoneOr, NoneType};
use starlark::values::tuple::UnpackTuple;
use starlark::values::{Heap, UnpackValue, Value};

use crate::draft::Draft;
use crate::item::{
    EdgePart, EdgeRef, Item, ItemValue, PathShape, PieceRef, Place, RESERVED_EDGE_NAMES, Shape,
    dart_seam,
};
use crate::number::{Dimension, Number};
use crate::source_span;

type Pair<'v> = (Value<'v>, Value<'v>);

/// Changes the design under construction, with the position of the call being evaluated.
pub(crate) fn edit<T>(
    eval: &Evaluator<'_, '_, '_>,
    change: impl FnOnce(&mut Design, Option<SourceSpan>) -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    let at = eval.call_stack_top_location().as_ref().map(source_span);
    let draft = eval
        .extra
        .and_then(|extra| extra.downcast_ref::<Draft>())
        .expect("evaluate() sets the draft before it runs a file");
    change(&mut draft.design.borrow_mut(), at)
}

pub(crate) fn insert<T>(
    map: &mut BTreeMap<String, T>,
    kind: &str,
    name: &str,
    value: T,
) -> anyhow::Result<()> {
    if name.is_empty() {
        bail!("a {kind} needs a name");
    }
    if map.contains_key(name) {
        bail!("there already is a {kind} named \"{name}\"");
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
        x_mm: length(value.0, &format!("x of {what}"))?,
        y_mm: length(value.1, &format!("y of {what}"))?,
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

/// Edges of pieces, from one edge or a list of them.
fn piece_edges(value: Value<'_>) -> anyhow::Result<Vec<(PieceRef, EdgeRef)>> {
    let mut out = Vec::new();
    for value in one_or_many(value) {
        let item = ItemValue::of(value).ok_or_else(|| wrong(value, "an edge of a piece"))?;
        let Item::Edge(edge) = &*item else {
            return Err(wrong(value, "an edge of a piece"));
        };
        let Some(piece) = &edge.piece else {
            bail!(
                "{}.{} is an edge of a panel. Use the same edge of a piece() cut from it",
                edge.panel,
                edge.name
            );
        };
        out.push((piece.clone(), edge.clone()));
    }
    Ok(out)
}

fn edge_refs(value: Value<'_>) -> anyhow::Result<Vec<EdgeRef>> {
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
    let names = |(piece, edge): (PieceRef, EdgeRef)| {
        let name = move |part: EdgePart| EdgeName {
            piece: piece.name.clone(),
            edge: part.edge,
        };
        edge.parts.into_iter().map(name)
    };
    Ok(piece_edges(value)?.into_iter().flat_map(names).collect())
}

pub(crate) fn seam_name(value: Value<'_>) -> anyhow::Result<String> {
    if let Some(name) = value.unpack_str() {
        return Ok(name.to_owned());
    }
    match ItemValue::of(value).as_deref() {
        Some(Item::Seam(name)) => Ok(name.clone()),
        _ => Err(wrong(value, "a seam or the name of one")),
    }
}

pub(crate) fn target(value: Value<'_>) -> anyhow::Result<Target> {
    if let Some(item) = ItemValue::of(value) {
        match &*item {
            Item::Piece { piece, .. } => {
                return Ok(Target::Piece {
                    piece: piece.name.clone(),
                });
            }
            Item::Edge(_) | Item::TrimEnd { .. } => {
                return Ok(Target::Edges {
                    edges: whole_edges(value)?,
                });
            }
            _ => {}
        }
    }
    let seam =
        seam_name(value).map_err(|_| wrong(value, "a seam, a piece, or an edge of a piece"))?;
    Ok(Target::Seam { seam })
}

fn origin(value: Value<'_>) -> anyhow::Result<Origin> {
    match ItemValue::of(value).as_deref() {
        Some(Item::Origin(origin)) => Ok(origin.clone()),
        _ => Err(wrong(
            value,
            "given_by(), measured_from(), or assumed_from()",
        )),
    }
}

/// A material property: one number or a pair, with its own origin or the material's.
fn property(
    value: Option<Value<'_>>,
    default: &Origin,
    dimension: Dimension,
    what: &str,
) -> anyhow::Result<Option<(Vec<f64>, Origin)>> {
    let Some(value) = value.filter(|v| !v.is_none()) else {
        return Ok(None);
    };
    let item = ItemValue::of(value);
    let (numbers, origin) = if let Some(Item::Sourced { values, origin }) = item.as_deref() {
        (values.clone(), origin.clone())
    } else {
        let numbers: anyhow::Result<Vec<_>> =
            one_or_many(value).into_iter().map(Number::read).collect();
        (
            numbers.with_context(|| format!("in {what}"))?,
            default.clone(),
        )
    };
    let mut out = Vec::new();
    for number in numbers {
        if number.dimension != dimension {
            bail!("{what} is {number}, which has the wrong unit");
        }
        out.push(number.to_quantity()?.value);
    }
    Ok(Some((out, origin)))
}

fn single(found: Option<(Vec<f64>, Origin)>, what: &str) -> anyhow::Result<Option<Sourced<f64>>> {
    match found {
        None => Ok(None),
        Some((values, origin)) if values.len() == 1 => Ok(Some(Sourced {
            value: values[0],
            origin,
        })),
        Some(_) => bail!("{what} takes one number"),
    }
}

fn warp_weft(
    found: Option<(Vec<f64>, Origin)>,
    what: &str,
) -> anyhow::Result<Option<Sourced<WarpWeft>>> {
    let Some((values, origin)) = found else {
        return Ok(None);
    };
    let value = match values[..] {
        [both] => WarpWeft {
            warp: both,
            weft: both,
        },
        [warp, weft] => WarpWeft { warp, weft },
        _ => bail!("{what} takes one number, or a pair of (warp, weft)"),
    };
    Ok(Some(Sourced { value, origin }))
}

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
    let draft = eval.extra.and_then(|extra| extra.downcast_ref::<Draft>());
    let Some(trial) = draft.and_then(|d| d.trial.as_ref()) else {
        return Ok(None);
    };
    let value = trial.iter().find(|(known, _)| known == name);
    let (_, value) = value.with_context(|| {
        format!("free(\"{name}\") is reached only for some values of another unknown")
    })?;
    Ok(Some(*value))
}

fn input<'v>(
    eval: &Evaluator<'v, '_, '_>,
    name: &str,
    value: Value<'v>,
    origin: Origin,
) -> anyhow::Result<Value<'v>> {
    let quantity = Number::read(value)?.to_quantity()?;
    edit(eval, |design, _| {
        insert(
            &mut design.inputs,
            "input",
            name,
            Sourced {
                value: quantity,
                origin,
            },
        )
    })?;
    Ok(value)
}

fn add_finishes(
    eval: &Evaluator<'_, '_, '_>,
    edges: Value<'_>,
    finish: Finish,
) -> anyhow::Result<NoneType> {
    for EdgeName { piece, edge } in whole_edges(edges)? {
        edit(eval, |design, _| {
            let finishes = design.pieces.get_mut(&piece).map(|p| &mut p.finishes);
            let finishes = finishes.with_context(|| format!("there is no piece \"{piece}\""))?;
            if finishes.insert(edge.clone(), finish).is_some() {
                bail!(
                    "{piece}.{edge} already has a finish. An edge has one, wherever no seam covers it: split the edge at a point for two"
                );
            }
            Ok(())
        })?;
    }
    Ok(NoneType)
}

/// The parts of an edge in the order in which a layer of a seam passes them.
fn runs(edge: EdgeRef, is_reversed: impl Fn(bool) -> bool) -> Vec<EdgeRun> {
    let Some(piece) = edge.piece else {
        return Vec::new();
    };
    let run = |part: EdgePart| EdgeRun {
        piece: piece.name.clone(),
        edge: part.edge,
        start: part.start,
        end: part.end,
    };
    let mut runs: Vec<EdgeRun> = edge.parts.into_iter().map(run).collect();
    if is_reversed(piece.mirrored) {
        runs.reverse();
    }
    runs
}

/// A layer as an author wrote it, with its edges in the order given.
struct WrittenLayer {
    edges: Vec<EdgeRef>,
    face: Face,
    ease: f64,
    allowance_mm: f64,
}

impl WrittenLayer {
    fn new(
        value: Value<'_>,
        index: usize,
        kind: SeamKind,
        default_allowance: Option<f64>,
    ) -> anyhow::Result<Self> {
        let (edges, face, ease, own_allowance) = match ItemValue::of(value).as_deref() {
            Some(Item::Layer {
                edges,
                face,
                ease,
                allowance_mm,
            }) => (edges.clone(), *face, *ease, *allowance_mm),
            _ => (edge_refs(value)?, None, 0.0, None),
        };
        let allowance_mm = own_allowance
            .or(default_allowance)
            .context("give the seam an allowance, such as allowance = 10 * mm")?;
        Ok(Self {
            edges,
            // Right sides together, unless the author says otherwise. A lapped seam is sewn from
            // the right side, with every layer facing up.
            face: face.unwrap_or(match (index, kind) {
                (0, _) | (_, SeamKind::Lapped) => Face::Up,
                _ => Face::Down,
            }),
            ease,
            allowance_mm,
        })
    }

    /// How many neighbors in the list share a corner where the seam goes from one to the next.
    /// `backward` is for a seam that is listed from its other end.
    fn joined(&self, design: &Design, index: usize, kind: SeamKind, backward: bool) -> usize {
        let ends = |edge: &EdgeRef| -> Option<[String; 2]> {
            let piece = edge.piece.as_ref()?;
            let edges = &design.panels.get(&edge.panel)?.edges;
            let (first, last) = (edge.parts.first()?, edge.parts.last()?);
            let ends = [
                edges.get(&first.edge)?.from.clone(),
                edges.get(&last.edge)?.to.clone(),
            ];
            let is_reversed = kind.reverses(index, self.face, piece.mirrored) != backward;
            let [from, to] = ends;
            Some(if is_reversed { [to, from] } else { [from, to] })
        };
        let is_joined = |pair: &&[EdgeRef]| {
            let piece = |edge: &EdgeRef| edge.piece.as_ref().map(|p| p.name.clone());
            let corners = (ends(&pair[0]), ends(&pair[1]));
            piece(&pair[0]) == piece(&pair[1])
                && matches!(corners, (Some([_, end]), Some([start, _])) if end == start)
        };
        self.edges.windows(2).filter(is_joined).count()
    }

    fn into_layer(self, index: usize, kind: SeamKind) -> Layer {
        let is_reversed = |mirrored| kind.reverses(index, self.face, mirrored);
        Layer {
            runs: self
                .edges
                .into_iter()
                .flat_map(|e| runs(e, is_reversed))
                .collect(),
            face: self.face,
            ease_ratio: 1.0 + self.ease,
            allowance_mm: self.allowance_mm,
        }
    }
}

/// A circular arc as one cubic, which is within 0.03 percent of the radius up to a quarter turn.
fn arc_curve(from: Point, to: Point, radius_mm: f64) -> anyhow::Result<Curve> {
    let (dx, dy) = (to.x_mm - from.x_mm, to.y_mm - from.y_mm);
    let chord = dx.hypot(dy);
    let widest = radius_mm.abs() * std::f64::consts::SQRT_2;
    if chord < 1e-9 || chord > widest * (1.0 + 1e-9) {
        bail!(
            "the ends of the arc are {chord:.1} mm apart. A radius of {:.1} mm reaches {widest:.1} mm in a quarter circle: use a larger radius, or two arcs",
            radius_mm.abs()
        );
    }
    let half_turn = (chord / (2.0 * radius_mm)).clamp(-1.0, 1.0).asin();
    let reach = 4.0 / 3.0 * (half_turn / 2.0).tan() * radius_mm;
    let along = dy.atan2(dx);
    let step = |angle: f64| (reach * angle.cos(), reach * angle.sin());
    let (start, end) = (step(along - half_turn), step(along + half_turn));
    Ok(Curve::Cubic {
        control_1: Point {
            x_mm: from.x_mm + start.0,
            y_mm: from.y_mm + start.1,
        },
        control_2: Point {
            x_mm: to.x_mm - end.0,
            y_mm: to.y_mm - end.1,
        },
    })
}

/// What a design file can ask about a panel that is ready.
fn shape_of(panel: &Panel) -> Shape {
    let length = |name: &String| {
        // An edge to an unknown point is reported by the structure check, with a better message.
        let shape = panel.edges.get(name).and_then(|e| EdgeShape::new(panel, e));
        (name.clone(), shape.map_or(0.0, |s| s.length_mm))
    };
    let points = panel.points.iter();
    Shape {
        edges: panel.outline.iter().map(length).collect(),
        chains: panel.chains.clone(),
        darts: panel.darts.keys().cloned().collect(),
        corners: corner_angles(panel),
        points: points.map(|(n, p)| (n.clone(), (p.x_mm, p.y_mm))).collect(),
    }
}

fn dart_plan(panel: &Panel, name: String, value: Value<'_>) -> anyhow::Result<DartPlan> {
    let item = ItemValue::of(value);
    let Some(Item::Dart {
        edge,
        at,
        width_mm,
        tip,
    }) = item.as_deref()
    else {
        return Err(wrong(value, "a dart()")).with_context(|| format!("in dart \"{name}\""));
    };
    let at = match at {
        Place::Fraction(share) => *share,
        Place::Millimeters(mm) => {
            let shape = panel.edges.get(edge).and_then(|e| EdgeShape::new(panel, e));
            shape.map_or(0.5, |s| mm / s.length_mm)
        }
    };
    Ok(DartPlan {
        name,
        edge: edge.clone(),
        at,
        width_mm: *width_mm,
        tip: *tip,
    })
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

/// The end of a strap, with its middle at a place on a seam of this length.
fn caught_end(value: Value<'_>, at: Value<'_>, seam_mm: f64) -> anyhow::Result<Caught> {
    let item = ItemValue::of(value);
    let Some(Item::TrimEnd { trim, end }) = item.as_deref() else {
        return Err(wrong(
            value,
            "an end of a strap or cord, such as handle.start",
        ));
    };
    let at = match place(at, "the place on the seam")? {
        Place::Fraction(share) => share,
        Place::Millimeters(mm) => mm / seam_mm.max(1e-9),
    };
    Ok(Caught {
        trim: trim.clone(),
        end: *end,
        at,
    })
}

/// The seam between the legs of a dart. The fabric outside the legs is folded and stays, so there
/// is no allowance.
fn sewn_shut(piece: &str, legs: &[String; 2]) -> Seam {
    let layer = |leg: &String, face| Layer {
        runs: vec![EdgeRun::whole(piece, leg)],
        face,
        ease_ratio: 1.0,
        allowance_mm: 0.0,
    };
    Seam {
        kind: SeamKind::Dart,
        layers: vec![layer(&legs[0], Face::Up), layer(&legs[1], Face::Down)],
        opening: None,
        caught: Vec::new(),
    }
}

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
    /// Grams per square meter, held as grams per square millimeter.
    const gsm: Number = Number::new(1e-6, Dimension::AREAL_MASS);
    const pct: f64 = 0.01;

    fn design<'v>(name: &str, eval: &mut Evaluator<'v, '_, '_>) -> anyhow::Result<NoneType> {
        edit(eval, |design, _| {
            name.clone_into(&mut design.name);
            Ok(NoneType)
        })
    }

    fn given<'v>(
        name: &str,
        value: Value<'v>,
        #[starlark(require = named)] source: String,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Value<'v>> {
        input(eval, name, value, Origin::Given { source })
    }

    fn measured<'v>(
        name: &str,
        value: Value<'v>,
        #[starlark(require = named)] source: String,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Value<'v>> {
        input(eval, name, value, Origin::Measured { source })
    }

    fn assumed<'v>(
        name: &str,
        value: Value<'v>,
        #[starlark(require = named)] reason: String,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Value<'v>> {
        input(eval, name, value, Origin::Assumed { reason })
    }

    fn given_by(source: String) -> anyhow::Result<ItemValue> {
        Ok(ItemValue::new(Item::Origin(Origin::Given { source })))
    }

    fn measured_from(source: String) -> anyhow::Result<ItemValue> {
        Ok(ItemValue::new(Item::Origin(Origin::Measured { source })))
    }

    fn assumed_from(reason: String) -> anyhow::Result<ItemValue> {
        Ok(ItemValue::new(Item::Origin(Origin::Assumed { reason })))
    }

    fn sourced<'v>(value: Value<'v>, origin: Value<'v>) -> anyhow::Result<ItemValue> {
        let values: anyhow::Result<Vec<_>> =
            one_or_many(value).into_iter().map(Number::read).collect();
        Ok(ItemValue::new(Item::Sourced {
            values: values?,
            origin: self::origin(origin)?,
        }))
    }

    fn material<'v>(
        name: &str,
        #[starlark(require = named)] construction: &str,
        #[starlark(require = named)] origin: Value<'v>,
        #[starlark(require = named)] mass: Option<Value<'v>>,
        #[starlark(require = named)] thickness: Option<Value<'v>>,
        #[starlark(require = named)] usable_width: Option<Value<'v>>,
        #[starlark(require = named)] shrinkage: Option<Value<'v>>,
        #[starlark(require = named)] stretch: Option<Value<'v>>,
        #[starlark(require = named, default = false)] one_way: bool,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let origin = &self::origin(origin)?;
        let material = Material {
            construction: match construction {
                "woven" => Construction::Woven,
                "knit" => Construction::Knit,
                "nonwoven" => Construction::Nonwoven,
                "leather" => Construction::Leather,
                other => bail!(
                    "construction is \"{other}\", but has to be woven, knit, nonwoven, or leather"
                ),
            },
            mass_g_per_m2: single(
                property(mass, origin, Dimension::AREAL_MASS, "mass")?,
                "mass",
            )?,
            thickness_mm: single(
                property(thickness, origin, Dimension::LENGTH, "thickness")?,
                "thickness",
            )?,
            usable_width_mm: single(
                property(usable_width, origin, Dimension::LENGTH, "usable_width")?,
                "usable_width",
            )?,
            shrinkage: warp_weft(
                property(shrinkage, origin, Dimension::NONE, "shrinkage")?,
                "shrinkage",
            )?,
            stretch: warp_weft(
                property(stretch, origin, Dimension::NONE, "stretch")?,
                "stretch",
            )?,
            one_way,
        };
        edit(eval, |design, at| {
            insert(&mut design.materials, "material", name, material)?;
            design.set_source(Kind::Material, name, at);
            Ok(ItemValue::new(Item::Material(name.to_owned())))
        })
    }

    fn line(from: String, to: String) -> anyhow::Result<ItemValue> {
        Ok(ItemValue::new(Item::Path {
            from,
            to,
            shape: PathShape::Known(Curve::Line),
        }))
    }

    /// A cubic Bezier from one named point to another, with two control points in between.
    fn curve<'v>(
        from: String,
        control_1: Pair<'v>,
        control_2: Pair<'v>,
        to: String,
    ) -> anyhow::Result<ItemValue> {
        let curve = Curve::Cubic {
            control_1: point(control_1, "the first control point")?,
            control_2: point(control_2, "the second control point")?,
        };
        Ok(ItemValue::new(Item::Path {
            from,
            to,
            shape: PathShape::Known(curve),
        }))
    }

    /// A wedge on an edge that is sewn shut, for a panel's `darts`.
    fn dart<'v>(
        edge: String,
        #[starlark(require = named)] at: Value<'v>,
        #[starlark(require = named)] width: Value<'v>,
        #[starlark(require = named)] depth: Option<Value<'v>>,
        #[starlark(require = named, default = NoneOr::None)] tip: NoneOr<Pair<'v>>,
    ) -> anyhow::Result<ItemValue> {
        let positive = |value, what: &str| match length(value, what)? {
            mm if mm > 0.0 => Ok(mm),
            mm => bail!("{what} is {mm} mm, but has to be more than 0"),
        };
        let at = place(at, "at")?;
        let tip = match (depth.filter(|v| !v.is_none()), tip.into_option()) {
            (Some(depth), None) => DartTip::Deep(positive(depth, "the depth of a dart")?),
            (None, Some(tip)) => DartTip::At(point(tip, "the tip of a dart")?),
            _ => bail!("give a dart either a depth or a tip"),
        };
        let width_mm = positive(width, "the width of a dart")?;
        Ok(ItemValue::new(Item::Dart {
            edge,
            at,
            width_mm,
            tip,
        }))
    }

    /// Part of a circle, up to a quarter of it.
    fn arc<'v>(
        from: String,
        to: String,
        #[starlark(require = named)] radius: Value<'v>,
    ) -> anyhow::Result<ItemValue> {
        let radius_mm = length(radius, "the radius")?;
        let shape = PathShape::Arc { radius_mm };
        Ok(ItemValue::new(Item::Path { from, to, shape }))
    }

    fn panel<'v>(
        name: &str,
        #[starlark(require = named)] fabric: Value<'v>,
        #[starlark(require = named)] points: UnpackDictEntries<String, Pair<'v>>,
        #[starlark(require = named)] edges: UnpackDictEntries<String, Value<'v>>,
        #[starlark(require = named, default = UnpackDictEntries::default())]
        marks: UnpackDictEntries<String, Value<'v>>,
        #[starlark(require = named, default = UnpackDictEntries::default())]
        darts: UnpackDictEntries<String, Value<'v>>,
        #[starlark(require = named, default = NoneOr::None)] fold: NoneOr<&str>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let item = ItemValue::of(fabric);
        let Some(Item::Material(material)) = item.as_deref() else {
            return Err(wrong(fabric, "a material() as the fabric"));
        };
        let mut panel = Panel {
            material: material.clone(),
            points: BTreeMap::new(),
            edges: BTreeMap::new(),
            outline: Vec::new(),
            marks: BTreeMap::new(),
            darts: BTreeMap::new(),
            fold_x_mm: None,
            chains: BTreeMap::new(),
        };
        for (key, value) in points.entries {
            let at = point(value, &format!("point \"{key}\""))?;
            panel.points.insert(key, at);
        }
        for (key, value) in edges.entries {
            if RESERVED_EDGE_NAMES.contains(&key.as_str()) {
                bail!(
                    "an edge cannot be named \"{key}\", because that already means something on a panel"
                );
            }
            let item = ItemValue::of(value);
            let Some(Item::Path { from, to, shape }) = item.as_deref() else {
                return Err(wrong(value, "a line() or curve()"))
                    .with_context(|| format!("in edge \"{key}\""));
            };
            let curve = match shape {
                PathShape::Known(curve) => *curve,
                PathShape::Arc { radius_mm } => {
                    match (panel.points.get(from), panel.points.get(to)) {
                        (Some(a), Some(b)) => arc_curve(*a, *b, *radius_mm)
                            .with_context(|| format!("in edge \"{key}\""))?,
                        // The structure check reports the missing point.
                        _ => Curve::Line,
                    }
                }
            };
            let edge = Edge {
                from: from.clone(),
                to: to.clone(),
                curve,
            };
            panel.outline.push(key.clone());
            panel.edges.insert(key, edge);
        }
        for (key, value) in marks.entries {
            let what = format!("mark \"{key}\"");
            // A pair of lengths is a place, and a list of pairs is a line.
            let mark = if let Some(pair) = Pair::unpack_value(value).ok().flatten()
                && Number::read(pair.0).is_ok()
            {
                vec![point(pair, &what)?]
            } else {
                let pairs = UnpackListOrTuple::<Pair>::unpack_value(value)
                    .ok()
                    .flatten();
                let pairs = pairs
                    .ok_or_else(|| wrong(value, "a place (x, y), or a list of them for a line"));
                let points = pairs
                    .with_context(|| format!("in {what}"))?
                    .items
                    .into_iter();
                points
                    .map(|pair| point(pair, &what))
                    .collect::<anyhow::Result<_>>()?
            };
            panel.marks.insert(key, mark);
        }
        let plans = darts.entries.into_iter();
        let plans: Vec<DartPlan> = plans
            .map(|(key, value)| dart_plan(&panel, key, value))
            .collect::<anyhow::Result<_>>()?;
        insert_darts(&mut panel, &plans).map_err(anyhow::Error::msg)?;
        if let Some(edge) = fold.into_option() {
            panel = unfold(&panel, edge).map_err(anyhow::Error::msg)?;
        }
        let shape = Arc::new(shape_of(&panel));
        edit(eval, |design, at| {
            insert(&mut design.panels, "panel", name, panel)?;
            design.set_source(Kind::Panel, name, at);
            Ok(ItemValue::new(Item::Panel {
                name: name.to_owned(),
                shape,
            }))
        })
    }

    fn piece<'v>(
        name: &str,
        panel: Value<'v>,
        #[starlark(require = named, default = false)] mirrored: bool,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let item = ItemValue::of(panel);
        let Some(Item::Panel { name: panel, shape }) = item.as_deref() else {
            return Err(wrong(panel, "a panel()"));
        };
        edit(eval, |design, at| {
            let piece = Piece {
                panel: panel.clone(),
                mirrored,
                finishes: BTreeMap::new(),
            };
            insert(&mut design.pieces, "piece", name, piece)?;
            design.set_source(Kind::Piece, name, at.clone());
            let darts = design.panels.get(panel).map(|p| p.darts.clone());
            for (dart, Dart { legs, .. }) in darts.unwrap_or_default() {
                let seam = dart_seam(name, &dart);
                insert(&mut design.seams, "seam", &seam, sewn_shut(name, &legs))?;
                design.set_source(Kind::Seam, &seam, at.clone());
            }
            Ok(ItemValue::new(Item::Piece {
                piece: PieceRef {
                    name: name.to_owned(),
                    mirrored,
                },
                panel: panel.clone(),
                shape: Arc::clone(shape),
            }))
        })
    }

    /// One layer of a seam, when it needs more than its edges.
    fn layer<'v>(
        edges: Value<'v>,
        #[starlark(require = named)] face: Option<&str>,
        #[starlark(require = named)] ease: Option<Value<'v>>,
        #[starlark(require = named)] allowance: Option<Value<'v>>,
    ) -> anyhow::Result<ItemValue> {
        Ok(ItemValue::new(Item::Layer {
            edges: edge_refs(edges)?,
            face: match face {
                None => None,
                Some("up") => Some(Face::Up),
                Some("down") => Some(Face::Down),
                Some(other) => bail!("face is \"{other}\", but has to be up or down"),
            },
            ease: ease.map_or(Ok(0.0), |e| Number::expect(e, Dimension::NONE, "ease"))?,
            allowance_mm: allowance.map(self::allowance).transpose()?,
        }))
    }

    fn seam<'v>(
        name: &str,
        #[starlark(args)] layers: UnpackTuple<Value<'v>>,
        #[starlark(require = named)] allowance: Option<Value<'v>>,
        #[starlark(require = named, default = "plain")] kind: &str,
        #[starlark(require = named, default = NoneOr::None)] opening: NoneOr<Pair<'v>>,
        #[starlark(require = named, default = UnpackListOrTuple::default())]
        caught: UnpackListOrTuple<Pair<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let default_allowance = allowance.map(self::allowance).transpose()?;
        let kind = match kind {
            "plain" => SeamKind::Plain,
            "french" => SeamKind::French,
            "flat_felled" => SeamKind::FlatFelled,
            "lapped" => SeamKind::Lapped,
            "bound" => SeamKind::Bound,
            other => bail!(
                "kind is \"{other}\", but has to be plain, french, flat_felled, lapped, or bound"
            ),
        };
        let written: anyhow::Result<Vec<WrittenLayer>> = layers
            .items
            .into_iter()
            .enumerate()
            .map(|(i, value)| WrittenLayer::new(value, i, kind, default_allowance))
            .collect();
        let mut written = written.with_context(|| format!("in seam \"{name}\""))?;
        let fraction = |v| Number::expect(v, Dimension::NONE, "an end of the opening");
        let mut opening = match opening.into_option() {
            Some((start, end)) => Some((fraction(start)?, fraction(end)?)),
            None => None,
        };
        if opening.is_some_and(|(start, end)| start <= 0.0 && end >= 1.0) {
            bail!(
                "the opening of seam \"{name}\" is the whole seam, which leaves nothing to sew. Give the edges a finish instead"
            );
        }
        let total: f64 = written
            .first()
            .map_or(0.0, |l| l.edges.iter().map(EdgeRef::length_mm).sum());
        let mut caught: Vec<Caught> = caught
            .items
            .into_iter()
            .map(|(end, at)| caught_end(end, at, total))
            .collect::<anyhow::Result<_>>()
            .with_context(|| format!("in seam \"{name}\""))?;
        edit(eval, |design, _| {
            // A seam is the same from either end. The model has it in the direction of the first
            // layer's outline.
            let joined = |backward| -> usize {
                let layers = written.iter().enumerate();
                layers
                    .map(|(i, layer)| layer.joined(design, i, kind, backward))
                    .sum()
            };
            if joined(true) > joined(false) {
                for layer in &mut written {
                    layer.edges.reverse();
                }
                opening = opening.map(|(start, end)| (1.0 - end, 1.0 - start));
                for end in &mut caught {
                    end.at = 1.0 - end.at;
                }
            }
            Ok(())
        })?;
        let layers = written.into_iter().enumerate();
        let seam = Seam {
            kind,
            layers: layers.map(|(i, layer)| layer.into_layer(i, kind)).collect(),
            opening,
            caught,
        };
        edit(eval, |design, at| {
            insert(&mut design.seams, "seam", name, seam)?;
            design.set_source(Kind::Seam, name, at);
            Ok(ItemValue::new(Item::Seam(name.to_owned())))
        })
    }

    fn hem<'v>(
        edges: Value<'v>,
        #[starlark(require = named)] depth: Value<'v>,
        #[starlark(require = named, default = 2)] folds: u32,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        let depth_mm = length(depth, "the depth of a hem")?;
        if depth_mm <= 0.0 || folds == 0 {
            bail!("a hem needs a depth of more than 0, and at least one fold");
        }
        add_finishes(eval, edges, Finish::Hem { depth_mm, folds })
    }

    fn finish<'v>(
        edges: Value<'v>,
        kind: &str,
        #[starlark(require = named)] allowance: Option<Value<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        let allowance_mm = allowance.map_or(Ok(0.0), self::allowance)?;
        let finish = match kind {
            "raw" => Finish::Raw { allowance_mm },
            "serged" => Finish::Serged { allowance_mm },
            "bound" => Finish::Bound,
            other => bail!(
                "the finish is \"{other}\", but has to be raw, serged, or bound. For a fold, use hem()"
            ),
        };
        add_finishes(eval, edges, finish)
    }

    fn sew<'v>(
        seam: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
    ) -> anyhow::Result<ItemValue> {
        Ok(ItemValue::step(
            Operation::Sew {
                seam: seam_name(seam)?,
            },
            note,
        ))
    }

    fn close<'v>(
        seam: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
    ) -> anyhow::Result<ItemValue> {
        Ok(ItemValue::step(
            Operation::Close {
                seam: seam_name(seam)?,
            },
            note,
        ))
    }

    fn turn<'v>(
        through: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
    ) -> anyhow::Result<ItemValue> {
        Ok(ItemValue::step(
            Operation::Turn {
                through: target(through)?,
            },
            note,
        ))
    }

    fn press<'v>(
        on: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
    ) -> anyhow::Result<ItemValue> {
        Ok(ItemValue::step(
            Operation::Press {
                target: target(on)?,
            },
            note,
        ))
    }

    fn topstitch<'v>(
        on: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
    ) -> anyhow::Result<ItemValue> {
        Ok(ItemValue::step(
            Operation::Topstitch {
                target: target(on)?,
            },
            note,
        ))
    }

    /// Works the finish that one edge has.
    fn work<'v>(
        edge: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
    ) -> anyhow::Result<ItemValue> {
        match target(edge)? {
            Target::Edges { edges } => Ok(ItemValue::step(Operation::Finish { edges }, note)),
            _ => Err(wrong(edge, "one edge of a piece")),
        }
    }

    fn fuse<'v>(
        piece: Value<'v>,
        #[starlark(require = named)] onto: Value<'v>,
        #[starlark(require = named)] note: Option<String>,
    ) -> anyhow::Result<ItemValue> {
        let (Target::Piece { piece }, Target::Piece { piece: onto }) =
            (target(piece)?, target(onto)?)
        else {
            bail!("fuse() takes two pieces");
        };
        Ok(ItemValue::step(Operation::Fuse { piece, onto }, note))
    }

    fn manual(note: String) -> anyhow::Result<ItemValue> {
        Ok(ItemValue::step(Operation::Manual, Some(note)))
    }

    /// Adds to the order of work. A second call continues where the first one stopped.
    fn steps<'v>(
        steps: UnpackListOrTuple<Value<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        for value in steps.items {
            let item = ItemValue::of(value);
            let Some(Item::Step(step)) = item.as_deref() else {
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

    fn require<'v>(
        name: &str,
        value: Value<'v>,
        #[starlark(require = named)] equals: Option<Value<'v>>,
        #[starlark(require = named)] at_least: Option<Value<'v>>,
        #[starlark(require = named)] at_most: Option<Value<'v>>,
        #[starlark(require = named)] within: Option<Value<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        let found = condition(name, value, [equals, at_least, at_most], within)?;
        edit(eval, |design, at| {
            if design.requirements.iter().any(|r| r.name == name) {
                bail!("there already is a requirement named \"{name}\"");
            }
            design.set_source(Kind::Requirement, name, at);
            design.requirements.push(found);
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
        let found = condition(name, value, [equals, at_least, at_most], within)?;
        edit(eval, |design, at| {
            if design.preferences.iter().any(|r| r.name == name) {
                bail!("there already is a preference named \"{name}\"");
            }
            design.set_source(Kind::Preference, name, at);
            design.preferences.push(found);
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
        let number = Number::read(start)?;
        let quantity = number.to_quantity()?;
        // The solver works in the unit of the report, so a fabric weight is scaled here.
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
            if design.unknowns.iter().any(|u| u.name == name) {
                bail!("there already is an unknown named \"{name}\"");
            }
            let value = trial_value(eval, name)?.unwrap_or(quantity.value);
            design.set_source(Kind::Unknown, name, at);
            design.unknowns.push(Unknown {
                name: name.to_owned(),
                value: Quantity {
                    value,
                    unit: quantity.unit,
                },
                start: quantity.value,
                low: limits.map(|l| l.0),
                high: limits.map(|l| l.1),
            });
            Ok(value)
        })?;
        let scale = if number.dimension == Dimension::AREAL_MASS {
            1e-6
        } else {
            1.0
        };
        Ok(Number::new(value * scale, number.dimension).alloc(eval.heap()))
    }

    /// The combined length of edges.
    fn total_length<'v>(edges: Value<'v>) -> anyhow::Result<Number> {
        let mut total = 0.0;
        for value in one_or_many(edges) {
            match ItemValue::of(value).as_deref() {
                Some(Item::Edge(edge)) => total += edge.length_mm(),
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

    /// A number as text, such as fmt(width, "cm", 1).
    fn fmt<'v>(
        value: Value<'v>,
        unit: &str,
        #[starlark(default = 1)] digits: u32,
    ) -> anyhow::Result<String> {
        let (scale, dimension) = match unit {
            "mm" => (1.0, Dimension::LENGTH),
            "cm" => (10.0, Dimension::LENGTH),
            "inch" => (25.4, Dimension::LENGTH),
            "deg" => (1.0, Dimension::ANGLE),
            "pct" => (0.01, Dimension::NONE),
            other => bail!("the unit is \"{other}\", but has to be mm, cm, inch, deg, or pct"),
        };
        let number = Number::expect(value, dimension, "the number")? / scale;
        Ok(format!("{number:.*} {unit}", digits.min(9) as usize))
    }

    fn sqrt<'v>(value: Value<'v>, heap: Heap<'v>) -> anyhow::Result<Value<'v>> {
        let number = Number::read(value)?;
        let Dimension(length, angle, mass) = number.dimension;
        if number.value < 0.0 || length % 2 != 0 || angle % 2 != 0 || mass % 2 != 0 {
            bail!("sqrt() needs a plain number or an area that is not negative, but got {number}");
        }
        let dimension = Dimension(length / 2, angle / 2, mass / 2);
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
