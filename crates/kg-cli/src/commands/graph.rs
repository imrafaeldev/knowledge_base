//! Writes to the graph: `add-node`, `update-node`, `link`, `retype`, `revalidate`, `record`,
//! `merge`, `synonyms`, `measure` and `metrics`.

use anyhow::Result;
use clap::{Args, Subcommand};
use kg_core::ops::{NewEdge, NewNode, NodePatch};
use kg_core::{KgError, ReviewResult};
use kg_engine::BatchOperation;
use serde_json::{Value, json};

use super::{Ctx, WriteArgs, extend, failed, key_values, print, put, read_object, read_text, sources_json, split_list, typed};

#[derive(Subcommand)]
pub enum Cmd {
    /// Creates a node (needs title, summary and at least one source).
    #[command(alias = "adicionar-no")]
    AddNode(AddNodeArgs),
    /// Updates a node: content changes count as a review and make dependents suspect.
    #[command(alias = "atualizar-no")]
    UpdateNode(UpdateNodeArgs),
    /// Creates or updates an edge from → to.
    #[command(alias = "ligar")]
    Link(LinkArgs),
    /// Changes the type of an edge.
    #[command(alias = "retipar")]
    Retype {
        /// Edge id: <from>|<type>|<to>.
        id: String,
        /// New relation type.
        #[arg(long = "type", alias = "tipo")]
        kind: String,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Records a review of a node or edge.
    #[command(alias = "revalidar")]
    Revalidate {
        id: String,
        /// unchanged (consolidates), changed (demotes; dependents become suspect) or invalid (obsolete).
        #[arg(long, alias = "resultado")]
        result: String,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Atomic batch of writes from a JSON file (all or nothing; up to 100 operations).
    #[command(alias = "registrar")]
    Record {
        /// JSON with {operations: [...]} ('-' = stdin).
        #[arg(long, alias = "de-json")]
        from_json: String,
        /// Validates and answers without writing.
        #[arg(long, alias = "simular")]
        dry_run: bool,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Merges a duplicate node into another (the duplicate becomes obsolete, pointing at the kept one).
    #[command(alias = "fundir")]
    Merge {
        /// Node that stays.
        keep: String,
        /// Duplicate that becomes obsolete.
        absorb: String,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Synonym groups of the project: list, add or remove.
    #[command(alias = "sinonimos")]
    Synonyms {
        /// list, add or remove (legacy: listar, adicionar, remover).
        action: String,
        /// Terms of the group (add: 2 to 12; remove: one term finds the group).
        group: Vec<String>,
    },
    /// Records a measurement on a node.
    #[command(alias = "medir")]
    Measure(MeasureArgs),
    /// Metric catalog every measurement draws from.
    #[command(alias = "metricas")]
    Metrics {
        #[command(subcommand)]
        action: MetricsAction,
    },
}

#[derive(Args)]
pub struct AddNodeArgs {
    /// Node type.
    #[arg(long = "type", alias = "tipo")]
    kind: Option<String>,
    /// Default: <type>:<slug of the title>.
    #[arg(long)]
    id: Option<String>,
    #[arg(long, alias = "titulo")]
    title: Option<String>,
    /// Up to the schema's maximum, self-sufficient.
    #[arg(long, alias = "resumo")]
    summary: Option<String>,
    /// Markdown.
    #[arg(long, alias = "detalhes")]
    details: Option<String>,
    /// Reads the details from a file ('-' = stdin).
    #[arg(long, alias = "detalhes-arquivo")]
    details_file: Option<String>,
    #[arg(long)]
    tag: Vec<String>,
    /// Alias of the node (repeatable).
    #[arg(long = "alias", alias = "apelido")]
    alias_of: Vec<String>,
    /// Domain id of the schema's vocabulary.
    #[arg(long, alias = "dominio")]
    domain: Option<String>,
    /// Source: code:<repo>:<path>[:N-M] | doc:<path|url> | research:<url|ref> | conversation:<ref>.
    #[arg(long = "source", alias = "fonte")]
    sources: Vec<String>,
    /// JSON file with the fields ('-' = stdin).
    #[arg(long, alias = "de-json")]
    from_json: Option<String>,
    /// Explicitly without domain.
    #[arg(long, alias = "sem-dominio")]
    no_domain: bool,
    /// Node this one is not a duplicate of (repeatable).
    #[arg(long, alias = "distinto-de")]
    distinct_from: Vec<String>,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Args)]
pub struct UpdateNodeArgs {
    id: String,
    #[arg(long, alias = "titulo")]
    title: Option<String>,
    #[arg(long, alias = "resumo")]
    summary: Option<String>,
    #[arg(long, alias = "detalhes")]
    details: Option<String>,
    #[arg(long, alias = "detalhes-arquivo")]
    details_file: Option<String>,
    /// Tag to add (repeatable).
    #[arg(long)]
    tag: Vec<String>,
    #[arg(long = "remove-tag", alias = "remover-tag")]
    remove_tag: Vec<String>,
    /// Source to add (see add-node).
    #[arg(long = "source", alias = "fonte")]
    sources: Vec<String>,
    /// Source to remove.
    #[arg(long = "remove-source", alias = "remover-fonte")]
    remove_sources: Vec<String>,
    #[arg(long, alias = "dominio")]
    domain: Option<String>,
    /// Removes the domain (explicit choice).
    #[arg(long, alias = "sem-dominio")]
    no_domain: bool,
    /// Alias to add (does not review).
    #[arg(long = "alias", alias = "apelido")]
    alias_of: Vec<String>,
    #[arg(long = "remove-alias", alias = "remover-apelido")]
    remove_alias: Vec<String>,
    #[arg(long, alias = "distinto-de")]
    distinct_from: Vec<String>,
    /// JSON file with the fields of the patch ('-' = stdin).
    #[arg(long, alias = "de-json")]
    from_json: Option<String>,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Args)]
pub struct LinkArgs {
    from: String,
    /// Relation type.
    kind: String,
    to: String,
    /// Why and how they relate.
    #[arg(long, alias = "descricao")]
    description: String,
    /// 0 to 1 (default 0.5).
    #[arg(long, alias = "proximidade")]
    proximity: Option<f64>,
    #[arg(long = "source", alias = "fonte")]
    sources: Vec<String>,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Args)]
pub struct MeasureArgs {
    /// Node that carries the measurement.
    node: String,
    /// Metric id of the catalog.
    #[arg(long, alias = "metrica")]
    metric: String,
    /// Measured number.
    #[arg(long, alias = "valor")]
    value: f64,
    /// ISO date of the measurement.
    #[arg(long = "at", alias = "em")]
    at: String,
    /// Where it was measured (ci, local...).
    #[arg(long, alias = "ambiente")]
    environment: String,
    /// Source of the measurement (code:…, doc:…, research:…, conversation:…).
    #[arg(long, alias = "fonte")]
    source: String,
    /// Node measured (default: the carrying node).
    #[arg(long, alias = "alvo")]
    target: Option<String>,
    /// Unit (default: the metric's).
    #[arg(long, alias = "unidade")]
    unit: Option<String>,
    /// Condition key=value (repeatable; part of the idempotency key).
    #[arg(long = "condition", alias = "condicao")]
    conditions: Vec<String>,
    #[command(flatten)]
    write: WriteArgs,
}

#[derive(Subcommand)]
pub enum MetricsAction {
    /// Lists the catalog.
    #[command(alias = "listar")]
    List,
    /// Declares a metric.
    #[command(alias = "adicionar")]
    Add {
        /// Kebab-case id.
        id: String,
        #[arg(long, alias = "nome")]
        name: String,
        #[arg(long, alias = "unidade")]
        unit: String,
        /// lower-better or higher-better (legacy: menor-melhor, maior-melhor).
        #[arg(long, alias = "sentido")]
        direction: String,
    },
}

fn details(inline: Option<String>, file: Option<String>) -> Result<Option<String>> {
    match file {
        Some(path) => Ok(Some(read_text(&path)?)),
        None => Ok(inline),
    }
}

pub async fn run(ctx: &Ctx, cmd: Cmd) -> Result<()> {
    let kg = &ctx.kg;
    let p = ctx.project().await?;
    let p = p.as_str();
    match cmd {
        Cmd::AddNode(a) => {
            let meta = ctx.meta(&a.write)?;
            let mut o = match &a.from_json {
                Some(path) => read_object(path, "o nó")?,
                None => Default::default(),
            };
            put(&mut o, "type", a.kind);
            put(&mut o, "id", a.id);
            put(&mut o, "title", a.title);
            put(&mut o, "summary", a.summary);
            put(&mut o, "details", details(a.details, a.details_file)?);
            put(&mut o, "domain", a.domain);
            put(&mut o, "note", meta.note.clone());
            if a.no_domain {
                o.insert("noDomain".into(), json!(true));
            }
            extend(&mut o, "tags", split_list(&a.tag).into_iter().map(Value::from).collect());
            extend(&mut o, "aliases", a.alias_of.into_iter().map(Value::from).collect());
            extend(&mut o, "distinctFrom", split_list(&a.distinct_from).into_iter().map(Value::from).collect());
            extend(&mut o, "sources", sources_json(&a.sources)?);
            let node: NewNode = typed(o)?;
            print(kg.add_node_with_report(p, node, &meta).await?)?
        }
        Cmd::UpdateNode(a) => {
            let meta = ctx.meta(&a.write)?;
            let mut o = match &a.from_json {
                Some(path) => read_object(path, "o patch")?,
                None => Default::default(),
            };
            o.remove("id");
            put(&mut o, "title", a.title);
            put(&mut o, "summary", a.summary);
            put(&mut o, "details", details(a.details, a.details_file)?);
            put(&mut o, "domain", a.domain);
            put(&mut o, "note", meta.note.clone());
            if a.no_domain {
                o.insert("removeDomain".into(), json!(true));
            }
            extend(&mut o, "tags", split_list(&a.tag).into_iter().map(Value::from).collect());
            extend(&mut o, "removeTags", split_list(&a.remove_tag).into_iter().map(Value::from).collect());
            extend(&mut o, "aliases", a.alias_of.into_iter().map(Value::from).collect());
            extend(&mut o, "removeAliases", a.remove_alias.into_iter().map(Value::from).collect());
            extend(&mut o, "distinctFrom", split_list(&a.distinct_from).into_iter().map(Value::from).collect());
            extend(&mut o, "sources", sources_json(&a.sources)?);
            extend(&mut o, "removeSources", sources_json(&a.remove_sources)?);
            let patch: NodePatch = typed(o)?;
            print(kg.update_node(p, &a.id, patch, &meta).await?)?
        }
        Cmd::Link(a) => {
            let meta = ctx.meta(&a.write)?;
            let mut o = serde_json::Map::new();
            o.insert("from".into(), json!(a.from));
            o.insert("type".into(), json!(a.kind));
            o.insert("to".into(), json!(a.to));
            o.insert("description".into(), json!(a.description));
            put(&mut o, "proximity", a.proximity);
            put(&mut o, "note", meta.note.clone());
            extend(&mut o, "sources", sources_json(&a.sources)?);
            let edge: NewEdge = typed(o)?;
            print(kg.link(p, edge, &meta).await?)?
        }
        Cmd::Retype { id, kind, write } => {
            let meta = ctx.meta(&write)?;
            print(kg.retype(p, &id, &kind, &meta).await?)?
        }
        Cmd::Revalidate { id, result, write } => {
            let meta = ctx.meta(&write)?;
            let result = match result.as_str() {
                "inalterado" => "unchanged",
                "alterado" => "changed",
                "invalido" => "invalid",
                other => other,
            };
            let result: ReviewResult = serde_json::from_value(json!(result)).map_err(|_| {
                KgError::invalid(format!("resultado desconhecido: {result:?} (unchanged, changed, invalid)")).at("result")
            })?;
            print(kg.revalidate(p, &id, result, &meta).await?)?
        }
        Cmd::Record { from_json, dry_run, write } => {
            let mut meta = ctx.meta(&write)?;
            let batch = read_object(&from_json, "o lote")?;
            let key = |names: &[&str]| names.iter().find_map(|n| batch.get(*n)).cloned();
            let text = |names: &[&str]| key(names).and_then(|v| v.as_str().map(str::to_string));
            meta.task = meta.task.or_else(|| text(&["task", "tarefa"]));
            meta.note = meta.note.or_else(|| text(&["note", "nota"]));
            let simulate = dry_run || key(&["simulate", "simular"]).and_then(|v| v.as_bool()).unwrap_or(false);
            let raw = key(&["operations", "operacoes"])
                .and_then(|v| v.as_array().cloned())
                .ok_or_else(|| KgError::invalid("o lote precisa de 'operations' (lista)").at("operations"))?;
            let mut ops = Vec::with_capacity(raw.len());
            let mut errors = Vec::new();
            for (i, v) in raw.into_iter().enumerate() {
                match serde_json::from_value::<BatchOperation>(v) {
                    Ok(op) => ops.push(op),
                    Err(e) => errors.push(KgError::invalid(e.to_string()).at(format!("operations[{i}]"))),
                }
            }
            if !errors.is_empty() {
                print(json!({"errors": errors}))?;
                return failed();
            }
            match kg.record(p, ops, &meta, simulate).await {
                Ok(out) => print(out)?,
                Err(batch) => {
                    print(json!({"errors": batch.errors}))?;
                    return failed();
                }
            }
        }
        Cmd::Merge { keep, absorb, write } => {
            let meta = ctx.meta(&write)?;
            print(kg.merge(p, &keep, &absorb, &meta).await?)?
        }
        Cmd::Synonyms { action, group } => {
            let action = match action.as_str() {
                "listar" => "list",
                "adicionar" => "add",
                "remover" => "remove",
                other => other,
            };
            print(kg.synonyms(p, action, &group).await?)?
        }
        Cmd::Measure(a) => {
            let meta = ctx.meta(&a.write)?;
            let mut o = serde_json::Map::new();
            o.insert("node".into(), json!(a.node));
            o.insert("metric".into(), json!(a.metric));
            o.insert("value".into(), json!(a.value));
            o.insert("at".into(), json!(a.at));
            o.insert("environment".into(), json!(a.environment));
            o.insert("source".into(), json!(a.source));
            put(&mut o, "target", a.target);
            put(&mut o, "unit", a.unit);
            put(&mut o, "note", meta.note.clone());
            if !a.conditions.is_empty() {
                o.insert("conditions".into(), json!(key_values(&a.conditions)));
            }
            print(kg.measure(p, typed(o)?, &meta).await?)?
        }
        Cmd::Metrics { action } => match action {
            MetricsAction::List => print(json!({"metrics": kg.metrics(p).await?}))?,
            MetricsAction::Add { id, name, unit, direction } => {
                let direction = match direction.as_str() {
                    "menor-melhor" => "lower-better",
                    "maior-melhor" => "higher-better",
                    other => other,
                };
                let metric = typed(
                    json!({"id": id, "name": name, "unit": unit, "direction": direction})
                        .as_object()
                        .cloned()
                        .unwrap_or_default(),
                )?;
                print(json!({"metrics": kg.add_metric(p, metric).await?}))?
            }
        },
    }
    Ok(())
}
