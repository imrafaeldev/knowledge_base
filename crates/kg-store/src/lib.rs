//! Storage for the knowledge graph.
//!
//! [`Store`] is the only interface the engine sees. [`open`] picks a backend from a URL:
//!
//! | URL                                   | Backend                                  |
//! |---------------------------------------|------------------------------------------|
//! | `libsql://…` / `https://…` + token    | Turso, remote (feature `turso`)          |
//! | same + `KG_REPLICA_PATH`/`replica`    | Turso embedded replica (local reads)     |
//! | `sqlite:path`, `file:path`, `*.db`    | local SQLite file through libSQL         |
//! | `:memory:` / `sqlite::memory:`        | in-memory SQLite (tests)                 |
//! | `postgres://…`, `postgresql://…`      | PostgreSQL (feature `postgres`)          |

use std::sync::Arc;

use async_trait::async_trait;
use kg_core::{ChangeSet, Graph, JournalEntry, Project, Schema, SessionRecord};
use serde::Serialize;

#[cfg(feature = "turso")]
mod libsql_backend;
#[cfg(feature = "postgres")]
mod postgres_backend;
mod sql;
mod sync;
pub use sync::{SyncWrite, SYNC_WRITE};

pub use sql::SqlStore;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("project not found: {0}")]
    ProjectNotFound(String),
    #[error("project already exists: {0}")]
    ProjectExists(String),
    /// Optimistic concurrency: someone committed since the graph was loaded.
    #[error("revision conflict on project {project}: expected {expected}")]
    Conflict { project: String, expected: i64 },
    #[error("database schema version {found} is newer than supported version {current}")]
    UnsupportedSchemaVersion { found: i64, current: i64 },
    #[error("unsupported database url: {0}")]
    UnsupportedUrl(String),
    #[error("{0}")]
    Connection(&'static str),
    #[error("database error: {0}")]
    Backend(String),
    #[error("corrupt row: {0}")]
    Corrupt(String),
}

pub type Result<T, E = StoreError> = std::result::Result<T, E>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentMeta {
    pub kind: String,
    pub id: String,
    pub content_type: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    #[serde(flatten)]
    pub meta: DocumentMeta,
    pub body: String,
}

/// An item citing a file or URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceRef {
    pub item_id: String,
    pub nature: String,
    pub repo: Option<String>,
    pub path: Option<String>,
}

/// One use of something, counted on a day: an item (`kind` `item`, `event` `returned`, `read`
/// or `used`) or a term a search could not answer (`kind` `gap`, `event` `search`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageEntry {
    pub kind: String,
    pub subject: String,
    pub event: String,
}

/// The uses of one subject and event over a period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageTotal {
    pub kind: String,
    pub subject: String,
    pub event: String,
    pub count: i64,
}

#[derive(Default)]
pub struct HomeGraph {
    pub nodes: std::collections::HashMap<String, HomeNode>,
    pub edges: std::collections::HashSet<String>,
}

pub struct HomeNode {
    pub title: String,
    pub domain: Option<String>,
}

pub struct GraphPage {
    pub graph: Graph,
    pub revision: i64,
    pub total_nodes: usize,
    pub next_offset: Option<usize>,
}

#[async_trait]
pub trait Store: Send + Sync {
    /// Short backend name: `sqlite`, `turso`, `turso-replica` or `postgres`.
    fn backend(&self) -> &'static str;

    /// Applies pending migrations (idempotent).
    async fn migrate(&self) -> Result<()>;

    async fn list_projects(&self) -> Result<Vec<Project>>;
    async fn get_project(&self, name: &str) -> Result<Option<Project>>;
    async fn create_project(
        &self,
        name: &str,
        root: Option<&str>,
        schema: &Schema,
    ) -> Result<Project>;
    async fn set_root(&self, name: &str, root: Option<&str>) -> Result<()>;
    async fn get_schema(&self, project: &str) -> Result<Schema>;
    async fn put_schema(&self, project: &str, schema: &Schema) -> Result<()>;

    async fn sync_cursor(&self, project: &str) -> Result<i64>;
    async fn sync_pull(&self, project: &str, cursor: i64) -> Result<Vec<serde_json::Value>>;
    async fn sync_ack(&self, project: &str, device: &str, cursor: i64) -> Result<()>;
    async fn sync_noop(&self, project: &str, op: &SyncWrite) -> Result<bool>;
    async fn sync_receipt(&self, project: &str, id: &str) -> Result<Option<(String, i64)>>;
    async fn sync_schema(&self, project: &str, schema: &Schema, expected: (i64,i64)) -> Result<()>;
    async fn cache_identity(&self) -> Result<String>;

    /// Graph revision and document/schema generation from the same snapshot.
    async fn read_version(&self, project: &str) -> Result<(i64, i64)>;

    async fn home_graph(&self, project: &str) -> Result<HomeGraph>;

    /// The whole graph of a project and its revision.
    async fn load_graph(&self, project: &str) -> Result<(Graph, i64)>;
    /// Offset zero selects the central and recent nodes; continue with `next_offset` at the same revision.
    async fn graph_page(&self, project: &str, offset: usize) -> Result<GraphPage>;
    async fn get_node(&self, project: &str, id: &str) -> Result<Option<kg_core::Node>>;
    async fn get_edge(&self, project: &str, id: &str) -> Result<Option<kg_core::Edge>>;
    async fn edges_between(&self, project: &str, from: &str, to: &str) -> Result<Vec<kg_core::Edge>>;

    /// Writes a change set atomically if the project is still at `expected_revision`;
    /// returns the new revision or [`StoreError::Conflict`].
    async fn commit(
        &self,
        project: &str,
        expected_revision: i64,
        changes: &ChangeSet,
        journal: &[JournalEntry],
    ) -> Result<i64>;

    /// Most recent journal entries first.
    async fn journal(&self, project: &str, limit: u32) -> Result<Vec<JournalEntry>>;
    /// Events in chronological order, including `since` and excluding `until`.
    async fn journal_range(
        &self,
        project: &str,
        since: Option<kg_core::time::Timestamp>,
        until: Option<kg_core::time::Timestamp>,
    ) -> Result<Vec<JournalEntry>>;
    async fn append_session(&self, project: &str, record: &SessionRecord) -> Result<()>;
    async fn sessions(&self, project: &str, limit: u32) -> Result<Vec<SessionRecord>>;

    /// Counts one use per entry on `day` and forgets what is older than `keep_from_day`. Usage is
    /// telemetry: it never changes the revision of the project.
    async fn usage_add(
        &self,
        project: &str,
        day: &str,
        entries: &[UsageEntry],
        keep_from_day: &str,
    ) -> Result<()>;
    /// Uses per subject and event from `from_day` (inclusive) on.
    async fn usage_totals(&self, project: &str, from_day: &str) -> Result<Vec<UsageTotal>>;
    /// Remembers what a session read (forgetting what is older than `keep_from_day`).
    async fn usage_reads_add(
        &self,
        project: &str,
        session: &str,
        day: &str,
        ids: &[String],
        keep_from_day: &str,
    ) -> Result<()>;
    /// What a session read.
    async fn usage_reads(&self, project: &str, session: &str) -> Result<Vec<String>>;
    /// Stores a rating of an item.
    async fn usage_rating_add(
        &self,
        project: &str,
        at: kg_core::time::Timestamp,
        item_id: &str,
        body: &serde_json::Value,
    ) -> Result<()>;
    /// Ratings, newest first, of one item or of every item.
    async fn usage_ratings(
        &self,
        project: &str,
        item_id: Option<&str>,
        limit: u32,
    ) -> Result<Vec<serde_json::Value>>;

    /// Items whose sources cite `path` (in `repo`, when given).
    async fn items_citing(
        &self,
        project: &str,
        repo: Option<&str>,
        path: &str,
    ) -> Result<Vec<SourceRef>>;

    async fn put_document(
        &self,
        project: &str,
        kind: &str,
        id: &str,
        content_type: &str,
        body: &str,
    ) -> Result<()>;
    async fn get_document(&self, project: &str, kind: &str, id: &str) -> Result<Option<Document>>;
    async fn list_documents(&self, project: &str, kind: Option<&str>) -> Result<Vec<DocumentMeta>>;
    /// Current documents with bodies; excludes revision history.
    async fn current_documents(&self, project: &str, kind: &str) -> Result<Vec<Document>>;
    /// Removes a document; `true` when it existed.
    async fn delete_document(&self, project: &str, kind: &str, id: &str) -> Result<bool>;
}

/// Connection options beyond the URL (Turso credentials and replica).
#[derive(Debug, Clone, Default)]
pub struct OpenOptions {
    /// Turso auth token (`KG_DATABASE_TOKEN`); also accepted as `?authToken=` in the URL.
    pub auth_token: Option<String>,
    /// Local file for a Turso embedded replica (`KG_REPLICA_PATH`).
    pub replica_path: Option<String>,
}

impl OpenOptions {
    pub fn from_env() -> Self {
        Self {
            auth_token: std::env::var("KG_DATABASE_TOKEN")
                .ok()
                .filter(|s| !s.is_empty()),
            replica_path: std::env::var("KG_REPLICA_PATH")
                .ok()
                .filter(|s| !s.is_empty()),
        }
    }
}

/// Requires one explicit non-downgrading PostgreSQL TLS mode.
pub fn postgres_tls_required(url: &str) -> bool {
    let mut modes = postgres_query(url)
        .filter_map(|(key, value)| matches!(key.as_ref(), "sslmode" | "ssl-mode").then_some(value));
    matches!(modes.next().as_deref(), Some("require" | "verify-ca" | "verify-full")) && modes.next().is_none()
}

fn postgres_query(url: &str) -> form_urlencoded::Parse<'_> {
    let (address, _) = url.split_once('#').unwrap_or((url, ""));
    let (_, query) = address.split_once('?').unwrap_or((address, ""));
    form_urlencoded::parse(query.as_bytes())
}

/// Tests a connection without applying the KG schema or creating the selected SQLite file.
pub async fn test_connection(url: &str, options: OpenOptions) -> Result<()> {
    use sql::{Backend, stmt};

    if url.starts_with("postgres://") || url.starts_with("postgresql://") {
        #[cfg(feature = "postgres")]
        {
            let backend = postgres_backend::PgBackend::connect(url).await?;
            backend.query(stmt("SELECT 1", vec![])).await?;
            return Ok(());
        }
        #[cfg(not(feature = "postgres"))]
        return Err(StoreError::UnsupportedUrl(
            "PostgreSQL (built without the 'postgres' feature)".into(),
        ));
    }

    #[cfg(feature = "turso")]
    {
        let remote = ["libsql://", "https://", "http://", "turso://"]
            .iter()
            .any(|prefix| url.starts_with(prefix));
        if !remote {
            let path = url
                .strip_prefix("sqlite://")
                .or_else(|| url.strip_prefix("sqlite:"))
                .or_else(|| url.strip_prefix("file:"))
                .unwrap_or(url);
            if path.is_empty() {
                return Err(StoreError::Backend("SQLite path is empty".into()));
            }
            if path != ":memory:" && !std::path::Path::new(path).exists() {
                let mut parent = std::path::Path::new(path).parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(std::path::Path::new("."));
                while !parent.exists() {
                    parent = parent.parent().filter(|p| !p.as_os_str().is_empty())
                        .unwrap_or(std::path::Path::new("."));
                }
                let probe = parent.join(format!(
                    ".kg-probe-{}-{}", std::process::id(),
                    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                        .map_err(|_| StoreError::Backend("clock error".into()))?.as_nanos()
                ));
                let file = std::fs::OpenOptions::new().write(true).create_new(true).open(&probe)
                    .map_err(|_| StoreError::Backend("SQLite directory is not writable".into()))?;
                drop(file);
                std::fs::remove_file(probe)
                    .map_err(|_| StoreError::Backend("could not remove SQLite probe".into()))?;
                let backend = libsql_backend::LibsqlBackend::open("sqlite::memory:", &options).await?;
                backend.query(stmt("SELECT 1", vec![])).await?;
                return Ok(());
            }
        }
        let backend = libsql_backend::LibsqlBackend::open(url, &options)
            .await
            .map_err(|_| StoreError::Backend("database connection failed".into()))?;
        backend
            .query(stmt("SELECT 1", vec![]))
            .await
            .map_err(|_| StoreError::Backend("database connection test failed".into()))?;
        Ok(())
    }
    #[cfg(not(feature = "turso"))]
    {
        let _ = options;
        Err(StoreError::UnsupportedUrl(
            "database backend (built without the 'turso' feature)".into(),
        ))
    }
}

#[cfg(all(test, feature = "turso"))]
mod connection_tests {
    use super::*;
    use crate::sql::{Backend, stmt};

    #[tokio::test]
    async fn current_documents_fetches_bodies_without_history() {
        let store = open("sqlite::memory:", OpenOptions::default()).await.unwrap();
        store.create_project("p", None, &kg_core::Schema::default()).await.unwrap();
        for id in ["canvas/a.json", "canvas/.revisoes/a/1.json", "changes/a/historico/1.json", "specs/.historico/a/1.json", "changes/a/Historico/1.json"] {
            store.put_document("p", "test", id, "application/json", id).await.unwrap();
        }
        let docs = store.current_documents("p", "test").await.unwrap();
        assert_eq!(docs.iter().map(|d| d.meta.id.as_str()).collect::<Vec<_>>(),
            vec!["canvas/a.json", "changes/a/Historico/1.json"]);
        assert!(docs.iter().all(|d| d.body == d.meta.id));
    }

    #[test]
    fn managed_postgres_tls_mode_cannot_be_overridden() {
        assert!(postgres_tls_required("postgres://host/db?sslmode=verify-full"));
        assert!(!postgres_tls_required("postgres://host/db"));
        assert!(!postgres_tls_required("postgres://host/db?sslmode=require&sslmode=disable"));
        assert!(!postgres_tls_required("postgres://host/db?sslmode=require&%73slmode=disable"));
        assert!(!postgres_tls_required("postgres://host/db?sslmode=require&ssl-mode=disable"));
        assert!(postgres_tls_required("postgres://host/db?ssl-mode=verify-full"));
    }

    #[tokio::test]
    async fn connection_test_does_not_apply_migrations() {
        test_connection("sqlite::memory:", OpenOptions::default())
            .await
            .unwrap();
        let path = std::env::temp_dir().join(format!(
            "kg-connection-test-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let url = format!("sqlite:{}", path.display());
        test_connection(&url, OpenOptions::default()).await.unwrap();
        assert!(!path.exists());
        let backend = libsql_backend::LibsqlBackend::open(&url, &OpenOptions::default())
            .await
            .unwrap();
        test_connection(&url, OpenOptions::default()).await.unwrap();
        let rows = backend
            .query(stmt(
                "SELECT name FROM sqlite_master WHERE name = 'kg_migrations'",
                vec![],
            ))
            .await
            .unwrap();
        assert!(rows.is_empty());
        drop(backend);
        std::fs::remove_file(path).unwrap();
    }

    #[tokio::test]
    #[ignore = "requires a dedicated Turso database"]
    async fn turso_dedicated_database() {
        let url = std::env::var("KG_TEST_TURSO_DATABASE_URL").expect("set a dedicated Turso URL");
        let token = std::env::var("KG_TEST_TURSO_DATABASE_TOKEN").expect("set a Turso test token");
        let options = OpenOptions { auth_token: Some(token), replica_path: None };
        test_connection(&url, options.clone()).await.expect("connection test failed");
        let store = open(&url, options.clone()).await.unwrap_or_else(|_| panic!("opening Turso failed"));
        let project = format!("kg-wizard-test-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());
        store.create_project(&project, None, &kg_core::Schema::default()).await.unwrap();
        store.put_document(&project, "test", "persist", "text/plain", "persisted").await.unwrap();
        drop(store);
        let store = open(&url, options.clone()).await.unwrap_or_else(|_| panic!("reopening Turso failed"));
        assert_eq!(store.get_document(&project, "test", "persist").await.unwrap().unwrap().body, "persisted");
        let backend = libsql_backend::LibsqlBackend::open(&url, &options).await.unwrap_or_else(|_| panic!("connecting to Turso failed"));
        backend.execute(stmt("DELETE FROM projects WHERE name = ?", vec![project.into()])).await.unwrap();
    }
}

/// Opens (and migrates) the store for a database URL.
pub async fn open(url: &str, options: OpenOptions) -> Result<Arc<dyn Store>> {
    let store: Arc<dyn Store> =
        if url.starts_with("postgres://") || url.starts_with("postgresql://") {
            #[cfg(feature = "postgres")]
            {
                Arc::new(SqlStore::new(
                    postgres_backend::PgBackend::connect(url).await?,
                ))
            }
            #[cfg(not(feature = "postgres"))]
            return Err(StoreError::UnsupportedUrl(
                "PostgreSQL (built without the 'postgres' feature)".into(),
            ));
        } else {
            #[cfg(feature = "turso")]
            {
                Arc::new(SqlStore::new(
                    libsql_backend::LibsqlBackend::open(url, &options).await?,
                ))
            }
            #[cfg(not(feature = "turso"))]
            {
                let _ = options;
                return Err(StoreError::UnsupportedUrl(
                    "database backend (built without the 'turso' feature)".into(),
                ));
            }
        };
    store.migrate().await?;
    Ok(store)
}

/// Default database location: `$KG_DATABASE_URL`, else `sqlite:$XDG_DATA_HOME/kg/kg.db`.
pub fn default_url() -> String {
    if let Ok(u) = std::env::var("KG_DATABASE_URL")
        && !u.is_empty()
    {
        return u;
    }
    let base = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| std::path::Path::new(&h).join(".local/share"))
        })
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    format!("sqlite:{}", base.join("kg").join("kg.db").display())
}
