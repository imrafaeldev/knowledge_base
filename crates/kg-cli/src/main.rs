use anyhow::{Context, Result};
use clap::Parser;
use kg_engine::Kg;
use kg_store::OpenOptions;

mod commands;
mod install;

use commands::{Command, Ctx};

#[derive(Parser)]
#[command(
    name = "kg",
    version,
    about = "Knowledge graph for agents: MCP server, HTTP API and tools"
)]
struct Cli {
    /// Database URL: sqlite:<path>, libsql://<db>.turso.io (token in KG_DATABASE_TOKEN), postgres://…
    #[arg(long, env = "KG_DATABASE_URL", global = true)]
    database_url: Option<String>,
    /// Project to act on (default: the one of the working directory, as the hooks decide).
    #[arg(long, alias = "projeto", global = true)]
    project: Option<String>,
    /// Accepted and ignored: the output is JSON (indented) unless the command's product is text.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    match run().await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            if let Some(exit) = e.downcast_ref::<commands::Exit>() {
                return std::process::ExitCode::from(exit.0 as u8);
            }
            // an engine error keeps its code, path and hint: agents read it as JSON
            match e.downcast_ref::<kg_core::KgError>() {
                Some(kg) => eprintln!("{}", serde_json::to_string(kg).unwrap_or_else(|_| kg.to_string())),
                None => eprintln!("kg: {e:#}"),
            }
            std::process::ExitCode::from(1)
        }
    }
}

async fn run() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("KG_LOG")
                .unwrap_or_else(|_| "warn,kg=info".into()),
        )
        // stdout belongs to the MCP protocol
        .with_writer(std::io::stderr)
        .init();
    let cli = Cli::parse();
    if let Command::Setup(cmd) = &cli.command {
        return commands::setup::run(cmd, cli.database_url.clone(), cli.project.clone());
    }
    let url = cli
        .database_url
        .clone()
        .unwrap_or_else(kg_store::default_url);
    // hooks never break the agent session: a missing database yields the neutral output
    let neutral = cli.command.neutral_output();
    let store = match kg_store::open(&url, OpenOptions::from_env()).await {
        Ok(s) => s,
        Err(e) => {
            if let Some(neutral) = neutral {
                if std::env::var("KG_DEBUG").is_ok() {
                    eprintln!("kg: opening {url}: {e}");
                }
                print!("{neutral}");
                return Ok(());
            }
            return Err(e).with_context(|| format!("opening {url}"));
        }
    };
    let ctx = Ctx {
        kg: Kg::new(store.clone()).with_env(),
        store,
        url,
        project: cli.project.clone(),
    };
    commands::run(&ctx, cli.command).await
}

#[cfg(test)]
mod tests {
    use clap::{CommandFactory, Parser};

    use super::*;

    #[test]
    fn command_tree_is_valid_and_areas_do_not_collide() {
        Cli::command().debug_assert();
    }

    #[test]
    fn every_area_parses() {
        for args in [
            &["kg", "serve", "--addr", "127.0.0.1:0"][..],
            &["kg", "mcp"],
            &["kg", "migrate"],
            &["kg", "project", "list"],
            &["kg", "import", "data", "--dry-run"],
            &["kg", "export", "out"],
            &["kg", "search", "q", "--mode", "hybrid"],
            &["kg", "semantics", "status"],
            &["kg", "--project", "p", "pending"],
            &["kg", "hook", "start", "--host", "claude"],
            &["kg", "about", "--hook"],
            &["kg", "nothing-to-record", "--reason", "typo"],
            &["kg", "install", "--dry-run", "--targets", "claude,codex"],
            &["kg", "doctor"],
        ] {
            Cli::try_parse_from(args).unwrap_or_else(|e| panic!("{args:?}: {e}"));
        }
    }

    #[test]
    fn only_hooks_have_a_neutral_output() {
        let neutral = |args: &[&str]| Cli::try_parse_from(args).unwrap().command.neutral_output();
        assert_eq!(neutral(&["kg", "about", "--hook"]), Some(String::new()));
        assert!(neutral(&["kg", "hook", "start", "--host", "claude"]).is_some());
        assert!(neutral(&["kg", "pending"]).is_none());
        assert!(neutral(&["kg", "about", "x.rs"]).is_none());
    }
}
