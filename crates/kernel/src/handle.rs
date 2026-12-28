//! How well each step can be sewn: whether the work gets under the foot, fits around the machine, and
//! lies flat where it is stitched.
//!
//! Each step is looked at in the state that the work has before it. The limits of what fits come from
//! the machine. The limits of what is difficult are rules of thumb, named where they are used.

use std::collections::BTreeSet;
use std::f64::consts::PI;

use kurbo::{Point, Rect, Vec2};
use seamwright_model::{
    Attached, Construction, Design, Ease, EdgeName, Face, Finish, Layer, Machine, Made, Obstacle,
    Operation, Seam, SeamKind, StripFold, Target, TrimEnd,
};

use crate::check::open_length;
use crate::cut::SMOOTH_DEG;
use crate::hem::{self, stretch_along};
use crate::meet::{Groups, ends_of, joined_by, joints};
use crate::order::{Work, stitched_down};
use crate::outline::{EdgeShape, corner_angles, distance_to, outward, sewing_line, signed_area};
use crate::path::{Leg, Path, SAME_PLACE_MM, edge_names, paths};
use crate::spread::{Outlines, Side, Spread};
use crate::surface::{Opening, Surface, Tube};
use crate::trims::{chains, corners, finished_length_mm, spans, volume_mm3};

/// What is not natural about the steps of a design, in their order. The design must have no
/// structure errors.
#[must_use]
pub fn obstacles(design: &Design, machine: &Machine) -> Vec<Obstacle> {
    let mut work = Work::new(design);
    let outlines = Outlines::new(design);
    let mut out = Vec::new();
    for (i, step) in design.steps.iter().enumerate() {
        let handling = Handling {
            design,
            machine,
            work: &work,
            outlines: &outlines,
        };
        // A hem that is only pressed is rated when it is stitched down.
        let mut found = match stitched_down(design, i) {
            Some(_) => Vec::new(),
            None => handling.of(&step.operation),
        };
        found.extend(handling.quilt(&step.operation, step.note.as_deref()));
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

/// A width in millimeters, with a decimal where it is only a few.
fn narrow(mm: f64) -> String {
    if mm < 9.95 {
        format!("{mm:.1}")
    } else {
        format!("{mm:.0}")
    }
}

/// The longer and the shorter side of the box around a piece, without its allowance.
fn extent(design: &Design, piece: &str) -> Option<(f64, f64)> {
    let line = sewing_line(design.panel_of(piece)?);
    let bounds = line.iter().map(|p| Rect::from_points(*p, *p));
    let bounds = bounds.reduce(|a, b| a.union(b))?;
    let (width, height) = (bounds.width(), bounds.height());
    Some((width.max(height), width.min(height)))
}

/// The fingers of a hand fit through this, and it is told to leave so much for one.
const HAND_MM: f64 = 75.0;
const HAND: &str = "80 to 150 mm";
/// The foot and two fingers have to fit into a ring that is sewn from its inside.
const INSIDE_MM: f64 = 120.0;
/// A ring as large as this lies flat around the foot.
const WIDE_MM: f64 = 450.0;

/// How it is, why, and another way.
pub(crate) type Found = (Ease, String, Option<String>);

/// A seam that is pressed open has its allowance under the fabric on both sides.
const CROSSED: f64 = 2.0;

/// The tape of a zip.
const TAPE_MM: f64 = 0.6;
/// The end of a nylon zip that is folded in half: two layers of tape, and the teeth. Assumed for a
/// number 3 zip, and not measured.
const ZIP_END_MM: f64 = 2.0 * TAPE_MM + 2.0;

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

impl std::iter::Sum for Stack {
    fn sum<I: Iterator<Item = Self>>(all: I) -> Self {
        all.fold(Self::default(), |a, b| a + b)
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
    outlines: &'w Outlines,
}

impl<'a> Handling<'a, '_> {
    fn of(&self, operation: &'a Operation) -> Vec<Found> {
        match operation {
            Operation::Sew { seam } => self.sew(seam),
            Operation::Finish { edges } => self.finish(edges),
            Operation::Topstitch {
                target: Target::Seam { seam },
            } => self.topstitch(seam),
            Operation::Turn { through } => self.turn(through).into_iter().collect(),
            Operation::Stuff { through, .. } => self.stuff(through).into_iter().collect(),
            Operation::InsertPad {
                through, size_mm, ..
            } => self.pad(through, *size_mm).into_iter().collect(),
            Operation::StitchLine { piece, marks } => self.stitch_line(piece, marks),
            Operation::SewOn {
                piece,
                onto,
                at,
                edges,
            } => {
                let outline: Option<Vec<Point>> = self.design.panel_of(piece).map(|p| {
                    let corners = p.points.values();
                    corners
                        .map(|c| Point::new(at.x_mm + c.x_mm, at.y_mm + c.y_mm))
                        .collect()
                });
                let outline = outline.unwrap_or_default();
                let mut found = self.onto_tube(&format!("\"{piece}\""), onto, &outline);
                found.extend(self.tight_curve(piece, edges));
                found
            }
            Operation::Make { trim } => self.make(trim),
            Operation::Attach { what, piece, mark } => self.attach(what, piece, mark),
            Operation::Zip { seam, .. } => self.zip(seam),
            Operation::OpenZip { zipper } => self.open_zip(zipper).into_iter().collect(),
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
        self.thickness(
            layers,
            "what is quilted",
            "use thinner batting or fewer layers, or tie the layers together by hand every 10 cm",
        )
    }

    /// All that hangs together is pulled through one gap to turn it.
    fn turn(&self, through: &'a Target) -> Option<Found> {
        /// The gap opens to a circle. With so many times the area of the bundle of fabric, the work
        /// slips through it.
        const EASY: f64 = 1.5;
        /// Fabric is pressed together and pulled, but not to less than this.
        const LEAST: f64 = 0.3;
        /// Without a thickness, only what is very narrow is known to be hard.
        const NARROW_MM: f64 = 25.0;
        const SHUT_MM: f64 = 5.0;
        let (way, _) = self.work.way(through)?;
        let (gap, place) = (way.gap_mm, &way.place);
        let wide = 2.0 * gap / PI;
        let is_edge = matches!(through, Target::Edges { .. });
        let tool = "turn it with a blunt stick, tweezers, or a loop turner";
        let Some(bundle) = self.bundle(way.piece) else {
            let ease = match gap {
                g if g < SHUT_MM => Ease::Impossible,
                g if g < NARROW_MM => Ease::Difficult,
                _ if !is_edge => return self.reach_in(way.piece, gap, place),
                _ => return self.pull_through(way.piece),
            };
            let gap = narrow(gap);
            let reason = format!("the work is turned through {gap} mm at {place}");
            let instead = if !is_edge && self.far_end(way.piece).is_some() {
                format!("leave {HAND} open")
            } else {
                tool.to_owned()
            };
            return Some((ease, reason, Some(instead)));
        };
        let share = (wide / bundle).powi(2);
        let ease = match share {
            s if s < LEAST => Ease::Impossible,
            s if s < EASY => Ease::Difficult,
            _ if !is_edge => return self.reach_in(way.piece, gap, place),
            _ => return self.pull_through(way.piece),
        };
        let enough = (PI / 2.0 * bundle * EASY.sqrt() / 5.0).ceil() * 5.0;
        let gap = narrow(gap);
        let reason = format!(
            "the work is turned through {gap} mm at {place}, which opens to a hole of {wide:.0} mm. Pulled together, its fabric is a bundle about {bundle:.0} mm across"
        );
        let instead = match (is_edge, ease) {
            (true, Ease::Impossible) => {
                format!("make this end {enough:.0} mm wide, or use a thinner fabric")
            }
            (true, _) => tool.to_owned(),
            (false, _) if enough < HAND_MM && self.far_end(way.piece).is_some() => {
                format!("leave {HAND} open, so that a hand can pull out the far end")
            }
            (false, _) => format!("leave {enough:.0} mm open"),
        };
        Some((ease, reason, Some(instead)))
    }

    /// Large work is turned by a hand that reaches in and pulls out its far end.
    fn reach_in(&self, piece: &'a str, gap: f64, place: &str) -> Option<Found> {
        if gap >= HAND_MM {
            return None;
        }
        let Some(long) = self.far_end(piece) else {
            return self.pull_through(piece);
        };
        let gap = narrow(gap);
        let reason = format!(
            "the work is {long:.0} mm long and is turned through {gap} mm at {place}, where no hand reaches in to pull out the far end"
        );
        let instead = format!("leave {HAND} open. Or push it out with a long blunt stick");
        Some((Ease::Difficult, reason, Some(instead)))
    }

    /// A long tube that is too narrow for a hand is pulled through itself.
    fn pull_through(&self, piece: &'a str) -> Option<Found> {
        const NARROW_MM: f64 = 60.0;
        const TIMES: f64 = 10.0;
        let joined = self.work.joined_to(piece).into_iter();
        let sizes = joined.filter_map(|name| extent(self.design, name));
        let (long, wide) = sizes.max_by(|a, b| a.0.total_cmp(&b.0))?;
        (wide < NARROW_MM && long > TIMES * wide).then(|| {
            let reason = format!(
                "a tube {wide:.0} mm wide and {long:.0} mm long is turned right side out, and no hand reaches in"
            );
            let instead = "pull it through with a loop turner, or with a cord that is caught in its closed end. As a strap(), fold = \"in_four\" is not turned";
            (Ease::Difficult, reason, Some(instead.to_owned()))
        })
    }

    /// How long the work of a piece is, when a hand has to pull its far end out.
    fn far_end(&self, piece: &'a str) -> Option<f64> {
        /// Work that is shorter is pushed out from the other side.
        const FAR_MM: f64 = 400.0;
        /// A narrower tube is turned with a tool anyway.
        const WIDE_MM: f64 = 100.0;
        let joined = self.work.joined_to(piece).into_iter();
        let sizes = joined.filter_map(|name| extent(self.design, name));
        let (long, wide) = sizes.max_by(|a, b| a.0.total_cmp(&b.0))?;
        (long >= FAR_MM && wide >= WIDE_MM).then_some(long)
    }

    /// How thick the work of a piece is when it is pulled together to a bundle, as its diameter in
    /// millimeters. `None` when a thickness is not known.
    fn bundle(&self, piece: &'a str) -> Option<f64> {
        /// About the allowance around each piece.
        const ALLOWANCE_MM: f64 = 7.0;
        /// Stuffing is squeezed to this share of its volume.
        const SQUEEZED: f64 = 0.3;
        // The volume of the fabric, and the greatest extent of a piece.
        let measured = |pieces: &[&str]| -> Option<(f64, f64)> {
            let mut out = (0.0, 0.0_f64);
            for name in pieces {
                let line = sewing_line(self.design.panel_of(name)?);
                let next = line.iter().cycle().skip(1);
                let around: f64 = line.iter().zip(next).map(|(a, b)| a.distance(*b)).sum();
                let area = signed_area(&line).abs() + around * ALLOWANCE_MM;
                let bounds = line.iter().map(|p| Rect::from_points(*p, *p));
                let bounds = bounds.reduce(|a, b| a.union(b))?;
                out.0 += area * self.thickness_of(name)?.thick_mm;
                out.1 = out.1.max(bounds.width()).max(bounds.height());
            }
            Some(out)
        };
        let across = |(volume, long): (f64, f64)| volume / long.max(1.0);
        let mut most = across(measured(&self.work.joined_to(piece))?);
        for limb in self.work.stuffed_limbs(piece) {
            let (fabric, long) = measured(&limb)?;
            let filled = volume_mm3(self.design, limb).unwrap_or(0.0) * SQUEEZED;
            most = most.max(across((fabric + filled, long)));
        }
        Some((4.0 * most / PI).sqrt())
    }

    /// A pad is folded in half and pushed in. Without its size, it is as large as its cover.
    fn pad(&self, through: &'a Target, size: Option<[f64; 2]>) -> Option<Found> {
        /// Shares of the shorter side of the pad. A foam pad gives way less than a soft one.
        const EASY: f64 = 0.6;
        const LEAST: f64 = 0.25;
        let (way, _) = self.work.way(through)?;
        let short = if let Some([a, b]) = size {
            a.min(b)
        } else {
            let form = self.work.form_of(way.piece).into_iter();
            let sides = form.filter_map(|p| extent(self.design, p));
            sides.map(|(a, b)| a.min(b)).fold(0.0, f64::max)
        };
        let gap = way.gap_mm;
        let ease = match gap / short.max(1.0) {
            share if share < LEAST => Ease::Impossible,
            share if share < EASY => Ease::Difficult,
            _ => return None,
        };
        let known = if size.is_some() { "" } else { " about" };
        let gap = narrow(gap);
        let reason = format!(
            "a pad{known} {short:.0} mm wide goes through {gap} mm at {}",
            way.place
        );
        let instead = format!(
            "leave {:.0} mm open, or close the cover with a zip or an overlap",
            (EASY * short / 10.0).ceil() * 10.0
        );
        Some((ease, reason, Some(instead)))
    }

    fn stuff(&self, through: &'a Target) -> Option<Found> {
        /// Stuffing goes in pinch by pinch with a stick, down to this width.
        const LEAST_MM: f64 = 8.0;
        /// Two fingers fit through this.
        const FINGERS_MM: f64 = 25.0;
        /// A large form is filled by hand.
        const HAND_MM: f64 = 75.0;
        const LARGE_MM3: f64 = 1.5e6;
        let (way, volume) = self.work.way(through)?;
        let gap = way.gap_mm;
        let is_large = volume.is_some_and(|v| v > LARGE_MM3);
        let ease = match gap {
            g if g < LEAST_MM => Ease::Impossible,
            g if g < FINGERS_MM || (is_large && g < HAND_MM) => Ease::Difficult,
            _ => return None,
        };
        let liters = volume.filter(|v| *v > 1e5);
        let liters = liters.map_or(String::new(), |v| format!(", about {:.1} liters,", v / 1e6));
        let gap = narrow(gap);
        let reason = format!(
            "the stuffing{liters} goes through {gap} mm at {}",
            way.place
        );
        let instead = if is_large {
            format!("leave {HAND_MM:.0} mm open, so that a hand fits through")
        } else {
            format!("leave {FINGERS_MM:.0} mm open, or push in small pieces with a blunt stick")
        };
        Some((ease, reason, Some(instead)))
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

    /// Whether a place of a piece inside a tube gets under the needle, from an opening at this distance.
    fn reach_into(&self, piece: &str, around: f64, depth: f64) -> (Ease, String) {
        /// A tube as wide as the body of a shirt is folded out of the way like a flat piece.
        const BODY_MM: f64 = 900.0;
        /// So close to its opening, for its way around, a tube on the arm still turns with the foot.
        const TURNS: f64 = 1.0 / 8.0;
        /// The end of a tube that does not go over the arm folds back by this much of its way around.
        const FOLDS_BACK: f64 = 1.0 / 3.0;
        /// How many times its reach a machine takes in of a wide tube before that is noticed.
        const BUNCHED: f64 = 4.0;
        /// What is longer than the reach is pushed together before the pillar, and adds this much to the
        /// thickness there before it is noticed.
        const PUSHED_MM: f64 = 2.0;
        /// Thick fabric resists with the square of its thickness. With more than this times the length
        /// that is pushed together, as a share of the reach, it does not give way.
        const RESISTS_MM2: f64 = 5.5;
        let reach = self.machine.reach;
        let tube = format!("a tube of {around:.0} mm around, {depth:.0} mm from its opening");
        if self.goes_over(around) {
            let over = (depth - reach).max(0.0);
            // A wide tube also goes beside the arm.
            let share = over / reach / (around / BODY_MM).max(1.0);
            let thick = self.loose_thickness(piece);
            let is_noticed =
                depth > BUNCHED * reach || thick.is_some_and(|t| t * over / reach > PUSHED_MM);
            let ease = if thick.is_some_and(|t| t * t * share > RESISTS_MM2) {
                Ease::Impossible
            } else if depth <= TURNS * around || (around >= BODY_MM && !is_noticed) {
                Ease::Natural
            } else {
                Ease::Difficult
            };
            let why = if over > 0.0 {
                let thick = thick.map_or(String::new(), |t| format!(" of {t:.1} mm fabric"));
                format!(
                    "The machine reaches {reach:.0} mm, so {over:.0} mm{thick} have to be pushed together on the way"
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
            None => found.extend(self.base_with_corners(name, &paths, has_base)),
        }
        let stack = self.stack(seam, &paths);
        match self.over_a_zip(&paths) {
            Some((zipper, end)) if stack.is_none_or(|s| s.load_mm < end.load_mm) => {
                let what = format!("{what}, where it crosses the folded end of \"{zipper}\"");
                let thinner = "end the zip before the seam, with a tab of fabric over its end";
                found.extend(self.thickness(Some(end), &what, thinner));
            }
            _ => found.extend(self.thickness(
                stack,
                &what,
                "grade the allowances, or use a thinner fabric for the inner layers",
            )),
        }
        found.extend(self.beside_stuffing(name));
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

    /// All that lies on each other at a piece, not pressed. `None` when a thickness is not known.
    fn loose_thickness(&self, piece: &str) -> Option<f64> {
        let thick = |name: &str| {
            let material = &self.design.panel_of(name)?.material;
            let thickness = self.design.materials.get(material)?.thickness_mm.as_ref();
            Some(thickness?.value)
        };
        let mut layers: BTreeSet<&str> = BTreeSet::from([piece]);
        // Interfacing can lie on a piece that is in a stack.
        for _ in 0..2 {
            let whole = self.work.layered.iter();
            let on = whole.filter(|l| l.iter().any(|name| layers.contains(name)));
            layers = layers
                .iter()
                .copied()
                .chain(on.flatten().copied())
                .collect();
        }
        if layers.len() == 1 {
            return thick(piece);
        }
        // Pieces of a top lie side by side, on one back. So the volume is spread over the largest one.
        let area = |name: &str| {
            let panel = self.design.panel_of(name);
            panel.map_or(0.0, |p| signed_area(&sewing_line(p)).abs())
        };
        let volume = layers.iter().map(|name| Some(area(name) * thick(name)?));
        let widest = layers.iter().map(|name| area(name)).fold(1e-9, f64::max);
        Some(volume.sum::<Option<f64>>()? / widest)
    }

    /// What goes on to the right of the needle has to be rolled up in the opening of the machine.
    fn roll(&self, what: &str, piece: &str, right: f64) -> Option<Found> {
        /// A roll that is held by hand is not wound tightly.
        const LOOSE: f64 = 1.5;
        /// A roll of this share of the opening is steered without a thought.
        const SMALL: f64 = 0.5;
        /// One that is a little larger is squeezed through.
        const SQUEEZED: f64 = 1.2;
        let (reach, height) = (self.machine.reach, self.machine.height);
        let thick = self.loose_thickness(piece)?;
        if right.is_infinite() {
            // A closed form is no sheet that could be rolled up.
            return None;
        }
        let over = (right - reach).max(0.0);
        let across = (4.0 * LOOSE * over * thick / std::f64::consts::PI).sqrt();
        if across <= SMALL * height {
            return None;
        }
        let reason = format!(
            "{right:.0} mm of the work lie to the right of the needle at {what}, {thick:.1} mm thick. Rolled up, they are about {across:.0} mm across, and the opening of the machine is {height:.0} mm high"
        );
        Some(if across > SQUEEZED * height {
            let instead =
                "use a machine with a larger opening, or sew the work in parts and join them";
            (Ease::Impossible, reason, Some(instead.to_owned()))
        } else {
            let instead = "roll up the right side, and hold up what hangs off the table";
            (Ease::Difficult, reason, Some(instead.to_owned()))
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
        let tape = seam.zip.as_ref().map_or_else(Stack::default, |_| Stack {
            thick_mm: TAPE_MM,
            load_mm: TAPE_MM,
        });
        for place in places {
            let is_here = |at: &f64| (at - place).abs() <= near;
            let mut total = tape;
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

    /// The layers at an end of a seam that starts or stops at a zip: the allowances of the seams that
    /// hold the zip, and the zip, which is folded in half there.
    fn over_a_zip(&self, paths: &[Path]) -> Option<(&'a str, Stack)> {
        let ends = |path: &Path| ends_of(self.design, path).map(|(a, b)| [a, b]);
        let sewn = self.work.sewn.iter().map(|n| &self.design.seams[*n]);
        let zips = sewn.filter_map(|seam| Some((seam, seam.zip.as_ref()?)));
        let mut most: Option<(&str, Stack)> = None;
        for (seam, zip) in zips {
            // The lining is sewn beside the zip, whose teeth are folded toward it.
            let Some(held) = ends(&crate::path::paths(self.design, seam)[0]) else {
                continue;
            };
            for (i, at) in [(0, 0.0), (1, 1.0)] {
                let is_here = |p: &Path| ends(p).is_some_and(|e| held.contains(&e[i]));
                if !paths.iter().any(is_here) {
                    continue;
                }
                let layers = paths.iter().map(|path| {
                    let piece = &path.leg_at(at)?.run.piece;
                    Some(self.thickness_of(piece)? * CROSSED)
                });
                let zipped = Stack {
                    thick_mm: ZIP_END_MM,
                    load_mm: ZIP_END_MM,
                };
                let Some(stack) = layers.sum::<Option<Stack>>() else {
                    continue;
                };
                let stack = stack + zipped;
                if most.is_none_or(|(_, m)| m.load_mm < stack.load_mm) {
                    most = Some((&zip.zipper, stack));
                }
            }
        }
        most
    }

    /// The slider is hard to reach once the work is closed around the zip.
    fn open_zip(&self, name: &str) -> Option<Found> {
        let is_it = |seam: &&&str| {
            let zip = self.design.seams[**seam].zip.as_ref();
            zip.is_some_and(|z| z.zipper == name)
        };
        let seam = self.work.sewn.iter().find(is_it)?;
        let piece = &self.design.seams[*seam].layers[0].runs[0].piece;
        let forms = self.work.closed_forms(&self.work.joined_to(piece));
        let forms = forms
            .into_iter()
            .filter(|s| self.design.seams[*s].zip.is_none());
        let last = self.last_sewn(&forms.collect())?;
        let reason = format!(
            "\"{name}\" is opened from its wrong side, because the work is closed around it"
        );
        let instead = format!("open it before seam \"{last}\"");
        Some((Ease::Difficult, reason, Some(instead)))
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

    /// The end of a strap, which is folded in before the strap is folded when it is sewn shut.
    fn end_thickness(&self, name: &str, end: Option<TrimEnd>) -> Option<Stack> {
        let is_shut = end.is_some_and(|end| self.is_shut(name, end));
        let times = if is_shut { 2.0 } else { 1.0 };
        Some(self.strap_thickness(name)? * times)
    }

    fn is_shut(&self, name: &str, end: TrimEnd) -> bool {
        let made = &self.design.trims[name].made;
        matches!(made, Made::Fabric { closed, .. } if closed[end as usize])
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
        let nested = self.work.nested.iter().filter_map(|([inner, outer], _)| {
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
        if self.goes_over(tube.around_mm) && tube.depth_mm <= self.machine.reach {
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
        let material = |piece: &str| self.design.panel_of(piece).map(|p| &p.material);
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
            let [a_ease, b_ease] =
                [a, b].map(|t| self.reach_into(piece, t.around_mm, t.depth_mm).0);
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
        steps.into_iter().any(
            |o| matches!(o, Operation::Stack { pieces, .. } if pieces.iter().any(|p| p == piece)),
        )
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
                let instead = before(self.last_sewn(&tube.seams));
                unless_natural(ease, format!("{what} inside {reason}"), instead)
            }
        }
    }

    /// How far the work goes on to the right of the needle while something is stitched on around its
    /// outermost places. Each side is sewn from the end that leaves less there.
    fn beside_patch(&self, onto: &str, places: &[Point]) -> f64 {
        const WAYS: u32 = 4;
        let is_mirrored = self.design.pieces[onto].mirrored;
        let seen = |p: &Point| Point::new(if is_mirrored { -p.x } else { p.x }, p.y);
        let places: Vec<Point> = places.iter().map(seen).collect();
        let spread = Spread::new(self.outlines, self.work, self.design);
        let ways = (0..WAYS)
            .map(|i| Vec2::from_angle(std::f64::consts::TAU * f64::from(i) / f64::from(WAYS)));
        let narrow = ways.map(|way| {
            // The side of the patch that faces this way.
            let out = |p: &Point| p.to_vec2().dot(way);
            let edge = places.iter().map(out).fold(f64::NEG_INFINITY, f64::max);
            let on_edge = places.iter().filter(|p| out(p) > edge - 1.0);
            let both = on_edge.map(|p| spread.from(onto, *p, way).min(spread.from(onto, *p, -way)));
            both.fold(f64::INFINITY, f64::min)
        });
        if places.len() < 3 {
            // One end of a strap: a short line, sewn from the best side.
            return narrow.fold(f64::INFINITY, f64::min);
        }
        narrow.fold(0.0, f64::max)
    }

    /// A line of stitches on a piece, through what lies below it.
    fn stitch_line(&self, piece: &str, marks: &[String]) -> Vec<Found> {
        let lines = self.design.panel_of(piece).map(|p| &p.marks);
        let lines = marks.iter().filter_map(|m| lines?.get(m)).flatten();
        let places: Vec<Point> = lines.map(|p| Point::new(p.x_mm, p.y_mm)).collect();
        let quoted: Vec<String> = marks.iter().map(|m| format!("\"{m}\"")).collect();
        let named = format!("the line {}", quoted.join(" and "));
        let mut found = self.onto_tube(&named, piece, &places);
        let stacks = places.iter().filter_map(|p| self.thickness_at(piece, *p));
        found.extend(self.thickness(
            stacks.reduce(Stack::max),
            &format!("the stitching along {named}"),
            "use a thinner fabric, or leave the stitches out",
        ));
        found
    }

    /// The end of a strap, or something else, at a marked place.
    fn attach(&self, what: &Attached, piece: &str, mark: &str) -> Vec<Found> {
        // A form is sewn on by hand.
        let (Attached::Trim { trim: name, .. } | Attached::Bow { bow: name }) = what else {
            return Vec::new();
        };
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
        let is_shut =
            matches!(what, Attached::Trim { end: Some(end), .. } if self.is_shut(name, *end));
        let strap = match what {
            Attached::Trim { end, .. } => Some(self.end_thickness(name, *end)),
            _ => None,
        };
        let below = places.iter().filter_map(|p| self.thickness_at(piece, *p));
        let below = below.reduce(Stack::max);
        let stack = strap
            .flatten()
            .zip(below)
            .map(|(strap, below)| strap + below);
        let what = format!("the end of {named}");
        let thinner = if is_shut {
            "leave this end \"open\", zigzag over its raw edge, and stitch it down flat, or use a thinner fabric for the strap"
        } else {
            "use a thinner fabric for the strap, or sew it on beside the hem"
        };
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
