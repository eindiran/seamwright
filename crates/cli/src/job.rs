//! What the command and the MCP server both do with a design file.

use std::path::{Path, PathBuf};

use anyhow::{Context, bail, ensure};
use clap::ValueEnum;
use rmcp::schemars::JsonSchema;
use seamwright_lang::{evaluate_and_print, evaluate_sizes};
use seamwright_model::{Design, Machine};
use serde::Deserialize;

use crate::film::{FINISHED, MOVIE};
use crate::{
    Doubt, Film, Look, Nest, Paper, Report, SizeRange, Sized, load_machine, pdf, picture, png,
    sheet, svg,
};

/// What a design file prints is for its author to read, so a long text is cut to this.
const MOST_LINES: usize = 50;
const MOST_CHARACTERS: usize = 500;

/// A design file, and how to look at it.
#[derive(Debug, Clone)]
pub struct Job {
    pub file: PathBuf,
    /// The sizes to use. All of them when it is empty.
    pub sizes: Vec<String>,
    /// The name of a built-in sewing machine, or a file.
    pub machine: String,
}

/// A design that ran, or the reason why it did not.
pub struct Checked {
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

impl Job {
    /// Runs the design file in the sizes that were asked for, and checks it.
    pub fn check(&self) -> anyhow::Result<Checked> {
        let machine = load_machine(&self.machine)?;
        let source = std::fs::read_to_string(&self.file)
            .with_context(|| format!("reading {}", self.file.display()))?;
        let name = self.file.display().to_string();
        let checked = |report, printed, range, machine| Checked {
            report,
            printed,
            range,
            machine,
            has_some_sizes: !self.sizes.is_empty(),
        };
        let (base, printed) = evaluate_and_print(&name, &source);
        let base = match base {
            Ok(base) => base,
            Err(diagnostic) => {
                let report = Report::failed(&name, diagnostic);
                return Ok(checked(report, printed, None, machine));
            }
        };
        let Some(table) = base.sizes.clone() else {
            if let Some(size) = self.sizes.first() {
                bail!("there is no size \"{size}\": the design has no sizes()");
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
        let wanted: Vec<usize> = if self.sizes.is_empty() {
            (0..table.names.len()).collect()
        } else {
            self.sizes
                .iter()
                .map(place)
                .collect::<anyhow::Result<_>>()?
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

impl Checked {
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
        let (look, notes) = load_look(style, &nests, &range.base().design)?;
        let drawing = picture(&range.title(), &nests, &look, pixels);
        let result = png(&drawing, &look, pixels)?;
        Ok(Some(Made { result, notes }))
    }

    /// Writes the patterns as SVG and PDF, and returns the files. `None` when the design has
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
        let (look, notes) = load_look(style, &nests, &range.base().design)?;
        std::fs::create_dir_all(output).with_context(|| format!("making {}", output.display()))?;
        let mut stem = file_stem(&range.base().design.name);
        if self.has_some_sizes {
            stem = format!("{stem}-{}", file_stem(&range.names().join("-")));
        }
        let (paper, size) = match paper {
            PaperSize::A4 => (Paper::A4, "a4"),
            PaperSize::Letter => (Paper::Letter, "letter"),
        };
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
        let result = vec![drawing, print];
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
        let doubts = film.shoot(design, &self.machine, output)?;
        let note = |Doubt { step, reason }: &Doubt| {
            format!("the picture of step {step} may be wrong: {reason}")
        };
        let pictures = (1..=design.steps.len()).map(|step| format!("{step:02}.png"));
        let others = [FINISHED, MOVIE].map(str::to_owned);
        let count = if film.has_film { 2 } else { 1 };
        let names = pictures.chain(others.into_iter().take(count));
        Ok(Some(Made {
            result: names.map(|name| output.join(name)).collect(),
            notes: doubts.iter().map(note).collect(),
        }))
    }

    /// The sizes of a design without errors.
    fn right(&self) -> Option<&SizeRange> {
        self.range.as_ref().filter(|_| self.report.ok)
    }
}

/// A look, and what the author should know about it.
fn load_look(style: &str, nests: &[Nest], design: &Design) -> anyhow::Result<(Look, Vec<String>)> {
    let mut look = Look::load(style)?;
    let unused = look
        .unused_materials(nests)
        .into_iter()
        .map(|name| format!("the style has a color for \"{name}\", but no piece is cut from it"));
    let notes = unused.chain(look.missing_fonts()).collect();
    let fabrics = design.materials.iter();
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

pub fn write(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    std::fs::write(path, bytes).with_context(|| format!("writing {}", path.display()))
}
