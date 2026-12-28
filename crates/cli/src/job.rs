//! What the command and the MCP server both do with a design file.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Context, bail, ensure};
use clap::ValueEnum;
use kurbo::Point;
use rmcp::schemars::JsonSchema;
use seamwright_kernel::cut_parts;
use seamwright_lang::{Evaluated, evaluate_fully, evaluate_sizes};
use seamwright_model::{Design, Machine};
use serde::Deserialize;

use crate::film::{BETWEEN, FINISHED, MOVIE, VIEWS};
use crate::outlines::Outlines;
use crate::{
    Doubt, Film, Look, Nest, Paper, Report, SizeRange, Sized, dxf, load_machine, pdf, picture, png,
    sheet, svg,
};

/// What a file says it was written by.
const PROGRAM: &str = concat!("seamwright;", env!("CARGO_PKG_VERSION"));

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
    /// Those of these that the design has, or its base size when none are named. A design without sizes
    /// is taken as it is.
    Known(Vec<String>),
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

/// Which DXF files an export writes besides the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(crate = "rmcp::schemars")]
pub enum DxfFiles {
    /// A file for each shape to cut, with nothing in it but its outline, for a cutting service, and
    /// parts.csv with the fabric and the count of each
    Parts,
    /// One file with all pieces and sizes in layers, for a garment CAD program. The layers follow ASTM
    /// D6673, and the file was not checked against that standard
    Garment,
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
            Sizes::Known(sizes) if sizes.is_empty() => vec![table.base],
            Sizes::Known(sizes) => {
                let known: Vec<usize> = sizes.iter().filter_map(|s| place(s).ok()).collect();
                if known.is_empty() {
                    place(&sizes[0])?;
                }
                known
            }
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
        dxf: Option<DxfFiles>,
        output: &Path,
    ) -> anyhow::Result<Option<Made<Vec<PathBuf>>>> {
        let Some(range) = self.right() else {
            return Ok(None);
        };
        let nests = range.nests()?;
        let (look, mut notes) = load_look(style, &nests, &[&range.base().design])?;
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
        let mut result = vec![drawing, print, numbers];
        match dxf {
            Some(DxfFiles::Parts) => {
                result.extend(write_parts(range, &output.join(format!("{stem}-parts")))?);
                notes.extend(shrinking(&range.base().design));
            }
            Some(DxfFiles::Garment) => {
                let file = output.join(format!("{stem}-garment.dxf"));
                write(&file, dxf::garment(range, PROGRAM).as_bytes())?;
                result.push(file);
            }
            None => {}
        }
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
        let size = range.base().size.as_ref();
        let size = size.map(|(name, _)| format!("the pictures show size {name}"));
        let waited = film.waited.get().as_secs();
        let waited = (waited > 3).then(|| {
            format!("waited {waited} s for another film, since only one is made at a time")
        });
        let pictures = (1..=design.steps.len()).flat_map(|step| {
            let between = format!("{step:02}{BETWEEN}.png");
            let between = output.join(&between).is_file().then_some(between);
            between.into_iter().chain([format!("{step:02}.png")])
        });
        let views = VIEWS.into_iter().filter(|name| output.join(name).is_file());
        let movie = film.has_film.then_some(MOVIE);
        let others = std::iter::once(FINISHED).chain(views).chain(movie);
        let names = pictures.chain(others.map(str::to_owned));
        Ok(Some(Made {
            result: names.map(|name| output.join(name)).collect(),
            notes: size
                .into_iter()
                .chain(waited)
                .chain(told(&doubts))
                .collect(),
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

/// Writes the outline of each shape to cut, and a list of them. Returns the files, the list first.
fn write_parts(range: &SizeRange, folder: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let index = folder.join("parts.csv");
    // The parts of an earlier export are not to be cut by mistake.
    for old in std::fs::read_to_string(&index).unwrap_or_default().lines() {
        if let Some((name, _)) = old.strip_prefix('"').and_then(|row| row.split_once('"')) {
            let old = Path::new(name);
            let mut parts = old.components();
            let is_inside = parts.all(|c| matches!(c, Component::Normal(_)));
            let is_own = is_inside && old.extension().is_some_and(|e| e == "dxf");
            if is_own {
                let _ = std::fs::remove_file(folder.join(name)); // It may be gone already.
            }
        }
    }
    let mut list = "file,size,fabric,count,width_mm,height_mm,pieces\n".to_owned();
    let mut files = Vec::new();
    let quoted = |text: &str| format!("\"{}\"", text.replace('"', "\"\""));
    let design = file_stem(&range.base().design.name);
    // A service gets single files, so a name says all, and is there once in the whole export.
    let mut names = BTreeSet::new();
    let sizes = size_stems(&range.names());
    for (sized, size_stem) in range.sizes.iter().zip(sizes) {
        let size = sized.size.as_ref().map(|(name, _)| name.as_str());
        for part in cut_parts(&sized.design) {
            let words = [
                &design,
                &size_stem,
                &file_stem(&part.name),
                &file_stem(&part.material),
            ];
            let words = words.into_iter().filter(|w| !w.is_empty());
            let stem = format!(
                "{}-cut-{}",
                words.cloned().collect::<Vec<_>>().join("-"),
                part.count
            );
            let mut name = format!("{stem}.dxf");
            let mut number = 2;
            while !names.insert(name.clone()) {
                name = format!("{stem}-{number}.dxf");
                number += 1;
            }
            let file = folder.join(&name);
            write(&file, dxf::part(&part).as_bytes())?;
            files.push(file);
            let reach = |of: fn(&Point) -> f64| part.outline.iter().map(of).fold(0.0, f64::max);
            let row = [
                quoted(&name),
                quoted(size.unwrap_or_default()),
                quoted(&part.material),
                part.count.to_string(),
                format!("{:.1}", reach(|p| p.x)),
                format!("{:.1}", reach(|p| p.y)),
                quoted(&part.pieces.join(" ")),
            ];
            list.push_str(&row.join(","));
            list.push('\n');
        }
    }
    write(&index, list.as_bytes())?;
    files.insert(0, index);
    Ok(files)
}

/// The names of sizes as parts of file names, each another one. Empty for a design without sizes.
fn size_stems(names: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let plain = name.replace('+', "plus");
        let is_known = plain.chars().any(|c| c.is_ascii_alphanumeric());
        let stem = match name {
            &"" => String::new(),
            _ if is_known => file_stem(&plain),
            _ => format!("size-{}", i + 1),
        };
        out.push(if !stem.is_empty() && out.contains(&stem) {
            format!("{stem}-{}", i + 1)
        } else {
            stem
        });
    }
    out
}

/// Numbers that go up, such as "3, 5 to 8".
fn runs(numbers: &[usize]) -> String {
    let runs = numbers.chunk_by(|a, b| a + 1 == *b);
    let runs = runs.map(|run| match run {
        [first, .., last] if run.len() > 2 => format!("{first} to {last}"),
        _ => run
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(", "),
    });
    runs.collect::<Vec<_>>().join(", ")
}

/// What may be wrong with the pictures, each reason once with all of its steps.
fn told(doubts: &[Doubt]) -> Vec<String> {
    let mut reasons: Vec<(&str, Vec<usize>)> = Vec::new();
    // finished.png is the one that is looked at first.
    let mut doubts: Vec<&Doubt> = doubts.iter().collect();
    doubts.sort_by_key(|doubt| doubt.step);
    for doubt in doubts {
        match reasons
            .iter_mut()
            .find(|(reason, _)| *reason == doubt.reason)
        {
            Some((_, steps)) => steps.push(doubt.step),
            None => reasons.push((&doubt.reason, vec![doubt.step])),
        }
    }
    let note = |(reason, steps): (&str, Vec<usize>)| {
        let numbered: Vec<usize> = steps.iter().copied().filter(|step| *step > 0).collect();
        let mut named = Vec::new();
        if numbered.len() < steps.len() {
            named.push(FINISHED.to_owned());
        }
        match numbered[..] {
            [] => {}
            [step] => named.push(format!("the picture of step {step}")),
            _ => named.push(format!("the pictures of steps {}", runs(&numbered))),
        }
        format!("{} may be wrong: {reason}", named.join(" and "))
    };
    reasons.into_iter().map(note).collect()
}

/// The outlines are for fabric that was washed, and a cutting service does not wash it.
fn shrinking(design: &Design) -> Vec<String> {
    let used: BTreeSet<String> = cut_parts(design).into_iter().map(|p| p.material).collect();
    let note = |name: String| {
        let shrinkage = design.materials.get(&name)?.shrinkage.as_ref()?.value;
        let percent = |v: f64| (100.0 * v).round();
        (shrinkage.warp.max(shrinkage.weft) >= 0.005).then(|| {
            format!(
                "the parts are for washed fabric, and {name} shrinks by {} percent along and {} percent across. What is cut from fabric that was not washed gets smaller in the first wash",
                percent(shrinkage.warp),
                percent(shrinkage.weft)
            )
        })
    };
    used.into_iter().filter_map(note).collect()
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

    #[test]
    fn a_reason_is_told_once_for_all_its_steps() {
        let doubt = |step, reason: &str| Doubt {
            step,
            reason: reason.to_owned(),
        };
        let twisted = [4, 0, 9, 5, 6, 8].map(|step| doubt(step, "it is twisted"));
        let doubts = [&twisted[..], &[doubt(3, "it flew apart")]].concat();
        let expected = [
            "finished.png and the pictures of steps 4 to 6, 8, 9 may be wrong: it is twisted",
            "the picture of step 3 may be wrong: it flew apart",
        ];
        assert_eq!(told(&doubts), expected);
    }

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
