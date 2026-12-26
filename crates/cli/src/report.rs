//! What a check found, for a person or as JSON.

use std::fmt;

use seamwright_kernel::{CutPattern, check, cut_patterns};
use seamwright_model::{
    Design, Diagnostic, Origin, Requirement, SCHEMA, Severity, Sourced, Unknown,
};
use serde::Serialize;

use crate::describe::instructions;
use crate::lists::{cutting_list, fabric_list, shopping_list};

#[derive(Debug, Serialize)]
pub struct Report {
    pub schema: u32,
    pub design: String,
    /// False when there is an error. Warnings do not stop an export.
    pub ok: bool,
    pub diagnostics: Vec<Diagnostic>,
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

impl Report {
    /// Checks a design. The patterns are empty when names or outlines are broken.
    #[must_use]
    pub fn new(design: &Design) -> (Self, Vec<CutPattern>) {
        let diagnostics = check(design);
        let drawable = design.structure_errors().is_empty();
        let patterns = if drawable {
            cut_patterns(design)
        } else {
            Vec::new()
        };
        let results = |list: &[Requirement]| {
            let result = |r: &Requirement| RequirementResult {
                met: r.is_met(),
                requirement: r.clone(),
            };
            list.iter().map(result).collect()
        };
        let report = Self {
            schema: SCHEMA,
            design: design.name.clone(),
            ok: !diagnostics.iter().any(|d| d.severity == Severity::Error),
            requirements: results(&design.requirements),
            preferences: results(&design.preferences),
            unknowns: design.unknowns.clone(),
            assumptions: assumptions(design),
            cutting_list: cutting_list(&patterns),
            fabric_list: fabric_list(design, &patterns),
            shopping_list: if drawable {
                shopping_list(design)
            } else {
                Vec::new()
            },
            instructions: if drawable {
                instructions(design)
            } else {
                Vec::new()
            },
            diagnostics,
        };
        (report, patterns)
    }

    /// The report for a design file that did not run.
    #[must_use]
    pub fn failed(design: &str, diagnostic: Diagnostic) -> Self {
        Self {
            schema: SCHEMA,
            design: design.to_owned(),
            ok: false,
            diagnostics: vec![diagnostic],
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
            writeln!(f, ": {}", d.message)?;
            if let Some(help) = &d.help {
                writeln!(f, "  help: {help}")?;
            }
        }
        let solved = self
            .unknowns
            .iter()
            .map(|u| format!("{} is {}", u.name, u.value))
            .collect();
        let missed = self.preferences.iter().filter(|p| !p.met).map(|p| {
            let r = &p.requirement;
            format!("{} is {}, and {} was preferred", r.name, r.actual, r.target)
        });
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
        let met = self.requirements.iter().filter(|r| r.met).count();
        let state = if self.ok { "ok" } else { "has errors" };
        write!(
            f,
            "{}: {state}, {met} of {} requirements met",
            self.design,
            self.requirements.len()
        )
    }
}
