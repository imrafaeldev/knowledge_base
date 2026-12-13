//! `install`, `uninstall` and `doctor`: they run before the store is opened (the doctor reports
//! whether the core answers, so it must work without it).

use std::path::PathBuf;

use anyhow::Result;
use clap::Subcommand;

use super::print;
use crate::install;

#[derive(Subcommand)]
pub enum Cmd {
    /// Registers the MCP server, skill, session hooks and opencode plugin in the agent hosts (with backups).
    #[command(alias = "instalar")]
    Install(Args),
    /// Removes what `kg install` added, keeping user and third-party entries.
    #[command(alias = "desinstalar")]
    Uninstall(Args),
    /// Checks the installation in every host and whether the core answers.
    #[command(alias = "doutor")]
    Doctor(Args),
    /// Configure the database and agent profiles without opening an existing store.
    Wizard {
        /// Open the protected local configuration panel.
        #[arg(long)]
        web: bool,
    },
}

#[derive(clap::Args)]
pub struct Args {
    /// Hosts, comma separated (claude, codex, cursor, opencode); default: the detected ones.
    #[arg(long, alias = "alvos", value_delimiter = ',')]
    targets: Vec<String>,
    /// Project directory: Claude's .mcp.json and project-level hooks instead of the user's.
    #[arg(long, alias = "projeto-dir")]
    project_dir: Option<PathBuf>,
    /// Replaces 'kg' entries and skills that belong to the user.
    #[arg(long, alias = "forcar")]
    force: bool,
    /// Reports without writing.
    #[arg(long, alias = "simular")]
    dry_run: bool,
}

impl Cmd {
    pub fn starts_wizard(&self) -> bool {
        matches!(self, Cmd::Install(args) if !args.dry_run)
    }
}

/// `project` is the global `--project`: the data project the MCP server serves (KG_PROJECT);
/// default: decided by the directory the agent runs in.
pub fn run(cmd: &Cmd, database_url: Option<String>, project: Option<String>) -> Result<()> {
    let (Cmd::Install(a) | Cmd::Uninstall(a) | Cmd::Doctor(a)) = cmd else {
        unreachable!("wizard runs asynchronously before setup commands");
    };
    let options = install::Options {
        targets: a.targets.clone(),
        project_dir: a.project_dir.clone(),
        project,
        database_url,
        force: a.force,
        dry_run: a.dry_run,
        binary: std::env::current_exe()?.canonicalize()?,
        dirs: None,
        hooks_off: std::env::var("KG_HOOKS").as_deref() == Ok("0"),
    };
    print(match cmd {
        Cmd::Install(_) => install::install(&options)?,
        Cmd::Uninstall(_) => install::uninstall(&options)?,
        Cmd::Doctor(_) => install::doctor(&options)?,
        Cmd::Wizard { .. } => unreachable!(),
    })
}
