//! Commands the agent hosts call: `hook`, `about` and `nothing-to-record`.

use std::path::PathBuf;

use anyhow::{Result, bail};
use clap::Subcommand;

use super::{Ctx, print};

#[derive(Subcommand)]
pub enum Cmd {
    /// Session event of an agent host (JSON on stdin; called by the hooks and the opencode plugin).
    /// Never fails: on any problem it prints the neutral output.
    Hook {
        /// start, edit, stop or compact (legacy: inicio, editou, parada, compactar)
        event: String,
        #[arg(long)]
        host: String,
    },
    /// Knowledge citing a file; with --hook, reads a Claude Code tool event on stdin and injects context.
    #[command(alias = "sobre")]
    About {
        path: Option<PathBuf>,
        /// Line range N-M.
        #[arg(long, alias = "linhas")]
        lines: Option<String>,
        #[arg(long)]
        hook: bool,
    },
    /// Declares that the session left no new knowledge (satisfies the stop check).
    #[command(alias = "nada-a-registrar")]
    NothingToRecord {
        /// Why nothing was recorded (up to 280 characters).
        #[arg(long, alias = "motivo")]
        reason: String,
        /// Session host (claude, codex, opencode).
        #[arg(long)]
        host: Option<String>,
        /// Session id at the host (default: $KG_SESSION).
        #[arg(long, alias = "sessao")]
        session: Option<String>,
    },
}

/// What a hook prints when the database is missing: nothing that could break the session.
pub fn neutral_output(cmd: &Cmd) -> Option<String> {
    match cmd {
        Cmd::Hook { host, .. } => Some(kg_engine::hooks::neutral(host)),
        Cmd::About { hook: true, .. } => Some(String::new()),
        _ => None,
    }
}

pub async fn run(ctx: &Ctx, cmd: Cmd) -> Result<()> {
    let kg = &ctx.kg;
    match cmd {
        Cmd::Hook { event, host } => {
            let mut input = String::new();
            let _ = std::io::Read::read_to_string(&mut std::io::stdin(), &mut input);
            let value: serde_json::Value =
                serde_json::from_str(&input).unwrap_or_else(|_| serde_json::json!({}));
            let cwd = std::env::current_dir().unwrap_or_default();
            print!("{}", kg.hook(&host, &event, &value, &cwd).await);
        }
        Cmd::About { path, lines, hook } => {
            let cwd = std::env::current_dir()?;
            if hook {
                let mut input = String::new();
                let _ = std::io::Read::read_to_string(&mut std::io::stdin(), &mut input);
                print!("{}", kg.about_hook(&input, &cwd).await);
            } else {
                let Some(path) = path else {
                    bail!("give the file path (or --hook)")
                };
                let project = ctx.project().await?;
                let range = kg_core::sources::parse_optional_lines(lines.as_deref())?;
                let file = if path.is_absolute() {
                    path.clone()
                } else {
                    cwd.join(&path)
                };
                print(kg.about_path(&project, &file, range).await?)?
            }
        }
        Cmd::NothingToRecord {
            reason,
            host,
            session,
        } => {
            let project = ctx.project().await?;
            let by = std::env::var("KG_AGENT").ok().or_else(|| std::env::var("KG_AGENTE").ok());
            print(
                kg.nothing_to_record(
                    &project,
                    &reason,
                    by,
                    host,
                    session.or_else(|| std::env::var("KG_SESSION").ok()).or_else(|| std::env::var("KG_SESSAO").ok()),
                )
                .await?,
            )?
        }
    }
    Ok(())
}
