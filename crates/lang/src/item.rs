//! What the design functions return: references to things that the design now has.
#![expect(
    unsafe_code,
    reason = "starlark's ProvidesStaticType derive writes an unsafe impl, and nothing here adds one"
)]

use std::fmt;
use std::sync::Arc;

use allocative::Allocative;
use anyhow::anyhow;
use seamwright_model::{Curve, EdgeRun, Face, Operation, Origin, Step};
use starlark::any::ProvidesStaticType;
use starlark::environment::{Methods, MethodsBuilder, MethodsStatic};
use starlark::starlark_module;
use starlark::starlark_simple_value;
use starlark::values::{Heap, NoSerialize, StarlarkValue, Value, ValueLike, starlark_value};

use crate::number::{Dimension, Number};

/// Names that a panel's edges cannot have, because they already mean something on a panel,
/// a piece, or an edge.
pub(crate) const RESERVED_EDGE_NAMES: [&str; 6] =
    ["name", "length", "part", "edge", "corner", "distance"];

/// An edge of a panel, or of one piece cut from it.
#[derive(Debug, Clone)]
pub(crate) struct EdgeRef {
    pub panel: String,
    pub piece: Option<String>,
    pub edge: String,
    pub start: f64,
    pub end: f64,
    /// Of the part between `start` and `end`.
    pub length_mm: f64,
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

/// What a design file can ask a panel about.
#[derive(Debug, Default)]
pub(crate) struct Shape {
    /// Edge names with their lengths in millimeters.
    pub edges: Vec<(String, f64)>,
    /// Point names with the angle inside the panel, in degrees.
    pub corners: Vec<(String, f64)>,
    /// Point names with x and y in millimeters.
    pub points: Vec<(String, (f64, f64))>,
}

#[derive(Debug)]
pub(crate) enum Item {
    Material(String),
    Panel {
        name: String,
        shape: Arc<Shape>,
    },
    Piece {
        name: String,
        panel: String,
        shape: Arc<Shape>,
    },
    Edge(EdgeRef),
    Seam(String),
    /// A line or curve between two named points of a panel that is being made.
    Path {
        from: String,
        to: String,
        shape: PathShape,
    },
    Layer {
        runs: Vec<EdgeRun>,
        face: Option<Face>,
        ease: f64,
        allowance_mm: Option<f64>,
    },
    Step(Step),
    Origin(Origin),
    /// A number or a pair, with an origin of its own.
    Sourced {
        values: Vec<Number>,
        origin: Origin,
    },
}

#[derive(Debug, Clone, ProvidesStaticType, NoSerialize, Allocative)]
pub(crate) struct ItemValue(#[allocative(skip)] pub Arc<Item>);
starlark_simple_value!(ItemValue);

impl ItemValue {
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
            Item::Piece { name, panel, shape } => (panel, Some(name.clone()), shape),
            _ => return None,
        };
        let (_, length_mm) = shape.edges.iter().find(|(name, _)| name == edge)?;
        Some(Self::new(Item::Edge(EdgeRef {
            panel: panel.clone(),
            piece,
            edge: edge.to_owned(),
            start: 0.0,
            end: 1.0,
            length_mm: *length_mm,
        })))
    }
}

impl fmt::Display for ItemValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &*self.0 {
            Item::Material(name) => write!(f, "material \"{name}\""),
            Item::Panel { name, .. } => write!(f, "panel \"{name}\""),
            Item::Piece { name, .. } => write!(f, "piece \"{name}\""),
            Item::Edge(e) => write!(
                f,
                "edge {}.{}",
                e.piece.as_ref().unwrap_or(&e.panel),
                e.edge
            ),
            Item::Seam(name) => write!(f, "seam \"{name}\""),
            Item::Path { from, to, .. } => write!(f, "line from \"{from}\" to \"{to}\""),
            Item::Layer { .. } => write!(f, "a seam layer"),
            Item::Step(_) => write!(f, "a step"),
            Item::Origin(_) => write!(f, "an origin"),
            Item::Sourced { .. } => write!(f, "a sourced number"),
        }
    }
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
        let (_, angle) = found.ok_or_else(|| anyhow!("{this} has no corner \"{point}\""))?;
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
                .ok_or_else(|| anyhow!("{this} has no point \"{name}\""))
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
        let whole = edge.end - edge.start;
        Ok(ItemValue::new(Item::Edge(EdgeRef {
            start: edge.start + start * whole,
            end: edge.start + end * whole,
            length_mm: edge.length_mm * (end - start),
            ..edge.clone()
        })))
    }
}

#[starlark_value(type = "item")]
impl<'v> StarlarkValue<'v> for ItemValue {
    fn get_methods() -> Option<&'static Methods> {
        static METHODS: MethodsStatic = MethodsStatic::new("item", methods);
        Some(METHODS.methods())
    }

    fn get_attr(&self, attribute: &str, heap: Heap<'v>) -> Option<Value<'v>> {
        match (&*self.0, attribute) {
            (
                Item::Material(name)
                | Item::Panel { name, .. }
                | Item::Piece { name, .. }
                | Item::Seam(name),
                "name",
            ) => Some(heap.alloc(name.as_str())),
            (Item::Edge(edge), "length") => {
                Some(heap.alloc(Number::new(edge.length_mm, Dimension::LENGTH)))
            }
            _ => self.edge(attribute).map(|edge| heap.alloc(edge)),
        }
    }

    fn dir_attr(&self) -> Vec<String> {
        match &*self.0 {
            Item::Panel { shape, .. } | Item::Piece { shape, .. } => {
                let names = shape.edges.iter().map(|(name, _)| name.clone());
                names.chain(["name".to_owned()]).collect()
            }
            Item::Edge(_) => vec!["length".to_owned()],
            Item::Material(_) | Item::Seam(_) => vec!["name".to_owned()],
            _ => Vec::new(),
        }
    }
}
