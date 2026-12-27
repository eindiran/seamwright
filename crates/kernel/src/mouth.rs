//! Where a dart or a pleat opens on the outline: how it is pressed, and how the cut line, the
//! notches, and a hem go across it.

use kurbo::{Point, Vec2};
use seamwright_model::{Dart, Design, Finish, Panel, Seam, SeamKind};

use crate::cut::{Cover, Notch, edge_covers, notch};
use crate::outline::{EdgeShape, hem_end, outward, unit};

/// Which way the fold of a dart is pressed, as the pattern lies on the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pressed {
    Down,
    /// Toward the middle of the piece.
    Center,
    Left,
    Right,
}

/// Where a dart opens on the outline, with the edges on both sides of it.
pub(crate) struct Mouth<'a> {
    names: [&'a str; 2],
    /// The edge that arrives at the dart, and the one that leaves it.
    shapes: [EdgeShape; 2],
    pub ends: [Point; 2],
    pub tip: Point,
    is_pleat: bool,
    /// The end, 0 or 1, that the fold is pressed toward, and how to say that.
    under: usize,
    pressed: Pressed,
}

fn mirrored(p: Point, on: Point, along: Vec2) -> Point {
    on + along * (2.0 * (p - on).dot(along)) - (p - on)
}

impl<'a> Mouth<'a> {
    pub fn new(panel: &'a Panel, dart: &Dart) -> Option<Self> {
        let n = panel.outline.len();
        let at = panel.outline.iter().position(|e| *e == dart.legs[0])?;
        let names = [at + n - 1, at + 2].map(|i| panel.outline[i % n].as_str());
        let shape = |edge: &str| EdgeShape::new(panel, panel.edges.get(edge)?);
        let shapes = [shape(names[0])?, shape(names[1])?];
        let ends = [*shapes[0].points.last()?, *shapes[1].points.first()?];
        let tip = shape(&dart.legs[0])?.points[1];
        let (under, pressed) = side(panel, ends, tip, shapes[0].end_directions[1]);
        Some(Self {
            names,
            shapes,
            ends,
            tip,
            is_pleat: dart.pleat.is_some(),
            under,
            pressed,
        })
    }

    /// What the fabric beside each end of the mouth is for.
    pub fn covers(&self, design: &Design, piece: &str) -> [Cover; 2] {
        let before = edge_covers(design, piece, self.names[0]).pop();
        let after = edge_covers(design, piece, self.names[1]).into_iter().next();
        [before, after].map(|c| c.map_or(Cover::Nothing, |c| c.2))
    }

    /// The direction into the piece, past the tip of a dart or square to the edge at a pleat.
    pub fn ahead(&self) -> Vec2 {
        if self.is_pleat {
            -outward(unit(self.ends[1] - self.ends[0]))
        } else {
            unit(self.tip - self.ends[0].midpoint(self.ends[1]))
        }
    }

    /// The sewing line across the mouth, as the points from the first end to the dart's own fold
    /// line, and those from there to just before the second end.
    ///
    /// Sewn shut, the dart is folded and lies on the piece beside it. Its fabric has to end where
    /// the piece under it ends, so the line across the mouth is the image of the edge there:
    /// mirrored at the leg, and again at the dart's fold line. A hem is folded along a straight
    /// line, and a pleat lies flat, so nothing is added there.
    pub fn crossing(&self, covers: &[Cover; 2]) -> [Vec<Point>; 2] {
        let [a, b] = self.ends;
        let is_hem = |c: &Cover| matches!(c, Cover::Finish(Finish::Hem { .. }));
        if self.is_pleat || covers.iter().any(is_hem) {
            return [vec![a], Vec::new()];
        }
        let is_first_under = self.under == 0;
        let mut under = self.shapes[self.under].points.clone();
        if is_first_under {
            under.reverse();
        }
        let leg = unit(under[0] - self.tip);
        let fold = unit(unit(a - self.tip) + unit(b - self.tip));
        let image = under.iter().map(|p| mirrored(*p, self.tip, leg));
        let past = |p: Point| fold.cross(p - self.tip);
        let mut near: Vec<Point> = Vec::new();
        let mut peak = a.midpoint(b);
        for p in image {
            if let Some(last) = near.last().copied()
                && past(last) * past(p) <= 0.0
            {
                peak = last.lerp(p, past(last) / (past(last) - past(p)));
                break;
            }
            near.push(p);
        }
        let far = near.iter().skip(1).rev();
        let far = far.map(|p| mirrored(*p, self.tip, fold));
        let far: Vec<Point> = std::iter::once(peak).chain(far).collect();
        if is_first_under {
            return [near, far];
        }
        // Seen from the second end, so it is put the other way around.
        let first = std::iter::once(a).chain(far.into_iter().skip(1).rev());
        let second = std::iter::once(peak).chain(near.into_iter().skip(1).rev());
        [first.collect(), second.collect()]
    }

    /// The legs of a dart through a hem, folded up and down like the hem itself. Sewn along them,
    /// the hem is as wide as the piece that it lies on.
    pub fn hem_lines(&self, covers: &[Cover; 2]) -> Vec<Vec<Point>> {
        if self.is_pleat {
            return Vec::new();
        }
        let along = unit(self.ends[1] - self.ends[0]);
        let line = |(end, cover): (Point, &Cover)| {
            let Cover::Finish(Finish::Hem { depth_mm, .. }) = cover else {
                return None;
            };
            let leg = unit(end - self.tip);
            let straight = || vec![end, end + outward(along) * cover.width_mm()];
            let folded = hem_end(self.tip, end, along, cover.width_mm(), *depth_mm, leg);
            Some(folded.unwrap_or_else(straight))
        };
        self.ends.into_iter().zip(covers).filter_map(line).collect()
    }

    pub fn notches(&self, covers: &[Cover; 2]) -> Vec<Notch> {
        let directions = [
            self.shapes[0].end_directions[1],
            self.shapes[1].end_directions[0],
        ];
        if self.is_pleat {
            let square = outward(unit(self.ends[1] - self.ends[0]));
            let width = covers.iter().map(|c| c.width_mm()).fold(0.0, f64::max);
            return self.ends.map(|end| notch(end, square, width)).to_vec();
        }
        let hems = self.hem_lines(covers);
        if !hems.is_empty() {
            let square = outward(unit(self.ends[1] - self.ends[0]));
            let ends = hems.iter().filter_map(|line| line.last().copied());
            let mark = |outer: Point| Notch {
                outer,
                inner: outer - square * 4.0,
            };
            return ends.map(mark).collect();
        }
        let sides = directions.into_iter().zip(covers);
        let mark = |(end, (direction, cover)): (Point, (Vec2, &Cover))| {
            let leg = unit(end - self.tip);
            // Along the leg, the cut line is farther away where the leg is not square to it.
            let square = leg.cross(direction).abs().max(0.3);
            notch(end, leg, cover.width_mm() / square)
        };
        self.ends.into_iter().zip(sides).map(mark).collect()
    }
}

/// The end of a mouth that the fold is pressed toward: the lower one at a side, and otherwise the
/// one near the middle of the piece, or the lower one where the middle is not known.
fn side(panel: &Panel, [a, b]: [Point; 2], tip: Point, arriving: Vec2) -> (usize, Pressed) {
    let lower = usize::from(b.y < a.y);
    if (a.y - b.y).abs() > (a.x - b.x).abs() {
        return (lower, Pressed::Down);
    }
    if let Some(axis) = panel.fold_x_mm {
        let is_second = (b.x - axis).abs() < (a.x - axis).abs();
        return (usize::from(is_second), Pressed::Center);
    }
    // Square to its edge, a dart ends flush to either side.
    let is_square = unit(a - tip).cross(arriving).abs() > 0.998;
    if is_square {
        return (lower, Pressed::Center);
    }
    let (under, over) = if lower == 0 { (a, b) } else { (b, a) };
    (
        lower,
        if under.x < over.x {
            Pressed::Left
        } else {
            Pressed::Right
        },
    )
}

/// Which way a dart is pressed. The cut line is shaped for it.
#[must_use]
pub fn pressed(panel: &Panel, dart: &Dart) -> Option<Pressed> {
    Mouth::new(panel, dart).map(|m| m.pressed)
}

/// The seam at the other end of a pleat that runs across its piece. Both are folded at once.
pub(crate) fn other_end<'a>(design: &'a Design, seam: &Seam) -> Option<&'a str> {
    if seam.kind != SeamKind::Pleat {
        return None;
    }
    let run = &seam.layers.first()?.runs.first()?;
    let panel = design.panel_of(&run.piece)?;
    let this = panel.darts.values().find(|d| d.legs[0] == run.edge)?;
    let partner = panel.darts.get(this.pleat.as_ref()?.partner.as_ref()?)?;
    let is_partner = |other: &Seam| {
        let there = other.layers.first().and_then(|l| l.runs.first());
        other.kind == SeamKind::Pleat
            && there.is_some_and(|r| r.piece == run.piece && r.edge == partner.legs[0])
    };
    let found = design.seams.iter().find(|(_, other)| is_partner(other));
    found.map(|(name, _)| name.as_str())
}

/// The name that the author gave a pleat, for the seam at either of its ends.
pub(crate) fn pleat_name<'a>(design: &'a Design, name: &'a str) -> &'a str {
    let first = design
        .seams
        .get(name)
        .and_then(|seam| other_end(design, seam));
    first
        .filter(|first| name.strip_suffix("_end") == Some(first))
        .unwrap_or(name)
}

/// The two lines of a pleat. The fabric is folded along the first one, and the fold is laid onto
/// the second one.
#[derive(Debug, Clone, PartialEq)]
pub struct PleatLines {
    pub fold: [Point; 2],
    pub onto: [Point; 2],
}

impl PleatLines {
    /// The part on one side of an upright line.
    pub(crate) fn half(&self, axis: f64, side: f64) -> Option<Self> {
        let reach = |p: Point| (p.x - axis) * side;
        let clip = |line: [Point; 2]| {
            let [p, q] = line;
            if reach(p).max(reach(q)) <= 1e-6 {
                return None;
            }
            let crossing = || p.lerp(q, (axis - p.x) / (q.x - p.x));
            Some([
                if reach(p) < 0.0 { crossing() } else { p },
                if reach(q) < 0.0 { crossing() } else { q },
            ])
        };
        Some(Self {
            fold: clip(self.fold)?,
            onto: clip(self.onto)?,
        })
    }
}

/// The lines of every pleat of a panel, each once.
#[must_use]
pub fn pleats(panel: &Panel) -> Vec<PleatLines> {
    /// How far the lines of a pleat go that starts at one edge only.
    const SHOWN_MM: f64 = 60.0;
    let mut out = Vec::new();
    for (name, dart) in &panel.darts {
        let Some(pleat) = &dart.pleat else { continue };
        let partner = pleat.partner.as_ref();
        if partner.is_some_and(|p| p < name) {
            continue;
        }
        let Some(mouth) = Mouth::new(panel, dart) else {
            continue;
        };
        let other = partner.and_then(|p| panel.darts.get(p));
        let other = other.and_then(|d| Some((Mouth::new(panel, d)?, d.pleat.as_ref()?.over)));
        let line = |is_fold: bool| {
            let here = mouth.ends[if is_fold { pleat.over } else { 1 - pleat.over }];
            let there = match &other {
                Some((mouth, over)) => mouth.ends[if is_fold { *over } else { 1 - over }],
                None => here + mouth.ahead() * SHOWN_MM,
            };
            [here, there]
        };
        out.push(PleatLines {
            fold: line(true),
            onto: line(false),
        });
    }
    out
}
