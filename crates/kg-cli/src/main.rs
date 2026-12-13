use anyhow::{Context, Result};
use clap::Parser;
use kg_engine::Kg;
use kg_engine::harness::{
    HarnessEnv,
    setup::{SetupStore, StoredDatabase},
};
use kg_store::OpenOptions;
use std::{io::IsTerminal, path::Path};

mod commands;
mod install;
mod wizard;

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
    let setup_store = SetupStore::new(HarnessEnv::from_process());
    setup_store.recover()?;
    if let Command::Setup(commands::setup::Cmd::Wizard { web: false }) = &cli.command {
        return wizard::run(cli.database_url.as_deref()).await;
    }
    if let Command::Setup(commands::setup::Cmd::Wizard { web: true }) = &cli.command {
        return wizard::web(cli.project.clone()).await;
    }
    if let Command::Setup(cmd) = &cli.command {
        commands::setup::run(cmd, cli.database_url.clone(), cli.project.clone())?;
        if cmd.starts_wizard()
            && std::io::stdin().is_terminal()
            && std::io::stderr().is_terminal()
            && setup_store.read()?.is_none_or(|setup| !setup.complete)
        {
            wizard::run(cli.database_url.as_deref()).await?;
        }
        return Ok(());
    }
    let mut setup = if cli.database_url.is_none() {
        setup_store.read()?
    } else {
        None
    };
    let default_url = kg_store::default_url();
    let mut preopened = None;
    if let Command::Serve(commands::serve::Cmd::Serve { addr, web, .. }) = &cli.command
        && cli.database_url.is_none()
    {
        let first_use = if let Some(setup) = &setup {
            !setup.complete
        } else if let Some(path) = default_url.strip_prefix("sqlite:") {
            if Path::new(path).exists() {
                let store = kg_store::open(&default_url, OpenOptions::from_env())
                    .await
                    .context("opening database")?;
                // A migration or a previous CLI command may have created the default file.
                let empty = store
                    .list_projects()
                    .await
                    .context("listing projects")?
                    .is_empty();
                if !empty {
                    preopened = Some(store);
                }
                empty
            } else {
                true
            }
        } else {
            false
        };
        if first_use {
            wizard::bootstrap(
                cli.project.clone(),
                *addr,
                web.clone().unwrap_or_else(|| "apps/web/dist".into()),
            )
            .await?;
            setup = Some(
                setup_store
                    .read()?
                    .filter(|s| s.complete)
                    .context("configuração inicial ainda não concluída")?,
            );
        }
    }
    let saved = setup.and_then(|setup| {
        if setup.complete {
            Some(StoredDatabase {
                url: setup.database_url,
                token: setup.database_token,
            })
        } else {
            setup.active_database
        }
    });
    let mut options = OpenOptions::from_env();
    let url = if let Some(saved) = saved {
        options.auth_token = options.auth_token.or(saved.token);
        saved.url
    } else {
        cli.database_url.unwrap_or(default_url)
    };
    // hooks never break the agent session: a missing database yields the neutral output
    let neutral = cli.command.neutral_output();
    let opened = match preopened {
        Some(store) => Ok(store),
        None => kg_store::open(&url, options).await,
    };
    let store = match opened {
        Ok(s) => s,
        Err(e) => {
            if let Some(neutral) = neutral {
                if std::env::var("KG_DEBUG").is_ok() {
                    eprintln!("kg: opening database: {e}");
                }
                print!("{neutral}");
                return Ok(());
            }
            return Err(e).context("opening database");
        }
    };
    let ctx = Ctx {
        kg: Kg::new(store.clone()).with_env(),
        store,
        project: cli.project.clone(),
    };
    commands::run(&ctx, cli.command).await
}
