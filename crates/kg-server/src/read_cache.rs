//! Per-router cache. Authentication and host checks run outside this layer.
use axum::{
    body::{Body, Bytes},
    extract::{Request, State},
    http::{StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use kg_engine::Kg;
use sha2::{Digest, Sha256};
use std::{collections::VecDeque, sync::Arc};
use tokio::sync::Mutex;

const MAX_BYTES: usize = 32 * 1024 * 1024;

// A local, disposable second level. Its namespace belongs to the source database.
struct Disk {
    connection: Mutex<libsql::Connection>,
    namespace: String,
}

impl Disk {
    async fn open(path: std::path::PathBuf, namespace: String) -> libsql::Result<Self> {
        let database = libsql::Builder::new_local(path).build().await?;
        let connection = database.connect()?;
        connection
            .execute_batch(
                "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS kg_http_cache (
                 key TEXT PRIMARY KEY, body BLOB NOT NULL, saved INTEGER NOT NULL
             );",
            )
            .await?;
        Ok(Self {
            connection: Mutex::new(connection),
            namespace,
        })
    }

    async fn get(&self, key: &str) -> libsql::Result<Option<Bytes>> {
        let connection = self.connection.lock().await;
        let mut rows = connection
            .query(
                "SELECT body FROM kg_http_cache WHERE key = ?",
                [format!("v2:{}:{key}", self.namespace)],
            )
            .await?;
        match rows.next().await? {
            Some(row) => Ok(Some(Bytes::from(row.get::<Vec<u8>>(0)?))),
            None => Ok(None),
        }
    }

    async fn put(&self, key: &str, body: &Bytes) -> libsql::Result<()> {
        let connection = self.connection.lock().await;
        let tx = connection.transaction().await?;
        tx.execute(
            "INSERT OR REPLACE INTO kg_http_cache(key,body,saved) VALUES(?,?,?)",
            libsql::params![
                format!("v2:{}:{key}", self.namespace),
                body.to_vec(),
                chrono::Utc::now().timestamp_millis()
            ],
        )
        .await?;
        tx.execute(
            "DELETE FROM kg_http_cache WHERE key IN (
                 SELECT key FROM (
                     SELECT key, SUM(length(body)) OVER (ORDER BY saved DESC, rowid DESC) AS size,
                            ROW_NUMBER() OVER (ORDER BY saved DESC, rowid DESC) AS position
                     FROM kg_http_cache
                 ) WHERE size > 134217728 OR position > 1024
             )",
            (),
        )
        .await?;
        tx.commit().await
    }
}

struct Entry {
    key: String,
    tag: String,
    body: Bytes,
}

struct Version {
    project: String,
    value: (i64, i64),
    checked: std::time::Instant,
}

#[derive(Clone)]
pub struct ReadCache {
    kg: Kg,
    versions: Arc<Mutex<Vec<Version>>>,
    fills: Arc<[Mutex<()>; 64]>,
    disk: Arc<tokio::sync::OnceCell<Option<Disk>>>,
    entries: Arc<Mutex<VecDeque<Entry>>>,
}

impl ReadCache {
    pub fn new(kg: Kg) -> Self {
        Self {
            kg,
            versions: Default::default(),
            fills: Arc::new(std::array::from_fn(|_| Mutex::new(()))),
            entries: Default::default(),
            disk: Default::default(),
        }
    }

    // External writers can run in another process. Bound the lifetime of a
    // remote revision check and invalidate immediately after viewer writes.
    async fn version(&self, project: &str, fresh: bool) -> Option<(i64, i64)> {
        if fresh || !matches!(self.kg.store().backend(), "postgres" | "turso") {
            return self.kg.store().read_version(project).await.ok();
        }
        let mut versions = self.versions.lock().await;
        versions.retain(|v| v.checked.elapsed() < std::time::Duration::from_millis(750));
        if let Some(v) = versions.iter().find(|v| v.project == project) {
            return Some(v.value);
        }
        let checked = std::time::Instant::now();
        let value = self.kg.store().read_version(project).await.ok()?;
        versions.push(Version {
            project: project.to_owned(),
            value,
            checked,
        });
        Some(value)
    }

    async fn disk(&self) -> Option<&Disk> {
        self.disk
            .get_or_init(|| async {
                let path = match std::env::var_os("KG_READ_CACHE_PATH") {
                    Some(path) if path.is_empty() => return None,
                    Some(path) => std::path::PathBuf::from(path),
                    None if matches!(self.kg.store().backend(), "postgres" | "turso") => {
                        let root = std::env::var_os("XDG_CACHE_HOME")
                            .map(std::path::PathBuf::from)
                            .or_else(|| {
                                std::env::var_os("HOME")
                                    .map(|h| std::path::PathBuf::from(h).join(".cache"))
                            })?;
                        let dir = root.join("kg/http");
                        let mut builder = std::fs::DirBuilder::new();
                        #[cfg(unix)]
                        {
                            use std::os::unix::fs::DirBuilderExt;
                            builder.mode(0o700);
                        }
                        builder.recursive(true).create(&dir).ok()?;
                        dir.join("responses.sqlite")
                    }
                    None => return None,
                };
                let namespace = self.kg.store().cache_identity().await.ok()?;
                match Disk::open(path, namespace).await {
                    Ok(disk) => Some(disk),
                    Err(_) => {
                        tracing::warn!("SQLite read cache unavailable");
                        None
                    }
                }
            })
            .await
            .as_ref()
    }
}

fn reply(entry: &Entry, validator: Option<&str>, source: &str) -> Response {
    let mut response = if validator == Some(&entry.tag) {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        Response::new(Body::from(entry.body.clone()))
    };
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
    headers.insert(header::CACHE_CONTROL, "private, no-cache".parse().unwrap());
    headers.insert(header::ETAG, entry.tag.parse().unwrap());
    headers.insert("x-kg-read-cache", source.parse().unwrap());
    response
}

pub async fn serve(State(cache): State<ReadCache>, request: Request, next: Next) -> Response {
    let Some((project, route)) = request
        .uri()
        .path()
        .strip_prefix("/api/projects/")
        .and_then(|path| path.split_once('/'))
    else {
        return next.run(request).await;
    };
    if (route == "sync/push" && request.method() == "POST") || route == "sync/pull" {
        let response = next.run(request).await;
        cache.versions.lock().await.clear();
        return response;
    }
    if request.method() != "GET"
        || !matches!(
            route,
            "graph" | "graph/page" | "home" | "changes" | "schema" | "search"
        )
    {
        return next.run(request).await;
    }
    let project = project.to_owned();
    let fresh = !request.headers().contains_key("x-kg-private")
        && request
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|h| h.to_str().ok())
            .is_some_and(|s| s.contains("no-cache") || s.contains("no-store"));
    let Some(version) = cache.version(&project, fresh).await else {
        return next.run(request).await;
    };
    // Rolling time windows and effective statuses age even without a commit.
    let bucket = if matches!(route, "home" | "changes" | "search") {
        chrono::Utc::now().timestamp() / 60
    } else {
        0
    };
    let dependency = match route {
        "schema" => (0, version.1),
        "graph" | "graph/page" => (version.0, 0),
        _ => version,
    };
    let key = format!("{}:{dependency:?}:{bucket}", request.uri());
    let stripe = Sha256::digest(key.as_bytes())[0] as usize % cache.fills.len();
    let _fill = cache.fills[stripe].lock().await;
    let validator = request
        .headers()
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    {
        let mut entries = cache.entries.lock().await;
        if let Some(index) = entries.iter().position(|e| e.key == key) {
            let entry = entries.remove(index).unwrap();
            let response = reply(&entry, validator.as_deref(), "memory");
            entries.push_back(entry);
            return response;
        }
    }
    // Avoid persisting user queries in the SQLite key.
    let disk = if route == "search" {
        None
    } else {
        cache.disk().await
    };
    let cached = match disk {
        Some(db) => db.get(&key).await.ok().flatten(),
        None => None,
    };
    let (body, source) = if let Some(body) = cached {
        (body, "sqlite")
    } else {
        let response = next.run(request).await;
        if response.status() != StatusCode::OK
            || cache.kg.store().read_version(&project).await.ok() != Some(version)
        {
            return response;
        }
        let Ok(body) = axum::body::to_bytes(response.into_body(), usize::MAX).await else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        if let Some(db) = disk
            && body.len() <= MAX_BYTES
            && db.put(&key, &body).await.is_err()
        {
            tracing::warn!("could not persist read cache entry");
        }
        (body, "miss")
    };
    let tag = format!("W/\"{:x}\"", Sha256::digest(&body));
    let entry = Entry { key, tag, body };
    let response = reply(&entry, validator.as_deref(), source);
    if entry.body.len() <= MAX_BYTES {
        let mut entries = cache.entries.lock().await;
        entries.retain(|e| e.key != entry.key);
        entries.push_back(entry);
        while entries.len() > 256 || entries.iter().map(|e| e.body.len()).sum::<usize>() > MAX_BYTES
        {
            entries.pop_front();
        }
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn disk_survives_reopen_and_isolates_databases() {
        let path = std::env::temp_dir().join(format!(
            "kg-read-test-{}-{}.db",
            std::process::id(),
            chrono::Utc::now().timestamp_micros()
        ));
        let cache = Disk::open(path.clone(), "one".into()).await.unwrap();
        let body = Bytes::from_static(b"content");
        cache.put("graph:1", &body).await.unwrap();
        drop(cache);
        let cache = Disk::open(path.clone(), "one".into()).await.unwrap();
        assert_eq!(cache.get("graph:1").await.unwrap(), Some(body));
        assert!(cache.get("graph:2").await.unwrap().is_none());
        drop(cache);
        let other = Disk::open(path.clone(), "two".into()).await.unwrap();
        assert!(other.get("graph:1").await.unwrap().is_none());
        drop(other);
        std::fs::remove_file(path).unwrap();
    }
}
