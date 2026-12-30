//! Smocking: points of a flat piece that are drawn together, a few at a time, so that it gets smaller and stands up in folds.

use kurbo::{Point, Rect};

use crate::geometry::outline::EdgeShape;
use crate::{Design, EdgeRun};

/// The part of an edge that smocking makes shorter, as fractions of the edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Taken {
    from: f64,
    to: f64,
    /// The length that is left of each millimeter there.
    left: f64,
}

impl Taken {
    /// How much of an edge is left between its start and a fraction of it, as a fraction as well.
    fn left_until(&self, at: f64) -> f64 {
        let inside = (at - self.from).clamp(0.0, self.to - self.from);
        at - inside * (1.0 - self.left)
    }

    /// How much is left between two fractions.
    pub fn left_between(&self, start: f64, end: f64) -> f64 {
        self.left_until(end) - self.left_until(start)
    }

    /// The place on the edge up to which so much is left, from its start.
    pub fn place_of(&self, start: f64, left: f64) -> f64 {
        let left = left + self.left_until(start);
        let whole = (self.to - self.from) * self.left;
        if left <= self.from {
            left
        } else if left >= self.from + whole {
            left + (self.to - self.from) - whole
        } else {
            self.from + (left - self.from) / self.left.max(1e-9)
        }
    }
}

/// What smocking takes up of an edge of a piece. `None` for an edge that it does not come close to.
pub(crate) fn taken(design: &Design, piece: &str, edge: &EdgeShape) -> Option<Taken> {
    /// Of what is taken up. Over a wider margin than this, the folds run out before they come to the edge.
    const MARGIN: f64 = 0.5;
    let own = design.smocked.iter().filter(|s| s.piece == piece);
    own.into_iter().find_map(|smocking| {
        let mut places = smocking.lines.iter().flatten();
        let first = *places.next()?;
        let area = places.fold(Rect::from_points(first, first), |area, p| area.union_pt(*p));
        let (from, to) = (*edge.points.first()?, *edge.points.last()?);
        let along = to - from;
        // An edge that goes across gets shorter with the width, and one that goes up with the height.
        let axis = usize::from(along.y.abs() > along.x.abs());
        let up = [smocking.flat_mm, smocking.finished_mm].map(|size| size[axis]);
        let middle = from.midpoint(to);
        let (margin, low, high) = if axis == 0 {
            let margin = (area.y0 - middle.y).max(middle.y - area.y1);
            let share = |x: f64| ((x - from.x) / along.x).clamp(0.0, 1.0);
            (margin, share(area.x0), share(area.x1))
        } else {
            let margin = (area.x0 - middle.x).max(middle.x - area.x1);
            let share = |y: f64| ((y - from.y) / along.y).clamp(0.0, 1.0);
            (margin, share(area.y0), share(area.y1))
        };
        let taken = Taken {
            from: low.min(high),
            to: low.max(high),
            left: up[1] / up[0].max(1e-9),
        };
        let is_near = margin <= MARGIN * (up[0] - up[1]);
        (is_near && taken.to > taken.from && taken.left < 1.0).then_some(taken)
    })
}

/// How much shorter smocking makes a part of an edge.
pub(crate) fn taken_up_mm(design: &Design, run: &EdgeRun) -> f64 {
    let panel = design.panel_of(&run.piece);
    let shape = panel.and_then(|p| EdgeShape::new(p, p.edges.get(&run.edge)?));
    let taken = shape.and_then(|shape| Some((taken(design, &run.piece, &shape)?, shape.length_mm)));
    taken.map_or(0.0, |(taken, length_mm)| {
        (run.end - run.start - taken.left_between(run.start, run.end)) * length_mm
    })
}

/// How far a pattern of lines goes on per repeat once each line is drawn together to one point, across and up, in the
/// units of its places. The fabric between two lines does not stretch, so they are at most as far apart as their nearest
/// points, or as the way over other lines. The folds can hold it smaller.
#[must_use]
pub fn drawn_together(lines: &[Vec<Point>], repeat: [f64; 2]) -> [f64; 2] {
    /// So many repeats each way show what the pattern does without its edges.
    const BLOCK: u32 = 7;
    const FROM: u32 = 1;
    const TO: u32 = 5;
    let shifted = |line: &Vec<Point>, across: u32, up: u32| -> Vec<Point> {
        let by = (f64::from(across) * repeat[0], f64::from(up) * repeat[1]);
        line.iter().map(|p| *p + by).collect()
    };
    let cells = (0..BLOCK).flat_map(|up| (0..BLOCK).map(move |across| (across, up)));
    let all: Vec<((u32, u32, usize), Vec<Point>)> = cells
        .flat_map(|(across, up)| {
            let lines = lines.iter().enumerate();
            lines.map(move |(i, line)| ((across, up, i), shifted(line, across, up)))
        })
        .collect();
    let gap = |a: &[Point], b: &[Point]| {
        let pairs = a.iter().flat_map(|p| b.iter().map(move |q| p.distance(*q)));
        pairs.fold(f64::INFINITY, f64::min)
    };
    // The shortest way over the fabric from one line to another one.
    let way = |from: (u32, u32), to: (u32, u32)| {
        let mut away: Vec<f64> = all.iter().map(|_| f64::INFINITY).collect();
        let mut is_done = vec![false; all.len()];
        for (i, ((across, up, line), _)) in all.iter().enumerate() {
            if (*across, *up, *line) == (from.0, from.1, 0) {
                away[i] = 0.0;
            }
        }
        loop {
            let open = (0..all.len()).filter(|i| !is_done[*i]);
            let Some(here) = open.min_by(|a, b| away[*a].total_cmp(&away[*b])) else {
                return f64::INFINITY;
            };
            if all[here].0 == (to.0, to.1, 0) {
                return away[here];
            }
            is_done[here] = true;
            for there in 0..all.len() {
                if !is_done[there] {
                    away[there] = away[there].min(away[here] + gap(&all[here].1, &all[there].1));
                }
            }
        }
    };
    let count = f64::from(TO - FROM);
    let middle = BLOCK / 2;
    [
        way((FROM, middle), (TO, middle)) / count,
        way((middle, FROM), (middle, TO)) / count,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(all: &[&[(f64, f64)]]) -> Vec<Vec<Point>> {
        let line = |line: &&[(f64, f64)]| line.iter().map(|p| Point::from(*p)).collect();
        all.iter().map(line).collect()
    }

    #[test]
    fn a_honeycomb_gets_half_as_wide() {
        let honeycomb = lines(&[&[(0.0, 0.0), (1.0, 0.0)], &[(1.0, 1.0), (2.0, 1.0)]]);
        assert_eq!(drawn_together(&honeycomb, [2.0, 2.0]), [1.0, 2.0]);
    }

    /// Where the way straight on is long, a shorter one goes over the lines beside it.
    #[test]
    fn the_shortest_way_counts() {
        let slanted = lines(&[&[(0.0, 0.0), (1.0, 1.0)], &[(1.0, 2.0), (0.0, 3.0)]]);
        let [across, up] = drawn_together(&slanted, [2.0, 4.0]);
        assert!((across - 2.0_f64.sqrt()).abs() < 1e-9, "{across}");
        assert!((up - 2.0).abs() < 1e-9, "{up}");
        let single = lines(&[&[(0.0, 0.0)]]);
        assert_eq!(drawn_together(&single, [3.0, 2.0]), [3.0, 2.0]);
    }
}
