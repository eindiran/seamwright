//! Whether the machine gets to a place: around a ring, inside a tube, and with the work beside the needle.

use std::collections::BTreeSet;

use kurbo::{Point, Vec2};

use crate::geometry::flat::lay_flat;
use crate::geometry::joined::{Groups, ends_of, joined_by, joints};
use crate::geometry::outline::EdgeShape;
use crate::geometry::path::{Path, open_length};
use crate::geometry::trim::chains;
use crate::sewability::hem::stretch_along;
use crate::sewability::machine::{ARM_AROUND, HEIGHT, REACH};
use crate::sewability::spread::Spread;
use crate::sewability::surface::{Opening, Quilted, Surface, Tube};
use crate::sewability::{Ease, Found, Handling};
use crate::{EdgeName, Operation};

/// The foot and two fingers have to fit into a ring that is sewn from its inside.
pub(crate) const INSIDE_MM: f64 = 120.0;
/// A ring as large as this lies flat around the foot.
pub(crate) const WIDE_MM: f64 = 450.0;

/// How a line of stitches closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Course {
    /// It has two ends.
    Open,
    /// It goes around a piece that lies flat.
    Flat,
    /// It goes around a tube.
    Round,
}

/// `ends` has the first and last corner of each edge that the line follows, in their order or not.
pub(crate) fn course(ends: &[[String; 2]], joined: &Groups) -> Course {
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

/// Where a place is in the work that is sewn so far.
pub(crate) enum Inside<'a> {
    /// The work can be spread flat there.
    Flat,
    Tube(Tube<'a>),
    /// Nothing is open. The seam is the last one that closed it.
    Closed(Option<&'a str>),
}

impl<'a> Handling<'a, '_> {
    /// What the seams that are sewn by now bring together.
    pub(super) fn joined(&self, without: Option<&str>) -> Groups {
        let sewn = self.work.sewn.iter().filter(|n| Some(**n) != without);
        joined_by(self.design, sewn.map(|n| (*n, &self.design.seams[*n])))
    }

    /// How to do a step while the work lies flat: before the seams that closed its tubes. Each line of
    /// stitches is given as its course for a set of joined places, and those that go around a tube
    /// need one seam less each. `None` when no single seam opens one of them.
    pub(super) fn flat(&self, lines: &[&dyn Fn(&Groups) -> Course]) -> Option<String> {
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

    /// The stretch of the piece that gives least along a line of stitches.
    pub(super) fn give<'e>(&self, edges: impl Iterator<Item = (&'e str, &'e EdgeShape)>) -> f64 {
        let along = edges.map(|(piece, shape)| stretch_along(self.design, piece, shape.at(0.5).1));
        along.reduce(f64::min).unwrap_or(0.0)
    }

    /// Whether a place of a piece inside a tube gets under the needle, from an opening at this distance.
    pub(super) fn reach_into(&self, piece: &str, around: f64, depth: f64) -> (Ease, String) {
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
        let reach = REACH;
        let tube = format!("a tube of {around:.0} mm around, {depth:.0} mm from its opening");
        if goes_over(around) {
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

    /// What goes on to the right of the needle has to be rolled up in the opening of the machine.
    pub(super) fn roll(&self, what: &str, piece: &str, right: f64) -> Option<Found> {
        /// A roll that is held by hand is not wound tightly.
        const LOOSE: f64 = 1.5;
        /// A roll of this share of the opening is steered without a thought.
        const SMALL: f64 = 0.5;
        /// One that is a little larger is squeezed through.
        const SQUEEZED: f64 = 1.2;
        let (reach, height) = (REACH, HEIGHT);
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

    pub(super) fn is_round(&self, paths: &[Path]) -> bool {
        let joined = self.joined(None);
        let mut courses = paths.iter().map(|p| self.course_of(p, &joined));
        courses.any(|c| c == Course::Round)
    }

    pub(super) fn lying_flat(&self, paths: &[Path]) -> Option<String> {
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

    pub(super) fn course_of(&self, path: &Path, joined: &Groups) -> Course {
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

    /// Whether some places of a piece are inside a tube by now, and the best way to them.
    pub(super) fn inside(&self, piece: &str, places: &[Point]) -> Inside<'a> {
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
        let quilted = self.quilted(piece);
        let openings: Vec<Opening> = openings.into_iter().map(|o| o.on(&quilted)).collect();
        let surface = Surface::new(self.design, sewn(), is_open, (piece, places), &quilted);
        let tubes = surface.tubes(&openings, piece, places);
        let best = tubes.into_iter().min_by(|a, b| {
            let [a_ease, b_ease] =
                [a, b].map(|t| self.reach_into(piece, t.around_mm, t.depth_mm).0);
            a_ease.cmp(&b_ease).then(a.depth_mm.total_cmp(&b.depth_mm))
        });
        best.map_or(Inside::Flat, Inside::Tube)
    }

    /// The layer of a stack that a piece is in, with all that lay flat beside it then. Empty for a piece in no stack.
    fn quilted(&self, piece: &str) -> Quilted<'a> {
        let mut stacks = self.work.quilted.iter();
        let stack = stacks.find(|stack| stack.iter().any(|layer| layer.contains(&piece)));
        let Some((stack, (name, _))) = stack.zip(self.design.pieces.get_key_value(piece)) else {
            return Quilted::default();
        };
        let (top, below): (Vec<_>, Vec<_>) = stack.iter().partition(|layer| layer.contains(&piece));
        let is_of_top = |seam: &str| {
            let pieces = self.work.pieces_of(seam);
            top.iter()
                .any(|layer| pieces.iter().all(|p| layer.contains(p)))
        };
        let parts = lay_flat(self.design, is_of_top);
        let flat = parts.into_iter().find_map(|part| {
            let own = part.0.get(piece)?.inverse();
            Some(
                part.0
                    .into_iter()
                    .map(|(piece, motion)| (piece, own * motion))
                    .collect(),
            )
        });
        Quilted {
            name,
            top: flat.unwrap_or_default(),
            below: below.into_iter().flatten().copied().collect(),
        }
    }

    /// The way in through a band that is folded double, at the edge that holds it.
    pub(super) fn fold_of(&self, band: &str) -> Option<Opening<'a>> {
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
    pub(super) fn is_stacked(&self, piece: &str) -> bool {
        let steps = self.design.steps.iter().map(|s| &s.operation);
        steps.into_iter().any(
            |o| matches!(o, Operation::Stack { pieces, .. } if pieces.iter().any(|p| p == piece)),
        )
    }

    /// The seam of a tube to sew something on before: the last one that holds the piece itself.
    pub(super) fn closing_around<'n>(
        &self,
        seams: &BTreeSet<&'n str>,
        piece: &str,
    ) -> Option<&'n str> {
        let own = seams.iter().filter(|name| {
            let mut runs = self.design.seams[**name]
                .layers
                .iter()
                .flat_map(|l| &l.runs);
            runs.any(|run| run.piece == piece)
        });
        let own: BTreeSet<&str> = own.copied().collect();
        self.last_sewn(&own).or_else(|| self.last_sewn(seams))
    }

    /// The seam among these that is sewn after the others.
    pub(super) fn last_sewn<'n>(&self, names: &BTreeSet<&'n str>) -> Option<&'n str> {
        let place = |name: &&str| {
            let mut steps = self.design.steps.iter();
            steps.position(|s| matches!(&s.operation, Operation::Sew { seam } if seam == name))
        };
        names.iter().copied().max_by_key(place)
    }

    /// How much of the work lies to the right of the needle along a line, sewn in the better one of its two ways.
    pub(super) fn beside_line(&self, onto: &str, line: &[Point]) -> f64 {
        const PLACES: u32 = 4;
        let is_mirrored = self.design.pieces[onto].mirrored;
        let seen = |p: &Point| Point::new(if is_mirrored { -p.x } else { p.x }, p.y);
        let spread = Spread::new(self.outlines, self.work, self.design);
        let widest = |side: f64| {
            let parts = line.windows(2).flat_map(|pair| {
                let (a, b) = (seen(&pair[0]), seen(&pair[1]));
                let way = b - a;
                let way = Vec2::new(-way.y, way.x) / way.hypot().max(1e-9) * side;
                (0..=PLACES).map(move |i| {
                    (
                        a.lerp(b, 0.05 + 0.9 * f64::from(i) / f64::from(PLACES)),
                        way,
                    )
                })
            });
            parts
                .map(|(at, way)| spread.from(onto, at, way))
                .fold(0.0, f64::max)
        };
        widest(1.0).min(widest(-1.0))
    }

    /// How far the work goes on to the right of the needle while something is stitched on around its
    /// outermost places. Each side is sewn from the end that leaves less there.
    pub(super) fn beside_patch(&self, onto: &str, places: &[Point]) -> f64 {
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
}

/// A tube goes over the free arm, or is so wide that it lies flat around the foot without one.
pub(super) fn goes_over(around: f64) -> bool {
    /// Two percent more is within what is sewn and measured.
    const CLOSE: f64 = 0.98;
    around >= WIDE_MM || around >= CLOSE * ARM_AROUND
}

/// A line of stitches around a tube of this length, all around.
pub(super) fn ring(around: f64, give: f64, what: &str, instead: Option<String>) -> Option<Found> {
    // A knit is pulled over the arm with half of the stretch that is comfortable.
    if goes_over(around * (1.0 + give / 2.0)) {
        return None;
    }
    let arm = format!("does not go over the free arm, which is {ARM_AROUND:.0} mm around");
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
