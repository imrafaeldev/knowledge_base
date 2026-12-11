//! One module per command area. Each area owns a clap `Subcommand` enum and a
//! `run(ctx, cmd)`; the enums are combined by `#[command(flatten)]` in [`Command`], so a new
//! area is one `mod`, one variant and one arm in [`run`].

use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use clap::Subcommand;
use kg_core::KgError;
use kg_engine::{Kg, WriteMeta};
use kg_store::Store;

mod canvas;
mod changes;
mod config;
mod data;
mod graph;
mod hooks;
mod maintenance;
mod project;
mod query;
mod serve;
mod tasks;
mod ui;
pub(crate) mod setup;

/// What every command that touches the store receives.
pub struct Ctx {
    pub kg: Kg,
    pub store: Arc<dyn Store>,
    /// The database URL actually opened.
    pub url: String,
    /// The global `--project` (`--projeto`): when absent, the project of the working directory.
    pub project: Option<String>,
}

impl Ctx {
    /// The project the command acts on: `--project`, else the one of the working directory
    /// (`KG_PROJECT`, else the project whose root contains it, else the directory's name), the
    /// same rule the hooks use. `KG_PROJETO` is the legacy name of `KG_PROJECT`.
    pub async fn project(&self) -> Result<String> {
        if let Some(p) = &self.project {
            return Ok(p.clone());
        }
        if std::env::var("KG_PROJECT").map_or(true, |v| v.is_empty())
            && let Some(p) = env("KG_PROJETO")
        {
            return Ok(p);
        }
        Ok(self.kg.project_for_dir(&std::env::current_dir()?).await?)
    }

    /// Who writes: the options of the command, else `KG_AGENT` (legacy `KG_AGENTE`), `KG_SESSION`.
    /// A write without an author is refused, as in the MCP server.
    pub fn meta(&self, w: &WriteArgs) -> Result<WriteMeta> {
        let mut meta = self.author_meta(&w.author)?;
        meta.task = w.task.clone();
        meta.note = w.note.clone();
        meta.secret_confirmed = w.secret_confirmed;
        Ok(meta)
    }

    /// [`Ctx::meta`] for the commands that only say who writes.
    pub fn author_meta(&self, w: &AuthorArgs) -> Result<WriteMeta> {
        let by = w.by.clone().or_else(|| env("KG_AGENT")).or_else(|| env("KG_AGENTE"));
        if by.is_none() {
            return Err(KgError::new("AUTHOR_MISSING", "quem escreve não foi informado")
                .at("by")
                .hint("passe --by (apelido --por) ou defina KG_AGENT")
                .into());
        }
        Ok(WriteMeta {
            by,
            session: w.session.clone().or_else(|| env("KG_SESSION")).or_else(|| env("KG_SESSAO")),
            ..Default::default()
        })
    }
}

fn env(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|s| !s.is_empty())
}

/// Who writes: for commands that record an author and nothing else.
#[derive(clap::Args, Clone, Debug, Default)]
pub struct AuthorArgs {
    /// Who writes (default: $KG_AGENT; without either, the write is refused).
    #[arg(long, alias = "por")]
    pub by: Option<String>,
    /// Agent session id (default: $KG_SESSION).
    #[arg(long, alias = "sessao")]
    pub session: Option<String>,
}

/// Who writes and for which task: the options every write command shares.
#[derive(clap::Args, Clone, Debug, Default)]
pub struct WriteArgs {
    #[command(flatten)]
    pub author: AuthorArgs,
    /// Task the knowledge belongs to (tags the items task-<id>).
    #[arg(long, alias = "tarefa")]
    pub task: Option<String>,
    /// Short note recorded in the history.
    #[arg(long, alias = "nota")]
    pub note: Option<String>,
    /// Only after the user explicitly confirms this specific secret for this write.
    #[arg(long, alias = "segredo-confirmado")]
    pub secret_confirmed: bool,
}

/// The options of an economical read (`--fields`, `--format`, `--max-chars`, `--if-none-match`,
/// `--limit`, `--cursor`), on top of `kg_engine::response`.
#[derive(clap::Args, Clone, Debug, Default)]
pub struct ReadArgs {
    /// Only these top-level fields, plus the id and etag (repeatable or comma separated).
    #[arg(long, alias = "campos", value_delimiter = ',')]
    pub fields: Vec<String>,
    /// full or compact (no history or impressions).
    #[arg(long, alias = "formato")]
    pub format: Option<String>,
    /// Cuts details and block texts above N characters.
    #[arg(long, alias = "max-caracteres")]
    pub max_chars: Option<usize>,
    /// Etag already read: when nothing changed, only {unchanged: true, etag} comes back.
    #[arg(long, alias = "se-diferente-de")]
    pub if_none_match: Option<String>,
    /// Page size (the answer carries nextCursor when there is more).
    #[arg(long, alias = "limite")]
    pub limit: Option<usize>,
    /// nextCursor of the previous page.
    #[arg(long)]
    pub cursor: Option<String>,
}

impl ReadArgs {
    pub fn options(&self) -> Result<kg_engine::response::ReadOptions> {
        let format = match self.format.as_deref() {
            None | Some("full" | "completo") => kg_engine::response::Format::Full,
            Some("compact" | "compacto") => kg_engine::response::Format::Compact,
            Some(other) => {
                return Err(KgError::invalid(format!("formato desconhecido: {other:?} (full, compact)"))
                    .at("format")
                    .into());
            }
        };
        Ok(kg_engine::response::ReadOptions {
            fields: self.fields.clone(),
            format,
            max_chars: self.max_chars.filter(|n| *n > 0),
            if_none_match: self.if_none_match.clone(),
            limit: self.limit.filter(|n| *n > 0),
            cursor: self.cursor.clone(),
        })
    }
}

/// A verification that failed: the process exits with this code and prints nothing more (the
/// command already printed its report).
#[derive(Debug)]
pub struct Exit(pub i32);

impl std::fmt::Display for Exit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "exit {}", self.0)
    }
}

impl std::error::Error for Exit {}

/// Fails with exit code 1 (the check the command made did not pass).
pub fn failed() -> Result<()> {
    Err(Exit(1).into())
}

/// Text of a file, or of stdin for `-`.
pub fn read_text(path: &str) -> Result<String> {
    if path == "-" {
        let mut text = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut text)?;
        return Ok(text);
    }
    std::fs::read_to_string(path).with_context(|| format!("lendo {path}"))
}

/// JSON of a file, or of stdin for `-`.
pub fn read_json(path: &str) -> Result<serde_json::Value> {
    serde_json::from_str(&read_text(path)?)
        .map_err(|e| KgError::invalid(format!("JSON inválido em {path}: {e}")).at("from-json").into())
}

/// Comma separated values of repeatable options, flattened.
pub fn split_list(values: &[String]) -> Vec<String> {
    values
        .iter()
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .collect()
}

#[derive(Subcommand)]
pub enum Command {
    #[command(flatten)]
    Serve(serve::Cmd),
    #[command(flatten)]
    Project(project::Cmd),
    #[command(flatten)]
    Data(data::Cmd),
    #[command(flatten)]
    Query(query::Cmd),
    #[command(flatten)]
    Graph(graph::Cmd),
    #[command(flatten)]
    Canvas(canvas::Cmd),
    #[command(flatten)]
    Changes(changes::Cmd),
    #[command(flatten)]
    Config(config::Cmd),
    #[command(flatten)]
    Tasks(tasks::Cmd),
    #[command(flatten)]
    Ui(ui::Cmd),
    #[command(flatten)]
    Maintenance(maintenance::Cmd),
    #[command(flatten)]
    Hooks(hooks::Cmd),
    #[command(flatten)]
    Setup(setup::Cmd),
}

impl Command {
    /// Output to print when the store cannot be opened: hooks never break the agent session.
    pub fn neutral_output(&self) -> Option<String> {
        match self {
            Command::Hooks(c) => hooks::neutral_output(c),
            _ => None,
        }
    }
}

/// Runs a command that needs the store.
pub async fn run(ctx: &Ctx, cmd: Command) -> Result<()> {
    match cmd {
        Command::Serve(c) => serve::run(ctx, c).await,
        Command::Project(c) => project::run(ctx, c).await,
        Command::Data(c) => data::run(ctx, c).await,
        Command::Query(c) => query::run(ctx, c).await,
        Command::Graph(c) => graph::run(ctx, c).await,
        Command::Canvas(c) => canvas::run(ctx, c).await,
        Command::Changes(c) => changes::run(ctx, c).await,
        Command::Config(c) => config::run(ctx, c).await,
        Command::Tasks(c) => tasks::run(ctx, c).await,
        Command::Ui(c) => ui::run(c).await,
        Command::Maintenance(c) => maintenance::run(ctx, c).await,
        Command::Hooks(c) => hooks::run(ctx, c).await,
        Command::Setup(_) => unreachable!("setup commands run before the store is opened"),
    }
}

pub(crate) fn print(v: impl serde::Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(&v)?);
    Ok(())
}

pub(crate) fn abs(p: &Path) -> String {
    p.canonicalize()
        .unwrap_or_else(|_| p.to_path_buf())
        .display()
        .to_string()
}

/// `key=value` pairs of repeatable options.
pub fn key_values(pairs: &[String]) -> std::collections::BTreeMap<String, String> {
    pairs
        .iter()
        .map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            (k.trim().to_string(), v.trim().to_string())
        })
        .collect()
}

/// Short notation of sources (`code:repo:path[:N-M]`, `doc:…`, `research:…`, `conversation:…`;
/// the Portuguese kinds work too) as the JSON the engine reads.
pub fn sources_json(texts: &[String]) -> Result<Vec<serde_json::Value>> {
    texts
        .iter()
        .map(|t| {
            let source = kg_core::sources::parse_short(t).map_err(|e| e.at("source"))?;
            Ok(serde_json::to_value(source)?)
        })
        .collect()
}

/// A JSON object read from a file or stdin (`-`).
pub fn read_object(path: &str, what: &str) -> Result<serde_json::Map<String, serde_json::Value>> {
    match read_json(path)? {
        serde_json::Value::Object(o) => Ok(o),
        _ => Err(KgError::invalid(format!("{what} deve ser um objeto JSON")).at("from-json").into()),
    }
}

/// Sets `key` when the option was given.
pub fn put<T: serde::Serialize>(o: &mut serde_json::Map<String, serde_json::Value>, key: &str, value: Option<T>) {
    if let Some(v) = value {
        o.insert(key.into(), serde_json::json!(v));
    }
}

/// Appends `values` to the list at `key` (created when absent), keeping what the file had.
pub fn extend(o: &mut serde_json::Map<String, serde_json::Value>, key: &str, values: Vec<serde_json::Value>) {
    if values.is_empty() {
        return;
    }
    let slot = o.entry(key).or_insert_with(|| serde_json::json!([]));
    match slot {
        serde_json::Value::Array(list) => list.extend(values),
        other => *other = serde_json::Value::Array(values),
    }
}

/// An engine type out of the JSON the options built, a malformed field being an usage error.
pub fn typed<T: serde::de::DeserializeOwned>(o: serde_json::Map<String, serde_json::Value>) -> Result<T> {
    serde_json::from_value(serde_json::Value::Object(o))
        .map_err(|e| KgError::invalid(e.to_string()).into())
}
