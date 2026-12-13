//! `serve`, `mcp` and `migrate`: the long-running surfaces and the schema upkeep.

use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Result;
use clap::Subcommand;

use super::{Ctx, print};

#[derive(Subcommand)]
pub enum Cmd {
    /// Serves the HTTP API and, when built, the PWA.
    #[command(alias = "servir")]
    Serve {
        #[arg(long, env = "KG_ADDR", default_value = "127.0.0.1:7420")]
        addr: SocketAddr,
        /// Directory with the built PWA (apps/web/dist).
        #[arg(long, env = "KG_WEB_DIR")]
        web: Option<PathBuf>,
        /// Original viewer assets for the read-only imported snapshot.
        #[arg(
            long,
            env = "KG_SNAPSHOT_VIEWER_DIR",
            default_value = "knowledge/viewer"
        )]
        snapshot_viewer: PathBuf,
    },
    /// MCP server over stdio (configure it in the agent harness).
    Mcp,
    /// Applies pending migrations and prints the backend.
    Migrate,
}

pub async fn run(ctx: &Ctx, cmd: Cmd) -> Result<()> {
    match cmd {
        Cmd::Serve {
            addr,
            web,
            snapshot_viewer,
        } => {
            let web = web.or_else(|| Some(PathBuf::from("apps/web/dist")));
            kg_server::serve(ctx.kg.clone(), addr, web, Some(snapshot_viewer), |a| {
                eprintln!("kg: http://{a} ({})", ctx.store.backend())
            })
            .await?;
        }
        Cmd::Mcp => {
            kg_mcp::Server::new(ctx.kg.clone(), std::env::current_dir()?)
                .run_stdio()
                .await?
        }
        Cmd::Migrate => print(
            serde_json::json!({"backend": ctx.store.backend(), "url": "[redacted]", "migrated": true}),
        )?,
    }
    Ok(())
}
