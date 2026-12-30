//! What the design functions return: references to things that the design now has.
#![expect(
    unsafe_code,
    reason = "starlark's ProvidesStaticType derive writes an unsafe impl, and nothing here adds one"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use allocative::Allocative;
use anyhow::anyhow;
use seamwright_core::{
    Curve, DartTip, Face, Material, Operation, Step, Stitching, Toward, Trim, TrimEnd, ZipSide,
    Zipper,
};
use starlark::any::ProvidesStaticType;
use starlark::environment::{Methods, MethodsBuilder, MethodsStatic};
use starlark::eval::Evaluator;
use starlark::values::{Heap, NoSerialize, StarlarkValue, Value, ValueLike, starlark_value};
use starlark::{starlark_module, starlark_simple_value};

use crate::args::{edit, mistake};
use crate::bends::Bend;
use crate::number::{Dimension, Number};
use crate::outline::Stretch;
use crate::places::{FromEdge, Spot};
use crate::rims::OnRim;

/// Names that a panel's edges cannot have, because they already mean something on a panel,
/// a piece, or an edge.
pub(crate) const RESERVED_EDGE_NAMES: [&str; 9] = [
    "name", "length", "part", "at", "edge", "corner", "distance", "darts", "pleats",
];

/// A piece that is cut from a panel.
#[derive(Debug, Clone)]
pub(crate) struct PieceRef {
    pub name: String,
    pub mirrored: bool,
}

/// An edge of a panel, or of one piece cut from it.
#[derive(Debug, Clone)]
pub(crate) struct EdgeRef {
    pub panel: String,
    pub piece: Option<PieceRef>,
    pub name: String,
    /// In outline order. There are several where darts or a fold have split the edge.
    pub parts: Vec<EdgePart>,
}

#[derive(Debug, Clone)]
pub(crate) struct EdgePart {
    pub edge: String,
    /// As fractions of the edge.
    pub start: f64,
    pub end: f64,
    /// Of the part between `start` and `end`.
    pub length_mm: f64,
}

impl EdgeRef {
    pub fn length_mm(&self) -> f64 {
        self.parts.iter().map(|p| p.length_mm).sum()
    }

    /// The part between two fractions of the length. Fractions outside 0 to 1 stay, for the
    /// structure check to report.
    fn between(&self, start: f64, end: f64) -> Self {
        /// Shorter than anything that is sewn. Rounding would leave such slivers.
        const SLIVER_MM: f64 = 1e-6;
        let cut = |part: &EdgePart, low: f64, high: f64| {
            let whole = part.end - part.start;
            EdgePart {
                edge: part.edge.clone(),
                start: part.start + low * whole,
                end: part.start + high * whole,
                length_mm: part.length_mm * (high - low),
            }
        };
        let parts = if let [only] = &self.parts[..] {
            vec![cut(only, start, end)]
        } else {
            let (total, last) = (self.length_mm(), self.parts.len() - 1);
            let mut walked = 0.0;
            let mut parts = Vec::new();
            for (i, part) in self.parts.iter().enumerate() {
                let share = |fraction: f64| (fraction * total - walked) / part.length_mm;
                let low = if i == 0 {
                    share(start)
                } else {
                    share(start).max(0.0)
                };
                let high = if i == last {
                    share(end)
                } else {
                    share(end).min(1.0)
                };
                walked += part.length_mm;
                if (high - low) * part.length_mm > SLIVER_MM {
                    parts.push(cut(part, low, high));
                }
            }
            parts
        };
        Self {
            parts,
            ..self.clone()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PathShape {
    Known(Curve),
    /// Part of a circle, which needs the ends' positions. A positive radius bulges out of a
    /// counterclockwise outline.
    Arc {
        radius_mm: f64,
    },
    /// Part of a circle, by how far it rises over the straight line between its ends.
    Bulge {
        rise_mm: f64,
    },
    /// Its directions can depend on its neighbors.
    Bend(Bend),
}

/// A property of a material, for a design to calculate with.
fn property<'v>(material: &Material, name: &str, heap: Heap<'v>) -> Option<Value<'v>> {
    let length = |mm: f64| heap.alloc(Number::new(mm, Dimension::LENGTH));
    match name {
        "stretch" => material.stretch.map(|s| heap.alloc((s.warp, s.weft))),
        "usable_width" => material.usable_width_mm.map(length),
        "thickness" => material.thickness_mm.map(length),
        _ => None,
    }
}

/// A place on an edge, from its first point.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Place {
    Fraction(f64),
    Millimeters(f64),
}

/// What a design file can ask a panel about.
#[derive(Debug, Default)]
pub(crate) struct Shape {
    /// Edge names with their lengths in millimeters.
    pub edges: Vec<(String, f64)>,
    /// Names for edges that darts or a fold have split, with their parts.
    pub chains: BTreeMap<String, Vec<String>>,
    /// The edges that darts and pleats fold away.
    pub legs: BTreeSet<String>,
    pub darts: Vec<String>,
    /// One name for each pleat, also when it has two ends.
    pub pleats: Vec<String>,
    /// Point names with the angle inside the panel, in degrees.
    pub corners: Vec<(String, f64)>,
    /// Point names with x and y in millimeters.
    pub points: Vec<(String, (f64, f64))>,
}

#[derive(Debug)]
pub(crate) enum Item {
    Material {
        name: String,
        material: Material,
    },
    Panel {
        name: String,
        shape: Arc<Shape>,
        /// For the pieces that name no fabric of their own.
        material: Option<String>,
    },
    Piece {
        piece: PieceRef,
        panel: String,
        shape: Arc<Shape>,
    },
    Edge(EdgeRef),
    /// The edges around an opening of the work.
    Rim(Vec<OnRim>),
    /// A place on an edge.
    Spot(Spot),
    /// A place beside an edge.
    FromEdge(FromEdge),
    Seam(String),
    /// A strap or cord.
    Trim {
        name: String,
        trim: Trim,
    },
    TrimEnd {
        trim: String,
        end: TrimEnd,
    },
    Zipper {
        name: String,
        zipper: Zipper,
    },
    /// One of the long sides of a zip.
    ZipSide {
        zipper: String,
        side: ZipSide,
        allowance_mm: f64,
    },
    /// A line or curve between two named points of a panel that is being made.
    Path {
        from: String,
        to: String,
        shape: PathShape,
    },
    /// An edge of an outline that is drawn as a path.
    Stretch(Stretch),
    /// A dart of a panel that is being made.
    Dart {
        edge: String,
        at: Place,
        width_mm: f64,
        tip: DartTip,
        is_straight: bool,
    },
    /// A pleat of a panel that is being made.
    Pleat {
        edge: String,
        at: Place,
        depth_mm: f64,
        to: Option<String>,
        toward: Toward,
    },
    Layer {
        edges: Vec<EdgeRef>,
        /// The piece, for a layer that is one with all its edges.
        whole: Option<ItemValue>,
        face: Option<Face>,
        ease: f64,
        allowance_mm: Option<f64>,
    },
    Step(Step),
    /// A step that draws a part of a piece together, with the size of that part.
    Smocked {
        step: Step,
        flat_mm: [f64; 2],
        finished_mm: [f64; 2],
    },
    /// A closure, or one of its halves by its number.
    Closure {
        name: String,
        half: Option<usize>,
    },
    /// Parallel rows of stitching.
    Rows(Stitching),
    /// The size that the file runs for, with its measurements.
    Size {
        name: String,
        values: Vec<(String, Measure)>,
    },
}

/// A measurement of the current size.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Measure {
    /// How many there are, which `range()` takes.
    Count(i32),
    Number(Number),
}

/// The name of the seam that sews a dart shut.
pub(crate) fn dart_seam(piece: &str, dart: &str) -> String {
    format!("{piece}.{dart}")
}

#[derive(Debug, Clone, ProvidesStaticType, NoSerialize, Allocative)]
pub(crate) struct ItemValue(#[allocative(skip)] pub Arc<Item>);
starlark_simple_value!(ItemValue);

impl ItemValue {
    pub fn as_edge(&self) -> Option<EdgeRef> {
        match &*self.0 {
            Item::Edge(edge) => Some(edge.clone()),
            _ => None,
        }
    }

    fn edge_names(&self) -> Vec<&str> {
        let (Item::Panel { shape, .. } | Item::Piece { shape, .. }) = &*self.0 else {
            return Vec::new();
        };
        shape.edges.iter().map(|(name, _)| name.as_str()).collect()
    }

    /// The edges of a piece one after the other, counterclockwise as its panel is drawn, or the other way
    /// around. The first one is the one after those that are left out.
    pub fn around(&self, left_out: &[String], is_backward: bool) -> anyhow::Result<Vec<Self>> {
        let (Item::Panel { shape, .. } | Item::Piece { shape, .. }) = &*self.0 else {
            return Ok(Vec::new());
        };
        // An edge that a dart or a fold splits is one, by the name that its author gave it.
        let whole = |name: &String| {
            let chains = shape.chains.iter().filter(|(_, parts)| {
                let place = |edge: &String| shape.edges.iter().position(|(n, _)| n == edge);
                let count = shape.edges.len();
                let (Some(at), Some(first), Some(last)) = (
                    place(name),
                    parts.first().and_then(place),
                    parts.last().and_then(place),
                ) else {
                    return false;
                };
                (at + count - first) % count <= (last + count - first) % count
            });
            let longest = chains.max_by_key(|(_, parts)| parts.len());
            longest.map_or(name, |(chain, _)| chain).clone()
        };
        let seen = shape.edges.iter().filter(|(e, _)| !shape.legs.contains(e));
        let mut names: Vec<String> = seen.map(|(name, _)| whole(name)).collect();
        names.dedup();
        if names.len() > 1 && names.first() == names.last() {
            names.pop();
        }
        for name in left_out {
            if !names.contains(name) {
                let known = names.join(", ");
                anyhow::bail!("{self} has no edge \"{name}\". It has {known}");
            }
        }
        // From the edge after the last one that is left out.
        let count = names.len();
        let is_out = |i: usize| left_out.contains(&names[i % count]);
        let start = (0..count).find(|i| is_out(i + count - 1) && !is_out(*i));
        let start = start.unwrap_or(0);
        let mut kept: Vec<String> = (start..start + count)
            .filter(|i| !is_out(*i))
            .map(|i| names[i % count].clone())
            .collect();
        if is_backward {
            // Without a gap, the first one stays the first.
            let fixed = usize::from(left_out.is_empty());
            kept[fixed..].reverse();
        }
        Ok(kept.iter().filter_map(|name| self.edge(name)).collect())
    }

    pub fn new(item: Item) -> Self {
        Self(Arc::new(item))
    }

    pub fn step(operation: Operation, note: Option<String>) -> Self {
        Self::new(Item::Step(Step { operation, note }))
    }

    pub fn of(value: Value<'_>) -> Option<Arc<Item>> {
        value.downcast_ref::<Self>().map(|v| Arc::clone(&v.0))
    }

    /// As [`Self::edge`], and tells which edges there are instead.
    pub fn known_edge(&self, name: &str) -> anyhow::Result<Self> {
        self.edge(name).ok_or_else(|| {
            let edges = self.edge_names().join(", ");
            anyhow!("{self} has no edge \"{name}\". It has {edges}")
        })
    }

    pub fn edge(&self, edge: &str) -> Option<Self> {
        let (panel, piece, shape) = match &*self.0 {
            Item::Panel { name, shape, .. } => (name, None, shape),
            Item::Piece {
                piece,
                panel,
                shape,
            } => (panel, Some(piece.clone()), shape),
            _ => return None,
        };
        let part = |edge: &String| {
            let (_, length_mm) = shape.edges.iter().find(|(name, _)| name == edge)?;
            Some(EdgePart {
                edge: edge.clone(),
                start: 0.0,
                end: 1.0,
                length_mm: *length_mm,
            })
        };
        let name = edge.to_owned();
        let parts: Option<Vec<EdgePart>> = match shape.chains.get(edge) {
            Some(chain) => chain.iter().map(part).collect(),
            None => part(&name).map(|p| vec![p]),
        };
        Some(Self::new(Item::Edge(EdgeRef {
            panel: panel.clone(),
            piece,
            name,
            parts: parts?,
        })))
    }
}

impl fmt::Display for ItemValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &*self.0 {
            Item::Material { name, .. } => write!(f, "material \"{name}\""),
            Item::Panel { name, .. } => write!(f, "panel \"{name}\""),
            Item::Piece { piece, .. } => write!(f, "piece \"{}\"", piece.name),
            Item::Edge(e) => write!(
                f,
                "edge {}.{}",
                e.piece.as_ref().map_or(&e.panel, |p| &p.name),
                e.name
            ),
            Item::Rim(edges) => {
                let edges = edges
                    .iter()
                    .map(|e| Self::new(Item::Edge(e.edge.clone())).to_string());
                write!(f, "the rim of {}", edges.collect::<Vec<_>>().join(", "))
            }
            Item::Spot(spot) => {
                write!(f, "a place on {}", Self::new(Item::Edge(spot.edge.clone())))
            }
            Item::FromEdge(place) => write!(
                f,
                "a place {:.1} mm from {}",
                place.distance_mm,
                Self::new(Item::Edge(place.spot.edge.clone()))
            ),
            Item::Stretch(stretch) => write!(f, "go(\"{}\")", stretch.name),
            Item::Dart { edge, .. } => write!(f, "a dart on edge \"{edge}\""),
            Item::Pleat { edge, .. } => write!(f, "a pleat on edge \"{edge}\""),
            Item::Seam(name) => write!(f, "seam \"{name}\""),
            Item::Size { name, .. } => write!(f, "size \"{name}\""),
            Item::Trim { name, .. } => write!(f, "strap or cord \"{name}\""),
            Item::TrimEnd { trim, end } => write!(f, "{trim}.{}", end.edge()),
            Item::Zipper { name, .. } => write!(f, "zipper \"{name}\""),
            Item::ZipSide { zipper, side, .. } => write!(f, "{zipper}.{}", side.name()),
            Item::Path { from, to, .. } => write!(f, "line from \"{from}\" to \"{to}\""),
            Item::Layer { .. } => write!(f, "a seam layer"),
            Item::Step(_) => write!(f, "a step"),
            Item::Smocked { .. } => write!(f, "smocking"),
            Item::Closure { name, .. } => write!(f, "closure \"{name}\""),
            Item::Rows(_) => write!(f, "parallel rows of stitching"),
        }
    }
}

/// Darts and folds make names that the author did not write, so the error lists them.
fn no_point(item: &ItemValue, shape: &Shape, name: &str) -> anyhow::Error {
    let known: Vec<&str> = shape.points.iter().map(|(n, _)| n.as_str()).collect();
    anyhow!(
        "{item} has no point \"{name}\". Its points are {}",
        known.join(", ")
    )
}

#[starlark_module]
fn methods(builder: &mut MethodsBuilder) {
    /// An edge by name, for a name that is held in a variable.
    fn edge(this: &ItemValue, name: &str) -> anyhow::Result<ItemValue> {
        this.known_edge(name)
    }

    /// The angle inside the panel at one of its points. It is 180 where two edges run on smoothly.
    fn corner(this: &ItemValue, point: &str) -> anyhow::Result<Number> {
        let (Item::Panel { shape, .. } | Item::Piece { shape, .. }) = &*this.0 else {
            return Err(anyhow!(
                "corner() works on a panel or a piece, but this is {this}"
            ));
        };
        let found = shape.corners.iter().find(|(name, _)| name == point);
        let (_, angle) = found.ok_or_else(|| no_point(this, shape, point))?;
        Ok(Number::new(*angle, Dimension::ANGLE))
    }

    /// The straight distance between two points of a panel.
    fn distance(this: &ItemValue, a: &str, b: &str) -> anyhow::Result<Number> {
        let (Item::Panel { shape, .. } | Item::Piece { shape, .. }) = &*this.0 else {
            return Err(anyhow!(
                "distance() works on a panel or a piece, but this is {this}"
            ));
        };
        let point = |name: &str| {
            let found = shape.points.iter().find(|(known, _)| known == name);
            found
                .map(|(_, at)| *at)
                .ok_or_else(|| no_point(this, shape, name))
        };
        let ((ax, ay), (bx, by)) = (point(a)?, point(b)?);
        Ok(Number::new((bx - ax).hypot(by - ay), Dimension::LENGTH))
    }

    /// A place on an edge, at a distance or a share of its length from its first point.
    fn at<'v>(
        this: &ItemValue,
        place: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let Item::Edge(edge) = &*this.0 else {
            return Err(anyhow!("at() works on an edge, but this is {this}"));
        };
        let spot = Spot::new(edge, place)?;
        if !spot.is_on_edge() {
            let whole = edge.length_mm();
            let message = format!("{place} does not lie on {this}, which is {whole:.1} mm long");
            edit(eval, |design, at| mistake(design, at, message))?;
        }
        Ok(ItemValue::new(Item::Spot(spot)))
    }

    /// The part of an edge between two fractions of its length, from its first point.
    fn part<'v>(
        this: &ItemValue,
        start: Value<'v>,
        end: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<ItemValue> {
        let Item::Edge(edge) = &*this.0 else {
            return Err(anyhow!("part() works on an edge, but this is {this}"));
        };
        let start = Number::expect(
            start,
            Dimension::NONE,
            "the start of the part, as a share of the edge,",
        )?;
        let end = Number::expect(
            end,
            Dimension::NONE,
            "the end of the part, as a share of the edge,",
        )?;
        if !(start > -1e-9 && start < end && end < 1.0 + 1e-9) {
            let message = format!(
                "a part goes from a smaller to a larger fraction of the edge, both from 0 to 1, but this one goes from {start} to {end}"
            );
            edit(eval, |design, at| mistake(design, at, message))?;
        }
        Ok(ItemValue::new(Item::Edge(edge.between(start, end))))
    }
}

#[starlark_value(type = "item")]
impl<'v> StarlarkValue<'v> for ItemValue {
    fn get_methods() -> Option<&'static Methods> {
        static METHODS: MethodsStatic = MethodsStatic::new("item", methods);
        Some(METHODS.methods())
    }

    fn get_attr(&self, attribute: &str, heap: Heap<'v>) -> Option<Value<'v>> {
        let length = |mm| Some(heap.alloc(Number::new(mm, Dimension::LENGTH)));
        match (&*self.0, attribute) {
            (Item::Trim { trim, .. }, "width") => length(trim.width_mm),
            (Item::Trim { trim, .. }, "length") => length(trim.length_mm),
            (Item::Trim { name, .. }, "start" | "end") => {
                let end = if attribute == "start" {
                    TrimEnd::Start
                } else {
                    TrimEnd::End
                };
                let trim = name.clone();
                Some(heap.alloc(Self::new(Item::TrimEnd { trim, end })))
            }
            (Item::Zipper { zipper, .. }, "visible") => length(zipper.visible_mm()),
            (Item::Zipper { zipper, .. }, "allowance") => length(zipper.allowance_mm),
            (Item::Zipper { zipper, .. }, "width") => length(zipper.width_mm),
            (Item::Zipper { name, zipper }, "left" | "right") => {
                let side = if attribute == "left" {
                    ZipSide::Left
                } else {
                    ZipSide::Right
                };
                Some(heap.alloc(Self::new(Item::ZipSide {
                    zipper: name.clone(),
                    side,
                    allowance_mm: zipper.allowance_mm,
                })))
            }
            (
                Item::Material { name, .. }
                | Item::Panel { name, .. }
                | Item::Piece {
                    piece: PieceRef { name, .. },
                    ..
                }
                | Item::Seam(name)
                | Item::Trim { name, .. }
                | Item::Zipper { name, .. }
                | Item::Size { name, .. },
                "name",
            ) => Some(heap.alloc(name.as_str())),
            (Item::Size { values, .. }, _) => {
                let (_, value) = values.iter().find(|(name, _)| name == attribute)?;
                Some(match value {
                    Measure::Count(count) => heap.alloc(*count),
                    Measure::Number(number) => number.alloc(heap),
                })
            }
            (Item::Material { material, .. }, _) => property(material, attribute, heap),
            (Item::Piece { piece, shape, .. }, "darts" | "pleats") => {
                let list = if attribute == "darts" {
                    &shape.darts
                } else {
                    &shape.pleats
                };
                let seam = |dart: &String| Self::new(Item::Seam(dart_seam(&piece.name, dart)));
                let seams: Vec<Self> = list.iter().map(seam).collect();
                Some(heap.alloc(seams))
            }
            (Item::Edge(edge), "length") => {
                Some(heap.alloc(Number::new(edge.length_mm(), Dimension::LENGTH)))
            }
            (
                Item::Smocked {
                    flat_mm,
                    finished_mm,
                    ..
                },
                _,
            ) => match attribute {
                "width" => length(finished_mm[0]),
                "height" => length(finished_mm[1]),
                "flat_width" => length(flat_mm[0]),
                "flat_height" => length(flat_mm[1]),
                _ => None,
            },
            (Item::Closure { name, half: None }, "one" | "other") => {
                Some(heap.alloc(Self::new(Item::Closure {
                    name: name.clone(),
                    half: Some(usize::from(attribute == "other")),
                })))
            }
            (Item::Rim(edges), "edges") => {
                let edges = edges.iter().map(|e| Self::new(Item::Edge(e.edge.clone())));
                Some(heap.alloc(edges.collect::<Vec<_>>()))
            }
            (Item::Rim(edges), "length") => length(edges.iter().map(|e| e.edge.length_mm()).sum()),
            (Item::Edge(edge), "middle") => {
                Some(heap.alloc(Self::new(Item::Spot(Spot::middle(edge)))))
            }
            _ => self.edge(attribute).map(|edge| heap.alloc(edge)),
        }
    }

    fn dir_attr(&self) -> Vec<String> {
        match &*self.0 {
            Item::Panel { shape, .. } | Item::Piece { shape, .. } => {
                let names = shape.edges.iter().map(|(name, _)| name);
                let names = names.chain(shape.chains.keys()).cloned();
                names.chain(["name".to_owned()]).collect()
            }
            Item::Edge(_) => vec!["length".to_owned(), "middle".to_owned()],
            Item::Rim(_) => vec!["length".to_owned(), "edges".to_owned()],
            Item::Smocked { .. } => ["width", "height", "flat_width", "flat_height"]
                .map(str::to_owned)
                .to_vec(),
            Item::Closure { .. } => vec!["one".to_owned(), "other".to_owned()],
            Item::Trim { .. } => ["name", "width", "length", "start", "end"]
                .map(str::to_owned)
                .to_vec(),
            Item::Zipper { .. } => ["name", "left", "right", "visible", "allowance", "width"]
                .map(str::to_owned)
                .to_vec(),
            Item::Material { material, .. } => {
                let known = [
                    ("name", true),
                    ("stretch", material.stretch.is_some()),
                    ("usable_width", material.usable_width_mm.is_some()),
                    ("thickness", material.thickness_mm.is_some()),
                ];
                let known = known.into_iter().filter(|(_, is_known)| *is_known);
                known.map(|(name, _)| name.to_owned()).collect()
            }
            Item::Seam(_) => vec!["name".to_owned()],
            Item::Size { values, .. } => {
                let names = values.iter().map(|(name, _)| name.clone());
                names.chain(["name".to_owned()]).collect()
            }
            _ => Vec::new(),
        }
    }
}
