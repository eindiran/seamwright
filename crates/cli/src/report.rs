//! What a check found, as text or as JSON.

use std::collections::BTreeMap;
use std::fmt::{self, Display};

use seamwright_core::{
    Diagnostic, Instruction, Requirement, Severity, Unknown, cut_list, instructions,
};
use serde::Serialize;

use crate::project::{Project, Version, title};

#[derive(Serialize)]
pub struct Report {
    pub ok: bool,
    /// One for each size.
    designs: Vec<Checked>,
}

/// The lists stay empty when the file fails, and what to do as long as there are errors.
#[derive(Default, Serialize)]
struct Checked {
    name: String,
    size: Option<String>,
    /// What the design file printed.
    printed: Vec<String>,
    findings: Vec<Diagnostic>,
    requirements: Vec<Condition>,
    /// The values that the solver found.
    unknowns: Vec<Value>,
    assumptions: Vec<String>,
    cut: Vec<String>,
    steps: Vec<Told>,
}

/// An instruction, with the number of its step or steps.
#[derive(Serialize)]
struct Told {
    number: String,
    text: String,
}

#[derive(Serialize)]
struct Condition {
    name: String,
    actual: String,
    target: String,
    met: bool,
}

#[derive(Serialize)]
struct Value {
    name: String,
    value: String,
}

impl Report {
    pub fn new(project: &Project) -> Self {
        Self {
            ok: project.is_ok(),
            designs: project.versions.iter().map(Checked::new).collect(),
        }
    }
}

impl Checked {
    fn new(version: &Version) -> Self {
        let checked = Self {
            size: version.size.clone(),
            printed: version.printed.clone(),
            findings: version.findings.clone(),
            ..Self::default()
        };
        let Some(design) = &version.design else {
            return checked;
        };
        let condition = |r: &Requirement| Condition {
            name: r.name.clone(),
            actual: r.actual.to_string(),
            target: r.target.to_string(),
            met: r.is_met(),
        };
        let unknown = |u: &Unknown| Value {
            name: u.name.clone(),
            value: u.value.to_string(),
        };
        // The words rely on what the checks looked at.
        let (cut, steps) = if version.is_ok() {
            let told = |one: Instruction| Told {
                number: one.number(),
                text: one.text,
            };
            let steps = instructions(design).into_iter().map(told);
            (cut_list(design), steps.collect())
        } else {
            (Vec::new(), Vec::new())
        };
        Self {
            name: title(design),
            requirements: design.requirements.iter().map(condition).collect(),
            unknowns: design.unknowns.iter().map(unknown).collect(),
            assumptions: design.assumptions.clone(),
            cut,
            steps,
            ..checked
        }
    }

    fn count(&self, severity: Severity) -> usize {
        let of_it = self.findings.iter().filter(|d| d.severity == severity);
        of_it.count()
    }

    fn write_list<'a>(
        &self,
        f: &mut fmt::Formatter,
        name: &str,
        items: impl Iterator<Item = (String, &'a String)>,
    ) -> fmt::Result {
        let mut items = items.peekable();
        if items.peek().is_none() {
            return Ok(());
        }
        writeln!(f, "{name}{}:", in_sizes(self.size.as_slice()))?;
        items.try_for_each(|(number, item)| writeln!(f, "  {number}. {item}"))
    }

    fn write_verdict(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let name = &self.name;
        for unknown in &self.unknowns {
            writeln!(f, "{name}: {} = {}", unknown.name, unknown.value)?;
        }
        let (errors, warnings) = (self.count(Severity::Error), self.count(Severity::Warning));
        let met = self.requirements.iter().filter(|r| r.met).count();
        let all = self.requirements.len();
        writeln!(
            f,
            "{name}: {errors} errors, {warnings} warnings, {met} of {all} requirements met"
        )
    }
}

fn in_sizes(sizes: &[String]) -> String {
    match sizes {
        [] => String::new(),
        sizes => format!(" (size {})", sizes.join(", ")),
    }
}

fn kind(found: &Diagnostic) -> String {
    let severity = match found.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Note => "note",
    };
    format!("{severity}[{}]", found.code)
}

struct Finding<'a>(&'a Diagnostic, &'a str);

impl Display for Finding<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Self(found, sizes) = self;
        write!(f, "{}", kind(found))?;
        if let Some(at) = &found.source {
            write!(f, " {}:{}:{}", at.file, at.line, at.column)?;
        }
        write!(f, ": {}{sizes}", found.message)?;
        found
            .help
            .iter()
            .try_for_each(|help| write!(f, "\n  help: {help}"))
    }
}

/// One mistake shows in several sizes, with other numbers.
fn is_same(one: &Diagnostic, other: &Diagnostic) -> bool {
    let words = |text: &str| text.replace(|c: char| c.is_ascii_digit() || c == '.', "");
    one.code == other.code
        && one.source == other.source
        && words(&one.message) == words(&other.message)
}

/// The findings first, then for a design without errors what to cut and how to sew it, and a verdict.
impl Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        /// Of one kind. One slip in a loop is found at every piece.
        const MOST: usize = 10;
        // Each finding, with the sizes that have it.
        let mut told: Vec<(&Diagnostic, Vec<String>)> = Vec::new();
        for design in &self.designs {
            for line in &design.printed {
                let size = in_sizes(design.size.as_slice());
                writeln!(f, "printed{size}: {line}")?;
            }
            let before = told.len();
            let mut is_taken = vec![false; before];
            for found in &design.findings {
                // Two findings of one size are never the same one.
                let same = (0..before).find(|i| !is_taken[*i] && is_same(told[*i].0, found));
                match same {
                    Some(i) => {
                        is_taken[i] = true;
                        told[i].1.extend(design.size.clone());
                    }
                    None => told.push((found, design.size.iter().cloned().collect())),
                }
            }
        }
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for (found, sizes) in &told {
            let count = counts.entry(kind(found)).or_default();
            *count += 1;
            if *count <= MOST {
                writeln!(f, "{}", Finding(found, &in_sizes(sizes)))?;
            }
        }
        for (kind, count) in counts.iter().filter(|(_, count)| **count > MOST) {
            writeln!(f, "{kind}: and {} more like these", count - MOST)?;
        }
        if let Some(design) = self.designs.first().filter(|_| self.ok) {
            let numbered = |items: &'_ [String]| -> Vec<String> {
                (1..=items.len()).map(|i| i.to_string()).collect()
            };
            for (name, items) in [("Assumed", &design.assumptions), ("Cut", &design.cut)] {
                design.write_list(f, name, numbered(items).into_iter().zip(items))?;
            }
            let steps = design.steps.iter().map(|s| (s.number.clone(), &s.text));
            design.write_list(f, "Sew", steps)?;
        }
        // One without a name failed, and has no more to tell.
        let mut named = self.designs.iter().filter(|d| !d.name.is_empty());
        named.try_for_each(|design| design.write_verdict(f))
    }
}
