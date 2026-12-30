//! Smocking: points of a flat piece that are drawn together, a few at a time, so that it gets smaller and stands up in folds.

use kurbo::Point;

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
