//! A layer of a seam as one path along its edges. Notches, joints, lengths, and the solver all
//! follow a layer through this, so they agree on where a place on a seam is.

use seamwright_model::{Design, EdgeName, EdgeRun, Seam};

use crate::outline::EdgeShape;

/// Two places on a seam closer than this are one place.
pub(crate) const SAME_PLACE_MM: f64 = 1.0;

/// The part of a layer that follows one edge.
#[derive(Debug, Clone)]
pub(crate) struct Leg<'a> {
    pub run: &'a EdgeRun,
    pub shape: EdgeShape,
    /// Where the leg lies on the layer, as fractions of the layer's length.
    pub begin: f64,
    pub end: f64,
    is_reversed: bool,
}

impl Leg<'_> {
    /// The fraction of the edge at a fraction of the layer.
    pub fn on_edge(&self, fraction: f64) -> f64 {
        let length = self.end - self.begin;
        let share = if length > 0.0 {
            ((fraction - self.begin) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let share = if self.is_reversed { 1.0 - share } else { share };
        self.run.start + share * (self.run.end - self.run.start)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Path<'a> {
    pub legs: Vec<Leg<'a>>,
    pub length_mm: f64,
}

impl<'a> Path<'a> {
    fn new(design: &Design, seam: &'a Seam, layer: usize) -> Self {
        let mut legs: Vec<Leg> = Vec::new();
        let mut walked = 0.0;
        for run in &seam.layers[layer].runs {
            let panel = design.panel_of(&run.piece);
            let shape = panel.and_then(|p| EdgeShape::new(p, p.edges.get(&run.edge)?));
            let Some(shape) = shape else { continue };
            let is_mirrored = design.pieces.get(&run.piece).is_some_and(|p| p.mirrored);
            let begin = walked;
            walked += shape.length_mm * (run.end - run.start);
            let is_reversed = seam.is_reversed(layer, is_mirrored);
            legs.push(Leg {
                run,
                shape,
                begin,
                end: walked,
                is_reversed,
            });
        }
        for leg in &mut legs {
            leg.begin /= walked.max(1e-9);
            leg.end /= walked.max(1e-9);
        }
        Self {
            legs,
            length_mm: walked,
        }
    }

    /// The leg at a fraction of the layer.
    pub fn leg_at(&self, fraction: f64) -> Option<&Leg<'a>> {
        self.legs
            .iter()
            .find(|leg| fraction <= leg.end)
            .or(self.legs.last())
    }

    /// Where one leg ends and the next begins, as fractions of the layer's length.
    pub fn joints(&self) -> Vec<f64> {
        self.legs.iter().skip(1).map(|leg| leg.begin).collect()
    }
}

/// One path for each layer. The design must have no structure errors.
pub(crate) fn paths<'a>(design: &Design, seam: &'a Seam) -> Vec<Path<'a>> {
    (0..seam.layers.len())
        .map(|layer| Path::new(design, seam, layer))
        .collect()
}

/// The length of a layer, and what the first layer and the ease ask for.
#[derive(Debug, Clone, Copy)]
pub struct LayerLength {
    /// The first layer is 0.
    pub layer: usize,
    pub actual_mm: f64,
    pub wanted_mm: f64,
    pub first_mm: f64,
}

/// Every layer but the first.
#[must_use]
pub fn layer_lengths(design: &Design, seam: &Seam) -> Vec<LayerLength> {
    let paths = paths(design, seam);
    let first_mm = paths.first().map_or(0.0, |p| p.length_mm);
    let length = |(layer, path): (usize, &Path)| LayerLength {
        layer,
        actual_mm: path.length_mm,
        wanted_mm: first_mm * seam.layers[layer].ease_ratio,
        first_mm,
    };
    paths.iter().enumerate().skip(1).map(length).collect()
}

/// The point where a seam starts, as an edge of a piece and the name of its point there. `None`
/// when the seam starts in the middle of an edge.
#[must_use]
pub fn seam_start(design: &Design, seam: &Seam) -> Option<(String, String)> {
    let paths = paths(design, seam);
    let leg = paths.first()?.legs.first()?;
    let at = leg.on_edge(0.0);
    let edge = design.panel_of(&leg.run.piece)?.edges.get(&leg.run.edge)?;
    let point = if at < 0.5 { &edge.from } else { &edge.to };
    let name = format!("{}.{}", leg.run.piece, leg.run.edge);
    (!leg.shape.is_inside(at, SAME_PLACE_MM)).then(|| (name, point.clone()))
}

/// Names for the edges of a layer, as an author would write them: the parts of an edge that darts
/// or a fold have split are one edge again.
#[must_use]
pub fn run_names(design: &Design, runs: &[EdgeRun]) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = runs;
    while let Some(first) = rest.first() {
        let chains = design.panel_of(&first.piece).map(|p| &p.chains);
        let fits = |parts: &[String]| {
            let matches = |names: &mut dyn Iterator<Item = &String>| {
                names
                    .zip(rest)
                    .all(|(n, r)| r.is_whole() && r.piece == first.piece && r.edge == *n)
            };
            parts.len() <= rest.len()
                && (matches(&mut parts.iter()) || matches(&mut parts.iter().rev()))
        };
        let longest = chains
            .into_iter()
            .flatten()
            .filter(|(_, parts)| fits(parts))
            .max_by_key(|(_, parts)| parts.len());
        let (name, used) = longest.map_or((&first.edge, 1), |(name, parts)| (name, parts.len()));
        let part = if first.is_whole() {
            String::new()
        } else {
            format!(
                " ({:.0} to {:.0} percent)",
                first.start * 100.0,
                first.end * 100.0
            )
        };
        out.push(format!("{}.{name}{part}", first.piece));
        rest = &rest[used..];
    }
    out
}

/// See [`run_names`].
#[must_use]
pub fn edge_names(design: &Design, edges: &[EdgeName]) -> Vec<String> {
    let runs: Vec<EdgeRun> = edges
        .iter()
        .map(|e| EdgeRun::whole(&e.piece, &e.edge))
        .collect();
    run_names(design, &runs)
}
