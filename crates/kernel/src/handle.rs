//! How well each step can be sewn: whether the work gets under the foot, fits around the machine, and
//! lies flat where it is stitched.
//!
//! Each step is looked at in the state that the work has before it. The limits of what fits come from
//! the machine. The limits of what is difficult are rules of thumb, named where they are used.

use std::collections::BTreeSet;

use kurbo::Point;
use seamwright_model::{
    Attached, Construction, Design, Ease, EdgeName, Face, Finish, Machine, Made, Obstacle,
    Operation, Seam, SeamKind, StripFold, Target,
};

use crate::check::open_length;
use crate::cut::SMOOTH_DEG;
use crate::hem::{self, stretch_along};
use crate::meet::{Groups, ends_of, joined_by, joints};
use crate::order::Work;
use crate::outline::{EdgeShape, distance_to, outward};
use crate::path::{Leg, Path, SAME_PLACE_MM, edge_names, paths};
use crate::surface::{Opening, Surface, Tube};
use crate::trims::{chains, corners, finished_length_mm, spans};

/// What is not natural about the steps of a design, in their order. The design must have no
/// structure errors.
#[must_use]
pub fn obstacles(design: &Design, machine: &Machine) -> Vec<Obstacle> {
    let mut work = Work::new(design);
    let mut out = Vec::new();
    for (i, step) in design.steps.iter().enumerate() {
        let handling = Handling {
            design,
            machine,
            work: &work,
        };
        let found = handling.of(&step.operation);
        out.extend(found.into_iter().map(|(ease, reason, instead)| Obstacle {
            step: i,
            ease,
            reason,
            instead,
        }));
        work.apply(&step.operation);
    }
    out
}

/// The foot and two fingers have to fit into a ring that is sewn from its inside.
const INSIDE_MM: f64 = 120.0;
/// A ring as large as this lies flat around the foot.
const WIDE_MM: f64 = 450.0;

/// How it is, why, and another way.
pub(crate) type Found = (Ease, String, Option<String>);

/// A seam that is pressed open has its allowance under the fabric on both sides.
const CROSSED: f64 = 2.0;

/// How a line of stitches closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Course {
    /// It has two ends.
    Open,
    /// It goes around a piece that lies flat.
    Flat,
    /// It goes around a tube.
    Round,
}

/// `ends` has the first and last corner of each edge that the line follows, in their order or not.
fn course(ends: &[[String; 2]], joined: &Groups) -> Course {
    let is_met = |i: usize, end: &String| {
        let others = ends.iter().enumerate().filter(|(j, _)| *j != i);
        let own = ends[i].iter().filter(|e| !std::ptr::eq(*e, end));
        let mut all = others.flat_map(|(_, e)| e).chain(own);
        let is_same = all.clone().any(|other| other == end);
        (
            is_same || all.any(|other| joined.has_both(end, other)),
            is_same,
        )
    };
    let met = ends
        .iter()
        .enumerate()
        .flat_map(|(i, pair)| pair.iter().map(move |e| (i, e)));
    let met: Vec<(bool, bool)> = met.map(|(i, end)| is_met(i, end)).collect();
    if met.iter().any(|(is_met, _)| !is_met) {
        Course::Open
    } else if met.iter().all(|(_, is_same)| *is_same) {
        Course::Flat
    } else {
        Course::Round
    }
}

/// Layers that lie on each other.
#[derive(Debug, Clone, Copy, Default)]
struct Stack {
    thick_mm: f64,
    /// As thick as the fabric that is as hard to sew.
    load_mm: f64,
}

impl Stack {
    fn max(self, other: Self) -> Self {
        if other.load_mm > self.load_mm {
            other
        } else {
            self
        }
    }
}

impl std::ops::Add for Stack {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self {
            thick_mm: self.thick_mm + other.thick_mm,
            load_mm: self.load_mm + other.load_mm,
        }
    }
}

impl std::ops::Mul<f64> for Stack {
    type Output = Self;
    fn mul(self, times: f64) -> Self {
        Self {
            thick_mm: self.thick_mm * times,
            load_mm: self.load_mm * times,
        }
    }
}

/// Where a place is in the work that is sewn so far.
enum Inside<'a> {
    /// The work can be spread flat there.
    Flat,
    Tube(Tube<'a>),
    /// Nothing is open. The seam is the last one that closed it.
    Closed(Option<&'a str>),
}

fn unless_natural(ease: Ease, reason: String, instead: Option<String>) -> Vec<Found> {
    if ease == Ease::Natural {
        return Vec::new();
    }
    vec![(ease, reason, instead)]
}

/// The piece that a part of a layer runs along, when it runs on without a corner. Edges that follow
/// each other in different pieces have no common shape.
fn smooth_piece<'a>(path: &Path<'a>, from: f64, to: f64) -> Option<&'a str> {
    let is_in = |leg: &&Leg| leg.begin < to - 1e-6 && leg.end > from + 1e-6;
    let legs: Vec<&Leg> = path.legs.iter().filter(is_in).collect();
    let end = |leg: &Leg, at: f64| leg.shape.at(leg.on_edge(at));
    let is_smooth = |pair: &[&Leg]| {
        // The direction of travel along the layer, from two places close to the joint.
        let step = 0.02;
        let toward = |leg: &Leg, a: f64, b: f64| {
            let width = leg.end - leg.begin;
            end(leg, leg.begin + b * width).0 - end(leg, leg.begin + a * width).0
        };
        let (a, b) = (toward(pair[0], 1.0 - step, 1.0), toward(pair[1], 0.0, step));
        let turn = a.cross(b).atan2(a.dot(b)).abs().to_degrees();
        let gap = end(pair[0], pair[0].end)
            .0
            .distance(end(pair[1], pair[1].begin).0);
        pair[0].run.piece == pair[1].run.piece && gap <= SAME_PLACE_MM && turn <= SMOOTH_DEG
    };
    let piece = legs.first()?.run.piece.as_str();
    legs.windows(2).all(is_smooth).then_some(piece)
}

struct Handling<'a, 'w> {
    design: &'a Design,
    machine: &'w Machine,
    work: &'w Work<'a>,
}

impl<'a> Handling<'a, '_> {
    fn of(&self, operation: &Operation) -> Vec<Found> {
        match operation {
            Operation::Sew { seam } => self.sew(seam),
            Operation::Finish { edges } => self.finish(edges),
            Operation::Topstitch {
                target: Target::Seam { seam },
            } => self.topstitch(seam),
            Operation::SewOn {
                piece, onto, at, ..
            } => {
                let outline: Option<Vec<Point>> = self.design.panel_of(piece).map(|p| {
                    let corners = p.points.values();
                    corners
                        .map(|c| Point::new(at.x_mm + c.x_mm, at.y_mm + c.y_mm))
                        .collect()
                });
                self.onto_tube(&format!("\"{piece}\""), onto, &outline.unwrap_or_default())
            }
            Operation::Make { trim } => self.make(trim),
            Operation::Attach { what, piece, mark } => self.attach(what, piece, mark),
            Operation::Zip { seam, .. } => self.zip(seam),
            _ => Vec::new(),
        }
    }

    /// What the seams that are sewn by now bring together.
    fn joined(&self, without: Option<&str>) -> Groups {
        let sewn = self.work.sewn.iter().filter(|n| Some(**n) != without);
        joined_by(self.design, sewn.map(|n| (*n, &self.design.seams[*n])))
    }

    /// How to do a step while the work lies flat: before the seams that closed its tubes. Each line of
    /// stitches is given as its course for a set of joined places, and those that go around a tube
    /// need one seam less each. `None` when no single seam opens one of them.
    fn flat(&self, lines: &[&dyn Fn(&Groups) -> Course]) -> Option<String> {
        let joined = self.joined(None);
        let sewn = self.design.steps.iter().filter_map(|s| match &s.operation {
            Operation::Sew { seam } => self.work.sewn.get(seam.as_str()).copied(),
            _ => None,
        });
        // The last seam is the easiest one to leave for later.
        let sewn: Vec<&str> = sewn.collect();
        let mut closing: Vec<&str> = Vec::new();
        for line in lines.iter().filter(|l| l(&joined) != Course::Open) {
            let opens = |name: &&&str| line(&self.joined(Some(name))) == Course::Open;
            let seam = *sewn.iter().rev().find(opens)?;
            if !closing.contains(&seam) {
                closing.push(seam);
            }
        }
        let names: Vec<String> = closing.iter().map(|n| format!("\"{n}\"")).collect();
        match &names[..] {
            [] => None,
            [one] => Some(format!(
                "do it before seam {one} closes the tube, while the work lies flat"
            )),
            [all @ .., last] => Some(format!(
                "do it while the work lies flat, before seams {} and {last} close the tubes, and sew those after it in one line",
                all.join(", ")
            )),
        }
    }

    /// A line of stitches around a tube of this length, all around.
    fn ring(&self, around: f64, give: f64, what: &str, instead: Option<String>) -> Option<Found> {
        let arm = self.machine.arm_around;
        // A knit is pulled over the arm with half of the stretch that is comfortable.
        if self.goes_over(around * (1.0 + give / 2.0)) {
            return None;
        }
        let arm = if arm > 0.0 {
            format!("does not go over the free arm, which is {arm:.0} mm around")
        } else {
            "has no free arm to go over".to_owned()
        };
        Some(if around < INSIDE_MM {
            let reason = format!(
                "{what} is a ring of {around:.0} mm. It {arm}, and is too small for the foot from its inside"
            );
            let instead = instead.unwrap_or_else(|| "sew it by hand".into());
            (Ease::Impossible, reason, Some(instead))
        } else {
            let reason = format!(
                "{what} is a ring of {around:.0} mm. It {arm}, so it is sewn from the inside of the ring, a little at a time"
            );
            (Ease::Difficult, reason, instead)
        })
    }

    /// The stretch of the piece that gives least along a line of stitches.
    fn give<'e>(&self, edges: impl Iterator<Item = (&'e str, &'e EdgeShape)>) -> f64 {
        let along = edges.map(|(piece, shape)| stretch_along(self.design, piece, shape.at(0.5).1));
        along.reduce(f64::min).unwrap_or(0.0)
    }

    /// A tube goes over the free arm, or is so wide that it lies flat around the foot without one.
    fn goes_over(&self, around: f64) -> bool {
        /// Two percent more is within what is sewn and measured.
        const CLOSE: f64 = 0.98;
        let arm = self.machine.arm_around;
        around >= WIDE_MM || (arm > 0.0 && around >= CLOSE * arm)
    }

    /// Whether a place inside a tube gets under the needle, from an opening at this distance.
    fn reach_into(&self, around: f64, depth: f64) -> (Ease, String) {
        /// A tube as wide as the body of a shirt is folded out of the way like a flat piece.
        const BODY_MM: f64 = 900.0;
        /// So close to its opening, for its way around, a tube on the arm still turns with the foot.
        const TURNS: f64 = 1.0 / 8.0;
        /// The end of a tube that does not go over the arm folds back by this much of its way around.
        const FOLDS_BACK: f64 = 1.0 / 3.0;
        /// How many times its reach a machine can take in when the tube is bunched up on the arm.
        const BUNCHED: f64 = 4.0;
        let (reach, room) = (self.machine.reach, BUNCHED * self.machine.reach);
        let tube = format!("a tube of {around:.0} mm around, {depth:.0} mm from its opening");
        if self.goes_over(around) {
            let ease = match (depth <= TURNS * around, depth <= room, around >= BODY_MM) {
                (true, ..) | (_, true, true) => Ease::Natural,
                (_, true, false) | (_, false, true) => Ease::Difficult,
                _ => Ease::Impossible,
            };
            let why = if depth > reach {
                format!(
                    "The machine reaches {reach:.0} mm, so the tube has to be bunched up on the way"
                )
            } else {
                "There is little room to turn the work in it, and to keep its other side away"
                    .to_owned()
            };
            (ease, format!("{tube}. {why}"))
        } else {
            let ease = if depth <= FOLDS_BACK * around {
                Ease::Difficult
            } else {
                Ease::Impossible
            };
            (
                ease,
                format!(
                    "{tube}. The tube does not go over the arm of the machine, and its end folds back by about {:.0} mm",
                    FOLDS_BACK * around
                ),
            )
        }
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
        let ring = is_round.then(|| self.ring(length, give, &what, instead.clone()));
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
            None => {}
        }
        found.extend(self.thickness(
            self.stack(seam, &paths),
            &what,
            "grade the allowances, or use a thinner fabric for the inner layers",
        ));
        found
    }

    fn is_round(&self, paths: &[Path]) -> bool {
        let joined = self.joined(None);
        let mut courses = paths.iter().map(|p| self.course_of(p, &joined));
        courses.any(|c| c == Course::Round)
    }

    fn lying_flat(&self, paths: &[Path]) -> Option<String> {
        let lines: Vec<_> = paths
            .iter()
            .map(|p| move |joined: &Groups| self.course_of(p, joined))
            .collect();
        let lines: Vec<&dyn Fn(&Groups) -> Course> = lines
            .iter()
            .map(|l| l as &dyn Fn(&Groups) -> Course)
            .collect();
        self.flat(&lines)
    }

    fn course_of(&self, path: &Path, joined: &Groups) -> Course {
        let Some((start, end)) = ends_of(self.design, path) else {
            return Course::Open;
        };
        let is_same = start == end;
        if !is_same && !joined.has_both(&start, &end) {
            return Course::Open;
        }
        let bands = self
            .work
            .folded_bands(&self.work.joined_to(&path.legs[0].run.piece));
        if path
            .legs
            .iter()
            .all(|leg| bands.contains(leg.run.piece.as_str()))
        {
            // The end of a band that is folded double, whose halves lie on each other.
            return Course::Open;
        }
        let inner = joints(self.design, path);
        if is_same && inner.iter().all(|(_, _, end, start)| end == start) {
            Course::Flat
        } else {
            Course::Round
        }
    }

    /// How far two neighboring layers part over the length of the foot, where it is most. Seen from
    /// above, one bends to the left where the other one bends to the right.
    fn layers_apart(&self, seam: &Seam, paths: &[Path]) -> f64 {
        const PLACES: u32 = 60;
        let sag = |layer: usize, from: f64, to: f64| -> Option<f64> {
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
        let foot = self.machine.foot_length / length.max(1e-9);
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
        let taken = give / width * self.machine.foot_length.powi(2) / 8.0;
        (apart.fold(0.0, f64::max) - taken).max(0.0)
    }

    /// Under the foot. Batting and felt give way, and other fabrics hardly do.
    fn thickness_of(&self, piece: &str) -> Option<Stack> {
        const BATTING_LEFT: f64 = 0.35;
        const LOFTY_MM: f64 = 1.5;
        const LEATHER: f64 = 2.0;
        let material = &self.design.panel_of(piece)?.material;
        let material = self.design.materials.get(material)?;
        let loose = material.thickness_mm.as_ref()?.value;
        let (left, load) = match material.construction {
            Construction::Nonwoven if loose > LOFTY_MM => (BATTING_LEFT, 1.0),
            Construction::Leather => (1.0, LEATHER),
            _ => (1.0, 1.0),
        };
        Some(Stack {
            thick_mm: left * loose,
            load_mm: load * left * loose,
        })
    }

    /// The layers under the needle at the place of a seam where most of them meet. `None` when a
    /// thickness is not known.
    fn stack(&self, seam: &Seam, paths: &[Path]) -> Option<Stack> {
        /// What is this close to a crossing seam lies under the same foot.
        const NEAR_MM: f64 = 12.0;
        let length = paths.first()?.length_mm.max(1e-9);
        let near = NEAR_MM / length;
        let mut places: Vec<f64> = vec![0.5];
        // For each layer, where another seam crosses it.
        let mut crossings: Vec<Vec<f64>> = Vec::new();
        for path in paths {
            let joints = joints(self.design, path).into_iter().zip(path.joints());
            let crossed = joints.filter(|((.., end, start), _)| end != start);
            crossings.push(crossed.map(|(_, at)| at).collect());
        }
        places.extend(crossings.iter().flatten());
        places.extend(seam.caught.iter().map(|c| c.at));
        let mut most = Stack::default();
        for place in places {
            let is_here = |at: &f64| (at - place).abs() <= near;
            let mut total = Stack::default();
            for (path, crossings) in paths.iter().zip(&crossings) {
                let one = self.thickness_of(&path.leg_at(place)?.run.piece)?;
                total = if crossings.iter().any(is_here) {
                    total + one * CROSSED
                } else {
                    total + one
                };
            }
            for caught in &seam.caught {
                let covers = spans(self.design, seam, caught);
                if covers
                    .iter()
                    .any(|(low, high)| low - near <= place && place <= high + near)
                {
                    total = total + self.strap_thickness(&caught.trim)?;
                }
            }
            most = most.max(total);
        }
        Some(most)
    }

    /// A strap with its folds. A bought one is not counted, because its thickness is not known.
    fn strap_thickness(&self, name: &str) -> Option<Stack> {
        let layers = match self.design.trims.get(name)?.made {
            Made::Fabric {
                fold: StripFold::InFour,
                ..
            } => 4.0,
            Made::Fabric { .. } => 2.0,
            Made::Bought { .. } => return Some(Stack::default()),
        };
        Some(self.thickness_of(name)? * layers)
    }

    /// `thinner` is what helps when it does not fit under the foot.
    fn thickness(&self, stack: Option<Stack>, what: &str, thinner: &str) -> Option<Found> {
        let (stack, machine) = (stack?, self.machine);
        let is_leather = stack.load_mm > stack.thick_mm;
        let double = if is_leather {
            ", and leather counts double"
        } else {
            ""
        };
        let reason = format!(
            "{:.1} mm of fabric lie on each other in {what}{double}",
            stack.thick_mm
        );
        if stack.load_mm > machine.lift {
            let reason = if is_leather {
                format!("{reason}. The machine sews {:.0} mm at most", machine.lift)
            } else {
                format!("{reason}, and {:.0} mm fit under the foot", machine.lift)
            };
            Some((Ease::Impossible, reason, Some(thinner.to_owned())))
        } else if stack.load_mm > machine.thickness {
            let instead = "use a strong needle, and turn the wheel by hand over the thickest place";
            Some((Ease::Difficult, reason, Some(instead.to_owned())))
        } else {
            None
        }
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
                found.extend(self.ring(around, give, &names, self.flat(&[&line])));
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
        let nested = self.work.nested.iter().filter_map(|[inner, outer]| {
            let (inside, around) = (thickest(Some(inner))?, thickest(Some(outer))?);
            Some((inside.0 + around.0, around.1))
        });
        let both = nested.max_by(|a, b| a.0.load_mm.total_cmp(&b.0.load_mm));
        if let Some((stack, chain)) = both.or_else(|| thickest(None)) {
            let names = edge_names(self.design, chain).join(" + ");
            found.extend(self.thickness(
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

    /// The layers of a hem at its thickest place, 0 where none is known.
    fn hem_thickness(&self, chain: &[EdgeName], joined: &Groups) -> Stack {
        /// The four layers of a felled or French seam, hammered flat.
        const ENCLOSED: f64 = 3.0;
        let layers = |e: &EdgeName| match self.design.pieces[&e.piece].finishes.get(&e.edge) {
            Some(Finish::Hem { folds, .. }) => {
                Some(self.thickness_of(&e.piece)? * f64::from(folds + 1))
            }
            _ => None,
        };
        let corners = corners(self.design, chain);
        let is_crossed = |joined: &Groups| {
            let mut all = corners.iter().flatten();
            all.any(|c| {
                let mut others = corners.iter().flatten();
                others.any(|o| o != c && joined.has_both(c, o))
            })
        };
        let most = chain.iter().filter_map(layers);
        let most = most.fold(Stack::default(), Stack::max);
        let seams = self.work.sewn.iter().map(|n| (*n, &self.design.seams[*n]));
        let enclosed =
            seams.filter(|(_, s)| matches!(s.kind, SeamKind::FlatFelled | SeamKind::French));
        if is_crossed(&joined_by(self.design, enclosed)) {
            most * ENCLOSED
        } else if is_crossed(joined) {
            most * CROSSED
        } else {
            most
        }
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
            let ring = self.ring(length, give, &what, self.lying_flat(&paths));
            return ring.into_iter().collect();
        }
        // Turned, the seam lies at the edge of the work. Otherwise it is inside a tube, whose other
        // side has to stay away from the needle.
        let is_turned = seam.layers.windows(2).any(|pair| {
            let of = |i: usize| pair[i].runs.iter().map(|r| r.piece.as_str());
            of(0).any(|a| of(1).any(|b| self.work.turned.contains(&[a.min(b), a.max(b)])))
        });
        let middle = paths.first().and_then(|p| p.leg_at(0.5));
        let (false, Some(leg)) = (is_turned, middle) else {
            return Vec::new();
        };
        let (on_seam, along) = leg.shape.at(leg.on_edge(0.5));
        let beside = on_seam - 10.0 * outward(along);
        let Inside::Tube(tube) = self.inside(&leg.run.piece, &[beside]) else {
            return Vec::new();
        };
        // A straight line along the arm needs no room to turn.
        if self.goes_over(tube.around_mm) && tube.depth_mm <= self.machine.reach {
            return Vec::new();
        }
        let (ease, reason) = self.reach_into(tube.around_mm, tube.depth_mm);
        let others: BTreeSet<&str> = tube.seams.into_iter().filter(|s| *s != name).collect();
        let instead = self
            .last_sewn(&others)
            .map(|other| format!("sew and topstitch it before seam \"{other}\" closes the tube"));
        unless_natural(ease, format!("{what} runs inside {reason}"), instead)
    }

    /// Whether some places of a piece are inside a tube by now, and the best way to them.
    fn inside(&self, piece: &str, places: &[Point]) -> Inside<'a> {
        let work = self.work.joined_to(piece);
        let forms = self.work.closed_forms(&work);
        let of_piece = forms
            .iter()
            .filter(|name| self.work.pieces_of(name).contains(piece));
        let closing = self.last_sewn(&of_piece.copied().collect());
        let is_open = |seam: &str| !self.work.closed.contains(seam);
        let sewn = || self.work.sewn.iter().copied();
        let edges = self.work.open_edges(&work);
        let wide = |e: &EdgeName| open_length(self.design, &e.piece, &e.edge, &self.work.sewn);
        let chains = chains(self.design, &edges, &self.joined(None));
        let ends = chains
            .iter()
            .map(|chain| Opening::of_edges(self.design, chain, chain.iter().map(wide).sum()));
        let bands = self.work.folded_bands(&work);
        let folds = bands.iter().filter_map(|band| self.fold_of(band));
        let gaps = sewn().filter(|n| is_open(n) && closing.is_some());
        let gaps = gaps.filter(|n| self.work.pieces_of(n).iter().any(|p| work.contains(p)));
        let gaps = gaps.filter_map(|n| Opening::of_gap(self.design, &self.design.seams[n]));
        let openings: Vec<Opening> = ends.chain(folds).chain(gaps).collect();
        if openings.is_empty() {
            let is_flat = closing.is_none() || self.is_stacked(piece);
            return if is_flat {
                Inside::Flat
            } else {
                Inside::Closed(closing)
            };
        }
        let surface = Surface::new(self.design, sewn(), is_open, (piece, places));
        let tubes = surface.tubes(&openings, piece, places);
        let best = tubes.into_iter().min_by(|a, b| {
            let [a_ease, b_ease] = [a, b].map(|t| self.reach_into(t.around_mm, t.depth_mm).0);
            a_ease.cmp(&b_ease).then(a.depth_mm.total_cmp(&b.depth_mm))
        });
        best.map_or(Inside::Flat, Inside::Tube)
    }

    /// The way in through a band that is folded double, at the edge that holds it.
    fn fold_of(&self, band: &str) -> Option<Opening<'a>> {
        let panel = self.design.panel_of(band)?;
        let is_held = |edge: &&String| {
            let mut seams = self.work.sewn.iter().map(|n| &self.design.seams[*n]);
            seams.any(|seam| {
                let mut runs = seam.layers.iter().flat_map(|l| &l.runs);
                let has_others = seam
                    .layers
                    .iter()
                    .flat_map(|l| &l.runs)
                    .any(|r| r.piece != band);
                has_others && runs.any(|r| r.piece == band && r.edge == **edge)
            })
        };
        let edge = EdgeName {
            piece: band.to_owned(),
            edge: panel.outline.iter().find(is_held)?.clone(),
        };
        let around = open_length(self.design, band, &edge.edge, &BTreeSet::new());
        Some(Opening::of_edges(self.design, &[edge], around))
    }

    /// Quilted or basted to other layers, so that nothing is between them.
    fn is_stacked(&self, piece: &str) -> bool {
        let steps = self.design.steps.iter().map(|s| &s.operation);
        steps
            .into_iter()
            .any(|o| matches!(o, Operation::Stack { pieces } if pieces.iter().any(|p| p == piece)))
    }

    /// The seam among these that is sewn after the others.
    fn last_sewn<'n>(&self, names: &BTreeSet<&'n str>) -> Option<&'n str> {
        let place = |name: &&str| {
            let mut steps = self.design.steps.iter();
            steps.position(|s| matches!(&s.operation, Operation::Sew { seam } if seam == name))
        };
        names.iter().copied().max_by_key(place)
    }

    /// Something is stitched onto a piece, with these outermost places of the stitching.
    fn onto_tube(&self, what: &str, onto: &str, places: &[Point]) -> Vec<Found> {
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
            Inside::Flat => Vec::new(),
            Inside::Closed(seam) => {
                let reason = format!("{what}, which is part of a closed form with no opening");
                vec![(Ease::Impossible, reason, before(seam))]
            }
            Inside::Tube(tube) => {
                let (ease, reason) = self.reach_into(tube.around_mm, tube.depth_mm);
                let instead = before(self.last_sewn(&tube.seams));
                unless_natural(ease, format!("{what} inside {reason}"), instead)
            }
        }
    }

    /// The end of a strap, or something else, at a marked place.
    fn attach(&self, what: &Attached, piece: &str, mark: &str) -> Vec<Found> {
        let (Attached::Trim { trim: name, .. } | Attached::Bow { bow: name }) = what;
        let places = self.design.panel_of(piece).and_then(|p| p.marks.get(mark));
        let places: Vec<Point> = places
            .into_iter()
            .flatten()
            .map(|p| Point::new(p.x_mm, p.y_mm))
            .collect();
        if self.work.stuffed.contains(piece) {
            // That is hand work, and an ordinary step.
            return Vec::new();
        }
        let named = format!("\"{name}\"");
        let mut found = self.onto_tube(&named, piece, &places);
        let strap = matches!(what, Attached::Trim { .. }).then(|| self.strap_thickness(name));
        let below = places.iter().filter_map(|p| self.thickness_at(piece, *p));
        let below = below.reduce(Stack::max);
        let stack = strap
            .flatten()
            .zip(below)
            .map(|(strap, below)| strap + below);
        let what = format!("the end of {named}");
        let thinner = "use a thinner fabric for the strap, or sew it on beside the hem";
        found.extend(self.thickness(stack, &what, thinner));
        found
    }

    /// The fabric at a place of a piece, with the hem that lies there by now.
    fn thickness_at(&self, piece: &str, at: Point) -> Option<Stack> {
        let panel = self.design.panel_of(piece)?;
        let hems = self.design.pieces[piece].finishes.iter();
        let folds = hems.filter_map(|(edge, finish)| match finish {
            Finish::Hem {
                depth_mm, folds, ..
            } if self.work.finished.contains(&(piece, edge.as_str())) => {
                let shape = EdgeShape::new(panel, panel.edges.get(edge)?)?;
                (distance_to(&shape.points, at) <= *depth_mm).then_some(*folds)
            }
            _ => None,
        });
        let folds = folds.max().unwrap_or(0);
        Some(self.thickness_of(piece)? * f64::from(folds + 1))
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
        let layers = if *fold == StripFold::InFour { 4.0 } else { 2.0 };
        let stack = self.thickness_of(name).map(|t| t * layers);
        let thinner = "use a thinner fabric, or fold the strip only once";
        found.extend(self.thickness(stack, &format!("\"{name}\""), thinner));
        found
    }
}
