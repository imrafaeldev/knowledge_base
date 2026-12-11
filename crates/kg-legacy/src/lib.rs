//! Translates a legacy project directory (Portuguese keys and enums) into the English model and
//! loads it into a [`Store`].
//!
//! Graph, schema, tasks, journal and sessions are translated. Canvases, Changes, specs and every
//! other file (hidden and binary ones included, see [`is_transient`] for the only exceptions) are
//! kept verbatim as documents (kind `legacy/<dir>`, id = relative path) until their own ports
//! land; binary or non-UTF-8 files are stored base64-encoded ([`BINARY_CONTENT_TYPE`]).
//!
//! The original `graph.json`, `schema.json`, `diario/*.jsonl` and `sessoes.jsonl` are retained as
//! import snapshots, not live views: [`export`] emits an item verbatim from its snapshot while the
//! item is still equal to what the snapshot translates to, and renders it from the model once it
//! was edited. The legacy↔current id map is stored as document `legacy/id-map` (see [`IdMap`]),
//! and `legacy/import-meta` records whether an import finished ([`import_state`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kg_core::{ChangeSet, Graph, JournalEntry, Schema, SessionRecord, measurements};
use kg_store::Store;
use serde_json::{Map, Value, json};

mod export;
mod idmap;
pub use export::{ExportOptions, ExportReport, export, export_with};
pub use idmap::{IdMap, legacy_id, resolve_legacy_id};

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("{0}: {1}")]
    Io(PathBuf, std::io::Error),
    #[error("{0}: invalid JSON: {1}")]
    Json(PathBuf, serde_json::Error),
    #[error("{what}: {source}")]
    Model {
        what: String,
        source: serde_json::Error,
    },
    #[error("legacy graph: {0}")]
    InvalidGraph(String),
    #[error("store: {0}")]
    Store(#[from] kg_store::StoreError),
    #[error(
        "project {0} already exists (use --replace to overwrite it, or to repair an incomplete import)"
    )]
    Exists(String),
    #[error("export destination already exists: {0}")]
    ExportExists(PathBuf),
    #[error("unsafe or conflicting export path: {0}")]
    ExportPath(String),
    #[error("project changed while exporting; run the export again")]
    ExportChanged,
    #[error(
        "project {0} has an incomplete import; import it again with --replace before exporting"
    )]
    IncompleteImport(String),
    #[error("stored document is invalid: {0}")]
    InvalidDocument(String),
}

pub type Result<T, E = ImportError> = std::result::Result<T, E>;

pub fn node_type(t: &str) -> String {
    match t {
        "servico" => "service",
        "modulo" => "module",
        "arquivo" => "file",
        "conceito" => "concept",
        "regra-negocio" => "business-rule",
        "fluxo" => "flow",
        "evento" => "event",
        "tabela" => "table",
        "decisao" => "decision",
        "pesquisa" => "research",
        other => other,
    }
    .to_string()
}

pub fn relation_type(t: &str) -> String {
    match t {
        "depende-de" => "depends-on",
        "chama" => "calls",
        "publica" => "publishes",
        "consome" => "consumes",
        "persiste-em" => "persists-to",
        "implementa" => "implements",
        "aplica-regra" => "applies-rule",
        "documentado-em" => "documented-in",
        "parte-de" => "part-of",
        "expoe" => "exposes",
        "decidido-por" => "decided-by",
        "substitui" => "replaces",
        "relacionado-a" => "related-to",
        other => other,
    }
    .to_string()
}

/// `modulo:foo` → `module:foo` (the slug keeps its original language: it is content).
pub fn node_id(id: &str) -> String {
    match id.split_once(':') {
        Some((t, slug)) => format!("{}:{slug}", node_type(t)),
        None => id.to_string(),
    }
}

fn status(s: &str) -> &str {
    match s {
        "ativo" => "active",
        "vencido" => "expired",
        "suspeito" => "suspect",
        "obsoleto" => "obsolete",
        other => other,
    }
}

fn result(s: &str) -> &str {
    match s {
        "inalterado" => "unchanged",
        "alterado" => "changed",
        "invalido" => "invalid",
        "criado" => "created",
        "distinto" => "distinct",
        other => other,
    }
}

fn cause(s: &str) -> &str {
    match s {
        "fonte alterada" => "source changed",
        "revalidado alterado" => "revalidated changed",
        "revalidado invalido" => "revalidated invalid",
        "conteúdo atualizado" => "content updated",
        other => other,
    }
}

fn operation(s: &str) -> &str {
    match s {
        "criar" => "create",
        "ligar" => "link",
        "atualizar" => "update",
        "registrar" => "record",
        "revalidar" => "revalidate",
        "manutencao" => "maintenance",
        "obsoletar" => "obsolete",
        "remover" => "remove",
        "fundir" => "merge",
        "retipar" => "retype",
        other => other,
    }
}

fn nature(s: &str) -> &str {
    match s {
        "no" => "node",
        "aresta" => "edge",
        other => other,
    }
}

fn str_of<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str)
}

/// Moves `from` keys to `to` keys, transforming values; returns the object.
fn rename(obj: &mut Map<String, Value>, from: &str, to: &str) {
    if let Some(v) = obj.remove(from) {
        obj.insert(to.to_string(), v);
    }
}

fn map_str(obj: &mut Map<String, Value>, key: &str, f: impl Fn(&str) -> String) {
    if let Some(Value::String(s)) = obj.get(key) {
        let new = f(s);
        obj.insert(key.to_string(), Value::String(new));
    }
}

fn translate_source(v: &Value) -> Value {
    let mut o = v.as_object().cloned().unwrap_or_default();
    rename(&mut o, "tipo", "kind");
    map_str(&mut o, "kind", |k| {
        match k {
            "codigo" => "code",
            "pesquisa" => "research",
            "conversa" => "conversation",
            other => other,
        }
        .into()
    });
    rename(&mut o, "caminho", "path");
    rename(&mut o, "referencia", "reference");
    rename(&mut o, "naoCommitado", "uncommitted");
    rename(&mut o, "em", "at");
    if let Some(l) = o.remove("linhas") {
        let lines = match &l {
            Value::Array(a) if a.len() >= 2 => json!([a[0], a[a.len() - 1]]),
            Value::Array(a) if a.len() == 1 => json!([a[0], a[0]]),
            Value::String(s) => kg_core::sources::parse_lines(s)
                .map(|r| json!(r))
                .unwrap_or(Value::Null),
            Value::Number(n) => json!([n, n]),
            _ => Value::Null,
        };
        if !lines.is_null() {
            o.insert("lines".into(), lines);
        }
    }
    o.retain(|_, v| !v.is_null() && v != &Value::String(String::new()));
    Value::Object(o)
}

fn translate_cycle(v: &Value) -> Value {
    let mut o = v.as_object().cloned().unwrap_or_default();
    rename(&mut o, "criadoEm", "createdAt");
    rename(&mut o, "validadoEm", "validatedAt");
    rename(&mut o, "proximaRevisao", "nextReviewAt");
    rename(&mut o, "nivel", "level");
    rename(&mut o, "sequenciaEstavel", "stableStreak");
    rename(&mut o, "revisoes", "reviews");
    rename(&mut o, "historico", "history");
    rename(&mut o, "divergencias", "divergences");
    rename(&mut o, "suspeitoPor", "suspectBy");
    rename(&mut o, "statusAntesSuspeita", "statusBeforeSuspect");
    map_str(&mut o, "status", |s| status(s).into());
    map_str(&mut o, "statusBeforeSuspect", |s| status(s).into());
    if let Some(Value::Array(h)) = o.get_mut("history") {
        for e in h.iter_mut() {
            if let Some(e) = e.as_object_mut() {
                rename(e, "em", "at");
                rename(e, "resultado", "result");
                rename(e, "por", "by");
                rename(e, "sessao", "session");
                rename(e, "nota", "note");
                map_str(e, "result", |s| result(s).into());
            }
        }
    }
    if let Some(Value::Array(list)) = o.get_mut("suspectBy") {
        for e in list.iter_mut() {
            if let Some(e) = e.as_object_mut() {
                rename(e, "causa", "cause");
                rename(e, "em", "at");
                rename(e, "por", "by");
                rename(e, "sessao", "session");
                map_str(e, "cause", |s| cause(s).into());
                map_str(e, "id", |s| {
                    if s.contains('|') {
                        edge_id(s)
                    } else {
                        node_id(s)
                    }
                });
            }
        }
    }
    if let Some(Value::Array(list)) = o.get_mut("divergences") {
        for d in list.iter_mut() {
            if let Some(rest) = d.as_str().and_then(|s| s.strip_prefix("dependencia: ")) {
                *d = Value::String(format!(
                    "{}{}",
                    kg_core::lifecycle::DEPENDENCY_PREFIX,
                    node_id(rest)
                ));
            }
        }
    }
    Value::Object(o)
}

fn translate_provenance(v: &Value) -> Value {
    let mut o = v.as_object().cloned().unwrap_or_default();
    rename(&mut o, "criadoPor", "createdBy");
    rename(&mut o, "sessao", "session");
    rename(&mut o, "atualizadoPor", "updatedBy");
    rename(&mut o, "atualizadoEm", "updatedAt");
    rename(&mut o, "sessaoAtualizacao", "updateSession");
    o.entry("createdBy")
        .or_insert_with(|| json!(kg_core::model::UNKNOWN_AUTHOR));
    Value::Object(o)
}

fn missing_provenance_warnings(graph: &Value) -> Vec<String> {
    let mut warnings = Vec::new();
    for (collection, kind, field) in [
        ("nos", "node", "origem"),
        ("arestas", "edge", "procedencia"),
    ] {
        for item in graph
            .get(collection)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(object) = item.as_object() else {
                continue;
            };
            if !object.contains_key(field) {
                let id = object
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("<missing id>");
                warnings.push(format!(
                    "legacy {kind} {id} is missing '{field}' provenance; author defaults to unknown"
                ));
            }
        }
    }
    warnings
}

fn sources(v: Option<&Value>) -> Value {
    Value::Array(
        v.and_then(Value::as_array)
            .map(|a| a.iter().map(translate_source).collect())
            .unwrap_or_default(),
    )
}

fn edge_id(legacy: &str) -> String {
    let parts: Vec<&str> = legacy.splitn(3, '|').collect();
    match parts.as_slice() {
        [from, kind, to] => kg_core::edge_id(&node_id(from), &relation_type(kind), &node_id(to)),
        _ => legacy.to_string(),
    }
}

pub fn translate_node(v: &Value) -> Value {
    let src = v.as_object().cloned().unwrap_or_default();
    let mut o = Map::new();
    let mut extra = Map::new();
    for (k, val) in src {
        match k.as_str() {
            "id" => o.insert(
                "id".into(),
                json!(node_id(val.as_str().unwrap_or_default())),
            ),
            "tipo" => o.insert(
                "type".into(),
                json!(node_type(val.as_str().unwrap_or_default())),
            ),
            "titulo" => o.insert("title".into(), val),
            "resumo" => o.insert("summary".into(), val),
            "detalhes" => o.insert("details".into(), val),
            "tags" => o.insert("tags".into(), val),
            "fontes" => o.insert("sources".into(), sources(Some(&val))),
            "dominio" => o.insert("domain".into(), val),
            "dominioOrigem" => o.insert(
                "domainOrigin".into(),
                match val.as_str() {
                    Some("declarado") => json!("declared"),
                    Some("inferido") => json!("inferred"),
                    Some("nenhum") => json!("none"),
                    // Do not coerce malformed input to "none"; typed deserialization must reject it.
                    _ => json!({"invalidLegacyDomainOrigin": val}),
                },
            ),
            "apelidos" => o.insert("aliases".into(), val),
            "apelidosOrigem" => {
                let m: Map<String, Value> = val
                    .as_object()
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(a, r)| {
                        let r = match r.as_str() {
                            Some("titulo-anterior") => "previous-title".to_string(),
                            Some("expansao-de-sigla") => "acronym-expansion".to_string(),
                            Some("sigla") => "acronym".to_string(),
                            Some(other) => other.to_string(),
                            None => String::new(),
                        };
                        (a, json!(r))
                    })
                    .collect();
                o.insert("aliasOrigin".into(), Value::Object(m))
            }
            "apelidosRejeitados" => o.insert("rejectedAliases".into(), val),
            "distintoDe" => o.insert(
                "distinctFrom".into(),
                Value::Array(
                    val.as_array()
                        .cloned()
                        .unwrap_or_default()
                        .iter()
                        .filter_map(|x| x.as_str())
                        .map(|x| json!(node_id(x)))
                        .collect(),
                ),
            ),
            "fundidoEm" => o.insert(
                "mergedInto".into(),
                json!(node_id(val.as_str().unwrap_or_default())),
            ),
            "consolidadoEm" => o.insert(
                "consolidatedInto".into(),
                json!(node_id(val.as_str().unwrap_or_default())),
            ),
            "medicoes" => o.insert(
                measurements::NODE_FIELD.into(),
                measurements::from_legacy(&val, node_id),
            ),
            "ciclo" => o.insert("cycle".into(), translate_cycle(&val)),
            "origem" => o.insert("provenance".into(), translate_provenance(&val)),
            _ => extra.insert(format!("legacy:{k}"), val),
        };
    }
    o.entry("provenance")
        .or_insert_with(|| translate_provenance(&json!({})));
    o.extend(extra);
    Value::Object(o)
}

pub fn translate_edge(v: &Value) -> Value {
    let src = v.as_object().cloned().unwrap_or_default();
    let from = node_id(str_of(v, "origem").unwrap_or_default());
    let to = node_id(str_of(v, "destino").unwrap_or_default());
    let kind = relation_type(str_of(v, "tipo").unwrap_or_default());
    let mut o = Map::new();
    o.insert("id".into(), json!(kg_core::edge_id(&from, &kind, &to)));
    o.insert("from".into(), json!(from));
    o.insert("type".into(), json!(kind));
    o.insert("to".into(), json!(to));
    for (k, val) in src {
        match k.as_str() {
            "id" | "origem" | "destino" | "tipo" => None,
            "descricao" => o.insert("description".into(), val),
            "proximidade" => o.insert("proximity".into(), val),
            "fontes" => o.insert("sources".into(), sources(Some(&val))),
            "extraido" => o.insert("extracted".into(), val),
            "ciclo" => o.insert("cycle".into(), translate_cycle(&val)),
            "procedencia" => o.insert("provenance".into(), translate_provenance(&val)),
            _ => o.insert(format!("legacy:{k}"), val),
        };
    }
    o.entry("provenance")
        .or_insert_with(|| translate_provenance(&json!({})));
    Value::Object(o)
}

pub fn translate_task(id: &str, v: &Value) -> Value {
    let mut o = v.as_object().cloned().unwrap_or_default();
    o.insert("id".into(), json!(id));
    rename(&mut o, "abertaEm", "openedAt");
    rename(&mut o, "abertaPor", "openedBy");
    rename(&mut o, "sessao", "session");
    rename(&mut o, "sinteses", "syntheses");
    if let Some(Value::Array(list)) = o.get_mut("syntheses") {
        for v in list.iter_mut() {
            if let Some(id) = v.as_str() {
                *v = json!(node_id(id));
            }
        }
    }
    rename(&mut o, "encerradaEm", "closedAt");
    rename(&mut o, "encerradaPor", "closedBy");
    rename(&mut o, "sessaoEncerramento", "closeSession");
    rename(&mut o, "estado", "state");
    map_str(&mut o, "state", |s| {
        if s == "aberta" {
            "open".into()
        } else {
            "closed".into()
        }
    });
    Value::Object(o)
}

pub fn translate_schema(v: &Value) -> Value {
    let mut o = v.as_object().cloned().unwrap_or_default();
    rename(&mut o, "versaoEsquema", "schemaVersion");
    rename(&mut o, "proximidadePadrao", "defaultProximity");
    rename(&mut o, "resumoMaximo", "maxSummary");
    rename(&mut o, "sinonimos", "synonyms");
    rename(&mut o, "reposSemDominio", "reposWithoutDomain");
    rename(&mut o, "extracao", "extraction");
    rename(&mut o, "busca", "search");
    if let Some(metrics) = o.remove("metricas") {
        o.insert(
            measurements::SCHEMA_FIELD.into(),
            measurements::catalog_from_legacy(&metrics),
        );
    }
    if let Some(Value::Array(t)) = o.remove("tiposNo") {
        o.insert(
            "nodeTypes".into(),
            json!(
                t.iter()
                    .filter_map(Value::as_str)
                    .map(node_type)
                    .collect::<Vec<_>>()
            ),
        );
    }
    if let Some(Value::Array(t)) = o.remove("tiposRelacao") {
        o.insert(
            "relationTypes".into(),
            json!(
                t.iter()
                    .filter_map(Value::as_str)
                    .map(relation_type)
                    .collect::<Vec<_>>()
            ),
        );
    }
    if let Some(Value::Array(d)) = o.remove("dominios") {
        let d: Vec<Value> = d
            .iter()
            .map(|d| {
                let mut domain = d.as_object().cloned().unwrap_or_default();
                rename(&mut domain, "nome", "name");
                rename(&mut domain, "descricao", "description");
                domain.entry("description").or_insert(json!(""));
                Value::Object(domain)
            })
            .collect();
        o.insert("domains".into(), Value::Array(d));
    }
    if let Some(Value::Object(mut c)) = o.remove("ciclo") {
        rename(&mut c, "intervalosDias", "intervalsDays");
        rename(&mut c, "revisoesParaPromover", "reviewsToPromote");
        rename(&mut c, "rebaixamentoPorAlteracao", "demotionOnChange");
        rename(&mut c, "historicoMaximo", "maxHistory");
        rename(&mut c, "profundidadePropagacao", "propagationDepth");
        if let Some(Value::Object(p)) = c.remove("propagacao") {
            let p: Map<String, Value> = p
                .into_iter()
                .map(|(k, v)| {
                    let dir = match v.as_str() {
                        Some("destino") => "target",
                        Some("ambos") => "both",
                        _ => "source",
                    };
                    (relation_type(&k), json!(dir))
                })
                .collect();
            c.insert("propagation".into(), Value::Object(p));
        }
        o.insert("lifecycle".into(), Value::Object(c));
    }
    Value::Object(o)
}

pub fn translate_journal(v: &Value) -> Value {
    let mut o = v.as_object().cloned().unwrap_or_default();
    rename(&mut o, "em", "at");
    rename(&mut o, "operacao", "operation");
    rename(&mut o, "natureza", "nature");
    rename(&mut o, "por", "by");
    rename(&mut o, "sessao", "session");
    rename(&mut o, "tarefa", "task");
    rename(&mut o, "campos", "fields");
    map_str(&mut o, "operation", |s| operation(s).into());
    map_str(&mut o, "nature", |s| nature(s).into());
    let is_edge = o.get("nature").and_then(Value::as_str) == Some("edge");
    let is_node = o.get("nature").and_then(Value::as_str) == Some("node");
    map_str(&mut o, "id", |s| {
        if is_edge {
            edge_id(s)
        } else if is_node {
            node_id(s)
        } else {
            s.into()
        }
    });
    o.entry("id").or_insert(json!(""));
    o.entry("nature").or_insert(json!(""));
    Value::Object(o)
}

pub fn translate_session(v: &Value) -> Value {
    let mut o = v.as_object().cloned().unwrap_or_default();
    rename(&mut o, "em", "at");
    rename(&mut o, "autor", "author");
    rename(&mut o, "sessao", "session");
    rename(&mut o, "motivo", "reason");
    Value::Object(o)
}

/// A legacy project translated in memory, ready to be written.
#[derive(Debug, Default)]
pub struct Translated {
    pub schema: Schema,
    pub graph: Graph,
    pub journal: Vec<JournalEntry>,
    pub sessions: Vec<SessionRecord>,
    /// (kind, id, content type, body)
    pub documents: Vec<(String, String, String, String)>,
    pub root: Option<String>,
    pub id_map: BTreeMap<String, String>,
    pub warnings: Vec<String>,
}

/// Completes missing legacy provenance blocks and returns the original item ids, nodes first.
pub fn complete_missing_provenance(graph: &mut Value) -> Result<Vec<String>> {
    fn plan(items: &[Value]) -> Result<Vec<(usize, &'static str, String)>> {
        items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let item = item.as_object().ok_or_else(|| {
                    ImportError::InvalidGraph(format!("item at index {index} is not an object"))
                })?;
                let field = if item.contains_key("destino") {
                    "procedencia"
                } else {
                    "origem"
                };
                if item.contains_key(field) {
                    return Ok(None);
                }
                let id = item.get("id").and_then(Value::as_str).ok_or_else(|| {
                    ImportError::InvalidGraph(format!("item at index {index} has no string id"))
                })?;
                Ok(Some((index, field, id.to_string())))
            })
            .collect::<Result<Vec<_>>>()
            .map(|items| items.into_iter().flatten().collect())
    }

    let (nodes, edges) = {
        let object = graph
            .as_object()
            .ok_or_else(|| ImportError::InvalidGraph("expected an object".into()))?;
        let nodes = object
            .get("nos")
            .and_then(Value::as_array)
            .ok_or_else(|| ImportError::InvalidGraph("nos must be an array".into()))?;
        let edges = object
            .get("arestas")
            .and_then(Value::as_array)
            .ok_or_else(|| ImportError::InvalidGraph("arestas must be an array".into()))?;
        (plan(nodes)?, plan(edges)?)
    };

    let mut completed = Vec::with_capacity(nodes.len() + edges.len());
    for (collection, items) in [("nos", nodes), ("arestas", edges)] {
        let values = graph
            .get_mut(collection)
            .and_then(Value::as_array_mut)
            .expect("graph collections validated above");
        for (index, field, id) in items {
            values[index]
                .as_object_mut()
                .expect("graph items validated above")
                .insert(field.into(), json!({"criadoPor": "desconhecido"}));
            completed.push(id);
        }
    }
    Ok(completed)
}

fn read_json(path: &Path) -> Result<Value> {
    let text = std::fs::read_to_string(path).map_err(|e| ImportError::Io(path.into(), e))?;
    serde_json::from_str(&text).map_err(|e| ImportError::Json(path.into(), e))
}

fn typed<T: serde::de::DeserializeOwned>(v: Value, what: impl Into<String>) -> Result<T> {
    serde_json::from_value(v).map_err(|source| ImportError::Model {
        what: what.into(),
        source,
    })
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("json") => "application/json",
        Some("jsonl") => "application/x-ndjson",
        Some("md") => "text/markdown",
        Some("toon") => "text/x-toon",
        Some("yaml" | "yml") => "application/yaml",
        _ => "text/plain",
    }
}

/// Files the legacy tools create only while they run: lock files (`.graph.lock`, `.diario.lock`,
/// `.canvas.lock`, `.schema.lock`, `.normativo.lock`, `.uso.lock`, ...) and the temporary files
/// they rename into place (`.graph-*.tmp`, `.uso-*.tmp`, `.transacao/commit.tmp`). They carry no
/// data, so neither import nor export handles them; every other file, hidden or not, is data.
pub fn is_transient(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    (name.starts_with('.') && (name.ends_with(".lock") || name.ends_with(".tmp")))
        || (name == "commit.tmp"
            && path
                .parent()
                .and_then(Path::file_name)
                .is_some_and(|d| d == ".transacao"))
}

/// Content type of documents holding a binary (or non-UTF-8) file: the body is the file in
/// standard base64, no line breaks. [`export`] decodes it back to the original bytes.
pub const BINARY_CONTENT_TYPE: &str = "application/octet-stream;base64";

/// Regular files under `dir` (sorted, hidden ones included). Symlinks and special files are never
/// followed or read: each is reported in `skipped`, as are transient files per [`is_transient`]
/// (silently, they are not data).
fn walk(dir: &Path, out: &mut Vec<PathBuf>, skipped: &mut Vec<String>) -> Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| ImportError::Io(dir.into(), e))?
        .collect::<std::io::Result<_>>()
        .map_err(|e| ImportError::Io(dir.into(), e))?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        let kind = e.file_type().map_err(|e| ImportError::Io(p.clone(), e))?;
        if kind.is_dir() {
            walk(&p, out, skipped)?;
        } else if kind.is_file() {
            if !is_transient(&p) {
                out.push(p);
            }
        } else if kind.is_symlink() {
            skipped.push(format!(
                "skipped symlink {}: links are not followed",
                p.display()
            ));
        } else {
            skipped.push(format!("skipped special file {}", p.display()));
        }
    }
    Ok(())
}

/// `/`-joined relative id of `path` under `base`; `None` when it is not valid UTF-8.
fn relative_id(base: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(base).ok()?;
    let parts: Option<Vec<&str>> = rel.components().map(|c| c.as_os_str().to_str()).collect();
    parts.map(|parts| parts.join("/"))
}

/// Reads and translates `data/<project>/`.
pub fn translate_dir(dir: &Path) -> Result<Translated> {
    let mut t = Translated::default();
    let schema_path = dir.join("schema.json");
    if schema_path.is_file() {
        t.schema = typed(translate_schema(&read_json(&schema_path)?), "schema.json")?;
    }
    let graph_path = dir.join("graph.json");
    if graph_path.is_file() {
        let g = read_json(&graph_path)?;
        t.warnings.extend(missing_provenance_warnings(&g));
        for (i, n) in g
            .get("nos")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let old = str_of(n, "id").unwrap_or_default().to_string();
            let node: kg_core::Node =
                typed(translate_node(n), format!("graph.json nos[{i}] ({old})"))?;
            // identity entries included: the inverse stays exact for custom node types
            t.id_map.insert(old, node.id.clone());
            t.graph.nodes.push(node);
        }
        for (i, e) in g
            .get("arestas")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let old = str_of(e, "id").unwrap_or_default().to_string();
            let edge: kg_core::Edge = typed(
                translate_edge(e),
                format!("graph.json arestas[{i}] ({old})"),
            )?;
            t.id_map.insert(old, edge.id.clone());
            t.graph.edges.push(edge);
        }
        if let Some(tasks) = g.get("tarefas").and_then(Value::as_object) {
            for (id, v) in tasks {
                let task: kg_core::Task =
                    typed(translate_task(id, v), format!("graph.json tarefas.{id}"))?;
                t.graph.tasks.insert(id.clone(), task);
            }
        }
    }
    // node types/relations used by the data but missing from the schema are added (with a warning)
    for n in &t.graph.nodes {
        if !t.schema.node_types.contains(&n.kind) {
            t.warnings
                .push(format!("node type {:?} added to the schema", n.kind));
            t.schema.node_types.push(n.kind.clone());
        }
    }
    for e in &t.graph.edges {
        if !t.schema.relation_types.contains(&e.kind) {
            t.warnings
                .push(format!("relation type {:?} added to the schema", e.kind));
            t.schema.relation_types.push(e.kind.clone());
        }
    }
    for problem in kg_core::ops::validate_graph(&t.graph, &t.schema) {
        t.warnings.push(format!(
            "{}: {}",
            problem.path.unwrap_or_default(),
            problem.message
        ));
    }
    let journal_dir = dir.join("diario");
    if journal_dir.is_dir() {
        let mut files = Vec::new();
        walk(&journal_dir, &mut files, &mut t.warnings)?;
        for f in files
            .iter()
            .filter(|f| f.extension().is_some_and(|e| e == "jsonl"))
        {
            let text = std::fs::read_to_string(f).map_err(|e| ImportError::Io(f.clone(), e))?;
            for (i, line) in text
                .lines()
                .enumerate()
                .filter(|(_, l)| !l.trim().is_empty())
            {
                let v: Value =
                    serde_json::from_str(line).map_err(|e| ImportError::Json(f.clone(), e))?;
                t.journal.push(typed(
                    translate_journal(&v),
                    format!("{}:{}", f.display(), i + 1),
                )?);
            }
        }
    }
    let sessions = dir.join("sessoes.jsonl");
    if sessions.is_file() {
        let text =
            std::fs::read_to_string(&sessions).map_err(|e| ImportError::Io(sessions.clone(), e))?;
        for (i, line) in text
            .lines()
            .enumerate()
            .filter(|(_, l)| !l.trim().is_empty())
        {
            let v: Value =
                serde_json::from_str(line).map_err(|e| ImportError::Json(sessions.clone(), e))?;
            t.sessions.push(typed(
                translate_session(&v),
                format!("sessoes.jsonl:{}", i + 1),
            )?);
        }
    }
    let root = dir.join(".raiz");
    if let Ok(r) = std::fs::read_to_string(&root) {
        t.root = Some(r.trim().to_string()).filter(|r| !r.is_empty());
    }
    let mut files = Vec::new();
    walk(dir, &mut files, &mut t.warnings)?;
    for f in files {
        let Some(id) = relative_id(dir, &f) else {
            t.warnings.push(format!(
                "skipped {}: the file name is not valid UTF-8",
                f.display()
            ));
            continue;
        };
        if !export::safe_relative(&id) {
            t.warnings.push(format!(
                "skipped {id}: the name cannot be written back safely (backslash, colon or NUL)"
            ));
            continue;
        }
        if !id.contains('/') && matches!(id.as_str(), "id-map" | "import-meta") {
            t.warnings.push(format!(
                "skipped {id}: the name is reserved for importer metadata"
            ));
            continue;
        }
        let top = id.split('/').next().unwrap_or_default();
        let kind = if id.contains('/') {
            format!("legacy/{top}")
        } else {
            "legacy".to_string()
        };
        match std::fs::read(&f) {
            Ok(bytes) => match String::from_utf8(bytes) {
                // NUL is valid UTF-8 but not safe in a TEXT column: treat it as binary
                Ok(body) if !body.contains('\0') => {
                    t.documents.push((kind, id, content_type(&f).into(), body))
                }
                Ok(body) => t.documents.push((
                    kind,
                    id,
                    BINARY_CONTENT_TYPE.into(),
                    base64_encode(body.as_bytes()),
                )),
                Err(e) => t.documents.push((
                    kind,
                    id,
                    BINARY_CONTENT_TYPE.into(),
                    base64_encode(e.as_bytes()),
                )),
            },
            Err(e) => t.warnings.push(format!("skipped {id}: {e}")),
        }
    }
    t.documents.push((
        idmap::ID_MAP_KIND.into(),
        idmap::ID_MAP_ID.into(),
        "application/json".into(),
        IdMap::from_pairs(t.id_map.clone()).to_document(),
    ));
    Ok(t)
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub project: String,
    pub nodes: usize,
    pub edges: usize,
    pub tasks: usize,
    pub journal: usize,
    pub sessions: usize,
    pub documents: usize,
    /// Journal entries written by this run (the others were already in the project).
    pub journal_added: usize,
    /// Session records written by this run.
    pub sessions_added: usize,
    /// Documents of an earlier import that the directory no longer has (removed on `replace`).
    pub documents_removed: usize,
    pub warnings: Vec<String>,
}

/// Version written to `legacy/import-meta` by this importer. Databases imported by earlier
/// versions have no such document (see [`ImportState::Unknown`]).
pub const IMPORT_VERSION: u32 = 2;

const META_KIND: &str = "legacy";
const META_ID: &str = "import-meta";

/// Whether a project's import ran to the end, from its `legacy/import-meta` document.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum ImportState {
    /// No such project.
    Missing,
    /// The project exists but has no import metadata: imported by a version before metadata
    /// existed (its binary and hidden files, and the raw journal and session snapshots, were not
    /// kept), or created natively. Export works, with a warning.
    Unknown,
    /// An import started and did not finish: the project may hold a partial import. Run the
    /// import again with `replace` to repair it.
    Importing,
    /// The import finished; `version` is [`IMPORT_VERSION`] at the time of the import.
    Complete { version: u32 },
}

/// Reads the import state of `project`.
pub async fn import_state(store: &dyn Store, project: &str) -> Result<ImportState> {
    if store.get_project(project).await?.is_none() {
        return Ok(ImportState::Missing);
    }
    let Some(document) = store.get_document(project, META_KIND, META_ID).await? else {
        return Ok(ImportState::Unknown);
    };
    let meta: Value = serde_json::from_str(&document.body)
        .map_err(|source| ImportError::Json("legacy/import-meta".into(), source))?;
    Ok(match meta.get("state").and_then(Value::as_str) {
        Some("complete") => ImportState::Complete {
            version: meta
                .get("version")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(IMPORT_VERSION),
        },
        _ => ImportState::Importing,
    })
}

fn meta_body(state: &str, t: &Translated) -> String {
    let mut meta = json!({"version": IMPORT_VERSION, "state": state});
    if state == "complete" {
        meta["nodes"] = json!(t.graph.nodes.len());
        meta["edges"] = json!(t.graph.edges.len());
        meta["tasks"] = json!(t.graph.tasks.len());
        meta["journal"] = json!(t.journal.len());
        meta["sessions"] = json!(t.sessions.len());
        // everything the importer left out on purpose, so a missing file is never a surprise
        meta["skipped"] = json!(
            t.warnings
                .iter()
                .filter(|w| w.starts_with("skipped "))
                .collect::<Vec<_>>()
        );
    }
    serde_json::to_string_pretty(&meta).unwrap_or_default()
}

/// Entries of `wanted` that `existing` does not already hold; duplicates inside `wanted` are
/// kept as many times as `existing` lacks them (multiset difference by serialized form).
fn missing_entries<'a, T: serde::Serialize>(existing: &[T], wanted: &'a [T]) -> Vec<&'a T> {
    let mut held: BTreeMap<String, usize> = BTreeMap::new();
    for entry in existing {
        *held
            .entry(serde_json::to_string(entry).unwrap_or_default())
            .or_default() += 1;
    }
    wanted
        .iter()
        .filter(
            |entry| match held.get_mut(&serde_json::to_string(entry).unwrap_or_default()) {
                Some(count) if *count > 0 => {
                    *count -= 1;
                    false
                }
                _ => true,
            },
        )
        .collect()
}

/// Imports a translated project into the store.
///
/// With `replace`, an existing project becomes what the directory holds: graph, tasks, schema,
/// root and `legacy*` documents are overwritten (documents the directory no longer has are
/// removed). Journal and session logs are append-only: only the entries the project does not hold
/// yet are added, so importing the same directory again never duplicates them.
///
/// Atomicity: the graph, the journal entries, every document and the completion marker are
/// written by one [`Store::commit`], so a failure there leaves nothing of this run. Project
/// creation, schema, root and session appends are separate store calls (the interface has no
/// wider transaction), so before them the marker is set to "importing"; a run that dies in
/// between leaves a project [`import_state`] reports as [`ImportState::Importing`], and importing
/// again with `replace` repairs it without duplicating anything.
pub async fn import(
    store: &dyn Store,
    name: &str,
    t: Translated,
    replace: bool,
) -> Result<ImportReport> {
    let existing = store.get_project(name).await?;
    if existing.is_some() && !replace {
        return Err(ImportError::Exists(name.into()));
    }

    // what the project holds now (nothing, for a new one)
    let (journal_before, sessions_before, before, held) = match &existing {
        Some(_) => {
            let mut held = BTreeMap::new();
            for meta in store.list_documents(name, None).await? {
                if !meta.kind.starts_with("legacy") {
                    continue;
                }
                let body = store
                    .get_document(name, &meta.kind, &meta.id)
                    .await?
                    .map(|d| d.body)
                    .unwrap_or_default();
                held.insert((meta.kind, meta.id), (meta.content_type, body));
            }
            (
                store.journal_range(name, None, None).await?,
                store.sessions(name, u32::MAX).await?,
                store.load_graph(name).await?.0,
                held,
            )
        }
        None => Default::default(),
    };
    let journal_new: Vec<JournalEntry> = missing_entries(&journal_before, &t.journal)
        .into_iter()
        .cloned()
        .collect();
    let sessions_new: Vec<SessionRecord> = missing_entries(&sessions_before, &t.sessions)
        .into_iter()
        .cloned()
        .collect();
    let mut cs = ChangeSet::between(&before, &t.graph);
    let mut wanted: BTreeMap<(String, String), (String, String)> = t
        .documents
        .iter()
        .map(|(kind, id, ct, body)| ((kind.clone(), id.clone()), (ct.clone(), body.clone())))
        .collect();
    wanted.insert(
        (META_KIND.into(), META_ID.into()),
        ("application/json".into(), meta_body("complete", &t)),
    );
    for ((kind, id), (content_type, body)) in &wanted {
        if held.get(&(kind.clone(), id.clone())) != Some(&(content_type.clone(), body.clone())) {
            cs.put_documents.push(kg_core::DocumentWrite {
                kind: kind.clone(),
                id: id.clone(),
                content_type: content_type.clone(),
                body: body.clone(),
            });
        }
    }
    for key in held.keys().filter(|key| !wanted.contains_key(*key)) {
        cs.delete_documents.push(key.clone());
    }
    let documents_removed = cs.delete_documents.len();
    let report = |warnings: Vec<String>| ImportReport {
        project: name.into(),
        nodes: t.graph.nodes.len(),
        edges: t.graph.edges.len(),
        tasks: t.graph.tasks.len(),
        journal: t.journal.len(),
        sessions: t.sessions.len(),
        documents: t.documents.len(),
        journal_added: journal_new.len(),
        sessions_added: sessions_new.len(),
        documents_removed,
        warnings,
    };

    // importing the same directory again changes nothing, not even the revision
    if let Some(project) = &existing
        && cs == ChangeSet::default()
        && journal_new.is_empty()
        && sessions_new.is_empty()
        && project.root == t.root
        && store.get_schema(name).await? == t.schema
    {
        return Ok(report(t.warnings.clone()));
    }

    // put the "importing" marker down first so an interrupted run is detectable
    let importing = meta_body("importing", &t);
    let revision = match existing {
        Some(p) => {
            store
                .put_document(name, META_KIND, META_ID, "application/json", &importing)
                .await?;
            store.put_schema(name, &t.schema).await?;
            store.set_root(name, t.root.as_deref()).await?;
            p.revision
        }
        None => {
            let created = store
                .create_project(name, t.root.as_deref(), &t.schema)
                .await?;
            store
                .put_document(name, META_KIND, META_ID, "application/json", &importing)
                .await?;
            created.revision
        }
    };
    for session in &sessions_new {
        store.append_session(name, session).await?;
    }
    store.commit(name, revision, &cs, &journal_new).await?;
    Ok(report(t.warnings.clone()))
}

fn base64_encode(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

pub(crate) fn base64_decode(body: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(body).ok()
}
