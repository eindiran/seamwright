//! The commands as MCP tools. A design with errors is a result: a tool error means that the tool could not
//! work.

use std::path::{Path, PathBuf};

use anyhow::ensure;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::schemars::JsonSchema;
use rmcp::{ServerHandler, ServiceExt, tool, tool_handler, tool_router};
use serde::Deserialize;

use crate::PaperName;
use crate::project::Project;
use crate::report::Report;

const INSTRUCTIONS: &str = "\
Parametric CAD for sewing. A design is a program in the seamwright language, which the seamwright skill \
describes. Write the file with your own tools. After every change, call check_design and fix the first error. \
plan_steps proposes an order for the steps. Then look at the picture of render_design. export_design writes the patterns. Every path is absolute. \
Tell the user what the design assumes, and that nobody has sewn it yet.";

/// Designs nest their calls, and the main thread of a program has as much.
const STACK_BYTES: usize = 8 << 20;

struct Server {
    tool_router: ToolRouter<Self>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "rmcp::schemars")]
struct DesignRequest {
    /// Absolute path of the design file.
    file: PathBuf,
    /// Only this size of a design that has several.
    size: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(crate = "rmcp::schemars")]
struct ExportRequest {
    /// Absolute path of the design file.
    file: PathBuf,
    /// Only this size of a design that has several.
    size: Option<String>,
    /// Absolute path of the folder to write to.
    output_dir: PathBuf,
    #[serde(default)]
    paper: PaperName,
}

fn open(file: &Path, size: Option<&String>) -> anyhow::Result<Project> {
    ensure!(
        file.is_absolute(),
        "\"{}\" is not an absolute path",
        file.display()
    );
    Project::open(file, size.map_or(&[], std::slice::from_ref))
}

/// Runs a tool on a thread of its own, so that the server answers meanwhile.
async fn work(
    tool: impl FnOnce() -> anyhow::Result<Vec<ContentBlock>> + Send + 'static,
) -> CallToolResult {
    let failed = |reason: String| CallToolResult::error(vec![ContentBlock::text(reason)]);
    match tokio::task::spawn_blocking(tool).await {
        Ok(Ok(content)) => CallToolResult::success(content),
        Ok(Err(error)) => failed(format!("{error:#}")),
        Err(error) => failed(format!("seamwright failed, which is a bug: {error}")),
    }
}

#[tool_router]
impl Server {
    #[tool(
        description = "Compile a design file, and report errors and warnings with their line and a fix. Without errors, also what to cut, how to sew it, and what the design assumes.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn check_design(&self, Parameters(request): Parameters<DesignRequest>) -> CallToolResult {
        work(move || {
            let report = Report::new(&open(&request.file, request.size.as_ref())?);
            Ok(vec![ContentBlock::text(report.to_string())])
        })
        .await
    }

    #[tool(
        description = "Propose an order for the steps of a design file, with as few errors, warnings, and hard steps as possible, and with the steps that it lacks: seams, hems, turns, and closings. It changes no file: write the steps that you accept yourself.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn plan_steps(&self, Parameters(request): Parameters<DesignRequest>) -> CallToolResult {
        work(move || {
            let told = open(&request.file, request.size.as_ref())?.plan()?;
            Ok(vec![ContentBlock::text(told)])
        })
        .await
    }

    #[tool(
        description = "Draw the patterns of a design file, also when it has errors, in its smallest size unless you name one. Look at the picture: a design that checks as right can still have the wrong shape.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn render_design(
        &self,
        Parameters(request): Parameters<DesignRequest>,
    ) -> CallToolResult {
        work(move || {
            let png = open(&request.file, request.size.as_ref())?.render(false, 1600)?;
            Ok(vec![ContentBlock::image(STANDARD.encode(png), "image/png")])
        })
        .await
    }

    #[tool(
        description = "Write a PDF with the steps and the patterns at true size, the patterns on large sheets for a print shop as a PDF and an SVG, and a DXF for each part, for every size of a design without errors.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn export_design(
        &self,
        Parameters(request): Parameters<ExportRequest>,
    ) -> CallToolResult {
        work(move || {
            ensure!(
                request.output_dir.is_absolute(),
                "output_dir is not an absolute path"
            );
            let project = open(&request.file, request.size.as_ref())?;
            ensure!(
                project.is_ok(),
                "nothing was written, because the design has errors\n{}",
                Report::new(&project)
            );
            let told = project.export(&request.output_dir, request.paper.paper())?;
            Ok(vec![ContentBlock::text(told.join("\n"))])
        })
        .await
    }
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

/// Serves until the client goes away.
pub fn serve() -> anyhow::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_stack_size(STACK_BYTES)
        .enable_all()
        .build()?;
    let server = Server {
        tool_router: Server::tool_router(),
    };
    let result = runtime.block_on(async {
        server
            .serve(rmcp::transport::stdio())
            .await?
            .waiting()
            .await?;
        anyhow::Ok(())
    });
    // Reading the input cannot be interrupted, so nothing waits for it.
    runtime.shutdown_background();
    result
}
