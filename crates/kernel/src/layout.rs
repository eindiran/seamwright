//! Where the pieces lie on the fabric, and how much of it they take.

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

/// Boxes close together: each one as high up as it fits, also beside a longer one. The best of a few
/// orders, so a tighter layout may exist.
fn packed(sizes: &[Vec2], width: f64, gap: f64) -> Rows {
    let orders: [fn(&Vec2) -> f64; 3] = [|s| s.y, |s| s.x, |s| s.x * s.y];
    let all = orders.map(|key| {
        let mut order: Vec<usize> = (0..sizes.len()).collect();
        order.sort_by(|a, b| key(&sizes[*b]).total_cmp(&key(&sizes[*a])));
        in_order(sizes, &order, width, gap)
    });
    let best = all.into_iter().min_by(|a, b| a.size.y.total_cmp(&b.size.y));
    best.expect("there are three orders")
}

fn in_order(sizes: &[Vec2], order: &[usize], width: f64, gap: f64) -> Rows {
    // How far the fabric is taken: from each place across it to the next one, down to a depth.
    let mut taken: Vec<(f64, f64)> = vec![(0.0, 0.0)];
    let mut corners = vec![Vec2::ZERO; sizes.len()];
    let mut size = Vec2::ZERO;
    for i in order.iter().copied() {
        let wide = sizes[i].x;
        // The depth at which the box lies when it starts at one of these places.
        let depth = |from: f64| {
            let ends = taken.iter().skip(1).map(|t| t.0).chain([f64::INFINITY]);
            let under = taken.iter().zip(ends);
            let under = under.filter(|((at, _), end)| *at < from + wide + gap && *end > from);
            under.map(|((_, depth), _)| *depth).fold(0.0, f64::max)
        };
        let places = taken.iter().map(|t| t.0);
        let fitting = places.filter(|x| *x == 0.0 || x + wide <= width + 1e-6);
        let best = fitting
            .map(|x| (depth(x), x))
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let (y, x) = best.expect("there is always a place at the edge");
        corners[i] = Vec2::new(x, y);
        size = Vec2::new(size.x.max(x + wide), size.y.max(y + sizes[i].y));
        let end = x + wide + gap;
        let after = taken.iter().rev().find(|t| t.0 <= end).map_or(0.0, |t| t.1);
        taken.retain(|t| t.0 < x || t.0 > end);
        taken.extend([(x, y + sizes[i].y + gap), (end, after)]);
        taken.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    Rows { corners, size }
}

/// One piece on the fabric.
#[derive(Debug, Clone, PartialEq)]
pub struct Lain {
    /// The place of its design in the list of designs.
    pub design: usize,
    /// The place of its pattern in the list of patterns of that design.
    pub pattern: usize,
    pub is_turned_over: bool,
    /// Which of the pieces of its pattern that are cut this way it is, from 0, in one product after the
    /// other.
    pub copy: usize,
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

/// A layout for every material whose width is known, for all that is made of some designs with their
/// patterns. A tighter one may take less. A material has to be the same in all designs that have it.
#[must_use]
pub fn fabric_layouts(designs: &[(&Design, &[CutPattern])]) -> Vec<FabricLayout> {
    /// Between pieces, for the scissors.
    const GAP_MM: f64 = 5.0;
    let mut shapes: BTreeMap<&str, Vec<Shape>> = BTreeMap::new();
    let patterns = designs.iter().enumerate();
    let patterns = patterns.flat_map(|(d, (_, all))| all.iter().enumerate().map(move |p| (d, p)));
    for (d, (i, pattern)) in patterns {
        for is_turned_over in [false, true] {
            let turned = pattern.mirrored.len();
            let count = if is_turned_over {
                turned
            } else {
                pattern.pieces.len() - turned
            };
            if count == 0 {
                continue;
            }
            let shape = Shape::new(pattern, is_turned_over);
            let pieces = (0..count * pattern.make).map(|copy| (d, i, is_turned_over, copy));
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
        let material = designs.iter().find_map(|(d, _)| d.materials.get(name))?;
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
        let rows = packed(&sizes, washed, GAP_MM);
        let length = rows.size.y;
        let mut pieces = Vec::new();
        for ((shape, inside, size), corner) in boxes.iter().zip(&rows.corners) {
            let low = Vec2::new(corner.x, length - corner.y - size.y);
            let mut by = low;
            for (design, pattern, is_turned_over, copy) in *inside {
                pieces.push(Lain {
                    design: *design,
                    pattern: *pattern,
                    is_turned_over: *is_turned_over,
                    copy: *copy,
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

/// The design and the pattern of a piece, whether it is turned over, and which copy it is.
type Cut = (usize, usize, bool, usize);

/// Pieces with the same outline that lie the same way.
struct Shape {
    pieces: Vec<Cut>,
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
    fn side_by_side(&self, width: f64, gap: f64) -> Vec<(&[Cut], Vec2)> {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// One long piece and four short ones on a fabric that is 100 wide.
    #[test]
    fn short_pieces_lie_beside_a_long_one() {
        let short = Vec2::new(60.0, 40.0);
        let sizes = [Vec2::new(30.0, 170.0), short, short, short, short];
        let packed = packed(&sizes, 100.0, 2.0);
        assert!((packed.size.y - 170.0).abs() < 1e-9, "{packed:?}");
        assert!((rows(&sizes, 100.0, 2.0).size.y - 296.0).abs() < 1e-9);
    }

    proptest::proptest! {
        #[test]
        fn boxes_are_on_the_fabric_and_apart(
            sizes in proptest::collection::vec((5.0..100.0_f64, 5.0..200.0_f64), 1..14),
        ) {
            const GAP: f64 = 2.0;
            let sizes: Vec<Vec2> = sizes.into_iter().map(Vec2::from).collect();
            let packed = packed(&sizes, 100.0, GAP);
            for (i, (at, size)) in packed.corners.iter().zip(&sizes).enumerate() {
                proptest::prop_assert!(at.x >= 0.0 && at.x + size.x <= 100.0 + 1e-6);
                proptest::prop_assert!(at.y >= 0.0 && at.y + size.y <= packed.size.y + 1e-6);
                for (other, large) in packed.corners.iter().zip(&sizes).skip(i + 1) {
                    let is_beside = at.x + size.x + GAP <= other.x + 1e-6
                        || other.x + large.x + GAP <= at.x + 1e-6;
                    let is_below = at.y + size.y + GAP <= other.y + 1e-6
                        || other.y + large.y + GAP <= at.y + 1e-6;
                    proptest::prop_assert!(is_beside || is_below, "{:?}", packed);
                }
            }
        }
    }
}
