//! `task`: what a task gathered in the graph, its links, its Markdown report and its closing.

use anyhow::Result;
use clap::Subcommand;
use kg_core::KgError;
use kg_core::tasks::{Absorb, LinkRequest, Synthesis};
use kg_engine::WriteMeta;
use serde_json::{Value, json};

use super::{Ctx, WriteArgs, failed, print, read_object, split_list};

#[derive(Subcommand)]
pub enum Cmd {
    /// Tasks (tag task-<id>): dossier, links, report and closing with consolidation.
    #[command(alias = "tarefa")]
    Task {
        #[command(subcommand)]
        command: TaskCommand,
    },
}

#[derive(Subcommand)]
pub enum TaskCommand {
    /// Material to consolidate the task: nodes by type, absorption candidates, canvases and sources (read only).
    #[command(alias = "dossie")]
    Dossier {
        /// Task id (e.g. ie-582).
        id: String,
    },
    /// Markdown ready for a PR or ticket (read only).
    #[command(alias = "relatorio")]
    Report {
        id: String,
        /// Viewer base URL (default http://127.0.0.1:8765).
        #[arg(long)]
        base_url: Option<String>,
        /// Projects to aggregate (repeatable or comma separated; default: the current one).
        #[arg(long, alias = "projetos")]
        projects: Vec<String>,
        /// Prints the whole answer (data and Markdown) as JSON.
        #[arg(long, alias = "completo")]
        full: bool,
    },
    /// Links or unlinks nodes, canvases and specs to the task (idempotent; every error at once).
    #[command(alias = "vincular")]
    Link {
        id: String,
        /// Node ids to link (repeatable or comma separated).
        #[arg(long, alias = "no")]
        node: Vec<String>,
        #[arg(long)]
        canvas: Vec<String>,
        /// Current capability to link (e.g. grafo-conhecimento/modelo).
        #[arg(long)]
        spec: Vec<String>,
        #[arg(long, alias = "sem-no")]
        remove_node: Vec<String>,
        #[arg(long, alias = "sem-canvas")]
        remove_canvas: Vec<String>,
        #[arg(long, alias = "sem-spec")]
        remove_spec: Vec<String>,
        /// Shows the plan without writing (does not require an author).
        #[arg(long, alias = "simular")]
        dry_run: bool,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Closes the task: creates the syntheses and absorbs the nodes asked, atomically.
    #[command(alias = "encerrar")]
    Close {
        id: String,
        /// File ('-' = stdin) with {"syntheses": [{type, title, summary, details, sources}], "absorb": [ids or {id, synthesis}], "note"}; without it, closes without consolidating.
        #[arg(long, alias = "de-json")]
        from_json: Option<String>,
        /// Returns the report without writing (does not require an author).
        #[arg(long, alias = "simular")]
        dry_run: bool,
        #[command(flatten)]
        write: WriteArgs,
    },
}

/// The author, except in a dry run, which writes nothing and does not need one.
fn meta(ctx: &Ctx, write: &WriteArgs, dry_run: bool) -> Result<WriteMeta> {
    match ctx.meta(write) {
        Err(_) if dry_run => Ok(WriteMeta { task: None, note: write.note.clone(), ..Default::default() }),
        other => other,
    }
}

fn list_of(o: &serde_json::Map<String, Value>, names: &[&str]) -> Result<Vec<Value>> {
    match names.iter().find_map(|n| o.get(*n)) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(a)) => Ok(a.clone()),
        Some(_) => Err(KgError::invalid(format!("'{}' deve ser uma lista", names[0])).at(names[0]).into()),
    }
}

pub async fn run(ctx: &Ctx, cmd: Cmd) -> Result<()> {
    let Cmd::Task { command } = cmd;
    let p = ctx.project().await?;
    let kg = &ctx.kg;
    match command {
        TaskCommand::Dossier { id } => print(kg.task_dossier(&p, &id).await?),
        TaskCommand::Report { id, base_url, projects, full } => {
            let projects = match split_list(&projects) {
                v if v.is_empty() => vec![p],
                v => v,
            };
            let report = kg.task_report_multi(&projects, &id, base_url.as_deref()).await?;
            if full {
                print(report)
            } else {
                print!("{}", report["markdown"].as_str().unwrap_or_default());
                Ok(())
            }
        }
        TaskCommand::Link { id, node, canvas, spec, remove_node, remove_canvas, remove_spec, dry_run, write } => {
            let meta = meta(ctx, &write, dry_run)?;
            let remove = LinkRequest {
                nodes: split_list(&remove_node),
                canvases: split_list(&remove_canvas),
                specs: split_list(&remove_spec),
                remove: None,
            };
            let has_remove = !(remove.nodes.is_empty() && remove.canvases.is_empty() && remove.specs.is_empty());
            let request = LinkRequest {
                nodes: split_list(&node),
                canvases: split_list(&canvas),
                specs: split_list(&spec),
                remove: has_remove.then(|| Box::new(remove)),
            };
            match kg.task_link(&p, &id, &request, &meta, dry_run).await? {
                Ok(plan) => print(plan),
                Err(errors) => {
                    print(json!({"errors": errors}))?;
                    failed()
                }
            }
        }
        TaskCommand::Close { id, from_json, dry_run, write } => {
            let mut meta = meta(ctx, &write, dry_run)?;
            let request = match &from_json {
                Some(path) => read_object(path, "o pedido de encerramento")?,
                None => Default::default(),
            };
            meta.note = meta.note.or_else(|| request.get("note").or_else(|| request.get("nota")).and_then(|v| v.as_str().map(str::to_string)));
            let syntheses = list_of(&request, &["syntheses", "sinteses"])?
                .into_iter()
                .map(|v| serde_json::from_value::<Synthesis>(v).map_err(|e| KgError::invalid(e.to_string()).at("syntheses")))
                .collect::<Result<Vec<_>, _>>()?;
            let absorb = list_of(&request, &["absorb", "absorver"])?
                .into_iter()
                .map(|v| serde_json::from_value::<Absorb>(v).map_err(|e| KgError::invalid(e.to_string()).at("absorb")))
                .collect::<Result<Vec<_>, _>>()?;
            print(kg.task_close(&p, &id, syntheses, absorb, &meta, dry_run).await?)
        }
    }
}
