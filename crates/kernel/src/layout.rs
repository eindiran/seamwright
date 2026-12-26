//! How much fabric the pieces take, from a simple layout in rows.

use std::collections::BTreeMap;

use kurbo::{Point, Vec2};
use seamwright_model::Design;

use crate::cut::{CutPattern, bounds};

/// Boxes in rows, from the top left, with the tallest first.
#[derive(Debug, Clone, PartialEq)]
pub struct Rows {
    /// The top left corner of each box, with y pointing down. In the order of the boxes given.
    pub corners: Vec<Vec2>,
    pub size: Vec2,
}

#[must_use]
pub fn rows(sizes: &[Vec2], width: f64, gap: f64) -> Rows {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by(|a, b| sizes[*b].y.total_cmp(&sizes[*a].y));
    let mut corners = vec![Vec2::ZERO; sizes.len()];
    let (mut at, mut row_height, mut widest) = (Vec2::ZERO, 0.0_f64, 0.0_f64);
    for i in order {
        if at.x > 0.0 && at.x + sizes[i].x > width + 1e-6 {
            at = Vec2::new(0.0, at.y + row_height + gap);
            row_height = 0.0;
        }
        corners[i] = at;
        row_height = row_height.max(sizes[i].y);
        at.x += sizes[i].x;
        widest = widest.max(at.x);
        at.x += gap;
    }
    Rows {
        corners,
        size: Vec2::new(widest, at.y + row_height),
    }
}

/// The fabric that a design takes of one material.
#[derive(Debug, Clone, PartialEq)]
pub struct FabricNeed {
    pub material: String,
    pub width_mm: f64,
    /// With what the fabric loses when it is washed before cutting.
    pub length_mm: f64,
}

/// The length to buy of every material whose width is known. The pieces lie side by side with
/// their grain along the fabric, as an unfolded layer. A tighter layout may take less.
#[must_use]
pub fn fabric_needs(design: &Design, patterns: &[CutPattern]) -> Vec<FabricNeed> {
    /// Between pieces, for the scissors.
    const GAP_MM: f64 = 5.0;
    let mut shapes: BTreeMap<&str, Vec<Shape>> = BTreeMap::new();
    for pattern in patterns {
        let size = Vec2::new(pattern.fabric_width_mm(), pattern.size_mm().1);
        let next_mm = if pattern.fold.is_some() {
            size.x
        } else {
            widest_row(&pattern.cut_line)
        };
        let all = shapes.entry(&pattern.material).or_default();
        let is_alike =
            |s: &&mut Shape| (s.size - size).hypot() < 1.0 && (s.next_mm - next_mm).abs() < 1.0;
        match all.iter_mut().find(is_alike) {
            Some(shape) => shape.count += pattern.pieces.len(),
            None => all.push(Shape {
                size,
                next_mm,
                count: pattern.pieces.len(),
            }),
        }
    }
    let need = |(name, shapes): (&str, Vec<Shape>)| {
        let material = &design.materials[name];
        let width_mm = material.usable_width_mm.as_ref()?.value;
        let shrinkage = material
            .shrinkage
            .as_ref()
            .map_or((0.0, 0.0), |s| (s.value.warp, s.value.weft));
        let washed = width_mm * (1.0 - shrinkage.1);
        let sizes: Vec<Vec2> = shapes
            .iter()
            .flat_map(|s| s.side_by_side(washed, GAP_MM))
            .collect();
        let length = rows(&sizes, washed, GAP_MM).size.y;
        Some(FabricNeed {
            material: name.to_owned(),
            width_mm,
            length_mm: length / (1.0 - shrinkage.0).max(0.1),
        })
    };
    shapes.into_iter().filter_map(need).collect()
}

/// Pieces of one shape.
struct Shape {
    size: Vec2,
    /// How far the next one has to be moved to the side to lie clear of this one. It is less than
    /// the width for a strip on the bias.
    next_mm: f64,
    count: usize,
}

impl Shape {
    /// The boxes that the pieces take when they are moved as close together as possible.
    fn side_by_side(&self, width: f64, gap: f64) -> Vec<Vec2> {
        let step = self.next_mm + gap;
        let mut out: Vec<Vec2> = Vec::new();
        for _ in 0..self.count {
            match out.last_mut() {
                Some(last) if self.next_mm < 0.8 * self.size.x && last.x + step <= width => {
                    last.x += step;
                }
                _ => out.push(self.size),
            }
        }
        out
    }
}

/// The widest that an outline is from left to right at one height.
fn widest_row(outline: &[Point]) -> f64 {
    const ROWS: u32 = 60;
    let (low, high) = bounds(outline);
    let sides = || outline.iter().zip(outline.iter().cycle().skip(1));
    let row = |i: u32| {
        let y = low.y + (high.y - low.y) * (f64::from(i) + 0.5) / f64::from(ROWS);
        let hits = sides().filter(|(a, b)| (a.y > y) != (b.y > y));
        let (from, to) = hits
            .map(|(a, b)| a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(from, to), x| {
                (from.min(x), to.max(x))
            });
        (to - from).max(0.0)
    };
    (0..ROWS).map(row).fold(0.0, f64::max)
}
