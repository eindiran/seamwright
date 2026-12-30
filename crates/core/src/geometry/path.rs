//! A layer of a seam as one path along its edges. Notches, joints, lengths, and the solver all
//! follow a layer through this, so they agree on where a place on a seam is.

use std::collections::BTreeSet;

use kurbo::Point;

use crate::geometry::outline::{EdgeShape, SMOOTH_DEG, corner_angles};
use crate::geometry::smocked::{Taken, taken};
use crate::{Design, Edge, EdgeName, EdgeRun, HeldZip, Layer, Seam};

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
    /// What smocking takes up of its edge. The rest of the edge is as long as before.
    taken: Option<Taken>,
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
        let (start, end) = (self.run.start, self.run.end);
        match &self.taken {
            Some(taken) => taken.place_of(start, share * taken.left_between(start, end)),
            None => start + share * (end - start),
        }
    }

    /// The fraction of the layer at a fraction of the edge. `None` for a part of the edge that the leg leaves out.
    fn on_layer(&self, fraction: f64) -> Option<f64> {
        const NEAR: f64 = 1e-6;
        let (start, end) = (self.run.start, self.run.end);
        if !(start - NEAR..=end + NEAR).contains(&fraction) {
            return None;
        }
        let length = |to: f64| match &self.taken {
            Some(taken) => taken.left_between(start, to),
            None => to - start,
        };
        let share = (length(fraction) / length(end).max(1e-9)).clamp(0.0, 1.0);
        let share = if self.is_reversed { 1.0 - share } else { share };
        Some(self.begin + share * (self.end - self.begin))
    }
}

/// Where a layer goes over the end of a zip, from the piece at one side of it to the piece at the other.
#[derive(Debug, Clone)]
pub(crate) struct ZipEnd {
    pub zipper: String,
    /// Fractions of the layer's length.
    pub begin: f64,
    pub end: f64,
}

#[derive(Debug, Clone)]
pub(crate) struct Path<'a> {
    pub legs: Vec<Leg<'a>>,
    pub zips: Vec<ZipEnd>,
    /// Of its edges as they are cut.
    pub length_mm: f64,
    /// Once they are smocked.
    left_mm: f64,
}

/// The zip between the place where one leg ends and the place where another begins, when each lies at an end of an
/// edge that holds one of its sides. With it, how wide it is there.
fn zip_between(design: &Design, here: &Leg, there: &Leg) -> Option<(String, f64)> {
    let one = zips_at(design, here, here.end);
    let other = zips_at(design, there, there.begin);
    let is_across = |a: &&&HeldZip| {
        let mut other = other.iter();
        other.any(|b| a.zipper == b.zipper && a.side != b.side)
    };
    let name = &one.iter().find(is_across)?.zipper;
    Some((name.clone(), design.zippers.get(name)?.visible_mm()))
}

fn edge_of<'d>(design: &'d Design, run: &EdgeRun) -> Option<&'d Edge> {
    design.panel_of(&run.piece)?.edges.get(&run.edge)
}

/// The corner of its panel where a leg begins or ends. `None` inside an edge.
fn corner_at<'d>(design: &'d Design, leg: &Leg, end: f64) -> Option<&'d str> {
    let edge = edge_of(design, leg.run)?;
    match leg.on_edge(end) {
        at if at < 1e-6 => Some(&edge.from),
        at if at > 1.0 - 1e-6 => Some(&edge.to),
        _ => None,
    }
}

/// Whether a layer of a seam has an edge of a piece that ends at a corner.
fn touches(design: &Design, layer: &Layer, piece: &str, corner: &str) -> bool {
    let is_here = |run: &EdgeRun| {
        let edge = edge_of(design, run).filter(|_| run.piece == piece);
        edge.is_some_and(|e| e.from == corner || e.to == corner)
    };
    layer.runs.iter().any(is_here)
}

/// The sides of zips that are held by an edge with a corner at an end of a leg.
fn zips_at<'d>(design: &'d Design, leg: &Leg, end: f64) -> Vec<&'d HeldZip> {
    let Some(corner) = corner_at(design, leg, end) else {
        return Vec::new();
    };
    let held = design.seams.values().filter(|seam| {
        let mut layers = seam.layers.iter();
        seam.zip.is_some() && layers.any(|l| touches(design, l, &leg.run.piece, corner))
    });
    held.filter_map(|seam| seam.zip.as_ref()).collect()
}

/// Whether the fabric goes on from the end of one leg to the beginning of another: at one place of a piece, or over
/// a seam that joins two.
fn goes_on(design: &Design, here: &Leg, there: &Leg) -> bool {
    let (one, other) = (here.run, there.run);
    let corners = [
        corner_at(design, here, here.end),
        corner_at(design, there, there.begin),
    ];
    let [Some(a), Some(b)] = corners else {
        let apart = here.on_edge(here.end) - there.on_edge(there.begin);
        return (&one.piece, &one.edge) == (&other.piece, &other.edge) && apart.abs() < 1e-6;
    };
    let is_joining = |seam: &Seam| {
        let with = |piece: &str, corner: &str| {
            let layers = seam.layers.iter().enumerate();
            let with = layers.filter(|(_, l)| touches(design, l, piece, corner));
            with.map(|(i, _)| i).collect::<Vec<_>>()
        };
        let (a, b) = (with(&one.piece, a), with(&other.piece, b));
        seam.zip.is_none() && a.iter().any(|i| b.iter().any(|j| i != j))
    };
    (one.piece == other.piece && a == b) || design.seams.values().any(is_joining)
}

impl<'a> Path<'a> {
    /// With the places of its legs in millimeters.
    fn new(design: &Design, seam: &'a Seam, layer: usize) -> Self {
        let mut legs: Vec<Leg> = Vec::new();
        let (mut walked, mut length_mm) = (0.0, 0.0);
        for run in &seam.layers[layer].runs {
            let panel = design.panel_of(&run.piece);
            let shape = panel.and_then(|p| EdgeShape::new(p, p.edges.get(&run.edge)?));
            let Some(shape) = shape else { continue };
            let is_mirrored = design.pieces.get(&run.piece).is_some_and(|p| p.mirrored);
            let taken = taken(design, &run.piece, &shape);
            let left = taken.map_or(run.end - run.start, |t| t.left_between(run.start, run.end));
            let begin = walked;
            walked += shape.length_mm * left;
            length_mm += shape.length_mm * (run.end - run.start);
            legs.push(Leg {
                run,
                shape,
                taken,
                begin,
                end: walked,
                is_reversed: seam.is_reversed(layer, is_mirrored),
            });
        }
        Self {
            legs,
            zips: Vec::new(),
            length_mm,
            left_mm: walked,
        }
    }

    /// The zips between its legs, each with the count of legs before it. The last one can lie between the two ends of
    /// a tube that it closes.
    fn zips_between(&self, design: &Design) -> Vec<(usize, String, f64)> {
        let next = self.legs.iter().cycle().skip(1);
        let pairs = self.legs.iter().zip(next).enumerate();
        let zips = pairs.filter_map(|(i, (here, there))| {
            let (name, wide) = zip_between(design, here, there)?;
            Some((i + 1, name, wide))
        });
        zips.collect()
    }

    /// Whether the fabric of this layer goes on where another one has a zip, as a base does. A waistband ends there.
    fn goes_on_at(&self, design: &Design, place: f64, is_end: bool) -> bool {
        if is_end {
            let ends = self.legs.last().zip(self.legs.first());
            return ends.is_some_and(|(last, first)| goes_on(design, last, first));
        }
        let mut joints = self.legs.windows(2);
        let joint = joints.find(|pair| (pair[0].end - place).abs() < SAME_PLACE_MM);
        joint.is_none_or(|pair| goes_on(design, &pair[0], &pair[1]))
    }

    /// Makes room for zips, and turns the places into fractions.
    fn finish(mut self, zips: Vec<(usize, String, f64)>) -> Self {
        for (after, zipper, wide) in zips {
            let begin = self.legs[after - 1].end;
            for leg in &mut self.legs[after..] {
                (leg.begin, leg.end) = (leg.begin + wide, leg.end + wide);
            }
            self.zips.push(ZipEnd {
                zipper,
                begin,
                end: begin + wide,
            });
            self.length_mm += wide;
            self.left_mm += wide;
        }
        let whole = self.left_mm.max(1e-9);
        for leg in &mut self.legs {
            (leg.begin, leg.end) = (leg.begin / whole, leg.end / whole);
        }
        for zip in &mut self.zips {
            (zip.begin, zip.end) = (zip.begin / whole, zip.end / whole);
        }
        self
    }

    /// Whether a zip lies at a fraction of the layer.
    pub fn is_zip(&self, fraction: f64) -> bool {
        let mut zips = self.zips.iter();
        zips.any(|zip| zip.begin < fraction && fraction < zip.end)
    }

    /// All places where a leg begins or ends, apart from the two ends of the layer.
    pub fn stops(&self) -> Vec<f64> {
        let zips = self.zips.iter().flat_map(|zip| [zip.begin, zip.end]);
        self.joints().into_iter().chain(zips).collect()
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
    let layers = 0..seam.layers.len();
    let all: Vec<Path> = layers.map(|i| Path::new(design, seam, i)).collect();
    if design.zippers.is_empty() {
        return all.into_iter().map(|p| p.finish(Vec::new())).collect();
    }
    let between: Vec<_> = all.iter().map(|path| path.zips_between(design)).collect();
    let zips = |own: usize| {
        let mut before = 0.0;
        let mut zips = between[own].clone();
        // Its width counts where another layer lies across it.
        zips.retain(|(after, name, wide)| {
            let place = all[own].legs[after - 1].end + before;
            let is_end = *after == all[own].legs.len();
            let mut others = all.iter().enumerate().filter(|(i, _)| *i != own);
            // Between two edges, it can also lie in both of them, as in a shell and its lining.
            let has_it = |i: usize| !is_end && between[i].iter().any(|(_, other, _)| other == name);
            let is_counted =
                others.any(|(i, other)| has_it(i) || other.goes_on_at(design, place, is_end));
            before += if is_counted { *wide } else { 0.0 };
            is_counted
        });
        zips
    };
    let zips: Vec<_> = (0..all.len()).map(zips).collect();
    let finished = all.into_iter().zip(zips);
    finished.map(|(path, zips)| path.finish(zips)).collect()
}

/// Where a place on an edge lies along a seam, as a share of the seam's length. The place is a fraction of the edge from its
/// first point. `None` when the seam does not hold it.
#[must_use]
pub fn place_on_seam(design: &Design, seam: &Seam, edge: &EdgeName, at: f64) -> Option<f64> {
    let paths = paths(design, seam);
    let mut legs = paths.iter().flat_map(|path| &path.legs);
    legs.find_map(|leg| {
        let is_here = leg.run.piece == edge.piece && leg.run.edge == edge.edge;
        is_here.then(|| leg.on_layer(at))?
    })
}

/// The lines on each piece along a part of a seam, between two fractions of its length.
pub(crate) fn lines_between<'a>(
    design: &Design,
    seam: &'a Seam,
    (from, to): (f64, f64),
) -> Vec<(&'a str, Vec<Point>)> {
    let paths = paths(design, seam);
    let line = |leg: &Leg<'a>| {
        let (a, b) = (from.max(leg.begin), to.min(leg.end));
        let (first, last) = (leg.on_edge(a), leg.on_edge(b));
        let line = || leg.shape.between(first.min(last), first.max(last));
        (a < b).then(|| (leg.run.piece.as_str(), line()))
    };
    paths
        .iter()
        .flat_map(|p| &p.legs)
        .filter_map(line)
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

/// How many darts and pleats a layer passes.
pub(crate) fn pleats_across(design: &Design, seam: &Seam, layer: usize) -> usize {
    let between = |pair: &[EdgeRun]| {
        let [here, there] = pair else { return 0 };
        let panel = design.panel_of(&here.piece);
        let Some(panel) = panel.filter(|_| here.piece == there.piece) else {
            return 0;
        };
        let count = panel.outline.len();
        let place = |run: &EdgeRun| panel.outline.iter().position(|e| *e == run.edge);
        let (Some(here), Some(there)) = (place(here), place(there)) else {
            return 0;
        };
        let is_leg = |at: usize| {
            let edge = &panel.outline[at % count];
            panel.darts.values().any(|d| d.legs.contains(edge))
        };
        // The layer can follow the outline either way.
        let mut ways = [(here, there), (there, here)]
            .into_iter()
            .map(|(from, to)| {
                let legs = 1..(to + count - from) % count;
                legs.clone()
                    .all(|i| is_leg(from + i))
                    .then(|| legs.len() / 2)
            });
        ways.find_map(|way| way).unwrap_or(0)
    };
    let runs = &seam.layers[layer].runs;
    runs.windows(2).map(between).sum()
}

/// The part of an edge as its author knows it, when it lies on one that darts or pleats have split: fractions of the
/// whole edge.
fn on_whole_edge(design: &Design, run: &EdgeRun) -> Option<EdgeRun> {
    let panel = design.panel_of(&run.piece)?;
    let split = panel.darts.values();
    let mut split = split.filter_map(|d| panel.chains.get_key_value(&d.edge));
    let (name, parts) = split.find(|(_, parts)| parts.contains(&run.edge))?;
    let length = |part: &String| {
        let shape = EdgeShape::new(panel, panel.edges.get(part)?)?;
        Some(shape.length_mm)
    };
    let lengths: Vec<f64> = parts.iter().map(length).collect::<Option<_>>()?;
    let own = parts.iter().position(|part| *part == run.edge)?;
    let before: f64 = lengths[..own].iter().sum();
    let all: f64 = lengths.iter().sum();
    let on = |at: f64| (before + at * lengths[own]) / all.max(1e-9);
    Some(EdgeRun {
        piece: run.piece.clone(),
        edge: name.clone(),
        start: on(run.start),
        end: on(run.end),
    })
}

/// An edge, and a place on it, by the name and the fraction that its author knows.
pub(crate) fn known_place(design: &Design, piece: &str, edge: &str, at: f64) -> (String, f64) {
    let here = EdgeRun {
        piece: piece.to_owned(),
        edge: edge.to_owned(),
        start: at,
        end: at,
    };
    let here = on_whole_edge(design, &here).unwrap_or(here);
    (format!("{piece}.{}", here.edge), here.start)
}

/// Runs that follow each other on one split edge as one part of it, and how many they are.
fn merged(design: &Design, runs: &[EdgeRun]) -> Option<(EdgeRun, usize)> {
    const SAME: f64 = 1e-6;
    let mut all = runs.iter().map(|run| on_whole_edge(design, run));
    let mut one = all.next()??;
    let mut used = 1;
    for next in all.map_while(|next| next) {
        if next.piece != one.piece || next.edge != one.edge {
            break;
        }
        if (next.start - one.end).abs() < SAME {
            one.end = next.end;
        } else if (next.end - one.start).abs() < SAME {
            one.start = next.start;
        } else {
            break;
        }
        used += 1;
    }
    // The sum of the parts can miss the end by a rounding error.
    if one.end > 1.0 - SAME {
        one.end = 1.0;
    }
    Some((one, used))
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
        let longest =
            longest.map(|(name, parts)| (EdgeRun::whole(&first.piece, name), parts.len()));
        let known = longest.or_else(|| merged(design, rest));
        let (run, used) = known.unwrap_or_else(|| (first.clone(), 1));
        let part = if run.is_whole() {
            String::new()
        } else {
            format!(
                " ({:.0} to {:.0} percent)",
                run.start * 100.0,
                run.end * 100.0
            )
        };
        out.push(format!("{}.{}{part}", run.piece, run.edge));
        rest = &rest[used..];
    }
    out
}

/// The edge that a run lies on, by the name that an author knows, also when a dart or a fold has split
/// the edge and the run is on one part of it.
pub(crate) fn edge_name(design: &Design, run: &EdgeRun) -> String {
    let chains = design.panel_of(&run.piece).map(|p| &p.chains);
    let of = |(_, parts): &(&String, &Vec<String>)| parts.contains(&run.edge);
    let chain = chains.into_iter().flatten().find(of);
    format!(
        "{}.{}",
        run.piece,
        chain.map_or(&run.edge, |(name, _)| name)
    )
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

/// The parts of an edge that a set of seams leaves open.
pub(crate) fn open_length(design: &Design, piece: &str, edge: &str, sewn: &BTreeSet<&str>) -> f64 {
    let Some(panel) = design.panel_of(piece) else {
        return 0.0;
    };
    let Some(shape) = panel.edges.get(edge).and_then(|e| EdgeShape::new(panel, e)) else {
        return 0.0;
    };
    let mut covered: Vec<(f64, f64)> = design
        .seams
        .iter()
        .filter(|(name, _)| sewn.contains(name.as_str()))
        .flat_map(|(_, seam)| seam.layers.iter().flat_map(|l| &l.runs))
        .filter(|r| r.piece == piece && r.edge == edge)
        .map(|r| (r.start, r.end))
        .collect();
    covered.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut open, mut reached) = (0.0, 0.0_f64);
    for (start, end) in covered {
        open += (start - reached).max(0.0);
        reached = reached.max(end);
    }
    (open + (1.0 - reached).max(0.0)) * shape.length_mm
}

/// True when an end of a seam does not show on the fabric: it is inside an edge, or where two
/// edges run on into each other.
pub(crate) fn runs_on(design: &Design, leg: &Leg, end: f64) -> bool {
    let at = leg.on_edge(end);
    if leg.shape.is_inside(at, SAME_PLACE_MM) {
        return true;
    }
    let Some(panel) = design.panel_of(&leg.run.piece) else {
        return false;
    };
    let edge = &panel.edges[&leg.run.edge];
    let corner = if at < 0.5 { &edge.from } else { &edge.to };
    let is_smooth = |angle: f64| (angle - 180.0).abs() < SMOOTH_DEG;
    corner_angles(panel)
        .iter()
        .any(|(name, angle)| name == corner && is_smooth(*angle))
}
