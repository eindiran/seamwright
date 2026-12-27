//! What can go wrong between the sizes of a design. Each size has all the other checks for itself.

use std::collections::BTreeSet;

use seamwright_model::{
    Code, Design, Diagnostic, Kind, Operation, Quantity, SizeColumn, SizeTable, Unit,
};

use crate::outline::EdgeShape;

/// Checks a range of sizes, in the order of its table. `None` is a size that did not run.
#[must_use]
pub fn check_sizes(sizes: &[Option<&Design>]) -> Vec<Diagnostic> {
    let known: Vec<&Design> = sizes.iter().copied().flatten().collect();
    let Some(table) = known.first().and_then(|d| d.sizes.as_ref()) else {
        return Vec::new();
    };
    let base = known.iter().find(|d| place(d) == Some(table.base));
    let base = base.unwrap_or(&known[0]);
    let mut found = zigzags(base, table);
    found.extend(backward(base, table));
    let differences: Vec<Diagnostic> = known
        .iter()
        .filter_map(|other| difference(base, other, table))
        .collect();
    if differences.is_empty() {
        found.extend(jumps(&known, table));
    }
    found.extend(differences);
    found
}

fn place(design: &Design) -> Option<usize> {
    design.sizes.as_ref().map(|t| t.current)
}

/// Measurements that grow and then shrink, which is most often a typing error.
fn zigzags(design: &Design, table: &SizeTable) -> Vec<Diagnostic> {
    let is_zigzag = |values: &[Quantity]| {
        let steps = || values.windows(2).map(|w| w[1].value - w[0].value);
        steps().any(|s| s > 1e-6) && steps().any(|s| s < -1e-6)
    };
    let columns = table.columns.iter().filter(|c| is_zigzag(&c.values));
    let error = |column: &SizeColumn| {
        let each = table.names.iter().zip(&column.values);
        let list: Vec<String> = each.map(|(name, v)| format!("{name} {v}")).collect();
        let message = format!(
            "\"{}\" goes up and down from size to size: {}",
            column.name,
            list.join(", ")
        );
        Diagnostic::error(Code::SizeTable, message)
            .with_help("check the numbers, and that the sizes are listed from small to large")
            .at(design.source(Kind::Sizes, ""))
    };
    columns.map(error).collect()
}

/// The one value that breaks a column which is even without it, and what would be even.
fn odd_one(values: &[Quantity]) -> Option<(usize, f64)> {
    /// How uneven a column is with the value, and how even without it.
    const ODD: f64 = 2.5;
    const EVEN: f64 = 1.3;
    let ratio = |values: &[f64]| {
        let steps: Vec<f64> = values.windows(2).map(|w| w[1] - w[0]).collect();
        let (low, high) = steps.iter().fold((f64::INFINITY, 0.0_f64), |(l, h), s| {
            (l.min(s.abs()), h.max(s.abs()))
        });
        let is_one_way = steps.iter().all(|s| *s > 0.0) || steps.iter().all(|s| *s < 0.0);
        if is_one_way {
            high / low
        } else {
            f64::INFINITY
        }
    };
    let values: Vec<f64> = values.iter().map(|v| v.value).collect();
    let last = values.len() - 1;
    if values.len() < 5 || ratio(&values) < ODD {
        return None;
    }
    (0..=last).find_map(|i| {
        let even = match i {
            0 => 2.0 * values[1] - values[2],
            _ if i == last => 2.0 * values[last - 1] - values[last - 2],
            _ => f64::midpoint(values[i - 1], values[i + 1]),
        };
        let mut without = values.clone();
        without[i] = even;
        (ratio(&without) < EVEN).then_some((i, even))
    })
}

/// How large a size's name says that it is. `None` for a name that says nothing.
fn rank(name: &str) -> Option<f64> {
    let upper = name.to_uppercase();
    if let Ok(number) = upper.parse() {
        return Some(number);
    }
    let core = upper.trim_start_matches(|c: char| c == 'X' || c.is_ascii_digit());
    let prefix = &upper[..upper.len() - core.len()];
    let count = match prefix.trim_end_matches('X').parse::<u8>() {
        Ok(number) if prefix.ends_with('X') => f64::from(number),
        Ok(_) => return None,
        Err(_) => f64::from(u8::try_from(prefix.len()).ok()?),
    };
    match core {
        "S" => Some(-1.0 - count),
        "M" if prefix.is_empty() => Some(0.0),
        "L" => Some(1.0 + count),
        _ => None,
    }
}

/// Values that break an even column, and names that run against the measurements.
fn backward(design: &Design, table: &SizeTable) -> Vec<Diagnostic> {
    let at = || design.source(Kind::Sizes, "");
    let mut found = Vec::new();
    for column in &table.columns {
        let Some((i, even)) = odd_one(&column.values) else {
            continue;
        };
        let (value, unit) = (column.values[i], column.values[i].unit);
        let message = format!(
            "\"{}\" is {value} in size {}, and all other sizes grow evenly: {} would fit in",
            column.name,
            table.names[i],
            Quantity { value: even, unit }
        );
        found.push(
            Diagnostic::warning(Code::SizeTable, message)
                .with_help("check this number for a typing error")
                .at(at()),
        );
    }
    // A column that was entered from large to small, beside others that grow.
    let growth = |c: &&SizeColumn| {
        let (first, last) = (c.values[0], c.values[c.values.len() - 1]);
        last.value - first.value
    };
    let lengths = || {
        table
            .columns
            .iter()
            .filter(|c| c.values[0].unit == Unit::Millimeter)
    };
    if let Some(grows) = lengths().find(|c| growth(c) > 1.0) {
        for shrinks in lengths().filter(|c| growth(c) < -1.0) {
            let message = format!(
                "\"{}\" shrinks from size {} to size {}, while \"{}\" grows",
                shrinks.name,
                table.names[0],
                table.names[table.names.len() - 1],
                grows.name
            );
            found.push(
                Diagnostic::warning(Code::SizeTable, message)
                    .with_help(
                        "list every measurement in the order of the sizes, from small to large",
                    )
                    .at(at()),
            );
        }
    }
    let ranks: Option<Vec<f64>> = table.names.iter().map(|n| rank(n)).collect();
    if ranks.is_some_and(|r| r.windows(2).any(|w| w[1] <= w[0])) {
        let message = format!(
            "the sizes are not listed from small to large: {}",
            table.names.join(", ")
        );
        found.push(
            Diagnostic::warning(Code::SizeTable, message)
                .with_help(
                    "list the sizes from small to large, and the measurements in the same order",
                )
                .at(at()),
        );
    }
    found
}

/// The names that a step works on, without its numbers.
fn work(operation: &Operation) -> String {
    match operation {
        Operation::Stuff {
            through, filling, ..
        } => format!("stuff {filling} {through:?}"),
        Operation::SewOn {
            piece, onto, edges, ..
        } => format!("sew {piece} on {onto} {edges:?}"),
        Operation::Embroider { what, piece, .. } => format!("embroider {what} on {piece}"),
        other => format!("{other:?}"),
    }
}

/// The first thing that one size has and another does not. They share one pattern sheet and one
/// list of steps.
fn difference(base: &Design, other: &Design, table: &SizeTable) -> Option<Diagnostic> {
    fn edges(design: &Design) -> BTreeSet<String> {
        let pieces = design.pieces.iter();
        let edges = pieces.flat_map(|(name, piece)| {
            let outline = design.panels.get(&piece.panel).map(|p| &p.outline);
            let outline = outline.into_iter().flatten();
            outline.map(move |edge| format!("edge {name}.{edge}"))
        });
        let seams = design.seams.keys().map(|s| format!("seam \"{s}\""));
        edges.chain(seams).collect()
    }
    let name = |design: &Design| place(design).map_or("", |i| &table.names[i]).to_owned();
    let (here, there) = (edges(base), edges(other));
    let what = if let Some(extra) = there.difference(&here).next() {
        format!(
            "size {} has {extra}, and size {} does not",
            name(other),
            name(base)
        )
    } else if let Some(missing) = here.difference(&there).next() {
        format!(
            "size {} has {missing}, and size {} does not",
            name(base),
            name(other)
        )
    } else {
        let steps = |d: &Design| {
            d.steps
                .iter()
                .map(|s| work(&s.operation))
                .collect::<Vec<_>>()
        };
        if steps(base) == steps(other) {
            return None;
        }
        format!(
            "sizes {} and {} have different steps",
            name(base),
            name(other)
        )
    };
    let mut found = Diagnostic::error(Code::SizesDiffer, what)
        .with_help("give every size the same pieces, edges, seams, and steps, or write a file of its own for the sizes that differ")
        .at(base.source(Kind::Sizes, ""));
    found.sizes = vec![name(other)];
    Some(found)
}

/// True when two steps of a series are not of one kind: they point different ways, or one is more
/// than `ratio` times the other. `least` is what does not matter.
fn is_uneven(first: f64, second: f64, least: f64, ratio: f64) -> bool {
    let (small, large) = (first.abs().min(second.abs()), first.abs().max(second.abs()));
    (first - second).abs() > least && (first * second < 0.0 || large > ratio * small)
}

/// Edges and unknowns that jump from one size to the next while the measurements grow evenly. The
/// solver has then found an answer of another kind, or an unknown has stopped at its limit.
fn jumps(sizes: &[&Design], table: &SizeTable) -> Vec<Diagnostic> {
    /// Less than this is not seen in the finished work.
    const LEAST_MM: f64 = 8.0;
    /// A pattern follows its measurements in curves, so that its steps vary more than theirs.
    const PATTERN_RATIO: f64 = 3.0;
    const TABLE_RATIO: f64 = 1.6;
    /// More are not read.
    const MOST: usize = 3;
    let mut found: Vec<Diagnostic> = Vec::new();
    let mut reported: BTreeSet<usize> = BTreeSet::new();
    for three in sizes.windows(3) {
        let places: Vec<usize> = three.iter().filter_map(|d| place(d)).collect();
        let [a, b, c] = places[..] else { continue };
        let is_steady = |values: &[Quantity]| {
            let (first, second) = (
                values[b].value - values[a].value,
                values[c].value - values[b].value,
            );
            let scale = first.abs().max(second.abs());
            !is_uneven(first, second, 0.0, TABLE_RATIO) || scale < 1e-6
        };
        if b != a + 1 || c != b + 1 || !table.columns.iter().all(|col| is_steady(&col.values)) {
            continue;
        }
        // The size of the jump, the first size of the two that it is between, and what jumps.
        let mut uneven: Vec<(f64, usize, String)> = Vec::new();
        let pair = |i: usize| format!("{} and {}", table.names[i], table.names[i + 1]);
        let mut compare = |name: String, values: [f64; 3]| {
            let (first, second) = (values[1] - values[0], values[2] - values[1]);
            if !is_uneven(first, second, LEAST_MM, PATTERN_RATIO) {
                return;
            }
            let (at, jump, other, step) = if first.abs() > second.abs() {
                (a, first, b, second)
            } else {
                (b, second, a, first)
            };
            // Adding 0.0 turns -0 into 0.
            let text = format!(
                "{name} changes by {:.0} mm there, and by {:.0} mm between {}",
                jump.round() + 0.0,
                step.round() + 0.0,
                pair(other)
            );
            uneven.push(((first - second).abs(), at, text));
        };
        for (name, panel) in &three[1].panels {
            for edge in &panel.outline {
                let length = |d: &&Design| {
                    let panel = d.panels.get(name)?;
                    Some(EdgeShape::new(panel, panel.edges.get(edge)?)?.length_mm)
                };
                let lengths: Vec<f64> = three.iter().filter_map(length).collect();
                if let [x, y, z] = lengths[..] {
                    compare(format!("edge {name}.{edge}"), [x, y, z]);
                }
            }
        }
        let lengths = three[1].unknowns.iter();
        for unknown in lengths.filter(|u| u.value.unit == Unit::Millimeter) {
            let value = |d: &&Design| {
                let same = d.unknowns.iter().find(|u| u.name == unknown.name)?;
                Some(same.value.value)
            };
            let values: Vec<f64> = three.iter().filter_map(value).collect();
            if let [x, y, z] = values[..] {
                compare(format!("\"{}\"", unknown.name), [x, y, z]);
            }
        }
        uneven.sort_by(|a, b| b.0.total_cmp(&a.0));
        for at in [a, b] {
            let here: Vec<&String> = uneven.iter().filter(|u| u.1 == at).map(|u| &u.2).collect();
            // The next three sizes see the same jump again.
            if here.is_empty() || !reported.insert(at) {
                continue;
            }
            let mut list: Vec<String> = here.iter().take(MOST).map(|t| (*t).clone()).collect();
            if here.len() > MOST {
                list.push(format!("and {} more", here.len() - MOST));
            }
            let message = format!(
                "the pattern jumps between sizes {}, although the measurements grow evenly: {}",
                pair(at),
                list.join("; ")
            );
            found.push(
                Diagnostic::warning(Code::UnevenGrade, message)
                    .with_help("look at both sizes in render. An unknown may have stopped at its limit, or a formula may switch between two cases. A prefer() that suits every size settles an unknown")
                    .at(three[1].source(Kind::Sizes, "")),
            );
        }
    }
    found
}
