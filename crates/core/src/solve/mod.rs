//! Finds the unknowns of a design by running it again with trial values.
//!
//! The conditions are the requirements and the lengths of seam layers. Each gives a miss, as a
//! multiple of what is allowed, and the solver makes the sum of the squared misses small
//! (Levenberg-Marquardt, with slopes from differences between runs, inside the limits of the
//! unknowns). After that, preferences are met as closely as possible by steps that keep every
//! condition met: along the directions that no condition minds, and back onto the conditions
//! after each step.

mod svd;

use std::cell::{Cell, RefCell};

use crate::check::LENGTH_TOLERANCE_MM;
use crate::check::structure::structure;
use crate::geometry::path::layer_lengths;
use crate::solve::svd::{dot, svd};
use crate::{Design, Diagnostic, LimitHit, Quantity, Relation, Solution, Unknown};

/// Stops a design that never settles. A run takes well under a millisecond.
const MAX_RUNS: usize = 10_000;
/// Runs for each question about a failed solve: can it be met without this condition?
const RUNS_PER_QUESTION: usize = 1_500;
const MAX_STEPS: usize = 100;
/// A trial step for a slope, as a share of an unknown's scale.
const SLOPE_STEP: f64 = 1e-6;
/// A direction whose effect is this small, compared with the strongest one, has none.
const NO_EFFECT: f64 = 1e-6;

struct Condition {
    name: String,
    /// In multiples of the allowed miss, so 1 is just met.
    miss: f64,
    is_preference: bool,
    /// True for a condition that can be met with room to spare.
    is_one_sided: bool,
}

fn conditions(design: &Design) -> Vec<Condition> {
    let mut out = Vec::new();
    for (list, is_preference) in [(&design.requirements, false), (&design.preferences, true)] {
        out.extend(list.iter().map(|r| Condition {
            name: format!("\"{}\"", r.name),
            miss: r.miss() / r.within.max(1e-9),
            is_preference,
            is_one_sided: r.relation != Relation::Equals,
        }));
    }
    for (name, seam) in &design.seams {
        out.extend(
            layer_lengths(design, seam)
                .into_iter()
                .map(|length| Condition {
                    name: format!(
                        "the length of layer {} of seam \"{name}\"",
                        length.layer + 1
                    ),
                    miss: (length.actual_mm - length.wanted_mm) / LENGTH_TOLERANCE_MM,
                    is_preference: false,
                    is_one_sided: false,
                }),
        );
    }
    out
}

/// The limits and size of one unknown.
#[derive(Clone, Copy)]
struct Range {
    low: f64,
    high: f64,
    scale: f64,
}

impl Range {
    fn new(unknown: &Unknown) -> Self {
        let low = unknown.low.unwrap_or(f64::NEG_INFINITY);
        let high = unknown.high.unwrap_or(f64::INFINITY);
        let width = high - low;
        let scale = if width.is_finite() && width > 0.0 {
            width
        } else {
            unknown.start.abs().max(1.0)
        };
        Self { low, high, scale }
    }

    fn unlimited(self) -> Self {
        Self {
            low: f64::NEG_INFINITY,
            high: f64::INFINITY,
            ..self
        }
    }
}

/// A set of values, with the misses they give.
#[derive(Clone)]
struct Trial {
    values: Vec<f64>,
    misses: Vec<f64>,
}

struct Solver<'a> {
    run: &'a dyn Fn(&[f64]) -> Result<Design, Diagnostic>,
    names: Vec<String>,
    is_preference: Vec<bool>,
    is_one_sided: Vec<bool>,
    runs: Cell<usize>,
    /// Why the last trial that could not be used failed.
    trouble: RefCell<Option<String>>,
}

impl Solver<'_> {
    /// Runs the design. `None` when it fails, or no longer has the same conditions.
    fn trial(&self, values: Vec<f64>) -> Option<Trial> {
        if self.runs.get() >= MAX_RUNS {
            return None;
        }
        self.runs.set(self.runs.get() + 1);
        let design = match (self.run)(&values) {
            Ok(design) => design,
            Err(diagnostic) => {
                *self.trouble.borrow_mut() = Some(diagnostic.message);
                return None;
            }
        };
        let found = conditions(&design);
        let is_same = found.len() == self.names.len()
            && found.iter().zip(&self.names).all(|(c, n)| c.name == *n);
        if !is_same || found.iter().any(|c| !c.miss.is_finite()) {
            let message = "its seams or requirements change with the value of an unknown";
            *self.trouble.borrow_mut() = Some(message.into());
            return None;
        }
        Some(Trial {
            values,
            misses: found.into_iter().map(|c| c.miss).collect(),
        })
    }

    /// How each miss changes with each unknown, over one scale of the unknown. One column for
    /// each unknown.
    fn slopes(&self, at: &Trial, ranges: &[Range]) -> Option<Vec<Vec<f64>>> {
        let column = |i: usize| {
            let range = ranges[i];
            let step = SLOPE_STEP * range.scale;
            let side = |sign: f64| {
                let mut values = at.values.clone();
                values[i] = (values[i] + sign * step).clamp(range.low, range.high);
                self.trial(values)
            };
            // Next to a limit, or to values that the design cannot take, one side has to do.
            let ahead = side(1.0).unwrap_or_else(|| at.clone());
            let behind = side(-1.0).unwrap_or_else(|| at.clone());
            let run = (ahead.values[i] - behind.values[i]) / range.scale;
            (run > 0.0).then(|| {
                ahead
                    .misses
                    .iter()
                    .zip(&behind.misses)
                    .map(|(a, b)| (a - b) / run)
                    .collect()
            })
        };
        (0..ranges.len()).map(column).collect()
    }

    /// Walks downhill from `start`. `weights` says how much each condition counts.
    fn descend(&self, start: Trial, ranges: &[Range], weights: &[f64]) -> Trial {
        let weigh = |misses: &[f64]| {
            misses
                .iter()
                .zip(weights)
                .map(|(m, w)| m * w)
                .collect::<Vec<_>>()
        };
        let cost = |trial: &Trial| weigh(&trial.misses).iter().map(|m| m * m).sum::<f64>();
        let mut at = start;
        let mut damping = 1e-3;
        for _ in 0..MAX_STEPS {
            let Some(slopes) = self.slopes(&at, ranges) else {
                break;
            };
            let misses = weigh(&at.misses);
            let mut columns: Vec<Vec<f64>> = slopes.iter().map(|c| weigh(c)).collect();
            // An unknown at its limit, with everything better beyond it, stays there.
            for ((column, range), value) in columns.iter_mut().zip(ranges).zip(&at.values) {
                let uphill = dot(column, &misses);
                if (*value <= range.low && uphill > 0.0) || (*value >= range.high && uphill < 0.0) {
                    column.fill(0.0);
                }
            }
            let parts = svd(columns);
            let strengths: Vec<f64> = parts.scaled.iter().map(|c| dot(c, c)).collect();
            let strongest = strengths.iter().copied().fold(0.0, f64::max);
            if strongest == 0.0 {
                break;
            }
            let here = cost(&at);
            let mut next = None;
            while next.is_none() && damping < 1e9 {
                let mut values = at.values.clone();
                for ((scaled, right), strength) in
                    parts.scaled.iter().zip(&parts.right).zip(&strengths)
                {
                    // Leaving out directions without effect keeps the unknowns near their start.
                    if *strength > strongest * NO_EFFECT.powi(2) {
                        let amount = dot(scaled, &misses) / (strength + damping * strongest);
                        for ((value, direction), range) in values.iter_mut().zip(right).zip(ranges)
                        {
                            *value -= amount * direction * range.scale;
                        }
                    }
                }
                for (value, range) in values.iter_mut().zip(ranges) {
                    *value = value.clamp(range.low, range.high);
                }
                next = self.trial(values).filter(|trial| cost(trial) < here);
                damping = if next.is_some() {
                    (damping / 10.0).max(1e-15)
                } else {
                    damping * 10.0
                };
            }
            let Some(next) = next else { break };
            let moved = next
                .values
                .iter()
                .zip(&at.values)
                .zip(ranges)
                .map(|((a, b), r)| ((a - b) / r.scale).abs());
            let is_settled = moved.fold(0.0, f64::max) < 1e-12 || cost(&next) < 1e-20;
            at = next;
            if is_settled {
                break;
            }
        }
        at
    }

    /// The conditions that move with the unknowns at a trial.
    fn dependent(&self, slopes: &[Vec<f64>]) -> Vec<bool> {
        (0..self.names.len())
            .map(|c| slopes.iter().any(|column| column[c].abs() > 1e-9))
            .collect()
    }

    /// Whether a trial meets every condition that depends on an unknown, except those in `skip`.
    fn is_met(&self, trial: &Trial, slopes: &[Vec<f64>], skip: &[usize]) -> bool {
        let depends = self.dependent(slopes);
        (0..self.names.len()).all(|c| {
            !depends[c]
                || self.is_preference[c]
                || skip.contains(&c)
                || trial.misses[c].abs() <= 1.0
        })
    }

    /// 1 for each condition that counts, and 0 for the preferences and for those in `skip`.
    fn weights(&self, skip: &[usize]) -> Vec<f64> {
        let counts = |(c, is_preference): (usize, &bool)| !is_preference && !skip.contains(&c);
        self.is_preference
            .iter()
            .enumerate()
            .map(|c| f64::from(u8::from(counts(c))))
            .collect()
    }

    /// How far the preferences are from being met.
    fn dislike(&self, trial: &Trial) -> f64 {
        let misses = trial.misses.iter().zip(&self.is_preference);
        misses
            .filter(|(_, is_preference)| **is_preference)
            .map(|(miss, _)| miss * miss)
            .sum()
    }

    /// From values that meet the conditions, walks to values that also suit the preferences.
    fn suit(&self, start: Trial, ranges: &[Range]) -> Trial {
        /// The least share of the expected gain that makes a step worth taking. After a smaller
        /// gain, the slopes are not to be trusted that far, and a shorter step does better.
        const FAIR_SHARE: f64 = 0.1;
        let mut at = start;
        let mut damping = 1e-3;
        for _ in 0..MAX_STEPS {
            let Some(slopes) = self.slopes(&at, ranges) else {
                break;
            };
            let here = self.dislike(&at);
            let mut next = None;
            while next.is_none() && damping < 1e9 {
                // A condition met with nothing to spare may be in the way or behind. The first try
                // takes it to be behind.
                for holds_edges in [false, true] {
                    let step = self.step_aside(&at, &slopes, ranges, holds_edges, damping);
                    let expected = here - self.dislike_after(&at, &slopes, &step);
                    if expected <= 1e-12 * here {
                        continue;
                    }
                    let moved = at.values.iter().zip(step).zip(ranges);
                    let values = moved
                        .map(|((v, s), r)| (v + s * r.scale).clamp(r.low, r.high))
                        .collect();
                    let back = self.trial(values).map(|t| self.attempt(t, ranges, &[]));
                    let is_fair = |t: &Trial| here - self.dislike(t) >= FAIR_SHARE * expected;
                    next = back.filter(|(t, met)| *met && is_fair(t)).map(|(t, _)| t);
                    if next.is_some() {
                        break;
                    }
                }
                damping = if next.is_some() {
                    (damping / 10.0).max(1e-12)
                } else {
                    damping * 10.0
                };
            }
            let Some(next) = next else { break };
            at = next;
        }
        at
    }

    /// What the slopes say `dislike` will be after a step.
    fn dislike_after(&self, at: &Trial, slopes: &[Vec<f64>], step: &[f64]) -> f64 {
        let preferences = (0..self.names.len()).filter(|c| self.is_preference[*c]);
        let miss = |c: usize| {
            at.misses[c]
                + slopes
                    .iter()
                    .zip(step)
                    .map(|(column, s)| column[c] * s)
                    .sum::<f64>()
        };
        preferences.map(|c| miss(c).powi(2)).sum()
    }

    /// A step toward the preferences, in scales of the unknowns, that changes no condition as far
    /// as the slopes tell.
    fn step_aside(
        &self,
        at: &Trial,
        slopes: &[Vec<f64>],
        ranges: &[Range],
        holds_edges: bool,
        damping: f64,
    ) -> Vec<f64> {
        let count = slopes.len();
        let pick = |column: &Vec<f64>, wanted: &dyn Fn(usize) -> bool| -> Vec<f64> {
            column
                .iter()
                .enumerate()
                .filter(|(c, _)| wanted(*c))
                .map(|(_, slope)| *slope)
                .collect()
        };
        let is_held = |c: usize| !self.is_preference[c] && (holds_edges || !self.is_one_sided[c]);
        let is_wish = |c: usize| self.is_preference[c];
        let wishes = pick(&at.misses, &is_wish);
        let mut is_stuck = vec![false; count];
        loop {
            // A stuck unknown gets a condition of its own: not to move.
            let held = |(i, column): (usize, &Vec<f64>)| {
                let mut rows = pick(column, &is_held);
                rows.extend((0..count).map(|j| f64::from(u8::from(i == j && is_stuck[i]))));
                rows
            };
            let parts = svd(slopes.iter().enumerate().map(held).collect());
            let strengths: Vec<f64> = parts.scaled.iter().map(|c| dot(c, c)).collect();
            let strongest = strengths.iter().copied().fold(0.0, f64::max);
            let is_free = |strength: &f64| *strength <= strongest * NO_EFFECT.powi(2);
            let free: Vec<&Vec<f64>> = parts
                .right
                .iter()
                .zip(&strengths)
                .filter(|(_, s)| is_free(s))
                .map(|(v, _)| v)
                .collect();
            // How the preferences change along each free direction.
            let wish_slopes: Vec<Vec<f64>> =
                slopes.iter().map(|column| pick(column, &is_wish)).collect();
            let along = |direction: &&Vec<f64>| -> Vec<f64> {
                let row = |w: usize| {
                    direction
                        .iter()
                        .zip(&wish_slopes)
                        .map(|(d, c)| d * c[w])
                        .sum()
                };
                (0..wishes.len()).map(row).collect()
            };
            let inner = svd(free.iter().map(along).collect());
            let inner_strengths: Vec<f64> = inner.scaled.iter().map(|c| dot(c, c)).collect();
            let top = inner_strengths.iter().copied().fold(0.0, f64::max);
            let mut step = vec![0.0; count];
            for ((scaled, right), strength) in
                inner.scaled.iter().zip(&inner.right).zip(&inner_strengths)
            {
                if *strength > top * NO_EFFECT.powi(2) {
                    let amount = -dot(scaled, &wishes) / (strength + damping * top);
                    for (direction, share) in free.iter().zip(right) {
                        for (total, part) in step.iter_mut().zip(*direction) {
                            *total += amount * share * part;
                        }
                    }
                }
            }
            // An unknown that is pushed against its limit stops there, and the others make do.
            let pushed =
                step.iter()
                    .zip(&at.values)
                    .zip(ranges)
                    .enumerate()
                    .find(|(i, ((s, v), r))| {
                        !is_stuck[*i]
                            && ((**v <= r.low && **s < -1e-12) || (**v >= r.high && **s > 1e-12))
                    });
            match pushed {
                Some((i, _)) => is_stuck[i] = true,
                None => return step,
            }
        }
    }

    /// Descends from `start`, and says whether that met every condition except those in `skip`.
    fn attempt(&self, start: Trial, ranges: &[Range], skip: &[usize]) -> (Trial, bool) {
        let end = self.descend(start, ranges, &self.weights(skip));
        let met = self
            .slopes(&end, ranges)
            .is_some_and(|slopes| self.is_met(&end, &slopes, skip));
        (end, met)
    }

    /// The best end from `first` and from places spread over the ranges.
    fn search(&self, first: &Trial, ranges: &[Range], skip: &[usize]) -> (Trial, bool) {
        const STARTS: u32 = 8;
        let (mut best, met) = self.attempt(first.clone(), ranges, skip);
        if met {
            return (best, true);
        }
        let weights = self.weights(skip);
        let cost = |t: &Trial| {
            t.misses
                .iter()
                .zip(&weights)
                .map(|(m, w)| (m * w).powi(2))
                .sum::<f64>()
        };
        for i in 1..=STARTS {
            let spread = |(range, (value, base)): (&Range, (&f64, u32))| {
                let share = radical_inverse(i, base);
                if (range.high - range.low).is_finite() {
                    range.low + share * (range.high - range.low)
                } else {
                    (value + (2.0 * share - 1.0) * range.scale).clamp(range.low, range.high)
                }
            };
            let bases = [2, 3, 5, 7, 11, 13, 17, 19].into_iter().cycle();
            let values = ranges
                .iter()
                .zip(first.values.iter().zip(bases))
                .map(spread)
                .collect();
            let Some(start) = self.trial(values) else {
                continue;
            };
            let (end, met) = self.attempt(start, ranges, skip);
            if met {
                return (end, true);
            }
            if cost(&end) < cost(&best) {
                best = end;
            }
        }
        (best, false)
    }

    /// A smallest set of conditions that contradict each other. Every condition that the rest
    /// cannot be met without is left out in turn, so what remains is needed for the contradiction.
    ///
    /// The search for a solution can miss one, and then blame the wrong conditions. So the set is
    /// tried once more from many starts. When it can be met after all, the result is the second
    /// list: conditions of which any one can be left out to meet the rest.
    fn conflict(&self, best: &Trial, first: &Trial, ranges: &[Range]) -> [Vec<String>; 2] {
        let mut depends = vec![false; self.names.len()];
        self.runs.set(MAX_RUNS - RUNS_PER_QUESTION);
        for trial in [best, first] {
            if let Some(slopes) = self.slopes(trial, ranges) {
                depends
                    .iter_mut()
                    .zip(self.dependent(&slopes))
                    .for_each(|(all, one)| *all |= one);
            }
        }
        let is_candidate = |c: &usize| depends[*c] && !self.is_preference[*c];
        let candidates: Vec<usize> = (0..self.names.len()).filter(is_candidate).collect();
        // Each question gets a budget of its own. One that runs out of it has no answer, and a
        // guess would send the author after the wrong condition.
        let has_run_out = Cell::new(false);
        let is_solved = |skip: &[usize]| {
            let met = [best, first].into_iter().any(|from| {
                self.runs.set(MAX_RUNS - RUNS_PER_QUESTION);
                self.attempt(from.clone(), ranges, skip).1
            });
            has_run_out.set(has_run_out.get() || (!met && self.runs.get() >= MAX_RUNS));
            met
        };
        let mut left_out: Vec<usize> = Vec::new();
        for condition in &candidates {
            left_out.push(*condition);
            if is_solved(&left_out) {
                left_out.pop();
            }
        }
        let named = |list: Vec<usize>| -> Vec<String> {
            list.into_iter().map(|c| self.names[c].clone()).collect()
        };
        self.runs.set(MAX_RUNS / 2);
        let is_wrong = self.search(first, ranges, &left_out).1;
        if is_wrong || has_run_out.get() {
            let helps = candidates.into_iter().filter(|c| is_solved(&[*c]));
            return [Vec::new(), named(helps.collect())];
        }
        let needed = candidates.into_iter().filter(|c| !left_out.contains(c));
        [named(needed.collect()), Vec::new()]
    }
}

/// Spreads whole numbers evenly over 0 to 1: a different `base` gives an unrelated spread.
fn radical_inverse(mut index: u32, base: u32) -> f64 {
    let (mut out, mut share) = (0.0, 1.0);
    while index > 0 {
        share /= f64::from(base);
        out += share * f64::from(index % base);
        index /= base;
    }
    out
}

/// Unknowns that can move without changing any miss.
fn undetermined(unknowns: &[Unknown], slopes: Vec<Vec<f64>>) -> Vec<String> {
    let parts = svd(slopes);
    let strength = |column: &Vec<f64>| dot(column, column).sqrt();
    let strongest = parts.scaled.iter().map(strength).fold(0.0, f64::max);
    let mut is_loose = vec![false; unknowns.len()];
    for (scaled, right) in parts.scaled.iter().zip(&parts.right) {
        if strength(scaled) <= strongest * NO_EFFECT {
            for (loose, share) in is_loose.iter_mut().zip(right) {
                *loose |= share.abs() > 0.1;
            }
        }
    }
    unknowns
        .iter()
        .zip(is_loose)
        .filter(|(_, loose)| *loose)
        .map(|(u, _)| u.name.clone())
        .collect()
}

/// Solves a design. `run` gives the design for a set of values, in the order of its unknowns,
/// and `first` is the design at their start. `near` has values to start from instead, such as the
/// answer of the next size.
///
/// The result has the best values found and says how the solve ended. An error is returned only
/// when the design cannot be run at the values that were chosen.
pub fn solve(
    run: &dyn Fn(&[f64]) -> Result<Design, Diagnostic>,
    first: Design,
    near: Option<&[f64]>,
) -> Result<Design, Diagnostic> {
    if first.unknowns.is_empty() || !structure(&first).is_empty() {
        return Ok(first);
    }
    let found = conditions(&first);
    let solver = Solver {
        run,
        is_preference: found.iter().map(|c| c.is_preference).collect(),
        is_one_sided: found.iter().map(|c| c.is_one_sided).collect(),
        names: found.into_iter().map(|c| c.name).collect(),
        runs: Cell::new(0),
        trouble: RefCell::new(None),
    };
    let unknowns = first.unknowns.clone();
    let ranges: Vec<Range> = unknowns.iter().map(Range::new).collect();
    let near = near.filter(|n| n.len() == ranges.len()).and_then(|near| {
        let within = near.iter().zip(&ranges);
        solver.trial(within.map(|(v, r)| v.clamp(r.low, r.high)).collect())
    });
    let start = near.or_else(|| solver.trial(unknowns.iter().map(|u| u.start).collect()));
    let Some(start) = start else {
        return Ok(first);
    };
    let (mut best, met) = solver.search(&start, &ranges, &[]);
    let mut solution = Solution {
        met,
        ..Solution::default()
    };
    if met {
        if solver.is_preference.contains(&true) {
            best = solver.suit(best, &ranges);
        }
    } else {
        let free: Vec<Range> = ranges.iter().map(|r| r.unlimited()).collect();
        let (beyond, met_beyond) = solver.attempt(best.clone(), &free, &[]);
        for (((unknown, range), value), wanted) in unknowns
            .iter()
            .zip(&ranges)
            .zip(&best.values)
            .zip(&beyond.values)
        {
            let limit = if *value <= range.low {
                range.low
            } else {
                range.high
            };
            let is_past = *wanted < range.low || *wanted > range.high;
            if (*value - limit).abs() <= 1e-9 * range.scale && (is_past || !met_beyond) {
                let quantity = |value| Quantity {
                    value,
                    unit: unknown.value.unit,
                };
                solution.limits.push(LimitHit {
                    unknown: unknown.name.clone(),
                    limit: quantity(limit),
                    wanted: met_beyond.then(|| quantity(*wanted)),
                });
            }
        }
        if !met_beyond {
            [solution.conflict, solution.any_of] = solver.conflict(&best, &start, &ranges);
        }
        solution.trouble = solver.trouble.take();
    }
    if let Some(slopes) = solver.slopes(&best, &ranges) {
        solution.undetermined = undetermined(&unknowns, slopes);
    }
    let mut design = run(&best.values)?;
    design.solution = Some(solution);
    Ok(design)
}

#[cfg(test)]
mod tests {
    use crate::{Code, Relation, Requirement};
    use proptest::prelude::*;

    use super::*;

    /// A design with nothing but unknowns and conditions.
    fn design(
        unknowns: &[(f64, f64, f64)],
        values: &[f64],
        conditions: Vec<Requirement>,
    ) -> Design {
        let mut design = Design::default();
        for (i, ((start, low, high), value)) in unknowns.iter().zip(values).enumerate() {
            design.unknowns.push(Unknown {
                name: format!("x{i}"),
                value: Quantity::mm(*value),
                start: *start,
                low: low.is_finite().then_some(*low),
                high: high.is_finite().then_some(*high),
            });
        }
        design.requirements = conditions;
        design
    }

    fn condition(name: &str, actual: f64, relation: Relation, target: f64) -> Requirement {
        Requirement {
            name: name.into(),
            actual: Quantity::mm(actual),
            relation,
            target: Quantity::mm(target),
            within: 0.5,
        }
    }

    fn solve_for(
        unknowns: &[(f64, f64, f64)],
        conditions: impl Fn(&[f64]) -> Vec<Requirement>,
    ) -> (Vec<f64>, Solution) {
        let run = |values: &[f64]| Ok(design(unknowns, values, conditions(values)));
        let starts: Vec<f64> = unknowns.iter().map(|u| u.0).collect();
        let solved = solve(&run, run(&starts).unwrap(), None).unwrap();
        (
            solved.unknowns.iter().map(|u| u.value.value).collect(),
            solved.solution.unwrap(),
        )
    }

    const ANY: (f64, f64) = (f64::NEG_INFINITY, f64::INFINITY);

    #[test]
    fn a_circle_and_a_line_meet_near_the_start() {
        for (start, wanted) in [(10.0, 60.0), (-10.0, -60.0)] {
            let (x, solution) = solve_for(&[(start, ANY.0, ANY.1), (50.0, ANY.0, ANY.1)], |x| {
                vec![
                    condition("radius", x[0].hypot(x[1]), Relation::Equals, 100.0),
                    condition("height", x[1], Relation::Equals, 80.0),
                ]
            });
            assert!(solution.met && solution.undetermined.is_empty());
            assert!(
                (x[0] - wanted).abs() < 1e-6 && (x[1] - 80.0).abs() < 1e-6,
                "{x:?}"
            );
        }
    }

    #[test]
    fn a_loose_unknown_is_named_and_stays_near_its_start() {
        let (x, solution) = solve_for(
            &[(10.0, ANY.0, ANY.1), (30.0, ANY.0, ANY.1), (5.0, 0.0, 9.0)],
            |x| {
                vec![
                    condition("sum", x[0] + x[1], Relation::Equals, 60.0),
                    condition("small", x[2], Relation::AtMost, 8.0),
                ]
            },
        );
        assert!(solution.met);
        assert_eq!(solution.undetermined, ["x0", "x1", "x2"]);
        assert!(
            (x[0] + x[1] - 60.0).abs() < 1e-6 && x[0] > 9.0 && x[1] > 29.0,
            "{x:?}"
        );
        assert!(
            (x[2] - 5.0).abs() < 1e-9,
            "a condition that is met does not move an unknown"
        );
    }

    #[test]
    fn a_preference_decides_only_what_the_conditions_leave_open() {
        let run = |values: &[f64]| {
            let sum = condition("sum", values[0] + values[1], Relation::Equals, 60.0);
            let mut design = design(&[(1.0, 0.0, 100.0), (1.0, 0.0, 100.0)], values, vec![sum]);
            design.preferences = vec![
                condition("equal", values[0] - values[1], Relation::Equals, 0.0),
                condition("big", values[0] + values[1], Relation::Equals, 90.0),
            ];
            Ok(design)
        };
        let solved = solve(&run, run(&[1.0, 1.0]).unwrap(), None).unwrap();
        assert!(solved.solution.unwrap().met);
        for unknown in &solved.unknowns {
            assert!((unknown.value.value - 30.0).abs() < 1e-3, "{unknown:?}");
        }
    }

    fn preferring(
        unknowns: &[(f64, f64, f64)],
        conditions: impl Fn(&[f64]) -> Vec<Requirement>,
        preferences: impl Fn(&[f64]) -> Vec<Requirement>,
    ) -> Vec<f64> {
        let run = |values: &[f64]| {
            let mut design = design(unknowns, values, conditions(values));
            design.preferences = preferences(values);
            Ok(design)
        };
        let starts: Vec<f64> = unknowns.iter().map(|u| u.0).collect();
        let solved = solve(&run, run(&starts).unwrap(), None).unwrap();
        assert!(solved.solution.unwrap().met);
        solved.unknowns.iter().map(|u| u.value.value).collect()
    }

    #[test]
    fn a_preference_is_reached_along_a_curved_condition() {
        let circle = |x: &[f64]| {
            vec![condition(
                "circle",
                x[0].hypot(x[1]),
                Relation::Equals,
                100.0,
            )]
        };
        let level = |x: &[f64]| vec![condition("level", x[1], Relation::Equals, 0.0)];
        let x = preferring(&[(3.0, 0.0, 300.0), (99.0, ANY.0, ANY.1)], circle, level);
        assert!((x[0] - 100.0).abs() < 1e-3 && x[1].abs() < 1e-2, "{x:?}");
    }

    #[test]
    fn a_preference_leaves_the_edge_of_a_condition_but_not_through_it() {
        let least = |x: &[f64]| vec![condition("least", x[0], Relation::AtLeast, 50.0)];
        for (wish, wanted) in [(80.0, 80.0), (20.0, 50.0)] {
            let prefer = |x: &[f64]| vec![condition("wish", x[0], Relation::Equals, wish)];
            let x = preferring(&[(30.0, ANY.0, ANY.1)], least, prefer);
            assert!((x[0] - wanted).abs() < 1e-3, "{x:?}");
        }
    }

    /// The first unknown stops at its limit, and the second one does what it can.
    #[test]
    fn a_preference_past_a_limit_moves_the_others() {
        let sum = |x: &[f64]| {
            vec![condition(
                "sum",
                x[0] + x[1] + x[2],
                Relation::Equals,
                100.0,
            )]
        };
        let prefer = |x: &[f64]| vec![condition("wish", x[0] + 0.5 * x[1], Relation::Equals, 60.0)];
        let x = preferring(
            &[(10.0, 0.0, 40.0), (10.0, 0.0, 90.0), (80.0, 0.0, 90.0)],
            sum,
            prefer,
        );
        assert!(
            (x[0] + 0.5 * x[1] - 60.0).abs() < 1e-3 && x[0] <= 40.0,
            "{x:?}"
        );
        assert!((x.iter().sum::<f64>() - 100.0).abs() < 1e-3, "{x:?}");
    }

    #[test]
    fn a_limit_in_the_way_is_named_with_the_value_that_would_work() {
        let (x, solution) = solve_for(&[(10.0, 0.0, 50.0)], |x| {
            vec![condition("long", 2.0 * x[0], Relation::Equals, 120.0)]
        });
        assert_eq!(x, [50.0]);
        assert!(!solution.met && solution.conflict.is_empty());
        let hit = &solution.limits[0];
        assert_eq!((hit.unknown.as_str(), hit.limit.value), ("x0", 50.0));
        assert!((hit.wanted.unwrap().value - 60.0).abs() < 1e-6);
    }

    #[test]
    fn only_the_conditions_in_conflict_are_named() {
        let (_, solution) = solve_for(&[(10.0, ANY.0, ANY.1), (10.0, ANY.0, ANY.1)], |x| {
            vec![
                condition("a", x[0], Relation::AtLeast, 50.0),
                condition("b", x[0], Relation::AtMost, 40.0),
                condition("c", x[1], Relation::Equals, 20.0),
                condition("fixed", 7.0, Relation::Equals, 9.0),
            ]
        });
        assert!(!solution.met);
        assert_eq!(solution.conflict, ["\"a\"", "\"b\""]);
    }

    /// Two equal conditions, like the side seams of a bag, stand for one side of a contradiction.
    /// Another contradiction beside it is not mixed in.
    #[test]
    fn a_contradiction_is_named_without_twins_or_bystanders() {
        let (_, solution) = solve_for(&[(10.0, ANY.0, ANY.1), (10.0, ANY.0, ANY.1)], |x| {
            vec![
                condition("height", x[0], Relation::Equals, 500.0),
                condition("left", x[0], Relation::Equals, 400.0),
                condition("right", x[0], Relation::Equals, 400.0),
            ]
        });
        assert_eq!(solution.conflict, ["\"height\"", "\"right\""]);
        let (_, solution) = solve_for(&[(10.0, ANY.0, ANY.1), (10.0, ANY.0, ANY.1)], |x| {
            vec![
                condition("a", x[0], Relation::Equals, 400.0),
                condition("b", x[0], Relation::Equals, 500.0),
                condition("c", x[1], Relation::Equals, 400.0),
                condition("d", x[1], Relation::Equals, 500.0),
            ]
        });
        assert_eq!(solution.conflict, ["\"c\"", "\"d\""]);
    }

    /// The conditions are met with room to spare at first, and the wish reaches for their edge
    /// while another wish is already met.
    #[test]
    fn a_preference_goes_up_to_the_edge_of_a_curved_condition() {
        for least in [100.0, 170.0, 230.0] {
            let opening = |x: &[f64]| {
                let length = 2.0 * (x[0] * x[0] + 0.02 * x[0].powi(3)).sqrt();
                vec![condition("opening", length, Relation::AtLeast, least)]
            };
            let wishes = |x: &[f64]| {
                vec![
                    condition("shallow", x[0], Relation::Equals, 10.0),
                    condition("other", x[1], Relation::Equals, 50.0),
                ]
            };
            let x = preferring(&[(12.0, 5.0, 200.0), (20.0, 0.0, 90.0)], opening, wishes);
            let slack = opening(&x)[0].actual.value - least;
            assert!(
                slack.abs() < 0.6 && (x[1] - 50.0).abs() < 1e-3,
                "{least}: {x:?}, {slack}"
            );
        }
    }

    /// A square root of 0 or less makes the run fail, and the way to the answer passes close by.
    #[test]
    fn values_that_the_design_cannot_take_are_walked_around() {
        let run = |values: &[f64]| {
            if values[0] <= 1.0 {
                return Err(Diagnostic::error(Code::Evaluation, "too small"));
            }
            let height = condition("height", (values[0] - 1.0).ln(), Relation::Equals, -3.0);
            Ok(design(&[(5.0, ANY.0, ANY.1)], values, vec![height]))
        };
        let solved = solve(&run, run(&[5.0]).unwrap(), None).unwrap();
        assert!(solved.solution.unwrap().met);
        assert!((solved.unknowns[0].value.value - (1.0 + (-3.0_f64).exp())).abs() < 1e-6);
    }

    #[test]
    fn a_design_that_changes_its_conditions_says_so() {
        let (_, solution) = solve_for(&[(10.0, 0.0, 100.0)], |x| {
            let mut out = vec![condition("a", x[0], Relation::Equals, 60.0)];
            if x[0] > 40.0 {
                out.push(condition("b", x[0], Relation::Equals, 60.0));
            }
            out
        });
        assert!(!solution.met);
        assert!(solution.trouble.unwrap().contains("change with the value"));
    }

    proptest! {
        /// Conditions made from known values are met again from another start.
        #[test]
        fn a_problem_with_an_answer_is_solved(
            answer in prop::collection::vec(20.0..180.0_f64, 3),
            start in prop::collection::vec(20.0..180.0_f64, 3),
        ) {
            let lengths = |x: &[f64]| [
                x[0].hypot(x[1]),
                x[1] + 0.3 * x[2],
                x[2] + 0.001 * x[0] * x[1],
            ];
            let wanted = lengths(&answer);
            let unknowns: Vec<_> = start.iter().map(|s| (*s, 10.0, 200.0)).collect();
            let (x, solution) = solve_for(&unknowns, |x| {
                let pairs = lengths(x).into_iter().zip(wanted).enumerate();
                pairs.map(|(i, (a, w))| condition(&i.to_string(), a, Relation::Equals, w)).collect()
            });
            prop_assert!(solution.met, "{answer:?} from {start:?} ended at {x:?}");
        }
    }
}
