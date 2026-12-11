//! Backend-independent SQL store. Statements are written once with `?` placeholders; each
//! backend binds [`Val`]s its own way (Postgres rewrites `?` to `$n` and binds JSON as JSONB).

use async_trait::async_trait;
use kg_core::time::{self, Timestamp};
use kg_core::{
    ChangeSet, Edge, Graph, JournalEntry, Nature, Node, Project, Schema, SessionRecord, Source,
    Task,
};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::{Document, DocumentMeta, Result, SourceRef, Store, StoreError, UsageEntry, UsageTotal};

#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    Null,
    Int(i64),
    Text(String),
    /// JSON document (TEXT in SQLite, JSONB in Postgres).
    Json(String),
}

impl From<&str> for Val {
    fn from(s: &str) -> Self {
        Val::Text(s.to_string())
    }
}

impl From<String> for Val {
    fn from(s: String) -> Self {
        Val::Text(s)
    }
}

impl From<i64> for Val {
    fn from(i: i64) -> Self {
        Val::Int(i)
    }
}

impl From<Option<&str>> for Val {
    fn from(s: Option<&str>) -> Self {
        s.map_or(Val::Null, Val::from)
    }
}

impl From<Option<String>> for Val {
    fn from(s: Option<String>) -> Self {
        s.map_or(Val::Null, Val::Text)
    }
}

impl Val {
    pub fn text(&self) -> Option<&str> {
        match self {
            Val::Text(s) | Val::Json(s) => Some(s),
            _ => None,
        }
    }

    pub fn int(&self) -> Option<i64> {
        match self {
            Val::Int(i) => Some(*i),
            Val::Text(s) => s.parse().ok(),
            _ => None,
        }
    }
}

pub type Row = Vec<Val>;

#[derive(Debug, Clone)]
pub struct Stmt {
    pub sql: &'static str,
    pub params: Vec<Val>,
}

pub fn stmt(sql: &'static str, params: Vec<Val>) -> Stmt {
    Stmt { sql, params }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    Sqlite,
    Postgres,
}

/// What a SQL engine must provide.
#[async_trait]
pub trait Backend: Send + Sync {
    fn name(&self) -> &'static str;
    fn dialect(&self) -> Dialect;
    async fn execute_script(&self, sql: &str) -> Result<()>;
    async fn query(&self, s: Stmt) -> Result<Vec<Row>>;
    async fn execute(&self, s: Stmt) -> Result<u64>;
    /// Runs `guard` and then `stmts` in one transaction; rolls back and returns `false` unless
    /// `guard` affected exactly one row.
    async fn atomic(&self, guard: Stmt, stmts: Vec<Stmt>) -> Result<bool>;
    /// Called after a successful write (embedded replicas sync here).
    async fn after_write(&self) -> Result<()> {
        Ok(())
    }
}

const MIGRATIONS_SQLITE: &[(i64, &str)] = &[
    (1, include_str!("../migrations/sqlite/0001_init.sql")),
    (2, include_str!("../migrations/sqlite/0002_usage.sql")),
];
const MIGRATIONS_POSTGRES: &[(i64, &str)] = &[
    (1, include_str!("../migrations/postgres/0001_init.sql")),
    (2, include_str!("../migrations/postgres/0002_usage.sql")),
];

pub struct SqlStore<B: Backend> {
    backend: B,
}

impl<B: Backend> SqlStore<B> {
    pub fn new(backend: B) -> Self {
        Self { backend }
    }
}

fn to_json<T: Serialize>(v: &T) -> Result<Val> {
    serde_json::to_string(v)
        .map(Val::Json)
        .map_err(|e| StoreError::Corrupt(e.to_string()))
}

fn from_json<T: DeserializeOwned>(v: &Val, what: &str) -> Result<T> {
    let text = v
        .text()
        .ok_or_else(|| StoreError::Corrupt(format!("{what}: missing body")))?;
    serde_json::from_str(text).map_err(|e| StoreError::Corrupt(format!("{what}: {e}")))
}

fn ts(t: Timestamp) -> Val {
    Val::Text(time::format(t))
}

fn text_at(row: &Row, i: usize) -> Option<String> {
    row.get(i).and_then(Val::text).map(str::to_string)
}

fn project_from_row(row: &Row) -> Result<Project> {
    let created = text_at(row, 3).unwrap_or_default();
    Ok(Project {
        name: text_at(row, 0).unwrap_or_default(),
        root: text_at(row, 1),
        revision: row.get(2).and_then(Val::int).unwrap_or(0),
        created_at: time::parse(&created).map_err(|e| StoreError::Corrupt(e.to_string()))?,
    })
}

fn node_stmt(project: &str, n: &Node) -> Result<Stmt> {
    Ok(stmt(
        "INSERT INTO nodes (project, id, type, title, summary, domain, status, level, next_review_at, created_at, created_by, updated_at, body)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (project, id) DO UPDATE SET type = excluded.type, title = excluded.title, summary = excluded.summary,
           domain = excluded.domain, status = excluded.status, level = excluded.level,
           next_review_at = excluded.next_review_at, created_at = excluded.created_at, created_by = excluded.created_by,
           updated_at = excluded.updated_at, body = excluded.body",
        vec![
            project.into(),
            n.id.clone().into(),
            n.kind.clone().into(),
            n.title.clone().into(),
            n.summary.clone().into(),
            n.domain.clone().into(),
            n.cycle.status.as_str().into(),
            Val::Int(n.cycle.level as i64),
            ts(n.cycle.next_review_at),
            ts(n.cycle.created_at),
            n.provenance.created_by.clone().into(),
            n.provenance.updated_at.map(time::format).into(),
            to_json(n)?,
        ],
    ))
}

fn edge_stmt(project: &str, e: &Edge) -> Result<Stmt> {
    Ok(stmt(
        "INSERT INTO edges (project, id, from_id, type, to_id, status, next_review_at, body)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (project, id) DO UPDATE SET from_id = excluded.from_id, type = excluded.type, to_id = excluded.to_id,
           status = excluded.status, next_review_at = excluded.next_review_at, body = excluded.body",
        vec![
            project.into(),
            e.id.clone().into(),
            e.from.clone().into(),
            e.kind.clone().into(),
            e.to.clone().into(),
            e.cycle.status.as_str().into(),
            ts(e.cycle.next_review_at),
            to_json(e)?,
        ],
    ))
}

fn source_stmts(
    project: &str,
    item: &str,
    nature: Nature,
    sources: &[Source],
    out: &mut Vec<Stmt>,
) -> Result<()> {
    out.push(stmt(
        "DELETE FROM item_sources WHERE project = ? AND item_id = ?",
        vec![project.into(), item.into()],
    ));
    for s in sources {
        let kind = serde_json::to_value(s.kind)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default();
        out.push(stmt(
            "INSERT INTO item_sources (project, item_id, nature, kind, repo, path, url, reference) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            vec![
                project.into(),
                item.into(),
                (if nature == Nature::Node { "node" } else { "edge" }).into(),
                kind.into(),
                s.repo.clone().into(),
                s.path.clone().into(),
                s.url.clone().into(),
                s.reference.clone().into(),
            ],
        ));
    }
    Ok(())
}

fn task_stmt(project: &str, t: &Task) -> Result<Stmt> {
    let state = if t.state == kg_core::TaskState::Open {
        "open"
    } else {
        "closed"
    };
    Ok(stmt(
        "INSERT INTO tasks (project, id, state, opened_at, body) VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (project, id) DO UPDATE SET state = excluded.state, opened_at = excluded.opened_at, body = excluded.body",
        vec![project.into(), t.id.clone().into(), state.into(), ts(t.opened_at), to_json(t)?],
    ))
}

#[async_trait]
impl<B: Backend> Store for SqlStore<B> {
    fn backend(&self) -> &'static str {
        self.backend.name()
    }

    async fn migrate(&self) -> Result<()> {
        self.backend
            .execute_script("CREATE TABLE IF NOT EXISTS kg_migrations (version BIGINT PRIMARY KEY, applied_at TEXT NOT NULL)")
            .await?;
        let rows = self
            .backend
            .query(stmt("SELECT version FROM kg_migrations", vec![]))
            .await?;
        let applied: Vec<i64> = rows
            .iter()
            .filter_map(|r| r.first().and_then(Val::int))
            .collect();
        let list = match self.backend.dialect() {
            Dialect::Sqlite => MIGRATIONS_SQLITE,
            Dialect::Postgres => MIGRATIONS_POSTGRES,
        };
        let current = list.last().map(|(version, _)| *version).unwrap_or(0);
        if let Some(found) = applied.iter().copied().find(|version| *version > current) {
            return Err(StoreError::UnsupportedSchemaVersion { found, current });
        }
        let supported: Vec<_> = list.iter().map(|(version, _)| *version).collect();
        if let Some(found) = applied
            .iter()
            .copied()
            .find(|version| !supported.contains(version))
        {
            return Err(StoreError::Corrupt(format!(
                "unknown database migration version {found}"
            )));
        }
        if let Some((missing, _)) = list.iter().find(|(version, _)| {
            applied.iter().any(|applied| applied > version) && !applied.contains(version)
        }) {
            return Err(StoreError::Corrupt(format!(
                "database migration history is missing version {missing}"
            )));
        }
        for (version, script) in list {
            if applied.contains(version) {
                continue;
            }
            tracing::info!(version, backend = self.backend.name(), "applying migration");
            self.backend.execute_script(script).await?;
            self.backend
                .execute(stmt(
                    "INSERT INTO kg_migrations (version, applied_at) VALUES (?, ?)",
                    vec![Val::Int(*version), ts(time::now())],
                ))
                .await?;
        }
        self.backend.after_write().await
    }

    async fn list_projects(&self) -> Result<Vec<Project>> {
        let rows = self
            .backend
            .query(stmt(
                "SELECT name, root, revision, created_at FROM projects ORDER BY name",
                vec![],
            ))
            .await?;
        rows.iter().map(project_from_row).collect()
    }

    async fn get_project(&self, name: &str) -> Result<Option<Project>> {
        let rows = self
            .backend
            .query(stmt(
                "SELECT name, root, revision, created_at FROM projects WHERE name = ?",
                vec![name.into()],
            ))
            .await?;
        rows.first().map(project_from_row).transpose()
    }

    async fn create_project(
        &self,
        name: &str,
        root: Option<&str>,
        schema: &Schema,
    ) -> Result<Project> {
        if self.get_project(name).await?.is_some() {
            return Err(StoreError::ProjectExists(name.into()));
        }
        let now = time::now();
        self.backend
            .execute(stmt(
                "INSERT INTO projects (name, root, schema_json, revision, created_at) VALUES (?, ?, ?, 0, ?)",
                vec![name.into(), root.into(), to_json(schema)?, ts(now)],
            ))
            .await?;
        self.backend.after_write().await?;
        Ok(Project {
            name: name.into(),
            root: root.map(str::to_string),
            revision: 0,
            created_at: now,
        })
    }

    async fn set_root(&self, name: &str, root: Option<&str>) -> Result<()> {
        let n = self
            .backend
            .execute(stmt(
                "UPDATE projects SET root = ? WHERE name = ?",
                vec![root.into(), name.into()],
            ))
            .await?;
        if n == 0 {
            return Err(StoreError::ProjectNotFound(name.into()));
        }
        self.backend.after_write().await
    }

    async fn get_schema(&self, project: &str) -> Result<Schema> {
        let rows = self
            .backend
            .query(stmt(
                "SELECT schema_json FROM projects WHERE name = ?",
                vec![project.into()],
            ))
            .await?;
        let row = rows
            .first()
            .ok_or_else(|| StoreError::ProjectNotFound(project.into()))?;
        from_json(&row[0], "schema")
    }

    async fn put_schema(&self, project: &str, schema: &Schema) -> Result<()> {
        let n = self
            .backend
            .execute(stmt(
                "UPDATE projects SET schema_json = ? WHERE name = ?",
                vec![to_json(schema)?, project.into()],
            ))
            .await?;
        if n == 0 {
            return Err(StoreError::ProjectNotFound(project.into()));
        }
        self.backend.after_write().await
    }

    async fn load_graph(&self, project: &str) -> Result<(Graph, i64)> {
        let p = self
            .get_project(project)
            .await?
            .ok_or_else(|| StoreError::ProjectNotFound(project.into()))?;
        let mut g = Graph::default();
        for row in self
            .backend
            .query(stmt(
                "SELECT body FROM nodes WHERE project = ? ORDER BY id",
                vec![project.into()],
            ))
            .await?
        {
            g.nodes.push(from_json(&row[0], "node")?);
        }
        for row in self
            .backend
            .query(stmt(
                "SELECT body FROM edges WHERE project = ? ORDER BY id",
                vec![project.into()],
            ))
            .await?
        {
            g.edges.push(from_json(&row[0], "edge")?);
        }
        for row in self
            .backend
            .query(stmt(
                "SELECT body FROM tasks WHERE project = ? ORDER BY id",
                vec![project.into()],
            ))
            .await?
        {
            let t: Task = from_json(&row[0], "task")?;
            g.tasks.insert(t.id.clone(), t);
        }
        Ok((g, p.revision))
    }

    async fn commit(
        &self,
        project: &str,
        expected: i64,
        cs: &ChangeSet,
        journal: &[JournalEntry],
    ) -> Result<i64> {
        let mut stmts = Vec::new();
        for id in &cs.delete_edges {
            stmts.push(stmt(
                "DELETE FROM edges WHERE project = ? AND id = ?",
                vec![project.into(), id.clone().into()],
            ));
            stmts.push(stmt(
                "DELETE FROM item_sources WHERE project = ? AND item_id = ?",
                vec![project.into(), id.clone().into()],
            ));
        }
        for id in &cs.delete_nodes {
            stmts.push(stmt(
                "DELETE FROM nodes WHERE project = ? AND id = ?",
                vec![project.into(), id.clone().into()],
            ));
            stmts.push(stmt(
                "DELETE FROM item_sources WHERE project = ? AND item_id = ?",
                vec![project.into(), id.clone().into()],
            ));
        }
        for n in &cs.upsert_nodes {
            stmts.push(node_stmt(project, n)?);
            source_stmts(project, &n.id, Nature::Node, &n.sources, &mut stmts)?;
        }
        for e in &cs.upsert_edges {
            stmts.push(edge_stmt(project, e)?);
            source_stmts(project, &e.id, Nature::Edge, &e.sources, &mut stmts)?;
        }
        for id in &cs.delete_tasks {
            stmts.push(stmt(
                "DELETE FROM tasks WHERE project = ? AND id = ?",
                vec![project.into(), id.clone().into()],
            ));
        }
        for t in &cs.upsert_tasks {
            stmts.push(task_stmt(project, t)?);
        }
        let now = ts(time::now());
        for d in &cs.put_documents {
            stmts.push(stmt(
                "INSERT INTO documents (project, kind, id, content_type, body, updated_at) VALUES (?, ?, ?, ?, ?, ?)
                 ON CONFLICT (project, kind, id) DO UPDATE SET content_type = excluded.content_type, body = excluded.body, updated_at = excluded.updated_at",
                vec![project.into(), d.kind.clone().into(), d.id.clone().into(), d.content_type.clone().into(), d.body.clone().into(), now.clone()],
            ));
        }
        for (kind, id) in &cs.delete_documents {
            stmts.push(stmt(
                "DELETE FROM documents WHERE project = ? AND kind = ? AND id = ?",
                vec![project.into(), kind.clone().into(), id.clone().into()],
            ));
        }
        for j in journal {
            stmts.push(stmt(
                "INSERT INTO journal (project, at, operation, item_id, nature, agent, session, task, body) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                vec![
                    project.into(),
                    ts(j.at),
                    j.operation.clone().into(),
                    j.id.clone().into(),
                    j.nature.clone().into(),
                    j.by.clone().into(),
                    j.session.clone().into(),
                    j.task.clone().into(),
                    to_json(j)?,
                ],
            ));
        }
        let guard = stmt(
            "UPDATE projects SET revision = revision + 1 WHERE name = ? AND revision = ?",
            vec![project.into(), Val::Int(expected)],
        );
        if !self.backend.atomic(guard, stmts).await? {
            if self.get_project(project).await?.is_none() {
                return Err(StoreError::ProjectNotFound(project.into()));
            }
            return Err(StoreError::Conflict {
                project: project.into(),
                expected,
            });
        }
        self.backend.after_write().await?;
        Ok(expected + 1)
    }

    async fn journal(&self, project: &str, limit: u32) -> Result<Vec<JournalEntry>> {
        let rows = self
            .backend
            .query(stmt(
                "SELECT body FROM journal WHERE project = ? ORDER BY at DESC, seq DESC LIMIT ?",
                vec![project.into(), Val::Int(limit as i64)],
            ))
            .await?;
        rows.iter().map(|r| from_json(&r[0], "journal")).collect()
    }

    async fn journal_range(
        &self,
        project: &str,
        since: Option<Timestamp>,
        until: Option<Timestamp>,
    ) -> Result<Vec<JournalEntry>> {
        let (sql, params) = match (since, until) {
            (Some(a), Some(b)) => (
                "SELECT body FROM journal WHERE project = ? AND at >= ? AND at < ? ORDER BY at, seq",
                vec![project.into(), ts(a), ts(b)],
            ),
            (Some(a), None) => (
                "SELECT body FROM journal WHERE project = ? AND at >= ? ORDER BY at, seq",
                vec![project.into(), ts(a)],
            ),
            (None, Some(b)) => (
                "SELECT body FROM journal WHERE project = ? AND at < ? ORDER BY at, seq",
                vec![project.into(), ts(b)],
            ),
            (None, None) => (
                "SELECT body FROM journal WHERE project = ? ORDER BY at, seq",
                vec![project.into()],
            ),
        };
        let rows = self.backend.query(stmt(sql, params)).await?;
        rows.iter().map(|r| from_json(&r[0], "journal")).collect()
    }

    async fn append_session(&self, project: &str, r: &SessionRecord) -> Result<()> {
        self.backend
            .execute(stmt(
                "INSERT INTO sessions (project, at, author, host, session, body) VALUES (?, ?, ?, ?, ?, ?)",
                vec![project.into(), ts(r.at), r.author.clone().into(), r.host.clone().into(), r.session.clone().into(), to_json(r)?],
            ))
            .await?;
        self.backend.after_write().await
    }

    async fn sessions(&self, project: &str, limit: u32) -> Result<Vec<SessionRecord>> {
        let rows = self
            .backend
            .query(stmt(
                "SELECT body FROM sessions WHERE project = ? ORDER BY at DESC, seq DESC LIMIT ?",
                vec![project.into(), Val::Int(limit as i64)],
            ))
            .await?;
        rows.iter().map(|r| from_json(&r[0], "session")).collect()
    }

    async fn usage_add(
        &self,
        project: &str,
        day: &str,
        entries: &[UsageEntry],
        keep_from_day: &str,
    ) -> Result<()> {
        for e in entries {
            self.backend
                .execute(stmt(
                    "INSERT INTO usage_counts (project, day, kind, subject, event, n) VALUES (?, ?, ?, ?, ?, 1) \
                     ON CONFLICT (project, day, kind, subject, event) DO UPDATE SET n = usage_counts.n + 1",
                    vec![project.into(), day.into(), e.kind.as_str().into(), e.subject.as_str().into(), e.event.as_str().into()],
                ))
                .await?;
        }
        self.backend
            .execute(stmt(
                "DELETE FROM usage_counts WHERE project = ? AND day < ?",
                vec![project.into(), keep_from_day.into()],
            ))
            .await?;
        Ok(())
    }

    async fn usage_totals(&self, project: &str, from_day: &str) -> Result<Vec<UsageTotal>> {
        let rows = self
            .backend
            .query(stmt(
                "SELECT kind, subject, event, SUM(n) FROM usage_counts WHERE project = ? AND day >= ? \
                 GROUP BY kind, subject, event ORDER BY kind, subject, event",
                vec![project.into(), from_day.into()],
            ))
            .await?;
        Ok(rows
            .iter()
            .map(|r| UsageTotal {
                kind: text_at(r, 0).unwrap_or_default(),
                subject: text_at(r, 1).unwrap_or_default(),
                event: text_at(r, 2).unwrap_or_default(),
                count: r.get(3).and_then(Val::int).unwrap_or(0),
            })
            .collect())
    }

    async fn usage_reads_add(
        &self,
        project: &str,
        session: &str,
        day: &str,
        ids: &[String],
        keep_from_day: &str,
    ) -> Result<()> {
        for id in ids {
            self.backend
                .execute(stmt(
                    "INSERT INTO usage_session_reads (project, session, item_id, day) VALUES (?, ?, ?, ?) \
                     ON CONFLICT (project, session, item_id) DO UPDATE SET day = excluded.day",
                    vec![project.into(), session.into(), id.as_str().into(), day.into()],
                ))
                .await?;
        }
        self.backend
            .execute(stmt(
                "DELETE FROM usage_session_reads WHERE project = ? AND day < ?",
                vec![project.into(), keep_from_day.into()],
            ))
            .await?;
        Ok(())
    }

    async fn usage_reads(&self, project: &str, session: &str) -> Result<Vec<String>> {
        let rows = self
            .backend
            .query(stmt(
                "SELECT item_id FROM usage_session_reads WHERE project = ? AND session = ? ORDER BY item_id",
                vec![project.into(), session.into()],
            ))
            .await?;
        Ok(rows.iter().filter_map(|r| text_at(r, 0)).collect())
    }

    async fn usage_rating_add(
        &self,
        project: &str,
        at: Timestamp,
        item_id: &str,
        body: &serde_json::Value,
    ) -> Result<()> {
        self.backend
            .execute(stmt(
                "INSERT INTO usage_ratings (project, at, item_id, body) VALUES (?, ?, ?, ?)",
                vec![project.into(), ts(at), item_id.into(), to_json(body)?],
            ))
            .await?;
        Ok(())
    }

    async fn usage_ratings(&self, project: &str, item_id: Option<&str>, limit: u32) -> Result<Vec<serde_json::Value>> {
        let rows = match item_id {
            Some(id) => {
                self.backend
                    .query(stmt(
                        "SELECT body FROM usage_ratings WHERE project = ? AND item_id = ? ORDER BY seq DESC LIMIT ?",
                        vec![project.into(), id.into(), Val::Int(i64::from(limit))],
                    ))
                    .await?
            }
            None => {
                self.backend
                    .query(stmt(
                        "SELECT body FROM usage_ratings WHERE project = ? ORDER BY seq DESC LIMIT ?",
                        vec![project.into(), Val::Int(i64::from(limit))],
                    ))
                    .await?
            }
        };
        rows.iter().map(|r| from_json(&r[0], "rating")).collect()
    }

    async fn items_citing(
        &self,
        project: &str,
        repo: Option<&str>,
        path: &str,
    ) -> Result<Vec<SourceRef>> {
        let rows = match repo {
            Some(repo) => {
                self.backend
                    .query(stmt(
                        "SELECT DISTINCT item_id, nature, repo, path FROM item_sources WHERE project = ? AND repo = ? AND path = ? ORDER BY item_id",
                        vec![project.into(), repo.into(), path.into()],
                    ))
                    .await?
            }
            None => {
                self.backend
                    .query(stmt(
                        "SELECT DISTINCT item_id, nature, repo, path FROM item_sources WHERE project = ? AND path = ? ORDER BY item_id",
                        vec![project.into(), path.into()],
                    ))
                    .await?
            }
        };
        Ok(rows
            .iter()
            .map(|r| SourceRef {
                item_id: text_at(r, 0).unwrap_or_default(),
                nature: text_at(r, 1).unwrap_or_default(),
                repo: text_at(r, 2),
                path: text_at(r, 3),
            })
            .collect())
    }

    async fn put_document(
        &self,
        project: &str,
        kind: &str,
        id: &str,
        content_type: &str,
        body: &str,
    ) -> Result<()> {
        self.backend
            .execute(stmt(
                "INSERT INTO documents (project, kind, id, content_type, body, updated_at) VALUES (?, ?, ?, ?, ?, ?)
                 ON CONFLICT (project, kind, id) DO UPDATE SET content_type = excluded.content_type, body = excluded.body, updated_at = excluded.updated_at",
                vec![project.into(), kind.into(), id.into(), content_type.into(), body.into(), ts(time::now())],
            ))
            .await?;
        self.backend.after_write().await
    }

    async fn delete_document(&self, project: &str, kind: &str, id: &str) -> Result<bool> {
        let existed = self.get_document(project, kind, id).await?.is_some();
        if existed {
            self.backend
                .execute(stmt(
                    "DELETE FROM documents WHERE project = ? AND kind = ? AND id = ?",
                    vec![project.into(), kind.into(), id.into()],
                ))
                .await?;
            self.backend.after_write().await?;
        }
        Ok(existed)
    }

    async fn get_document(&self, project: &str, kind: &str, id: &str) -> Result<Option<Document>> {
        let rows = self
            .backend
            .query(stmt(
                "SELECT kind, id, content_type, updated_at, body FROM documents WHERE project = ? AND kind = ? AND id = ?",
                vec![project.into(), kind.into(), id.into()],
            ))
            .await?;
        Ok(rows.first().map(|r| Document {
            meta: DocumentMeta {
                kind: text_at(r, 0).unwrap_or_default(),
                id: text_at(r, 1).unwrap_or_default(),
                content_type: text_at(r, 2).unwrap_or_default(),
                updated_at: text_at(r, 3).unwrap_or_default(),
            },
            body: text_at(r, 4).unwrap_or_default(),
        }))
    }

    async fn list_documents(&self, project: &str, kind: Option<&str>) -> Result<Vec<DocumentMeta>> {
        let rows = match kind {
            Some(k) => {
                self.backend
                    .query(stmt(
                        "SELECT kind, id, content_type, updated_at FROM documents WHERE project = ? AND kind = ? ORDER BY kind, id",
                        vec![project.into(), k.into()],
                    ))
                    .await?
            }
            None => {
                self.backend
                    .query(stmt(
                        "SELECT kind, id, content_type, updated_at FROM documents WHERE project = ? ORDER BY kind, id",
                        vec![project.into()],
                    ))
                    .await?
            }
        };
        Ok(rows
            .iter()
            .map(|r| DocumentMeta {
                kind: text_at(r, 0).unwrap_or_default(),
                id: text_at(r, 1).unwrap_or_default(),
                content_type: text_at(r, 2).unwrap_or_default(),
                updated_at: text_at(r, 3).unwrap_or_default(),
            })
            .collect())
    }
}

#[cfg(all(test, feature = "turso"))]
mod migration_tests {
    use crate::libsql_backend::LibsqlBackend;
    use crate::{OpenOptions, Store, StoreError};

    use super::SqlStore;
    use crate::sql::Backend;

    #[tokio::test]
    async fn refuses_a_database_created_by_a_newer_version() {
        let dir = tempfile::tempdir().unwrap();
        let url = format!("sqlite:{}", dir.path().join("future.db").display());
        let backend = LibsqlBackend::open(&url, &OpenOptions::default())
            .await
            .unwrap();
        backend
            .execute_script("CREATE TABLE kg_migrations (version BIGINT PRIMARY KEY, applied_at TEXT NOT NULL); INSERT INTO kg_migrations VALUES (999, 'now');")
            .await
            .unwrap();
        let store = SqlStore::new(backend);

        assert!(matches!(
            store.migrate().await,
            Err(StoreError::UnsupportedSchemaVersion {
                found: 999,
                current: 1
            })
        ));
    }
}
