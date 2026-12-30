//! The seamwright command. It ends with 0, with 1 for a design with errors, and with 2 when it could not
//! work.

mod booklet;
mod canvas;
mod dxf;
mod layout;
mod mcp;
mod project;
mod report;
mod sheet;

use std::fmt::Display;
use std::io::{ErrorKind, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, ensure};
use clap::{Args, Parser, Subcommand, ValueEnum};
use rmcp::schemars::JsonSchema;
use serde::Deserialize;

use crate::project::{Project, write};
use crate::report::Report;
use crate::sheet::Paper;

/// Parametric CAD for sewing, designed for agents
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
    /// Only these sizes, such as S,M
    #[arg(long, value_delimiter = ',')]
    size: Vec<String>,
}

#[derive(Clone, Copy, Default, ValueEnum, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(crate = "rmcp::schemars")]
enum PaperName {
    #[default]
    A4,
    Letter,
}

impl PaperName {
    fn paper(self) -> Paper {
        match self {
            Self::A4 => Paper::A4,
            Self::Letter => Paper::LETTER,
        }
    }
}

#[derive(Subcommand)]
enum Command {
    /// Compile a design, and report what is wrong with it, what to cut, and how to sew it
    Check {
        #[command(flatten)]
        input: Input,
        #[arg(long)]
        json: bool,
    },
    /// Propose an order for the steps, with those that are missing. It changes no file
    Plan {
        #[command(flatten)]
        input: Input,
    },
    /// Draw the patterns of one size as a PNG or an SVG, also when the design has errors
    Render {
        #[command(flatten)]
        input: Input,
        /// The file to write, which ends in .png or .svg
        #[arg(short, long)]
        output: PathBuf,
        /// The longer side of a PNG
        #[arg(long, default_value_t = 1600, value_parser = clap::value_parser!(u16).range(100..=8000))]
        pixels: u16,
    },
    /// Write a PDF with the patterns at true size, large sheets for a print shop, and a DXF for each part
    Export {
        #[command(flatten)]
        input: Input,
        /// The folder to write to
        #[arg(short, long, default_value = "out")]
        output: PathBuf,
        #[arg(long, value_enum, default_value_t)]
        paper: PaperName,
    },
    /// Serve these commands to an agent as MCP tools, over standard input and output
    Mcp,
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

/// Prints to a reader that may have stopped to read, such as `head`.
fn say(text: impl Display) -> anyhow::Result<()> {
    match write!(std::io::stdout(), "{text}") {
        Err(error) if error.kind() == ErrorKind::BrokenPipe => Ok(()),
        done => done.context("printing"),
    }
}

/// Returns whether the design has no errors.
fn run(command: Command) -> anyhow::Result<bool> {
    match command {
        Command::Check { input, json } => {
            let project = Project::open(&input.file, &input.size)?;
            let report = Report::new(&project);
            if json {
                say(serde_json::to_string_pretty(&report)? + "\n")?;
            } else {
                say(&report)?;
            }
            Ok(report.ok)
        }
        Command::Plan { input } => {
            let project = Project::open(&input.file, &input.size)?;
            say(project.plan()?)?;
            Ok(true)
        }
        Command::Render {
            input,
            output,
            pixels,
        } => {
            let ending = output.extension().unwrap_or_default().to_ascii_lowercase();
            let is_svg = ending == "svg";
            ensure!(
                is_svg || ending == "png",
                "the file has to end in .png or .svg"
            );
            let project = Project::open(&input.file, &input.size)?;
            let file = write(output, &project.render(is_svg, pixels)?)?;
            say(format_args!("wrote {}\n", file.display()))?;
            Ok(project.is_ok())
        }
        Command::Export {
            input,
            output,
            paper,
        } => {
            let project = Project::open(&input.file, &input.size)?;
            if !project.is_ok() {
                say(Report::new(&project))?;
                eprintln!("nothing was written, because the design has errors");
                return Ok(false);
            }
            for told in project.export(&output, paper.paper())? {
                say(told + "\n")?;
            }
            Ok(true)
        }
        Command::Mcp => mcp::serve().map(|()| true),
    }
}
