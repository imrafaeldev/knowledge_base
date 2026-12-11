//! Turso / libSQL backend: remote databases, embedded replicas and local SQLite files.

use async_trait::async_trait;
use tokio::sync::Mutex;

use crate::sql::{Backend, Dialect, Row, Stmt, Val};
use crate::{OpenOptions, Result, StoreError};

pub struct LibsqlBackend {
    db: libsql::Database,
    // One connection, serialized: SQLite has a single writer anyway, and transactions must not interleave.
    conn: Mutex<libsql::Connection>,
    name: &'static str,
    replica: bool,
}

fn err(e: libsql::Error) -> StoreError {
    StoreError::Backend(e.to_string())
}

fn to_value(v: Val) -> libsql::Value {
    match v {
        Val::Null => libsql::Value::Null,
        Val::Int(i) => libsql::Value::Integer(i),
        Val::Text(s) | Val::Json(s) => libsql::Value::Text(s),
    }
}

fn from_value(v: libsql::Value) -> Val {
    match v {
        libsql::Value::Null => Val::Null,
        libsql::Value::Integer(i) => Val::Int(i),
        libsql::Value::Real(f) => Val::Text(f.to_string()),
        libsql::Value::Text(s) => Val::Text(s),
        libsql::Value::Blob(b) => Val::Text(String::from_utf8_lossy(&b).into_owned()),
    }
}

/// Splits `?authToken=` off a remote URL.
fn split_token(url: &str) -> (String, Option<String>) {
    match url.split_once('?') {
        Some((base, query)) => {
            let token = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("authToken="))
                .map(str::to_string);
            (base.to_string(), token)
        }
        None => (url.to_string(), None),
    }
}

impl LibsqlBackend {
    pub async fn open(url: &str, options: &OpenOptions) -> Result<Self> {
        let remote = ["libsql://", "https://", "http://", "turso://"]
            .iter()
            .any(|p| url.starts_with(p));
        let (db, name, replica) = if remote {
            let (base, url_token) = split_token(url);
            let base = base.replacen("turso://", "libsql://", 1);
            let token = url_token
                .or_else(|| options.auth_token.clone())
                .unwrap_or_default();
            match &options.replica_path {
                Some(path) => {
                    if let Some(parent) = std::path::Path::new(path)
                        .parent()
                        .filter(|p| !p.as_os_str().is_empty())
                    {
                        std::fs::create_dir_all(parent)
                            .map_err(|e| StoreError::Backend(e.to_string()))?;
                    }
                    let db = libsql::Builder::new_remote_replica(path, base, token)
                        .build()
                        .await
                        .map_err(err)?;
                    (db, "turso-replica", true)
                }
                None => (
                    libsql::Builder::new_remote(base, token)
                        .build()
                        .await
                        .map_err(err)?,
                    "turso",
                    false,
                ),
            }
        } else {
            let path = url
                .strip_prefix("sqlite://")
                .or_else(|| url.strip_prefix("sqlite:"))
                .or_else(|| url.strip_prefix("file:"))
                .unwrap_or(url);
            let path = if path.is_empty() || path == ":memory:" {
                ":memory:"
            } else {
                path
            };
            if path != ":memory:"
                && let Some(parent) = std::path::Path::new(path)
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
            {
                std::fs::create_dir_all(parent).map_err(|e| StoreError::Backend(e.to_string()))?;
            }
            (
                libsql::Builder::new_local(path)
                    .build()
                    .await
                    .map_err(err)?,
                "sqlite",
                false,
            )
        };
        if replica {
            db.sync().await.map_err(err)?;
        }
        let conn = db.connect().map_err(err)?;
        if name == "sqlite" {
            // best effort: not every libSQL target accepts every pragma
            let _ = conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL; PRAGMA busy_timeout = 5000;").await;
        } else {
            let _ = conn.execute("PRAGMA foreign_keys = ON", ()).await;
        }
        Ok(Self {
            db,
            conn: Mutex::new(conn),
            name,
            replica,
        })
    }
}

async fn run_query(conn: &libsql::Connection, s: Stmt) -> Result<Vec<Row>> {
    let params: Vec<libsql::Value> = s.params.into_iter().map(to_value).collect();
    let mut rows = conn.query(s.sql, params).await.map_err(err)?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().await.map_err(err)? {
        let n = row.column_count();
        let mut r = Vec::with_capacity(n as usize);
        for i in 0..n {
            r.push(from_value(row.get_value(i).map_err(err)?));
        }
        out.push(r);
    }
    Ok(out)
}

async fn run_execute(conn: &libsql::Connection, s: Stmt) -> Result<u64> {
    let params: Vec<libsql::Value> = s.params.into_iter().map(to_value).collect();
    conn.execute(s.sql, params).await.map_err(err)
}

#[async_trait]
impl Backend for LibsqlBackend {
    fn name(&self) -> &'static str {
        self.name
    }

    fn dialect(&self) -> Dialect {
        Dialect::Sqlite
    }

    async fn execute_script(&self, sql: &str) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute_batch(sql).await.map_err(err)?;
        Ok(())
    }

    async fn query(&self, s: Stmt) -> Result<Vec<Row>> {
        let conn = self.conn.lock().await;
        run_query(&conn, s).await
    }

    async fn execute(&self, s: Stmt) -> Result<u64> {
        let conn = self.conn.lock().await;
        run_execute(&conn, s).await
    }

    async fn atomic(&self, guard: Stmt, stmts: Vec<Stmt>) -> Result<bool> {
        let conn = self.conn.lock().await;
        let tx = conn.transaction().await.map_err(err)?;
        if run_execute(&tx, guard).await? != 1 {
            tx.rollback().await.map_err(err)?;
            return Ok(false);
        }
        for s in stmts {
            if let Err(e) = run_execute(&tx, s).await {
                let _ = tx.rollback().await;
                return Err(e);
            }
        }
        tx.commit().await.map_err(err)?;
        Ok(true)
    }

    async fn after_write(&self) -> Result<()> {
        if self.replica {
            self.db.sync().await.map_err(err)?;
        }
        Ok(())
    }
}
