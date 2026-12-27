//! What a check found. As JSON it is whole, and `answer.rs` writes it as text.

use seamwright_kernel::{check, check_sizes, obstacles};
use seamwright_model::{
    Code, Design, Diagnostic, Ease, Kind, Machine, Obstacle, Origin, Quantity, Requirement, SCHEMA,
    Severity, Sourced, Unknown,
};
use serde::Serialize;

use crate::cover::slashes;
use crate::describe::instructions;
use crate::lists::{cutting_list, fabric_list};
use crate::merge::words;
use crate::range::{SizeRange, Sized};
use crate::repeat::{Repeat, repeats};
use crate::shopping::shopping_list;

#[derive(Debug, Serialize)]
pub struct Report {
    pub schema: u32,
    pub design: String,
    /// False when there is an error. Warnings do not stop an export.
    /// How many of the finished product are made.
    pub make: usize,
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
    /// How to sew one of what is made. The lists before are for all of them.
    pub instructions: Vec<String>,
    /// The instructions that say again what others have said.
    #[serde(skip)]
    pub(crate) repeats: Vec<Repeat>,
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
            make: base.design.make,
            ok: !has_error(&diagnostics),
            sizes,
            requirements: results(&base.design.requirements),
            preferences: results(&base.design.preferences),
            unknowns: base.design.unknowns.clone(),
            assumptions: range.list(|s| assumptions(&s.design)),
            cutting_list: range.list(|s| cutting_list(&s.patterns)),
            fabric_list: range.list(|s| fabric_list(&[(&s.design, &s.patterns)])),
            shopping_list: drawn(&|s| shopping_list(&[&s.design])),
            instructions: drawn(&|s| instructions(&s.design)),
            repeats: repeats(range),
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
            make: 1,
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
            repeats: Vec::new(),
        }
    }
}
