//! Patterns for smocking: lines on a grid that repeat, and what they make of the fabric.

use anyhow::bail;
use seamwright_core::{Point, drawn_together};
use starlark::values::UnpackValue;
use starlark::values::Value;
use starlark::values::list_or_tuple::UnpackListOrTuple;

use crate::args::wrong;

/// The lines of one repeat, in squares of the grid.
pub(crate) struct Pattern {
    lines: Vec<Vec<Point>>,
    repeat: [i32; 2],
}

/// Lines on fabric, from the corner of the smocked part.
pub(crate) struct Smocked {
    pub lines: Vec<Vec<Point>>,
    pub flat_mm: [f64; 2],
    pub finished_mm: [f64; 2],
}

impl Pattern {
    /// Neighbors in a row are drawn together, and in the next row the ones between.
    pub fn honeycomb() -> Self {
        let line = |x: f64, y: f64| vec![Point::new(x, y), Point::new(x + 1.0, y)];
        Self {
            lines: vec![line(0.0, 0.0), line(1.0, 1.0)],
            repeat: [2, 2],
        }
    }

    pub fn new(lines: Vec<Value<'_>>, repeat: [i32; 2]) -> anyhow::Result<Self> {
        let wanted = "a line as a list of places on the grid, such as [(0, 0), (1, 1)]";
        let place = |value: Value<'_>| -> anyhow::Result<Point> {
            let pair = <(i32, i32)>::unpack_value(value).ok().flatten();
            let (x, y) = pair.ok_or_else(|| wrong(value, wanted))?;
            Ok(Point::new(f64::from(x), f64::from(y)))
        };
        let line = |value: Value<'_>| -> anyhow::Result<Vec<Point>> {
            let places = UnpackListOrTuple::<Value>::unpack_value(value)
                .ok()
                .flatten();
            let places = places.filter(|p| p.items.len() > 1);
            let places = places.ok_or_else(|| wrong(value, wanted))?;
            let places: Vec<Point> = places
                .items
                .into_iter()
                .map(place)
                .collect::<Result<_, _>>()?;
            if places.windows(2).any(|pair| pair[0] == pair[1]) {
                bail!("a line goes twice through one place, which draws nothing together");
            }
            Ok(places)
        };
        let lines = lines.into_iter().map(line);
        let lines: Vec<Vec<Point>> = lines.collect::<anyhow::Result<_>>()?;
        if lines.is_empty() {
            bail!("smock() needs at least one line");
        }
        Ok(Self { lines, repeat }).and_then(Self::without_shared_places)
    }

    /// A place that two lines share would draw both together.
    fn without_shared_places(self) -> anyhow::Result<Self> {
        let shifts = (-2..=2).flat_map(|across| (-2..=2).map(move |up| (across, up)));
        for (across, up) in shifts {
            let by = (
                f64::from(across * self.repeat[0]),
                f64::from(up * self.repeat[1]),
            );
            for (i, one) in self.lines.iter().enumerate() {
                for (j, other) in self.lines.iter().enumerate() {
                    let is_itself = i == j && (across, up) == (0, 0);
                    let shared = one
                        .iter()
                        .find(|p| other.iter().any(|q| p.distance(*q + by) < 1e-9));
                    if let Some(p) = shared.filter(|_| !is_itself) {
                        bail!(
                            "two lines go through the place ({}, {}) once the pattern repeats, so they would be drawn together as one",
                            p.x,
                            p.y
                        );
                    }
                }
            }
        }
        Ok(self)
    }

    pub fn on(&self, grid_mm: f64, count: [i32; 2]) -> Smocked {
        let repeat = self.repeat.map(f64::from);
        let cells = (0..count[1]).flat_map(|up| (0..count[0]).map(move |across| (across, up)));
        let lines: Vec<Vec<Point>> = cells
            .flat_map(|(across, up)| {
                let by = (f64::from(across) * repeat[0], f64::from(up) * repeat[1]);
                self.lines
                    .iter()
                    .map(move |line| line.iter().map(|p| *p + by).collect())
            })
            .collect();
        let all = || lines.iter().flatten();
        let end = |of: fn(&Point) -> f64, pick: fn(f64, f64) -> f64| {
            all().map(of).reduce(pick).unwrap_or(0.0)
        };
        let low = Point::new(end(|p| p.x, f64::min), end(|p| p.y, f64::min));
        let high = Point::new(end(|p| p.x, f64::max), end(|p| p.y, f64::max));
        let flat = [high.x - low.x, high.y - low.y];
        let pitch = drawn_together(&self.lines, repeat);
        let finished = [0, 1].map(|i| flat[i] - f64::from(count[i]) * (repeat[i] - pitch[i]));
        let on_fabric = |p: &Point| ((*p - low) * grid_mm).to_point();
        Smocked {
            lines: lines
                .iter()
                .map(|line| line.iter().map(on_fabric).collect())
                .collect(),
            flat_mm: flat.map(|squares| squares * grid_mm),
            finished_mm: finished.map(|squares| squares.max(0.0) * grid_mm),
        }
    }
}
