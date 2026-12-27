//! The seamwright command.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, bail};
use clap::{Args, Parser, Subcommand, ValueEnum};
use seamwright::{
    Doubt, Film, Look, Nest, Paper, Report, SizeRange, Sized, built_in, built_in_machine,
    built_in_names, load_machine, pdf, picture, png, sheet, svg,
};
use seamwright_lang::{evaluate, evaluate_sizes, library};

/// Sewing CAD for agents. Exit code 0 is success, 1 is a design with errors, and 2 is any other
/// failure.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
struct Input {
    /// The design file
    file: PathBuf,
    /// Print the report as JSON
    #[arg(long)]
    json: bool,
    /// Only these sizes of a design that has several, such as M or S,M,L. All of them otherwise,
    /// nested in one pattern
    #[arg(long, value_delimiter = ',')]
    sizes: Vec<String>,
    /// The sewing machine that the steps are rated for: home, industrial, or a file. The command
    /// `machine` prints one to start from
    #[arg(long, default_value = "home")]
    machine: String,
}

#[derive(Args)]
struct StyleChoice {
    /// A built-in style, or a style file. The command `style` shows what one can set
    #[arg(long, default_value = "studio")]
    style: String,
}

impl StyleChoice {
    fn load(&self, nests: &[Nest]) -> anyhow::Result<Look> {
        let look = Look::load(&self.style)?;
        for name in look.unused_materials(nests) {
            eprintln!("warning: the style has a color for \"{name}\", but no piece is cut from it");
        }
        for text in look.missing_fonts() {
            eprintln!("warning: {text}");
        }
        Ok(look)
    }
}

#[derive(Subcommand)]
enum Command {
    /// Print how to write a design file
    Guide {
        #[arg(value_enum, default_value_t = Page::Design)]
        page: Page,
    },
    /// Print a style with every color, font, and box that it sets, to start a style file from
    Style {
        #[arg(default_value = "studio")]
        name: String,
    },
    /// Print a sewing machine's profile, to start a file from
    Machine {
        #[arg(default_value = "home")]
        name: String,
    },
    /// List the built-in blocks, or print one file of them
    Blocks {
        /// Such as bag or top
        name: Option<String>,
    },
    /// Run a design file and report what is wrong with it
    Check(Input),
    /// Draw the patterns as a PNG, also when the design has errors
    Render {
        #[command(flatten)]
        input: Input,
        #[command(flatten)]
        style: StyleChoice,
        /// Where to write the picture
        #[arg(short, long)]
        output: PathBuf,
        /// Pixels along the longer side
        #[arg(long, default_value_t = 1600, value_parser = clap::value_parser!(u16).range(100..=8000))]
        pixels: u16,
    },
    /// Write the patterns as SVG and as a PDF for a home printer
    Export {
        #[command(flatten)]
        input: Input,
        #[command(flatten)]
        style: StyleChoice,
        /// The directory to write to
        #[arg(short, long, default_value = "out")]
        output: PathBuf,
        #[arg(long, value_enum, default_value_t = PaperSize::A4)]
        paper: PaperSize,
    },
    /// Show the steps in motion: a picture of each and a film. Blender has to be installed
    Film {
        #[command(flatten)]
        input: Input,
        /// The directory to write to
        #[arg(short, long, default_value = "out")]
        output: PathBuf,
        /// Only the pictures, which takes seconds. A film takes a minute or two
        #[arg(long)]
        no_film: bool,
        /// The Blender program, when it is not on the PATH or in /Applications
        #[arg(long)]
        blender: Option<PathBuf>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Page {
    /// How to write a design file
    Design,
    /// Straps, belts, cords, elastic, bows, stuffing, and things to buy
    Trims,
    /// One design in several sizes
    Sizes,
    /// Parts of designs that can be used again
    Blocks,
    /// Which steps are difficult or impossible to sew, and for which machine
    Making,
}

#[derive(Clone, Copy, ValueEnum)]
enum PaperSize {
    A4,
    Letter,
}

fn main() -> ExitCode {
    match run(Cli::parse().command) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::from(2)
        }
    }
}

/// Runs a design file in the sizes that were asked for. The range is `None` when none of them ran.
fn load(input: &Input) -> anyhow::Result<(Report, Option<SizeRange>)> {
    let file = &input.file;
    let machine = load_machine(&input.machine)?;
    let source =
        std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let name = file.display().to_string();
    let base = match evaluate(&name, &source) {
        Ok(base) => base,
        Err(diagnostic) => return Ok((Report::failed(&name, diagnostic), None)),
    };
    let Some(table) = base.sizes.clone() else {
        if let Some(size) = input.sizes.first() {
            bail!("there is no size \"{size}\": the design has no sizes()");
        }
        let range = SizeRange {
            sizes: vec![Sized::new(base)],
        };
        return Ok((Report::new(&range, Vec::new(), &machine), Some(range)));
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
    let wanted: Vec<usize> = if input.sizes.is_empty() {
        (0..table.names.len()).collect()
    } else {
        input
            .sizes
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
        return Ok((Report::failed(&name, diagnostic), None));
    }
    let range = SizeRange { sizes };
    Ok((Report::new(&range, failed, &machine), Some(range)))
}

fn print(report: &Report, json: bool) -> anyhow::Result<()> {
    if json {
        say(&serde_json::to_string_pretty(report)?)
    } else {
        say(&report.to_string())
    }
}

/// Prints a text. A reader that stops early, such as `head`, is no failure.
fn say(text: &str) -> anyhow::Result<()> {
    match writeln!(std::io::stdout(), "{text}") {
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        other => other.context("printing"),
    }
}

fn guide(page: Page) -> anyhow::Result<bool> {
    let text = match page {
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
    };
    say(text)?;
    Ok(true)
}

/// Lists the built-in block files, or prints one.
fn blocks(name: Option<&str>) -> anyhow::Result<bool> {
    let stem = |file: &'static str| file.trim_end_matches(".star");
    let Some(name) = name else {
        for (file, source) in library() {
            say(&format!("@blocks/{file}: {}", summary(source)))?;
        }
        return Ok(true);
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
    say(source.trim_end())?;
    Ok(true)
}

/// True when the design has no errors.
fn run(command: Command) -> anyhow::Result<bool> {
    match command {
        Command::Guide { page } => guide(page),
        Command::Style { name } => {
            let text = built_in(&name).with_context(|| {
                let known = built_in_names().join(", ");
                format!("there is no style \"{name}\". The built-in ones are {known}")
            })?;
            say(text.trim_end())?;
            Ok(true)
        }
        Command::Machine { name } => {
            let text = built_in_machine(&name).with_context(|| {
                format!("there is no machine \"{name}\". There are home and industrial")
            })?;
            say(text.trim_end())?;
            Ok(true)
        }
        Command::Blocks { name } => blocks(name.as_deref()),
        Command::Check(input) => {
            let (report, _) = load(&input)?;
            print(&report, input.json)?;
            Ok(report.ok)
        }
        Command::Render {
            input,
            style,
            output,
            pixels,
        } => {
            let (report, range) = load(&input)?;
            print(&report, input.json)?;
            let Some(range) = range.filter(|r| r.sizes.iter().all(|s| !s.patterns.is_empty()))
            else {
                eprintln!("nothing to draw until the errors above are fixed");
                return Ok(report.ok);
            };
            let nests = range.nests()?;
            let look = style.load(&nests)?;
            let drawing = picture(&range.title(), &nests, &look, pixels);
            write(&output, &png(&drawing, &look, pixels)?)?;
            Ok(report.ok)
        }
        Command::Export {
            input,
            style,
            output,
            paper,
        } => {
            let (report, range) = load(&input)?;
            print(&report, input.json)?;
            let Some(range) = range.filter(|_| report.ok) else {
                eprintln!("nothing was exported, because the design has errors");
                return Ok(false);
            };
            let nests = range.nests()?;
            let look = style.load(&nests)?;
            std::fs::create_dir_all(&output)
                .with_context(|| format!("making {}", output.display()))?;
            let mut stem = file_stem(&range.base().design.name);
            if !input.sizes.is_empty() {
                stem = format!("{stem}-{}", file_stem(&range.names().join("-")));
            }
            let (paper, size) = match paper {
                PaperSize::A4 => (Paper::A4, "a4"),
                PaperSize::Letter => (Paper::Letter, "letter"),
            };
            write(
                &output.join(format!("{stem}.svg")),
                svg(&sheet(&range.title(), &nests, &look), &look).as_bytes(),
            )?;
            write(
                &output.join(format!("{stem}-{size}.pdf")),
                &pdf(&range, &nests, &look, paper)?,
            )?;
            Ok(true)
        }
        Command::Film {
            input,
            output,
            no_film,
            blender,
        } => film(&input, &output, !no_film, blender),
    }
}

fn film(
    input: &Input,
    output: &Path,
    has_film: bool,
    blender: Option<PathBuf>,
) -> anyhow::Result<bool> {
    let (report, range) = load(input)?;
    print(&report, input.json)?;
    let Some(range) = range.filter(|_| report.ok) else {
        eprintln!("nothing was drawn, because the design has errors");
        return Ok(false);
    };
    let design = &range.base().design;
    if design.steps.is_empty() {
        eprintln!("there is nothing to show, because the design has no steps");
        return Ok(false);
    }
    let machine = load_machine(&input.machine)?;
    let doubts = Film::new(blender, has_film)?.shoot(design, &machine, output)?;
    for Doubt { step, reason } in &doubts {
        eprintln!("the picture of step {step} may be wrong: {reason}");
    }
    let film = if has_film { ", and steps.mp4" } else { "" };
    eprintln!(
        "wrote a picture of each of the {} steps, finished.png{film} to {}",
        design.steps.len(),
        output.display()
    );
    Ok(true)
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

fn write(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    std::fs::write(path, bytes).with_context(|| format!("writing {}", path.display()))?;
    eprintln!("wrote {}", path.display());
    Ok(())
}
