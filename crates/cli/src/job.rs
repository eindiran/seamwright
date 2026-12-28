//! What the command and the MCP server both do with a design file.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Context, bail, ensure};
use clap::ValueEnum;
use rmcp::schemars::JsonSchema;
use seamwright_lang::{Evaluated, evaluate_fully, evaluate_sizes};
use seamwright_model::{Design, Machine};
use serde::Deserialize;

use crate::film::{FINISHED, MOVIE, VIEWS};
use crate::outlines::Outlines;
use crate::{
    Doubt, Film, Look, Nest, Paper, Report, SizeRange, Sized, load_machine, pdf, picture, png,
    sheet, svg,
};

/// What a design file prints is for its author to read, so a long text is cut to this.
const MOST_LINES: usize = 50;
const MOST_CHARACTERS: usize = 500;

/// Only so many checks are remembered.
const REMEMBERED: usize = 4;

/// Which sizes of a design to look at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sizes {
    All,
    /// A design without sizes has none of these.
    These(Vec<String>),
    /// One size, or the base size. A design without sizes is taken as it is.
    One(Option<String>),
}

impl From<Vec<String>> for Sizes {
    /// No size stands for all of them.
    fn from(names: Vec<String>) -> Self {
        if names.is_empty() {
            Self::All
        } else {
            Self::These(names)
        }
    }
}

/// A design file, and how to look at it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub file: PathBuf,
    pub sizes: Sizes,
    /// The name of a built-in sewing machine, or a file.
    pub machine: String,
}

/// A design that ran, or the reason why it did not.
pub struct Checked {
    /// The design file and the block files that it loaded, with their contents.
    files: Vec<(PathBuf, String)>,
    pub report: Report,
    printed: Vec<String>,
    /// `None` when no size ran.
    range: Option<SizeRange>,
    machine: Machine,
    /// The sizes that were asked for.
    has_some_sizes: bool,
}

/// What was made, and what the author should hear about it.
#[derive(Debug)]
pub struct Made<T> {
    pub result: T,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, ValueEnum, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(crate = "rmcp::schemars")]
pub enum PaperSize {
    #[default]
    A4,
    Letter,
}

impl PaperSize {
    /// The paper, and how a file name says it.
    pub(crate) fn named(self) -> (Paper, &'static str) {
        match self {
            Self::A4 => (Paper::A4, "a4"),
            Self::Letter => (Paper::Letter, "letter"),
        }
    }
}

impl Job {
    /// Runs the design file in the sizes that were asked for, and checks it.
    pub fn check(&self) -> anyhow::Result<Checked> {
        let machine = load_machine(&self.machine)?;
        let source = std::fs::read_to_string(&self.file)
            .with_context(|| format!("reading {}", self.file.display()))?;
        let name = self.file.display().to_string();
        let Evaluated {
            design,
            printed,
            loaded: mut files,
        } = evaluate_fully(&name, &source);
        files.push((self.file.clone(), source.clone()));
        let checked = |report, printed, range, machine| Checked {
            files,
            report,
            printed,
            range,
            machine,
            has_some_sizes: matches!(self.sizes, Sizes::These(_)),
        };
        let base = match design {
            Ok(base) => base,
            Err(diagnostic) => {
                let report = Report::failed(&name, diagnostic);
                return Ok(checked(report, printed, None, machine));
            }
        };
        let Some(table) = base.sizes.clone() else {
            if let Sizes::These(sizes) = &self.sizes {
                bail!(
                    "there is no size \"{}\": the design has no sizes()",
                    sizes.join(", ")
                );
            }
            let range = SizeRange {
                sizes: vec![Sized::new(base)],
            };
            let report = Report::new(&range, Vec::new(), &machine);
            return Ok(checked(report, printed, Some(range), machine));
        };
        let place = |size: &String| {
            let known = table
                .names
                .iter()
                .position(|n| n.eq_ignore_ascii_case(size.trim()));
            known.with_context(|| {
                format!(
                    "there is no size \"{size}\". There are {}",
                    table.names.join(", ")
                )
            })
        };
        let wanted: Vec<usize> = match &self.sizes {
            Sizes::All => (0..table.names.len()).collect(),
            Sizes::These(sizes) => sizes.iter().map(place).collect::<anyhow::Result<_>>()?,
            Sizes::One(Some(size)) => vec![place(size)?],
            Sizes::One(None) => vec![table.base],
        };
        let mut runs = evaluate_sizes(&name, &source, &base, &wanted);
        if wanted.contains(&table.base) {
            runs.push((table.base, Ok(base)));
        }
        runs.sort_by_key(|(place, _)| *place);
        let (mut sizes, mut failed) = (Vec::new(), Vec::new());
        for (place, run) in runs {
            match run {
                Ok(design) => sizes.push(Sized::new(design)),
                Err(diagnostic) => failed.push((table.names[place].clone(), diagnostic)),
            }
        }
        if sizes.is_empty() {
            let (size, mut diagnostic) = failed.swap_remove(0);
            diagnostic.sizes = vec![size];
            let report = Report::failed(&name, diagnostic);
            return Ok(checked(report, printed, None, machine));
        }
        let range = SizeRange { sizes };
        let report = Report::new(&range, failed, &machine);
        Ok(checked(report, printed, Some(range), machine))
    }
}

/// The last checks. Drawing a design does not solve it again after a check of the same files.
#[derive(Default)]
pub struct Memory(Mutex<Vec<(Job, Arc<Checked>)>>);

impl Memory {
    /// Does what [`Job::check`] does, or returns what it returned when nothing has changed since.
    pub fn check(&self, job: &Job) -> anyhow::Result<Arc<Checked>> {
        let lock = || self.0.lock().expect("nothing fails while it is held");
        let known = lock().iter().find(|(j, _)| j == job).map(|k| k.1.clone());
        if let Some(known) = known
            && known.is_current(&job.machine)
        {
            return Ok(known);
        }
        let checked = Arc::new(job.check()?);
        let mut kept = lock();
        kept.retain(|(j, _)| j != job);
        // Without a design, a file that could not be loaded may be there the next time.
        if checked.range.is_some() {
            kept.push((job.clone(), Arc::clone(&checked)));
        }
        let extra = kept.len().saturating_sub(REMEMBERED);
        kept.drain(..extra);
        Ok(checked)
    }
}

impl Checked {
    /// Whether another check would read the same files and the same machine.
    fn is_current(&self, machine: &str) -> bool {
        let is_same = |(file, text): &(PathBuf, String)| {
            std::fs::read_to_string(file).is_ok_and(|now| now == *text)
        };
        self.files.iter().all(is_same)
            && load_machine(machine).is_ok_and(|machine| machine == self.machine)
    }

    /// What the design file printed, and how much was left out of a long text.
    #[must_use]
    pub fn printed(&self) -> Vec<String> {
        let shown = |line: &String| {
            let count = line.chars().count();
            if count <= MOST_CHARACTERS {
                return line.clone();
            }
            let start: String = line.chars().take(MOST_CHARACTERS).collect();
            format!("{start}... and {} more characters", count - MOST_CHARACTERS)
        };
        let mut out: Vec<String> = self.printed.iter().take(MOST_LINES).map(shown).collect();
        if let Some(more @ 1..) = self.printed.len().checked_sub(MOST_LINES) {
            out.push(format!("... and {more} more lines"));
        }
        out
    }

    /// Draws the patterns as a PNG, also when the design has errors. `None` when an error keeps the
    /// pieces from being drawn.
    pub fn render(&self, style: &str, pixels: u16) -> anyhow::Result<Option<Made<Vec<u8>>>> {
        let is_drawable = |r: &&SizeRange| r.sizes.iter().all(|s| !s.patterns.is_empty());
        let Some(range) = self.range.as_ref().filter(is_drawable) else {
            return Ok(None);
        };
        let nests = range.nests()?;
        let (look, notes) = load_look(style, &nests, &[&range.base().design])?;
        let drawing = picture(&range.title(), &nests, &look, pixels);
        let result = png(&drawing, &look, pixels)?;
        Ok(Some(Made { result, notes }))
    }

    /// Writes the patterns as SVG, PDF, and JSON, and returns the files. `None` when the design has
    /// errors.
    pub fn export(
        &self,
        style: &str,
        paper: PaperSize,
        output: &Path,
    ) -> anyhow::Result<Option<Made<Vec<PathBuf>>>> {
        let Some(range) = self.right() else {
            return Ok(None);
        };
        let nests = range.nests()?;
        let (look, notes) = load_look(style, &nests, &[&range.base().design])?;
        std::fs::create_dir_all(output).with_context(|| format!("making {}", output.display()))?;
        let mut stem = file_stem(&range.base().design.name);
        if self.has_some_sizes {
            stem = format!("{stem}-{}", file_stem(&range.names().join("-")));
        }
        let (paper, size) = paper.named();
        let drawing = output.join(format!("{stem}.svg"));
        let print = output.join(format!("{stem}-{size}.pdf"));
        write(
            &drawing,
            svg(&sheet(&range.title(), &nests, &look), &look).as_bytes(),
        )?;
        write(
            &print,
            &pdf(range, &nests, &look, paper, &self.report.handling)?,
        )?;
        let numbers = output.join(format!("{stem}.json"));
        write(&numbers, &serde_json::to_vec(&Outlines::new(range))?)?;
        let result = vec![drawing, print, numbers];
        Ok(Some(Made { result, notes }))
    }

    /// Writes a picture of each step, one of the finished work, and the film when it was asked for.
    /// `None` when the design has errors.
    pub fn shoot(&self, film: &Film, output: &Path) -> anyhow::Result<Option<Made<Vec<PathBuf>>>> {
        let Some(range) = self.right() else {
            return Ok(None);
        };
        let design = &range.base().design;
        ensure!(
            !design.steps.is_empty(),
            "there is nothing to show, because the design has no steps"
        );
        let mut doubts = film.shoot(design, &self.machine, output)?;
        let size = range.base().size.as_ref();
        let size = size.map(|(name, _)| format!("the pictures show size {name}"));
        // finished.png is the one that is looked at first.
        doubts.sort_by_key(|doubt| doubt.step);
        let note = |Doubt { step, reason }: &Doubt| match step {
            0 => format!("{FINISHED} may be wrong: {reason}"),
            _ => format!("the picture of step {step} may be wrong: {reason}"),
        };
        let pictures = (1..=design.steps.len()).map(|step| format!("{step:02}.png"));
        let views = VIEWS.into_iter().filter(|name| output.join(name).is_file());
        let movie = film.has_film.then_some(MOVIE);
        let others = std::iter::once(FINISHED).chain(views).chain(movie);
        let names = pictures.chain(others.map(str::to_owned));
        Ok(Some(Made {
            result: names.map(|name| output.join(name)).collect(),
            notes: size.into_iter().chain(doubts.iter().map(note)).collect(),
        }))
    }

    /// The sizes of a design without errors.
    pub(crate) fn right(&self) -> Option<&SizeRange> {
        self.range.as_ref().filter(|_| self.report.ok)
    }
}

/// A look, and what the author should know about it.
pub(crate) fn load_look(
    style: &str,
    nests: &[Nest],
    designs: &[&Design],
) -> anyhow::Result<(Look, Vec<String>)> {
    let mut look = Look::load(style)?;
    let unused = look
        .unused_materials(nests)
        .into_iter()
        .map(|name| format!("the style has a color for \"{name}\", but no piece is cut from it"));
    let notes = unused.chain(look.missing_fonts()).collect();
    let fabrics = designs.iter().flat_map(|d| &d.materials);
    let colored = fabrics.filter_map(|(name, m)| Some((name.as_str(), m.color?)));
    look.style.take_fabrics(colored);
    Ok((look, notes))
}

/// A design's name as a file name: letters and digits, with single dashes between them.
fn file_stem(name: &str) -> String {
    let words = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty());
    let stem = words
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join("-");
    if stem.is_empty() {
        "design".to_owned()
    } else {
        stem
    }
}

/// Writes a file, and makes its folder when it does not exist.
pub fn write(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    if let Some(folder) = path.parent().filter(|f| !f.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder).with_context(|| format!("making {}", folder.display()))?;
    }
    std::fs::write(path, bytes).with_context(|| format!("writing {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block file is read by the design, and its content is no part of the design file.
    #[test]
    fn a_check_is_remembered_until_a_file_changes() {
        let folder = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| std::fs::write(folder.path().join(name), text);
        let design = |width: u8| {
            format!(
                r#"load("parts.star", "WIDTH")
f = material("f", construction = "woven", usable_width = 1 * m, origin = assumed_from("a test"))
p = piece("p", panel("p", fabric = f, points = {{"a": (0 * cm, 0 * cm), "b": ({width} * cm, 0 * cm), "c": (0 * cm, WIDTH)}},
    edges = {{"ab": line("a", "b"), "bc": line("b", "c"), "ca": line("c", "a")}}))
"#
            )
        };
        write("parts.star", "WIDTH = 3 * cm").unwrap();
        write("a.star", &design(5)).unwrap();
        let memory = Memory::default();
        let job = |sizes: &[&str]| Job {
            file: folder.path().join("a.star"),
            sizes: Sizes::from(sizes.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>()),
            machine: "home".to_owned(),
        };
        let check = || memory.check(&job(&[])).unwrap();
        let first = check();
        assert!(first.range.is_some(), "{}", crate::Brief(&first.report));
        assert!(Arc::ptr_eq(&first, &check()));
        assert!(memory.check(&job(&["M"])).is_err(), "it has no sizes");

        write("parts.star", "WIDTH = 4 * cm").unwrap();
        let second = check();
        assert_ne!(first.report.cutting_list, second.report.cutting_list);
        write("a.star", &design(6)).unwrap();
        let third = check();
        assert_ne!(second.report.cutting_list, third.report.cutting_list);
        std::fs::remove_file(folder.path().join("parts.star")).unwrap();
        assert!(!check().report.ok, "a file that is gone is noticed");
    }
}
