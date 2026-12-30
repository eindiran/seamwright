//! How well each step can be sewn: whether the work gets under the foot, fits around the machine, and
//! lies flat where it is stitched.
//!
//! Each step is looked at in the state that the work has before it. The limits of what fits come from
//! the machine. The limits of what is difficult are rules of thumb, named where they are used.

pub(crate) mod clip;
pub(crate) mod fullness;
mod gap;
mod hem;
mod machine;
mod passage;
pub(crate) mod points;
mod room;
pub(crate) mod spread;
mod surface;
mod thickness;

use std::collections::BTreeSet;

use kurbo::Point;

use crate::geometry::joined::Groups;
use crate::geometry::outline::{EdgeShape, SMOOTH_DEG, corner_angles, outward};
use crate::geometry::path::{Leg, Path, SAME_PLACE_MM, edge_names, paths};
use crate::geometry::stitched;
use crate::geometry::trim::{chains, corners, finished_length_mm};
use crate::pattern::laid_on;
use crate::sewability::hem::stretch_along;
use crate::sewability::machine::{FOOT, REACH};
use crate::sewability::room::{Course, INSIDE_MM, Inside, WIDE_MM, course, goes_over, ring};
use crate::sewability::spread::{Outlines, Side, Spread};
use crate::sewability::thickness::{Stack, thickness};
use crate::work::Work;
use crate::work::nest::lies_double;
use crate::{
    Attached, Code, Construction, Design, Diagnostic, EdgeName, EdgeRun, Face, Finish, Kind, Layer,
    Made, Operation, Seam, SeamKind, Smocking, Stitching, StripFold, Target,
};

/// How well a step can be sewn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Ease {
    /// The work lies flat, or as it wants to.
    Natural,
    /// It can be done with care, by hand, or with a trick.
    Difficult,
    Impossible,
}

/// What is not natural about a step, in the state that the work has before it.
pub(crate) fn rate(work: &Work, outlines: &Outlines, index: usize) -> Vec<Diagnostic> {
    let handling = Handling {
        design: work.design(),
        work,
        outlines,
    };
    let mut found = rate_quickly(work, outlines, index);
    if let Operation::Turn { through } = &work.design().steps[index].operation {
        let way = work.way_in(through, "reached").ok();
        let behind = way.and_then(|way| handling.narrow_place(way.piece));
        found.extend(behind.map(|behind| tell(&format!("step {}", index + 1), behind)));
    }
    found
}

/// As [`rate`], without looking for narrow places behind an opening, which takes long and hardly depends on the order.
pub(crate) fn rate_quickly(work: &Work, outlines: &Outlines, index: usize) -> Vec<Diagnostic> {
    let design = work.design();
    let step = &design.steps[index];
    let handling = Handling {
        design,
        work,
        outlines,
    };
    let mut found = Vec::new();
    // A hem that is only pressed is rated when it is stitched down.
    if !is_stitched_down_later(design, index) {
        found.extend(handling.of(&step.operation));
    }
    found.extend(handling.quilt(&step.operation, step.note.as_deref()));
    let number = format!("step {}", index + 1);
    found.into_iter().map(|f| tell(&number, f)).collect()
}

/// What is not natural about the making of the straps, before the first step.
pub(crate) fn rate_straps(work: &Work, outlines: &Outlines) -> Vec<Diagnostic> {
    let design = work.design();
    let handling = Handling {
        design,
        work,
        outlines,
    };
    let of = |name: &String| {
        let found = handling.make(name).into_iter();
        let at = design.source(Kind::Trim, name);
        let what = format!("strap \"{name}\"");
        found
            .map(|f| tell(&what, f).at(at.clone()))
            .collect::<Vec<_>>()
    };
    design.trims.keys().flat_map(of).collect()
}

fn tell(what: &str, (ease, reason, instead): Found) -> Diagnostic {
    let found = if ease == Ease::Impossible {
        let message = format!("{what} cannot be sewn like this: {reason}");
        Diagnostic::warning(Code::CannotSew, message)
    } else {
        Diagnostic::note(Code::HardToSew, format!("{what}: {reason}"))
    };
    match instead {
        Some(instead) => found.with_help(instead),
        None => found,
    }
}

/// True for a hem that is stitched down when the patch that it belongs to is sewn on.
fn is_stitched_down_later(design: &Design, step: usize) -> bool {
    let Operation::Finish { edges } = &design.steps[step].operation else {
        return false;
    };
    let is_hem = |e: &EdgeName| {
        let finish = design.pieces[&e.piece].finishes.get(&e.edge);
        matches!(finish, Some(Finish::Hem { .. }))
    };
    design.steps[step + 1..].iter().any(|s| match &s.operation {
        Operation::SewOn { edges: sewn, .. } => edges.iter().all(|e| is_hem(e) && sewn.contains(e)),
        _ => false,
    })
}

/// How it is, why, and another way.
pub(crate) type Found = (Ease, String, Option<String>);

fn unless_natural(ease: Ease, reason: String, instead: Option<String>) -> Vec<Found> {
    if ease == Ease::Natural {
        return Vec::new();
    }
    vec![(ease, reason, instead)]
}

/// How far a layer turns from one of its edges to the next.
fn bend_deg(here: &Leg, there: &Leg) -> f64 {
    // The direction of travel along the layer, from two places close to the joint.
    const STEP: f64 = 0.02;
    let toward = |leg: &Leg, a: f64, b: f64| {
        let at = |share: f64| {
            leg.shape
                .at(leg.on_edge(leg.begin + share * (leg.end - leg.begin)))
                .0
        };
        at(b) - at(a)
    };
    let (a, b) = (toward(here, 1.0 - STEP, 1.0), toward(there, 0.0, STEP));
    a.cross(b).atan2(a.dot(b)).abs().to_degrees()
}

/// The piece that a part of a layer runs along, when it runs on without a corner. Edges that follow
/// each other in different pieces have no common shape.
fn smooth_piece<'a>(path: &Path<'a>, from: f64, to: f64) -> Option<&'a str> {
    let is_in = |leg: &&Leg| leg.begin < to - 1e-6 && leg.end > from + 1e-6;
    let legs: Vec<&Leg> = path.legs.iter().filter(is_in).collect();
    let end = |leg: &Leg, at: f64| leg.shape.at(leg.on_edge(at)).0;
    let is_smooth = |pair: &[&Leg]| {
        let gap = end(pair[0], pair[0].end).distance(end(pair[1], pair[1].begin));
        pair[0].run.piece == pair[1].run.piece
            && gap <= SAME_PLACE_MM
            && bend_deg(pair[0], pair[1]) <= SMOOTH_DEG
    };
    let piece = legs.first()?.run.piece.as_str();
    legs.windows(2).all(is_smooth).then_some(piece)
}

pub(crate) struct Handling<'a, 'w> {
    design: &'a Design,
    work: &'w Work<'a>,
    outlines: &'w Outlines,
}

impl<'a> Handling<'a, '_> {
    fn of(&self, operation: &'a Operation) -> Vec<Found> {
        match operation {
            Operation::Sew { seam } => self.sew(seam),
            Operation::Finish { edges } => self.finish(edges),
            Operation::Topstitch {
                target: Target::Seam { seam },
            } => {
                let mut found = self.topstitch(seam);
                found.extend(thickness(
                    self.pressed_thickness(&paths(self.design, &self.design.seams[seam])),
                    &format!("the stitching along seam \"{seam}\""),
                    "leave this stitching out, or put the padding in after it",
                ));
                found
            }
            Operation::Close { seam } => self.close(seam).into_iter().collect(),
            Operation::Turn { through } => self.turn(through).into_iter().collect(),
            Operation::Stuff {
                through,
                size_mm: Some(size),
                ..
            } => self.pad(through, *size).into_iter().collect(),
            Operation::Stuff { through, .. } => self.stuff(through).into_iter().collect(),
            Operation::SewOn {
                piece,
                onto,
                at,
                edges,
            } => {
                let place = laid_on(self.design, piece, onto, *at);
                let corners = self.design.panel_of(piece).map(|p| p.points.values());
                let outline: Vec<Point> =
                    corners.into_iter().flatten().map(|p| place(*p)).collect();
                let mut found = self.onto_tube(&format!("\"{piece}\""), onto, &outline);
                found.extend(self.tight_curve(piece, edges));
                found
            }
            Operation::Attach { what, piece, mark } => self.attach(what, piece, mark),
            Operation::Stitch { piece, along } => self.stitch(piece, along),
            Operation::Smock(Smocking { piece, lines, .. }) => {
                // Worked by hand, so only a form that is closed is in the way.
                let what = format!("the smocking on \"{piece}\"");
                let lines = lines.iter().map(|line| (piece.as_str(), line.as_slice()));
                let mut found = self.on_flat_work(&what, lines);
                found.retain(|(ease, ..)| *ease == Ease::Impossible);
                found
            }
            Operation::Set { closure, half } => {
                let closure = &self.design.closures[closure];
                let halves = closure.halves.iter().enumerate();
                let set = halves.filter(|(i, _)| half.is_none_or(|half| half == *i));
                let hard =
                    set.filter_map(|(_, half)| self.set(&closure.what, &half.piece, half.at));
                hard.take(1).collect()
            }
            Operation::Zip { seam, .. } => self.zip(seam),
            _ => Vec::new(),
        }
    }

    /// Layers that are quilted together. Basting by hand goes through anything.
    fn quilt(&self, operation: &'a Operation, note: Option<&str>) -> Option<Found> {
        let Operation::Stack { pieces, .. } = operation else {
            return None;
        };
        if !note?.to_lowercase().contains("quilt") {
            return None;
        }
        let layers: Option<Stack> = pieces.iter().map(|p| self.thickness_of(p)).sum();
        thickness(
            layers,
            "what is quilted",
            "use thinner batting or fewer layers, or tie the layers together by hand every 10 cm",
        )
    }

    /// A patch with a small curve is turned under the needle every few stitches.
    fn tight_curve(&self, piece: &str, edges: &[EdgeName]) -> Option<Found> {
        const TIGHT_MM: f64 = 12.0;
        /// The foot covers all of it, and nothing is left to hold.
        const LEAST_MM: f64 = 5.0;
        /// Smaller parts of a circle are corners that are rounded off.
        const ROUND_DEG: f64 = 60.0;
        let shapes = edges.iter().filter_map(|e| self.shape(e));
        let radii = shapes.filter_map(|(_, shape)| {
            let [leaving, arriving] = shape.end_directions;
            let turn = leaving.cross(arriving).atan2(leaving.dot(arriving)).abs();
            (turn.to_degrees() > ROUND_DEG).then(|| shape.length_mm / turn)
        });
        let radius = radii.fold(f64::INFINITY, f64::min);
        let ease = match radius {
            r if r < LEAST_MM => Ease::Impossible,
            r if r < TIGHT_MM => Ease::Difficult,
            _ => return None,
        };
        let reason = format!(
            "\"{piece}\" is stitched on around a curve with a radius of only {radius:.0} mm"
        );
        let instead = "sew it on by hand, or embroider it";
        Some((ease, reason, Some(instead.to_owned())))
    }

    /// The stuffing of a limb that the seam catches lies beside the needle.
    fn beside_stuffing(&self, name: &str) -> Option<Found> {
        let caught = self.work.stuffed_in(name);
        (!caught.is_empty()).then(|| {
            let reason = format!(
                "{} is stuffed, and lies beside the needle in seam \"{name}\"",
                caught.join(" + ")
            );
            let instead =
                "leave the last 2 cm of it empty, baste its end flat, and use a zipper foot";
            (Ease::Difficult, reason, Some(instead.to_owned()))
        })
    }

    fn sew(&self, name: &str) -> Vec<Found> {
        /// Layers that part by this much over the length of the foot need pins and care in a ring.
        const APART_MM: f64 = 1.5;
        /// By this much they do not lie on each other in a flat seam either.
        const FAR_APART_MM: f64 = 4.0;
        let seam = &self.design.seams[name];
        if seam.kind.is_within_piece() {
            return Vec::new();
        }
        let paths = paths(self.design, seam);
        let length = paths.first().map_or(0.0, |p| p.length_mm);
        let what = format!("seam \"{name}\"");
        let mut found = Vec::new();
        // One closed layer is enough: a base that lies flat still goes around the end of its tube.
        let is_round = self.is_round(&paths);
        let legs = paths.iter().flat_map(|p| &p.legs);
        let give = self.give(legs.map(|leg| (leg.run.piece.as_str(), &leg.shape)));
        let joined = self.joined(None);
        let has_base = is_round
            && paths
                .iter()
                .any(|p| self.course_of(p, &joined) == Course::Flat);
        let instead = if has_base {
            let clipped =
                "clip the allowance of the tube every centimeter, and pin the quarters first";
            Some(clipped.to_owned())
        } else {
            self.lying_flat(&paths)
        };
        let ring = is_round.then(|| ring(length, give, &what, instead.clone()));
        let apart = self.layers_apart(seam, &paths);
        let is_apart = apart > FAR_APART_MM || (is_round && apart > APART_MM);
        let parts = format!("part by {apart:.1} mm over the length of the foot");
        match ring.flatten() {
            // Clipping makes no room for the foot.
            Some((Ease::Impossible, reason, _)) if has_base => {
                found.push((Ease::Impossible, reason, Some("sew it by hand".to_owned())));
            }
            Some((Ease::Difficult, reason, instead)) if is_apart => {
                let reason = format!("{reason}. Its layers curve against each other, and {parts}");
                found.push((Ease::Difficult, reason, instead));
            }
            Some(ring) => found.push(ring),
            None if is_apart => {
                let how = if is_round { ", in a closed ring" } else { "" };
                let reason =
                    format!("the layers of {what} curve against each other{how}: they {parts}");
                found.push((Ease::Difficult, reason, instead));
            }
            None => found.extend(self.base_with_corners(name, &paths, has_base)),
        }
        let stack = self.stack(seam, &paths);
        match self.over_a_zip(&paths) {
            Some((zipper, end)) if stack.is_none_or(|s| s.load_mm < end.load_mm) => {
                let what = format!("{what}, where it crosses the folded end of \"{zipper}\"");
                let thinner = "end the zip before the seam, with a tab of fabric over its end";
                found.extend(thickness(Some(end), &what, thinner));
            }
            _ => {
                let mut runs = seam.layers.iter().flat_map(|l| &l.runs);
                let is_pile = |run: &EdgeRun| {
                    let material = self.design.material_of(&run.piece);
                    material.is_some_and(thickness::has_pile)
                };
                let thinner = if seam.kind.is_enclosed() {
                    "kind = \"plain\" or \"lapped\" has half as many layers there"
                } else if runs.any(is_pile) {
                    "shave the pile off the allowances, or use a fabric with a shorter one"
                } else if seam.layers.len() < 3 {
                    "use a thinner fabric, or trim the allowances of the seams that cross it"
                } else {
                    "grade the allowances, or use a thinner fabric for the inner layers"
                };
                found.extend(thickness(stack, &what, thinner));
            }
        }
        if let Some((count, meeting)) = self.meeting(name, &joined)
            && stack.is_none_or(|s| s.load_mm < meeting.load_mm)
        {
            let what = format!("the point where {count} corners meet at {what}");
            let thinner = "stop each seam a centimeter before the point and cover the hole, or trim the allowances there, or take fewer pieces";
            found.extend(thickness(Some(meeting), &what, thinner));
        }
        found.extend(self.beside_stuffing(name));
        found.extend(fullness::rate(self.design, seam, &paths));
        found
    }

    /// A flat base with corners closes a tube. At each corner the whole tube turns with it.
    fn base_with_corners(&self, name: &str, paths: &[Path], has_base: bool) -> Option<Found> {
        /// A lower side is turned with two fingers.
        const LOW_MM: f64 = 150.0;
        const CORNER_DEG: f64 = 45.0;
        const SAME: f64 = 0.1;
        let joined = self.joined(None);
        let base = paths
            .iter()
            .find(|p| self.course_of(p, &joined) == Course::Flat);
        let base = &base.filter(|_| has_base)?.legs.first()?.run.piece;
        let corners = corner_angles(self.design.panel_of(base)?);
        if corners.iter().all(|(_, angle)| 180.0 - angle < CORNER_DEG) {
            return None;
        }
        let spread = Spread::new(self.outlines, self.work, self.design);
        let parts = self.outlines.sides(name);
        // Piping lies in the seam as well, and ends close by.
        let beside = |sides: &Vec<Side>, is_base: bool| {
            let those = sides.iter();
            let those = those.filter(|side| self.outlines.is_of(side, base) == is_base);
            those.map(|side| spread.beside(side)).fold(0.0, f64::max)
        };
        let some = parts.iter().step_by((parts.len() / 12).max(1));
        // Another flat piece goes on as far as the base does. What goes on further stands up.
        let stands = some.map(|(_, sides)| (beside(sides, false), beside(sides, true)));
        let stands = stands.map(|(high, flat)| {
            if (high - flat).abs() < SAME * flat {
                0.0
            } else {
                high
            }
        });
        let mut high: Vec<f64> = stands.collect();
        high.sort_by(f64::total_cmp);
        let high = *high.get(high.len() / 2)?;
        (high > LOW_MM).then(|| {
            let high = if high.is_finite() { format!("{high:.0} mm of the work") } else { "all of the work".to_owned() };
            let reason = format!(
                "\"{base}\" has corners, and closes a form in seam \"{name}\": {high} stand up beside the needle, and are turned with it at each corner"
            );
            let instead = "clip the allowance beside each corner, and sew each side for itself, from its middle out";
            (Ease::Difficult, reason, Some(instead.to_owned()))
        })
    }

    /// How far two neighboring layers part over the length of the foot, where it is most. Seen from
    /// above, one bends to the left where the other one bends to the right.
    fn layers_apart(&self, seam: &Seam, paths: &[Path]) -> f64 {
        const PLACES: u32 = 60;
        let sag = |layer: usize, from: f64, to: f64| -> Option<f64> {
            // The zip between two edges is no curve of them.
            let mut zips = paths[layer].zips.iter();
            if zips.any(|zip| from < zip.end && zip.begin < to) {
                return None;
            }
            let piece = smooth_piece(&paths[layer], from, to)?;
            let mirrored = self.design.pieces.get(piece)?.mirrored;
            let is_over = (seam.layers[layer].face == Face::Down) != mirrored;
            let at = |f: f64| {
                let leg = paths[layer].leg_at(f)?;
                let p = leg.shape.at(leg.on_edge(f)).0;
                Some(if is_over { Point::new(-p.x, p.y) } else { p })
            };
            // Just inside, because a leg may start or end there.
            let (a, b) = (at(from + 1e-6)?, at(to - 1e-6)?);
            let along = b - a;
            Some(along.cross(at(f64::midpoint(from, to))? - a) / along.hypot().max(1e-9))
        };
        let length = paths.first().map_or(0.0, |p| p.length_mm);
        let foot = FOOT / length.max(1e-9);
        if foot >= 1.0 || seam.kind == SeamKind::Lapped {
            return 0.0;
        }
        let places = (0..=PLACES).map(|i| (1.0 - foot) * f64::from(i) / f64::from(PLACES));
        let apart = places.flat_map(|from| {
            (1..paths.len()).filter_map(move |layer| {
                Some((sag(layer - 1, from, from + foot)? - sag(layer, from, from + foot)?).abs())
            })
        });
        // What stretches takes on the curve of the other layer, within the width of the allowance.
        let widths = seam.layers.iter().map(|l| l.allowance_mm);
        let width = widths.fold(5.0, f64::max);
        let legs = paths.iter().flat_map(|p| &p.legs);
        let gives = legs.map(|leg| {
            stretch_along(
                self.design,
                &leg.run.piece,
                leg.shape.at(leg.on_edge(leg.begin)).1,
            )
        });
        let give = gives.fold(0.0, f64::max);
        let taken = give / width * FOOT.powi(2) / 8.0;
        (apart.fold(0.0, f64::max) - taken).max(0.0)
    }

    fn finish(&self, edges: &[EdgeName]) -> Vec<Found> {
        let mut found = Vec::new();
        let joined = self.joined(None);
        let chains = chains(self.design, edges, &joined);
        for chain in &chains {
            let corners = corners(self.design, chain);
            let line = |joined: &Groups| course(&corners, joined);
            if line(&joined) == Course::Round {
                let around = finished_length_mm(self.design, chain);
                let names = edge_names(self.design, chain).join(" + ");
                let shapes: Vec<(&str, EdgeShape)> =
                    chain.iter().filter_map(|e| self.shape(e)).collect();
                let give = self.give(shapes.iter().map(|(piece, shape)| (*piece, shape)));
                found.extend(ring(around, give, &names, self.flat(&[&line])));
            }
        }
        found.extend(edges.iter().filter_map(|e| hem::on_curve(self.design, e)));
        found.extend(hem::in_corner(self.design, edges));
        let thick: Vec<(Stack, &Vec<EdgeName>)> = chains
            .iter()
            .map(|chain| (self.hem_thickness(chain, &joined), chain))
            .collect();
        let thickest = |work: Option<&[&str]>| {
            let is_in = |(_, chain): &&(Stack, &Vec<EdgeName>)| {
                work.is_none_or(|w| w.contains(&chain[0].piece.as_str()))
            };
            let found = thick.iter().filter(is_in);
            found
                .max_by(|a, b| a.0.load_mm.total_cmp(&b.0.load_mm))
                .copied()
        };
        // A lining is folded over together with the shell that it was put into.
        let nested = self.work.nested.iter().filter_map(|([inner, outer], _)| {
            let (inside, around) = (thickest(Some(inner))?, thickest(Some(outer))?);
            Some((inside.0 + around.0, around.1))
        });
        let both = nested.max_by(|a, b| a.0.load_mm.total_cmp(&b.0.load_mm));
        if let Some((stack, chain)) = both.or_else(|| thickest(None)) {
            let names = edge_names(self.design, chain).join(" + ");
            found.extend(thickness(
                Some(stack),
                &names,
                "fold the hem once, or trim the allowances that lie inside it",
            ));
        }
        found
    }

    fn shape<'e>(&self, edge: &'e EdgeName) -> Option<(&'e str, EdgeShape)> {
        let panel = self.design.panel_of(&edge.piece)?;
        let shape = EdgeShape::new(panel, panel.edges.get(&edge.edge)?)?;
        Some((edge.piece.as_str(), shape))
    }

    /// An opening that goes around a corner of the work.
    fn close(&self, name: &str) -> Option<Found> {
        const CORNER_DEG: f64 = 45.0;
        /// More of an edge would leave no seam beside the opening.
        const MOST: f64 = 0.6;
        let seam = &self.design.seams[name];
        let (from, to) = seam.opening?;
        let paths = paths(self.design, seam);
        let pairs = paths.first()?.legs.windows(2);
        let is_corner = |pair: &&[Leg]| {
            pair[0].run.piece == pair[1].run.piece && bend_deg(&pair[0], &pair[1]) > CORNER_DEG
        };
        let corners: Vec<f64> = pairs.filter(is_corner).map(|pair| pair[1].begin).collect();
        if !corners
            .iter()
            .any(|at| from + 0.005 < *at && *at < to - 0.005)
        {
            return None;
        }
        let stops: Vec<f64> = [0.0].into_iter().chain(corners).chain([1.0]).collect();
        let sides = stops.windows(2).map(|s| (s[1] - s[0], s[0]));
        let (long, start) = sides.max_by(|a, b| a.0.total_cmp(&b.0))?;
        let half = (to - from).min(MOST * long) / 2.0;
        let [low, high] = [-half, half].map(|by| 100.0 * (start + long / 2.0 + by));
        let reason = format!(
            "the opening of seam \"{name}\" goes around a corner, which is hard to close neatly"
        );
        let instead = format!("between two corners: opening = ({low:.0} * pct, {high:.0} * pct)");
        Some((Ease::Difficult, reason, Some(instead)))
    }

    /// Stitches along a seam that is sewn already.
    fn topstitch(&self, name: &str) -> Vec<Found> {
        let seam = &self.design.seams[name];
        let paths = paths(self.design, seam);
        let length = paths.first().map_or(0.0, |p| p.length_mm);
        let what = format!("the stitching along seam \"{name}\"");
        if self.is_round(&paths) {
            let legs = paths.iter().flat_map(|p| &p.legs);
            let give = self.give(legs.map(|leg| (leg.run.piece.as_str(), &leg.shape)));
            let ring = ring(length, give, &what, self.lying_flat(&paths));
            return ring.into_iter().collect();
        }
        if self.is_edge(name) {
            return Vec::new();
        }
        let Some(first) = paths.first() else {
            return Vec::new();
        };
        // The place that is hardest to get to decides.
        let place = |at: f64| {
            let leg = first.leg_at(at)?;
            let (on_seam, along) = leg.shape.at(leg.on_edge(at));
            let beside = on_seam - 10.0 * outward(along);
            let piece = leg.run.piece.as_str();
            let inside = self.inside(piece, &[beside]);
            let ease = match &inside {
                Inside::Tube(t) => self.reach_into(piece, t.around_mm, t.depth_mm).0,
                _ => Ease::Natural,
            };
            Some((ease, piece, inside))
        };
        let places = [0.5, 0.1, 0.9].into_iter().filter_map(place);
        let hardest = places.reduce(|a, b| if b.0 > a.0 { b } else { a });
        let Some((_, piece, inside)) = hardest else {
            return Vec::new();
        };
        let tube = match inside {
            Inside::Tube(tube) => tube,
            Inside::Flat => {
                // The better side goes to the right.
                let spread = Spread::new(self.outlines, self.work, self.design);
                let narrow = |sides: &Vec<Side>| {
                    let ways = sides.iter().map(|side| spread.beside(side));
                    ways.fold(f64::INFINITY, f64::min)
                };
                let parts = self.outlines.sides(name);
                let every = (parts.len() / 12).max(1);
                let parts = parts
                    .iter()
                    .step_by(every)
                    .filter(|(_, sides)| sides.len() > 1);
                let all: Vec<f64> = parts.map(|(_, sides)| narrow(sides)).collect();
                let open = all.iter().copied().filter(|right| right.is_finite());
                // Some ways end in a sleeve, or another closed part of open work.
                let right = if 2 * open.clone().count() >= all.len() {
                    open.fold(0.0, f64::max)
                } else {
                    f64::INFINITY
                };
                return self.roll(&what, piece, right).into_iter().collect();
            }
            Inside::Closed(_) => return Vec::new(),
        };
        // A straight line along the arm needs no room to turn.
        if goes_over(tube.around_mm) && tube.depth_mm <= REACH {
            return Vec::new();
        }
        let (ease, reason) = self.reach_into(piece, tube.around_mm, tube.depth_mm);
        let others: BTreeSet<&str> = tube.seams.into_iter().filter(|s| *s != name).collect();
        let instead = self
            .last_sewn(&others)
            .map(|other| format!("sew and topstitch it before seam \"{other}\" closes the tube"));
        unless_natural(ease, format!("{what} runs inside {reason}"), instead)
    }

    /// True when the work was turned at a seam, which is an edge of it now: at the outline of a pillow, or
    /// where a lining meets its shell. A seam in the middle of a body stays inside it.
    fn is_edge(&self, name: &str) -> bool {
        let seam = &self.design.seams[name];
        let material = |piece: &str| self.design.pieces.get(piece).map(|p| &p.material);
        let mut pairs = seam.layers.windows(2).flat_map(|pair| {
            let of = |i: usize| pair[i].runs.iter().map(|r| r.piece.as_str());
            of(0).flat_map(move |a| of(1).map(move |b| [a.min(b), a.max(b)]))
        });
        pairs.any(|[a, b]| {
            // Two pieces that more than one seam holds lie on each other.
            let is_outline = || {
                let holds = |other: &str| {
                    let layers = &self.design.seams[other].layers;
                    let of = |piece: &str| {
                        let is_in = |l: &Layer| l.runs.iter().any(|r| r.piece == piece);
                        layers.iter().position(is_in)
                    };
                    of(a)
                        .zip(of(b))
                        .is_some_and(|(first, second)| first != second)
                };
                let forms = self.work.closed_forms(&[a, b]);
                forms.contains(&name) || self.work.sewn.iter().any(|o| *o != name && holds(o))
            };
            self.work.turned.contains(&[a, b]) && (material(a) != material(b) || is_outline())
        })
    }

    /// Something is stitched onto a piece, with these outermost places of the stitching.
    fn onto_tube(&self, what: &str, onto: &str, places: &[Point]) -> Vec<Found> {
        let named = what;
        let what = format!("{what} is stitched onto \"{onto}\"");
        let before = |seam: Option<&str>| {
            seam.map(|s| format!("sew it on before seam \"{s}\", while \"{onto}\" lies flat"))
        };
        if self.work.stuffed.contains(onto) {
            let forms = self.work.closed_forms(&self.work.joined_to(onto));
            let of_piece = forms
                .iter()
                .filter(|name| self.work.pieces_of(name).contains(onto));
            let instead = before(self.last_sewn(&of_piece.copied().collect()));
            let reason = format!("{what}, which is stuffed and does not lie flat under the foot");
            let by_hand = || Some("sew it on by hand".to_owned());
            return vec![(Ease::Impossible, reason, instead.or_else(by_hand))];
        }
        match self.inside(onto, places) {
            Inside::Flat => {
                let right = self.beside_patch(onto, places);
                let found = self.roll(&format!("the edge of {named}"), onto, right);
                found.into_iter().collect()
            }
            Inside::Closed(seam) => {
                let reason = format!("{what}, which is part of a closed form with no opening");
                vec![(Ease::Impossible, reason, before(seam))]
            }
            Inside::Tube(tube) => {
                let (ease, reason) = self.reach_into(onto, tube.around_mm, tube.depth_mm);
                let instead = before(self.closing_around(&tube.seams, onto));
                unless_natural(ease, format!("{what} inside {reason}"), instead)
            }
        }
    }

    /// The worst place of some lines that are worked where the work should lie flat.
    fn on_flat_work<'l>(
        &self,
        what: &str,
        lines: impl Iterator<Item = (&'l str, &'l [Point])>,
    ) -> Vec<Found> {
        let before = |seam: Option<&str>| {
            seam.map(|s| format!("do it before seam \"{s}\", while the work lies flat"))
        };
        let of_line = |(on, line): (&str, &[Point])| match self.inside(on, line) {
            Inside::Flat => self.roll(what, on, self.beside_line(on, line)),
            Inside::Closed(seam) => {
                let reason = format!("{what} goes through a closed form with no opening");
                Some((Ease::Impossible, reason, before(seam)))
            }
            Inside::Tube(tube) => {
                let (ease, reason) = self.reach_into(on, tube.around_mm, tube.depth_mm);
                let instead = before(self.last_sewn(&tube.seams));
                (ease != Ease::Natural)
                    .then(|| (ease, format!("{what} is inside {reason}"), instead))
            }
        };
        let mut found: Vec<Found> = lines.filter_map(of_line).collect();
        found.sort_by_key(|(ease, ..)| *ease != Ease::Impossible);
        found.truncate(1);
        found
    }

    /// Lines of stitching through a piece and what lies under it.
    fn stitch(&self, piece: &'a str, along: &[Stitching]) -> Vec<Found> {
        let what = format!("the stitching on \"{piece}\"");
        if self.work.stuffed.contains(piece) {
            let reason = format!("{what} goes through work that is stuffed");
            let instead = "stitch it before the work is stuffed, or by hand";
            return vec![(Ease::Impossible, reason, Some(instead.to_owned()))];
        }
        let is_sewn = |seam: &str| self.work.sewn.contains(seam);
        let lines = |along| stitched::lines(self.design, piece, along, is_sewn);
        let lines: Vec<(&str, Vec<Point>)> = along.iter().flat_map(lines).collect();
        let lines = lines.iter().map(|(on, line)| (*on, line.as_slice()));
        let mut found = if lies_double(self.work, piece) {
            Vec::new()
        } else {
            self.on_flat_work(&what, lines)
        };
        let mut stacks = self.work.quilted.iter().flatten();
        if !stacks.any(|layer| layer.contains(&piece)) {
            let layers = "stack() the layers first to stitch through all of them";
            for (_, _, instead) in &mut found {
                let how = instead.take().map(|how| format!("{how}. Or {layers}"));
                *instead = how.or_else(|| Some(layers.to_owned()));
            }
        }
        found.extend(thickness(
            self.pressed_through(piece),
            &what,
            "use thinner batting or fewer layers, or tie the layers together by hand every 10 cm",
        ));
        found
    }

    /// What is pressed or riveted through a piece needs a tool on both of its sides.
    fn set(&self, what: &str, piece: &str, at: Point) -> Option<Found> {
        let is_sewn_on = ["button", "loop", "hook and eye"];
        if is_sewn_on
            .iter()
            .any(|word| what.to_lowercase().contains(word))
        {
            return None;
        }
        // A lined bag is reached through its mouth, with the lining between the tool and the shell.
        let is_lined = self
            .work
            .nested
            .iter()
            .any(|(both, _)| both.iter().flatten().any(|p| *p == piece));
        let Inside::Closed(seam) = self.inside(piece, &[at]) else {
            return None;
        };
        if is_lined {
            return None;
        }
        let reason = format!(
            "the {what} on \"{piece}\" is set from both sides, and the work is closed all around"
        );
        let instead = seam.map(|seam| format!("set it before seam \"{seam}\""));
        Some((Ease::Impossible, reason, instead))
    }

    /// The end of a strap, or something else, at a marked place.
    fn attach(&self, what: &Attached, piece: &str, mark: &str) -> Vec<Found> {
        if let Attached::Hardware { what } = what {
            let mark = self.design.panel_of(piece).and_then(|p| p.marks.get(mark));
            let place = mark.and_then(|mark| mark.first());
            return place
                .and_then(|at| self.set(what, piece, *at))
                .into_iter()
                .collect();
        }
        // A form is sewn on by hand.
        let Attached::Trim { trim: name, end } = what else {
            return Vec::new();
        };
        let places = self.design.panel_of(piece).and_then(|p| p.marks.get(mark));
        let places: Vec<Point> = places.into_iter().flatten().copied().collect();
        if self.work.stuffed.contains(piece) {
            // That is hand work, and an ordinary step.
            return Vec::new();
        }
        let named = format!("\"{name}\"");
        let mut found = self.onto_tube(&named, piece, &places);
        let is_shut = end.is_some_and(|end| self.is_shut(name, end));
        let strap = self.end_thickness(name, *end);
        let below = places.iter().filter_map(|p| self.thickness_at(piece, *p));
        let stack = strap.zip(below.reduce(Stack::max));
        let stack = stack.map(|(strap, below)| strap + below);
        let what = format!("the end of {named}");
        let thinner = if is_shut {
            "leave this end \"open\", zigzag over its raw edge, and stitch it down flat, or use a thinner fabric for the strap"
        } else {
            "use a thinner fabric for the strap, or sew it on beside the hem"
        };
        found.extend(thickness(stack, &what, thinner));
        found
    }

    /// A zip that is sewn into a gap of work that is closed all around.
    fn zip(&self, name: &str) -> Vec<Found> {
        let seam = &self.design.seams[name];
        let Some((start, end)) = seam.opening.filter(|(a, b)| *a > 0.005 && *b < 0.995) else {
            return Vec::new();
        };
        let paths = paths(self.design, seam);
        let gap = (end - start) * paths.first().map_or(0.0, |p| p.length_mm);
        let pieces = self.work.pieces_of(name);
        let work = pieces.first().map(|p| self.work.joined_to(p));
        let forms = self.work.closed_forms(&work.unwrap_or_default());
        let last: BTreeSet<&str> = forms.into_iter().filter(|other| *other != name).collect();
        let Some(last) = self.last_sewn(&last) else {
            return Vec::new();
        };
        if 2.0 * gap >= WIDE_MM {
            return Vec::new();
        }
        let reason = format!(
            "the zip goes into a gap of {gap:.0} mm in seam \"{name}\", and the work is closed all around. It is sewn from the inside of the gap, a little at a time"
        );
        let is_small = 2.0 * gap < INSIDE_MM;
        let ease = if is_small {
            Ease::Impossible
        } else {
            Ease::Difficult
        };
        let instead = format!("sew the zip in before seam \"{last}\", while the pieces lie flat");
        vec![(ease, reason, Some(instead))]
    }

    /// Turning a strap right side out, and the layers of a folded one.
    fn make(&self, name: &str) -> Vec<Found> {
        /// A tube as narrow as this needs a tool to turn it, and one below that does not turn.
        const TURNS_MM: f64 = 10.0;
        const LEAST_MM: f64 = 5.0;
        let trim = &self.design.trims[name];
        let Made::Fabric { fold, .. } = &trim.made else {
            return Vec::new();
        };
        let mut found = Vec::new();
        if *fold == StripFold::Tube && trim.width_mm <= TURNS_MM {
            let is_too_narrow = trim.width_mm < LEAST_MM;
            found.push((
                if is_too_narrow {
                    Ease::Impossible
                } else {
                    Ease::Difficult
                },
                format!(
                    "\"{name}\" is turned right side out, and is only {:.0} mm wide",
                    trim.width_mm
                ),
                Some("use fold = \"in_four\", which is not turned".into()),
            ));
        }
        if *fold == StripFold::None {
            return found;
        }
        let stack = self.thickness_of(name);
        let stack = stack.map(|t| t * f64::from(fold.layers()));
        let is_leather = self.design.material_of(name);
        let is_leather = is_leather.is_some_and(|m| m.construction == Construction::Leather);
        let thinner = if is_leather {
            "leave out fold: a strap of leather is one layer thick"
        } else {
            "use a thinner fabric, or fold the strip only once"
        };
        found.extend(thickness(stack, &format!("\"{name}\""), thinner));
        found
    }
}
