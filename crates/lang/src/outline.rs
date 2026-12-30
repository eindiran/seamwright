//! Outlines that are drawn as a path. Each edge says where it goes, and the points follow from that.
#![expect(clippy::too_many_arguments, reason = "authors pass long lists by name")]

use anyhow::{Context, bail};
use seamwright_core::{Curve, Point, Vec2};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::dict::UnpackDictEntries;
use starlark::values::list_or_tuple::UnpackListOrTuple;
use starlark::values::none::NoneOr;
use starlark::values::{UnpackValue, Value};

use crate::args::{Pair, length, material_name, one_or_many, place, point, positive, wrong};
use crate::bends::{Bend, Said};
use crate::number::{Dimension, Number};
use crate::panels::{Drawn, DrawnEdge};
use crate::value::{Item, ItemValue, PathShape, Place};

/// Along one axis: to a place, or by a way.
#[derive(Debug, Clone, Copy, Default)]
struct Move {
    to: Option<f64>,
    by: Option<f64>,
}

impl Move {
    fn from(self, here: f64) -> f64 {
        self.to.unwrap_or(here + self.by.unwrap_or(0.0))
    }

    fn is_none(self) -> bool {
        self.to.is_none() && self.by.is_none()
    }
}

/// Where an edge ends.
#[derive(Debug, Clone, Copy)]
enum Goal {
    To(Point),
    Moves(Move, Move),
    /// In a direction, for a distance.
    Along(Vec2, f64),
    /// In a direction, up to this x or this y.
    Until(Vec2, Move, Move),
}

/// What becomes of the corner at the end of an edge.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Corner {
    Sharp,
    Round(f64),
    /// Cut out by so much along this edge, and along the next one.
    CutOut([f64; 2]),
}

/// A piece out of the middle of an edge, or one that sticks out of it when the depth is negative.
#[derive(Debug, Clone, Copy)]
struct Notch {
    at: Place,
    width_mm: f64,
    depth_mm: f64,
}

/// An edge of a path.
#[derive(Debug, Clone)]
pub(crate) struct Stretch {
    pub name: String,
    goal: Option<Goal>,
    shape: PathShape,
    corner: Corner,
    notches: Vec<Notch>,
}

/// A part of the finished outline, from its own first point to that of the next part.
struct Part {
    edge: String,
    shape: PathShape,
    point: String,
    at: Point,
}

const LINE: PathShape = PathShape::Known(Curve::Line);

impl Goal {
    fn from(self, here: Point) -> anyhow::Result<Point> {
        Ok(match self {
            Self::To(there) => there,
            Self::Moves(x, y) => Point::new(x.from(here.x), y.from(here.y)),
            Self::Along(way, by) => here + way * by,
            Self::Until(way, x, y) => {
                let (left, speed) = match (x.to, y.to) {
                    (Some(x), _) => (x - here.x, way.x),
                    (_, Some(y)) => (y - here.y, way.y),
                    _ => (0.0, 0.0),
                };
                let by = left / speed;
                if speed.abs() < 1e-9 || by < 0.0 {
                    bail!("its angle does not lead there");
                }
                here + way * by
            }
        })
    }
}

impl Stretch {
    fn is_straight(&self) -> bool {
        self.shape == LINE
    }
}

/// Reads one notch, or a list of them.
fn notches(value: Value<'_>) -> anyhow::Result<Vec<Notch>> {
    let wanted = "a notch as (place, width, depth), or a list of them";
    let one = |value: Value<'_>| {
        let [at, width, depth] = one_or_many(value)[..] else {
            return Err(wrong(value, wanted));
        };
        let depth_mm = length(depth, "the depth of a notch")?;
        if depth_mm == 0.0 {
            bail!("the depth of a notch is 0. A negative one makes a tab");
        }
        Ok(Notch {
            at: place(at, "the place of a notch")?,
            width_mm: positive(width, "the width of a notch")?,
            depth_mm,
        })
    };
    let is_list = |value: Value<'_>| {
        UnpackListOrTuple::<Value>::unpack_value(value).is_ok_and(|l| l.is_some())
    };
    let all = one_or_many(value);
    if all.first().is_some_and(|first| is_list(*first)) {
        all.into_iter().map(one).collect()
    } else {
        Ok(vec![one(value)?])
    }
}

/// The path with its corners and notches worked out.
struct Path<'a> {
    stretches: Vec<&'a Stretch>,
    /// Where each edge starts, before its corners are cut.
    corners: Vec<Point>,
}

impl<'a> Path<'a> {
    fn new(stretches: Vec<&'a Stretch>, start: Point) -> anyhow::Result<Self> {
        /// Rounding in the calculations of an author stays below this.
        const CLOSED_MM: f64 = 0.01;
        if stretches.len() < 2 {
            bail!("an outline needs at least two edges");
        }
        let mut corners = vec![start];
        let last = stretches.len() - 1;
        for (i, stretch) in stretches.iter().enumerate() {
            let here = corners[i];
            let there = stretch.goal.map(|goal| goal.from(here)).transpose();
            let there = there.with_context(|| format!("in go(\"{}\")", stretch.name))?;
            match there {
                Some(there) if i < last => corners.push(there),
                Some(there) if there.distance(start) > CLOSED_MM => bail!(
                    "the path ends {:.1} mm from its start. The last edge, \"{}\", needs no end: it leads back to the start",
                    there.distance(start),
                    stretch.name
                ),
                None if i < last => bail!(
                    "go(\"{}\") says nothing about its end: give it to, x, y, up, down, left, right, or an angle. Only the last edge leads back to the start by itself",
                    stretch.name
                ),
                _ => {}
            }
        }
        Ok(Self { stretches, corners })
    }

    fn next(&self, i: usize) -> usize {
        (i + 1) % self.stretches.len()
    }

    fn name(&self, i: usize) -> &str {
        &self.stretches[i].name
    }

    /// The corner between an edge and the next one.
    fn between(&self, i: usize) -> String {
        format!("{}_{}", self.name(i), self.name(self.next(i)))
    }

    /// The straight way of an edge, and how long it is.
    fn way(&self, i: usize) -> (Vec2, f64) {
        let across = self.corners[self.next(i)] - self.corners[i];
        let long = across.hypot();
        (across / long.max(1e-9), long)
    }

    /// How much a corner takes away from the end of its edge, and from the start of the next one.
    fn taken(&self, i: usize) -> anyhow::Result<[f64; 2]> {
        let corner = self.stretches[i].corner;
        if corner == Corner::Sharp {
            return Ok([0.0; 2]);
        }
        for edge in [i, self.next(i)] {
            if !self.stretches[edge].is_straight() {
                bail!(
                    "the corner \"{}\" cannot be changed, because \"{}\" is a curve there",
                    self.between(i),
                    self.name(edge)
                );
            }
        }
        Ok(match corner {
            Corner::CutOut(taken) => taken,
            Corner::Round(radius) => [radius * (self.turn(i).abs() / 2.0).tan(); 2],
            Corner::Sharp => [0.0; 2],
        })
    }

    /// How far the outline turns at a corner, in radians. It is negative where it turns inward.
    fn turn(&self, i: usize) -> f64 {
        let (a, b) = (self.way(i).0, self.way(self.next(i)).0);
        a.cross(b).atan2(a.dot(b))
    }

    /// The parts that take the place of a corner.
    fn corner_parts(&self, i: usize, taken: [f64; 2]) -> anyhow::Result<Vec<Part>> {
        /// An arc of more is no good circle as one curve.
        const SHARPEST: f64 = 2.7;
        let name = self.between(i);
        let at = self.corners[self.next(i)];
        let (a, b) = (self.way(i).0, self.way(self.next(i)).0);
        let from = at - a * taken[0];
        let part = |edge: String, point: String, at: Point, shape: PathShape| Part {
            edge,
            shape,
            point,
            at,
        };
        Ok(match self.stretches[i].corner {
            Corner::Sharp => Vec::new(),
            Corner::Round(radius) => {
                let turn = self.turn(i).abs();
                if turn > SHARPEST {
                    bail!("the corner \"{name}\" is too sharp to be rounded");
                }
                let reach = 4.0 / 3.0 * (turn / 4.0).tan() * radius;
                let to = at + b * taken[1];
                let arc = PathShape::Known(Curve::Cubic {
                    control_1: from + a * reach,
                    control_2: to - b * reach,
                });
                vec![part(name.clone(), format!("{name}_1"), from, arc)]
            }
            Corner::CutOut(_) => {
                let inner = from + b * taken[1];
                vec![
                    part(format!("{name}_1"), format!("{name}_1"), from, LINE),
                    part(format!("{name}_2"), format!("{name}_in"), inner, LINE),
                ]
            }
        })
    }

    /// An edge between what its corners take away, with its notches.
    fn edge_parts(&self, i: usize, before: f64, after: f64) -> anyhow::Result<Vec<Part>> {
        const NONE_MM: f64 = 1e-6;
        let stretch = self.stretches[i];
        let name = &stretch.name;
        let (way, long) = self.way(i);
        let start = self.corners[i];
        let left = long - before - after;
        if left < -NONE_MM {
            bail!(
                "\"{name}\" is {long:.1} mm long, and its corners take {:.1} mm of it",
                before + after
            );
        }
        let previous = (i + self.stretches.len() - 1) % self.stretches.len();
        let corner = self.between(previous);
        let first = if before > 0.0 {
            format!("{corner}_2")
        } else {
            corner
        };
        if before + after > 0.0 && left < NONE_MM {
            // Two round corners meet.
            return Ok(Vec::new());
        }
        if stretch.notches.is_empty() {
            return Ok(vec![Part {
                edge: name.clone(),
                shape: stretch.shape,
                point: first,
                at: start + way * before,
            }]);
        }
        if !stretch.is_straight() {
            bail!("\"{name}\" is a curve, and only a straight edge can have a notch");
        }
        let inward = Vec2::new(-way.y, way.x);
        let mut spans: Vec<(f64, f64, f64)> = Vec::new();
        for notch in &stretch.notches {
            let at = match notch.at {
                Place::Fraction(share) => share * long,
                Place::Millimeters(mm) => mm,
            };
            let at = if at < 0.0 { at + long } else { at };
            let half = notch.width_mm / 2.0;
            spans.push((at - half, at + half, notch.depth_mm));
        }
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut reached = before;
        let mut parts = Vec::new();
        let mut point = first;
        for (k, (from, to, deep)) in spans.into_iter().enumerate() {
            let k = k + 1;
            if from <= reached || to >= long - after {
                bail!(
                    "a notch reaches from {from:.1} to {to:.1} mm of \"{name}\", over a corner or into the next notch"
                );
            }
            let mut add = |edge: String, point: String, along: f64, deep: f64| {
                parts.push(Part {
                    edge,
                    shape: LINE,
                    point,
                    at: start + way * along + inward * deep,
                });
            };
            add(format!("{name}_{k}"), point, reached, 0.0);
            for (what, along, deep) in [("in", from, 0.0), ("end", from, deep), ("out", to, deep)] {
                let edge = format!("{name}_{what}_{k}");
                add(edge.clone(), edge, along, deep);
            }
            point = format!("{name}_{}", k + 1);
            reached = to;
        }
        parts.push(Part {
            edge: format!("{name}_{}", stretch.notches.len() + 1),
            shape: LINE,
            point,
            at: start + way * reached,
        });
        Ok(parts)
    }

    fn parts(&self) -> anyhow::Result<Vec<Part>> {
        let count = self.stretches.len();
        let taken: Vec<[f64; 2]> = (0..count)
            .map(|i| self.taken(i))
            .collect::<anyhow::Result<_>>()?;
        let mut parts = Vec::new();
        for i in 0..count {
            let before = taken[(i + count - 1) % count][1];
            parts.extend(self.edge_parts(i, before, taken[i][0])?);
            parts.extend(self.corner_parts(i, taken[i])?);
        }
        Ok(parts)
    }
}

/// The direction and the end that `go()` is given, in one of the ways to say it.
#[derive(Clone, Copy)]
struct Ends<'v> {
    to: Option<Pair<'v>>,
    x: Option<Value<'v>>,
    y: Option<Value<'v>>,
    ways: [Option<Value<'v>>; 4],
    angle: Option<Value<'v>>,
    by: Option<Value<'v>>,
}

impl Ends<'_> {
    fn goal(self) -> anyhow::Result<Option<Goal>> {
        let read =
            |value: Option<Value<'_>>, what: &str| value.map(|v| length(v, what)).transpose();
        let along = |to, forth, back, names: [&str; 3]| -> anyhow::Result<Move> {
            let to = read(to, names[0])?;
            let by = match (read(forth, names[1])?, read(back, names[2])?) {
                (Some(_), Some(_)) => bail!("an edge goes {} or {}", names[1], names[2]),
                (Some(by), None) => Some(by),
                (None, back) => back.map(|by| -by),
            };
            if to.is_some() && by.is_some() {
                bail!(
                    "give {} as a place, or a way {} or {}",
                    names[0],
                    names[1],
                    names[2]
                );
            }
            Ok(Move { to, by })
        };
        let [right, left, up, down] = self.ways;
        let x = along(self.x, right, left, ["x", "right", "left"])?;
        let y = along(self.y, up, down, ["y", "up", "down"])?;
        let has_moves = !(x.is_none() && y.is_none());
        let by = read(self.by, "by")?;
        if let Some(to) = self.to {
            if has_moves || self.angle.is_some() || by.is_some() {
                bail!("to is the whole place where the edge ends, and needs nothing beside it");
            }
            return Ok(Some(Goal::To(point(to, "to")?)));
        }
        let Some(angle) = self.angle else {
            if by.is_some() {
                bail!(
                    "by is how far an edge goes at an angle. Without one, say right, left, up, or down"
                );
            }
            return Ok(has_moves.then_some(Goal::Moves(x, y)));
        };
        let angle = Number::expect(angle, Dimension::ANGLE, "angle")?;
        let way = Vec2::from_angle(angle.to_radians());
        Ok(Some(match (by, x.to, y.to) {
            (Some(by), None, None) if !has_moves => Goal::Along(way, by),
            (None, Some(_), None) if y.is_none() => Goal::Until(way, x, y),
            (None, None, Some(_)) if x.is_none() => Goal::Until(way, x, y),
            _ => bail!(
                "an edge at an angle goes by a distance, or up to an x or a y: give one of the three"
            ),
        }))
    }
}

#[starlark_module]
pub(crate) fn functions(builder: &mut GlobalsBuilder) {
    /// An edge of an outline, from where the last one ended.
    fn go<'v>(
        name: String,
        #[starlark(require = named)] to: Option<Pair<'v>>,
        #[starlark(require = named)] x: Option<Value<'v>>,
        #[starlark(require = named)] y: Option<Value<'v>>,
        #[starlark(require = named)] right: Option<Value<'v>>,
        #[starlark(require = named)] left: Option<Value<'v>>,
        #[starlark(require = named)] up: Option<Value<'v>>,
        #[starlark(require = named)] down: Option<Value<'v>>,
        #[starlark(require = named)] angle: Option<Value<'v>>,
        #[starlark(require = named)] by: Option<Value<'v>>,
        #[starlark(require = named)] leave: Option<Value<'v>>,
        #[starlark(require = named)] arrive: Option<Value<'v>>,
        #[starlark(require = named)] full: Option<Value<'v>>,
        #[starlark(require = named)] length: Option<Value<'v>>,
        #[starlark(require = named)] bulge: Option<Value<'v>>,
        #[starlark(require = named)] round: Option<Value<'v>>,
        #[starlark(require = named)] cut: Option<Value<'v>>,
        #[starlark(require = named)] notch: Option<Value<'v>>,
    ) -> anyhow::Result<ItemValue> {
        let ends = Ends {
            to,
            x,
            y,
            ways: [right, left, up, down],
            angle,
            by,
        };
        let said = Said {
            leave,
            arrive,
            full,
            length,
        };
        let within = || format!("in go(\"{name}\")");
        let goal = ends.goal().with_context(within)?;
        let shape = match (bulge, said.is_anything()) {
            (Some(_), true) => bail!(
                "{}: a bulge makes a part of a circle, which has no other directions and no other length",
                within()
            ),
            (Some(bulge), false) => PathShape::Bulge {
                rise_mm: self::length(bulge, "the bulge")?,
            },
            (None, true) => PathShape::Bend(Bend::read(said).with_context(within)?),
            (None, false) => LINE,
        };
        let corner = match (round, cut) {
            (Some(_), Some(_)) => bail!("{}: a corner is round, or cut out", within()),
            (Some(radius), None) => Corner::Round(positive(radius, "the radius of a corner")?),
            (None, Some(cut)) => Corner::CutOut(match one_or_many(cut)[..] {
                [both] => [positive(both, "cut")?; 2],
                [here, next] => [positive(here, "cut")?, positive(next, "cut")?],
                _ => {
                    return Err(wrong(
                        cut,
                        "a length to cut out, or one for each of the two edges",
                    ));
                }
            }),
            (None, None) => Corner::Sharp,
        };
        let notches = notch.map_or(Ok(Vec::new()), notches).with_context(within)?;
        Ok(ItemValue::new(Item::Stretch(Stretch {
            name,
            goal,
            shape,
            corner,
            notches,
        })))
    }

    /// A panel whose outline is drawn as a path of edges, counterclockwise.
    fn outline<'v>(
        name: &str,
        path: UnpackListOrTuple<Value<'v>>,
        #[starlark(require = named, default = NoneOr::None)] fabric: NoneOr<Value<'v>>,
        #[starlark(require = named)] start: Option<Pair<'v>>,
        #[starlark(require = named, default = UnpackDictEntries::default())]
        marks: UnpackDictEntries<String, Value<'v>>,
        #[starlark(require = named, default = UnpackDictEntries::default())]
        darts: UnpackDictEntries<String, Value<'v>>,
        #[starlark(require = named, default = UnpackDictEntries::default())]
        pleats: UnpackDictEntries<String, Value<'v>>,
        #[starlark(require = named, default = NoneOr::None)] fold: NoneOr<&str>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let material = fabric.into_option().map(material_name).transpose()?;
        let start = start.map_or(Ok(Point::ZERO), |at| point(at, "the start"))?;
        let items: Vec<_> = path.items.iter().map(|v| (*v, ItemValue::of(*v))).collect();
        let stretches = items.iter().map(|(value, item)| match item.as_deref() {
            Some(Item::Stretch(stretch)) => Ok(stretch),
            _ => Err(wrong(
                *value,
                "an edge of a path, such as go(\"hem\", right = 30 * cm)",
            )),
        });
        let stretches: Vec<&Stretch> = stretches.collect::<anyhow::Result<_>>()?;
        let parts = Path::new(stretches, start)?.parts()?;
        let count = parts.len();
        let edges = (0..count).map(|i| DrawnEdge {
            name: parts[i].edge.clone(),
            from: parts[i].point.clone(),
            to: parts[(i + 1) % count].point.clone(),
            shape: parts[i].shape,
        });
        let edges = edges.collect();
        let drawn = Drawn {
            material,
            points: parts.into_iter().map(|p| (p.point, p.at)).collect(),
            edges,
            marks: marks.entries,
            darts: darts.entries,
            pleats: pleats.entries,
            fold: fold.into_option(),
        };
        drawn.into_panel(name, eval)
    }
}
