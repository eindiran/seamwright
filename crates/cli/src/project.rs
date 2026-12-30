//! A design file, compiled and checked in each of its sizes, and what is written from it.

use std::collections::BTreeSet;
use std::fmt::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail, ensure};
use seamwright_core::{Design, Diagnostic, Severity, Vec2, check, layouts, parts, patterns, plan};
use seamwright_lang::{Run, compile};

use crate::booklet::{booklet, for_shop};
use crate::dxf::dxf;
use crate::layout;
use crate::sheet::{Medium, Paper, Sheet};

/// A design in one of its sizes, with what the checks found.
pub struct Version {
    pub size: Option<String>,
    /// `None` when the file failed for this size, which is the only finding then.
    pub design: Option<Design>,
    pub findings: Vec<Diagnostic>,
    pub printed: Vec<String>,
    /// What its files are called. It does not depend on which other sizes are asked for.
    file: String,
}

impl Version {
    fn new(run: Run, taken: &mut BTreeSet<String>) -> Self {
        let Run {
            size,
            design,
            printed,
        } = run;
        let (design, findings) = match design {
            Ok(design) => {
                let found = check(&design);
                (Some(design), found)
            }
            Err(error) => (None, vec![error]),
        };
        let name = design.as_ref().map_or("", |d| &d.name);
        let stem = match &size {
            Some(size) => format!("{}-{}", stem(name, LONGEST), stem(size, LONGEST)),
            None => stem(name, LONGEST),
        };
        Self {
            size,
            design,
            findings,
            printed,
            file: free(&stem, taken),
        }
    }

    pub fn is_ok(&self) -> bool {
        self.findings.iter().all(|d| d.severity != Severity::Error)
    }
}

/// A design file in the sizes that were asked for.
pub struct Project {
    pub versions: Vec<Version>,
}

impl Project {
    /// `sizes` are those that are wanted, or all when there are none.
    pub fn open(file: &Path, sizes: &[String]) -> anyhow::Result<Self> {
        let source =
            std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
        let mut taken = BTreeSet::new();
        let runs = compile(&file.display().to_string(), &source).into_iter();
        let mut versions: Vec<Version> = runs.map(|run| Version::new(run, &mut taken)).collect();
        let is_it = |version: &Version, wanted: &String| {
            let size = version.size.as_ref();
            size.is_some_and(|size| size.eq_ignore_ascii_case(wanted))
        };
        // A file that fails as a whole has no sizes to choose from.
        let has_failed = versions.iter().all(|v| v.design.is_none());
        if !has_failed && !sizes.is_empty() {
            for size in sizes {
                let is_there = versions.iter().any(|v| is_it(v, size));
                ensure!(is_there, "there is no size \"{size}\"");
            }
            versions.retain(|v| sizes.iter().any(|size| is_it(v, size)));
        }
        Ok(Self { versions })
    }

    /// An order of steps for the first of its sizes, in words.
    pub fn plan(&self) -> anyhow::Result<String> {
        let version = self.versions.first().context("there is no design")?;
        let Some(design) = &version.design else {
            let why = version.findings.first().map_or("", |d| &d.message);
            bail!("the file stops with an error: {why}");
        };
        let found = plan(design).map_err(anyhow::Error::msg)?;
        let count = |findings: &[Diagnostic]| {
            let of = |severity| findings.iter().filter(|d| d.severity == severity).count();
            let [errors, warnings, notes] =
                [Severity::Error, Severity::Warning, Severity::Note].map(of);
            format!("{errors} errors, {warnings} warnings, {notes} notes")
        };
        let mut out = String::new();
        if found
            .steps
            .iter()
            .zip(1..)
            .all(|(step, now)| step.was == Some(now))
        {
            writeln!(
                out,
                "No better order of steps was found: {}.",
                count(&found.findings)
            )?;
            return Ok(out);
        }
        writeln!(
            out,
            "A proposed order of steps: {}. As the design is: {}.",
            count(&found.findings),
            count(&check(design))
        )?;
        let lines = found.steps.iter().map(|step| step.written(design));
        for ((line, step), number) in lines.zip(&found.steps).zip(1..) {
            let was = step
                .was
                .map_or("new".to_owned(), |was| format!("step {was}"));
            writeln!(out, "{number:>4}. {line:<50}  # {was}")?;
        }
        let is_left = |d: &&Diagnostic| d.severity != Severity::Note;
        for one in found.findings.iter().filter(is_left) {
            writeln!(out, "Still {}: {}", one.code, one.message)?;
        }
        Ok(out)
    }

    pub fn is_ok(&self) -> bool {
        self.versions.iter().all(Version::is_ok)
    }

    /// The patterns of the first size as a PNG, or as an SVG at true size, with the layout of a patchwork below. An outline that is wrong can
    /// still be looked at.
    pub fn render(&self, is_svg: bool, pixels: u16) -> anyhow::Result<Vec<u8>> {
        let mut designs = self.versions.iter().filter_map(|v| v.design.as_ref());
        let design = designs.next();
        let design =
            design.context("nothing can be drawn, because the file stops with an error")?;
        ensure!(
            !design.pieces.is_empty(),
            "the design has no pieces to draw"
        );
        let sheet = Sheet::new(design, &patterns(design), Paper::A4, Medium::Screen);
        let mut all = sheet.canvas;
        for layout in layouts(design) {
            let side = all.width.max(all.height);
            let drawn = layout::draw(design, &layout, Vec2::new(side, side));
            all = all.above(&drawn, side / 40.0);
        }
        let picture = all.framed(1.0);
        if is_svg {
            Ok(picture.svg().into_bytes())
        } else {
            picture.png(pixels)
        }
    }

    /// Writes for each size a PDF, the patterns for a print shop, and a folder with a DXF for each part.
    /// Returns what was written.
    pub fn export(&self, folder: &Path, paper: Paper) -> anyhow::Result<Vec<String>> {
        ensure!(
            self.is_ok(),
            "nothing was written, because the design has errors"
        );
        let mut files = Vec::new();
        for version in &self.versions {
            let Some(design) = &version.design else {
                continue;
            };
            let pdf = folder.join(format!("{}.pdf", version.file));
            let (count, contents) = booklet(design, &title(design), paper)?;
            let pdf = write(pdf, &contents)?;
            files.push(format!("wrote {}\n  {count} pages", pdf.display()));
            let shop = |ending: &str| folder.join(format!("{}-print-shop.{ending}", version.file));
            if let Some((count, contents, svg)) = for_shop(design, &title(design))? {
                let pdf = write(shop("pdf"), &contents)?;
                let sheets = if count == 1 { "sheet" } else { "sheets" };
                files.push(format!(
                    "wrote {}\n  {count} {sheets} of 841 x 1189 mm (A0)",
                    pdf.display()
                ));
                let svg = write(shop("svg"), svg.as_bytes())?;
                files.push(format!("wrote {}", svg.display()));
            }
            let own = folder.join(format!("{}-dxf", version.file));
            forget_parts(&own)?;
            let mut taken = BTreeSet::new();
            for part in parts(design) {
                // The fabric is told even where the name of the part is cut short.
                let fabric = stem(&part.material, LONGEST / 2);
                let name = format!(
                    "{}-{fabric}",
                    stem(&part.name, LONGEST - fabric.chars().count())
                );
                let name = free(&name, &mut taken);
                let file = own.join(format!("{name}-cut-{}.dxf", part.pieces.len()));
                let file = write(file, dxf(&part.outline).as_bytes())?;
                files.push(format!("wrote {}", file.display()));
            }
        }
        Ok(files)
    }
}

/// The name of a design, with its size.
pub fn title(design: &Design) -> String {
    match &design.size {
        Some(size) => format!("{} {size}", design.name),
        None => design.name.clone(),
    }
}

/// Of the letters in a file name.
const LONGEST: usize = 60;

/// The start of a file name: letters and digits, with single dashes between them.
fn stem(name: &str, longest: usize) -> String {
    let words = name.split(|c: char| !c.is_alphanumeric());
    let words = words.filter(|w| !w.is_empty()).map(str::to_lowercase);
    let stem = words.collect::<Vec<_>>().join("-");
    if stem.is_empty() {
        "design".into()
    } else {
        let cut: String = stem.chars().take(longest).collect();
        cut.trim_end_matches('-').to_owned()
    }
}

/// The name itself, or with a number when it is taken.
fn free(name: &str, taken: &mut BTreeSet<String>) -> String {
    let numbered = (2..).map(|i| format!("{name}-{i}"));
    let mut all = std::iter::once(name.to_owned()).chain(numbered);
    let free = all.find(|name| taken.insert(name.clone()));
    free.expect("the numbers do not end")
}

/// The parts of an earlier export are not to be cut by mistake. Other files stay.
fn forget_parts(folder: &Path) -> anyhow::Result<()> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Ok(());
    };
    for entry in entries {
        let file = entry?.path();
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let count = name
            .strip_suffix(".dxf")
            .and_then(|n| n.rsplit_once("-cut-"));
        if count.is_some_and(|(_, count)| count.parse::<u32>().is_ok()) {
            std::fs::remove_file(&file).with_context(|| format!("removing {}", file.display()))?;
        }
    }
    Ok(())
}

pub fn write(file: PathBuf, contents: &[u8]) -> anyhow::Result<PathBuf> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).with_context(|| format!("making {}", folder.display()))?;
    }
    std::fs::write(&file, contents).with_context(|| format!("writing {}", file.display()))?;
    Ok(file)
}
