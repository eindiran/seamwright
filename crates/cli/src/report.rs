//! What a check found, for a person or as JSON.

use std::fmt;

use seamwright_kernel::{check, check_sizes, obstacles};
use seamwright_model::{
    Code, Design, Diagnostic, Ease, Kind, Machine, Obstacle, Origin, Quantity, Requirement, SCHEMA,
    Severity, Sourced, Unknown,
};
use serde::Serialize;

use crate::cover::slashes;
use crate::describe::instructions;
use crate::lists::{cutting_list, fabric_list, shopping_list};
use crate::merge::words;
use crate::range::{SizeRange, Sized};

#[derive(Debug, Serialize)]
pub struct Report {
    pub schema: u32,
    pub design: String,
    /// False when there is an error. Warnings do not stop an export.
    pub ok: bool,
    pub diagnostics: Vec<Diagnostic>,
    /// The results of each size, from small to large. Empty for a design without sizes.
    ///
    /// The lists below are for all of them. Numbers that differ are written like "80 / 84 / 88".
    pub sizes: Vec<SizeResult>,
    /// The results of the base size, like the preferences and unknowns.
    pub requirements: Vec<RequirementResult>,
    pub preferences: Vec<RequirementResult>,
    /// The values that the solver chose. They are its best attempt when the design has an
    /// `unsolved` error.
    pub unknowns: Vec<Unknown>,
    /// Numbers that nobody confirmed. An agent puts these to the user.
    pub assumptions: Vec<String>,
    pub cutting_list: Vec<String>,
    /// How much of each fabric to buy.
    pub fabric_list: Vec<String>,
    /// What to buy besides the fabric.
    pub shopping_list: Vec<String>,
    pub instructions: Vec<String>,
    /// The steps that are difficult or impossible to sew on the machine, and why.
    pub handling: Vec<Handling>,
    /// The machine that the handling is for.
    pub machine: String,
    /// What the slashes in the lists stand for, when there are several sizes.
    #[serde(skip)]
    pub slashes: Option<String>,
}

/// What one size measures, and how it came out.
#[derive(Debug, Serialize)]
pub struct SizeResult {
    pub name: String,
    pub is_base: bool,
    pub ok: bool,
    pub measurements: Vec<Measurement>,
    pub requirements: Vec<RequirementResult>,
    pub preferences: Vec<RequirementResult>,
    pub unknowns: Vec<Unknown>,
}

/// A step that is not natural to sew.
#[derive(Debug, Serialize)]
pub struct Handling {
    /// Its number in the instructions, which count from 1.
    pub step: usize,
    pub ease: Ease,
    pub reason: String,
    /// Another way to do it, when there is a better one.
    pub instead: Option<String>,
    /// The sizes that have it. Empty when all have it, and for a design in one size.
    pub sizes: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Measurement {
    pub name: String,
    pub value: Quantity,
}

#[derive(Debug, Serialize)]
pub struct RequirementResult {
    #[serde(flatten)]
    pub requirement: Requirement,
    pub met: bool,
}

/// Every input and material property that the author chose, with the reason.
pub(crate) fn assumptions(design: &Design) -> Vec<String> {
    let mut out = Vec::new();
    for (name, input) in &design.inputs {
        if let Origin::Assumed { reason } = &input.origin {
            out.push(format!("{name} is {}: {reason}", input.value));
        }
    }
    for (name, material) in &design.materials {
        fn reason<T>(property: Option<&Sourced<T>>) -> Option<&str> {
            match &property?.origin {
                Origin::Assumed { reason } => Some(reason),
                _ => None,
            }
        }
        let properties = [
            ("weight", reason(material.mass_g_per_m2.as_ref())),
            ("thickness", reason(material.thickness_mm.as_ref())),
            ("width", reason(material.usable_width_mm.as_ref())),
            ("shrinkage", reason(material.shrinkage.as_ref())),
            ("stretch", reason(material.stretch.as_ref())),
        ];
        let mut by_reason: Vec<(&str, Vec<&str>)> = Vec::new();
        for (property, reason) in properties {
            let Some(reason) = reason else { continue };
            match by_reason.iter_mut().find(|(r, _)| *r == reason) {
                Some((_, list)) => list.push(property),
                None => by_reason.push((reason, vec![property])),
            }
        }
        for (reason, list) in by_reason {
            out.push(format!("{name} ({}): {reason}", list.join(", ")));
        }
    }
    out
}

fn results(list: &[Requirement]) -> Vec<RequirementResult> {
    let result = |r: &Requirement| RequirementResult {
        met: r.is_met(),
        requirement: r.clone(),
    };
    list.iter().map(result).collect()
}

/// What is not natural to sew in any of the sizes. The same reason in several sizes is told once, with
/// the numbers of the size where it is worst.
fn handling(range: &SizeRange, machine: &Machine) -> Vec<Handling> {
    let mut out: Vec<Handling> = Vec::new();
    let names = range.names();
    let sizes = range.sizes.iter().zip(&names);
    for (sized, name) in sizes.filter(|(s, _)| s.design.structure_errors().is_empty()) {
        for one in obstacles(&sized.design, machine) {
            let Obstacle {
                step,
                ease,
                reason,
                instead,
            } = one;
            let step = step + 1;
            let is_same = |known: &&mut Handling| {
                known.step == step && words(&known.reason) == words(&reason)
            };
            if let Some(known) = out.iter_mut().find(is_same) {
                known.sizes.push((*name).to_owned());
                if known.ease < ease {
                    (known.ease, known.reason, known.instead) = (ease, reason, instead);
                }
            } else {
                out.push(Handling {
                    step,
                    ease,
                    reason,
                    instead,
                    sizes: vec![(*name).to_owned()],
                });
            }
        }
    }
    for known in out.iter_mut().filter(|h| h.sizes.len() == names.len()) {
        known.sizes.clear();
    }
    out.sort_by_key(|h| h.step);
    out
}

/// A step that cannot be sewn as it is described is a finding like any other.
fn cannot_sew(range: &SizeRange, all: &[Handling]) -> Vec<Diagnostic> {
    let impossible = all.iter().filter(|h| h.ease == Ease::Impossible);
    let finding = |h: &Handling| {
        let message = format!("step {} cannot be sewn like this: {}", h.step, h.reason);
        let place = (h.step - 1).to_string();
        let mut one = Diagnostic::warning(Code::CannotSew, message)
            .at(range.base().design.source(Kind::Step, &place));
        one.help.clone_from(&h.instead);
        one.sizes.clone_from(&h.sizes);
        one
    };
    impossible.map(finding).collect()
}

fn has_error(found: &[Diagnostic]) -> bool {
    found.iter().any(|d| d.severity == Severity::Error)
}

/// The findings of every size as one list. The same finding in several sizes is told once, with the
/// numbers of the first of them, or of the base size when all have it.
fn joined(found: Vec<(&str, Vec<Diagnostic>)>, base: &str) -> Vec<Diagnostic> {
    let count = found.len();
    let mut out: Vec<(String, Vec<Diagnostic>)> = Vec::new();
    for (size, list) in found {
        for mut one in list {
            one.sizes = vec![size.to_owned()];
            let key = format!("{:?} {:?} {}", one.code, one.source, words(&one.message));
            let is_new = |group: &&mut (String, Vec<Diagnostic>)| {
                group.0 == key && group.1.iter().all(|d| d.sizes != one.sizes)
            };
            match out.iter_mut().find(is_new) {
                Some((_, same)) => same.push(one),
                None => out.push((key, vec![one])),
            }
        }
    }
    let one = |(_, same): (String, Vec<Diagnostic>)| {
        let sizes: Vec<String> = same.iter().flat_map(|d| d.sizes.clone()).collect();
        let is_everywhere = sizes.len() == count;
        let of_base = same.iter().position(|d| d.sizes == [base]);
        let shown = of_base.filter(|_| is_everywhere).unwrap_or(0);
        let mut one = same.into_iter().nth(shown).expect("a group has a finding");
        one.sizes = if is_everywhere { Vec::new() } else { sizes };
        one
    };
    out.into_iter().map(one).collect()
}

impl Report {
    /// Checks a design in its sizes. `failed` has the sizes that did not run.
    #[must_use]
    pub fn new(range: &SizeRange, failed: Vec<(String, Diagnostic)>, machine: &Machine) -> Self {
        let base = range.base();
        let is_sized = base.size.is_some();
        let found: Vec<Vec<Diagnostic>> = range.sizes.iter().map(|s| check(&s.design)).collect();
        let size_result = |(sized, found): (&Sized, &Vec<Diagnostic>)| {
            let table = sized.design.sizes.as_ref()?;
            let measurement = |column: &seamwright_model::SizeColumn| Measurement {
                name: column.name.clone(),
                value: column.values[table.current],
            };
            Some(SizeResult {
                name: table.names[table.current].clone(),
                is_base: table.current == table.base,
                ok: !has_error(found),
                measurements: table.columns.iter().map(measurement).collect(),
                requirements: results(&sized.design.requirements),
                preferences: results(&sized.design.preferences),
                unknowns: sized.design.unknowns.clone(),
            })
        };
        let sizes = range
            .sizes
            .iter()
            .zip(&found)
            .filter_map(size_result)
            .collect();
        let mut diagnostics = if is_sized {
            let named = range.names().into_iter().zip(found).collect();
            joined(named, base.size.as_ref().map_or("", |(name, _)| name))
        } else {
            found.into_iter().flatten().collect()
        };
        let designs: Vec<Option<&Design>> = range.sizes.iter().map(|s| Some(&s.design)).collect();
        let across = check_sizes(&designs);
        // What is wrong with the table comes first, because the rest can follow from it.
        let (table, across): (Vec<_>, Vec<_>) =
            across.into_iter().partition(|d| d.code == Code::SizeTable);
        diagnostics.splice(0..0, table);
        diagnostics.extend(across);
        diagnostics.extend(failed.into_iter().map(|(size, mut diagnostic)| {
            diagnostic.sizes = vec![size];
            diagnostic
        }));
        let handling = handling(range, machine);
        diagnostics.extend(cannot_sew(range, &handling));
        diagnostics.sort_by_key(|d| d.severity == Severity::Warning);
        let drawn = |of: &dyn Fn(&Sized) -> Vec<String>| {
            range.list(|s| {
                if s.design.structure_errors().is_empty() {
                    of(s)
                } else {
                    Vec::new()
                }
            })
        };
        Self {
            schema: SCHEMA,
            design: base.design.name.clone(),
            ok: !has_error(&diagnostics),
            sizes,
            requirements: results(&base.design.requirements),
            preferences: results(&base.design.preferences),
            unknowns: base.design.unknowns.clone(),
            assumptions: range.list(|s| assumptions(&s.design)),
            cutting_list: range.list(|s| cutting_list(&s.patterns)),
            fabric_list: range.list(|s| fabric_list(&s.design, &s.patterns)),
            shopping_list: drawn(&|s| shopping_list(&s.design)),
            instructions: drawn(&|s| instructions(&s.design)),
            handling,
            machine: machine.name.clone(),
            slashes: (range.sizes.len() > 1).then(|| slashes(range)),
            diagnostics,
        }
    }

    /// The report for a design file that did not run.
    #[must_use]
    pub fn failed(design: &str, diagnostic: Diagnostic) -> Self {
        Self {
            schema: SCHEMA,
            design: design.to_owned(),
            ok: false,
            diagnostics: vec![diagnostic],
            sizes: Vec::new(),
            handling: Vec::new(),
            machine: String::new(),
            slashes: None,
            requirements: Vec::new(),
            preferences: Vec::new(),
            unknowns: Vec::new(),
            assumptions: Vec::new(),
            cutting_list: Vec::new(),
            fabric_list: Vec::new(),
            shopping_list: Vec::new(),
            instructions: Vec::new(),
        }
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_findings(f)?;
        for line in self.size_table() {
            writeln!(f, "{line}")?;
        }
        // The table has them for every size.
        let unknowns = self.unknowns.iter().filter(|_| self.sizes.is_empty());
        let solved = unknowns
            .map(|u| format!("{} is {}", u.name, u.value))
            .collect();
        let missed = self.preferences.iter().filter(|p| !p.met).map(|p| {
            let r = &p.requirement;
            format!("{} is {}, and {} was preferred", r.name, r.actual, r.target)
        });
        if let Some(slashes) = &self.slashes {
            writeln!(f, "{slashes}.")?;
        }
        for (title, lines) in [
            ("Solved, or the best attempt:", &solved),
            (
                "Not as preferred, because of a requirement, a limit, or another preference:",
                &missed.collect(),
            ),
            ("Assumed, so ask the user:", &self.assumptions),
            ("Fabric:", &self.fabric_list),
            ("Buy, besides the fabric:", &self.shopping_list),
            ("Cut:", &self.cutting_list),
            ("Sew:", &self.instructions),
        ] {
            if !lines.is_empty() {
                writeln!(f, "{title}")?;
                for (i, line) in lines.iter().enumerate() {
                    writeln!(f, "  {}. {line}", i + 1)?;
                }
            }
        }
        // The impossible ones are told with the findings.
        let difficult = |h: &&Handling| h.ease == Ease::Difficult;
        if self.handling.iter().any(|h| difficult(&h)) {
            writeln!(f, "Difficult to sew on the {} machine:", self.machine)?;
        }
        for one in self.handling.iter().filter(difficult) {
            let sizes = match &one.sizes[..] {
                [] => String::new(),
                some => format!(" (size {})", some.join(", ")),
            };
            writeln!(f, "  Step {}{sizes}: {}", one.step, one.reason)?;
            if let Some(instead) = &one.instead {
                writeln!(f, "    instead: {instead}")?;
            }
        }
        write!(f, "{}", self.conclusion())
    }
}

/// The findings and the conclusion of a report, without its lists.
pub struct Brief<'a>(pub &'a Report);

impl fmt::Display for Brief<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.write_findings(f)?;
        write!(f, "{}", self.0.conclusion())
    }
}

/// A row of the size table: its title, and a cell for each size.
type Row = (String, Vec<String>);

impl Report {
    fn write_findings(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for d in &self.diagnostics {
            let severity = match d.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
            };
            // The code's JSON form is the name that the guide lists.
            let code = serde_json::to_string(&d.code).map_err(|_| fmt::Error)?;
            write!(f, "{severity}[{}]", code.trim_matches('"'))?;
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
