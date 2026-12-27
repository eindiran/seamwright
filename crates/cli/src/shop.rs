//! Several designs that are bought and cut together, such as the covers of one bed.

use std::fmt::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use seamwright_model::{Design, Material};

use crate::cover::shared_pages;
use crate::cutting_list;
use crate::job::load_look;
use crate::lists::fabric_list;
use crate::pdf::plain_pdf;
use crate::shopping::shopping_list;
use crate::{Checked, Look, Made, Nest, PaperSize, Sized, write};

/// The file that [`Shop::export`] writes.
const FILE: &str = "cutting-layout";

/// Designs without errors, each in one size.
pub struct Shop<'a> {
    designs: Vec<&'a Sized>,
    nests: Vec<Nest>,
}

impl<'a> Shop<'a> {
    /// Takes the base size of a design that was checked in several. `None` when one has errors.
    pub fn new(checked: &[&'a Checked]) -> anyhow::Result<Option<Self>> {
        let ranges: Option<Vec<_>> = checked.iter().map(|c| c.right()).collect();
        let Some(ranges) = ranges else {
            return Ok(None);
        };
        let mut nests = Vec::new();
        for range in &ranges {
            nests.extend(range.nests()?);
        }
        let designs: Vec<&Sized> = ranges.iter().map(|r| r.base()).collect();
        agree(&designs)?;
        Ok(Some(Self { designs, nests }))
    }

    fn all(&self) -> Vec<&'a Design> {
        self.designs.iter().map(|s| &s.design).collect()
    }

    /// Each list with its title.
    fn lists(&self) -> Vec<(&'static str, Vec<String>)> {
        let named = self.designs.iter().map(|s| {
            let count = match s.design.make {
                1 => String::new(),
                n => format!("{n} x "),
            };
            let size = s.size.as_ref();
            let size = size.map_or(String::new(), |(name, _)| format!(", size {name}"));
            format!("{count}{}{size}", s.design.name)
        });
        let patterns: Vec<_> = self
            .designs
            .iter()
            .map(|s| (&s.design, &s.patterns[..]))
            .collect();
        let cut = self.designs.iter().flat_map(|s| {
            let lines = cutting_list(&s.patterns).into_iter();
            lines.map(|line| format!("{}, {line}", s.design.name))
        });
        vec![
            ("For all of these together", named.collect()),
            ("Fabric", fabric_list(&patterns)),
            ("Buy, besides the fabric", shopping_list(&self.all())),
            ("Cut", cut.collect()),
        ]
    }

    /// Writes a PDF with the lists and how all pieces lie on each fabric, and returns the file.
    pub fn export(
        &self,
        style: &str,
        paper: PaperSize,
        output: &Path,
    ) -> anyhow::Result<Made<PathBuf>> {
        let (look, notes) = load_look(style, &self.nests, &self.all())?;
        std::fs::create_dir_all(output).with_context(|| format!("making {}", output.display()))?;
        let on_paper = Look {
            style: look.style.on_paper(),
            fonts: look.fonts.clone(),
        };
        let (paper, size) = paper.named();
        let looks = [&on_paper, &look];
        let pages = shared_pages(&self.lists(), &self.nests, &self.designs, looks, paper);
        let file = output.join(format!("{FILE}-{size}.pdf"));
        write(&file, &plain_pdf(pages, "cutting layout", &on_paper)?)?;
        Ok(Made {
            result: file,
            notes,
        })
    }
}

impl fmt::Display for Shop<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        for (title, lines) in self.lists() {
            if lines.is_empty() {
                continue;
            }
            writeln!(out, "{title}:")?;
            for (i, line) in lines.iter().enumerate() {
                writeln!(out, "  {}. {line}", i + 1)?;
            }
        }
        f.write_str(out.trim_end())
    }
}

/// A material that several designs name has to be the same in all of them.
fn agree(designs: &[&Sized]) -> anyhow::Result<()> {
    let key = |m: &Material| {
        (
            m.construction,
            m.usable_width_mm.as_ref().map(|w| w.value),
            m.shrinkage.as_ref().map(|s| s.value),
            m.one_way,
        )
    };
    for (i, first) in designs.iter().enumerate() {
        for second in &designs[i + 1..] {
            for (name, material) in &first.design.materials {
                let other = second.design.materials.get(name);
                if other.is_some_and(|other| key(other) != key(material)) {
                    bail!(
                        "\"{name}\" is not the same fabric in \"{}\" and \"{}\": its construction, width, shrinkage, or one_way differs. Put the material into one file that both load(), or give it two names",
                        first.design.name,
                        second.design.name
                    );
                }
            }
        }
    }
    Ok(())
}
