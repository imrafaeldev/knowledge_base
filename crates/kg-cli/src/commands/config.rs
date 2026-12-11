//! `config`: models and efforts per harness (local to the machine), their application to the
//! harness (agents and commands, with backup) and the local panel.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use clap::{Args, Subcommand};
use kg_engine::harness::adapters::{Adapters, Scope};
use kg_engine::harness::config::{ConfigStore, SaveRequest};
use kg_engine::harness::texts::Texts;
use kg_engine::harness::{HARNESSES, HarnessEnv, capabilities, panel};
use kg_server::config_panel::{PanelOptions, serve};
use serde_json::{Map, Value, json};

use super::{Ctx, failed, print};

#[derive(Subcommand)]
pub enum Cmd {
    /// Models and efforts per harness (local to the machine).
    #[command(alias = "configurar")]
    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },
}

/// The directory of the project in the harness (default: the project's root, else the cwd).
#[derive(Args, Clone)]
pub struct Where {
    /// Project directory in the harness.
    #[arg(long, alias = "diretorio")]
    directory: Option<PathBuf>,
}

#[derive(Args, Clone)]
pub struct Target {
    /// codex, claude or opencode.
    #[arg(long)]
    harness: String,
    /// user (alias usuario) or project (alias projeto).
    #[arg(long, alias = "escopo", default_value = "user")]
    scope: String,
    #[command(flatten)]
    at: Where,
}

#[derive(Subcommand)]
pub enum ConfigCommand {
    /// Opens the local panel in the browser (reuses the one that answers, else starts it).
    #[command(alias = "abrir")]
    Open {
        /// Only prints the address.
        #[arg(long, alias = "sem-navegador")]
        no_browser: bool,
        #[command(flatten)]
        at: Where,
    },
    /// Serves the panel on loopback until it stays idle.
    #[command(alias = "painel")]
    Panel {
        /// 0 picks a free port.
        #[arg(long, alias = "porta", default_value_t = 0)]
        port: u16,
        /// 127.0.0.1, localhost or ::1.
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        /// Shuts down after N seconds without requests.
        #[arg(long, alias = "ocioso", default_value_t = panel::IDLE_SECONDS)]
        idle: u64,
        #[command(flatten)]
        at: Where,
    },
    /// Profiles, escalation policy, parallelism and project overrides.
    #[command(alias = "mostrar")]
    Show {
        /// Also the applied situation of this harness.
        #[arg(long)]
        harness: Option<String>,
    },
    /// What each installed harness supports (providers, models, efforts, delegation).
    #[command(alias = "capacidades")]
    Capabilities {
        #[arg(long)]
        harness: Option<String>,
        #[command(flatten)]
        at: Where,
    },
    /// Sets the profile of a role.
    #[command(alias = "definir")]
    Set {
        #[arg(long)]
        harness: String,
        /// simples, medio, alto, complexo or orquestrador.
        #[arg(long, alias = "papel")]
        role: String,
        #[arg(long, alias = "provedor")]
        provider: String,
        #[arg(long, alias = "modelo")]
        model: String,
        #[arg(long, alias = "esforco")]
        effort: Option<String>,
        /// Valid only for the project.
        #[arg(long = "override")]
        project_override: bool,
        /// The revision you loaded; another one is a conflict.
        #[arg(long, alias = "revisao")]
        revision: Option<i64>,
        #[command(flatten)]
        at: Where,
    },
    /// Removes the profile of a role.
    #[command(alias = "remover")]
    Remove {
        #[arg(long)]
        harness: String,
        #[arg(long, alias = "papel")]
        role: String,
        #[arg(long = "override")]
        project_override: bool,
        #[arg(long, alias = "revisao")]
        revision: Option<i64>,
        #[command(flatten)]
        at: Where,
    },
    /// Escalation policy and parallelism of the orchestration.
    #[command(alias = "politica")]
    Policy {
        /// yes (alias sim) or no (alias nao).
        #[arg(long, alias = "escalonar")]
        escalate: Option<String>,
        #[arg(long, alias = "max-tentativas")]
        max_attempts: Option<i64>,
        #[arg(long, alias = "max-promocoes")]
        max_promotions: Option<i64>,
        #[arg(long, alias = "paralelismo")]
        parallelism: Option<i64>,
        #[arg(long, alias = "revisao")]
        revision: Option<i64>,
        #[command(flatten)]
        at: Where,
    },
    /// Shows what `apply` would change, file by file, without writing.
    Preview {
        #[command(flatten)]
        target: Target,
    },
    /// Writes the agents and commands of the harness (with backup).
    #[command(alias = "aplicar")]
    Apply {
        #[command(flatten)]
        target: Target,
        /// Hash of the preview, to refuse when something changed.
        #[arg(long, alias = "plano")]
        plan: Option<String>,
        #[arg(long, alias = "forcar")]
        force: bool,
    },
    /// Undoes the last application.
    #[command(alias = "reverter")]
    Revert {
        #[command(flatten)]
        target: Target,
        #[arg(long, alias = "forcar")]
        force: bool,
    },
    /// Restores an interrupted application.
    #[command(alias = "recuperar")]
    Recover,
    /// Situation of the applied configuration (exits 1 on divergence).
    #[command(alias = "doutor")]
    Doctor {
        #[command(flatten)]
        at: Where,
    },
}

fn adapters() -> Adapters {
    Adapters::new(HarnessEnv::from_process(), Texts::bundled())
}

fn scope(text: &str) -> Result<Scope> {
    Ok(Scope::parse(match text {
        "user" => "usuario",
        "project" => "projeto",
        other => other,
    })?)
}

async fn directory(ctx: &Ctx, project: &str, at: &Where) -> Result<PathBuf> {
    match &at.directory {
        Some(d) => Ok(d.canonicalize().unwrap_or_else(|_| d.clone())),
        None => Ok(ctx.kg.root(project).await?),
    }
}

pub async fn run(ctx: &Ctx, cmd: Cmd) -> Result<()> {
    let Cmd::Config { command } = cmd;
    let p = ctx.project().await?;
    match command {
        ConfigCommand::Open { no_browser, at } => {
            let dir = directory(ctx, &p, &at).await?;
            let program = std::env::current_exe()?;
            print(panel::open(&adapters(), &p, &dir, !no_browser, &panel::process_launcher(program))?)
        }
        ConfigCommand::Panel { port, host, idle, at } => {
            let dir = directory(ctx, &p, &at).await?;
            let mut options = PanelOptions::new(p, dir);
            options.host = host;
            options.port = port;
            options.idle = Duration::from_secs(idle);
            serve(Arc::new(adapters()), options).await?;
            Ok(())
        }
        ConfigCommand::Show { harness } => print(ctx.kg.config_show(&p, harness.as_deref()).await?),
        ConfigCommand::Capabilities { harness, at } => {
            let dir = directory(ctx, &p, &at).await?;
            let env = HarnessEnv::from_process();
            let targets: Vec<&str> = match &harness {
                Some(h) => vec![h.as_str()],
                None => HARNESSES.to_vec(),
            };
            let mut out = Map::new();
            for h in targets {
                out.insert(h.into(), serde_json::to_value(capabilities::discover(&env, h, Some(&dir), true)?)?);
            }
            print(out)
        }
        ConfigCommand::Set { harness, role, provider, model, effort, project_override, revision, at } => {
            let dir = directory(ctx, &p, &at).await?;
            let entry = json!({"provedor": provider, "modelo": model, "esforco": effort.unwrap_or_default()});
            save_role(&p, &harness, &role, entry, project_override, revision, dir)
        }
        ConfigCommand::Remove { harness, role, project_override, revision, at } => {
            let dir = directory(ctx, &p, &at).await?;
            save_role(&p, &harness, &role, Value::Null, project_override, revision, dir)
        }
        ConfigCommand::Policy { escalate, max_attempts, max_promotions, parallelism, revision, at } => {
            let dir = directory(ctx, &p, &at).await?;
            let mut escalation = Map::new();
            if let Some(e) = escalate {
                let enabled = match e.as_str() {
                    "yes" | "sim" => true,
                    "no" | "nao" => false,
                    other => {
                        return Err(kg_core::KgError::invalid(format!("--escalate: use yes ou no, não {other:?}"))
                            .at("escalate")
                            .into());
                    }
                };
                escalation.insert("habilitado".into(), json!(enabled));
            }
            if let Some(n) = max_attempts {
                escalation.insert("maxTentativas".into(), json!(n));
            }
            if let Some(n) = max_promotions {
                escalation.insert("maxPromocoes".into(), json!(n));
            }
            let store = ConfigStore::new(HarnessEnv::from_process());
            store.save(&SaveRequest {
                harness: "claude".into(),
                revision,
                directory: Some(dir),
                escalation: (!escalation.is_empty()).then(|| Value::Object(escalation)),
                parallelism: parallelism.map(|n| json!(n)),
                ..Default::default()
            })?;
            let shown = store.show(Some(&p))?;
            print(json!({
                "revisao": shown["revisao"],
                "escalonamento": shown["escalonamento"],
                "paralelismo": shown["paralelismo"],
            }))
        }
        ConfigCommand::Preview { target } => {
            let dir = directory(ctx, &p, &target.at).await?;
            print(adapters().preview(&target.harness, Some(&p), scope(&target.scope)?, Some(&dir))?)
        }
        ConfigCommand::Apply { target, plan, force } => {
            let dir = directory(ctx, &p, &target.at).await?;
            print(adapters().apply(&target.harness, Some(&p), scope(&target.scope)?, Some(&dir), plan.as_deref(), force)?)
        }
        ConfigCommand::Revert { target, force } => {
            let dir = directory(ctx, &p, &target.at).await?;
            print(adapters().revert(&target.harness, scope(&target.scope)?, Some(&dir), force)?)
        }
        ConfigCommand::Recover => print(json!({"recuperado": adapters().recover_locked()?})),
        ConfigCommand::Doctor { at } => {
            let dir = directory(ctx, &p, &at).await?;
            let adapters = adapters();
            let mut report = Vec::new();
            for harness in HARNESSES {
                for scope in [Scope::User, Scope::Project] {
                    report.push(adapters.status(harness, scope, Some(&dir), Some(&p))?);
                }
            }
            let divergent = report.iter().any(|s| !s.problems.is_empty());
            print(&report)?;
            if divergent { failed() } else { Ok(()) }
        }
    }
}

fn save_role(
    project: &str,
    harness: &str,
    role: &str,
    entry: Value,
    project_override: bool,
    revision: Option<i64>,
    directory: PathBuf,
) -> Result<()> {
    let store = ConfigStore::new(HarnessEnv::from_process());
    let result = store.save(&SaveRequest {
        harness: harness.into(),
        roles: Some(json!({ role: entry })),
        project: project_override.then(|| project.to_string()),
        revision,
        directory: Some(directory),
        ..Default::default()
    })?;
    print(result)
}
