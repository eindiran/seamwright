//! How much fabric the pieces take, from a simple layout in rows.

use std::collections::BTreeMap;

use kurbo::Vec2;
use seamwright_model::Design;

use crate::cut::CutPattern;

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
    let mut sizes: BTreeMap<&str, Vec<Vec2>> = BTreeMap::new();
    for pattern in patterns {
        let size = Vec2::new(pattern.fabric_width_mm(), pattern.size_mm().1);
        let all = sizes.entry(&pattern.material).or_default();
        all.extend(pattern.pieces.iter().map(|_| size));
    }
    let need = |(name, sizes): (&str, Vec<Vec2>)| {
        let material = &design.materials[name];
        let width_mm = material.usable_width_mm.as_ref()?.value;
        let shrinkage = material
            .shrinkage
            .as_ref()
            .map_or((0.0, 0.0), |s| (s.value.warp, s.value.weft));
        let washed = width_mm * (1.0 - shrinkage.1);
        let length = rows(&sizes, washed, GAP_MM).size.y;
        Some(FabricNeed {
            material: name.to_owned(),
            width_mm,
            length_mm: length / (1.0 - shrinkage.0).max(0.1),
        })
    };
    sizes.into_iter().filter_map(need).collect()
}
