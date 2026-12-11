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

    /// The whole graph of a project and its revision.
    async fn load_graph(&self, project: &str) -> Result<(Graph, i64)>;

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
            return Err(StoreError::UnsupportedUrl(format!(
                "{url} (built without the 'postgres' feature)"
            )));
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
                return Err(StoreError::UnsupportedUrl(format!(
                    "{url} (built without the 'turso' feature)"
                )));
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
