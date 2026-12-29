//! Fabrics, and the shapes that are cut from them.
#![expect(
    clippy::too_many_arguments,
    clippy::unnecessary_wraps,
    reason = "starlark_module needs fallible functions, and authors pass long lists by name"
)]

use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::{Context, bail};
use seamwright_core::{
    Construction, Curve, Dart, DartPlan, DartTip, Edge, EdgeRun, EdgeShape, Face, Kind, Layer,
    Material, Panel, Piece, PleatPlan, Point, Seam, SeamKind, Toward, WarpWeft, corner_angles,
    insert_darts, pleat, unfold,
};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::dict::UnpackDictEntries;
use starlark::values::list_or_tuple::UnpackListOrTuple;
use starlark::values::none::NoneOr;
use starlark::values::{UnpackValue, Value};

use crate::args::{
    Pair, edit, insert, length, material_name, one_or_many, place, point, positive, texts, wrong,
};
use crate::number::{Dimension, Number};
use crate::scope::named;
use crate::value::{
    Item, ItemValue, PathShape, PieceRef, Place, RESERVED_EDGE_NAMES, Shape, dart_seam,
};

/// A color as on a web page, such as "#4f7f3a".
fn rgb(text: &str) -> anyhow::Result<[u8; 3]> {
    let digits = text
        .strip_prefix('#')
        .filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()));
    let byte = |i: usize| u8::from_str_radix(&digits?[i..i + 2], 16).ok();
    match [byte(0), byte(2), byte(4)] {
        [Some(red), Some(green), Some(blue)] => Ok([red, green, blue]),
        _ => bail!("color is \"{text}\", but has to be like \"#4f7f3a\""),
    }
}

/// How much a fabric gives along the grain and across it, from one number or a pair.
fn stretch(value: Value<'_>) -> anyhow::Result<WarpWeft> {
    let share = |value| match Number::expect(value, Dimension::NONE, "stretch")? {
        share if (0.0..=3.0).contains(&share) => Ok(share),
        share => {
            bail!("stretch is {share}, but has to be a fraction from 0 to 3, such as 25 * pct")
        }
    };
    match one_or_many(value)[..] {
        [both] => Ok(WarpWeft {
            warp: share(both)?,
            weft: share(both)?,
        }),
        [warp, weft] => Ok(WarpWeft {
            warp: share(warp)?,
            weft: share(weft)?,
        }),
        _ => bail!("stretch takes one number, or a pair (along the grain, across it)"),
    }
}

/// A circular arc as one cubic, which is within 0.03 percent of the radius up to a quarter turn.
fn arc_curve(from: Point, to: Point, radius_mm: f64) -> anyhow::Result<Curve> {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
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
            x: from.x + start.0,
            y: from.y + start.1,
        },
        control_2: Point {
            x: to.x - end.0,
            y: to.y - end.1,
        },
    })
}

/// True for a pleat, and for one of the two ends of a pleat that runs across.
fn is_first_end((name, dart): &(&String, &Dart)) -> bool {
    let partner = dart.pleat.as_ref().map(|p| &p.partner);
    partner.is_some_and(|partner| partner.as_ref().is_none_or(|p| *name < p))
}

/// What a design file can ask about a panel that is ready.
fn shape_of(panel: &Panel) -> Shape {
    let length = |name: &String| {
        // An edge to an unknown point is reported by the structure check, with a better message.
        let shape = panel.edges.get(name).and_then(|e| EdgeShape::new(panel, e));
        (name.clone(), shape.map_or(0.0, |s| s.length_mm))
    };
    let points = panel.points.iter();
    // A marked place can be measured from like a point.
    let marks = panel
        .marks
        .iter()
        .filter_map(|(name, mark)| match mark[..] {
            [p] if !panel.points.contains_key(name) => Some((name.clone(), (p.x, p.y))),
            _ => None,
        });
    Shape {
        edges: panel.outline.iter().map(length).collect(),
        chains: panel.chains.clone(),
        legs: panel.darts.values().flat_map(|d| d.legs.clone()).collect(),
        darts: panel
            .darts
            .iter()
            .filter(|(_, d)| d.pleat.is_none())
            .map(|(n, _)| n.clone())
            .collect(),
        pleats: panel
            .darts
            .iter()
            .filter(is_first_end)
            .map(|(n, _)| n.clone())
            .collect(),
        corners: corner_angles(panel),
        points: points
            .map(|(n, p)| (n.clone(), (p.x, p.y)))
            .chain(marks)
            .collect(),
    }
}

/// A place on an edge as a fraction of its length.
fn fraction_of(panel: &Panel, edge: &str, at: Place) -> f64 {
    match at {
        Place::Fraction(share) => share,
        Place::Millimeters(mm) => {
            let shape = panel.edges.get(edge).and_then(|e| EdgeShape::new(panel, e));
            shape.map_or(0.5, |s| mm / s.length_mm)
        }
    }
}

fn pleat_plan(panel: &Panel, name: String, value: Value<'_>) -> anyhow::Result<PleatPlan> {
    let item = ItemValue::of(value);
    let Some(Item::Pleat {
        edge,
        at,
        depth_mm,
        to,
        toward,
    }) = item.as_deref()
    else {
        return Err(wrong(value, "a pleat()")).with_context(|| format!("in pleat \"{name}\""));
    };
    Ok(PleatPlan {
        name,
        at: fraction_of(panel, edge, *at),
        edge: edge.clone(),
        depth_mm: *depth_mm,
        to: to.clone(),
        toward: *toward,
    })
}

fn dart_plan(panel: &Panel, name: String, value: Value<'_>) -> anyhow::Result<DartPlan> {
    let item = ItemValue::of(value);
    let Some(Item::Dart {
        edge,
        at,
        width_mm,
        tip,
        is_straight,
    }) = item.as_deref()
    else {
        return Err(wrong(value, "a dart()")).with_context(|| format!("in dart \"{name}\""));
    };
    let at = fraction_of(panel, edge, *at);
    Ok(DartPlan {
        name,
        edge: edge.clone(),
        at,
        width_mm: *width_mm,
        tip: tip.clone(),
        is_straight: *is_straight,
    })
}

/// The seam between the legs of a dart. The fabric outside the legs is folded and stays, so there
/// is no allowance.
fn sewn_shut(piece: &str, dart: &Dart) -> Seam {
    let legs = &dart.legs;
    let layer = |leg: &String, face| Layer {
        runs: vec![EdgeRun::whole(piece, leg)],
        face,
        ease_ratio: 1.0,
        allowance_mm: 0.0,
    };
    Seam {
        kind: if dart.pleat.is_some() {
            SeamKind::Pleat
        } else {
            SeamKind::Dart
        },
        layers: vec![layer(&legs[0], Face::Up), layer(&legs[1], Face::Down)],
        opening: None,
        open_for: None,
        caught: Vec::new(),
        zip: None,
    }
}

#[starlark_module]
pub(crate) fn functions(builder: &mut GlobalsBuilder) {
    fn material<'v>(
        name: &str,
        #[starlark(require = named)] construction: &str,
        #[starlark(require = named)] usable_width: Option<Value<'v>>,
        #[starlark(require = named)] thickness: Option<Value<'v>>,
        #[starlark(require = named)] stretch: Option<Value<'v>>,
        #[starlark(require = named, default = false)] one_way: bool,
        #[starlark(require = named)] color: Option<&str>,
        #[starlark(require = named)] assumed: Option<String>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let name = &named(eval, name);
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
            usable_width_mm: usable_width
                .map(|v| positive(v, "usable_width"))
                .transpose()?,
            thickness_mm: thickness.map(|v| positive(v, "thickness")).transpose()?,
            stretch: stretch.map(self::stretch).transpose()?,
            one_way,
            color: color.map(rgb).transpose()?,
        };
        edit(eval, |design, at| {
            design
                .assumptions
                .extend(assumed.map(|what| format!("{name}: {what}")));
            insert(&mut design.materials, "material", name, material.clone())?;
            design.set_source(Kind::Material, name, at);
            Ok(ItemValue::new(Item::Material {
                name: name.to_owned(),
                material,
            }))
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
        #[starlark(require = named, default = false)] straight: bool,
    ) -> anyhow::Result<ItemValue> {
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
            is_straight: straight,
        }))
    }

    /// Fabric that is folded onto itself at an edge, for a panel's `pleats`.
    fn pleat<'v>(
        edge: String,
        #[starlark(require = named)] at: Value<'v>,
        #[starlark(require = named)] depth: Value<'v>,
        #[starlark(require = named, default = NoneOr::None)] to: NoneOr<String>,
        #[starlark(require = named, default = "down")] toward: &str,
    ) -> anyhow::Result<ItemValue> {
        let depth_mm = length(depth, "the depth of a pleat")?;
        if depth_mm <= 0.0 {
            bail!("the depth of a pleat is {depth_mm} mm, but has to be more than 0");
        }
        Ok(ItemValue::new(Item::Pleat {
            edge,
            at: place(at, "at")?,
            depth_mm,
            to: to.into_option(),
            toward: match toward {
                "up" => Toward::Up,
                "down" => Toward::Down,
                "left" => Toward::Left,
                "right" => Toward::Right,
                other => bail!("toward is \"{other}\", but has to be up, down, left, or right"),
            },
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
        #[starlark(require = named, default = NoneOr::None)] fabric: NoneOr<Value<'v>>,
        #[starlark(require = named)] points: UnpackDictEntries<String, Pair<'v>>,
        #[starlark(require = named)] edges: UnpackDictEntries<String, Value<'v>>,
        #[starlark(require = named, default = UnpackDictEntries::default())]
        marks: UnpackDictEntries<String, Value<'v>>,
        #[starlark(require = named, default = UnpackDictEntries::default())]
        darts: UnpackDictEntries<String, Value<'v>>,
        #[starlark(require = named, default = UnpackDictEntries::default())]
        pleats: UnpackDictEntries<String, Value<'v>>,
        #[starlark(require = named, default = NoneOr::None)] fold: NoneOr<&str>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let name = &named(eval, name);
        let material = fabric.into_option().map(material_name).transpose()?;
        let mut panel = Panel {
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
        let mut plans: Vec<DartPlan> = plans
            .map(|(key, value)| dart_plan(&panel, key, value))
            .collect::<anyhow::Result<_>>()?;
        let fold = fold.into_option();
        for (key, value) in pleats.entries {
            let plan = pleat_plan(&panel, key, value)?;
            plans.extend(pleat(&panel, &plan, fold).map_err(anyhow::Error::msg)?);
        }
        insert_darts(&mut panel, &plans).map_err(anyhow::Error::msg)?;
        if let Some(edge) = fold {
            panel = unfold(&panel, edge).map_err(anyhow::Error::msg)?;
        }
        let shape = Arc::new(shape_of(&panel));
        edit(eval, |design, at| {
            insert(&mut design.panels, "panel", name, panel)?;
            design.set_source(Kind::Panel, name, at);
            Ok(ItemValue::new(Item::Panel {
                name: name.to_owned(),
                shape,
                material,
            }))
        })
    }

    fn piece<'v>(
        name: &str,
        panel: Value<'v>,
        #[starlark(default = NoneOr::None)] fabric: NoneOr<Value<'v>>,
        #[starlark(require = named, default = false)] mirrored: bool,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let name = &named(eval, name);
        let item = ItemValue::of(panel);
        let Some(Item::Panel {
            name: panel,
            shape,
            material,
        }) = item.as_deref()
        else {
            return Err(wrong(panel, "a panel()"));
        };
        let own = fabric.into_option().map(material_name).transpose()?;
        let material = own.or_else(|| material.clone()).with_context(|| {
            format!("panel \"{panel}\" has no fabric, so the piece needs one: piece(\"{name}\", ..., canvas)")
        })?;
        edit(eval, |design, at| {
            if design.trims.contains_key(name) {
                bail!("there already is a strap or cord named \"{name}\"");
            }
            let piece = Piece {
                panel: panel.clone(),
                material,
                mirrored,
                finishes: BTreeMap::new(),
            };
            insert(&mut design.pieces, "piece", name, piece)?;
            design.set_source(Kind::Piece, name, at.clone());
            let darts = design.panels.get(panel).map(|p| p.darts.clone());
            for (dart, taken_up) in darts.unwrap_or_default() {
                let seam = dart_seam(name, &dart);
                insert(&mut design.seams, "seam", &seam, sewn_shut(name, &taken_up))?;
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

    /// All edges of a piece, one after the other. `but` leaves out some, and the list starts after them.
    fn edges<'v>(
        piece: Value<'v>,
        #[starlark(require = named)] but: Option<Value<'v>>,
        #[starlark(require = named, default = false)] backward: bool,
    ) -> anyhow::Result<Vec<ItemValue>> {
        let item = ItemValue::of(piece).filter(|i| matches!(&**i, Item::Piece { .. }));
        let item = ItemValue(item.ok_or_else(|| wrong(piece, "a piece"))?);
        let left_out = match but {
            None => Vec::new(),
            Some(value) => texts(value, "the name of an edge")?,
        };
        item.around(&left_out, backward)
    }
}
