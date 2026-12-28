//! What the design functions return: references to things that the design now has.
#![expect(
    unsafe_code,
    reason = "starlark's ProvidesStaticType derive writes an unsafe impl, and nothing here adds one"
)]

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use allocative::Allocative;
use anyhow::anyhow;
use seamwright_kernel::{DartTip, Toward};
use seamwright_model::{Curve, Face, Operation, Origin, Step, TrimEnd, ZipSide, Zipper};
use starlark::any::ProvidesStaticType;
use starlark::environment::{Methods, MethodsBuilder, MethodsStatic};
use starlark::starlark_module;
use starlark::starlark_simple_value;
use starlark::values::{Heap, NoSerialize, StarlarkValue, Value, ValueLike, starlark_value};

use crate::number::{Dimension, Number};

/// Names that a panel's edges cannot have, because they already mean something on a panel,
/// a piece, or an edge.
pub(crate) const RESERVED_EDGE_NAMES: [&str; 8] = [
    "name", "length", "part", "edge", "corner", "distance", "darts", "pleats",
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

#[derive(Debug, Clone, Copy)]
pub(crate) enum PathShape {
    Known(Curve),
    /// Part of a circle, which needs the ends' positions. A positive radius bulges out of a
    /// counterclockwise outline.
    Arc {
        radius_mm: f64,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct TrimRef {
    pub name: String,
    pub width_mm: f64,
    pub length_mm: f64,
    /// What it takes to make it. Nothing for a bought one.
    pub steps: Vec<Step>,
}

/// What is known about a material, for a design to calculate with.
#[derive(Debug, Clone, Default)]
pub(crate) struct MaterialFacts {
    /// Along the warp, and along the weft.
    pub stretch: Option<(f64, f64)>,
    pub shrinkage: Option<(f64, f64)>,
    pub width_mm: Option<f64>,
    pub thickness_mm: Option<f64>,
}

impl MaterialFacts {
    fn get<'v>(&self, name: &str, heap: Heap<'v>) -> Option<Value<'v>> {
        let length = |mm: f64| heap.alloc(Number::new(mm, Dimension::LENGTH));
        match name {
            "stretch" => self.stretch.map(|pair| heap.alloc(pair)),
            "shrinkage" => self.shrinkage.map(|pair| heap.alloc(pair)),
            "usable_width" => self.width_mm.map(length),
            "thickness" => self.thickness_mm.map(length),
            _ => None,
        }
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
        facts: MaterialFacts,
    },
    Panel {
        name: String,
        shape: Arc<Shape>,
    },
    Piece {
        piece: PieceRef,
        panel: String,
        shape: Arc<Shape>,
    },
    Edge(EdgeRef),
    Seam(String),
    /// A strap or cord.
    Trim(TrimRef),
    TrimEnd {
        trim: String,
        end: TrimEnd,
    },
    Bow {
        name: String,
        steps: Vec<Step>,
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
    Filling(String),
    /// A line or curve between two named points of a panel that is being made.
    Path {
        from: String,
        to: String,
        shape: PathShape,
    },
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
        face: Option<Face>,
        ease: f64,
        allowance_mm: Option<f64>,
    },
    Step(Step),
    Origin(Origin),
    /// The size that the file runs for, with its measurements.
    Size {
        name: String,
        values: Vec<(String, Number)>,
    },
    /// A measurement of the base size, with one step between all sizes or one for each two.
    Grade {
        at_base: Number,
        by: Vec<Number>,
        origin: Option<Origin>,
    },
    /// A number or a pair, with an origin of its own.
    Sourced {
        values: Vec<Number>,
        origin: Origin,
    },
}

/// The name of the seam that sews a dart shut.
pub(crate) fn dart_seam(piece: &str, dart: &str) -> String {
    format!("{piece}.{dart}")
}

#[derive(Debug, Clone, ProvidesStaticType, NoSerialize, Allocative)]
pub(crate) struct ItemValue(#[allocative(skip)] pub Arc<Item>);
starlark_simple_value!(ItemValue);

impl ItemValue {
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
        let mut names: Vec<String> = shape.edges.iter().map(|(name, _)| whole(name)).collect();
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

    fn edge(&self, edge: &str) -> Option<Self> {
        let (panel, piece, shape) = match &*self.0 {
            Item::Panel { name, shape } => (name, None, shape),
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
            Item::Dart { edge, .. } => write!(f, "a dart on edge \"{edge}\""),
            Item::Pleat { edge, .. } => write!(f, "a pleat on edge \"{edge}\""),
            Item::Seam(name) => write!(f, "seam \"{name}\""),
            Item::Size { name, .. } => write!(f, "size \"{name}\""),
            Item::Grade { at_base, .. } => write!(f, "a measurement graded from {at_base}"),
            Item::Trim(trim) => write!(f, "strap or cord \"{}\"", trim.name),
            Item::TrimEnd { trim, end } => write!(f, "{trim}.{}", end.edge()),
            Item::Bow { name, .. } => write!(f, "bow \"{name}\""),
            Item::Zipper { name, .. } => write!(f, "zipper \"{name}\""),
            Item::ZipSide { zipper, side, .. } => write!(f, "{zipper}.{}", side.name()),
            Item::Filling(name) => write!(f, "filling \"{name}\""),
            Item::Path { from, to, .. } => write!(f, "line from \"{from}\" to \"{to}\""),
            Item::Layer { .. } => write!(f, "a seam layer"),
            Item::Step(_) => write!(f, "a step"),
            Item::Origin(_) => write!(f, "an origin"),
            Item::Sourced { .. } => write!(f, "a sourced number"),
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
        this.edge(name)
            .ok_or_else(|| anyhow!("{this} has no edge \"{name}\""))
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

    /// The part of an edge between two fractions of its length, from its first point.
    fn part<'v>(this: &ItemValue, start: Value<'v>, end: Value<'v>) -> anyhow::Result<ItemValue> {
        let Item::Edge(edge) = &*this.0 else {
            return Err(anyhow!("part() works on an edge, but this is {this}"));
        };
        let start = Number::expect(start, Dimension::NONE, "the start of the part")?;
        let end = Number::expect(end, Dimension::NONE, "the end of the part")?;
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
        let steps = |steps: &[Step]| {
            let steps = steps.iter().map(|s| Self::new(Item::Step(s.clone())));
            heap.alloc(steps.collect::<Vec<Self>>())
        };
        let length = |mm| Some(heap.alloc(Number::new(mm, Dimension::LENGTH)));
        match (&*self.0, attribute) {
            (Item::Trim(trim), "name") => Some(heap.alloc(trim.name.as_str())),
            (Item::Trim(trim), "width") => length(trim.width_mm),
            (Item::Trim(trim), "length") => length(trim.length_mm),
            (Item::Trim(TrimRef { name, .. }), "start" | "end") => {
                let end = if attribute == "start" {
                    TrimEnd::Start
                } else {
                    TrimEnd::End
                };
                let trim = name.clone();
                Some(heap.alloc(Self::new(Item::TrimEnd { trim, end })))
            }
            (Item::Trim(TrimRef { steps: list, .. }) | Item::Bow { steps: list, .. }, "steps") => {
                Some(steps(list))
            }
            (Item::Bow { name, .. } | Item::Filling(name) | Item::Zipper { name, .. }, "name") => {
                Some(heap.alloc(name.as_str()))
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
                | Item::Size { name, .. },
                "name",
            ) => Some(heap.alloc(name.as_str())),
            (Item::Size { values, .. }, _) => {
                let (_, value) = values.iter().find(|(name, _)| name == attribute)?;
                Some(value.alloc(heap))
            }
            (Item::Material { facts, .. }, _) if attribute != "name" => facts.get(attribute, heap),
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
            Item::Edge(_) => vec!["length".to_owned()],
            Item::Trim(_) => ["name", "width", "length", "start", "end", "steps"]
                .map(str::to_owned)
                .to_vec(),
            Item::Bow { .. } => vec!["name".to_owned(), "steps".to_owned()],
            Item::Zipper { .. } => ["name", "left", "right", "visible", "allowance", "width"]
                .map(str::to_owned)
                .to_vec(),
            Item::Material { .. } => ["name", "stretch", "shrinkage", "usable_width", "thickness"]
                .map(str::to_owned)
                .to_vec(),
            Item::Seam(_) => vec!["name".to_owned()],
            Item::Size { values, .. } => {
                let names = values.iter().map(|(name, _)| name.clone());
                names.chain(["name".to_owned()]).collect()
            }
            _ => Vec::new(),
        }
    }
}
