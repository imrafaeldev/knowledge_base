use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use kg_core::{Edge, Graph, Node, Schema, Task, measurements};
use kg_store::Store;
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::{
    BINARY_CONTENT_TYPE, IdMap, ImportError, ImportState, Result, base64_decode, import_state,
    translate_edge, translate_journal, translate_node, translate_schema, translate_session,
    translate_task,
};
use crate::idmap::{legacy_node_type, legacy_relation_type};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportReport {
    pub project: String,
    pub directory: PathBuf,
    pub files: usize,
    /// Things the caller should know about the result (an import by an older version, ...).
    pub warnings: Vec<String>,
}

/// How [`export_with`] renders the project.
#[derive(Debug, Clone, Copy)]
pub struct ExportOptions {
    /// Emit an item exactly as the import snapshot had it while it is still equal to what that
    /// snapshot translates to (the default). `false` renders everything from the model, which is
    /// how edited items are written and is what the model-only tests exercise.
    pub verbatim: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self { verbatim: true }
    }
}

/// Keys whose value is free-form legacy content (or keyed by free text): the key is renamed, the
/// content below it is not touched.
const OPAQUE_KEYS: &[&str] = &[
    "aliasOrigin",
    "extraction",
    "search",
    "synonyms",
    "reposWithoutDomain",
    "propagation",
];

const LEGACY_KEYS: &[(&str, &str)] = &[
    ("type", "tipo"),
    ("title", "titulo"),
    ("summary", "resumo"),
    ("details", "detalhes"),
    ("sources", "fontes"),
    ("domain", "dominio"),
    ("domainOrigin", "dominioOrigem"),
    ("aliases", "apelidos"),
    ("aliasOrigin", "apelidosOrigem"),
    ("rejectedAliases", "apelidosRejeitados"),
    ("distinctFrom", "distintoDe"),
    ("cycle", "ciclo"),
    ("mergedInto", "fundidoEm"),
    ("consolidatedInto", "consolidadoEm"),
    ("from", "origem"),
    ("to", "destino"),
    ("description", "descricao"),
    ("proximity", "proximidade"),
    ("extracted", "extraido"),
    ("createdAt", "criadoEm"),
    ("validatedAt", "validadoEm"),
    ("nextReviewAt", "proximaRevisao"),
    ("level", "nivel"),
    ("stableStreak", "sequenciaEstavel"),
    ("reviews", "revisoes"),
    ("history", "historico"),
    ("at", "em"),
    ("result", "resultado"),
    ("by", "por"),
    ("session", "sessao"),
    ("note", "nota"),
    ("cause", "causa"),
    ("suspectBy", "suspeitoPor"),
    ("statusBeforeSuspect", "statusAntesSuspeita"),
    ("divergences", "divergencias"),
    ("kind", "tipo"),
    ("path", "caminho"),
    ("reference", "referencia"),
    ("uncommitted", "naoCommitado"),
    ("createdBy", "criadoPor"),
    ("updatedBy", "atualizadoPor"),
    ("updatedAt", "atualizadoEm"),
    ("updateSession", "sessaoAtualizacao"),
    ("openedAt", "abertaEm"),
    ("openedBy", "abertaPor"),
    ("syntheses", "sinteses"),
    ("closedAt", "encerradaEm"),
    ("closedBy", "encerradaPor"),
    ("closeSession", "sessaoEncerramento"),
    ("state", "estado"),
    ("schemaVersion", "versaoEsquema"),
    ("nodeTypes", "tiposNo"),
    ("relationTypes", "tiposRelacao"),
    ("lifecycle", "ciclo"),
    ("defaultProximity", "proximidadePadrao"),
    ("maxSummary", "resumoMaximo"),
    ("domains", "dominios"),
    ("synonyms", "sinonimos"),
    ("reposWithoutDomain", "reposSemDominio"),
    ("extraction", "extracao"),
    ("search", "busca"),
    ("intervalsDays", "intervalosDias"),
    ("reviewsToPromote", "revisoesParaPromover"),
    ("demotionOnChange", "rebaixamentoPorAlteracao"),
    ("maxHistory", "historicoMaximo"),
    ("propagationDepth", "profundidadePropagacao"),
    ("propagation", "propagacao"),
    ("name", "nome"),
    ("nodes", "nos"),
    ("edges", "arestas"),
    ("tasks", "tarefas"),
    ("operation", "operacao"),
    ("nature", "natureza"),
    ("author", "autor"),
    ("reason", "motivo"),
    ("lines", "linhas"),
    ("task", "tarefa"),
    ("fields", "campos"),
];

fn node_type(kind: &str) -> &str {
    legacy_node_type(kind)
}

fn relation_type(kind: &str) -> &str {
    legacy_relation_type(kind)
}

fn mapped_string(value: &mut Value, map: impl FnOnce(&str) -> String) {
    if let Some(current) = value.as_str() {
        *value = Value::String(map(current));
    }
}

fn translate_value(key: &str, value: &mut Value, ids: &IdMap) {
    match key {
        "type" => mapped_string(value, |kind| {
            (if node_type(kind) != kind {
                node_type(kind)
            } else {
                relation_type(kind)
            })
            .into()
        }),
        "kind" => mapped_string(value, |kind| match kind {
            "code" => "codigo".into(),
            "research" => "pesquisa".into(),
            "conversation" => "conversa".into(),
            other => other.into(),
        }),
        "id" | "from" | "to" | "mergedInto" | "consolidatedInto" => {
            mapped_string(value, |id| ids.legacy(id))
        }
        "status" | "statusBeforeSuspect" => mapped_string(value, |status| match status {
            "active" => "ativo".into(),
            "expired" => "vencido".into(),
            "suspect" => "suspeito".into(),
            "obsolete" => "obsoleto".into(),
            other => other.into(),
        }),
        "result" => mapped_string(value, |result| match result {
            "unchanged" => "inalterado".into(),
            "changed" => "alterado".into(),
            "invalid" => "invalido".into(),
            "created" => "criado".into(),
            "distinct" => "distinto".into(),
            other => other.into(),
        }),
        "cause" => mapped_string(value, |cause| match cause {
            "source changed" => "fonte alterada".into(),
            "revalidated changed" => "revalidado alterado".into(),
            "revalidated invalid" => "revalidado invalido".into(),
            "content updated" => "conteúdo atualizado".into(),
            other => other.into(),
        }),
        "operation" => mapped_string(value, |operation| match operation {
            "create" => "criar".into(),
            "link" => "ligar".into(),
            "update" => "atualizar".into(),
            "record" => "registrar".into(),
            "revalidate" => "revalidar".into(),
            "maintenance" => "manutencao".into(),
            "obsolete" => "obsoletar".into(),
            "remove" => "remover".into(),
            "merge" => "fundir".into(),
            "retype" => "retipar".into(),
            other => other.into(),
        }),
        "nature" => mapped_string(value, |nature| match nature {
            "node" => "no".into(),
            "edge" => "aresta".into(),
            other => other.into(),
        }),
        "state" => mapped_string(value, |state| {
            if state == "open" {
                "aberta"
            } else {
                "encerrada"
            }
            .into()
        }),
        "domainOrigin" => mapped_string(value, |origin| match origin {
            "declared" => "declarado".into(),
            "inferred" => "inferido".into(),
            _ => "nenhum".into(),
        }),
        "aliasOrigin" => {
            if let Some(origins) = value.as_object_mut() {
                for origin in origins.values_mut() {
                    mapped_string(origin, |name| match name {
                        "previous-title" => "titulo-anterior".into(),
                        "acronym-expansion" => "expansao-de-sigla".into(),
                        "acronym" => "sigla".into(),
                        other => other.into(),
                    });
                }
            }
        }
        "distinctFrom" | "syntheses" => {
            if let Some(list) = value.as_array_mut() {
                for id in list.iter_mut() {
                    mapped_string(id, |id| ids.legacy(id));
                }
            }
        }
        "divergences" => {
            if let Some(items) = value.as_array_mut() {
                for item in items.iter_mut() {
                    mapped_string(item, |item| {
                        item.strip_prefix("dependency: ")
                            .map(|id| format!("dependencia: {}", ids.legacy(id)))
                            .unwrap_or_else(|| item.into())
                    });
                }
            }
        }
        "nodeTypes" => map_type_list(value, node_type),
        "relationTypes" => map_type_list(value, relation_type),
        "propagation" => {
            if let Some(relations) = value.as_object_mut() {
                let old = std::mem::take(relations);
                for (kind, mut direction) in old {
                    mapped_string(&mut direction, |direction| match direction {
                        "target" => "destino".into(),
                        "both" => "ambos".into(),
                        _ => "origem".into(),
                    });
                    relations.insert(relation_type(&kind).into(), direction);
                }
            }
        }
        _ => {}
    }
}

fn map_type_list(value: &mut Value, map: impl Fn(&str) -> &str) {
    if let Some(items) = value.as_array_mut() {
        for item in items {
            mapped_string(item, |item| map(item).into());
        }
    }
}

fn legacy_tree(value: &mut Value, ids: &IdMap) {
    match value {
        Value::Object(obj) => {
            for (key, child) in obj.iter_mut() {
                if !key.starts_with("legacy:") {
                    translate_value(key, child, ids);
                    if !OPAQUE_KEYS.contains(&key.as_str()) {
                        legacy_tree(child, ids);
                    }
                }
            }
            let old = std::mem::take(obj);
            for (key, value) in old {
                let legacy_key = key.strip_prefix("legacy:");
                let mapped = legacy_key
                    .map(str::to_string)
                    .or_else(|| {
                        LEGACY_KEYS
                            .iter()
                            .find(|(from, _)| *from == key)
                            .map(|(_, to)| (*to).into())
                    })
                    .unwrap_or(key);
                obj.entry(mapped).or_insert(value);
            }
        }
        Value::Array(items) => {
            for item in items {
                legacy_tree(item, ids);
            }
        }
        _ => {}
    }
}

/// Marks keys outside `mappable` as already-legacy (`legacy:` prefix), so the tree walk renames
/// only what the importer renamed and leaves every other key and its content alone.
fn protect_extras(value: &mut Value, mappable: &[&str]) {
    if let Some(obj) = value.as_object_mut() {
        let old = std::mem::take(obj);
        for (key, value) in old {
            if mappable.contains(&key.as_str()) || key.starts_with("legacy:") {
                obj.insert(key, value);
            } else {
                obj.insert(format!("legacy:{key}"), value);
            }
        }
    }
}

fn model_value<T: Serialize>(value: &T, what: &str) -> Result<Value> {
    serde_json::to_value(value).map_err(|source| ImportError::Model {
        what: what.into(),
        source,
    })
}

/// The Rust side names an unknown author `unknown`, the Python side `desconhecido`
/// (`completar_origem`); written back in the legacy vocabulary.
fn legacy_author(provenance: Option<&mut Value>) {
    if let Some(author) = provenance
        .and_then(Value::as_object_mut)
        .and_then(|p| p.get_mut("createdBy"))
        && author.as_str() == Some(kg_core::model::UNKNOWN_AUTHOR)
    {
        *author = json!("desconhecido");
    }
}

fn legacy_node(node: &Node, ids: &IdMap) -> Result<Value> {
    let mut value = model_value(node, "node")?;
    if let Some(obj) = value.as_object_mut() {
        legacy_author(obj.get_mut("provenance"));
        rename(obj, "provenance", "origem");
        // already in the legacy vocabulary: its free-form keys must not go through the tree
        if let Some(list) = obj.remove(measurements::NODE_FIELD) {
            obj.insert(
                "legacy:medicoes".into(),
                measurements::to_legacy(&list, |id| ids.legacy(id)),
            );
        }
    }
    legacy_tree(&mut value, ids);
    Ok(value)
}

fn legacy_edge(edge: &Edge, ids: &IdMap) -> Result<Value> {
    let mut value = model_value(edge, "edge")?;
    if let Some(obj) = value.as_object_mut() {
        legacy_author(obj.get_mut("provenance"));
        rename(obj, "provenance", "procedencia");
    }
    legacy_tree(&mut value, ids);
    Ok(value)
}

fn legacy_task(task: &Task, ids: &IdMap) -> Result<Value> {
    let mut value = model_value(task, "task")?;
    if let Some(obj) = value.as_object_mut() {
        // the id is the key of the `tarefas` map; `sinteses` is always written by the Python side
        obj.remove("id");
        obj.entry("syntheses").or_insert_with(|| json!([]));
    }
    protect_extras(
        &mut value,
        &[
            "state",
            "openedAt",
            "openedBy",
            "session",
            "syntheses",
            "closedAt",
            "closedBy",
            "closeSession",
        ],
    );
    legacy_tree(&mut value, ids);
    Ok(value)
}

/// What an import snapshot of `graph.json` holds, keyed by current id, with its position.
struct RawItems {
    by_id: HashMap<String, (usize, Value)>,
}

impl RawItems {
    fn new<T: serde::de::DeserializeOwned + PartialEq>(
        items: Option<&Vec<Value>>,
        translate: fn(&Value) -> Value,
        id_of: fn(&T) -> &str,
        current: &HashMap<&str, &T>,
    ) -> Self {
        let mut by_id = HashMap::new();
        for (position, raw) in items.into_iter().flatten().enumerate() {
            let Ok(typed) = serde_json::from_value::<T>(translate(raw)) else {
                continue;
            };
            // verbatim only while the item is exactly what the snapshot translates to
            if current.get(id_of(&typed)).is_some_and(|now| **now == typed) {
                by_id.insert(id_of(&typed).to_string(), (position, raw.clone()));
            }
        }
        Self { by_id }
    }
}

fn ordered(rendered: Vec<(String, Option<usize>, Value)>) -> Vec<Value> {
    let mut rendered = rendered;
    // snapshot order first (so an untouched file keeps its order), new items sorted by id after
    rendered.sort_by(|a, b| {
        a.1.unwrap_or(usize::MAX)
            .cmp(&b.1.unwrap_or(usize::MAX))
            .then_with(|| a.0.cmp(&b.0))
    });
    rendered.into_iter().map(|(_, _, value)| value).collect()
}

/// Positions of every snapshot item (edited or not), to keep the original order.
fn snapshot_positions(
    items: Option<&Vec<Value>>,
    translate: fn(&Value) -> Value,
) -> HashMap<String, usize> {
    let mut positions = HashMap::new();
    for (position, raw) in items.into_iter().flatten().enumerate() {
        if let Some(id) = translate(raw).get("id").and_then(Value::as_str) {
            positions.entry(id.to_string()).or_insert(position);
        }
    }
    positions
}

fn legacy_graph(
    graph: &Graph,
    snapshot: Option<&str>,
    ids: &IdMap,
    verbatim: bool,
) -> Result<Value> {
    let mut value = match snapshot {
        Some(body) => serde_json::from_str(body)
            .map_err(|source| ImportError::Json("graph.json".into(), source))?,
        None => json!({ "versaoEsquema": 1, "geradoEm": null }),
    };
    let obj = value
        .as_object_mut()
        .ok_or_else(|| ImportError::ExportPath("stored graph.json is not an object".into()))?;
    obj.entry("versaoEsquema").or_insert(json!(1));
    let raw_nodes = obj.get("nos").and_then(Value::as_array).cloned();
    let raw_edges = obj.get("arestas").and_then(Value::as_array).cloned();
    let raw_tasks = obj.get("tarefas").and_then(Value::as_object).cloned();

    let nodes_now: HashMap<&str, &Node> = graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let edges_now: HashMap<&str, &Edge> = graph.edges.iter().map(|e| (e.id.as_str(), e)).collect();
    let same_nodes = if verbatim {
        RawItems::new(
            raw_nodes.as_ref(),
            translate_node,
            |n: &Node| n.id.as_str(),
            &nodes_now,
        )
    } else {
        RawItems {
            by_id: HashMap::new(),
        }
    };
    let same_edges = if verbatim {
        RawItems::new(
            raw_edges.as_ref(),
            translate_edge,
            |e: &Edge| e.id.as_str(),
            &edges_now,
        )
    } else {
        RawItems {
            by_id: HashMap::new(),
        }
    };
    let node_positions = snapshot_positions(raw_nodes.as_ref(), translate_node);
    let edge_positions = snapshot_positions(raw_edges.as_ref(), translate_edge);

    let mut nodes = Vec::with_capacity(graph.nodes.len());
    for node in &graph.nodes {
        let position = node_positions.get(&node.id).copied();
        let rendered = match same_nodes.by_id.get(&node.id) {
            Some((_, raw)) => raw.clone(),
            None => legacy_node(node, ids)?,
        };
        nodes.push((node.id.clone(), position, rendered));
    }
    let mut edges = Vec::with_capacity(graph.edges.len());
    for edge in &graph.edges {
        let position = edge_positions.get(&edge.id).copied();
        let rendered = match same_edges.by_id.get(&edge.id) {
            Some((_, raw)) => raw.clone(),
            None => legacy_edge(edge, ids)?,
        };
        edges.push((edge.id.clone(), position, rendered));
    }
    let mut tasks = Map::new();
    for (id, task) in &graph.tasks {
        let raw = raw_tasks.as_ref().and_then(|raw| raw.get(id));
        let verbatim_task = verbatim
            && raw.is_some_and(|raw| {
                serde_json::from_value::<Task>(translate_task(id, raw)).is_ok_and(|t| &t == task)
            });
        tasks.insert(
            id.clone(),
            match raw {
                Some(raw) if verbatim_task => raw.clone(),
                _ => legacy_task(task, ids)?,
            },
        );
    }
    obj.insert("nos".into(), Value::Array(ordered(nodes)));
    obj.insert("arestas".into(), Value::Array(ordered(edges)));
    if !graph.tasks.is_empty() || obj.contains_key("tarefas") {
        obj.insert("tarefas".into(), Value::Object(tasks));
    }
    Ok(value)
}

fn legacy_schema(schema: &Schema, ids: &IdMap) -> Result<Value> {
    let mut value = model_value(schema, "schema")?;
    if let Some(obj) = value.as_object_mut() {
        if let Some(metrics) = obj.remove(measurements::SCHEMA_FIELD) {
            obj.insert(
                "legacy:metricas".into(),
                measurements::catalog_to_legacy(&metrics),
            );
        }
        if let Some(Value::Array(domains)) = obj.get_mut("domains") {
            for domain in domains {
                protect_extras(domain, &["id", "name", "description"]);
            }
        }
    }
    protect_extras(
        &mut value,
        &[
            "schemaVersion",
            "nodeTypes",
            "relationTypes",
            "lifecycle",
            "defaultProximity",
            "maxSummary",
            "domains",
            "synonyms",
            "reposWithoutDomain",
            "extraction",
            "search",
        ],
    );
    legacy_tree(&mut value, ids);
    Ok(value)
}

/// The schema the importer stored for `snapshot`: the translation plus the node and relation
/// types the graph uses that the schema lacked. Same rule as `translate_dir`.
fn schema_from_snapshot(snapshot: &Value, graph_snapshot: Option<&Value>) -> Option<Schema> {
    let mut schema: Schema = serde_json::from_value(translate_schema(snapshot)).ok()?;
    if let Some(graph) = graph_snapshot {
        for raw in graph
            .get("nos")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Ok(node) = serde_json::from_value::<Node>(translate_node(raw))
                && !schema.node_types.contains(&node.kind)
            {
                schema.node_types.push(node.kind.clone());
            }
        }
        for raw in graph
            .get("arestas")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Ok(edge) = serde_json::from_value::<Edge>(translate_edge(raw))
                && !schema.relation_types.contains(&edge.kind)
            {
                schema.relation_types.push(edge.kind.clone());
            }
        }
    }
    Some(schema)
}

fn rename(obj: &mut Map<String, Value>, from: &str, to: &str) {
    if let Some(value) = obj.remove(from) {
        obj.insert(to.into(), value);
    }
}

fn legacy_journal(entry: &kg_core::JournalEntry, ids: &IdMap) -> Result<Value> {
    let mut value = model_value(entry, "journal entry")?;
    // ids of canvases and other non-graph items are free text: never translated
    let free_id = !matches!(entry.nature.as_str(), "node" | "edge");
    let original_id = free_id.then(|| value.get("id").cloned()).flatten();
    protect_extras(
        &mut value,
        &[
            "at",
            "operation",
            "id",
            "nature",
            "by",
            "session",
            "task",
            "fields",
        ],
    );
    if free_id && let Some(obj) = value.as_object_mut() {
        obj.remove("id");
    }
    legacy_tree(&mut value, ids);
    if let (Some(id), Some(obj)) = (original_id, value.as_object_mut()) {
        obj.insert("id".into(), id);
    }
    Ok(value)
}

/// Python's own writer always writes the five keys of a session record, with `null` when absent.
fn legacy_session(record: &kg_core::SessionRecord, ids: &IdMap) -> Result<Value> {
    let mut value = model_value(record, "session")?;
    protect_extras(&mut value, &["at", "author", "host", "session", "reason"]);
    legacy_tree(&mut value, ids);
    if let Some(obj) = value.as_object_mut() {
        for key in ["autor", "host", "sessao", "motivo"] {
            obj.entry(key).or_insert(Value::Null);
        }
    }
    Ok(value)
}

/// A line of an import snapshot of a `.jsonl` file.
struct RawLine {
    file: String,
    position: usize,
    text: String,
}

/// Snapshot lines grouped by the serialized model they translate to, in file order, so each
/// model entry can claim the line it came from (duplicates claim one line each, in order).
fn index_lines<T: Serialize + serde::de::DeserializeOwned>(
    files: &[(&str, &str)],
    translate: fn(&Value) -> Value,
) -> HashMap<String, VecDeque<RawLine>> {
    let mut index: HashMap<String, VecDeque<RawLine>> = HashMap::new();
    for (file, body) in files {
        for (position, line) in body.lines().filter(|l| !l.trim().is_empty()).enumerate() {
            let Ok(raw) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let Ok(typed) = serde_json::from_value::<T>(translate(&raw)) else {
                continue;
            };
            index
                .entry(serde_json::to_string(&typed).unwrap_or_default())
                .or_default()
                .push_back(RawLine {
                    file: (*file).into(),
                    position,
                    text: line.trim_end_matches('\r').into(),
                });
        }
    }
    index
}

/// Lines per output file: entries still equal to a snapshot line reuse it (same file, same
/// position), the others are rendered into `default_file`, after the snapshot lines.
fn place_lines<T: Serialize>(
    entries: &[T],
    mut index: HashMap<String, VecDeque<RawLine>>,
    render: impl Fn(&T) -> Result<Value>,
    default_file: impl Fn(&T) -> String,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut placed: BTreeMap<String, Vec<(usize, usize, Vec<u8>)>> = BTreeMap::new();
    for (order, entry) in entries.iter().enumerate() {
        let key = serde_json::to_string(entry).unwrap_or_default();
        let (file, position, mut bytes) = match index.get_mut(&key).and_then(VecDeque::pop_front) {
            Some(raw) => (raw.file, raw.position, raw.text.into_bytes()),
            None => {
                let bytes =
                    serde_json::to_vec(&render(entry)?).map_err(|source| ImportError::Model {
                        what: "journal or session entry".into(),
                        source,
                    })?;
                (default_file(entry), usize::MAX, bytes)
            }
        };
        bytes.push(b'\n');
        placed
            .entry(file)
            .or_default()
            .push((position, order, bytes));
    }
    Ok(placed
        .into_iter()
        .map(|(file, mut lines)| {
            lines.sort_by_key(|(position, order, _)| (*position, *order));
            (
                file,
                lines.into_iter().flat_map(|(_, _, bytes)| bytes).collect(),
            )
        })
        .collect())
}

/// Whether `relative` can be written under the destination: forward-slash separated, only normal
/// components, no backslash, colon or NUL (the same rule the importer applies to file names).
pub(crate) fn safe_relative(relative: &str) -> bool {
    !(relative.is_empty()
        || relative.chars().any(|c| matches!(c, '\\' | '\0' | ':'))
        || relative
            .split('/')
            .any(|part| matches!(part, "" | "." | ".."))
        || Path::new(relative)
            .components()
            .any(|part| !matches!(part, Component::Normal(_))))
}

fn add_file(
    files: &mut BTreeMap<PathBuf, (u8, Vec<u8>)>,
    relative: &str,
    priority: u8,
    body: Vec<u8>,
) -> Result<()> {
    if !safe_relative(relative) {
        return Err(ImportError::ExportPath(relative.into()));
    }
    let path = PathBuf::from(relative);
    match files.get_mut(&path) {
        Some((old_priority, old_body)) if priority > *old_priority => {
            *old_priority = priority;
            *old_body = body;
        }
        Some((old_priority, _)) if priority == *old_priority => {
            return Err(ImportError::ExportPath(format!(
                "duplicate output file {relative}"
            )));
        }
        Some(_) => {}
        None => {
            files.insert(path, (priority, body));
        }
    }
    Ok(())
}

fn json_bytes(value: &Value) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(|source| ImportError::Model {
        what: "export JSON".into(),
        source,
    })?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// Canvas documents cite graph items by id. The engine writes the ids of the current vocabulary
/// (`concept:x`); Python reads the legacy ones (`conceito:x`). Same places the engine reads
/// citations from (`nos`, `no`, the `nos` of `grafo` blocks) plus the `impressoes` keys; a
/// document that needs no change is returned byte for byte.
fn legacy_canvas(body: &str, ids: &IdMap) -> String {
    fn map(value: &mut Value, ids: &IdMap, changed: &mut bool) {
        if let Some(id) = value.as_str() {
            let legacy = ids.legacy(id);
            if legacy != id {
                *value = Value::String(legacy);
                *changed = true;
            }
        }
    }
    fn walk(value: &mut Value, ids: &IdMap, changed: &mut bool) {
        match value {
            Value::Object(object) => {
                let graph_block = object.get("tipo").and_then(Value::as_str) == Some("grafo");
                let has_type = object.contains_key("tipo");
                for (key, child) in object.iter_mut() {
                    match key.as_str() {
                        "nos" if graph_block => {
                            if let Some(list) = child.as_array_mut() {
                                list.iter_mut().for_each(|id| map(id, ids, changed));
                            }
                        }
                        "no" if child.is_string() => map(child, ids, changed),
                        "nos" if has_type => {}
                        _ => walk(child, ids, changed),
                    }
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|item| walk(item, ids, changed)),
            _ => {}
        }
    }
    let Ok(mut document) = serde_json::from_str::<Value>(body) else {
        return body.into();
    };
    let mut changed = false;
    if let Some(object) = document.as_object_mut() {
        if let Some(list) = object.get_mut("nos").and_then(Value::as_array_mut) {
            list.iter_mut().for_each(|id| map(id, ids, &mut changed));
        }
        for key in ["secoes", "blocos"] {
            if let Some(child) = object.get_mut(key) {
                walk(child, ids, &mut changed);
            }
        }
        if let Some(Value::Object(prints)) = object.get_mut("impressoes") {
            let old = std::mem::take(prints);
            for (id, print) in old {
                let legacy = ids.legacy(&id);
                changed |= legacy != id;
                prints.insert(legacy, print);
            }
        }
    }
    if !changed {
        return body.into();
    }
    let mut text = serde_json::to_string_pretty(&document).unwrap_or_else(|_| body.into());
    text.push('\n');
    text
}

fn is_canvas_document(kind: &str, id: &str) -> bool {
    (kind == "legacy/canvas" && id.ends_with(".json"))
        || (kind == "legacy/changes" && id.ends_with("/canvas.json"))
}

fn is_raw_log(kind: &str, id: &str) -> bool {
    (kind == "legacy/diario" && id.ends_with(".jsonl"))
        || (kind == "legacy" && id == "sessoes.jsonl")
}

/// Writes a complete legacy project into a new directory; existing destinations are never replaced.
pub async fn export(store: &dyn Store, project: &str, destination: &Path) -> Result<ExportReport> {
    export_with(store, project, destination, &ExportOptions::default()).await
}

/// [`export`] with explicit [`ExportOptions`].
pub async fn export_with(
    store: &dyn Store,
    project: &str,
    destination: &Path,
    options: &ExportOptions,
) -> Result<ExportReport> {
    let mut warnings = Vec::new();
    match import_state(store, project).await? {
        ImportState::Importing => {
            return Err(ImportError::IncompleteImport(project.into()));
        }
        ImportState::Unknown => warnings.push(
            "the project has no import metadata (imported by an older version, or created \
             natively): binary and hidden files, the original journal and session files and \
             exact ids may be missing from the export"
                .into(),
        ),
        ImportState::Missing => {
            return Err(kg_store::StoreError::ProjectNotFound(project.into()).into());
        }
        ImportState::Complete { .. } => {}
    }
    let project_record = store
        .get_project(project)
        .await?
        .ok_or_else(|| kg_store::StoreError::ProjectNotFound(project.into()))?;
    let schema = store.get_schema(project).await?;
    let (graph, graph_revision) = store.load_graph(project).await?;
    let journal = store.journal_range(project, None, None).await?;
    let mut sessions = store.sessions(project, u32::MAX).await?;
    sessions.sort_by_key(|record| record.at);
    let metadata = store.list_documents(project, None).await?;
    let mut documents = Vec::with_capacity(metadata.len());
    for meta in &metadata {
        let Some(document) = store.get_document(project, &meta.kind, &meta.id).await? else {
            return Err(ImportError::ExportChanged);
        };
        documents.push(document);
    }
    let mut sessions_after = store.sessions(project, u32::MAX).await?;
    sessions_after.sort_by_key(|record| record.at);
    if graph_revision != project_record.revision
        || store.get_project(project).await?.as_ref() != Some(&project_record)
        || store.get_schema(project).await? != schema
        || store.journal_range(project, None, None).await? != journal
        || sessions_after != sessions
        || store.list_documents(project, None).await? != metadata
    {
        return Err(ImportError::ExportChanged);
    }
    for document in &documents {
        if store
            .get_document(project, &document.meta.kind, &document.meta.id)
            .await?
            .as_ref()
            != Some(document)
        {
            return Err(ImportError::ExportChanged);
        }
    }

    let mut ids = IdMap::default();
    let mut graph_snapshot = None;
    let mut schema_snapshot = None;
    for document in &documents {
        if document.meta.kind == "legacy" && document.meta.id == "id-map" {
            ids = IdMap::from_document(&document.body)?;
        } else if document.meta.kind == "legacy" && document.meta.id == "graph.json" {
            graph_snapshot = Some(document.body.as_str());
        } else if document.meta.kind == "legacy" && document.meta.id == "schema.json" {
            schema_snapshot = Some(document.body.as_str());
        }
    }

    let mut files = BTreeMap::new();
    add_file(
        &mut files,
        "graph.json",
        3,
        json_bytes(&legacy_graph(
            &graph,
            graph_snapshot,
            &ids,
            options.verbatim,
        )?)?,
    )?;
    let schema_value = {
        let snapshot: Option<Value> = schema_snapshot
            .map(|body| {
                serde_json::from_str(body)
                    .map_err(|source| ImportError::Json("schema.json".into(), source))
            })
            .transpose()?;
        let graph_value: Option<Value> =
            graph_snapshot.and_then(|body| serde_json::from_str(body).ok());
        match snapshot {
            Some(snapshot)
                if options.verbatim
                    && schema_from_snapshot(&snapshot, graph_value.as_ref())
                        .is_some_and(|stored| stored == schema) =>
            {
                snapshot
            }
            _ => legacy_schema(&schema, &ids)?,
        }
    };
    add_file(&mut files, "schema.json", 3, json_bytes(&schema_value)?)?;
    if let Some(root) = &project_record.root {
        // the original `.raiz` bytes when they still say the same thing
        let original = documents
            .iter()
            .find(|d| d.meta.kind == "legacy" && d.meta.id == ".raiz")
            .filter(|d| d.body.trim() == root);
        let body = original
            .map(|d| d.body.clone().into_bytes())
            .unwrap_or_else(|| format!("{root}\n").into_bytes());
        add_file(&mut files, ".raiz", 3, body)?;
    }

    let raw_journal: Vec<(&str, &str)> = documents
        .iter()
        .filter(|d| d.meta.kind == "legacy/diario" && d.meta.id.ends_with(".jsonl"))
        .map(|d| (d.meta.id.as_str(), d.body.as_str()))
        .collect();
    let raw_sessions: Vec<(&str, &str)> = documents
        .iter()
        .filter(|d| d.meta.kind == "legacy" && d.meta.id == "sessoes.jsonl")
        .map(|d| (d.meta.id.as_str(), d.body.as_str()))
        .collect();
    let (journal_index, session_index) = if options.verbatim {
        (
            index_lines::<kg_core::JournalEntry>(&raw_journal, translate_journal),
            index_lines::<kg_core::SessionRecord>(&raw_sessions, translate_session),
        )
    } else {
        (HashMap::new(), HashMap::new())
    };
    let journal_files = place_lines(
        &journal,
        journal_index,
        |entry| legacy_journal(entry, &ids),
        |entry| {
            let month = kg_core::time::format(entry.at)
                .get(..7)
                .unwrap_or("unknown")
                .to_string();
            format!("diario/{month}.jsonl")
        },
    )?;
    for (path, body) in journal_files {
        add_file(&mut files, &path, 3, body)?;
    }
    let session_files = place_lines(
        &sessions,
        session_index,
        |record| legacy_session(record, &ids),
        |_| "sessoes.jsonl".into(),
    )?;
    for (path, body) in session_files {
        add_file(&mut files, &path, 3, body)?;
    }
    for document in documents {
        let (kind, id) = (document.meta.kind.as_str(), document.meta.id.as_str());
        if kind == "legacy" && matches!(id, "graph.json" | "schema.json" | "id-map" | "import-meta")
            || is_raw_log(kind, id)
        {
            continue;
        }
        let body = if document.meta.content_type == BINARY_CONTENT_TYPE {
            base64_decode(&document.body).ok_or_else(|| {
                ImportError::InvalidDocument(format!("{kind}/{id}: invalid base64 body"))
            })?
        } else if is_canvas_document(kind, id) {
            legacy_canvas(&document.body, &ids).into_bytes()
        } else {
            document.body.clone().into_bytes()
        };
        add_file(
            &mut files,
            id,
            if kind.starts_with("legacy") { 1 } else { 2 },
            body,
        )?;
    }

    if let Some(parent) = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|e| ImportError::Io(parent.into(), e))?;
    }
    match fs::create_dir(destination) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(ImportError::ExportExists(destination.into()));
        }
        Err(e) => return Err(ImportError::Io(destination.into(), e)),
    }
    for (relative, (_, body)) in &files {
        let path = destination.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| ImportError::Io(parent.into(), e))?;
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| ImportError::Io(path.clone(), e))?;
        file.write_all(body)
            .map_err(|e| ImportError::Io(path.clone(), e))?;
    }
    Ok(ExportReport {
        project: project.into(),
        directory: destination.into(),
        files: files.len(),
        warnings,
    })
}
