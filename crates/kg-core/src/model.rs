//! Graph items. JSON field names are camelCase English; unknown fields survive in `extra`.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::time::{Timestamp, serde_ts};

pub const UNKNOWN_AUTHOR: &str = "unknown";

/// Stored lifecycle status. `Expired` is usually derived (`next_review_at` in the past) but can be
/// remembered in `status_before_suspect`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Active,
    Expired,
    Suspect,
    Obsolete,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Active => "active",
            Status::Expired => "expired",
            Status::Suspect => "suspect",
            Status::Obsolete => "obsolete",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "active" => Status::Active,
            "expired" => Status::Expired,
            "suspect" => Status::Suspect,
            "obsolete" => Status::Obsolete,
            _ => return None,
        })
    }
}

/// Outcome of a review.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewResult {
    Unchanged,
    Changed,
    Invalid,
}

impl ReviewResult {
    pub fn as_str(self) -> &'static str {
        match self {
            ReviewResult::Unchanged => "unchanged",
            ReviewResult::Changed => "changed",
            ReviewResult::Invalid => "invalid",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "unchanged" => ReviewResult::Unchanged,
            "changed" => ReviewResult::Changed,
            "invalid" => ReviewResult::Invalid,
            _ => return None,
        })
    }
}

/// History entry kind: a review result, or a note that does not count as a review.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HistoryKind {
    Unchanged,
    Changed,
    Invalid,
    Created,
    Distinct,
}

impl From<ReviewResult> for HistoryKind {
    fn from(r: ReviewResult) -> Self {
        match r {
            ReviewResult::Unchanged => HistoryKind::Unchanged,
            ReviewResult::Changed => HistoryKind::Changed,
            ReviewResult::Invalid => HistoryKind::Invalid,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    #[serde(with = "serde_ts")]
    pub at: Timestamp,
    pub result: HistoryKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Why a dependent was marked suspect. Only `SourceChanged` can be withdrawn automatically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SuspicionCause {
    #[serde(rename = "source changed")]
    SourceChanged,
    /// Derived in a read projection only. Never stored by graph operations.
    #[serde(rename = "possible contradiction")]
    Contradiction,
    #[serde(rename = "revalidated changed")]
    RevalidatedChanged,
    #[serde(rename = "revalidated invalid")]
    RevalidatedInvalid,
    #[serde(rename = "content updated")]
    ContentUpdated,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SuspectBy {
    pub id: String,
    pub cause: SuspicionCause,
    #[serde(with = "serde_ts")]
    pub at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}

/// Review lifecycle of a node or edge (spaced repetition by consolidation level).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cycle {
    #[serde(with = "serde_ts")]
    pub created_at: Timestamp,
    #[serde(with = "serde_ts")]
    pub validated_at: Timestamp,
    #[serde(with = "serde_ts")]
    pub next_review_at: Timestamp,
    pub level: u32,
    pub stable_streak: u32,
    pub reviews: u32,
    pub status: Status,
    #[serde(default)]
    pub history: Vec<HistoryEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub divergences: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suspect_by: Vec<SuspectBy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_before_suspect: Option<Status>,
}

/// Who created and last changed an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Provenance {
    pub created_by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_by: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "serde_ts::option"
    )]
    pub updated_at: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_session: Option<String>,
}

impl Default for Provenance {
    fn default() -> Self {
        Self {
            created_by: UNKNOWN_AUTHOR.into(),
            session: None,
            updated_by: None,
            updated_at: None,
            update_session: None,
        }
    }
}

/// Who is acting (agent name and session).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Actor {
    pub by: Option<String>,
    pub session: Option<String>,
}

impl Actor {
    pub fn new(by: impl Into<String>, session: Option<String>) -> Self {
        Self {
            by: Some(by.into()),
            session,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    Code,
    Doc,
    Research,
    Conversation,
}

/// Evidence backing an item: a code/doc file (optionally a line range, hashed) or a URL/reference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub kind: SourceKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<[u32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub uncommitted: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "serde_ts::option"
    )]
    pub at: Option<Timestamp>,
}

impl Source {
    pub fn is_local(&self) -> bool {
        self.kind == SourceKind::Code || (self.kind == SourceKind::Doc && self.path.is_some())
    }

    /// Identity used to merge sources: same file/range or same URL/reference.
    #[allow(clippy::type_complexity)]
    pub fn key(
        &self,
    ) -> (
        SourceKind,
        Option<&str>,
        Option<&str>,
        Option<[u32; 2]>,
        Option<&str>,
        Option<&str>,
    ) {
        (
            self.kind,
            self.repo.as_deref(),
            self.path.as_deref(),
            self.lines,
            self.url.as_deref(),
            self.reference.as_deref(),
        )
    }

    pub fn label(&self) -> String {
        format!(
            "{}:{}",
            self.repo.as_deref().unwrap_or("workspace"),
            self.path.as_deref().unwrap_or("")
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DomainOrigin {
    Declared,
    Inferred,
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub sources: Vec<Source>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain_origin: Option<DomainOrigin>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// Alias → rule that generated it automatically.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub alias_origin: BTreeMap<String, String>,
    /// Aliases removed on purpose: never generated again for this node.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rejected_aliases: Vec<String>,
    /// Nodes declared as distinct facts despite looking similar.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub distinct_from: Vec<String>,
    pub cycle: Cycle,
    #[serde(default)]
    pub provenance: Provenance,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edge {
    pub id: String,
    pub from: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub to: String,
    pub description: String,
    pub proximity: f64,
    #[serde(default)]
    pub sources: Vec<Source>,
    /// Maintained by structural extraction rather than written by an agent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub extracted: bool,
    pub cycle: Cycle,
    #[serde(default)]
    pub provenance: Provenance,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

pub fn edge_id(from: &str, kind: &str, to: &str) -> String {
    format!("{from}|{kind}|{to}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskState {
    Open,
    Closed,
}

/// A unit of agent work that groups what was learned (legacy `tarefas`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub state: TaskState,
    #[serde(with = "serde_ts")]
    pub opened_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opened_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub syntheses: Vec<Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Item addressed by id: node or edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Nature {
    Node,
    Edge,
}

/// One project's graph, fully loaded in memory.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    #[serde(default)]
    pub tasks: BTreeMap<String, Task>,
}

impl Graph {
    /// Indexes by id, matching the last-item-wins behavior of the legacy dictionary index.
    pub fn indices(&self) -> (HashMap<&str, &Node>, HashMap<&str, &Edge>) {
        (
            self.nodes
                .iter()
                .map(|node| (node.id.as_str(), node))
                .collect(),
            self.edges
                .iter()
                .map(|edge| (edge.id.as_str(), edge))
                .collect(),
        )
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn node_mut(&mut self, id: &str) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    pub fn edge(&self, id: &str) -> Option<&Edge> {
        self.edges.iter().find(|e| e.id == id)
    }

    pub fn edge_mut(&mut self, id: &str) -> Option<&mut Edge> {
        self.edges.iter_mut().find(|e| e.id == id)
    }

    pub fn nature_of(&self, id: &str) -> Option<Nature> {
        if self.node(id).is_some() {
            Some(Nature::Node)
        } else if self.edge(id).is_some() {
            Some(Nature::Edge)
        } else {
            None
        }
    }

    /// Edges touching a node.
    pub fn edges_of<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Edge> + 'a {
        self.edges
            .iter()
            .filter(move |e| e.from == id || e.to == id)
    }

    /// Number of edges per node.
    pub fn degrees(&self) -> HashMap<&str, usize> {
        let mut d: HashMap<&str, usize> = self.nodes.iter().map(|n| (n.id.as_str(), 0)).collect();
        for e in &self.edges {
            for end in [e.from.as_str(), e.to.as_str()] {
                if let Some(c) = d.get_mut(end) {
                    *c += 1;
                }
            }
        }
        d
    }
}

/// Row-level difference between two versions of a graph: what a store must write.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ChangeSet {
    pub upsert_nodes: Vec<Node>,
    pub delete_nodes: Vec<String>,
    pub upsert_edges: Vec<Edge>,
    pub delete_edges: Vec<String>,
    pub upsert_tasks: Vec<Task>,
    pub delete_tasks: Vec<String>,
    /// Documents written in the same transaction (Changes, specs, canvases).
    pub put_documents: Vec<DocumentWrite>,
    /// `(kind, id)` of documents removed in the same transaction.
    pub delete_documents: Vec<(String, String)>,
}

/// A document written atomically with a change set.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DocumentWrite {
    pub kind: String,
    pub id: String,
    pub content_type: String,
    pub body: String,
}

impl ChangeSet {
    pub fn between(before: &Graph, after: &Graph) -> Self {
        let mut cs = ChangeSet::default();
        let old_nodes: HashMap<&str, &Node> =
            before.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        let new_nodes: HashMap<&str, &Node> =
            after.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
        for n in &after.nodes {
            if old_nodes.get(n.id.as_str()) != Some(&n) {
                cs.upsert_nodes.push(n.clone());
            }
        }
        cs.delete_nodes = before
            .nodes
            .iter()
            .filter(|n| !new_nodes.contains_key(n.id.as_str()))
            .map(|n| n.id.clone())
            .collect();
        let old_edges: HashMap<&str, &Edge> =
            before.edges.iter().map(|e| (e.id.as_str(), e)).collect();
        let new_edges: HashMap<&str, &Edge> =
            after.edges.iter().map(|e| (e.id.as_str(), e)).collect();
        for e in &after.edges {
            if old_edges.get(e.id.as_str()) != Some(&e) {
                cs.upsert_edges.push(e.clone());
            }
        }
        cs.delete_edges = before
            .edges
            .iter()
            .filter(|e| !new_edges.contains_key(e.id.as_str()))
            .map(|e| e.id.clone())
            .collect();
        for (id, t) in &after.tasks {
            if before.tasks.get(id) != Some(t) {
                cs.upsert_tasks.push(t.clone());
            }
        }
        cs.delete_tasks = before
            .tasks
            .keys()
            .filter(|k| !after.tasks.contains_key(*k))
            .cloned()
            .collect();
        cs
    }

    pub fn is_empty(&self) -> bool {
        self.upsert_nodes.is_empty()
            && self.delete_nodes.is_empty()
            && self.upsert_edges.is_empty()
            && self.delete_edges.is_empty()
            && self.upsert_tasks.is_empty()
            && self.delete_tasks.is_empty()
            && self.put_documents.is_empty()
            && self.delete_documents.is_empty()
    }
}

/// Append-only log of graph writes (legacy `diario`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JournalEntry {
    #[serde(with = "serde_ts")]
    pub at: Timestamp,
    /// create, update, link, revalidate, merge, …
    pub operation: String,
    pub id: String,
    pub nature: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// End-of-session record (legacy `sessoes.jsonl`), e.g. "nothing to record" declarations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionRecord {
    #[serde(with = "serde_ts")]
    pub at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// A project: a graph, its schema and the root its sources resolve against on this machine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    /// Optimistic-concurrency counter, bumped on every committed change set.
    pub revision: i64,
    #[serde(with = "serde_ts")]
    pub created_at: Timestamp,
}
