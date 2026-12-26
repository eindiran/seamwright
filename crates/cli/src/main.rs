//! The seamwright command.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Context;
use clap::{Args, Parser, Subcommand, ValueEnum};
use seamwright::{Paper, Report, pdf, png, sheet, svg};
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

#[derive(Subcommand)]
enum Command {
    /// Print how to write a design file
    Guide,
    /// Run a design file and report what is wrong with it
    Check(Input),
    /// Draw the patterns as a PNG, also when the design has errors
    Render {
        #[command(flatten)]
        input: Input,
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
        /// The directory to write to
        #[arg(short, long, default_value = "out")]
        output: PathBuf,
        #[arg(long, value_enum, default_value_t = PaperSize::A4)]
        paper: PaperSize,
    },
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
        println!("{}", serde_json::to_string_pretty(report)?);
    } else {
        println!("{report}");
    }
    Ok(())
}

/// True when the design has no errors.
fn run(command: Command) -> anyhow::Result<bool> {
    match command {
        Command::Guide => {
            println!("{}", include_str!("../../../docs/language.md"));
            println!("## A whole design\n\n```python");
            println!("{}```", include_str!("../../../examples/pouch.star"));
            Ok(true)
        }
        Command::Check(input) => {
            let (report, _) = load(&input.file)?;
            print(&report, input.json)?;
            Ok(report.ok)
        }
        Command::Render {
            input,
            output,
            size,
        } => {
            let (report, loaded) = load(&input.file)?;
            print(&report, input.json)?;
            let patterns = loaded.map_or_default(|(_, patterns)| patterns);
            if patterns.is_empty() {
                eprintln!("nothing to draw until the errors above are fixed");
            } else {
                write(&output, &png(&sheet(&patterns), size)?)?;
            }
            Ok(report.ok)
        }
        Command::Export {
            input,
            output,
            paper,
        } => {
            let (report, loaded) = load(&input.file)?;
            print(&report, input.json)?;
            let Some((design, patterns)) = loaded.filter(|_| report.ok) else {
                eprintln!("nothing was exported, because the design has errors");
                return Ok(false);
            };
            std::fs::create_dir_all(&output)
                .with_context(|| format!("making {}", output.display()))?;
            let stem = file_stem(&design.name);
            let (paper, size) = match paper {
                PaperSize::A4 => (Paper::A4, "a4"),
                PaperSize::Letter => (Paper::Letter, "letter"),
            };
            write(
                &output.join(format!("{stem}.svg")),
                svg(&sheet(&patterns)).as_bytes(),
            )?;
            write(
                &output.join(format!("{stem}-{size}.pdf")),
                &pdf(&design, &patterns, paper),
            )?;
            Ok(true)
        }
    }
}

/// A design's name as a file name: letters, digits, and dashes.
fn file_stem(name: &str) -> String {
    let safe = |c: char| {
        if c.is_ascii_alphanumeric() {
            c.to_ascii_lowercase()
        } else {
            '-'
        }
    };
    name.chars().map(safe).collect()
}

fn write(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    std::fs::write(path, bytes).with_context(|| format!("writing {}", path.display()))?;
    eprintln!("wrote {}", path.display());
    Ok(())
}
