//! The seamwright command.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Context;
use clap::{Args, Parser, Subcommand};
use seamwright::{
    Answer, Brief, Checked, DxfFiles, Film, Job, Lists, Made, Page, PaperSize, Shop, Sizes, blocks,
    built_in, built_in_machine, built_in_machine_names, built_in_names, examples, guide, serve,
    write,
};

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
    /// Print the whole report as JSON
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

impl Input {
    /// Checks the design, and prints the report: only the findings when `lists` is `None`.
    fn check(&self, lists: Option<Lists>) -> anyhow::Result<Checked> {
        let job = Job {
            file: self.file.clone(),
            sizes: self.sizes.clone().into(),
            machine: self.machine.clone(),
        };
        let checked = job.check()?;
        for line in checked.printed() {
            eprintln!("{line}");
        }
        let report = &checked.report;
        say(&match lists {
            _ if self.json => serde_json::to_string_pretty(report)?,
            Some(lists) => Answer { report, lists }.to_string(),
            None => Brief(report).to_string(),
        })?;
        Ok(checked)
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
    /// List the example designs, or print one
    Examples {
        /// Such as pouch or skirt
        name: Option<String>,
    },
    /// Run a design file and report what is wrong with it
    Check {
        #[command(flatten)]
        input: Input,
        /// When to print the assumptions, the fabric, what to buy, the pieces, and the steps. auto:
        /// once there are no errors
        #[arg(long, value_enum, default_value_t, conflicts_with = "json")]
        lists: Lists,
    },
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
    /// Write the patterns as SVG, as a PDF for a home printer, and as JSON with the outlines for a script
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
        /// Also write DXF files, in millimeters at true size
        #[arg(long, value_enum)]
        dxf: Option<DxfFiles>,
    },
    /// Add up what several designs need: one shopping list, and one cutting layout for all of them
    Shop {
        /// The design files. Say in each with design(..., make = 2) how many are made
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// The size of those that have sizes. The base size otherwise
        #[arg(long)]
        size: Option<String>,
        #[command(flatten)]
        style: StyleChoice,
        /// Also write a PDF with the lists and the layout to this directory
        #[arg(short, long)]
        output: Option<PathBuf>,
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
        /// Only the pictures, which takes seconds. A film takes about 10 seconds for each step
        #[arg(long)]
        no_film: bool,
        /// The Blender program, when it is not on the PATH or in /Applications
        #[arg(long)]
        blender: Option<PathBuf>,
    },
    /// Serve these commands to an agent as MCP tools, over standard input and output
    Mcp {
        /// The Blender program, when it is not on the PATH or in /Applications
        #[arg(long)]
        blender: Option<PathBuf>,
    },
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

/// Prints a text. A reader that stops early, such as `head`, is no failure.
fn say(text: &str) -> anyhow::Result<()> {
    match writeln!(std::io::stdout(), "{text}") {
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        other => other.context("printing"),
    }
}

fn warn(notes: &[String]) {
    for note in notes {
        eprintln!("warning: {note}");
    }
}

/// True when no design has errors.
fn shop(
    files: &[PathBuf],
    size: Option<&String>,
    style: &str,
    output: Option<&Path>,
    paper: PaperSize,
) -> anyhow::Result<bool> {
    let mut checked = Vec::new();
    for file in files {
        let job = Job {
            file: file.clone(),
            sizes: Sizes::One(size.cloned()),
            machine: "home".to_owned(),
        };
        let one = job.check()?;
        if !one.report.ok {
            say(&format!("{}:\n{}", file.display(), Brief(&one.report)))?;
        }
        checked.push(one);
    }
    let all: Vec<&Checked> = checked.iter().collect();
    let Some(shop) = Shop::new(&all)? else {
        eprintln!("nothing was added up, because a design has errors");
        return Ok(false);
    };
    say(&shop.to_string())?;
    if let Some(output) = output {
        let Made { result, notes } = shop.export(style, paper, output)?;
        warn(&notes);
        eprintln!("wrote {}", result.display());
    }
    Ok(true)
}

/// True when the design has no errors.
fn run(command: Command) -> anyhow::Result<bool> {
    match command {
        Command::Guide { page } => say(guide(page))?,
        Command::Style { name } => {
            let text = built_in(&name).with_context(|| {
                let known = built_in_names().join(", ");
                format!("there is no style \"{name}\". The built-in ones are {known}")
            })?;
            say(text.trim_end())?;
        }
        Command::Machine { name } => {
            let text = built_in_machine(&name).with_context(|| {
                let known = built_in_machine_names().join(" and ");
                format!("there is no machine \"{name}\". There are {known}")
            })?;
            say(text.trim_end())?;
        }
        Command::Blocks { name } => say(&blocks(name.as_deref())?)?,
        Command::Examples { name } => say(&examples(name.as_deref())?)?,
        Command::Check { input, lists } => return Ok(input.check(Some(lists))?.report.ok),
        Command::Render {
            input,
            style,
            output,
            pixels,
        } => {
            let checked = input.check(None)?;
            if let Some(Made { result, notes }) = checked.render(&style.style, pixels)? {
                warn(&notes);
                write(&output, &result)?;
                eprintln!("wrote {}", output.display());
            } else {
                eprintln!("nothing to draw until the errors above are fixed");
            }
            return Ok(checked.report.ok);
        }
        Command::Export {
            input,
            style,
            output,
            paper,
            dxf,
        } => {
            let checked = input.check(None)?;
            let made = checked.export(&style.style, paper, dxf, &output)?;
            let Some(Made { result, notes }) = made else {
                eprintln!("nothing was exported, because the design has errors");
                return Ok(false);
            };
            warn(&notes);
            for file in result {
                eprintln!("wrote {}", file.display());
            }
        }
        Command::Shop {
            files,
            size,
            style,
            output,
            paper,
        } => {
            return shop(
                &files,
                size.as_ref(),
                &style.style,
                output.as_deref(),
                paper,
            );
        }
        Command::Film {
            input,
            output,
            no_film,
            blender,
        } => {
            let checked = input.check(None)?;
            let film = Film::new(blender, !no_film, &())?;
            let Some(Made { result, notes }) = checked.shoot(&film, &output)? else {
                eprintln!("nothing was drawn, because the design has errors");
                return Ok(false);
            };
            for note in &notes {
                eprintln!("{note}");
            }
            let names = result.iter().filter_map(|file| file.file_name());
            let names: Vec<String> = names.map(|n| n.to_string_lossy().into_owned()).collect();
            let is_step = |name: &&String| name.starts_with(|c: char| c.is_ascii_digit());
            let steps = names.iter().filter(is_step).count();
            eprintln!(
                "wrote a picture of each of the {steps} steps, {} to {}",
                names[steps..].join(", "),
                output.display()
            );
        }
        Command::Mcp { blender } => serve(blender)?,
    }
    Ok(true)
}
