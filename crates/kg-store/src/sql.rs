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

use crate::{Document, DocumentMeta, GraphPage, Result, SourceRef, Store, StoreError, UsageEntry, UsageTotal};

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
    (3, include_str!("../migrations/sqlite/0003_read_versions.sql")),
    (4, include_str!("../migrations/sqlite/0004_sync.sql")),
];
const MIGRATIONS_POSTGRES: &[(i64, &str)] = &[
    (1, include_str!("../migrations/postgres/0001_init.sql")),
    (2, include_str!("../migrations/postgres/0002_usage.sql")),
    (3, include_str!("../migrations/postgres/0003_read_versions.sql")),
    (4, include_str!("../migrations/postgres/0004_sync.sql")),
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

    async fn sync_cursor(&self, project: &str) -> Result<i64> {
        let rows = self.backend.query(stmt(
            "SELECT COALESCE(s.position,0) FROM projects p LEFT JOIN sync_state s ON s.project=p.name WHERE p.name=?",
            vec![project.into()],
        )).await?;
        rows.first().and_then(|r| r[0].int()).ok_or_else(|| StoreError::ProjectNotFound(project.into()))
    }

    async fn sync_pull(&self, project: &str, cursor: i64) -> Result<Vec<serde_json::Value>> {
        let rows = self.backend.query(stmt(
            "SELECT position,entity,item_id,body FROM sync_events WHERE project=? AND position>? ORDER BY position LIMIT 200",
            vec![project.into(),cursor.into()],
        )).await?;
        let mut events = Vec::new();
        let mut bytes = 0;
        for row in rows {
            let body = row[3].text();
            bytes += body.map_or(0, str::len);
            if !events.is_empty() && bytes > 1024*1024 { break; }
            events.push(serde_json::json!({
                "cursor": row[0].int(), "entity": row[1].text(), "id": row[2].text(), "body":body
            }));
        }
        Ok(events)
    }

    async fn sync_ack(&self, project: &str, device: &str, cursor: i64) -> Result<()> {
        let now = time::now().timestamp();
        let ack = stmt("INSERT INTO sync_devices(project,id,position,seen) VALUES(?,?,?,?)
                ON CONFLICT(project,id) DO UPDATE SET position=excluded.position,seen=excluded.seen",
            vec![project.into(),device.into(),cursor.into(),now.into()]);
        let cleanup = vec![
            stmt("DELETE FROM sync_events WHERE project=? AND created<?", vec![project.into(),(now-30*86400).into()]),
            stmt("DELETE FROM sync_operations WHERE project=? AND created<?", vec![project.into(),(now-90*86400).into()]),
        ];
        self.backend.atomic(ack, cleanup).await?;
        self.backend.after_write().await
    }

    async fn sync_noop(&self, project: &str, op: &crate::SyncWrite) -> Result<bool> {
        let insert = stmt(
            "INSERT INTO sync_operations(project,id,digest,revision,created)
             SELECT p.name,?,?,p.revision,? FROM projects p LEFT JOIN read_versions v ON v.project=p.name
             WHERE p.name=? AND p.revision=? AND COALESCE(v.generation,0)=?
             ON CONFLICT(project,id) DO NOTHING",
            vec![op.id.clone().into(),op.digest.clone().into(),time::now().timestamp().into(),
                 project.into(),op.version.0.into(),op.version.1.into()]);
        Ok(self.backend.execute(insert).await? == 1)
    }

    async fn sync_receipt(&self, project: &str, id: &str) -> Result<Option<(String,i64)>> {
        let rows = self.backend.query(stmt("SELECT digest,revision FROM sync_operations WHERE project=? AND id=?",
            vec![project.into(),id.into()])).await?;
        Ok(rows.first().map(|r| (text_at(r,0).unwrap_or_default(),r[1].int().unwrap_or_default())))
    }

    async fn sync_schema(&self, project: &str, schema: &Schema, expected: (i64,i64)) -> Result<()> {
        let mut writes = vec![stmt("UPDATE projects SET schema_json=? WHERE name=?", vec![to_json(schema)?,project.into()])];
        let guard = crate::SYNC_WRITE.try_with(|op| op.guard(project, expected.0, &mut writes))
            .map_err(|_| StoreError::Backend("missing sync operation".into()))?;
        if !self.backend.atomic(guard,writes).await? {
            return Err(StoreError::Conflict { project:project.into(),expected:expected.0 });
        }
        self.backend.after_write().await
    }

    async fn cache_identity(&self) -> Result<String> {
        let rows = self.backend.query(stmt(
            "SELECT identity_key FROM kg_cache_identity WHERE singleton = 1", vec![],
        )).await?;
        rows.first().and_then(|row| text_at(row, 0))
            .ok_or_else(|| StoreError::Corrupt("missing cache identity".into()))
    }

    async fn read_version(&self, project: &str) -> Result<(i64, i64)> {
        let rows = self.backend.query(stmt(
            "SELECT p.revision, COALESCE(v.generation, 0) FROM projects p
             LEFT JOIN read_versions v ON v.project = p.name WHERE p.name = ?",
            vec![project.into()],
        )).await?;
        match rows.first().map(Vec::as_slice) {
            Some([Val::Int(revision), Val::Int(generation)]) => Ok((*revision, *generation)),
            None => Err(StoreError::ProjectNotFound(project.into())),
            _ => Err(StoreError::Corrupt("read version".into())),
        }
    }

    async fn home_graph(&self, project: &str) -> Result<crate::HomeGraph> {
        let rows = self.backend.query(stmt(
            "SELECT id, title, domain FROM nodes WHERE project = ?
             UNION ALL SELECT id, NULL, NULL FROM edges WHERE project = ?",
            vec![project.into(), project.into()],
        )).await?;
        let mut graph = crate::HomeGraph::default();
        for row in rows {
            let id = text_at(&row, 0).ok_or_else(|| StoreError::Corrupt("home id".into()))?;
            if let Some(title) = text_at(&row, 1) {
                graph.nodes.insert(id, crate::HomeNode { title, domain: text_at(&row, 2) });
            } else {
                graph.edges.insert(id);
            }
        }
        Ok(graph)
    }

    async fn load_graph(&self, project: &str) -> Result<(Graph, i64)> {
        // One statement pins a consistent snapshot and avoids four remote round trips.
        let rows = self.backend.query(stmt(
            "SELECT 0 AS kind, revision, NULL AS body, '' AS id FROM projects WHERE name = ?
             UNION ALL SELECT 1, 0, body, id FROM nodes WHERE project = ?
             UNION ALL SELECT 2, 0, body, id FROM edges WHERE project = ?
             UNION ALL SELECT 3, 0, body, id FROM tasks WHERE project = ?
             ORDER BY kind, id",
            vec![project.into(); 4],
        )).await?;
        let mut rows = rows.into_iter();
        let revision = rows.next().filter(|row| row[0].int() == Some(0))
            .and_then(|row| row[1].int())
            .ok_or_else(|| StoreError::ProjectNotFound(project.into()))?;
        let mut graph = Graph::default();
        for row in rows {
            match row[0] {
                Val::Int(1) => graph.nodes.push(from_json(&row[2], "node")?),
                Val::Int(2) => graph.edges.push(from_json(&row[2], "edge")?),
                Val::Int(3) => {
                    let task: Task = from_json(&row[2], "task")?;
                    graph.tasks.insert(task.id.clone(), task);
                }
                _ => return Err(StoreError::Corrupt("graph row".into())),
            }
        }
        Ok((graph, revision))
    }

    async fn graph_page(&self, project: &str, offset: usize) -> Result<GraphPage> {
        // Rank lightweight columns first. An edge arrives with the later of its two endpoints.
        let rows = self.backend.query(stmt(
            "WITH args AS (SELECT CAST(? AS TEXT) AS project, CAST(? AS BIGINT) AS start_at),
             endpoints AS (
                 SELECT from_id AS id FROM edges WHERE project = (SELECT project FROM args)
                 UNION ALL
                 SELECT to_id FROM edges WHERE project = (SELECT project FROM args) AND to_id <> from_id
             ), degrees AS (SELECT id, COUNT(*) AS degree FROM endpoints GROUP BY id),
             scores AS (
                 SELECT n.id,
                        ROW_NUMBER() OVER (ORDER BY COALESCE(d.degree, 0) DESC, n.id) AS central,
                        ROW_NUMBER() OVER (ORDER BY COALESCE(n.updated_at, n.created_at) DESC, n.id) AS recent
                 FROM nodes n LEFT JOIN degrees d ON d.id = n.id
                 WHERE n.project = (SELECT project FROM args)
             ), ranked AS (
                 SELECT id, ROW_NUMBER() OVER (ORDER BY CASE WHEN central <= 50 THEN 0
                     WHEN recent <= 10 THEN 1 ELSE 2 END, central) AS position
                 FROM scores
             ), page AS (
                 SELECT start_at, (SELECT COUNT(*) FROM scores) AS total,
                     CASE WHEN start_at = 0 THEN
                         (SELECT COUNT(*) FROM scores WHERE central <= 50 OR recent <= 10)
                     ELSE start_at + 60 END AS end_at
                 FROM args
             )
             SELECT 0 AS kind, p.revision AS revision, page.total AS total, NULL AS body, '' AS sort_id
                 FROM projects p CROSS JOIN page WHERE p.name = (SELECT project FROM args)
             UNION ALL
             SELECT 1, 0, 0, n.body, n.id FROM ranked r
                 JOIN nodes n ON n.id = r.id AND n.project = (SELECT project FROM args)
                 CROSS JOIN page WHERE r.position > page.start_at AND r.position <= page.end_at
             UNION ALL
             SELECT 2, 0, 0, e.body, e.id FROM edges e
                 LEFT JOIN ranked a ON a.id = e.from_id LEFT JOIN ranked b ON b.id = e.to_id
                 CROSS JOIN page
                 WHERE e.project = (SELECT project FROM args)
                   AND ((a.position <= page.end_at AND b.position <= page.end_at
                         AND (a.position > page.start_at OR b.position > page.start_at))
                        OR (page.end_at >= page.total AND (a.id IS NULL OR b.id IS NULL)))
             UNION ALL
             SELECT 3, 0, 0, t.body, t.id FROM tasks t CROSS JOIN page
                 WHERE t.project = (SELECT project FROM args) AND page.end_at >= page.total
             ORDER BY kind, sort_id",
            vec![project.into(), (offset as i64).into()],
        )).await?;
        let mut rows = rows.iter();
        let meta = rows.next().filter(|r| matches!(r[0], Val::Int(0)))
            .ok_or_else(|| StoreError::ProjectNotFound(project.into()))?;
        let (Val::Int(revision), Val::Int(total)) = (&meta[1], &meta[2]) else {
            return Err(StoreError::Corrupt("graph page metadata".into()));
        };
        let mut graph = Graph::default();
        for row in rows {
            match row[0] {
                Val::Int(1) => graph.nodes.push(from_json(&row[3], "node")?),
                Val::Int(2) => graph.edges.push(from_json(&row[3], "edge")?),
                Val::Int(3) => {
                    let task: Task = from_json(&row[3], "task")?;
                    graph.tasks.insert(task.id.clone(), task);
                }
                _ => return Err(StoreError::Corrupt("graph page row".into())),
            }
        }
        let loaded = offset + graph.nodes.len();
        Ok(GraphPage {
            graph, revision: *revision, total_nodes: *total as usize,
            next_offset: (loaded < *total as usize).then_some(loaded),
        })
    }

    async fn get_node(&self, project: &str, id: &str) -> Result<Option<Node>> {
        self.backend.query(stmt("SELECT body FROM nodes WHERE project = ? AND id = ?", vec![project.into(), id.into()]))
            .await?.first().map(|r| from_json(&r[0], "node")).transpose()
    }

    async fn get_edge(&self, project: &str, id: &str) -> Result<Option<Edge>> {
        self.backend.query(stmt("SELECT body FROM edges WHERE project = ? AND id = ?", vec![project.into(), id.into()]))
            .await?.first().map(|r| from_json(&r[0], "edge")).transpose()
    }

    async fn edges_between(&self, project: &str, from: &str, to: &str) -> Result<Vec<Edge>> {
        self.backend.query(stmt("SELECT body FROM edges WHERE project = ? AND from_id = ? AND to_id = ? ORDER BY id", vec![project.into(), from.into(), to.into()]))
            .await?.iter().map(|r| from_json(&r[0], "edge")).collect()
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
        let guard = crate::SYNC_WRITE.try_with(|op| op.guard(project, expected, &mut stmts)).unwrap_or(guard);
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

    async fn current_documents(&self, project: &str, kind: &str) -> Result<Vec<Document>> {
        let rows = self.backend.query(stmt(
            "SELECT kind, id, content_type, updated_at, body FROM documents WHERE project = ? AND kind = ? AND replace(id, '/historico/', '') = id AND replace(id, '/.historico/', '') = id AND substr(id, 1, 17) <> 'canvas/.revisoes/' ORDER BY id",
            vec![project.into(), kind.into()],
        )).await?;
        Ok(rows.iter().map(|r| Document {
            meta: DocumentMeta {
                kind: text_at(r, 0).unwrap_or_default(),
                id: text_at(r, 1).unwrap_or_default(),
                content_type: text_at(r, 2).unwrap_or_default(),
                updated_at: text_at(r, 3).unwrap_or_default(),
            },
            body: text_at(r, 4).unwrap_or_default(),
        }).collect())
    }
}

#[cfg(all(test, feature = "turso"))]
mod graph_page_tests {
    use super::*;

    #[tokio::test]
    async fn seed_prioritizes_degree_and_recency_then_pages_edges_once() {
        let store = crate::open("sqlite::memory:", Default::default()).await.unwrap();
        let schema = Schema::default();
        store.create_project("test", None, &schema).await.unwrap();
        let now = time::parse("2026-01-01").unwrap();
        let cycle = kg_core::lifecycle::new_cycle(&schema, now);
        let ids: Vec<_> = (0..125).map(|i| format!("concept:node-{i:03}")).collect();
        let mut changes = ChangeSet::default();
        for (i, id) in ids.iter().enumerate() {
            let mut node: Node = serde_json::from_value(serde_json::json!({
                "id": id, "type": "concept", "title": id, "summary": id, "cycle": cycle,
            })).unwrap();
            if (110..120).contains(&i) {
                node.provenance.updated_at = Some(time::parse("2026-01-02").unwrap());
            }
            changes.upsert_nodes.push(node);
        }
        for (from, to) in [(80, 81), (80, 82), (109, 124)] {
            changes.upsert_edges.push(serde_json::from_value(serde_json::json!({
                "id": kg_core::edge_id(&ids[from], "depends-on", &ids[to]),
                "from": ids[from], "to": ids[to], "type": "depends-on",
                "description": "link", "proximity": 0.5, "cycle": cycle,
            })).unwrap());
        }
        store.commit("test", 0, &changes, &[]).await.unwrap();
        let seed = store.graph_page("test", 0).await.unwrap();
        assert_eq!((seed.revision, seed.total_nodes, seed.next_offset), (1, 125, Some(60)));
        assert!(seed.graph.node(&ids[80]).is_some());
        assert!(ids[110..120].iter().all(|id| seed.graph.node(id).is_some()));
        let mut nodes = seed.graph.nodes;
        let mut edges = seed.graph.edges;
        let second = store.graph_page("test", 60).await.unwrap();
        assert_eq!((second.graph.nodes.len(), second.next_offset), (60, Some(120)));
        nodes.extend(second.graph.nodes);
        edges.extend(second.graph.edges);
        let last = store.graph_page("test", 120).await.unwrap();
        assert_eq!((last.graph.nodes.len(), last.next_offset), (5, None));
        nodes.extend(last.graph.nodes);
        edges.extend(last.graph.edges);
        nodes.sort_by(|a, b| a.id.cmp(&b.id));
        edges.sort_by(|a, b| a.id.cmp(&b.id));
        let (full, _) = store.load_graph("test").await.unwrap();
        assert_eq!(nodes, full.nodes);
        assert_eq!(edges, full.edges);
    }
}
