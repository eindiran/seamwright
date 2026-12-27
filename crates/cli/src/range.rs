//! A design in the sizes that were asked for, and its patterns with the sizes nested.

use anyhow::bail;
use seamwright_kernel::{CutPattern, cut_patterns};
use seamwright_model::Design;

use crate::merge::merged_lists;

/// A design in one size.
pub struct Sized {
    /// The size's name and its place in the table. `None` for a design without sizes.
    pub size: Option<(String, usize)>,
    pub design: Design,
    /// Empty when names or outlines are broken.
    pub patterns: Vec<CutPattern>,
}

impl Sized {
    #[must_use]
    pub fn new(design: Design) -> Self {
        let table = design.sizes.as_ref();
        let is_drawable = design.structure_errors().is_empty();
        Self {
            size: table.map(|t| (t.names[t.current].clone(), t.current)),
            patterns: if is_drawable {
                cut_patterns(&design)
            } else {
                Vec::new()
            },
            design,
        }
    }

    fn name(&self) -> &str {
        self.size.as_ref().map_or("", |(name, _)| name)
    }
}

/// The sizes of a design from small to large. There is at least one.
pub struct SizeRange {
    pub sizes: Vec<Sized>,
}

impl SizeRange {
    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        self.sizes.iter().map(Sized::name).collect()
    }

    /// The base size, or the one that is nearest to it.
    #[must_use]
    pub fn base(&self) -> &Sized {
        let from_base = |s: &&Sized| {
            let table = s.design.sizes.as_ref();
            table.map_or(0, |t| t.current.abs_diff(t.base))
        };
        self.sizes
            .iter()
            .min_by_key(from_base)
            .expect("there is at least one size")
    }

    /// The design's name, with its sizes.
    #[must_use]
    pub fn title(&self) -> String {
        let design = &self.base().design;
        let sizes = sizes_text(self.sizes.iter().filter_map(|s| s.size.as_ref()));
        let make = (design.make > 1).then(|| format!("make {}", design.make));
        let parts = std::iter::once(design.name.clone())
            .chain(sizes)
            .chain(make);
        parts.collect::<Vec<_>>().join(", ")
    }

    /// A list of every size as one.
    pub(crate) fn list(&self, of: impl Fn(&Sized) -> Vec<String>) -> Vec<String> {
        let lists: Vec<Vec<String>> = self.sizes.iter().map(of).collect();
        merged_lists(&lists, &self.names())
    }

    /// What every size measures, a line for each measurement.
    pub(crate) fn measurements(&self) -> Vec<String> {
        self.list(|sized| {
            let table = sized.design.sizes.iter();
            let columns = table.flat_map(|t| t.columns.iter().map(move |c| (c, t.current)));
            columns
                .map(|(c, i)| format!("{}: {}", c.name, c.values[i]))
                .collect()
        })
    }

    /// The patterns, each in all sizes.
    pub fn nests(&self) -> anyhow::Result<Vec<Nest>> {
        let base = self.base();
        let nest = |pattern: &CutPattern| {
            let mut sizes = Vec::new();
            for sized in &self.sizes {
                let same = sized.patterns.iter().find(|p| {
                    p.pieces == pattern.pieces && p.fold.is_some() == pattern.fold.is_some()
                });
                let Some(same) = same else {
                    bail!(
                        "the pattern \"{}\" cannot be nested, because size {} cuts it in another way. Draw one size at a time with --sizes",
                        pattern.title,
                        sized.name()
                    );
                };
                sizes.push((sized.size.clone(), same.clone()));
            }
            Ok(Nest {
                base: self
                    .sizes
                    .iter()
                    .position(|s| std::ptr::eq(s, base))
                    .unwrap_or(0),
                sizes,
            })
        };
        base.patterns.iter().map(nest).collect()
    }
}

/// "size M", "sizes S, M", or "sizes 34 to 44" for an unbroken row of them.
fn sizes_text<'a>(sizes: impl Iterator<Item = &'a (String, usize)>) -> Option<String> {
    let (names, places): (Vec<&str>, Vec<usize>) =
        sizes.map(|(name, place)| (name.as_str(), *place)).unzip();
    let is_unbroken = places.windows(2).all(|w| w[1] == w[0] + 1);
    match names[..] {
        [] => None,
        [one] => Some(format!("size {one}")),
        [first, .., last] if is_unbroken && names.len() > 3 => {
            Some(format!("sizes {first} to {last}"))
        }
        _ => Some(format!("sizes {}", names.join(", "))),
    }
}

/// One pattern in every size, each with its name and its place in the table.
pub struct Nest {
    pub(crate) sizes: Vec<(Option<(String, usize)>, CutPattern)>,
    base: usize,
}

impl Nest {
    pub(crate) fn base(&self) -> &CutPattern {
        &self.sizes[self.base].1
    }

    /// Which sizes it has. `None` for a design without sizes.
    pub(crate) fn sizes_text(&self) -> Option<String> {
        sizes_text(self.sizes.iter().filter_map(|(size, _)| size.as_ref()))
    }

    /// True when no size needs pages for it: a strip to measure on the fabric, or the shape of
    /// another pattern.
    pub(crate) fn is_unprinted(&self) -> bool {
        self.sizes
            .iter()
            .all(|(_, p)| p.is_strip || p.same_as.is_some())
    }
}
