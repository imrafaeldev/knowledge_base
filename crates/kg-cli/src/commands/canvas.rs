//! `canvas`: the visual explanations linked to the graph.

use anyhow::Result;
use clap::{Args, Subcommand};
use kg_core::KgError;
use kg_engine::response;
use serde_json::{Value, json};

use super::{AuthorArgs, Ctx, ReadArgs, WriteArgs, extend, failed, print, put, read_json, read_object, split_list};

#[derive(Subcommand)]
pub enum Cmd {
    /// Canvases: visual explanations linked to the graph.
    Canvas {
        #[command(subcommand)]
        command: CanvasCommand,
    },
}

#[derive(Subcommand)]
pub enum CanvasCommand {
    /// Creates a canvas from a DSL document (JSON, never HTML).
    #[command(alias = "criar")]
    Create(CreateArgs),
    /// Patches a canvas that is still at the expected revision.
    #[command(alias = "atualizar")]
    Update(UpdateArgs),
    /// A canvas, whole or by section; --revision reads an earlier one.
    #[command(alias = "mostrar")]
    Show(ShowArgs),
    /// The canvases (by cited node or tag), with the summary of the snapshot index.
    #[command(alias = "listar")]
    List(ListArgs),
    /// Searchable text of every canvas (the corpus of the snapshot search).
    #[command(alias = "textos")]
    Texts,
    /// Structural diff between two revisions of a canvas.
    Diff {
        id: String,
        /// Initial revision (default: the one before the current).
        #[arg(long, alias = "de")]
        from: Option<u64>,
        /// Final revision (default: the current).
        #[arg(long, alias = "para")]
        to: Option<u64>,
    },
    /// Lexical search over the canvases.
    #[command(alias = "buscar")]
    Search {
        #[arg(required = true)]
        terms: Vec<String>,
        #[arg(long, alias = "limite", default_value_t = 20)]
        limit: usize,
    },
    /// Removes a canvas (and its revision snapshots) that is still at the expected revision.
    #[command(alias = "remover")]
    Remove {
        id: String,
        /// Expected revision (the current one).
        #[arg(long, alias = "revisao")]
        revision: u64,
        #[command(flatten)]
        author: AuthorArgs,
    },
    /// Validates a document or the stored canvases (exits 1 when one is invalid).
    #[command(alias = "validar")]
    Validate(ValidateArgs),
    /// Generates validated canvas blocks without writing.
    #[command(alias = "gerar")]
    Generate(GenerateArgs),
    /// Progress of a deep documentation collection.
    Deep { id: String },
    /// Exports a canvas or a section as Markdown.
    #[command(alias = "exportar")]
    Export {
        id: String,
        #[arg(long, alias = "formato", default_value = "md")]
        format: String,
        /// Section id (default: the whole canvas).
        #[arg(long, alias = "secao")]
        section: Option<String>,
        /// URL of the app used in the links (default http://127.0.0.1:7420/).
        #[arg(long)]
        base_url: Option<String>,
    },
    /// Marks outdated the canvases with a changed source or node, and relocates moved blocks.
    #[command(alias = "verificar")]
    Verify {
        /// Reports without writing.
        #[arg(long, alias = "simular")]
        dry_run: bool,
        #[command(flatten)]
        author: AuthorArgs,
    },
}

#[derive(Args)]
pub struct CreateArgs {
    /// JSON file with the document ('-' = stdin).
    #[arg(long, alias = "de-json")]
    from_json: String,
    /// Default: the slug of the title.
    #[arg(long)]
    id: Option<String>,
    /// Source joined to the document's: code:<repo>:<path>[:N-M] | doc:… | research:… | conversation:… (repeatable).
    #[arg(long = "source", alias = "fonte")]
    sources: Vec<String>,
    /// Node of the graph the canvas explains (repeatable or comma separated).
    #[arg(long = "node", alias = "no")]
    nodes: Vec<String>,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Args)]
pub struct UpdateArgs {
    id: String,
    /// Expected revision (the current one).
    #[arg(long, alias = "revisao")]
    revision: u64,
    /// JSON file with the patch: top fields replaced whole, null removes ('-' = stdin).
    #[arg(long, alias = "de-json")]
    from_json: Option<String>,
    /// Recomputes sources and nodes and returns the state to current.
    #[arg(long, alias = "revisar")]
    review: bool,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Args)]
pub struct ShowArgs {
    id: String,
    /// Only these sections, in the document's order (repeatable or comma separated).
    #[arg(long = "section", alias = "secao")]
    sections: Vec<String>,
    /// Earlier revision.
    #[arg(long, alias = "revisao")]
    revision: Option<u64>,
    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Args)]
pub struct ListArgs {
    /// Only the canvases citing this node.
    #[arg(long, alias = "no")]
    node: Option<String>,
    #[arg(long)]
    tag: Vec<String>,
    #[command(flatten)]
    read: ReadArgs,
}

#[derive(Args)]
pub struct ValidateArgs {
    /// Stored canvas (default: all of them, unless --from-json).
    id: Option<String>,
    /// Document to validate instead ('-' = stdin).
    #[arg(long, alias = "de-json")]
    from_json: Option<String>,
    /// Editorial warnings become errors (use before delivering).
    #[arg(long, alias = "estrito")]
    strict: bool,
    /// Only after the user confirms the secret the document carries.
    #[arg(long, alias = "segredo-confirmado")]
    secret_confirmed: bool,
}

#[derive(Args)]
pub struct GenerateArgs {
    /// nodes, relations, data, task-timeline or template (engine names: nos, relacoes, dados, linha-tempo-tarefa, modelo).
    generator: String,
    /// JSON file with the parameters ('-' = stdin); required by `data` (columns and rows).
    #[arg(long, alias = "de-json")]
    from_json: Option<String>,
    /// Prefix of the ids (default: the name of the generator).
    #[arg(long, alias = "prefixo")]
    prefix: Option<String>,
    /// Nodes (repeatable); with `relations`, the central node.
    #[arg(long = "node", alias = "no")]
    nodes: Vec<String>,
    /// relations: 1 or 2 hops.
    #[arg(long, alias = "profundidade")]
    depth: Option<u32>,
    /// task-timeline: task id.
    #[arg(long, alias = "tarefa")]
    task: Option<String>,
    /// template: id of the source canvas.
    #[arg(long)]
    canvas: Option<String>,
    /// data: unit of the values.
    #[arg(long, alias = "unidade")]
    unit: Option<String>,
    /// data: bars, lines or none (default bars).
    #[arg(long, alias = "grafico")]
    chart: Option<String>,
    /// Title of the generated blocks.
    #[arg(long, alias = "titulo")]
    title: Option<String>,
    /// nodes: includes the cards of the nodes.
    #[arg(long, alias = "cartoes")]
    cards: bool,
}

pub async fn run(ctx: &Ctx, cmd: Cmd) -> Result<()> {
    let Cmd::Canvas { command } = cmd;
    let kg = &ctx.kg;
    let p = ctx.project().await?;
    let p = p.as_str();
    match command {
        CanvasCommand::Create(a) => {
            let meta = ctx.meta(&a.write)?;
            let doc = read_json(&a.from_json)?;
            let sources: Vec<Value> = a.sources.iter().map(|s| json!(s)).collect();
            let w = kg
                .canvas_create_with(p, &doc, a.id.as_deref(), &meta, meta.secret_confirmed, &sources, &split_list(&a.nodes))
                .await?;
            let id = w.canvas["id"].as_str().unwrap_or_default().to_string();
            print(json!({"id": id, "revision": w.canvas["revisao"], "warnings": w.warnings, "url": canvas_url(p, &id)}))?
        }
        CanvasCommand::Update(a) => {
            let meta = ctx.meta(&a.write)?;
            let patch = match &a.from_json {
                Some(path) => Value::Object(read_object(path, "o patch")?),
                None => json!({}),
            };
            let w = kg
                .canvas_update(p, &a.id, &patch, Some(a.revision), a.review, &meta, meta.secret_confirmed)
                .await?;
            print(json!({"id": a.id, "revision": w.canvas["revisao"], "changed": w.changed, "warnings": w.warnings}))?
        }
        CanvasCommand::Show(a) => print(
            kg.read_canvas(
                p,
                &a.id,
                a.revision,
                &split_list(&a.sections),
                &a.read.options()?,
                std::env::var("KG_SESSION").ok().as_deref(),
            )
            .await?,
        )?,
        CanvasCommand::List(a) => {
            // the filters are the engine's; the summary is the one of the snapshot index
            let wanted: Vec<String> = kg
                .canvas_list(p, a.node.as_deref(), &split_list(&a.tag))
                .await?
                .into_iter()
                .map(|c| c.id)
                .collect();
            let (index, _) = kg_server::canvas_indexes(kg, p).await?;
            let items: Vec<Value> = index
                .into_iter()
                .filter(|c| c["id"].as_str().is_some_and(|id| wanted.iter().any(|w| w == id)))
                .collect();
            print(response::read_list(items, &a.read.options()?, kg.revision(p).await?)?)?
        }
        CanvasCommand::Texts => print(kg_server::canvas_indexes(kg, p).await?.1)?,
        CanvasCommand::Diff { id, from, to } => print(kg.canvas_diff(p, &id, from, to).await?)?,
        CanvasCommand::Search { terms, limit } => print(kg.canvas_search(p, &terms.join(" "), limit).await?)?,
        CanvasCommand::Remove { id, revision, author } => {
            let meta = ctx.author_meta(&author)?;
            let doc = kg.canvas_remove(p, &id, Some(revision), &meta).await?;
            print(json!({"removed": doc["id"], "revision": doc["revisao"]}))?
        }
        CanvasCommand::Validate(a) => {
            if let Some(path) = &a.from_json {
                let doc = read_json(path)?;
                let warnings = kg.canvas_validate(p, &doc, a.strict, a.id.as_deref(), a.secret_confirmed).await?;
                return print(json!({"valid": true, "warnings": warnings}));
            }
            let results = kg.canvas_validate_stored(p, a.id.as_deref(), a.strict).await?;
            let invalid = results.iter().any(|r| r["valid"] == json!(false));
            print(results)?;
            if invalid {
                return failed();
            }
        }
        CanvasCommand::Generate(a) => {
            let mut o = match &a.from_json {
                Some(path) => read_object(path, "os parâmetros")?,
                None => Default::default(),
            };
            let generator = match a.generator.as_str() {
                "nodes" => "nos",
                "relations" => "relacoes",
                "data" => "dados",
                "task-timeline" => "linha-tempo-tarefa",
                "template" => "modelo",
                other => other,
            };
            o.remove("generator");
            o.remove("gerador");
            o.insert("generator".into(), json!(generator));
            put(&mut o, "prefix", a.prefix);
            put(&mut o, "depth", a.depth);
            put(&mut o, "task", a.task);
            put(&mut o, "canvas", a.canvas);
            put(&mut o, "unit", a.unit);
            put(&mut o, "title", a.title);
            put(
                &mut o,
                "chart",
                a.chart.map(|c| match c.as_str() {
                    "bars" => "barras".to_string(),
                    "lines" => "linhas".to_string(),
                    "none" => "nenhum".to_string(),
                    _ => c,
                }),
            );
            let nodes = split_list(&a.nodes);
            if generator == "relacoes" {
                if nodes.len() > 1 {
                    return Err(KgError::invalid("'relations' aceita um único --node").at("node").into());
                }
                put(&mut o, "node", nodes.into_iter().next());
            } else {
                extend(&mut o, "nodes", nodes.into_iter().map(Value::from).collect());
            }
            if a.cards {
                o.insert("cards".into(), json!(true));
            }
            print(kg.canvas_generate(p, &Value::Object(o)).await?)?
        }
        CanvasCommand::Deep { id } => print(kg.canvas_deep(p, &id).await?)?,
        CanvasCommand::Export { id, format, section, base_url } => {
            let out = kg.canvas_export(p, &id, &format, section.as_deref(), base_url.as_deref()).await?;
            println!("{}", out["markdown"].as_str().unwrap_or_default().trim_end_matches('\n'));
        }
        CanvasCommand::Verify { dry_run, author } => {
            let by = ctx.author_meta(&author).ok().and_then(|m| m.by);
            print(kg.canvas_verify(p, by, dry_run).await?)?
        }
    }
    Ok(())
}

/// Where the app shows the canvas (`KG_APP_URL`, else the local server).
fn canvas_url(project: &str, id: &str) -> String {
    let base = std::env::var("KG_APP_URL")
        .ok()
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| kg_engine::viewer::DEFAULT_BASE.to_string());
    kg_engine::viewer::canvas_url(base.trim_end_matches('/'), project, id, None, false)
}
