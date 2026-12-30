//! Where a dart or a pleat opens on the outline: how it is pressed, and how the cut line, the
//! notches, and a hem go across it.

use kurbo::{Point, Vec2};

use crate::geometry::cutline::{Cover, edge_covers};
use crate::geometry::outline::{EdgeShape, hem_end, outward, unit};
use crate::pattern::{Notch, notch};
use crate::{Dart, Design, Finish, Panel, Seam, SeamKind};

/// Which way the fold of a dart is pressed, as the pattern lies on the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pressed {
    Down,
    /// Toward the middle of the piece.
    Center,
    Left,
    Right,
}

/// Where a dart opens on the outline, with the parts of its edge on both sides of it.
pub(crate) struct Mouth<'a> {
    /// The part that arrives at the dart, and the one that leaves it. One is missing where a pleat reaches to an end
    /// of the edge.
    beside: [Option<&'a str>; 2],
    /// Those of the only part, twice, where one is missing.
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
        let place = |edge: &String| panel.outline.iter().position(|e| e == edge);
        let own = place(&dart.legs[0])?;
        let parts = panel.chains.get(&dart.edge)?.iter();
        let (before, after): (Vec<&String>, Vec<&String>) =
            parts.partition(|part| place(part).is_some_and(|at| at < own));
        let beside = [before.last(), after.first()].map(|part| part.map(|p| p.as_str()));
        let shape = |edge: &str| EdgeShape::new(panel, panel.edges.get(edge)?);
        let shapes = [
            shape(beside[0].or(beside[1])?)?,
            shape(beside[1].or(beside[0])?)?,
        ];
        let [first, second] = [shape(&dart.legs[0])?, shape(&dart.legs[1])?];
        let ends = [*first.points.first()?, *second.points.last()?];
        let tip = *second.points.first()?;
        let (under, pressed) = side(panel, ends, tip, shapes[0].end_directions[1]);
        Some(Self {
            beside,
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
        let covers = |edge: &str| edge_covers(design, piece, edge);
        let before = self.beside[0].and_then(|edge| covers(edge).pop());
        let after = self.beside[1].and_then(|edge| covers(edge).into_iter().next());
        [before.or(after), after.or(before)].map(|c| c.map_or(Cover::Nothing, |c| c.2))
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
            let mark = |(outer, at): (Point, Point)| Notch {
                outer,
                inner: outer - square * 4.0,
                at,
            };
            return ends.zip(self.ends).map(mark).collect();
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

/// How the visible fold of a pleat moves when it is folded, as the panel is drawn.
pub(crate) fn pleat_move(panel: &Panel, dart: &Dart) -> Option<Vec2> {
    let over = dart.pleat.as_ref()?.over;
    let ends = Mouth::new(panel, dart)?.ends;
    Some(ends[1 - over] - ends[over])
}

/// Where the places of a panel are once its pleats are folded that go right across it, as on a pocket. The origin stays.
pub fn folded(panel: &Panel) -> impl Fn(Point) -> Point + use<> {
    let across = panel.darts.iter().filter(|(name, dart)| {
        let partner = dart.pleat.as_ref().and_then(|p| p.partner.as_ref());
        partner.is_some_and(|partner| *name < partner)
    });
    // The way along the edge, and what is taken up of it.
    let taken: Vec<(Vec2, f64, f64)> = across
        .filter_map(|(_, dart)| {
            let [a, b] = Mouth::new(panel, dart)?.ends;
            let way = (b - a) / a.distance(b).max(1e-9);
            Some((way, a.to_vec2().dot(way), b.to_vec2().dot(way)))
        })
        .collect();
    move |place| {
        let moved = taken.iter().map(|(way, from, to)| {
            let passed = |at: f64| (at - from).clamp(0.0, to - from);
            *way * (passed(place.to_vec2().dot(*way)) - passed(0.0))
        });
        place - moved.fold(Vec2::ZERO, |sum, by| sum + by)
    }
}

/// The outline of a panel without the edges inside the pleats that go right across it.
pub(crate) fn line_past_folds(panel: &Panel) -> Vec<Point> {
    let is_across = |dart: &&Dart| dart.pleat.as_ref().is_some_and(|p| p.partner.is_some());
    let inside = panel.darts.values().filter(is_across);
    let inside: Vec<&String> = inside.flat_map(|dart| &dart.legs).collect();
    let edges = panel.outline.iter().filter(|name| !inside.contains(name));
    let shapes = edges.filter_map(|name| EdgeShape::new(panel, panel.edges.get(name)?));
    shapes.flat_map(|shape| shape.points).collect()
}

/// The two lines of a pleat. The fabric is folded along the first one, and the fold is laid onto
/// the second one.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PleatLines {
    pub fold: [Point; 2],
    pub onto: [Point; 2],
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
