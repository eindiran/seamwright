//! How much fabric lies under the needle.

use std::collections::BTreeSet;

use kurbo::Point;

use crate::geometry::joined::{Groups, ends_of, joined_by, joints, piece_of, stretches};
use crate::geometry::outline::{EdgeShape, distance_to, sewing_line, signed_area};
use crate::geometry::path::Path;
use crate::geometry::trim::{corners, spans};
use crate::sewability::machine::{LIFT, THICKNESS};
use crate::sewability::{Ease, Found, Handling};
use crate::{Construction, EdgeName, Finish, Made, Material, Operation, Seam, TrimEnd};

/// Layers that lie on each other.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Stack {
    pub thick_mm: f64,
    /// As thick as the fabric that is as hard to sew.
    pub load_mm: f64,
}

impl Stack {
    pub fn max(self, other: Self) -> Self {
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

/// A seam that is pressed open has its allowance under the fabric on both sides.
const CROSSED: f64 = 2.0;
/// The four layers of a felled or French seam, hammered flat.
const ENCLOSED: f64 = 3.0;

/// The tape of a zip.
const TAPE_MM: f64 = 0.6;
/// The end of a nylon zip that is folded in half: two layers of tape, and the teeth. Assumed for a
/// number 3 zip, and not measured.
const ZIP_END_MM: f64 = 2.0 * TAPE_MM + 2.0;

/// A fabric thicker than this is soft in part: a batting, a felt, a fleece, or a fur.
const LOFTY_MM: f64 = 1.5;

/// True for a fleece, a plush, or a fur. A thick woven fabric is dense, unless it has an up as velvet has.
pub(super) fn has_pile(material: &Material) -> bool {
    let is_soft = material.construction == Construction::Knit
        || (material.construction == Construction::Woven && material.one_way);
    is_soft && material.thickness_mm.is_some_and(|mm| mm > LOFTY_MM)
}

impl<'a> Handling<'a, '_> {
    /// Under the foot. Batting, felt, and a pile give way, and other fabrics hardly do.
    pub(super) fn thickness_of(&self, piece: &str) -> Option<Stack> {
        const BATTING_LEFT: f64 = 0.35;
        const LEATHER: f64 = 2.0;
        /// What the foot leaves of a pile. The cloth that it stands on does not give way.
        const PILE_LEFT: f64 = 0.2;
        let material = self.design.material_of(piece)?;
        let loose = material.thickness_mm?;
        let (left, load) = match material.construction {
            Construction::Nonwoven if loose > LOFTY_MM => (BATTING_LEFT, 1.0),
            Construction::Leather => (1.0, LEATHER),
            _ if has_pile(material) => ((LOFTY_MM + PILE_LEFT * (loose - LOFTY_MM)) / loose, 1.0),
            _ => (1.0, 1.0),
        };
        Some(Stack {
            thick_mm: left * loose,
            load_mm: load * left * loose,
        })
    }

    /// In a bundle that is pulled through a gap. A pile gives way there, and less than under the foot.
    pub(super) fn pulled_thickness(&self, piece: &str) -> Option<f64> {
        let pressed = self.thickness_of(piece)?.thick_mm;
        let material = self.design.material_of(piece)?;
        if has_pile(material) {
            return Some(f64::midpoint(pressed, material.thickness_mm?));
        }
        Some(pressed)
    }

    /// All that lies on each other at a piece, not pressed. `None` when a thickness is not known.
    pub(super) fn loose_thickness(&self, piece: &str) -> Option<f64> {
        let thick = |name: &str| self.design.material_of(name)?.thickness_mm;
        let layers = self.layered_with(piece);
        if layers.len() == 1 {
            return thick(piece);
        }
        let volume = layers
            .iter()
            .map(|name| Some(self.area(name) * thick(name)?));
        Some(volume.sum::<Option<f64>>()? / self.widest(&layers))
    }

    /// All that lies on each other at a piece, under the foot. A pocket counts with what it is sewn onto.
    pub(super) fn pressed_through(&self, piece: &str) -> Option<Stack> {
        let mut layers = self.layered_with(piece);
        let steps = self.design.steps.iter();
        let onto = steps.filter_map(|step| match &step.operation {
            Operation::SewOn {
                piece: own, onto, ..
            } if own == piece => Some(onto.as_str()),
            _ => None,
        });
        let below = onto.filter(|_| self.work.patches.contains(piece));
        layers.extend(
            below
                .flat_map(|onto| self.layered_with(onto))
                .collect::<Vec<_>>(),
        );
        let own = self.area(piece).max(1e-9);
        let pressed = layers.iter().map(|name| {
            // Pieces of a top lie side by side, and larger layers go on beyond the piece.
            Some(self.thickness_of(name)? * (self.area(name) / own).min(1.0))
        });
        pressed.sum()
    }

    /// All that lies under the foot beside a seam, where it is most. Pieces that follow each other in one
    /// layer of the seam do not lie on each other.
    pub(super) fn pressed_thickness(&self, paths: &[Path]) -> Option<Stack> {
        let joints = paths.iter().flat_map(Path::joints);
        let mut stops: Vec<f64> = joints.chain([0.0, 1.0]).collect();
        stops.sort_by(f64::total_cmp);
        let mut most = Stack::default();
        for stop in stops.windows(2) {
            let mut counted: BTreeSet<&str> = BTreeSet::new();
            let mut total = Stack::default();
            for path in paths {
                let piece = path
                    .leg_at(f64::midpoint(stop[0], stop[1]))?
                    .run
                    .piece
                    .as_str();
                // One stack can hold several layers of the seam.
                if counted.contains(piece) {
                    continue;
                }
                let layers = self.layered_with(piece);
                let volume = layers
                    .iter()
                    .map(|name| Some(self.thickness_of(name)? * self.area(name)));
                total = total + volume.sum::<Option<Stack>>()? * (1.0 / self.widest(&layers));
                counted.extend(layers);
            }
            most = most.max(total);
        }
        Some(most)
    }

    /// A piece, with all that a stack lays on it.
    fn layered_with<'p>(&'p self, piece: &'p str) -> BTreeSet<&'p str> {
        let mut layers = BTreeSet::from([piece]);
        // Interfacing can lie on a piece that is in a stack.
        for _ in 0..2 {
            let whole = self.work.layered.iter();
            let on = whole.filter(|l| l.iter().any(|name| layers.contains(name)));
            let on: Vec<&str> = on.flatten().copied().collect();
            layers.extend(on);
        }
        layers
    }

    pub(super) fn area(&self, piece: &str) -> f64 {
        let panel = self.design.panel_of(piece);
        panel.map_or(0.0, |p| signed_area(&sewing_line(p)).abs())
    }

    /// The area of the largest layer. Pieces of a top lie side by side, on one back, so the volume of all
    /// layers is spread over it.
    fn widest(&self, layers: &BTreeSet<&str>) -> f64 {
        layers
            .iter()
            .map(|name| self.area(name))
            .fold(1e-9, f64::max)
    }

    /// The layers under the needle at the place of a seam where most of them meet. `None` when a
    /// thickness is not known.
    pub(super) fn stack(&self, seam: &Seam, paths: &[Path]) -> Option<Stack> {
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
        // In its second row, each layer of an enclosed seam lies on its own allowance.
        let (plain, crossed) = if seam.kind.is_enclosed() {
            (2.0, ENCLOSED)
        } else {
            (1.0, CROSSED)
        };
        let tape = seam.zip.as_ref().map_or_else(Stack::default, |_| Stack {
            thick_mm: TAPE_MM,
            load_mm: TAPE_MM,
        });
        for place in places {
            let is_here = |at: &f64| (at - place).abs() <= near;
            let mut total = tape;
            for (path, crossings) in paths.iter().zip(&crossings) {
                let one = self.thickness_of(&path.leg_at(place)?.run.piece)?;
                let is_crossed = crossings.iter().any(is_here);
                total = total + one * if is_crossed { crossed } else { plain };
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

    /// The place on a seam where so many pieces meet in one point that their allowances pile up, with how many
    /// they are. It is told for the last seam that comes to the point.
    pub(super) fn meeting(&self, name: &str, joined: &Groups) -> Option<(usize, Stack)> {
        /// Two seams that cross bring four pieces together.
        const MANY: usize = 5;
        let seam = &self.design.seams[name];
        let ends = |name: &str| {
            let seam = &self.design.seams[name];
            let of = stretches(self.design, name, seam).into_iter();
            let ends = of.flat_map(|stretch| stretch.ends);
            let names = ends.map(|places| {
                let names = places.iter().map(|place| place.name(self.design));
                names.collect::<BTreeSet<String>>()
            });
            names.collect::<Vec<_>>()
        };
        let points = ends(name).into_iter().map(|names| {
            let all = names.iter().flat_map(|name| joined.with(name));
            all.map(str::to_owned).collect::<BTreeSet<String>>()
        });
        let is_last = |point: &BTreeSet<String>| {
            let sewn = &self.work.sewn;
            let later = self.design.seams.iter().filter(|(other, seam)| {
                *other != name && !seam.kind.is_within_piece() && !sewn.contains(other.as_str())
            });
            let mut later = later.flat_map(|(other, _)| ends(other));
            !later.any(|names| !names.is_disjoint(point))
        };
        // Pressed open, each piece adds one allowance on its way around the point.
        let times = if seam.kind.is_enclosed() {
            ENCLOSED / CROSSED
        } else {
            1.0
        };
        let stack = |point: BTreeSet<String>| {
            let layers = point.iter().map(|place| {
                let piece = piece_of(self.design, place)?;
                self.thickness_of(piece)
            });
            Some((point.len(), layers.sum::<Option<Stack>>()? * times))
        };
        let many = points.filter(|point| point.len() >= MANY && is_last(point));
        many.filter_map(stack)
            .max_by(|a, b| a.1.load_mm.total_cmp(&b.1.load_mm))
    }

    /// The layers at an end of a seam that starts or stops at a zip: the allowances of the seams that
    /// hold the zip, and the zip, which is folded in half there.
    pub(super) fn over_a_zip(&self, paths: &[Path]) -> Option<(&'a str, Stack)> {
        let ends = |path: &Path| ends_of(self.design, path).map(|(a, b)| [a, b]);
        let sewn = self.work.sewn.iter().map(|n| &self.design.seams[*n]);
        let zips = sewn.filter_map(|seam| Some((seam, seam.zip.as_ref()?)));
        let mut most: Option<(&str, Stack)> = None;
        for (seam, zip) in zips {
            // The lining is sewn beside the zip, whose teeth are folded toward it.
            let Some(held) = ends(&crate::geometry::path::paths(self.design, seam)[0]) else {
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

    /// A strap with its folds. A bought one is not counted, because its thickness is not known.
    pub(super) fn strap_thickness(&self, name: &str) -> Option<Stack> {
        let layers = match self.design.trims.get(name)?.made {
            Made::Fabric { fold, .. } => f64::from(fold.layers()),
            Made::Bought { .. } => return Some(Stack::default()),
        };
        Some(self.thickness_of(name)? * layers)
    }

    /// The end of a strap, which is folded in before the strap is folded when it is sewn shut.
    pub(super) fn end_thickness(&self, name: &str, end: Option<TrimEnd>) -> Option<Stack> {
        let is_shut = end.is_some_and(|end| self.is_shut(name, end));
        let times = if is_shut { 2.0 } else { 1.0 };
        Some(self.strap_thickness(name)? * times)
    }

    pub(super) fn is_shut(&self, name: &str, end: TrimEnd) -> bool {
        let made = &self.design.trims[name].made;
        matches!(made, Made::Fabric { closed, .. } if closed[end as usize])
    }

    /// The layers of a hem at its thickest place, 0 where none is known.
    pub(super) fn hem_thickness(&self, chain: &[EdgeName], joined: &Groups) -> Stack {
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
        let enclosed = seams.filter(|(_, s)| s.kind.is_enclosed());
        if is_crossed(&joined_by(self.design, enclosed)) {
            most * ENCLOSED
        } else if is_crossed(joined) {
            most * CROSSED
        } else {
            most
        }
    }

    /// The fabric at a place of a piece, with the hem that lies there by now.
    pub(super) fn thickness_at(&self, piece: &str, at: Point) -> Option<Stack> {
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
}

/// `thinner` is what helps when it does not fit under the foot.
pub(super) fn thickness(stack: Option<Stack>, what: &str, thinner: &str) -> Option<Found> {
    let stack = stack?;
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
    if stack.load_mm > LIFT {
        let reason = if is_leather {
            format!("{reason}. The machine sews {LIFT:.0} mm at most")
        } else {
            format!("{reason}, and {LIFT:.0} mm fit under the foot")
        };
        Some((Ease::Impossible, reason, Some(thinner.to_owned())))
    } else if stack.load_mm > THICKNESS {
        let instead = "use a strong needle, and turn the wheel by hand over the thickest place";
        Some((Ease::Difficult, reason, Some(instead.to_owned())))
    } else {
        None
    }
}
