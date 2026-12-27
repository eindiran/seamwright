//! Where the pieces lie on the fabric, in simple rows, and how much of it they take.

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

/// One piece on the fabric.
#[derive(Debug, Clone, PartialEq)]
pub struct Lain {
    /// The place of its pattern in the list of patterns.
    pub pattern: usize,
    pub is_turned_over: bool,
    /// Its cut line, unfolded. The fabric starts at (0, 0), x runs across it, and y along it.
    pub cut_line: Vec<Point>,
}

/// The pieces of one material side by side, with their grain along the fabric and the same way up, as
/// on one layer with its right side up.
#[derive(Debug, Clone, PartialEq)]
pub struct FabricLayout {
    pub material: String,
    /// The usable width to buy.
    pub width_mm: f64,
    /// What is left of the width when the fabric is washed before cutting, and the length then.
    pub washed_mm: Vec2,
    /// The length to buy, with what the fabric loses in the wash.
    pub length_mm: f64,
    pub pieces: Vec<Lain>,
}

/// A layout in rows for every material whose width is known. A tighter one may take less.
#[must_use]
pub fn fabric_layouts(design: &Design, patterns: &[CutPattern]) -> Vec<FabricLayout> {
    /// Between pieces, for the scissors.
    const GAP_MM: f64 = 5.0;
    let mut shapes: BTreeMap<&str, Vec<Shape>> = BTreeMap::new();
    for (i, pattern) in patterns.iter().enumerate() {
        for is_turned_over in [false, true] {
            let turned = pattern.mirrored;
            let count = if is_turned_over {
                turned
            } else {
                pattern.pieces.len() - turned
            };
            if count == 0 {
                continue;
            }
            let shape = Shape::new(pattern, is_turned_over);
            let pieces = std::iter::repeat_n((i, is_turned_over), count);
            let all = shapes.entry(&pattern.material).or_default();
            // Strips on the bias lie close together also when each has a pattern of its own.
            match all.iter_mut().find(|known| known.is_alike(&shape)) {
                Some(known) => known.pieces.extend(pieces),
                None => all.push(Shape {
                    pieces: pieces.collect(),
                    ..shape
                }),
            }
        }
    }
    let layout = |(name, shapes): (&str, Vec<Shape>)| {
        let material = &design.materials[name];
        let width_mm = material.usable_width_mm.as_ref()?.value;
        let shrinkage = material
            .shrinkage
            .as_ref()
            .map_or((0.0, 0.0), |s| (s.value.warp, s.value.weft));
        let washed = width_mm * (1.0 - shrinkage.1);
        let boxes: Vec<_> = shapes
            .iter()
            .flat_map(|s| {
                let boxes = s.side_by_side(washed, GAP_MM).into_iter();
                boxes.map(move |(inside, size)| (s, inside, size))
            })
            .collect();
        let sizes: Vec<Vec2> = boxes.iter().map(|b| b.2).collect();
        let rows = rows(&sizes, washed, GAP_MM);
        let length = rows.size.y;
        let mut pieces = Vec::new();
        for ((shape, inside, size), corner) in boxes.iter().zip(&rows.corners) {
            let low = Vec2::new(corner.x, length - corner.y - size.y);
            let mut by = low;
            for (pattern, is_turned_over) in *inside {
                pieces.push(Lain {
                    pattern: *pattern,
                    is_turned_over: *is_turned_over,
                    cut_line: shape.cut_line.iter().map(|p| *p + by).collect(),
                });
                by.x += shape.next_mm + GAP_MM;
            }
        }
        Some(FabricLayout {
            material: name.to_owned(),
            width_mm,
            washed_mm: Vec2::new(washed, length),
            length_mm: length / (1.0 - shrinkage.0).max(0.1),
            pieces,
        })
    };
    shapes.into_iter().filter_map(layout).collect()
}

/// Pieces with the same outline that lie the same way.
struct Shape {
    /// The pattern of each, and whether it is turned over.
    pieces: Vec<(usize, bool)>,
    /// Unfolded, with its lowest corner at (0, 0).
    cut_line: Vec<Point>,
    size: Vec2,
    /// How far the next one has to be moved to the side to lie clear of this one. It is less than
    /// the width for a strip on the bias.
    next_mm: f64,
}

impl Shape {
    /// Without any pieces yet.
    fn new(cut: &CutPattern, is_turned_over: bool) -> Self {
        let mut cut_line = cut.cut_line.clone();
        if let Some([fold, _]) = cut.fold {
            // The line starts and ends on the fold.
            let other = cut.cut_line.iter().rev();
            cut_line.extend(other.map(|p| Point::new(2.0 * fold.x - p.x, p.y)));
        }
        if is_turned_over {
            cut_line = cut_line
                .iter()
                .rev()
                .map(|p| Point::new(-p.x, p.y))
                .collect();
        }
        let (low, high) = bounds(&cut_line);
        for p in &mut cut_line {
            *p -= low.to_vec2();
        }
        Self {
            pieces: Vec::new(),
            size: high - low,
            next_mm: widest_row(&cut_line),
            cut_line,
        }
    }

    fn is_alike(&self, other: &Self) -> bool {
        let mut points = self.cut_line.iter().zip(&other.cut_line);
        self.cut_line.len() == other.cut_line.len() && points.all(|(a, b)| a.distance(*b) < 0.5)
    }

    /// The boxes that the pieces take when they are moved as close together as possible, with those that
    /// are in each.
    fn side_by_side(&self, width: f64, gap: f64) -> Vec<(&[(usize, bool)], Vec2)> {
        let step = self.next_mm + gap;
        let is_slanted = self.next_mm < 0.8 * self.size.x;
        let in_one = if is_slanted {
            let mut across = self.size.x;
            let is_inside = |_: &usize| {
                across += step;
                across <= width
            };
            1 + (1..self.pieces.len()).take_while(is_inside).count()
        } else {
            1
        };
        let boxes = self.pieces.chunks(in_one).map(|pieces| {
            let more = std::iter::repeat_n(step, pieces.len() - 1).sum::<f64>();
            (pieces, self.size + Vec2::new(more, 0.0))
        });
        boxes.collect()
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
