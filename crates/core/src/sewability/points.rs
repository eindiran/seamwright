//! Corners that point outward in work that is turned. Their allowances have no room inside, so they are cut off.

use std::collections::{BTreeMap, BTreeSet};

use crate::geometry::joined::{Groups, stretches};
use crate::geometry::outline::corner_angles;
use crate::work::stack::fabric_layers;
use crate::{Design, SeamKind};

/// What to do at the corners of work before it is turned.
pub(crate) struct Points<'a> {
    /// How many outer corners there are where the same two layers go on around the corner, in one seam or in two. Where
    /// three sides of a box meet, or a seam ends at a rim, they do not.
    pub outer: usize,
    /// The two seams that meet at each inner corner. One within a seam is clipped when that is sewn.
    pub inner: BTreeSet<[&'a str; 2]>,
}

pub(crate) fn points<'a>(design: &'a Design, turned: &[&'a str]) -> Points<'a> {
    /// A wider corner lies flat with its allowance.
    const WIDEST_DEG: f64 = 120.0;
    /// An allowance gives way in a wider curve.
    const INWARD_DEG: f64 = 210.0;
    /// Less than this is no thicker than what stays after the cut.
    const LEAST_MM: f64 = 5.0;
    // The edges at each corner along which it lies on a corner of a layer that faces the other way.
    let mut met: BTreeMap<(String, String), BTreeSet<&str>> = BTreeMap::new();
    let mut seams_at: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for name in turned {
        let seam = &design.seams[*name];
        if seam.kind != SeamKind::Plain || seam.layers.iter().all(|l| l.allowance_mm < LEAST_MM) {
            continue;
        }
        // Batting goes around every corner with its own layer, and so does what is quilted to a layer.
        let layers = fabric_layers(design, seam);
        let outside = layers.first().into_iter().chain(layers.last());
        let outside: Vec<_> = outside.copied().collect();
        let ends = stretches(design, name, seam)
            .into_iter()
            .flat_map(|s| s.ends);
        for end in ends.filter(|end| end.len() == seam.layers.len()) {
            for (i, here) in &outside {
                seams_at
                    .entry(end[*i].name(design))
                    .or_default()
                    .insert(name);
                for (j, _) in outside.iter().filter(|(_, l)| l.face != here.face) {
                    let pair = (end[*i].name(design), end[*j].name(design));
                    met.entry(pair).or_default().insert(end[*i].edge);
                }
            }
        }
    }
    let mut sharp: BTreeSet<String> = BTreeSet::new();
    let mut inner: BTreeSet<[&str; 2]> = BTreeSet::new();
    for piece in design.pieces.keys() {
        let angles = design.panel_of(piece).map(corner_angles);
        for (point, angle) in angles.into_iter().flatten() {
            let point = format!("{piece}.{point}");
            if angle >= INWARD_DEG {
                let seams = seams_at.get(&point).into_iter().flatten().copied();
                inner.extend(<[&str; 2]>::try_from(seams.collect::<Vec<_>>()));
            } else if angle <= WIDEST_DEG {
                sharp.insert(point);
            }
        }
    }
    let goes_around = |a: &String, b: &String| {
        let edges = met.get(&(a.clone(), b.clone()));
        sharp.contains(a) && edges.is_some_and(|edges| edges.len() > 1)
    };
    let mut corners = Groups::default();
    for (a, b) in met.keys() {
        if goes_around(a, b) && goes_around(b, a) {
            corners.join([a.clone(), b.clone()]);
        }
    }
    Points {
        outer: corners.groups().iter().filter(|g| !g.is_empty()).count(),
        inner,
    }
}
