//! The seamwright command.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Context;
use clap::{Args, Parser, Subcommand, ValueEnum};
use seamwright::{Look, Paper, Report, built_in, built_in_names, pdf, picture, png, sheet, svg};
use seamwright_kernel::CutPattern;
use seamwright_model::Design;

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
}

#[derive(Args)]
struct StyleChoice {
    /// A built-in style, or a style file. The command `style` shows what one can set
    #[arg(long, default_value = "studio")]
    style: String,
}

impl StyleChoice {
    fn load(&self, patterns: &[CutPattern]) -> anyhow::Result<Look> {
        let look = Look::load(&self.style)?;
        for name in look.unused_materials(patterns) {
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
        size: u16,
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
}

#[derive(Clone, Copy, ValueEnum)]
enum Page {
    /// How to write a design file
    Design,
    /// Straps, belts, cords, elastic, bows, stuffing, and things to buy
    Trims,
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

/// A design that ran, with its patterns.
type Loaded = (Design, Vec<CutPattern>);

fn load(file: &Path) -> anyhow::Result<(Report, Option<Loaded>)> {
    let source =
        std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let name = file.display().to_string();
    Ok(match seamwright_lang::evaluate(&name, &source) {
        Ok(design) => {
            let (report, patterns) = Report::new(&design);
            (report, Some((design, patterns)))
        }
        Err(diagnostic) => (Report::failed(&name, diagnostic), None),
    })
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

/// True when the design has no errors.
fn run(command: Command) -> anyhow::Result<bool> {
    match command {
        Command::Guide { page: Page::Trims } => {
            say(include_str!("../../../docs/trims.md"))?;
            Ok(true)
        }
        Command::Guide { page: Page::Design } => {
            say(include_str!("../../../docs/language.md"))?;
            say("## A whole design

```python")?;
            say(concat!(include_str!("../../../examples/pouch.star"), "```"))?;
            Ok(true)
        }
        Command::Style { name } => {
            let text = built_in(&name).with_context(|| {
                let known = built_in_names().join(", ");
                format!("there is no style \"{name}\". The built-in ones are {known}")
            })?;
            say(text.trim_end())?;
            Ok(true)
        }
        Command::Check(input) => {
            let (report, _) = load(&input.file)?;
            print(&report, input.json)?;
            Ok(report.ok)
        }
        Command::Render {
            input,
            style,
            output,
            size,
        } => {
            let (report, loaded) = load(&input.file)?;
            print(&report, input.json)?;
            match loaded.filter(|(_, patterns)| !patterns.is_empty()) {
                None => eprintln!("nothing to draw until the errors above are fixed"),
                Some((design, patterns)) => {
                    let look = style.load(&patterns)?;
                    let drawing = picture(&design.name, &patterns, &look, size);
                    write(&output, &png(&drawing, &look, size)?)?;
                }
            }
            Ok(report.ok)
        }
        Command::Export {
            input,
            style,
            output,
            paper,
        } => {
            let (report, loaded) = load(&input.file)?;
            print(&report, input.json)?;
            let Some((design, patterns)) = loaded.filter(|_| report.ok) else {
                eprintln!("nothing was exported, because the design has errors");
                return Ok(false);
            };
            let look = style.load(&patterns)?;
            std::fs::create_dir_all(&output)
                .with_context(|| format!("making {}", output.display()))?;
            let stem = file_stem(&design.name);
            let (paper, size) = match paper {
                PaperSize::A4 => (Paper::A4, "a4"),
                PaperSize::Letter => (Paper::Letter, "letter"),
            };
            write(
                &output.join(format!("{stem}.svg")),
                svg(&sheet(&design.name, &patterns, &look), &look).as_bytes(),
            )?;
            write(
                &output.join(format!("{stem}-{size}.pdf")),
                &pdf(&design, &patterns, &look, paper)?,
            )?;
            Ok(true)
        }
    }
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
