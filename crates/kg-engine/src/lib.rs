//! Use cases over a [`Store`]: every write loads the project graph, applies domain operations
//! from `kg_core::ops`, diffs and commits with optimistic concurrency (retrying on conflict).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use kg_core::lifecycle::effective_status;
use kg_core::ops::{self, Ctx, NewEdge, NewNode, NodePatch};
use kg_core::time::{self, Timestamp};
use kg_core::{
    Actor, ChangeSet, Edge, Graph, JournalEntry, KgError, Nature, Node, Project, ReviewResult,
    Schema, SessionRecord, Status, text,
};
use kg_store::{SourceRef, Store, StoreError};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

mod about;
pub mod canvas;
pub mod canvas_generators;
pub mod changes;
pub mod extra;
pub mod extraction;
mod extract;
pub mod harness;
mod home;
pub mod hooks;
pub mod measurements;
pub mod reads;
pub mod response;
pub mod orchestration;
pub mod search;
pub mod seed;
pub mod semantic;
pub mod ui_cycle;
pub mod usage;
pub mod viewer;
pub mod task_report;
mod source_preview;

pub use search::{
    CanvasText, SearchHit, SearchMode, SearchNature, SearchOptions, SearchReport, SectionHit,
};

pub type Result<T, E = KgError> = std::result::Result<T, E>;

const MAX_ATTEMPTS: usize = 3;
/// Operations one batch accepts (`kg_record`).
pub const MAX_OPERATIONS: usize = 100;

fn duplicate_warning(candidates: &[kg_core::similarity::Candidate]) -> String {
    let summary = candidates
        .iter()
        .map(|candidate| format!("{} ({:.3})", candidate.id, candidate.similarity))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "possible duplicate: {summary} — inspect with kg_show; if it is the same fact, merge it with kg_merge; otherwise record it with kg_update_node/distinctFrom"
    )
}

pub fn store_error(e: StoreError) -> KgError {
    match e {
        StoreError::ProjectNotFound(p) => {
            KgError::not_found(format!("project not found: {p}")).at("project")
        }
        StoreError::ProjectExists(p) => {
            KgError::conflict(format!("project already exists: {p}")).at("project")
        }
        StoreError::Conflict { .. } => {
            KgError::conflict(e.to_string()).hint("retry: the graph changed meanwhile")
        }
        other => KgError::new("STORAGE", other.to_string()),
    }
}

/// Who writes and for which task.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteMeta {
    pub by: Option<String>,
    pub session: Option<String>,
    pub task: Option<String>,
    pub note: Option<String>,
    #[serde(default)]
    pub secret_confirmed: bool,
}

impl WriteMeta {
    fn actor(&self) -> Actor {
        Actor {
            by: self.by.clone(),
            session: self.session.clone(),
        }
    }
}

/// One operation of an atomic batch (`kg_record`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Operation {
    CreateNode {
        /// `$name` other operations of the batch can use in place of the id.
        #[serde(rename = "ref")]
        reference: Option<String>,
        #[serde(flatten)]
        node: NewNode,
    },
    UpdateNode {
        id: String,
        #[serde(flatten)]
        patch: NodePatch,
    },
    Link {
        #[serde(flatten)]
        edge: NewEdge,
    },
    Revalidate {
        id: String,
        result: ReviewResult,
        note: Option<String>,
    },
}

/// An operation of a batch and what applies to it alone.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchOperation {
    #[serde(flatten)]
    pub operation: Operation,
    /// Task of this operation's node (default: the batch's).
    #[serde(default)]
    pub task: Option<String>,
    /// Confirms a secret in this operation only: confirming one never covers the others.
    #[serde(default)]
    pub secret_confirmed: bool,
    /// Why a created node may end the batch without any relation.
    #[serde(default)]
    pub isolated_allowed: Option<String>,
}

impl From<Operation> for BatchOperation {
    fn from(operation: Operation) -> Self {
        Self {
            operation,
            task: None,
            secret_confirmed: false,
            isolated_allowed: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordOutcome {
    pub created: Vec<String>,
    pub refs: BTreeMap<String, String>,
    pub changed: Vec<String>,
    pub revalidated: Vec<String>,
    pub warnings: Vec<String>,
    pub simulated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchErrors {
    pub errors: Vec<KgError>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingItem {
    pub id: String,
    pub nature: Nature,
    /// Node type or edge relation.
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub status: Status,
    pub level: u32,
    /// Days past the review date (negative: still due in the future).
    pub overdue_days: f64,
    /// Times the item was returned, read or used in the last 30 days.
    #[serde(rename = "uses30d")]
    pub uses_30d: i64,
    pub next_review_at: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub divergences: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub project: String,
    pub revision: i64,
    pub nodes: usize,
    pub edges: usize,
    pub open_tasks: usize,
    pub by_type: BTreeMap<String, usize>,
    pub by_status: BTreeMap<String, usize>,
    pub by_domain: BTreeMap<String, usize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Neighborhood {
    pub center: Node,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

/// Narrows [`Kg::pending_with`]; every list matches when any of its entries does.
#[derive(Debug, Clone, Default)]
pub struct PendingOptions {
    /// Also list active items whose review falls within this many days.
    pub window_days: u32,
    /// Node types or edge relations.
    pub types: Vec<String>,
    /// Tags of the node (edges have none).
    pub tags: Vec<String>,
    /// A task: its `task-<id>` tag joins `tags`.
    pub task: Option<String>,
    /// Repositories of the sources (an edge also counts its ends').
    pub repos: Vec<String>,
    /// Domains of the node (an edge counts its ends').
    pub domains: Vec<String>,
    /// Agents that wrote the item (creator, last updater, history).
    pub by: Vec<String>,
}

/// Filters of [`Kg::neighbors_with`].
#[derive(Debug, Clone)]
pub struct NeighborOptions {
    /// Hops from the node, 1 to 3.
    pub depth: u32,
    /// Only edges of these types (empty: every type).
    pub relations: Vec<String>,
    /// Only edges at least this close (0 to 1).
    pub min_proximity: f64,
    /// Keep obsolete edges and nodes.
    pub include_obsolete: bool,
}

impl Default for NeighborOptions {
    fn default() -> Self {
        Self { depth: 1, relations: Vec::new(), min_proximity: 0.0, include_obsolete: false }
    }
}

#[derive(Clone)]
pub struct Kg {
    store: Arc<dyn Store>,
    /// Directory sources resolve against, overriding the project's root (`KG_ROOT`).
    root_override: Option<PathBuf>,
}

fn journal_for(
    before: &Graph,
    cs: &ChangeSet,
    meta: &WriteMeta,
    now: Timestamp,
) -> Vec<JournalEntry> {
    let entry = |operation: &str, id: &str, nature: &str| JournalEntry {
        at: now,
        operation: operation.into(),
        id: id.into(),
        nature: nature.into(),
        by: meta.by.clone(),
        session: meta.session.clone(),
        task: meta.task.clone(),
        extra: Default::default(),
    };
    let mut out = Vec::new();
    for n in &cs.upsert_nodes {
        out.push(entry(
            if before.node(&n.id).is_some() {
                "update"
            } else {
                "create"
            },
            &n.id,
            "node",
        ));
    }
    for e in &cs.upsert_edges {
        out.push(entry(
            if before.edge(&e.id).is_some() {
                "update"
            } else {
                "link"
            },
            &e.id,
            "edge",
        ));
    }
    out.extend(cs.delete_nodes.iter().map(|id| entry("delete", id, "node")));
    out.extend(cs.delete_edges.iter().map(|id| entry("delete", id, "edge")));
    out
}

/// Refs of a batch: `$name` → id of the node created, and the names whose creation failed.
#[derive(Default)]
struct Refs {
    ids: BTreeMap<String, String>,
    failed: HashSet<String>,
}

impl Refs {
    /// The bare name of a `ref` being declared (`$name` or `name`).
    fn declare<'a>(&self, reference: &'a str) -> Result<&'a str> {
        let name = reference.strip_prefix('$').unwrap_or(reference);
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(KgError::new(
                "LOTE_REFERENCIA_INVALIDA",
                format!("invalid ref {reference:?} (use $ followed by letters, digits or hyphens)"),
            )
            .at("ref"));
        }
        if self.ids.contains_key(name) || self.failed.contains(name) {
            return Err(KgError::new(
                "LOTE_REFERENCIA_INVALIDA",
                format!("ref {reference:?} declared twice"),
            )
            .at("ref"));
        }
        Ok(name)
    }

    /// The id behind `id`; errors point at `field`.
    fn resolve(&self, id: &str, field: &str) -> Result<String> {
        let Some(name) = id.strip_prefix('$') else {
            return Ok(id.to_string());
        };
        if let Some(found) = self.ids.get(name) {
            return Ok(found.clone());
        }
        let error = if self.failed.contains(name) {
            KgError::new(
                "LOTE_REFERENCIA_INVALIDA",
                format!("the creation behind {id:?} failed; fix it first"),
            )
            .hint("derived error: it goes away once the operation that failed is fixed")
            .with("consequence", true)
        } else {
            KgError::new(
                "LOTE_REFERENCIA_INVALIDA",
                format!(
                    "ref {id:?} is not declared before its use (declare it in create_node.ref)"
                ),
            )
        };
        Err(error.at(field))
    }
}

/// A batch being applied to the in-memory graph.
struct Batch<'a> {
    meta: &'a WriteMeta,
    out: RecordOutcome,
    refs: Refs,
    /// `(operation, id)` of the nodes created.
    created: Vec<(usize, String)>,
}

impl Batch<'_> {
    fn warn(&mut self, warnings: Vec<String>) {
        for w in warnings {
            if !self.out.warnings.contains(&w) {
                self.out.warnings.push(w);
            }
        }
    }

    fn apply(&mut self, i: usize, op: &BatchOperation, g: &mut Graph, ctx: &Ctx) -> Result<()> {
        let ctx = &Ctx {
            schema: ctx.schema,
            root: ctx.root,
            now: ctx.now,
            actor: ctx.actor.clone(),
            secret_confirmed: op.secret_confirmed,
        };
        let task = op.task.as_deref().or(self.meta.task.as_deref());
        let task_tag = task.and_then(text::task_tag);
        let note = |own: &Option<String>| own.clone().or_else(|| self.meta.note.clone());
        match &op.operation {
            Operation::CreateNode { reference, node } => {
                let name = match reference.as_deref() {
                    Some(r) => Some(self.refs.declare(r)?.to_string()),
                    None => None,
                };
                let mut n = node.clone();
                n.note = note(&n.note);
                n.tags.extend(task_tag);
                let created = match ops::add_node_with_report(g, n, ctx) {
                    Ok(created) => created,
                    Err(e) => {
                        self.refs.failed.extend(name);
                        return Err(e);
                    }
                };
                let id = created.node.id.clone();
                if let Some(name) = name {
                    self.refs.ids.insert(name, id.clone());
                }
                self.out.created.push(id.clone());
                self.created.push((i, id));
                self.warn(kg_core::tasks::register_write(g, &created.node.tags, ctx));
                if !created.possible_duplicates.is_empty() {
                    self.warn(vec![duplicate_warning(&created.possible_duplicates)]);
                }
                self.warn(created.warnings);
            }
            Operation::UpdateNode { id, patch } => {
                let id = self.refs.resolve(id, "id")?;
                let mut patch = patch.clone();
                patch.note = note(&patch.note);
                tag_with_task(g, &id, &mut patch, task)?;
                let mut tags = patch.tags.clone();
                tags.extend(task_tag);
                let r = ops::update_node(g, &id, patch, ctx)?;
                self.warn(kg_core::tasks::register_write(g, &tags, ctx));
                self.warn(kg_core::sources::source_warnings(
                    &r.node.sources,
                    Some(ctx.root),
                ));
                if r.changed {
                    self.out.changed.push(id);
                }
            }
            Operation::Link { edge } => {
                let mut e = edge.clone();
                e.note = note(&e.note);
                e.from = self.refs.resolve(&e.from, "from")?;
                e.to = self.refs.resolve(&e.to, "to")?;
                let r = ops::link(g, e, ctx)?;
                if r.created {
                    self.out.created.push(r.edge.id);
                } else if r.changed {
                    self.out.changed.push(r.edge.id);
                }
            }
            Operation::Revalidate {
                id,
                result,
                note: own,
            } => {
                let id = self.refs.resolve(id, "id")?;
                let r = ops::revalidate(g, &id, *result, note(own).as_deref(), ctx)?;
                self.warn(r.warnings);
                self.out.revalidated.push(id);
            }
        }
        Ok(())
    }

    /// Errors for the nodes created that no live relation touches. An allowed one records the
    /// reason in its history instead.
    fn isolated(&self, operations: &[BatchOperation], g: &mut Graph, ctx: &Ctx) -> Vec<KgError> {
        let mut errors = Vec::new();
        for (i, id) in &self.created {
            let linked = g
                .edges
                .iter()
                .any(|e| e.cycle.status != Status::Obsolete && (e.from == *id || e.to == *id));
            if linked {
                continue;
            }
            let allowed = operations[*i]
                .isolated_allowed
                .as_deref()
                .map(str::trim)
                .filter(|reason| !reason.is_empty());
            match (allowed, g.node_mut(id)) {
                (Some(reason), Some(node)) => kg_core::lifecycle::record_history(
                    &mut node.cycle,
                    ctx.schema,
                    ctx.now,
                    kg_core::HistoryKind::Created,
                    &ctx.actor,
                    Some(&format!("isolated allowed: {reason}")),
                ),
                _ => errors.push(
                    KgError::new(
                        "NO_ILHADO",
                        format!("node {id} would end the batch without any relation"),
                    )
                    .at(format!("operations[{i}]"))
                    .hint("link it in this batch (from/to) or declare isolatedAllowed with the reason"),
                ),
            }
        }
        errors
    }
}

/// The patch plus the task's tag, unless the node already belongs to the task.
fn tag_with_task(graph: &Graph, id: &str, patch: &mut NodePatch, task: Option<&str>) -> Result<()> {
    let Some(task) = task.filter(|t| !t.trim().is_empty()) else {
        return Ok(());
    };
    let (task, tag) = kg_core::tasks::task_id(task)?;
    let member = graph
        .node(id)
        .is_some_and(|n| kg_core::tasks::has_task_tag(&n.tags, &task));
    if !member {
        patch.tags.push(tag);
    }
    Ok(())
}

impl Kg {
    /// An engine that depends on nothing but its store (the process environment is not read).
    pub fn new(store: Arc<dyn Store>) -> Self {
        Self {
            store,
            root_override: None,
        }
    }

    /// Applies the process environment the entry points honor: `KG_ROOT` overrides the directory
    /// sources resolve against.
    pub fn with_env(self) -> Self {
        let root = std::env::var_os("KG_ROOT")
            .filter(|r| !r.is_empty())
            .map(PathBuf::from);
        self.with_root_override(root)
    }

    /// Directory sources resolve against, whatever the project's root says.
    pub fn with_root_override(mut self, root: Option<PathBuf>) -> Self {
        self.root_override = root;
        self
    }

    pub fn store(&self) -> &Arc<dyn Store> {
        &self.store
    }

    pub async fn projects(&self) -> Result<Vec<Project>> {
        self.store.list_projects().await.map_err(store_error)
    }

    pub async fn project(&self, name: &str) -> Result<Project> {
        self.store
            .get_project(name)
            .await
            .map_err(store_error)?
            .ok_or_else(|| KgError::not_found(format!("project not found: {name}")).at("project"))
    }

    pub async fn create_project(
        &self,
        name: &str,
        root: Option<&str>,
        schema: Option<Schema>,
    ) -> Result<Project> {
        if text::slugify(name) != name || name.is_empty() {
            return Err(KgError::invalid(format!(
                "invalid project name: {name:?} (lowercase kebab-case)"
            ))
            .at("name"));
        }
        let schema = schema.unwrap_or_default();
        schema.validate()?;
        self.store
            .create_project(name, root, &schema)
            .await
            .map_err(store_error)
    }

    pub async fn schema(&self, project: &str) -> Result<Schema> {
        self.store.get_schema(project).await.map_err(store_error)
    }

    pub async fn graph(&self, project: &str) -> Result<(Graph, i64)> {
        self.store.load_graph(project).await.map_err(store_error)
    }

    /// Directory sources resolve against: the override (`KG_ROOT` via [`Kg::with_env`]), else the project's root, else the cwd.
    pub async fn root(&self, project: &str) -> Result<PathBuf> {
        if let Some(r) = &self.root_override {
            return Ok(r.clone());
        }
        let p = self.project(project).await?;
        Ok(p.root
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))))
    }

    /// Load → `f` → diff → commit, retried on revision conflicts. With `dry_run`, nothing is written.
    pub async fn write<T, F>(
        &self,
        project: &str,
        meta: &WriteMeta,
        dry_run: bool,
        mut f: F,
    ) -> Result<T>
    where
        F: FnMut(&mut Graph, &Ctx) -> Result<T>,
    {
        let schema = self.schema(project).await?;
        let root = self.root(project).await?;
        for attempt in 1..=MAX_ATTEMPTS {
            let (before, revision) = self.graph(project).await?;
            let mut graph = before.clone();
            let ctx = Ctx {
                schema: &schema,
                root: &root,
                now: time::now(),
                actor: meta.actor(),
                secret_confirmed: meta.secret_confirmed,
            };
            if let Some(task) = meta.task.as_deref().filter(|t| !t.is_empty()) {
                ops::open_task(&mut graph, task, &ctx)?;
            }
            let out = f(&mut graph, &ctx)?;
            let cs = ChangeSet::between(&before, &graph);
            if dry_run || cs.is_empty() {
                return Ok(out);
            }
            let journal = journal_for(&before, &cs, meta, ctx.now);
            match self.store.commit(project, revision, &cs, &journal).await {
                Ok(_) => return Ok(out),
                Err(StoreError::Conflict { .. }) if attempt < MAX_ATTEMPTS => {
                    tracing::debug!(project, attempt, "revision conflict, retrying");
                }
                Err(e) => return Err(store_error(e)),
            }
        }
        unreachable!("the last attempt returns")
    }

    pub async fn add_node(&self, project: &str, node: NewNode, meta: &WriteMeta) -> Result<Node> {
        Ok(self.add_node_with_report(project, node, meta).await?.node)
    }

    pub async fn add_node_with_report(
        &self,
        project: &str,
        node: NewNode,
        meta: &WriteMeta,
    ) -> Result<ops::AddNodeOutcome> {
        let task_tag = meta.task.as_deref().and_then(text::task_tag);
        self.write(project, meta, false, |g, ctx| {
            let mut n = node.clone();
            n.tags.extend(task_tag.clone());
            let mut out = ops::add_node_with_report(g, n, ctx)?;
            out.warnings
                .extend(kg_core::tasks::register_write(g, &out.node.tags, ctx));
            Ok(out)
        })
        .await
    }

    pub async fn update_node(
        &self,
        project: &str,
        id: &str,
        patch: NodePatch,
        meta: &WriteMeta,
    ) -> Result<ops::UpdateOutcome> {
        self.write(project, meta, false, |g, ctx| {
            let mut patch = patch.clone();
            tag_with_task(g, id, &mut patch, meta.task.as_deref())?;
            let mut tags = patch.tags.clone();
            tags.extend(meta.task.as_deref().and_then(text::task_tag));
            let mut out = ops::update_node(g, id, patch, ctx)?;
            out.warnings
                .extend(kg_core::tasks::register_write(g, &tags, ctx));
            Ok(out)
        })
        .await
    }

    pub async fn link(
        &self,
        project: &str,
        edge: NewEdge,
        meta: &WriteMeta,
    ) -> Result<ops::LinkOutcome> {
        self.write(project, meta, false, |g, ctx| {
            ops::link(g, edge.clone(), ctx)
        })
        .await
    }

    pub async fn revalidate(
        &self,
        project: &str,
        id: &str,
        result: ReviewResult,
        meta: &WriteMeta,
    ) -> Result<ops::RevalidateOutcome> {
        self.write(project, meta, false, |g, ctx| {
            ops::revalidate(g, id, result, meta.note.as_deref(), ctx)
        })
        .await
    }

    /// Atomic batch: validates every operation and writes all or nothing. On failure the error
    /// lists every problem with its path (`operations[3].sources[0]`). A node created here may not
    /// end the batch without a relation unless its operation says why (`isolatedAllowed`).
    pub async fn record<O: Into<BatchOperation>>(
        &self,
        project: &str,
        operations: Vec<O>,
        meta: &WriteMeta,
        dry_run: bool,
    ) -> Result<RecordOutcome, BatchErrors> {
        let operations: Vec<BatchOperation> = operations.into_iter().map(Into::into).collect();
        let reject = |error: KgError| BatchErrors {
            errors: vec![error.at("operations")],
        };
        if operations.is_empty() {
            return Err(reject(KgError::invalid(
                "'operations' must be a non-empty list",
            )));
        }
        if operations.len() > MAX_OPERATIONS {
            return Err(reject(
                KgError::invalid(format!(
                    "batch with {} operations; the limit is {MAX_OPERATIONS}",
                    operations.len()
                ))
                .hint("split it into smaller batches"),
            ));
        }
        let mut collected: Vec<KgError> = Vec::new();
        let result = self
            .write(project, meta, dry_run, |g, ctx| {
                collected.clear();
                let mut batch = Batch {
                    meta,
                    out: RecordOutcome {
                        simulated: dry_run,
                        ..Default::default()
                    },
                    refs: Refs::default(),
                    created: Vec::new(),
                };
                for (i, op) in operations.iter().enumerate() {
                    if let Err(e) = batch.apply(i, op, g, ctx) {
                        collected.push(e.within(&format!("operations[{i}]")));
                    }
                }
                collected.extend(batch.isolated(&operations, g, ctx));
                if collected.is_empty() {
                    batch.out.refs = batch.refs.ids;
                    Ok(batch.out)
                } else {
                    Err(KgError::invalid("batch rejected"))
                }
            })
            .await;
        match result {
            Ok(out) => Ok(out),
            Err(_) if !collected.is_empty() => Err(BatchErrors { errors: collected }),
            Err(e) => Err(BatchErrors { errors: vec![e] }),
        }
    }

    pub async fn node(&self, project: &str, id: &str) -> Result<Node> {
        let (g, _) = self.graph(project).await?;
        g.node(id)
            .cloned()
            .ok_or_else(|| KgError::not_found(format!("node not found: {id:?}")).at("id"))
    }

    /// Read-only node context calculated by the core and never persisted.
    pub async fn node_details(&self, project: &str, id: &str) -> Result<Value> {
        let (graph, _) = self.graph(project).await?;
        let node = graph
            .node(id)
            .cloned()
            .ok_or_else(|| KgError::not_found(format!("node not found: {id:?}")).at("id"))?;
        let schema = self.schema(project).await?;
        let mut details =
            serde_json::to_value(&node).map_err(|e| KgError::invalid(e.to_string()))?;
        if let Some(object) = details.as_object_mut() {
            let now = time::now();
            let relations: Vec<_> = graph
                .edges
                .iter()
                .filter(|edge| edge.from == node.id || edge.to == node.id)
                .collect();
            let annotations = kg_core::relations::annotate_many(
                &graph,
                relations.iter().copied(),
                &schema.relation_types,
            );
            object.insert(
                "relations".into(),
                json!(
                    relations
                        .into_iter()
                        .zip(annotations)
                        .map(|(edge, annotation)| {
                            let mut relation = json!({
                                "id": edge.id,
                                "type": edge.kind,
                                "direction": if edge.from == node.id { "out" } else { "in" },
                                "other": if edge.from == node.id { &edge.to } else { &edge.from },
                                "description": edge.description,
                                "proximity": edge.proximity,
                                "status": effective_status(&edge.cycle, now),
                            });
                            if let Some(annotation) = annotation {
                                relation["suggestedType"] = json!(annotation.suggested_type);
                                relation["confidenceSuggestion"] =
                                    json!(annotation.confidence_suggestion);
                                if annotation.inverse_suggestion {
                                    relation["inverseSuggestion"] = json!(true);
                                }
                            }
                            relation
                        })
                        .collect::<Vec<_>>()
                ),
            );
            let aliases = kg_core::aliases::suggested(&node.title, &node.aliases, &schema.synonyms);
            if !aliases.is_empty() {
                object.insert("aliasesSuggested".into(), json!(aliases));
            }
            let domains = kg_core::domains::suggest(&graph, &node, &schema);
            if !domains.is_empty() {
                object.insert("domainSuggested".into(), json!(domains));
            }
            if node.cycle.status != Status::Obsolete {
                let duplicates = kg_core::similarity::candidates(
                    &graph,
                    &node,
                    kg_core::similarity::READ_THRESHOLD,
                    &[],
                );
                if !duplicates.is_empty() {
                    object.insert("possibleDuplicates".into(), json!(duplicates));
                }
            }
        }
        Ok(details)
    }

    /// Read-only edge context calculated on read and never persisted: the edge, its effective
    /// status, the ends (id and title) and the type suggestion, when there is one.
    pub async fn edge_details(&self, project: &str, id: &str) -> Result<Value> {
        let (graph, _) = self.graph(project).await?;
        let edge = graph
            .edges
            .iter()
            .find(|e| e.id == id)
            .cloned()
            .ok_or_else(|| KgError::not_found(format!("edge not found: {id:?}")).at("id"))?;
        let schema = self.schema(project).await?;
        let mut details =
            serde_json::to_value(&edge).map_err(|e| KgError::invalid(e.to_string()))?;
        let end = |node_id: &str| {
            json!({"id": node_id, "title": graph.node(node_id).map(|n| n.title.as_str())})
        };
        details["nature"] = json!("edge");
        details["effectiveStatus"] = json!(effective_status(&edge.cycle, time::now()));
        details["fromNode"] = end(&edge.from);
        details["toNode"] = end(&edge.to);
        if let Some(Some(annotation)) =
            kg_core::relations::annotate_many(&graph, std::iter::once(&edge), &schema.relation_types).into_iter().next()
        {
            details["suggestedType"] = json!(annotation.suggested_type);
            details["confidenceSuggestion"] = json!(annotation.confidence_suggestion);
            if annotation.inverse_suggestion {
                details["inverseSuggestion"] = json!(true);
            }
        }
        Ok(details)
    }

    /// A node (see [`Kg::node_details`]) or an edge (see [`Kg::edge_details`]) by id; an edge id is
    /// `from|type|to`.
    pub async fn item_details(&self, project: &str, id: &str) -> Result<Value> {
        let (graph, _) = self.graph(project).await?;
        if graph.node(id).is_none() && graph.edges.iter().any(|e| e.id == id) {
            return self.edge_details(project, id).await;
        }
        self.node_details(project, id).await
    }

    /// Nodes and edges within `depth` hops of a node.
    pub async fn neighbors(&self, project: &str, id: &str, depth: u32) -> Result<Neighborhood> {
        let options = NeighborOptions { depth, ..Default::default() };
        self.neighbors_with(project, id, &options).await
    }

    /// [`Kg::neighbors`] with filters: only edges of the `relations` types (all when empty) and
    /// at least `min_proximity` close; obsolete edges and nodes stay out unless
    /// `include_obsolete`. Nodes come nearest first, then by proximity of the edge that led to
    /// them, then by id.
    pub async fn neighbors_with(
        &self,
        project: &str,
        id: &str,
        options: &NeighborOptions,
    ) -> Result<Neighborhood> {
        let (g, _) = self.graph(project).await?;
        let schema = self.schema(project).await?;
        let center = g
            .node(id)
            .cloned()
            .ok_or_else(|| KgError::not_found(format!("node not found: {id:?}")).at("id"))?;
        if !(1..=3).contains(&options.depth) {
            return Err(KgError::invalid("depth must be between 1 and 3").at("depth"));
        }
        let out_of_the_way = |n: &Node| {
            n.cycle.status == Status::Obsolete || kg_core::tasks::consolidated_into(n).is_some()
        };
        let allowed = |e: &Edge| {
            (options.include_obsolete || e.cycle.status != Status::Obsolete)
                && (options.relations.is_empty() || options.relations.contains(&e.kind))
                && e.proximity >= options.min_proximity
        };
        let mut seen: HashSet<&str> = HashSet::from([center.id.as_str()]);
        let mut frontier = vec![center.id.as_str()];
        // node id → (depth, proximity of the edge that reached it)
        let mut reached: HashMap<&str, (u32, f64)> = HashMap::new();
        let mut edges: Vec<Edge> = Vec::new();
        let mut edge_ids = HashSet::new();
        for hop in 1..=options.depth {
            let mut next = Vec::new();
            for nid in frontier {
                for e in g.edges_of(nid).filter(|e| allowed(e)) {
                    let other = if e.from == nid {
                        e.to.as_str()
                    } else {
                        e.from.as_str()
                    };
                    let Some(node) = g.node(other) else { continue };
                    if seen.contains(other) {
                        if edge_ids.insert(e.id.as_str()) {
                            edges.push(e.clone());
                        }
                        continue;
                    }
                    if !options.include_obsolete && out_of_the_way(node) {
                        continue;
                    }
                    if edge_ids.insert(e.id.as_str()) {
                        edges.push(e.clone());
                    }
                    seen.insert(other);
                    reached.insert(other, (hop, e.proximity));
                    next.push(other);
                }
            }
            frontier = next;
        }
        let annotations =
            kg_core::relations::annotate_many(&g, edges.iter(), &schema.relation_types);
        for (edge, annotation) in edges.iter_mut().zip(annotations) {
            if let Some(annotation) = annotation {
                edge.extra
                    .insert("suggestedType".into(), json!(annotation.suggested_type));
                edge.extra.insert(
                    "confidenceSuggestion".into(),
                    json!(annotation.confidence_suggestion),
                );
                if annotation.inverse_suggestion {
                    edge.extra.insert("inverseSuggestion".into(), json!(true));
                }
            }
        }
        let mut nodes: Vec<Node> = g
            .nodes
            .iter()
            .filter(|n| n.id != center.id && seen.contains(n.id.as_str()))
            .cloned()
            .collect();
        nodes.sort_by(|a, b| {
            let (da, pa) = reached.get(a.id.as_str()).copied().unwrap_or((u32::MAX, 0.0));
            let (db, pb) = reached.get(b.id.as_str()).copied().unwrap_or((u32::MAX, 0.0));
            da.cmp(&db)
                .then(pb.total_cmp(&pa))
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(Neighborhood {
            center,
            nodes,
            edges,
        })
    }

    /// Items due for review (expired) or suspect.
    pub async fn pending(&self, project: &str) -> Result<Vec<PendingItem>> {
        self.pending_with(project, &PendingOptions::default()).await
    }

    /// [`Kg::pending`] narrowed by [`PendingOptions`]. Suspect first, then the most overdue, then
    /// the lowest consolidation level, then the id.
    pub async fn pending_with(
        &self,
        project: &str,
        options: &PendingOptions,
    ) -> Result<Vec<PendingItem>> {
        let (g, _) = self.graph(project).await?;
        let now = time::now();
        let horizon = now + chrono::Duration::days(i64::from(options.window_days));
        let nodes: HashMap<&str, &Node> = g.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        let tags: Vec<String> = options
            .tags
            .iter()
            .cloned()
            .chain(options.task.as_deref().and_then(text::task_tag))
            .collect();
        let mut out: Vec<(PendingItem, i64)> = Vec::new();
        let mut push = |id: &str,
                        nature,
                        kind: &str,
                        title: String,
                        c: &kg_core::Cycle,
                        node_tags: &[String],
                        repos: BTreeSet<String>,
                        domains: Vec<&str>,
                        authors: HashSet<&str>| {
            let status = effective_status(c, now);
            let due = matches!(status, Status::Expired | Status::Suspect)
                || (status == Status::Active && c.next_review_at <= horizon);
            if !due
                || (!options.types.is_empty() && !options.types.iter().any(|t| t == kind))
                || (!tags.is_empty() && !tags.iter().any(|t| node_tags.contains(t)))
                || (!options.repos.is_empty() && !options.repos.iter().any(|r| repos.contains(r)))
                || (!options.domains.is_empty()
                    && !options.domains.iter().any(|d| domains.contains(&d.as_str())))
                || (!options.by.is_empty() && !options.by.iter().any(|a| authors.contains(a.as_str())))
            {
                return;
            }
            let overdue = (now - c.next_review_at).num_seconds();
            out.push((
                PendingItem {
                    id: id.into(),
                    nature,
                    kind: kind.into(),
                    title,
                    status,
                    level: c.level,
                    overdue_days: (overdue as f64 / 8640.0).round() / 10.0,
                    uses_30d: 0,
                    next_review_at: time::format(c.next_review_at),
                    divergences: c.divergences.clone(),
                },
                overdue,
            ));
        };
        for n in &g.nodes {
            if kg_core::tasks::consolidated_into(n).is_some() {
                continue;
            }
            push(
                &n.id,
                Nature::Node,
                &n.kind,
                n.title.clone(),
                &n.cycle,
                &n.tags,
                kg_core::sources::repos(&n.sources),
                n.domain.as_deref().into_iter().collect(),
                search::authors_of(n),
            );
        }
        for e in &g.edges {
            let ends: Vec<&Node> = [e.from.as_str(), e.to.as_str()]
                .iter()
                .filter_map(|id| nodes.get(id).copied())
                .collect();
            let title = format!(
                "{} —{}→ {}",
                nodes.get(e.from.as_str()).map_or(e.from.as_str(), |n| n.title.as_str()),
                e.kind,
                nodes.get(e.to.as_str()).map_or(e.to.as_str(), |n| n.title.as_str())
            );
            let mut repos = kg_core::sources::repos(&e.sources);
            for n in &ends {
                repos.extend(kg_core::sources::repos(&n.sources));
            }
            let mut authors: HashSet<&str> = HashSet::new();
            authors.insert(e.provenance.created_by.as_str());
            authors.extend(e.provenance.updated_by.as_deref());
            authors.extend(e.cycle.history.iter().filter_map(|h| h.by.as_deref()));
            push(
                &e.id,
                Nature::Edge,
                &e.kind,
                title,
                &e.cycle,
                &[],
                repos,
                ends.iter().filter_map(|n| n.domain.as_deref()).collect(),
                authors,
            );
        }
        let uses = self.usage_counts(project, 30).await.unwrap_or_default();
        for (item, _) in &mut out {
            item.uses_30d = uses.get(&item.id).copied().unwrap_or(0);
        }
        // suspect first, then the most overdue, the lowest level, the most used, the id
        out.sort_by(|(a, oa), (b, ob)| {
            (a.status != Status::Suspect)
                .cmp(&(b.status != Status::Suspect))
                .then(ob.cmp(oa))
                .then(a.level.cmp(&b.level))
                .then(b.uses_30d.cmp(&a.uses_30d))
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(out.into_iter().map(|(item, _)| item).collect())
    }

    pub async fn stats(&self, project: &str) -> Result<Stats> {
        let (g, revision) = self.graph(project).await?;
        let now = time::now();
        let mut s = Stats {
            project: project.into(),
            revision,
            nodes: g.nodes.len(),
            edges: g.edges.len(),
            open_tasks: g
                .tasks
                .values()
                .filter(|t| t.state == kg_core::TaskState::Open)
                .count(),
            by_type: BTreeMap::new(),
            by_status: BTreeMap::new(),
            by_domain: BTreeMap::new(),
        };
        for n in &g.nodes {
            *s.by_type.entry(n.kind.clone()).or_default() += 1;
            *s.by_status
                .entry(effective_status(&n.cycle, now).as_str().into())
                .or_default() += 1;
            *s.by_domain
                .entry(n.domain.clone().unwrap_or_else(|| "no-domain".into()))
                .or_default() += 1;
        }
        Ok(s)
    }

    pub async fn search_report(
        &self,
        project: &str,
        query: &str,
        options: &SearchOptions,
    ) -> Result<SearchReport> {
        self.run_search(project, query, options).await
    }

    pub async fn search(
        &self,
        project: &str,
        query: &str,
        options: &SearchOptions,
    ) -> Result<Vec<SearchHit>> {
        let report = self.search_report(project, query, options).await?;
        for warning in &report.warnings {
            tracing::warn!(project, %warning, "semantic search degraded");
        }
        Ok(report.results)
    }

    pub async fn semantic_status(&self, project: &str) -> Result<semantic::SemanticStatus> {
        self.project(project).await?;
        Ok(semantic::status(project))
    }

    pub async fn warm_semantics(&self, project: &str) -> Result<Value> {
        self.warm_vectors(project).await
    }

    /// Briefing to start a task: relevant nodes, their relations and what needs attention.
    pub async fn context(
        &self,
        project: &str,
        query: &str,
        files: &[String],
        budget_tokens: usize,
    ) -> Result<Value> {
        self.context_for(project, query, files, None, budget_tokens).await
    }

    /// [`Kg::context`] for a task: the nodes tagged `task-<id>` join the briefing after the ones
    /// the query and the files found. At least one of `query`, `files` and `task` is required.
    pub async fn context_for(
        &self,
        project: &str,
        query: &str,
        files: &[String],
        task: Option<&str>,
        budget_tokens: usize,
    ) -> Result<Value> {
        let task = task.map(str::trim).filter(|t| !t.is_empty());
        let task_tag = task.and_then(kg_core::text::task_tag);
        if query.trim().is_empty() && files.is_empty() && task_tag.is_none() {
            return Err(KgError::new(
                "CONTEXT_INPUT_EMPTY",
                "give at least one of query, files and task",
            )
            .at("query")
            .hint("describe the task in 'query', or pass the files you will touch in 'files', or the 'task' id"));
        }
        let (g, _) = self.graph(project).await?;
        let schema = self.schema(project).await?;
        let now = time::now();
        let mut hits = search::search(
            &g,
            &schema,
            query,
            &SearchOptions {
                limit: 12,
                without_cutoff: true,
                ..Default::default()
            },
            now,
        );
        let mut by_file: Vec<SourceRef> = Vec::new();
        for f in files {
            let (repo, path) = match f.split_once('/') {
                Some((r, p)) if !std::path::Path::new(f).exists() => (Some(r), p),
                _ => (None, f.as_str()),
            };
            by_file.extend(
                self.store
                    .items_citing(project, repo, path)
                    .await
                    .map_err(store_error)?,
            );
        }
        let mut ids: Vec<String> = by_file
            .iter()
            .filter(|r| r.nature == "node")
            .map(|r| r.item_id.clone())
            .collect();
        ids.extend(hits.drain(..).map(|h| h.id));
        if let Some(tag) = &task_tag {
            ids.extend(
                g.nodes
                    .iter()
                    .filter(|n| n.tags.contains(tag) && effective_status(&n.cycle, now) != Status::Obsolete)
                    .map(|n| n.id.clone()),
            );
        }
        let mut seen = HashSet::new();
        ids.retain(|id| seen.insert(id.clone()));
        let budget_chars = budget_tokens.clamp(500, 20_000) * 4;
        let mut used = 0;
        let mut nodes = Vec::new();
        let mut omitted = Vec::new();
        for id in &ids {
            let Some(n) = g.node(id) else { continue };
            let compact = json!({
                "id": n.id, "type": n.kind, "title": n.title, "summary": n.summary,
                "status": effective_status(&n.cycle, now), "domain": n.domain,
                "source": n.sources.first().map(|s| s.label()),
            });
            let size = compact.to_string().len();
            if used + size > budget_chars {
                omitted.push(id.clone());
                continue;
            }
            used += size;
            nodes.push(compact);
        }
        let included: HashSet<&str> = nodes.iter().filter_map(|n| n["id"].as_str()).collect();
        let relations: Vec<Value> = g
            .edges
            .iter()
            .filter(|e| included.contains(e.from.as_str()) || included.contains(e.to.as_str()))
            .filter(|e| e.cycle.status != Status::Obsolete)
            .take(40)
            .map(|e| json!({"id": e.id, "from": e.from, "type": e.kind, "to": e.to, "description": e.description}))
            .collect();
        let attention: Vec<Value> = ids
            .iter()
            .filter_map(|id| g.node(id))
            .filter(|n| matches!(effective_status(&n.cycle, now), Status::Expired | Status::Suspect))
            .map(|n| json!({"id": n.id, "status": effective_status(&n.cycle, now), "divergences": n.cycle.divergences}))
            .collect();
        let terms: Vec<String> = search::terms(query)
            .into_iter()
            .filter(|t| {
                !g.nodes
                    .iter()
                    .any(|n| search::haystack(n).contains(t.as_str()))
            })
            .collect();
        Ok(json!({
            "query": query,
            "files": files,
            "task": task,
            "nodes": nodes,
            "relations": relations,
            "attention": attention,
            "gaps": {"terms": terms, "files": files.iter().filter(|f| !by_file.iter().any(|r| f.ends_with(r.path.as_deref().unwrap_or("\u{0}")))).collect::<Vec<_>>()},
            "omitted": omitted,
            "estimatedTokens": used / 4,
        }))
    }

    pub async fn about_file(
        &self,
        project: &str,
        repo: Option<&str>,
        path: &str,
    ) -> Result<Vec<SourceRef>> {
        self.store
            .items_citing(project, repo, path)
            .await
            .map_err(store_error)
    }

    pub async fn journal(&self, project: &str, limit: u32) -> Result<Vec<JournalEntry>> {
        self.store
            .journal(project, limit)
            .await
            .map_err(store_error)
    }

    /// Declares that a session ended without new knowledge.
    pub async fn nothing_to_record(
        &self,
        project: &str,
        reason: &str,
        author: Option<String>,
        host: Option<String>,
        session: Option<String>,
    ) -> Result<SessionRecord> {
        let reason = reason.trim();
        if reason.is_empty() || reason.chars().count() > 280 {
            return Err(KgError::invalid("reason is required (up to 280 characters)").at("reason"));
        }
        let rec = SessionRecord {
            at: time::now(),
            author,
            host,
            session,
            reason: Some(reason.into()),
            extra: Default::default(),
        };
        self.project(project).await?;
        self.store
            .append_session(project, &rec)
            .await
            .map_err(store_error)?;
        Ok(rec)
    }
}

#[cfg(test)]
mod canvas_tests;
#[cfg(test)]
mod tests;
