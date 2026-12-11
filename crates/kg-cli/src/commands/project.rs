//! `project list|create|set-root`.

use std::path::PathBuf;

use anyhow::Result;
use clap::Subcommand;

use super::{Ctx, abs, print};

#[derive(Subcommand)]
pub enum Cmd {
    /// Projects.
    #[command(alias = "projetos")]
    Project {
        #[command(subcommand)]
        command: ProjectCommand,
    },
}

#[derive(Subcommand)]
pub enum ProjectCommand {
    #[command(alias = "listar")]
    List,
    #[command(alias = "criar")]
    Create {
        name: String,
        /// Directory that local sources resolve against on this machine.
        #[arg(long, alias = "raiz")]
        root: Option<PathBuf>,
    },
    #[command(alias = "raiz")]
    SetRoot {
        name: String,
        root: Option<PathBuf>,
    },
}

pub async fn run(ctx: &Ctx, cmd: Cmd) -> Result<()> {
    let Cmd::Project { command } = cmd;
    let kg = &ctx.kg;
    match command {
        ProjectCommand::List => print(kg.projects().await?)?,
        ProjectCommand::Create { name, root } => print(
            kg.create_project(&name, root.as_deref().map(abs).as_deref(), None)
                .await?,
        )?,
        ProjectCommand::SetRoot { name, root } => {
            kg.project(&name).await?;
            ctx.store
                .set_root(&name, root.as_deref().map(abs).as_deref())
                .await?;
            print(kg.project(&name).await?)?
        }
    }
    Ok(())
}
