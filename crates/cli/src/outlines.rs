//! The patterns as numbers, for a script that checks a fit or draws the pieces in place. Lengths are in
//! millimeters, and +y is up.

use std::collections::BTreeMap;

use kurbo::Point;
use seamwright_kernel::{CutPattern, EdgeShape};
use seamwright_model::Construction;
use serde::Serialize;

use crate::range::{SizeRange, Sized};

const SCHEMA: u32 = 1;

type Line = Vec<[f64; 2]>;

#[derive(Debug, Serialize)]
pub(crate) struct Outlines<'a> {
    schema: u32,
    design: &'a str,
    unit: &'static str,
    sizes: Vec<InSize<'a>>,
}

#[derive(Debug, Serialize)]
struct InSize<'a> {
    /// `null` for a design without sizes.
    size: Option<&'a str>,
    materials: BTreeMap<&'a str, Fabric>,
    patterns: Vec<Pattern<'a>>,
}

#[derive(Debug, Serialize)]
struct Fabric {
    construction: Construction,
    /// `null` when nobody gave it.
    thickness: Option<f64>,
    usable_width: Option<f64>,
}

#[derive(Debug, Serialize)]
struct Pattern<'a> {
    name: &'a str,
    pieces: &'a [String],
    /// Those of the pieces that are cut with the pattern turned over.
    mirrored: &'a [String],
    material: &'a str,
    /// With the allowance. One half of the piece when `fold` is given.
    cut_line: Line,
    /// Without the allowance.
    sewing_line: Line,
    /// The edge to lay on a fold of the fabric.
    fold: Option<Line>,
    /// The edges of the whole piece as it is drawn, each from its first point.
    edges: BTreeMap<&'a str, Line>,
    marks: BTreeMap<&'a str, Line>,
}

fn line(points: &[Point]) -> Line {
    // A hundredth of a millimeter is finer than anyone cuts.
    let rounded = |v: f64| (v * 100.0).round() / 100.0 + 0.0;
    points
        .iter()
        .map(|p| [rounded(p.x), rounded(p.y)])
        .collect()
}

fn pattern<'a>(sized: &'a Sized, pattern: &'a CutPattern) -> Pattern<'a> {
    let panel = &sized.design.panels[&pattern.panel];
    let edges = panel.outline.iter().filter_map(|name| {
        let shape = EdgeShape::new(panel, panel.edges.get(name)?)?;
        Some((name.as_str(), line(&shape.points)))
    });
    let marks = panel.marks.iter().map(|(name, mark)| {
        let points: Vec<Point> = mark.iter().map(|p| Point::new(p.x_mm, p.y_mm)).collect();
        (name.as_str(), line(&points))
    });
    Pattern {
        name: &pattern.title,
        pieces: &pattern.pieces,
        mirrored: &pattern.mirrored,
        material: &pattern.material,
        cut_line: line(&pattern.cut_line),
        sewing_line: line(&pattern.sewing_line),
        fold: pattern.fold.map(|ends| line(&ends)),
        edges: edges.collect(),
        marks: marks.collect(),
    }
}

impl<'a> Outlines<'a> {
    pub fn new(range: &'a SizeRange) -> Self {
        let size = |sized: &'a Sized| {
            let used = sized.patterns.iter().map(|p| p.material.as_str());
            let fabric = |name: &'a str| {
                let material = sized.design.materials.get(name)?;
                let fabric = Fabric {
                    construction: material.construction,
                    thickness: material.thickness_mm.as_ref().map(|t| t.value),
                    usable_width: material.usable_width_mm.as_ref().map(|w| w.value),
                };
                Some((name, fabric))
            };
            InSize {
                size: sized.size.as_ref().map(|(name, _)| name.as_str()),
                materials: used.filter_map(fabric).collect(),
                patterns: sized.patterns.iter().map(|p| pattern(sized, p)).collect(),
            }
        };
        Self {
            schema: SCHEMA,
            design: &range.base().design.name,
            unit: "mm",
            sizes: range.sizes.iter().map(size).collect(),
        }
    }
}
