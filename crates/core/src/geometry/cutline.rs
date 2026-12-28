//! What lies outside the sewing line: allowances, hems, and the line to cut along.

use kurbo::Point;

use crate::geometry::mouth::Mouth;
use crate::geometry::outline::{EdgeShape, Side, offset};
use crate::geometry::trim::{catching, caught_allowance};
use crate::{Design, Finish, Panel};

/// What decides the fabric outside a part of an edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Cover {
    /// Seams, with the widest of their allowances.
    Seam(f64),
    Finish(Finish),
    Nothing,
}

impl Cover {
    pub fn width_mm(self) -> f64 {
        match self {
            Self::Seam(width) => width,
            Self::Finish(finish) => finish.allowance_mm(),
            Self::Nothing => 0.0,
        }
    }
}

/// The parts of one edge of one piece, as fractions of the edge from its first point.
pub(crate) fn edge_covers(design: &Design, piece: &str, edge: &str) -> Vec<(f64, f64, Cover)> {
    let mut sewn: Vec<(f64, f64, f64)> = Vec::new();
    for layer in design.seams.values().flat_map(|s| &s.layers) {
        for run in layer
            .runs
            .iter()
            .filter(|r| r.piece == piece && r.edge == edge)
        {
            sewn.push((run.start, run.end, layer.allowance_mm));
        }
    }
    for (_, seam, caught) in catching(design, piece) {
        if caught.end.edge() == edge {
            sewn.push((0.0, 1.0, caught_allowance(seam)));
        }
    }
    let finish = design.pieces.get(piece).and_then(|p| p.finishes.get(edge));
    let mut stops: Vec<f64> = sewn
        .iter()
        .flat_map(|c| [c.0, c.1])
        .chain([0.0, 1.0])
        .collect();
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let cover = |stop: &[f64]| {
        let middle = f64::midpoint(stop[0], stop[1]);
        let widths = sewn
            .iter()
            .filter(|c| c.0 < middle && middle < c.1)
            .map(|c| c.2);
        let cover = match (widths.reduce(f64::max), finish) {
            (Some(width), _) => Cover::Seam(width),
            (None, Some(finish)) => Cover::Finish(*finish),
            (None, None) => Cover::Nothing,
        };
        (stop[0], stop[1], cover)
    };
    stops.windows(2).map(cover).collect()
}

/// The cut line of one piece.
pub(crate) fn cut_line(design: &Design, piece: &str, panel: &Panel) -> Vec<Point> {
    let fold = |cover: Cover| match cover {
        Cover::Finish(Finish::Hem { depth_mm, .. }) => Some(depth_mm),
        _ => None,
    };
    let mut sides: Vec<Side> = Vec::new();
    for name in &panel.outline {
        if let Some(dart) = panel.darts.values().find(|d| d.legs.contains(name)) {
            // The legs lie inside. The cut line crosses the mouth.
            if let Some(mouth) = Mouth::new(panel, dart).filter(|_| dart.legs[0] == *name) {
                let covers = mouth.covers(design, piece);
                let halves = mouth.crossing(&covers).into_iter();
                for (points, cover) in halves.zip(covers) {
                    sides.extend(points.into_iter().map(|from| Side {
                        from,
                        width: cover.width_mm(),
                        fold: fold(cover),
                    }));
                }
            }
            continue;
        }
        let Some(shape) = panel.edges.get(name).and_then(|e| EdgeShape::new(panel, e)) else {
            continue;
        };
        for (start, end, cover) in edge_covers(design, piece, name) {
            let points = shape.between(start, end);
            let side = |from: &Point| Side {
                from: *from,
                width: cover.width_mm(),
                fold: fold(cover),
            };
            sides.extend(points[..points.len() - 1].iter().map(side));
        }
    }
    offset(&sides)
}
