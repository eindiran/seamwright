//! Whether work, stuffing, or a pad goes through a gap.

use std::f64::consts::PI;

use kurbo::{Point, Rect};

use crate::geometry::outline::{EdgeShape, sewing_line, signed_area};
use crate::sewability::{Ease, Found, Handling};
use crate::{Design, Layer, Target};

/// A width in millimeters, with a decimal where it is only a few.
pub(crate) fn narrow(mm: f64) -> String {
    if mm < 9.95 {
        format!("{mm:.1}")
    } else {
        format!("{mm:.0}")
    }
}

/// The width and the height of the box around a piece, without its allowance.
fn extent(design: &Design, piece: &str) -> Option<[f64; 2]> {
    let line = sewing_line(design.panel_of(piece)?);
    let bounds = line.iter().map(|p| Rect::from_points(*p, *p));
    let bounds = bounds.reduce(|a, b| a.union(b))?;
    Some([bounds.width(), bounds.height()])
}

/// The fingers of a hand fit through this, and it is told to leave so much for one.
const HAND_MM: f64 = 75.0;
const HAND: &str = "80 to 150 mm";

impl<'a> Handling<'a, '_> {
    /// The longer and the shorter side of a piece as it lies in the work. Where it is sewn to itself, it is a tube, which lies
    /// flat at half its way around.
    fn lying(&self, piece: &str) -> Option<(f64, f64)> {
        let [mut width, mut height] = extent(self.design, piece)?;
        let panel = self.design.panel_of(piece)?;
        let middle = |layer: &Layer| {
            let run = layer.runs.iter().find(|run| run.piece == piece)?;
            let shape = EdgeShape::new(panel, panel.edges.get(&run.edge)?)?;
            Some(shape.at(f64::midpoint(run.start, run.end)).0)
        };
        for name in &self.work.sewn {
            let seam = &self.design.seams[*name];
            let own: Vec<Point> = seam.layers.iter().filter_map(middle).collect();
            if let ([a, b], false) = (&own[..], seam.kind.is_within_piece()) {
                let around = *b - *a;
                if around.x.abs() > around.y.abs() {
                    width /= 2.0;
                } else {
                    height /= 2.0;
                }
            }
        }
        Some((width.max(height), width.min(height)))
    }

    /// All that hangs together is pulled through one gap to turn it.
    pub(super) fn turn(&self, through: &'a Target) -> Option<Found> {
        /// The gap opens to a circle. With so many times the area of the bundle of fabric, the work
        /// slips through it.
        const EASY: f64 = 1.5;
        /// Fabric is pressed together and pulled, but not to less than this.
        const LEAST: f64 = 0.3;
        /// Without a thickness, only what is very narrow is known to be hard.
        const NARROW_MM: f64 = 25.0;
        const SHUT_MM: f64 = 5.0;
        let way = self.work.way_in(through, "reached").ok()?;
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
    pub(super) fn reach_in(&self, piece: &'a str, gap: f64, place: &str) -> Option<Found> {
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
    pub(super) fn pull_through(&self, piece: &'a str) -> Option<Found> {
        const NARROW_MM: f64 = 60.0;
        const TIMES: f64 = 10.0;
        let joined = self.work.joined_to(piece).into_iter();
        let sizes = joined.filter_map(|name| self.lying(name));
        // Beside a wider piece, a narrow one is the wall of a box.
        let (long, wide) = sizes.fold((0.0_f64, 0.0_f64), |most, own| {
            (most.0.max(own.0), most.1.max(own.1))
        });
        (wide < NARROW_MM && long > TIMES * wide).then(|| {
            let reason = format!(
                "a tube {wide:.0} mm wide and {long:.0} mm long is turned right side out, and no hand reaches in"
            );
            let instead = "pull it through with a loop turner, or with a cord that is caught in its closed end. As a strap(), fold = \"in_four\" is not turned";
            (Ease::Difficult, reason, Some(instead.to_owned()))
        })
    }

    /// How long the work of a piece is, when a hand has to pull its far end out.
    pub(super) fn far_end(&self, piece: &'a str) -> Option<f64> {
        /// Work that is shorter is pushed out from the other side.
        const FAR_MM: f64 = 400.0;
        /// A narrower tube is turned with a tool anyway.
        const WIDE_MM: f64 = 100.0;
        let joined = self.work.joined_to(piece).into_iter();
        let sizes = joined.filter_map(|name| self.lying(name));
        let (long, wide) = sizes.max_by(|a, b| a.0.total_cmp(&b.0))?;
        (long >= FAR_MM && wide >= WIDE_MM).then_some(long)
    }

    /// How thick the work of a piece is when it is pulled together to a bundle, as its diameter in
    /// millimeters. `None` when a thickness is not known.
    pub(super) fn bundle(&self, piece: &'a str) -> Option<f64> {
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
                out.0 += area * self.pulled_thickness(name)?;
                out.1 = out.1.max(bounds.width()).max(bounds.height());
            }
            Some(out)
        };
        let across = |(volume, long): (f64, f64)| volume / long.max(1.0);
        let mut most = across(measured(&self.work.joined_to(piece))?);
        for limb in self.work.stuffed_limbs(piece) {
            let (fabric, long) = measured(&limb)?;
            // Stuffed, a flat tube becomes a round one with the same way around.
            let wide = limb
                .iter()
                .filter_map(|p| extent(self.design, p))
                .map(|[wide, high]| wide.min(high))
                .fold(0.0, f64::max);
            most = most.max(across((fabric, long)) + SQUEEZED * wide * wide / PI);
        }
        Some((4.0 * most / PI).sqrt())
    }

    /// A pad is folded in half and pushed in.
    pub(super) fn pad(&self, through: &'a Target, size: [f64; 2]) -> Option<Found> {
        /// Shares of the shorter side of the pad. A foam pad gives way less than a soft one.
        const EASY: f64 = 0.6;
        const LEAST: f64 = 0.25;
        /// A soft pad is made larger than its cover, by up to a quarter each way.
        const PLUMP: f64 = 1.5;
        let way = self.work.way_in(through, "reached").ok()?;
        let form = self.work.form_of(way.piece);
        let room = form.iter().map(|piece| self.area(piece)).sum::<f64>() / 2.0;
        let needed = size[0] * size[1];
        // One piece alone is a cover that is still flat, which is another finding.
        if form.len() > 1 && needed > PLUMP * room {
            let reason = format!(
                "a pad of {:.0} x {:.0} mm has {:.0} cm2 on each side, and its cover {:.0} cm2",
                size[0],
                size[1],
                needed / 100.0,
                room / 100.0
            );
            let instead = "make the cover larger, or the pad smaller".to_owned();
            return Some((Ease::Impossible, reason, Some(instead)));
        }
        let short = size[0].min(size[1]);
        let gap = way.gap_mm;
        let ease = match gap / short.max(1.0) {
            share if share < LEAST => Ease::Impossible,
            share if share < EASY => Ease::Difficult,
            _ => return None,
        };
        let gap = narrow(gap);
        let reason = format!(
            "a pad {short:.0} mm wide goes through {gap} mm at {}",
            way.place
        );
        let instead = format!(
            "leave {:.0} mm open, or close the cover with a zip or an overlap",
            (EASY * short / 10.0).ceil() * 10.0
        );
        Some((ease, reason, Some(instead)))
    }

    pub(super) fn stuff(&self, through: &'a Target) -> Option<Found> {
        /// Stuffing goes in pinch by pinch with a stick, down to this width.
        const LEAST_MM: f64 = 8.0;
        /// Two fingers fit through this.
        const FINGERS_MM: f64 = 25.0;
        /// A large form is filled by hand.
        const HAND_MM: f64 = 75.0;
        const LARGE_MM: f64 = 200.0;
        let way = self.work.way_in(through, "reached").ok()?;
        let gap = way.gap_mm;
        let form = self.work.form_of(way.piece).into_iter();
        let sides = form.filter_map(|p| extent(self.design, p));
        let is_large = sides.map(|[a, b]| a.min(b)).fold(0.0, f64::max) > LARGE_MM;
        let ease = match gap {
            g if g < LEAST_MM => Ease::Impossible,
            g if g < FINGERS_MM || (is_large && g < HAND_MM) => Ease::Difficult,
            _ => return None,
        };
        let gap = narrow(gap);
        let reason = format!("the stuffing goes through {gap} mm at {}", way.place);
        let instead = if is_large {
            format!("leave {HAND_MM:.0} mm open, so that a hand fits through")
        } else {
            format!("leave {FINGERS_MM:.0} mm open, or push in small pieces with a blunt stick")
        };
        Some((ease, reason, Some(instead)))
    }
}
