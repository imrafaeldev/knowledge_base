//! Canvas authoring (port of the legacy `canvas.py`): validate, create, update with an optimistic
//! revision, remove, revision snapshots and the maintenance check that marks outdated canvases.
//!
//! Canvases are stored as documents of kind `legacy/canvas` (`canvas/<id>.json`, snapshots in
//! `canvas/.revisoes/<id>/<n>.json`) in the legacy vocabulary, so the original viewer keeps reading them.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use kg_core::canvas_dsl::{self, Options};
use kg_core::lifecycle::effective_status;
use kg_core::sources::{self, SourceState};
use kg_core::time::{self, Timestamp};
use kg_core::{Graph, JournalEntry, KgError, Source, Status, text};
use serde::Serialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::extra::{CANVAS_KIND, canvas_path};
use crate::{Kg, Result, WriteMeta, store_error};

pub const HISTORY_MAX: usize = 20;
pub const SNAPSHOTS_MAX: usize = 10;
const RESERVED: &[&str] = &["indice"];
const PATCH_FIELDS: &[&str] = &[
    "titulo",
    "descricao",
    "tema",
    "blocos",
    "secoes",
    "nos",
    "fontes",
    "tags",
    "trilha",
    "apresentacao",
    "semantica",
    "roteiro",
    "documentacao",
    "mudanca",
];
const REQUIRED_TOP: &[&str] = &["versao", "titulo"];
const NOT_A_FIELD: &[&str] = &[
    "revisao",
    "atualizadoEm",
    "atualizadoPor",
    "historico",
    "id",
];

pub(crate) fn err(code: &str, message: impl Into<String>, hint: &str, path: &str) -> KgError {
    let mut e = KgError::new(code, message);
    if !hint.is_empty() {
        e = e.hint(hint);
    }
    if !path.is_empty() {
        e = e.at(path);
    }
    e
}

fn snapshot_path(id: &str, revision: u64) -> String {
    format!("canvas/.revisoes/{id}/{revision}.json")
}

/// Attempts at a write that lost the race for the project revision (each one re-reads everything).
const WRITE_ATTEMPTS: usize = 25;

/// Snapshots to drop once `current` is stored: only the `SNAPSHOTS_MAX` most recent are kept.
fn pruned_snapshots(stored: &mut Vec<u64>, current: u64) -> Vec<u64> {
    if !stored.contains(&current) {
        stored.push(current);
    }
    stored.sort_unstable_by(|a, b| b.cmp(a));
    stored.iter().copied().skip(SNAPSHOTS_MAX).collect()
}

/// Stored form: sorted keys, two-space indentation and a final newline (as the legacy `serializar`).
pub fn serialize(doc: &Value) -> String {
    fn sorted(v: &Value) -> Value {
        match v {
            Value::Object(o) => {
                let mut keys: Vec<&String> = o.keys().collect();
                keys.sort();
                Value::Object(
                    keys.into_iter()
                        .map(|k| (k.clone(), sorted(&o[k])))
                        .collect(),
                )
            }
            Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
            other => other.clone(),
        }
    }
    serde_json::to_string_pretty(&sorted(doc)).unwrap_or_default() + "\n"
}

/// `sha256` of `{detalhes, resumo, titulo}` as the legacy `json.dumps(sort_keys=True)` writes it.
pub fn node_imprint(title: &str, summary: &str, details: Option<&str>) -> String {
    let s = |v: &str| Value::String(v.to_string()).to_string();
    let body = format!(
        "{{\"detalhes\": {}, \"resumo\": {}, \"titulo\": {}}}",
        details.map(s).unwrap_or_else(|| "null".into()),
        s(summary),
        s(title)
    );
    format!("sha256:{:x}", Sha256::digest(body.as_bytes()))
}

pub fn valid_id(id: &str) -> Result<()> {
    if !canvas_dsl::is_canvas_id(id) || RESERVED.contains(&id) {
        return Err(err(
            "CANVAS_ID_INVALIDO",
            format!("invalid canvas id: '{id}'"),
            "Use kebab-case (lowercase, digits and '-'), up to 80, other than indice",
            "id",
        ));
    }
    Ok(())
}

pub fn slug(title: &str) -> String {
    let s: String = text::slugify(title).chars().take(80).collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "canvas".into() } else { s }
}

/// Node ids cited anywhere in a canvas (top, cards, `grafo` blocks, diagrams, deep claims).
pub fn cited(doc: &Value) -> Vec<String> {
    canvas_dsl::cited_nodes(doc)
}

// ------------------------------------------------------------------ sources (legacy shape ⇄ Source)

fn source_from_legacy(v: &Value) -> Result<Source> {
    // hash and commit are recomputed on write
    Ok(Source {
        hash: None,
        commit: None,
        uncommitted: false,
        ..sources::from_legacy(v)?
    })
}

fn source_to_legacy(s: &Source) -> Value {
    sources::to_legacy(s)
}

fn normalize_sources(
    root: &Path,
    list: &[Value],
    now: Timestamp,
    path_prefix: &str,
) -> Result<Vec<Value>> {
    let mut out: Vec<Source> = Vec::new();
    for (i, f) in list.iter().enumerate() {
        let at = format!("{path_prefix}[{i}]");
        let parsed = source_from_legacy(f).map_err(|e| {
            err(
                "DSL_REFERENCIA_INVALIDA",
                e.message,
                "Check the source path, lines and repo",
                &at,
            )
        })?;
        if let Some((_, kind)) = kg_core::secrets::scan(&source_to_legacy(&parsed))
            .into_iter()
            .next()
        {
            return Err(err(
                "DSL_SEGREDO",
                format!("canvas source: possible secret ({kind})"),
                kg_core::secrets::HINT,
                &at,
            ));
        }
        let normalized = sources::normalize(root, &parsed, now).map_err(|e| {
            err(
                "DSL_REFERENCIA_INVALIDA",
                e.message,
                "Check the source path, lines and repo",
                &at,
            )
        })?;
        out.push(normalized);
    }
    Ok(sources::merge(&[], &out)
        .iter()
        .map(source_to_legacy)
        .collect())
}

// ------------------------------------------------------------------ results

#[derive(Debug, Clone, Serialize)]
pub struct CanvasWrite {
    pub canvas: Value,
    pub warnings: Vec<Value>,
    pub changed: bool,
}

/// What the validator and the writes know about the project.
pub(crate) struct World {
    pub(crate) graph: Graph,
    /// Project revision the whole view was read at (the commit's expected revision).
    revision: i64,
    pub(crate) ids: HashMap<String, String>,
    pub(crate) canvases: Vec<(String, Value)>,
    relation_types: Vec<String>,
    domains: HashSet<String>,
    metrics: HashSet<String>,
}

impl World {
    /// Current id of a node cited by a canvas (legacy ids go through the import map).
    pub(crate) fn resolve<'a>(&'a self, id: &'a str) -> &'a str {
        self.ids.get(id).map(String::as_str).unwrap_or(id)
    }

    fn node(&self, id: &str) -> Option<&kg_core::Node> {
        self.graph.node(self.resolve(id))
    }

    pub(crate) fn options(
        &self,
        body: &Value,
        canvas_id: Option<&str>,
        strict: bool,
        secret_confirmed: bool,
    ) -> Options {
        let mut nodes: HashSet<String> = self.graph.nodes.iter().map(|n| n.id.clone()).collect();
        let mut titles: HashMap<String, String> = self
            .graph
            .nodes
            .iter()
            .map(|n| (n.id.clone(), n.title.clone()))
            .collect();
        let mut obsolete: HashSet<String> = self
            .graph
            .nodes
            .iter()
            .filter(|n| n.cycle.status == Status::Obsolete)
            .map(|n| n.id.clone())
            .collect();
        for (legacy, current) in &self.ids {
            if let Some(n) = self.graph.node(current) {
                nodes.insert(legacy.clone());
                titles.insert(legacy.clone(), n.title.clone());
                if n.cycle.status == Status::Obsolete {
                    obsolete.insert(legacy.clone());
                }
            }
        }
        let raw = body.to_string();
        let needs_canvases = body.get("trilha").is_some() || raw.contains("#c=");
        let canvases = needs_canvases.then(|| {
            self.canvases
                .iter()
                .map(|(id, d)| {
                    (
                        id.clone(),
                        d.get("secoes")
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                            .filter_map(|s| s.get("id").and_then(Value::as_str))
                            .map(str::to_string)
                            .collect(),
                    )
                })
                .collect()
        });
        let trails = if needs_canvases {
            self.canvases
                .iter()
                .filter(|(_, d)| d.get("trilha").is_some())
                .map(|(id, _)| id.clone())
                .collect()
        } else {
            HashSet::new()
        };
        Options {
            nodes: Some(nodes),
            relation_types: Some(self.relation_types.clone()),
            canvases,
            trail_canvases: trails,
            canvas_id: canvas_id.map(str::to_string),
            metrics: Some(self.metrics.clone()),
            node_titles: titles,
            obsolete_nodes: obsolete,
            domains: Some(self.domains.clone()),
            allow_system: false,
            strict,
            secret_confirmed,
        }
    }

    fn imprints(&self, doc: &Value) -> Map<String, Value> {
        doc.get("nos")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter_map(|id| {
                self.node(id).map(|n| {
                    (
                        id.to_string(),
                        json!(node_imprint(&n.title, &n.summary, n.details.as_deref())),
                    )
                })
            })
            .collect()
    }

    fn link(&self, doc: &mut Value) {
        doc["impressoes"] = Value::Object(self.imprints(doc));
        doc["estado"] = json!("atual");
        if let Some(o) = doc.as_object_mut() {
            o.remove("divergencias");
        }
    }
}

pub(crate) fn body_of(doc: &Value) -> Value {
    Value::Object(
        doc.as_object()
            .map(|o| {
                o.iter()
                    .filter(|(k, _)| !canvas_dsl::SYSTEM_FIELDS.contains(&k.as_str()))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect()
            })
            .unwrap_or_default(),
    )
}

fn changed_fields(before: &Value, after: &Value) -> Vec<String> {
    let empty = Map::new();
    let (a, b) = (
        before.as_object().unwrap_or(&empty),
        after.as_object().unwrap_or(&empty),
    );
    let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter(|k| !NOT_A_FIELD.contains(&k.as_str()) && a.get(*k) != b.get(*k))
        .cloned()
        .collect()
}

fn record_history(
    doc: &mut Value,
    now: Timestamp,
    by: &str,
    note: Option<&str>,
    session: Option<&str>,
) {
    let mut entry = json!({"revisao": doc["revisao"], "em": time::format(now), "por": by, "sessao": session.unwrap_or_default()});
    if let Some(n) = note.filter(|n| !n.is_empty()) {
        entry["nota"] = json!(n);
    }
    let mut history: Vec<Value> = doc
        .get("historico")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    history.push(entry);
    let skip = history.len().saturating_sub(HISTORY_MAX);
    doc["historico"] = Value::Array(history.into_iter().skip(skip).collect());
}

fn intermediate_authors(doc: &Value, asked: u64) -> Vec<Value> {
    doc.get("historico")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|h| h.get("revisao").and_then(Value::as_u64).unwrap_or(0) > asked)
        .map(|h| json!({"revisao": h.get("revisao"), "por": h.get("por"), "em": h.get("em"), "nota": h.get("nota")}))
        .collect()
}

impl Kg {
    pub(crate) async fn world(&self, project: &str) -> Result<World> {
        // The revision comes first: anything read after it is at least as new, so a commit at this
        // revision fails (and the caller retries) if any writer got in between.
        let (graph, revision) = self.graph(project).await?;
        let ids = self.id_map(project).await?;
        let schema = self.schema(project).await?;
        let mut relation_types = schema.relation_types.clone();
        let mut metrics: HashSet<String> = kg_core::measurements::catalog(&schema)
            .unwrap_or_default()
            .into_iter()
            .map(|m| m.id)
            .collect();
        if let Some(doc) = self
            .store
            .get_document(project, "legacy", "schema.json")
            .await
            .map_err(store_error)?
            && let Ok(v) = serde_json::from_str::<Value>(&doc.body)
        {
            for r in v
                .get("tiposRelacao")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                if !relation_types.iter().any(|x| x == r) {
                    relation_types.push(r.to_string());
                }
            }
            metrics.extend(
                v.get("metricas")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|m| m.get("id").and_then(Value::as_str))
                    .map(str::to_string),
            );
        }
        let canvases = self
            .canvases(project)
            .await?
            .into_iter()
            .map(|(r, v)| (r.id, v))
            .collect();
        Ok(World {
            graph,
            revision,
            ids,
            canvases,
            relation_types,
            domains: schema.domains.iter().map(|d| d.id.clone()).collect(),
            metrics,
        })
    }

    pub(crate) async fn stored_canvas(&self, project: &str, id: &str) -> Result<Option<Value>> {
        match self
            .store
            .get_document(project, CANVAS_KIND, &canvas_path(id))
            .await
            .map_err(store_error)?
        {
            None => Ok(None),
            Some(d) => serde_json::from_str(&d.body).map(Some).map_err(|e| {
                err(
                    "CANVAS_CORROMPIDO",
                    format!("{id}.json is not valid JSON: {e}"),
                    "",
                    "",
                )
            }),
        }
    }

    /// One atomic write: the canvases, their revision snapshots and the journal go in a single
    /// `Store::commit` at the revision the caller read. `Ok(false)` means someone else committed in
    /// between and the whole read-validate-write cycle must be redone.
    async fn commit_canvases(
        &self,
        project: &str,
        revision: i64,
        puts: Vec<(String, &Value)>,
        deletes: Vec<String>,
        journal: Vec<JournalEntry>,
    ) -> Result<bool> {
        let cs = kg_core::ChangeSet {
            put_documents: puts
                .into_iter()
                .map(|(id, doc)| kg_core::DocumentWrite {
                    kind: CANVAS_KIND.into(),
                    id,
                    content_type: "application/json".into(),
                    body: serialize(doc),
                })
                .collect(),
            delete_documents: deletes
                .into_iter()
                .map(|id| (CANVAS_KIND.to_string(), id))
                .collect(),
            ..Default::default()
        };
        match self.store.commit(project, revision, &cs, &journal).await {
            Ok(_) => Ok(true),
            Err(kg_store::StoreError::Conflict { .. }) => {
                // let the winner finish and the others spread out before the next round
                tokio::task::yield_now().await;
                Ok(false)
            }
            Err(e) => Err(store_error(e)),
        }
    }

    fn canvas_event(
        operation: &str,
        id: &str,
        meta: &WriteMeta,
        now: Timestamp,
        fields: Option<Vec<String>>,
    ) -> JournalEntry {
        let mut extra = std::collections::BTreeMap::new();
        if let Some(f) = fields {
            extra.insert("fields".to_string(), json!(f));
        }
        JournalEntry {
            at: now,
            operation: operation.into(),
            id: id.into(),
            nature: "canvas".into(),
            by: meta.by.clone(),
            session: meta.session.clone(),
            task: meta.task.clone(),
            extra,
        }
    }

    fn contended() -> KgError {
        KgError::conflict("the project kept changing under this write; try again")
    }

    fn author(meta: &WriteMeta) -> Result<String> {
        meta.by
            .clone()
            .filter(|b| !b.trim().is_empty())
            .ok_or_else(|| {
                KgError::new("AUTHOR_MISSING", "who writes is unknown")
                    .at("by")
                    .hint("pass 'by' or set KG_AGENT")
            })
    }

    fn reject_change_field(body: &Value) -> Result<()> {
        if body.get("mudanca").is_some() {
            return Err(err(
                "DSL_CAMPO_DO_SISTEMA",
                "'mudanca' belongs only to a Change canvas",
                "Publish it through the Change or remove the field",
                "mudanca",
            ));
        }
        Ok(())
    }

    /// Validates without writing; the warnings come back (with `strict`, editorial ones are an error).
    pub async fn canvas_validate(
        &self,
        project: &str,
        doc: &Value,
        strict: bool,
        id: Option<&str>,
        secret_confirmed: bool,
    ) -> Result<Vec<Value>> {
        let world = self.world(project).await?;
        let mut body = doc.clone();
        if !body.is_object() {
            return Err(err(
                "DSL_ESQUEMA_INVALIDO",
                "the canvas must be a JSON object",
                "",
                "",
            ));
        }
        if let Some(list) = body.get("fontes").and_then(Value::as_array).cloned() {
            normalize_sources(&self.root(project).await?, &list, time::now(), "fontes")?;
        }
        body.as_object_mut()
            .unwrap()
            .entry("versao")
            .or_insert(json!(canvas_dsl::VERSION));
        Self::reject_change_field(&body)?;
        canvas_dsl::validate(&body, &world.options(&body, id, strict, secret_confirmed))
    }

    pub async fn canvas_create(
        &self,
        project: &str,
        doc: &Value,
        id: Option<&str>,
        meta: &WriteMeta,
        secret_confirmed: bool,
    ) -> Result<CanvasWrite> {
        self.canvas_create_with(project, doc, id, meta, secret_confirmed, &[], &[])
            .await
    }

    /// [`Kg::canvas_create`] plus `extra_sources` (appended to the document's `fontes`, in the
    /// short or object form) and `extra_nodes` (node ids joined to its `nos`, without repeats).
    #[allow(clippy::too_many_arguments)]
    pub async fn canvas_create_with(
        &self,
        project: &str,
        doc: &Value,
        id: Option<&str>,
        meta: &WriteMeta,
        secret_confirmed: bool,
        extra_sources: &[Value],
        extra_nodes: &[String],
    ) -> Result<CanvasWrite> {
        let by = Self::author(meta)?;
        let now = time::now();
        let Some(map) = doc.as_object() else {
            return Err(err(
                "DSL_ESQUEMA_INVALIDO",
                "the canvas must be a JSON object",
                "",
                "",
            ));
        };
        for f in canvas_dsl::SYSTEM_FIELDS {
            if map.contains_key(f) {
                return Err(err(
                    "DSL_CAMPO_DO_SISTEMA",
                    format!("'{f}' is set by the kg, not by the agent"),
                    "Remove the field; the id and the revision go in their own arguments",
                    f,
                ));
            }
        }
        let mut body = doc.clone();
        body.as_object_mut()
            .unwrap()
            .entry("versao")
            .or_insert(json!(canvas_dsl::VERSION));
        if let Some(t) = body.get("tags").and_then(Value::as_array) {
            body["tags"] = json!(text::tags(t.iter().filter_map(Value::as_str)));
        }
        if !extra_sources.is_empty() {
            let mut all = body.get("fontes").and_then(Value::as_array).cloned().unwrap_or_default();
            all.extend(extra_sources.iter().cloned());
            body["fontes"] = Value::Array(all);
        }
        if !extra_nodes.is_empty() {
            let mut all: Vec<Value> = body.get("nos").and_then(Value::as_array).cloned().unwrap_or_default();
            for node in extra_nodes {
                if !all.iter().any(|v| v.as_str() == Some(node)) {
                    all.push(json!(node));
                }
            }
            body["nos"] = Value::Array(all);
        }
        let cid = id.map(str::to_string).unwrap_or_else(|| {
            slug(
                body.get("titulo")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            )
        });
        valid_id(&cid)?;
        for _ in 0..WRITE_ATTEMPTS {
            let world = self.world(project).await?;
            if self.stored_canvas(project, &cid).await?.is_some() {
                return Err(err(
                    "CANVAS_JA_EXISTE",
                    format!("the canvas '{cid}' already exists"),
                    "Use canvas_update with the revision, or another id",
                    "id",
                ));
            }
            Self::reject_change_field(&body)?;
            let warnings = canvas_dsl::validate(
                &body,
                &world.options(&body, Some(&cid), false, secret_confirmed),
            )?;
            let root = self.root(project).await?;
            let mut doc = body.clone();
            if let Some(list) = body.get("fontes").and_then(Value::as_array).cloned() {
                doc["fontes"] = json!(normalize_sources(&root, &list, now, "fontes")?);
            }
            for (k, v) in [
                ("id", json!(cid)),
                ("revisao", json!(1)),
                ("criadoEm", json!(time::format(now))),
                ("atualizadoEm", json!(time::format(now))),
                ("criadoPor", json!(by)),
                ("atualizadoPor", json!(by)),
            ] {
                doc[k] = v;
            }
            world.link(&mut doc);
            self.deep_before_save(project, &root, &mut doc, None, true, now)
                .await?;
            record_history(
                &mut doc,
                now,
                &by,
                meta.note.as_deref(),
                meta.session.as_deref(),
            );
            let committed = self
                .commit_canvases(
                    project,
                    world.revision,
                    vec![(canvas_path(&cid), &doc)],
                    Vec::new(),
                    vec![Self::canvas_event("create", &cid, meta, now, None)],
                )
                .await?;
            if committed {
                return Ok(CanvasWrite {
                    canvas: doc,
                    warnings,
                    changed: true,
                });
            }
        }
        Err(Self::contended())
    }

    /// Applies a patch (top fields replaced whole; null removes) if the canvas is still at `revision`.
    #[allow(clippy::too_many_arguments)]
    pub async fn canvas_update(
        &self,
        project: &str,
        id: &str,
        patch: &Value,
        revision: Option<u64>,
        review: bool,
        meta: &WriteMeta,
        secret_confirmed: bool,
    ) -> Result<CanvasWrite> {
        let by = Self::author(meta)?;
        let now = time::now();
        let Some(p) = patch.as_object() else {
            return Err(err(
                "DSL_ESQUEMA_INVALIDO",
                "the patch must be a JSON object",
                "Send only the fields that change",
                "",
            ));
        };
        for k in p.keys() {
            if canvas_dsl::SYSTEM_FIELDS.contains(&k.as_str()) {
                return Err(err(
                    "DSL_CAMPO_DO_SISTEMA",
                    format!("'{k}' is set by the kg"),
                    "Remove the field from the patch",
                    k,
                ));
            }
            if !PATCH_FIELDS.contains(&k.as_str()) {
                return Err(err(
                    "DSL_ESQUEMA_INVALIDO",
                    format!("unknown field in the patch: {k}"),
                    &format!("Accepted fields: {}", PATCH_FIELDS.join(", ")),
                    k,
                ));
            }
        }
        let Some(revision) = revision else {
            return Err(err(
                "CANVAS_REVISAO_AUSENTE",
                "give the expected revision",
                "Read it with canvas_get",
                "revisao",
            ));
        };
        valid_id(id)?;
        for _ in 0..WRITE_ATTEMPTS {
            let world = self.world(project).await?;
            let previous = self.stored_canvas(project, id).await?.ok_or_else(|| {
                err(
                    "CANVAS_NAO_ENCONTRADO",
                    format!("canvas not found: {id}"),
                    "List them with canvas_list",
                    "id",
                )
            })?;
            let current = previous.get("revisao").and_then(Value::as_u64).unwrap_or(0);
            if current != revision {
                return Err(self.conflict(project, id, revision, &previous).await);
            }
            let mut body = body_of(&previous);
            for (k, v) in p {
                if v.is_null() {
                    if REQUIRED_TOP.contains(&k.as_str()) {
                        return Err(err(
                            "DSL_ESQUEMA_INVALIDO",
                            format!("'{k}' is required and cannot be removed"),
                            "",
                            k,
                        ));
                    }
                    body.as_object_mut().unwrap().remove(k);
                } else {
                    body[k.as_str()] = v.clone();
                }
            }
            if p.contains_key("tags")
                && let Some(t) = body.get("tags").and_then(Value::as_array)
            {
                body["tags"] = json!(text::tags(t.iter().filter_map(Value::as_str)));
            }
            Self::reject_change_field(&body)?;
            let warnings = canvas_dsl::validate(
                &body,
                &world.options(&body, Some(id), false, secret_confirmed),
            )?;
            let root = self.root(project).await?;
            if (p.contains_key("fontes") || review) && body.get("fontes").is_some() {
                let list = body["fontes"].as_array().cloned().unwrap_or_default();
                body["fontes"] = json!(normalize_sources(&root, &list, now, "fontes")?);
            }
            let mut doc = body;
            for k in canvas_dsl::SYSTEM_FIELDS {
                if let Some(v) = previous.get(k) {
                    doc[k] = v.clone();
                }
            }
            if p.contains_key("nos") || p.contains_key("fontes") || review {
                world.link(&mut doc);
            }
            self.deep_before_save(
                project,
                &root,
                &mut doc,
                Some(&previous),
                p.contains_key("documentacao"),
                now,
            )
            .await?;
            if doc == previous {
                return Ok(CanvasWrite {
                    canvas: previous,
                    warnings,
                    changed: false,
                });
            }
            doc["revisao"] = json!(current + 1);
            doc["atualizadoEm"] = json!(time::format(now));
            doc["atualizadoPor"] = json!(by);
            let note = meta
                .note
                .clone()
                .or_else(|| review.then(|| "revisado".to_string()));
            record_history(&mut doc, now, &by, note.as_deref(), meta.session.as_deref());
            let mut stored = self.canvas_snapshots(project, id).await?;
            let pruned = pruned_snapshots(&mut stored, current);
            let committed = self
                .commit_canvases(
                    project,
                    world.revision,
                    vec![
                        (snapshot_path(id, current), &previous),
                        (canvas_path(id), &doc),
                    ],
                    pruned.into_iter().map(|r| snapshot_path(id, r)).collect(),
                    vec![Self::canvas_event(
                        "update",
                        id,
                        meta,
                        now,
                        Some(changed_fields(&previous, &doc)),
                    )],
                )
                .await?;
            if committed {
                return Ok(CanvasWrite {
                    canvas: doc,
                    warnings,
                    changed: true,
                });
            }
        }
        Err(Self::contended())
    }

    /// Revisions with a stored snapshot.
    pub async fn canvas_snapshots(&self, project: &str, id: &str) -> Result<Vec<u64>> {
        let prefix = format!("canvas/.revisoes/{id}/");
        Ok(self
            .store
            .list_documents(project, Some(CANVAS_KIND))
            .await
            .map_err(store_error)?
            .into_iter()
            .filter_map(|m| {
                m.id.strip_prefix(&prefix)
                    .and_then(|r| r.strip_suffix(".json"))
                    .and_then(|n| n.parse().ok())
            })
            .collect())
    }

    /// Structural diff between two revisions of a canvas (default: the previous one → the current).
    pub async fn canvas_diff(
        &self,
        project: &str,
        id: &str,
        from: Option<u64>,
        to: Option<u64>,
    ) -> Result<Value> {
        let current = self.canvas(project, id).await?;
        let now = current["revisao"].as_u64().unwrap_or(1);
        let to = to.unwrap_or(now);
        let from = from.unwrap_or(to.saturating_sub(1).max(1));
        let a = self.canvas_revision(project, id, from).await.map_err(|e| e.at("from"))?;
        let b = self.canvas_revision(project, id, to).await.map_err(|e| e.at("to"))?;
        Ok(kg_core::canvas_diff::compare(&a, &b))
    }

    /// Validates stored canvases (one, or all) as they are: `[{id, valid, warnings | error}]`.
    /// `strict` turns the editorial warnings into errors.
    pub async fn canvas_validate_stored(
        &self,
        project: &str,
        id: Option<&str>,
        strict: bool,
    ) -> Result<Vec<Value>> {
        let docs: Vec<Value> = match id {
            Some(id) => vec![self.canvas(project, id).await?],
            None => self.canvases(project).await?.into_iter().map(|(_, doc)| doc).collect(),
        };
        let mut out = Vec::with_capacity(docs.len());
        for doc in docs {
            let doc_id = doc["id"].as_str().unwrap_or_default().to_string();
            let mut body = doc.clone();
            if let Some(object) = body.as_object_mut() {
                object.retain(|k, _| !canvas_dsl::SYSTEM_FIELDS.contains(&k.as_str()));
            }
            out.push(match self.canvas_validate(project, &body, strict, Some(&doc_id), false).await {
                Ok(warnings) => json!({"id": doc_id, "valid": true, "warnings": warnings}),
                Err(error) => json!({"id": doc_id, "valid": false, "error": error}),
            });
        }
        Ok(out)
    }

    /// The content of an earlier revision (error with the stored ones when missing).
    pub async fn canvas_revision(&self, project: &str, id: &str, revision: u64) -> Result<Value> {
        valid_id(id)?;
        if revision == 0 {
            return Err(err(
                "DSL_ESQUEMA_INVALIDO",
                format!("invalid revision: {revision}"),
                "Use the revision number",
                "revisao",
            ));
        }
        if let Some(d) = self
            .store
            .get_document(project, CANVAS_KIND, &snapshot_path(id, revision))
            .await
            .map_err(store_error)?
        {
            return serde_json::from_str(&d.body).map_err(|e| KgError::invalid(e.to_string()));
        }
        let current = self.stored_canvas(project, id).await?;
        if let Some(c) = current
            .as_ref()
            .filter(|c| c.get("revisao").and_then(Value::as_u64) == Some(revision))
        {
            return Ok(c.clone());
        }
        let mut stored = self.canvas_snapshots(project, id).await?;
        stored.sort_unstable();
        let shown = if stored.is_empty() {
            "none".to_string()
        } else {
            stored
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        };
        let now = current
            .and_then(|c| c.get("revisao").and_then(Value::as_u64))
            .map(|r| format!("; the current one is {r}"))
            .unwrap_or_default();
        Err(err(
            "REVISAO_INEXISTENTE",
            format!("revision {revision} of {id} not stored"),
            &format!("Stored: {shown}{now}"),
            "revisao",
        ))
    }

    async fn conflict(&self, project: &str, id: &str, asked: u64, current: &Value) -> KgError {
        let authors = intermediate_authors(current, asked);
        let summary = match self.canvas_revision(project, id, asked).await {
            Ok(old) => canvas_dsl_summary(&old, current),
            Err(_) => Vec::new(),
        };
        let who: Vec<&str> = authors
            .iter()
            .filter_map(|a| a.get("por").and_then(Value::as_str))
            .collect();
        let mut message = format!(
            "revision {asked} is outdated: the current one is {}",
            current.get("revisao").and_then(Value::as_u64).unwrap_or(0)
        );
        if !who.is_empty() {
            message.push_str(&format!(" ({} changed it since)", who.join(", ")));
        }
        if !summary.is_empty() {
            message.push_str(&format!("; diff: {}", summary.join("; ")));
        }
        err("CANVAS_REVISAO_CONFLITANTE", message, "Read the canvas again (canvas_get), check the diff, reapply your change on the current version and send the current revision", "revisao")
            .with_errors(authors)
    }

    pub async fn canvas_remove(
        &self,
        project: &str,
        id: &str,
        revision: Option<u64>,
        meta: &WriteMeta,
    ) -> Result<Value> {
        Self::author(meta)?;
        let Some(revision) = revision else {
            return Err(err(
                "CANVAS_REVISAO_AUSENTE",
                "give the expected revision",
                "Read it with canvas_get",
                "revisao",
            ));
        };
        valid_id(id)?;
        for _ in 0..WRITE_ATTEMPTS {
            let world = self.world(project).await?;
            let doc = self.stored_canvas(project, id).await?.ok_or_else(|| {
                err(
                    "CANVAS_NAO_ENCONTRADO",
                    format!("canvas not found: {id}"),
                    "List them with canvas_list",
                    "id",
                )
            })?;
            if doc.get("revisao").and_then(Value::as_u64) != Some(revision) {
                return Err(self.conflict(project, id, revision, &doc).await);
            }
            let mut deletes = vec![canvas_path(id)];
            deletes.extend(
                self.canvas_snapshots(project, id)
                    .await?
                    .into_iter()
                    .map(|r| snapshot_path(id, r)),
            );
            let committed = self
                .commit_canvases(
                    project,
                    world.revision,
                    Vec::new(),
                    deletes,
                    vec![Self::canvas_event("remove", id, meta, time::now(), None)],
                )
                .await?;
            if committed {
                return Ok(doc);
            }
        }
        Err(Self::contended())
    }

    /// Deep documentation rules that need other canvases (pages point to a plan; an index is reviewed
    /// only when every stage, check and page is ready).
    async fn deep_before_save(
        &self,
        project: &str,
        root: &Path,
        doc: &mut Value,
        previous: Option<&Value>,
        resubmitted: bool,
        now: Timestamp,
    ) -> Result<()> {
        let Some(dd) = doc.get("documentacao").cloned().filter(Value::is_object) else {
            return Ok(());
        };
        if dd.get("papel").and_then(Value::as_str) == Some("pagina") {
            let index_id = dd.get("indice").and_then(Value::as_str).unwrap_or_default();
            let index = self
                .stored_canvas(project, index_id)
                .await?
                .ok_or_else(|| {
                    err(
                        "DSL_REFERENCIA_INVALIDA",
                        format!("índice inexistente: {index_id}"),
                        "Crie o índice (papel 'indice') antes das páginas",
                        "documentacao.indice",
                    )
                })?;
            let di = index.get("documentacao").cloned().unwrap_or(Value::Null);
            if di.get("papel").and_then(Value::as_str) != Some("indice") {
                return Err(err(
                    "DSL_REFERENCIA_INVALIDA",
                    format!("o canvas {index_id} não é um índice deep"),
                    "",
                    "documentacao.indice",
                ));
            }
            let page = dd.get("pagina").and_then(Value::as_str).unwrap_or_default();
            if !di
                .get("paginas")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .any(|p| p.get("id").and_then(Value::as_str) == Some(page))
            {
                return Err(err(
                    "DSL_REFERENCIA_INVALIDA",
                    format!("página {page} não está no plano do índice"),
                    "Acrescente a página em 'paginas' do índice antes de criá-la",
                    "documentacao.pagina",
                ));
            }
            return Ok(());
        }
        let changed = previous.is_none() || resubmitted;
        if !changed {
            if let Some(reg) = previous
                .and_then(|p| p.get("documentacao"))
                .and_then(|d| d.get("registro"))
            {
                doc["documentacao"]["registro"] = reg.clone();
            }
            return Ok(());
        }
        if let Some(list) = dd.get("fontes").and_then(Value::as_array) {
            for (i, f) in list.iter().enumerate() {
                let normalized = normalize_sources(
                    root,
                    std::slice::from_ref(&f["fonte"]),
                    now,
                    &format!("documentacao.fontes[{i}].fonte"),
                )
                .map_err(|e| KgError {
                    path: Some(format!("documentacao.fontes[{i}].fonte")),
                    ..e
                })?;
                doc["documentacao"]["fontes"][i]["fonte"] =
                    normalized.into_iter().next().unwrap_or(Value::Null);
            }
        }
        if let Some(o) = doc["documentacao"].as_object_mut() {
            o.remove("registro");
        }
        if dd.get("estado").and_then(Value::as_str) != Some("revisado") {
            return Ok(());
        }
        let Some(previous) = previous else {
            return Err(err(
                "DEEP_REVISAO_INCOMPLETA",
                "o índice nasce como rascunho",
                "Crie com estado 'rascunho' e revise depois, com as páginas e verificações prontas",
                "documentacao.estado",
            ));
        };
        let missing = self.deep_missing(project, doc).await?;
        if !missing.is_empty() {
            return Err(err(
                "DEEP_REVISAO_INCOMPLETA",
                format!(
                    "a coleção ainda não pode ser revisada: {}",
                    missing.join("; ")
                ),
                "Resolva os itens e envie de novo com estado 'revisado'",
                "documentacao.estado",
            ));
        }
        let mut pages = Map::new();
        for p in dd
            .get("paginas")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let cid = p.get("canvas").and_then(Value::as_str).unwrap_or_default();
            if let Some(c) = self.stored_canvas(project, cid).await? {
                pages.insert(
                    cid.to_string(),
                    c.get("revisao").cloned().unwrap_or(Value::Null),
                );
            }
        }
        doc["documentacao"]["registro"] = json!({"revisadoEm": time::format(now), "revisaoIndice": previous.get("revisao").and_then(Value::as_u64).unwrap_or(0) + 1, "paginas": pages});
        Ok(())
    }

    /// Progress of a deep collection (port of `canvas_deep.relatorio`): the plan page by page, the
    /// stages, coverage of the request questions, open findings and what still blocks the review.
    pub async fn canvas_deep(&self, project: &str, id: &str) -> Result<Value> {
        let doc = self.canvas(project, id).await?;
        let dd = doc.get("documentacao").cloned().unwrap_or(Value::Null);
        if dd.get("papel").and_then(Value::as_str) != Some("indice") {
            let hint = format!(
                "Use o id do índice da coleção{}",
                dd.get("indice")
                    .and_then(Value::as_str)
                    .map(|i| format!(" ({i})"))
                    .unwrap_or_default()
            );
            return Err(err(
                "DEEP_NAO_E_INDICE",
                format!("o canvas {id} não é um índice deep"),
                &hint,
                "documentacao.papel",
            ));
        }
        let all: Vec<Value> = self
            .canvases(project)
            .await?
            .into_iter()
            .map(|(_, v)| v)
            .collect();
        let by_id: HashMap<&str, &Value> = all
            .iter()
            .filter_map(|c| Some((c.get("id")?.as_str()?, c)))
            .collect();
        let registry = dd.get("registro").cloned().unwrap_or(Value::Null);
        let list = |v: &Value, key: &str| {
            v.get(key)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        let pages: Vec<Value> = list(&dd, "paginas")
            .into_iter()
            .map(|p| {
                let page = p
                    .get("canvas")
                    .and_then(Value::as_str)
                    .and_then(|c| by_id.get(c));
                let mut out = p.clone();
                out["exists"] = json!(page.is_some());
                out["revision"] = page.map_or(Value::Null, |c| c["revisao"].clone());
                out["state"] = page.map_or(Value::Null, |c| {
                    json!(c.get("estado").and_then(Value::as_str).unwrap_or("atual"))
                });
                out["reviewedAt"] = p
                    .get("canvas")
                    .and_then(Value::as_str)
                    .and_then(|c| registry.get("paginas")?.get(c))
                    .cloned()
                    .unwrap_or(Value::Null);
                out
            })
            .collect();
        let mut natures = Map::new();
        for n in canvas_dsl::deep::NATURES {
            natures.insert((*n).to_string(), json!(0));
        }
        for a in list(&dd, "alegacoes") {
            if let Some(n) = a.get("natureza").and_then(Value::as_str) {
                let count = natures.get(n).and_then(Value::as_u64).unwrap_or(0) + 1;
                natures.insert(n.to_string(), json!(count));
            }
        }
        let coverage = list(&dd, "cobertura");
        let covered: HashSet<&str> = coverage
            .iter()
            .filter(|c| {
                c.get("destinos")
                    .and_then(Value::as_array)
                    .is_some_and(|d| !d.is_empty())
            })
            .filter_map(|c| c.get("pergunta")?.as_str())
            .collect();
        let missing_review = self.deep_missing(project, &doc).await?;
        let level_ids = |n: u64| -> Vec<Value> {
            pages
                .iter()
                .filter(|p| p["nivel"].as_u64() == Some(n))
                .map(|p| p["id"].clone())
                .collect()
        };
        Ok(json!({
            "id": id, "title": doc["titulo"], "revision": doc["revisao"], "state": dd["estado"],
            "effectiveState": canvas_dsl::deep::effective_state(&doc, &all),
            "stages": list(&dd, "etapas").iter().map(|e| json!({
                "id": e["id"], "state": e["estado"], "gaps": e.get("lacunas").cloned().unwrap_or_else(|| json!([]))
            })).collect::<Vec<_>>(),
            "pages": pages,
            "missingPages": pages.iter().filter(|p| p["exists"] == false).map(|p| p["id"].clone()).collect::<Vec<_>>(),
            "byLevel": {"1": level_ids(1), "2": level_ids(2), "3": level_ids(3)},
            "coverage": coverage.iter().map(|c| json!({
                "question": c["pergunta"],
                "destinations": c.get("destinos").and_then(Value::as_array).map_or(0, Vec::len),
                "gap": c.get("lacuna").cloned().unwrap_or(Value::Null)
            })).collect::<Vec<_>>(),
            "questionsWithoutCoverage": dd["pedido"]["perguntas"].as_array().into_iter().flatten()
                .filter(|q| !covered.contains(q["id"].as_str().unwrap_or_default()))
                .map(|q| q["id"].clone()).collect::<Vec<_>>(),
            "openFindings": dd["revisao"]["achados"].as_array().into_iter().flatten()
                .filter(|a| a["estado"] == "aberto").cloned().collect::<Vec<_>>(),
            "claimsByNature": natures,
            "canReview": missing_review.is_empty(),
            "reviewMissing": missing_review,
        }))
    }

    /// What keeps a deep index from being reviewed (empty = it can be).
    pub async fn deep_missing(&self, project: &str, doc: &Value) -> Result<Vec<String>> {
        let dd = &doc["documentacao"];
        let mut missing: Vec<String> = dd["etapas"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|e| e["estado"] != "concluida")
            .map(|e| {
                format!(
                    "etapa {} está {}",
                    e["id"].as_str().unwrap_or(""),
                    e["estado"].as_str().unwrap_or("")
                )
            })
            .collect();
        let checks: HashMap<&str, &str> = dd["revisao"]["verificacoes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| Some((x["tipo"].as_str()?, x["estado"].as_str()?)))
            .collect();
        for t in canvas_dsl::deep::CHECKS {
            let state = checks.get(t).copied().unwrap_or("nao-executada");
            if state != "aprovada" {
                missing.push(format!(
                    "verificação {t} {}",
                    if state == "nao-executada" {
                        "não executada"
                    } else {
                        state
                    }
                ));
            }
        }
        for a in dd["revisao"]["achados"].as_array().into_iter().flatten() {
            if a["severidade"] == "bloqueante" && a["estado"] == "aberto" {
                missing.push(format!(
                    "achado bloqueante aberto: {}",
                    a["id"].as_str().unwrap_or("")
                ));
            }
        }
        let mut levels = HashSet::new();
        let doc_id = doc["id"].as_str().unwrap_or_default();
        for p in dd["paginas"].as_array().into_iter().flatten() {
            let (pid, cid, level) = (
                p["id"].as_str().unwrap_or(""),
                p["canvas"].as_str().unwrap_or(""),
                p["nivel"].as_u64().unwrap_or(0),
            );
            let Some(page) = self.stored_canvas(project, cid).await? else {
                missing.push(format!("página {pid} não existe (canvas {cid})"));
                continue;
            };
            let pd = &page["documentacao"];
            if pd["papel"] != "pagina"
                || pd["indice"].as_str() != Some(doc_id)
                || pd["pagina"].as_str() != Some(pid)
            {
                missing.push(format!(
                    "o canvas {cid} não aponta para este índice como página {pid}"
                ));
            } else if pd["nivel"].as_u64() != Some(level) {
                missing.push(format!(
                    "a página {pid} tem nível {} e o plano diz {level}",
                    pd["nivel"]
                ));
            } else {
                levels.insert(level);
            }
        }
        for (n, name) in [
            (1, "N1 fundamentos"),
            (2, "N2 funcionamento"),
            (3, "N3 implementação"),
        ] {
            if !levels.contains(&n) {
                missing.push(format!("nenhuma página {name}"));
            }
        }
        Ok(missing)
    }

    /// Recomputes local sources and node imprints; marks canvases outdated (source or node changed,
    /// node removed or merged, trail step gone) and relocates moved blocks. Informative lists:
    /// canvases citing suspect nodes and nodes consolidated into a task synthesis.
    pub async fn canvas_verify(
        &self,
        project: &str,
        by: Option<String>,
        dry_run: bool,
    ) -> Result<Value> {
        for _ in 0..WRITE_ATTEMPTS {
            let mut writes: Vec<(String, Value)> = Vec::new();
            let mut journal: Vec<JournalEntry> = Vec::new();
            let world = self.world(project).await?;
            let root = self.root(project).await?;
            let now = time::now();
            let by_id: HashMap<&str, &Value> = world
                .canvases
                .iter()
                .map(|(id, d)| (id.as_str(), d))
                .collect();
            let mut report = json!({"outdated": [], "moved": [], "unavailable": [], "current": 0, "suspectSupport": [], "citeConsolidated": []});
            let meta = WriteMeta {
                by: by.clone().or_else(|| Some("kg-maintenance".into())),
                session: None,
                task: None,
                note: None,
                secret_confirmed: false,
            };
            for (id, original) in &world.canvases {
                let mut doc = original.clone();
                let mut divergences = Vec::new();
                if let Some(list) = doc.get_mut("fontes").and_then(Value::as_array_mut) {
                    for f in list.iter_mut() {
                        let Ok(src) = source_from_legacy(f).map(|mut s| {
                            s.hash = f.get("hash").and_then(Value::as_str).map(str::to_string);
                            s
                        }) else {
                            continue;
                        };
                        let label = format!(
                            "{}:{}",
                            src.repo.as_deref().unwrap_or("workspace"),
                            src.path.as_deref().unwrap_or("")
                        );
                        match sources::verify(&root, &src) {
                            SourceState::Moved(lines) => {
                                f["linhas"] = json!(lines);
                                report["moved"]
                                    .as_array_mut()
                                    .unwrap()
                                    .push(json!({"id": id, "source": label, "lines": lines}));
                            }
                            SourceState::Changed => {
                                divergences.push(format!("source changed: {label}"))
                            }
                            SourceState::Removed => {
                                divergences.push(format!("source removed: {label}"))
                            }
                            SourceState::Unavailable => report["unavailable"]
                                .as_array_mut()
                                .unwrap()
                                .push(json!({"id": id, "source": label})),
                            _ => {}
                        }
                    }
                }
                let imprints = doc.get("impressoes").cloned().unwrap_or(json!({}));
                for nid in doc
                    .get("nos")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .filter_map(Value::as_str)
                {
                    match world.node(nid) {
                        None => divergences.push(format!("node removed: {nid}")),
                        Some(n) => {
                            if imprints.get(nid).and_then(Value::as_str)
                                != Some(
                                    node_imprint(&n.title, &n.summary, n.details.as_deref())
                                        .as_str(),
                                )
                            {
                                divergences.push(format!("node changed: {nid}"));
                            }
                        }
                    }
                }
                for nid in cited(&doc) {
                    if let Some(target) =
                        kg_core::merge::merge_target(&world.graph, world.resolve(&nid))
                    {
                        divergences.push(format!(
                            "node merged: {nid} → {target} (point the reference to the kept node)"
                        ));
                    }
                }
                let steps = doc
                    .get("trilha")
                    .and_then(|t| t.get("passos"))
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                for (i, step) in steps.iter().enumerate() {
                    let i = i + 1;
                    if let Some(target) = step.get("canvas").and_then(Value::as_str) {
                        match by_id.get(target) {
                            None => divergences.push(format!("step {i}: canvas removed: {target}")),
                            Some(t) => {
                                if let Some(sec) = step.get("secao").and_then(Value::as_str)
                                    && !t
                                        .get("secoes")
                                        .and_then(Value::as_array)
                                        .into_iter()
                                        .flatten()
                                        .any(|s| s.get("id").and_then(Value::as_str) == Some(sec))
                                {
                                    divergences.push(format!(
                                        "step {i}: section removed: {sec} ({target})"
                                    ));
                                }
                            }
                        }
                    } else if let Some(n) = step.get("no").and_then(Value::as_str) {
                        match world.node(n) {
                            None => divergences.push(format!("step {i}: node removed: {n}")),
                            Some(node)
                                if effective_status(&node.cycle, now) == Status::Obsolete =>
                            {
                                divergences.push(format!("step {i}: node obsolete: {n}"))
                            }
                            _ => {}
                        }
                    }
                }
                if divergences.is_empty() {
                    doc["estado"] = json!("atual");
                    doc.as_object_mut().unwrap().remove("divergencias");
                    report["current"] = json!(report["current"].as_u64().unwrap_or(0) + 1);
                } else {
                    doc["estado"] = json!("desatualizado");
                    doc["divergencias"] = json!(divergences);
                    report["outdated"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!({"id": id, "divergences": divergences}));
                }
                if serialize(&doc) != serialize(original) && !dry_run {
                    journal.push(Self::canvas_event(
                        "maintenance",
                        id,
                        &meta,
                        now,
                        Some(changed_fields(original, &doc)),
                    ));
                    writes.push((canvas_path(id), doc.clone()));
                }
                let suspects: Vec<Value> = doc
                    .get("nos")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter_map(|nid| world.node(nid).filter(|n| effective_status(&n.cycle, now) == Status::Suspect).map(|n| json!({"id": nid, "title": n.title, "divergences": n.cycle.divergences})))
                    .collect();
                if !suspects.is_empty() {
                    report["suspectSupport"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!({"id": id, "nodes": suspects}));
                }
                let consolidated: Vec<Value> = cited(&doc)
                    .iter()
                    .filter_map(|nid| {
                        world
                            .node(nid)
                            .and_then(|n| kg_core::tasks::consolidated_into(n))
                            .map(|into| json!({"id": nid, "consolidatedInto": into}))
                    })
                    .collect();
                if !consolidated.is_empty() {
                    report["citeConsolidated"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!({"id": id, "nodes": consolidated}));
                }
            }
            report["simulated"] = json!(dry_run);
            if writes.is_empty() {
                return Ok(report);
            }
            let committed = self
                .commit_canvases(
                    project,
                    world.revision,
                    writes.iter().map(|(id, d)| (id.clone(), d)).collect(),
                    Vec::new(),
                    journal,
                )
                .await?;
            if committed {
                return Ok(report);
            }
        }
        Err(Self::contended())
    }
}

/// One-line summary of what changed between two revisions (for the conflict message).
fn canvas_dsl_summary(before: &Value, after: &Value) -> Vec<String> {
    kg_core::canvas_diff::compare(before, after)
        .get("resumo")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|x| {
                    x.as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| x.to_string())
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imprint_matches_python_json_dumps() {
        // python3 -c 'import json,hashlib;print(hashlib.sha256(json.dumps({"titulo":"Fusão","resumo":"a \"b\"\n","detalhes":None},ensure_ascii=False,sort_keys=True).encode()).hexdigest())'
        assert_eq!(
            node_imprint("Fusão", "a \"b\"\n", None),
            "sha256:6a203f68a159fce2c579aace0bd343cecf4e130c8caa8320d82c955bce429ffb"
        );
    }

    #[test]
    fn slugs_and_ids() {
        assert_eq!(slug("Revisão de Fontes!"), "revisao-de-fontes");
        assert_eq!(slug("!!!"), "canvas");
        assert!(valid_id("indice").is_err() && valid_id("a-b").is_ok() && valid_id("A").is_err());
    }
}
