//! The report as text. The lists are most of it and say nothing about an error, so they wait until
//! the design has none.

use std::fmt;

use clap::ValueEnum;
use rmcp::schemars::JsonSchema;
use seamwright_model::{Diagnostic, Ease, Severity};
use serde::Deserialize;

use crate::describe::sew_heading;
use crate::report::{Handling, Report, SizeResult};

/// More findings than this are only counted. Most of them follow from the first ones.
const MOST_FINDINGS: usize = 20;

/// When the text has the assumptions, the fabric, what to buy, the pieces, and the steps. `Auto` is
/// once the design has no errors.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(crate = "rmcp::schemars")]
pub enum Lists {
    #[default]
    Auto,
    Always,
    Never,
}

/// A report as text.
pub struct Answer<'a> {
    pub report: &'a Report,
    pub lists: Lists,
}

/// The findings and the conclusion of a report.
pub struct Brief<'a>(pub &'a Report);

impl fmt::Display for Brief<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.write_findings(f)?;
        write!(f, "{}", self.0.conclusion())
    }
}

fn write_list(f: &mut fmt::Formatter<'_>, title: &str, lines: &[String]) -> fmt::Result {
    if lines.is_empty() {
        return Ok(());
    }
    writeln!(f, "{title}")?;
    for (i, line) in lines.iter().enumerate() {
        writeln!(f, "  {}. {line}", i + 1)?;
    }
    Ok(())
}

fn write_steps(f: &mut fmt::Formatter<'_>, report: &Report) -> fmt::Result {
    let (steps, repeats) = (&report.instructions, &report.repeats);
    if !steps.is_empty() {
        writeln!(f, "{}:", sew_heading(report.make))?;
    }
    for (i, step) in steps.iter().enumerate() {
        match repeats.iter().find(|r| r.steps.contains(&i)) {
            Some(repeat) if repeat.steps.start == i => {
                writeln!(f, "  {}. {}.", repeat.numbers(), repeat.text)?;
            }
            Some(_) => {}
            None => writeln!(f, "  {}. {step}", i + 1)?,
        }
    }
    Ok(())
}

impl fmt::Display for Answer<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let report = self.report;
        report.write_findings(f)?;
        for line in report.size_table() {
            writeln!(f, "{line}")?;
        }
        // The table has them for every size.
        let unknowns = report.unknowns.iter().filter(|_| report.sizes.is_empty());
        let solved: Vec<String> = unknowns
            .map(|u| format!("{} is {}", u.name, u.value))
            .collect();
        let missed = report.preferences.iter().filter(|p| !p.met).map(|p| {
            let r = &p.requirement;
            format!("{} is {}, and {} was preferred", r.name, r.actual, r.target)
        });
        let missed: Vec<String> = missed.collect();
        write_list(f, "Solved, or the best attempt:", &solved)?;
        write_list(
            f,
            "Not as preferred, because of a requirement, a limit, or another preference:",
            &missed,
        )?;
        let lists = [
            ("Assumed, so ask the user:", &report.assumptions),
            ("Fabric:", &report.fabric_list),
            ("Buy, besides the fabric:", &report.shopping_list),
            ("Cut:", &report.cutting_list),
        ];
        let has_lists = match self.lists {
            Lists::Auto => report.ok,
            Lists::Always => true,
            Lists::Never => false,
        };
        if has_lists {
            if let Some(slashes) = &report.slashes {
                writeln!(f, "{slashes}.")?;
            }
            for (title, lines) in lists {
                write_list(f, title, lines)?;
            }
            write_steps(f, report)?;
        }
        if report.ok || has_lists {
            report.write_difficult(f)?;
        }
        let has_more = lists.iter().any(|(_, lines)| !lines.is_empty());
        let has_more = has_more || !report.instructions.is_empty();
        if self.lists == Lists::Auto && !has_lists && has_more {
            writeln!(
                f,
                "The lists of fabric, pieces, and steps come once the errors are fixed."
            )?;
        }
        write!(f, "{}", report.conclusion())
    }
}

/// The name of a code in the guide, which is also its JSON form.
fn code(diagnostic: &Diagnostic) -> String {
    let text = serde_json::to_string(&diagnostic.code).expect("a code is a plain name");
    text.trim_matches('"').to_owned()
}

/// A row of the size table: its title, and a cell for each size.
type Row = (String, Vec<String>);

impl Report {
    /// The difficult steps. A way to do several of them otherwise is told once, after them.
    fn write_difficult(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The impossible ones are told with the findings.
        let difficult = self.handling.iter().filter(|h| h.ease == Ease::Difficult);
        let difficult: Vec<&Handling> = difficult.collect();
        if difficult.is_empty() {
            return Ok(());
        }
        writeln!(f, "Difficult to sew on the {} machine:", self.machine)?;
        let mut ways: Vec<(&str, Vec<usize>)> = Vec::new();
        for one in &difficult {
            let Some(instead) = &one.instead else {
                continue;
            };
            match ways.iter_mut().find(|(way, _)| way == instead) {
                Some((_, steps)) if steps.contains(&one.step) => {}
                Some((_, steps)) => steps.push(one.step),
                None => ways.push((instead, vec![one.step])),
            }
        }
        let (shared, own): (Vec<_>, Vec<_>) =
            ways.into_iter().partition(|(_, steps)| steps.len() > 1);
        for one in &difficult {
            let sizes = match &one.sizes[..] {
                [] => String::new(),
                some => format!(" (size {})", some.join(", ")),
            };
            writeln!(f, "  Step {}{sizes}: {}", one.step, one.reason)?;
            let is_own = |way: &&String| own.iter().any(|(known, _)| known == way);
            if let Some(instead) = one.instead.as_ref().filter(is_own) {
                writeln!(f, "    instead: {instead}")?;
            }
        }
        for (way, steps) in shared {
            let steps: Vec<String> = steps.iter().map(usize::to_string).collect();
            let steps = match &steps[..] {
                [one, other] => format!("{one} and {other}"),
                [before @ .., last] => format!("{}, and {last}", before.join(", ")),
                [] => String::new(),
            };
            writeln!(f, "  Instead, at steps {steps}: {way}")?;
        }
        Ok(())
    }

    fn write_findings(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for d in self.diagnostics.iter().take(MOST_FINDINGS) {
            let severity = match d.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
            };
            write!(f, "{severity}[{}]", code(d))?;
            if let Some(at) = &d.source {
                write!(f, " {}:{}:{}", at.file, at.line, at.column)?;
            }
            match &d.sizes[..] {
                [] => {}
                [one] => write!(f, " (size {one})")?,
                [first, ..] => write!(f, " (sizes {}, numbers for {first})", d.sizes.join(", "))?,
            }
            writeln!(f, ": {}", d.message)?;
            if let Some(help) = &d.help {
                writeln!(f, "  help: {help}")?;
            }
        }
        let mut more: Vec<(String, usize)> = Vec::new();
        for d in self.diagnostics.iter().skip(MOST_FINDINGS) {
            let code = code(d);
            match more.iter_mut().find(|(known, _)| *known == code) {
                Some((_, count)) => *count += 1,
                None => more.push((code, 1)),
            }
        }
        if !more.is_empty() {
            let count: usize = more.iter().map(|(_, count)| count).sum();
            let kinds = more.iter().map(|(code, count)| format!("{count} {code}"));
            let kinds = kinds.collect::<Vec<_>>().join(", ");
            writeln!(f, "and {count} more, which the JSON has: {kinds}")?;
        }
        Ok(())
    }

    /// Whether the design is right, in a line.
    fn conclusion(&self) -> String {
        let is_warning = |d: &&Diagnostic| d.severity == Severity::Warning;
        let state = match self.diagnostics.iter().filter(is_warning).count() {
            _ if !self.ok => "has errors".to_owned(),
            0 => "ok".to_owned(),
            1 => "no errors, but 1 warning".to_owned(),
            n => format!("no errors, but {n} warnings"),
        };
        if self.sizes.is_empty() {
            let met = self.requirements.iter().filter(|r| r.met).count();
            let count = self.requirements.len();
            return format!(
                "{}: {state}, {met} of {count} requirements met",
                self.design
            );
        }
        let is_good = |s: &&SizeResult| s.requirements.iter().all(|r| r.met);
        let good = self.sizes.iter().filter(is_good).count();
        format!(
            "{}: {state}, every requirement met in {good} of {} sizes",
            self.design,
            self.sizes.len()
        )
    }

    /// A row for each measurement, solved value, and requirement, and a column for each size.
    fn size_table(&self) -> Vec<String> {
        let Some(first) = self.sizes.first() else {
            return Vec::new();
        };
        let row = |name: &str, value: &dyn Fn(&SizeResult) -> Option<String>| -> Row {
            let cells = self.sizes.iter().map(|s| value(s).unwrap_or_default());
            (format!("  {name}"), cells.collect())
        };
        let measured = first.measurements.iter().enumerate();
        let measured = measured.map(|(i, m)| {
            row(&m.name, &|s| {
                s.measurements.get(i).map(|m| m.value.to_string())
            })
        });
        let solved = first.unknowns.iter().enumerate();
        let solved =
            solved.map(|(i, u)| row(&u.name, &|s| s.unknowns.get(i).map(|u| u.value.to_string())));
        let required = first.requirements.iter().enumerate().map(|(i, r)| {
            row(&r.requirement.name, &|s| {
                let result = s.requirements.get(i)?;
                let note = if result.met { "" } else { " (missed)" };
                Some(format!("{}{note}", result.requirement.actual))
            })
        });
        // What is the same in every size and met, such as an angle, says nothing here.
        let differs =
            |(_, cells): &Row| cells.iter().any(|c| *c != cells[0] || c.contains("missed"));
        let names = self.sizes.iter().map(|s| {
            let base = if s.is_base { " (base)" } else { "" };
            format!("{}{base}", s.name)
        });
        let mut rows: Vec<Row> = vec![("Sizes:".to_owned(), names.collect())];
        rows.extend(measured);
        for (title, part) in [
            ("Solved:", solved.collect::<Vec<Row>>()),
            ("Finished:", required.filter(differs).collect()),
        ] {
            if !part.is_empty() {
                rows.push((title.to_owned(), Vec::new()));
                rows.extend(part);
            }
        }
        let width = |cells: &mut dyn Iterator<Item = &String>| {
            cells.map(|c| c.chars().count()).max().unwrap_or(0)
        };
        let first = width(&mut rows.iter().map(|r| &r.0));
        let columns: Vec<usize> = (0..self.sizes.len())
            .map(|i| width(&mut rows.iter().filter_map(|r| r.1.get(i))))
            .collect();
        let line = |(name, cells): &Row| {
            let cells = cells.iter().zip(&columns);
            let cells: Vec<String> = cells.map(|(c, w)| format!("{c:>w$}")).collect();
            format!("{name:<first$}  {}", cells.join("  "))
                .trim_end()
                .to_owned()
        };
        rows.iter().map(line).collect()
    }
}
