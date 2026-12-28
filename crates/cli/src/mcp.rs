//! The MCP server: what the command does, as tools for an agent over standard input and output.
//!
//! A design with errors is a result. A tool error means that a tool could not do what it is for.
//! Work runs on threads of its own, so the server answers while Blender draws. One film is made at a
//! time, and Blender stops when the client cancels the call or goes away.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, ensure};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolResult, ContentBlock, Implementation, ProgressNotificationParam, ServerCapabilities,
    ServerConfig,
};
use rmcp::schemars::JsonSchema;
use rmcp::service::RequestContext;
use rmcp::{RoleServer, ServerHandler, ServiceExt, tool, tool_handler, tool_router};
use serde::Deserialize;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::Mutex;

use crate::job::write;
use crate::{
    Answer, Brief, Checked, DxfFiles, Film, Job, Lists, Made, Memory, Page, PaperSize, Progress,
    Shop, Sizes, Watch, blocks, built_in, built_in_machine, built_in_machine_names, built_in_names,
    examples, guide,
};

/// The pages of the guide are also for a shell, and name the commands.
const TOOLS: &str = "\
The commands of this page are tools here: `seamwright check` is check_design, `render` render_design, \
`export` export_design, `shop` shop_for_designs, `film` film_design, and `guide` read_guide. \
read_built_in has what `blocks`, `examples`, `style`, and `machine` print.";

const INSTRUCTIONS: &str = "\
Sewing CAD. A design is a file in Starlark (Python syntax) that says what the pieces are, how they \
join, in which order they are sewn, and what has to be true of the finished product. You write the \
file with your own file tools, and these tools check it, draw it, and make patterns to print.

1. Before the first design, read_guide. It has the whole language, and its other pages cover trims, \
sizes, blocks, and what is hard to sew. read_built_in has whole designs to start from.
2. check_design after every change. It names the line of each error, and mostly a fix. Without \
errors it lists the steps: read whether they can be done in that order.
3. render_design and look at the picture: a design without errors can still have the wrong shape.
4. film_design shows the work after each step, and the finished product. Look at finished.png and at \
the steps that turn, close, or stuff the work.
5. export_design writes the patterns for a printer. shop_for_designs adds up what several designs need.

Where the guide names a command such as `seamwright check`, use the tool. Every path is absolute. \
Put the assumptions of a check to the user: they are numbers that you chose. \
Nobody has sewn what a check calls right, so tell the user to try it in cheap fabric first.";

/// The stack of a thread. Designs nest their calls, and the main thread of a program has as much.
const STACK_BYTES: usize = 8 << 20;
/// How long a call waits for its turn before it says so.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long the server waits at its end for Blender to stop.
const FAREWELL: Duration = Duration::from_secs(3);

#[derive(Clone)]
struct Server {
    blender: Option<PathBuf>,
    memory: Arc<Memory>,
    /// Held while a film is made.
    films: Arc<Mutex<()>>,
    tool_router: ToolRouter<Self>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "rmcp::schemars")]
struct GuideRequest {
    #[serde(default)]
    page: Page,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(crate = "rmcp::schemars")]
enum BuiltIn {
    /// A whole design, to learn from or to start with
    Example,
    /// Functions that make parts of a design, to load or to copy
    Blocks,
    /// The colors, fonts, and boxes of the patterns, to start a style file from
    Style,
    /// A sewing machine's measures, to start a machine file from
    Machine,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "rmcp::schemars")]
struct BuiltInRequest {
    kind: BuiltIn,
    /// Which one. Leave it out for a list.
    name: Option<String>,
}

/// A request of a tool that reads a design: what all of them take, and what this one takes as well.
/// With `flatten` for the shared part, serde would ignore a parameter that does not exist.
macro_rules! design_request {
    ($name:ident { $($own:tt)* }) => {
        #[derive(Debug, Deserialize, JsonSchema)]
        #[serde(deny_unknown_fields)]
        #[schemars(crate = "rmcp::schemars")]
        struct $name {
            /// Absolute path of the design file, which ends in .star.
            file: PathBuf,
            /// Only these sizes of a design that has several, such as M. All of them otherwise.
            #[serde(default)]
            sizes: Vec<String>,
            /// The sewing machine that the steps are rated for: home, industrial, or the absolute
            /// path of a machine file.
            #[serde(default = "home")]
            machine: String,
            $($own)*
        }

        impl $name {
            fn check(&self, memory: &Memory) -> anyhow::Result<Arc<Checked>> {
                check(&self.file, self.sizes.clone().into(), &self.machine, memory)
            }
        }
    };
}

design_request!(CheckRequest {
    /// When to add the assumptions, the fabric, what to buy, the pieces to cut, and the steps to
    /// sew: auto adds them once the design has no errors. Take never to check a change to a design
    /// whose lists you have read, and always to read them in spite of an error.
    #[serde(default)]
    lists: Lists,
    /// The whole report as JSON, which also has the numbers of requirements that are met.
    #[serde(default)]
    json: bool,
});

design_request!(RenderRequest {
    /// studio, mono, blueprint, or the absolute path of a style file.
    #[serde(default = "studio")]
    style: String,
    /// Pixels along the longer side.
    #[serde(default = "pixels")]
    #[schemars(range(min = 100, max = 8000))]
    pixels: u16,
});

design_request!(ExportRequest {
    /// Absolute path of the directory to write to. It is made when it does not exist.
    output_dir: PathBuf,
    /// studio, mono, blueprint, or the absolute path of a style file.
    #[serde(default = "studio")]
    style: String,
    /// The paper of the PDF.
    #[serde(default)]
    paper: PaperSize,
    /// Also write DXF files, in millimeters at true size: parts for a cutting service, garment for a
    /// garment CAD program.
    dxf: Option<DxfFiles>,
    /// Also write a picture of the patterns, as a PNG.
    #[serde(default)]
    picture: bool,
});

design_request!(FilmRequest {
    /// Absolute path of a directory for this film alone. Files of an earlier film are replaced.
    output_dir: PathBuf,
    /// Also make steps.mp4, which takes about 10 seconds for each step. The pictures alone take 5 to 30
    /// seconds in all.
    #[serde(default)]
    film: bool,
});

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "rmcp::schemars")]
struct ShopRequest {
    /// Absolute paths of the design files. design(..., make = 2) in a file says how many are made.
    files: Vec<PathBuf>,
    /// The sizes to make of those that have sizes, such as S, M, and L. The base size otherwise.
    #[serde(default)]
    sizes: Vec<String>,
    /// Absolute path of a directory to write a PDF with the lists and the cutting layout to.
    output_dir: Option<PathBuf>,
    /// studio, mono, blueprint, or the absolute path of a style file.
    #[serde(default = "studio")]
    style: String,
    /// The paper of the PDF.
    #[serde(default)]
    paper: PaperSize,
}

fn home() -> String {
    "home".to_owned()
}

fn studio() -> String {
    "studio".to_owned()
}

fn pixels() -> u16 {
    1600
}

fn absolute(path: &Path) -> anyhow::Result<()> {
    ensure!(
        path.is_absolute(),
        "\"{}\" is not an absolute path",
        path.display()
    );
    Ok(())
}

/// Checks a name of something built in, or the path of a file.
fn known_or_absolute(name_or_file: &str, known: &[&str]) -> anyhow::Result<()> {
    let is_known = known.contains(&name_or_file);
    ensure!(
        is_known || Path::new(name_or_file).is_absolute(),
        "\"{name_or_file}\" is not one of {}, and not an absolute path",
        known.join(", ")
    );
    Ok(())
}

fn check(
    file: &Path,
    sizes: Sizes,
    machine: &str,
    memory: &Memory,
) -> anyhow::Result<Arc<Checked>> {
    absolute(file)?;
    known_or_absolute(machine, &built_in_machine_names())?;
    let job = Job {
        file: file.to_owned(),
        sizes,
        machine: machine.to_owned(),
    };
    memory.check(&job)
}

/// The findings, what the design printed, and what the author should hear about the output.
fn findings(checked: &Checked, notes: &[String], file: &Path) -> String {
    let mut out = printed(checked);
    out.extend(notes.iter().map(|note| format!("note: {note}")));
    out.push(Brief(&checked.report).to_string());
    short(&out.join("\n"), file)
}

fn printed(checked: &Checked) -> Vec<String> {
    let lines = checked.printed().into_iter();
    lines.map(|line| format!("printed: {line}")).collect()
}

fn text(text: impl Into<String>) -> CallToolResult {
    CallToolResult::success(vec![ContentBlock::text(text)])
}

fn with_picture(text: String, png: &[u8]) -> CallToolResult {
    let picture = ContentBlock::image(STANDARD.encode(png), "image/png");
    CallToolResult::success(vec![ContentBlock::text(text), picture])
}

fn failed(reason: impl Into<String>) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(reason)])
}

/// The client that waits for a film. It hears of the progress when it asked for that.
struct Listener {
    context: RequestContext<RoleServer>,
    /// The protocol wants a number that grows with every message, also while nothing gets done.
    last: std::sync::Mutex<(usize, u32)>,
    runtime: tokio::runtime::Handle,
}

impl Listener {
    /// Has to be called from the runtime.
    fn new(context: &RequestContext<RoleServer>) -> Self {
        Self {
            context: context.clone(),
            last: std::sync::Mutex::default(),
            runtime: tokio::runtime::Handle::current(),
        }
    }

    async fn waits(&self) {
        let progress = Progress {
            done: 0,
            total: None,
            doing: "waiting for another film",
        };
        self.send(&progress).await;
    }

    async fn send(&self, progress: &Progress) {
        let Some(token) = self.context.meta.get_progress_token() else {
            return;
        };
        let count = {
            let mut last = self.last.lock().expect("nothing fails while it is held");
            let again = if last.0 == progress.done {
                last.1 + 1
            } else {
                0
            };
            *last = (progress.done, again);
            // Less than the next whole number, however often it is told.
            let part = f64::from(again) / f64::from(again + 1);
            #[expect(
                clippy::cast_precision_loss,
                reason = "a film has some thousand frames"
            )]
            let done = progress.done as f64;
            done + part
        };
        let mut told = ProgressNotificationParam::new(token, count).with_message(progress.doing);
        #[expect(
            clippy::cast_precision_loss,
            reason = "a film has some thousand frames"
        )]
        if let Some(total) = progress.total {
            told = told.with_total(total as f64);
        }
        let _ = self.context.peer.notify_progress(told).await; // The client may be gone.
    }
}

impl Watch for Listener {
    fn is_stopped(&self) -> bool {
        self.context.ct.is_cancelled()
    }

    fn tell(&self, progress: &Progress) {
        self.runtime.block_on(self.send(progress));
    }
}

/// Runs a tool on a thread of its own.
async fn work(
    tool: impl FnOnce() -> anyhow::Result<CallToolResult> + Send + 'static,
) -> CallToolResult {
    match tokio::task::spawn_blocking(tool).await {
        Ok(Ok(result)) => result,
        Ok(Err(error)) => failed(format!("{error:#}")),
        Err(error) => failed(format!(
            "seamwright itself failed, which is a bug in it: {error}"
        )),
    }
}

#[tool_router]
impl Server {
    #[tool(
        description = "How to write a design. The page `design` has the whole language and one whole design: read it before writing a design file. The others: `trims` (straps, elastic, zips, bows, stuffing, things to buy), `sizes` (one design in several sizes), `blocks` (parts to use again), and `making` (which steps are difficult or impossible to sew).",
        annotations(
            title = "Read the guide",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    fn read_guide(Parameters(GuideRequest { page }): Parameters<GuideRequest>) -> CallToolResult {
        text(format!("{TOOLS}\n\n{}", guide(page)))
    }

    #[tool(
        description = "What comes with seamwright: whole designs as examples, blocks of parts to load into a design, styles for the look of the patterns, and sewing machines. `kind` says which of the four, and is required. Without `name` it lists what there is of that kind, and with one it returns the text.",
        annotations(
            title = "Read what is built in",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    fn read_built_in(
        Parameters(BuiltInRequest { kind, name }): Parameters<BuiltInRequest>,
    ) -> CallToolResult {
        let name = name.as_deref();
        let found = match kind {
            BuiltIn::Example => examples(name),
            BuiltIn::Blocks => blocks(name),
            BuiltIn::Style => profile("style", name, &built_in_names(), built_in),
            BuiltIn::Machine => {
                profile("machine", name, &built_in_machine_names(), built_in_machine)
            }
        };
        found.map_or_else(|error| failed(format!("{error:#}")), text)
    }

    #[tool(
        description = "Run a design file and report what is wrong with it: errors and warnings with their line and a fix, and the values that were solved. Once there are no errors, also the steps that are difficult to sew, the assumptions, the fabric and things to buy, the pieces to cut, and the sewing instructions. Call it after every change to the file.",
        annotations(
            title = "Check a design",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn check_design(&self, request: Parameters<CheckRequest>) -> CallToolResult {
        let request = request.0;
        let memory = Arc::clone(&self.memory);
        work(move || {
            let checked = request.check(&memory)?;
            let mut out = printed(&checked);
            let (report, lists) = (&checked.report, request.lists);
            out.push(if request.json {
                serde_json::to_string(report)?
            } else {
                Answer { report, lists }.to_string()
            });
            Ok(text(short(&out.join("\n"), &request.file)))
        })
        .await
    }

    #[tool(
        description = "Draw the pattern pieces of a design and return the picture, also when the design has errors. Look at it: a design that checks as right can still have the wrong shape.",
        annotations(
            title = "Draw the patterns",
            read_only_hint = true,
            open_world_hint = false
        )
    )]
    async fn render_design(&self, request: Parameters<RenderRequest>) -> CallToolResult {
        let request = request.0;
        let memory = Arc::clone(&self.memory);
        work(move || {
            known_or_absolute(&request.style, &built_in_names())?;
            let pixels = request.pixels;
            ensure!(
                (100..=8000).contains(&pixels),
                "pixels has to be from 100 to 8000, and is {pixels}"
            );
            let checked = request.check(&memory)?;
            let Some(Made { result, notes }) = checked.render(&request.style, pixels)? else {
                let found = findings(&checked, &[], &request.file);
                return Ok(failed(format!(
                    "there is nothing to draw until these errors are fixed:\n{found}"
                )));
            };
            let said = findings(&checked, &notes, &request.file);
            Ok(with_picture(said, &result))
        })
        .await
    }

    #[tool(
        description = "Write the patterns of a design without errors: an SVG at true size, and a PDF whose pages a home printer prints at true size and that starts with the lists and the instructions. A JSON file has the outlines, edges, and marks in millimeters, for a script. Returns the paths.",
        annotations(
            title = "Write the patterns to print",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn export_design(&self, request: Parameters<ExportRequest>) -> CallToolResult {
        let request = request.0;
        let memory = Arc::clone(&self.memory);
        work(move || {
            absolute(&request.output_dir)?;
            known_or_absolute(&request.style, &built_in_names())?;
            let checked = request.check(&memory)?;
            let made = checked.export(
                &request.style,
                request.paper,
                request.dxf,
                &request.output_dir,
            )?;
            let Some(Made { result, notes }) = made else {
                return Ok(has_errors(&checked, &request.file));
            };
            let mut files = result;
            if request.picture
                && let Some(drawn) = checked.render(&request.style, pixels())?
            {
                let file = files[0].with_extension("png");
                write(&file, &drawn.result)?;
                files.push(file);
            }
            let files = files.iter().map(|file| format!("wrote {}", file.display()));
            let files = files.collect::<Vec<_>>().join("\n");
            let said = findings(&checked, &notes, &request.file);
            Ok(text(format!("{said}\n{files}")))
        })
        .await
    }

    #[tool(
        description = "Add up what several designs without errors need, such as the covers of one bed: how much of each fabric when their pieces share it, what else to buy, and all pieces to cut. With output_dir it also writes a PDF with these lists and one cutting layout for each fabric. The patterns and steps of each design come from export_design.",
        annotations(
            title = "Shop for several designs",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn shop_for_designs(&self, request: Parameters<ShopRequest>) -> CallToolResult {
        let request = request.0;
        let memory = Arc::clone(&self.memory);
        work(move || {
            ensure!(
                !request.files.is_empty(),
                "files needs at least one design file"
            );
            known_or_absolute(&request.style, &built_in_names())?;
            if let Some(output) = &request.output_dir {
                absolute(output)?;
            }
            let mut checked = Vec::new();
            for file in &request.files {
                let one = check(file, Sizes::Known(request.sizes.clone()), "home", &memory)?;
                if !one.report.ok {
                    return Ok(has_errors(&one, file));
                }
                checked.push(one);
            }
            let all: Vec<&Checked> = checked.iter().map(|c| &**c).collect();
            let shop = Shop::new(&all, &request.sizes)?.context("a design has errors")?;
            let mut said = shop.to_string();
            if let Some(output) = &request.output_dir {
                let Made { result, notes } = shop.export(&request.style, request.paper, output)?;
                for note in notes {
                    said = format!("{said}\nnote: {note}");
                }
                said = format!("{said}\nwrote {}", result.display());
            }
            Ok(text(said))
        })
        .await
    }

    #[tool(
        description = "Show how a design without errors is sewn, in `output_dir`, which is required: a picture of the work after each step (01.png, 02.png, ...; turning is shown on its way, and 05-between.png shows what the seam of step 5 covers), finished.png, side.png and above.png of work that stands, and with `film` also steps.mp4. Returns finished.png and names the files. Read the pictures of the steps from the directory. Needs Blender.",
        annotations(
            title = "Show the steps",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn film_design(
        &self,
        request: Parameters<FilmRequest>,
        context: RequestContext<RoleServer>,
    ) -> CallToolResult {
        let request = request.0;
        let memory = Arc::clone(&self.memory);
        let blender = self.blender.clone();
        let listener = Listener::new(&context);
        let begin = Instant::now();
        let turn = loop {
            let turn = Arc::clone(&self.films).lock_owned();
            match tokio::time::timeout(PATIENCE, turn).await {
                Ok(turn) => break turn,
                Err(_) => listener.waits().await,
            }
        };
        let waited = begin.elapsed();
        work(move || {
            let _turn = turn;
            absolute(&request.output_dir)?;
            let checked = request.check(&memory)?;
            let film = Film::new(blender, request.film, &listener)?;
            film.waited.set(waited);
            let Some(Made { result, notes }) = checked.shoot(&film, &request.output_dir)? else {
                return Ok(has_errors(&checked, &request.file));
            };
            let finished = request.output_dir.join("finished.png");
            let picture = std::fs::read(&finished)
                .with_context(|| format!("reading {}", finished.display()))?;
            let names = result.iter().filter_map(|file| file.file_name());
            let names: Vec<_> = names.map(|name| name.to_string_lossy()).collect();
            let said = format!(
                "{}\nwrote to {}: {}",
                findings(&checked, &notes, &request.file),
                request.output_dir.display(),
                names.join(", ")
            );
            Ok(with_picture(said, &picture))
        })
        .await
    }
}

fn has_errors(checked: &Checked, file: &Path) -> CallToolResult {
    let found = findings(checked, &[], file);
    failed(format!(
        "nothing was written, because the design has errors:\n{found}"
    ))
}

/// A text that names the design file and its blocks without their folder, which the caller knows.
fn short(text: &str, file: &Path) -> String {
    match file.parent() {
        Some(folder) if folder != Path::new("/") => {
            text.replace(&format!("{}/", folder.display()), "")
        }
        _ => text.to_owned(),
    }
}

/// The names of the profiles of a kind, or the text of one.
fn profile(
    kind: &str,
    name: Option<&str>,
    known: &[&str],
    find: impl Fn(&str) -> Option<&'static str>,
) -> anyhow::Result<String> {
    let Some(name) = name else {
        return Ok(known.join("\n"));
    };
    let found = find(name).with_context(|| {
        let known = known.join(", ");
        format!("there is no {kind} \"{name}\". The built-in ones are {known}")
    })?;
    Ok(found.trim_end().to_owned())
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "the macro writes the functions"
)]
#[tool_handler(router = self.tool_router)]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("seamwright", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }
}

/// Serves until the client goes away. `blender` is the program, or `None` to look for it.
pub fn serve(blender: Option<PathBuf>) -> anyhow::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_stack_size(STACK_BYTES)
        .enable_all()
        .build()?;
    let films = Arc::new(Mutex::new(()));
    let server = Server {
        blender,
        memory: Arc::default(),
        films: Arc::clone(&films),
        tool_router: Server::tool_router(),
    };
    let result = runtime.block_on(async {
        let (mut interrupt, mut end) = (
            signal(SignalKind::interrupt())?,
            signal(SignalKind::terminate())?,
        );
        let service = server.serve(rmcp::transport::stdio()).await?;
        let stop = service.cancellation_token();
        let mut running = std::pin::pin!(service.waiting());
        tokio::select! {
            done = &mut running => { done?; }
            _ = interrupt.recv() => stop.cancel(),
            _ = end.recv() => stop.cancel(),
        }
        // A film that is still made sees that its call is canceled, and stops Blender.
        let _ = tokio::time::timeout(FAREWELL, films.lock()).await; // Blender may hang.
        anyhow::Ok(())
    });
    // Reading the input cannot be interrupted, so nothing waits for it.
    runtime.shutdown_background();
    result
}
