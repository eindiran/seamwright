//! The texts that come with the program: the guide, the blocks, and whole designs to learn from.

use anyhow::{Context, bail};
use clap::ValueEnum;
use rmcp::schemars::JsonSchema;
use seamwright_lang::library;
use serde::Deserialize;

/// Whole designs, by the name of their file.
const EXAMPLES: [(&str, &str); 11] = [
    ("bunny", include_str!("../../../examples/bunny.star")),
    ("cushion", include_str!("../../../examples/cushion.star")),
    ("dinosaur", include_str!("../../../examples/dinosaur.star")),
    (
        "glasses_case",
        include_str!("../../../examples/glasses_case.star"),
    ),
    ("mask", include_str!("../../../examples/mask.star")),
    (
        "pencil_case",
        include_str!("../../../examples/pencil_case.star"),
    ),
    ("pouch", include_str!("../../../examples/pouch.star")),
    ("shirt", include_str!("../../../examples/shirt.star")),
    ("skirt", include_str!("../../../examples/skirt.star")),
    ("top", include_str!("../../../examples/top.star")),
    ("tote", include_str!("../../../examples/tote.star")),
];

#[derive(Debug, Clone, Copy, Default, ValueEnum, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(crate = "rmcp::schemars")]
pub enum Page {
    /// How to write a design file
    #[default]
    Design,
    /// Straps, belts, cords, elastic, zips, bows, stuffing, and things to buy
    Trims,
    /// One design in several sizes
    Sizes,
    /// Parts of designs that can be used again
    Blocks,
    /// Which steps are difficult or impossible to sew, and for which machine
    Making,
}

#[must_use]
pub fn guide(page: Page) -> &'static str {
    match page {
        Page::Trims => include_str!("../../../docs/trims.md"),
        Page::Sizes => include_str!("../../../docs/sizes.md"),
        Page::Blocks => include_str!("../../../docs/blocks.md"),
        Page::Making => include_str!("../../../docs/making.md"),
        Page::Design => concat!(
            include_str!("../../../docs/language.md"),
            "\n## A whole design\n\n```python\n",
            include_str!("../../../examples/pouch.star"),
            "```"
        ),
    }
}

/// The built-in block files with their functions, or the source of one of them.
pub fn blocks(name: Option<&str>) -> anyhow::Result<String> {
    let stem = |file: &'static str| file.trim_end_matches(".star");
    let Some(name) = name else {
        let one = |(file, source): &(&str, &str)| format!("@blocks/{file}: {}", summary(source));
        return Ok(library().iter().map(one).collect::<Vec<_>>().join("\n"));
    };
    let wanted = name
        .trim_start_matches("@blocks/")
        .trim_end_matches(".star");
    let found = library().iter().find(|(file, _)| stem(file) == wanted);
    let (_, source) = found.with_context(|| {
        let known: Vec<&str> = library().iter().map(|(file, _)| stem(file)).collect();
        format!(
            "there are no blocks \"{name}\". There are {}",
            known.join(", ")
        )
    })?;
    Ok(source.trim_end().to_owned())
}

/// The examples with what each shows, or the source of one of them.
pub fn examples(name: Option<&str>) -> anyhow::Result<String> {
    let Some(name) = name else {
        let about = |source: &str| {
            let head = source.lines().take_while(|line| line.starts_with('#'));
            let words = head.map(|line| line.trim_start_matches('#').trim());
            words.collect::<Vec<_>>().join(" ")
        };
        let one = |(name, source): &(&str, &str)| format!("{name}: {}", about(source));
        return Ok(EXAMPLES.iter().map(one).collect::<Vec<_>>().join("\n"));
    };
    let wanted = name.trim_end_matches(".star");
    let Some((_, source)) = EXAMPLES.iter().find(|(known, _)| *known == wanted) else {
        let known: Vec<&str> = EXAMPLES.iter().map(|(name, _)| *name).collect();
        bail!(
            "there is no example \"{name}\". There are {}",
            known.join(", ")
        );
    };
    Ok(source.trim_end().to_owned())
}

/// What a block file is for, and the functions that it defines with their first line of help.
fn summary(source: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let help = |line: &str| line.trim().trim_matches('"').to_owned();
    let mut out = vec![help(lines[0])];
    for pair in lines.windows(2) {
        if let Some(call) = pair[0].strip_prefix("def ") {
            out.push(format!("  {}", call.trim_end_matches(':')));
            out.push(format!("      {}", help(pair[1])));
        }
    }
    out.join("\n")
}
