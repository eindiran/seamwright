//! Curves by what they have to do: the directions at their ends, and how full or how long they are.

use anyhow::bail;
use seamwright_core::{Curve, Point, Vec2, curve_length};
use starlark::values::Value;

use crate::args::{one_or_many, wrong};
use crate::number::{Dimension, Number};

/// The direction of a curve at one of its ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Way {
    /// It runs on from the neighboring edge, or into it.
    Smooth,
    /// Square to the neighboring edge.
    Square,
    /// Along this direction.
    Along(Vec2),
}

/// How far a curve keeps the directions of its ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Fullness {
    /// For each end, as a share of the straight distance.
    Shares([f64; 2]),
    /// As far as makes the curve this long.
    Length(f64),
}

/// About a circle, for a quarter turn.
const USUAL: f64 = 0.4;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Bend {
    pub leave: Way,
    pub arrive: Way,
    pub fullness: Fullness,
}

/// What an author can say about a curve. Without any of it, an edge is a line.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Said<'v> {
    pub leave: Option<Value<'v>>,
    pub arrive: Option<Value<'v>>,
    pub full: Option<Value<'v>>,
    pub length: Option<Value<'v>>,
}

impl Said<'_> {
    pub fn is_anything(&self) -> bool {
        [self.leave, self.arrive, self.full, self.length]
            .iter()
            .any(Option::is_some)
    }
}

fn way(value: Option<Value<'_>>, what: &str) -> anyhow::Result<Way> {
    let Some(value) = value else {
        return Ok(Way::Smooth);
    };
    Ok(match value.unpack_str() {
        Some("smooth") => Way::Smooth,
        Some("square") => Way::Square,
        Some("right") => Way::Along(Vec2::new(1.0, 0.0)),
        Some("up") => Way::Along(Vec2::new(0.0, 1.0)),
        Some("left") => Way::Along(Vec2::new(-1.0, 0.0)),
        Some("down") => Way::Along(Vec2::new(0.0, -1.0)),
        Some(other) => bail!(
            "{what} is \"{other}\", but has to be smooth, square, up, down, left, right, or an angle such as 30 * deg"
        ),
        None => {
            let angle = Number::expect(value, Dimension::ANGLE, what)?;
            Way::Along(Vec2::from_angle(angle.to_radians()))
        }
    })
}

impl Bend {
    pub fn read(said: Said<'_>) -> anyhow::Result<Self> {
        /// A curve that keeps its directions for longer than this runs into itself.
        const FULLEST: f64 = 2.0;
        let share = |value| match Number::expect(value, Dimension::NONE, "full")? {
            share if (0.0..=FULLEST).contains(&share) => Ok(share),
            share => bail!("full is {share}, but has to be from 0 to {FULLEST}, such as {USUAL}"),
        };
        let fullness = match (said.full, said.length) {
            (Some(_), Some(_)) => bail!("give a curve either full or a length"),
            (None, None) => Fullness::Shares([USUAL; 2]),
            (None, Some(long)) => {
                Fullness::Length(Number::expect(long, Dimension::LENGTH, "the length")?)
            }
            (Some(full), None) => Fullness::Shares(match one_or_many(full)[..] {
                [both] => [share(both)?; 2],
                [first, last] => [share(first)?, share(last)?],
                _ => return Err(wrong(full, "one number for full, or one for each end")),
            }),
        };
        Ok(Self {
            leave: way(said.leave, "leave")?,
            arrive: way(said.arrive, "arrive")?,
            fullness,
        })
    }

    /// The curve between two points. `near` are the directions of the neighbors where they meet it, along the
    /// outline. `None` is for one that waits for this curve.
    pub fn curve(&self, from: Point, to: Point, near: [Option<Vec2>; 2]) -> anyhow::Result<Curve> {
        let across = to - from;
        let chord = across.hypot();
        if chord < 1e-9 {
            return Ok(Curve::Line);
        }
        let direction = |way: Way, near: Option<Vec2>| -> anyhow::Result<Vec2> {
            if let Way::Along(direction) = way {
                return Ok(direction);
            }
            let Some(near) = near else {
                bail!(
                    "two curves take their direction from each other where they meet. Give one of them an angle there, or up, down, left, or right"
                );
            };
            if way == Way::Smooth {
                return Ok(near);
            }
            let left = Vec2::new(-near.y, near.x);
            // Of the two square ways, the one that leads to the other end.
            Ok(if left.dot(across) < -1e-9 * chord {
                -left
            } else {
                left
            })
        };
        let ways = [
            direction(self.leave, near[0])?,
            direction(self.arrive, near[1])?,
        ];
        let with = |shares: [f64; 2]| Curve::Cubic {
            control_1: from + ways[0] * (shares[0] * chord),
            control_2: to - ways[1] * (shares[1] * chord),
        };
        let wanted = match self.fullness {
            Fullness::Shares(shares) => return Ok(with(shares)),
            Fullness::Length(wanted) => wanted,
        };
        let long = |share: f64| curve_length(from, with([share; 2]), to);
        let (mut low, mut high) = (0.0, 0.0);
        if wanted < chord - 1e-6 {
            bail!("the curve cannot be {wanted:.1} mm long: straight, it is {chord:.1} mm");
        }
        while long(high) < wanted {
            (low, high) = (high, high + 0.25);
            if high > 2.0 {
                bail!(
                    "with these directions at its ends, the curve is {:.1} mm long at most, and not {wanted:.1} mm",
                    long(2.0)
                );
            }
        }
        for _ in 0..60 {
            let middle = f64::midpoint(low, high);
            if long(middle) < wanted {
                low = middle;
            } else {
                high = middle;
            }
        }
        Ok(with([f64::midpoint(low, high); 2]))
    }
}

/// The radius of an arc that rises this far over the straight line between its ends. Both are negative for one
/// that turns inward.
pub(crate) fn radius_of(chord: f64, bulge: f64) -> anyhow::Result<f64> {
    let most = chord * (std::f64::consts::SQRT_2 - 1.0) / 2.0;
    if bulge == 0.0 {
        bail!("an arc without a bulge is a line()");
    }
    if bulge.abs() > most * (1.0 + 1e-9) {
        bail!(
            "an arc over {chord:.1} mm rises by {most:.1} mm at most, which is a quarter circle, and not by {:.1} mm: use two arcs, or bend()",
            bulge.abs()
        );
    }
    Ok((chord * chord / 4.0 + bulge * bulge) / (2.0 * bulge))
}
