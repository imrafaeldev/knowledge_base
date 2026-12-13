//! PostgreSQL backend. `?` placeholders are rewritten to `$n`; JSON is bound as JSONB.

mod channel_binding;

use async_trait::async_trait;
use sqlx::postgres::{PgArguments, PgPool, PgPoolOptions, PgRow};
use sqlx::query::Query;
use sqlx::{Column, Postgres, Row as _, TypeInfo};

use crate::sql::{Backend, Dialect, Row, Stmt, Val};
use crate::{Result, StoreError};

pub enum PgBackend {
    Sqlx(PgPool),
    ChannelBound(channel_binding::ChannelBoundBackend),
}

fn err(e: sqlx::Error) -> StoreError {
    StoreError::Backend(e.to_string())
}

impl PgBackend {
    pub async fn connect(url: &str) -> Result<Self> {
        // SQLx ignores this option. Only the channel-bound client can enforce it.
        if crate::postgres_query(url)
            .any(|(key, value)| key == "channel_binding" && value == "require")
        {
            return channel_binding::ChannelBoundBackend::connect(url)
                .await
                .map(Self::ChannelBound);
        }
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .connect(url)
            .await
            .map_err(|_| {
                StoreError::Backend(
                    "PostgreSQL connection failed; check the URL, credentials, TLS and network"
                        .into(),
                )
            })?;
        Ok(Self::Sqlx(pool))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sql::{Backend, stmt};
    use crate::{OpenOptions, open};

    async fn managed_database(variable: &str) {
        let url =
            std::env::var(variable).expect("set the variable to a dedicated test database URL");
        let store = open(&url, OpenOptions::default())
            .await
            .expect("open managed database");
        let project = format!(
            "kg-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        store
            .create_project(&project, None, &kg_core::Schema::default())
            .await
            .unwrap();
        store
            .put_document(&project, "test", "persist", "text/plain", "persisted")
            .await
            .unwrap();
        drop(store);

        let store = open(&url, OpenOptions::default())
            .await
            .expect("reopen managed database");
        assert_eq!(
            store
                .get_document(&project, "test", "persist")
                .await
                .unwrap()
                .unwrap()
                .body,
            "persisted"
        );

        let backend = PgBackend::connect(&url).await.unwrap();
        let result = backend
            .atomic(
                stmt(
                    "UPDATE projects SET revision = revision + 1 WHERE name = ?",
                    vec![project.clone().into()],
                ),
                vec![stmt(
                    "INSERT INTO kg_test_nonexistent_table VALUES (?)",
                    vec![1_i64.into()],
                )],
            )
            .await;
        assert!(result.is_err());
        assert_eq!(
            store.get_project(&project).await.unwrap().unwrap().revision,
            0
        );
        backend
            .execute(stmt(
                "DELETE FROM projects WHERE name = ?",
                vec![project.into()],
            ))
            .await
            .unwrap();
    }

    #[tokio::test]
    #[ignore = "requires a dedicated Neon database"]
    async fn neon() {
        managed_database("KG_TEST_NEON_DATABASE_URL").await;
    }

    #[tokio::test]
    #[ignore = "requires a dedicated Supabase database"]
    async fn supabase() {
        managed_database("KG_TEST_SUPABASE_DATABASE_URL").await;
    }

    #[tokio::test]
    async fn invalid_connection_does_not_reveal_url() {
        let url = "postgres://user:secret-password@localhost/db?sslmode=invalid-secret";
        let error = match PgBackend::connect(url).await {
            Ok(_) => panic!("invalid URL unexpectedly connected"),
            Err(error) => error.to_string(),
        };
        assert!(!error.contains("secret-password"));
        assert!(!error.contains("invalid-secret"));
        assert!(error.contains("PostgreSQL connection failed"));
    }

    #[tokio::test]
    async fn required_channel_binding_rejects_plaintext_before_connecting() {
        let url =
            "postgres://user:secret-password@localhost/db?sslmode=disable&%63hannel_binding=require";
        let Err(error) = PgBackend::connect(url).await else {
            panic!("plaintext was accepted with mandatory channel binding");
        };
        assert!(error.to_string().contains("channel_binding=require"));
        assert!(!error.to_string().contains("secret-password"));
    }
}

/// `?` → `$1, $2, …` (our statements never contain `?` inside literals).
pub(crate) fn numbered(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len() + 8);
    let mut n = 0;
    for c in sql.chars() {
        if c == '?' {
            n += 1;
            out.push('$');
            out.push_str(&n.to_string());
        } else {
            out.push(c);
        }
    }
    out
}

fn bind<'q>(
    mut q: Query<'q, Postgres, PgArguments>,
    params: Vec<Val>,
) -> Query<'q, Postgres, PgArguments> {
    for p in params {
        q = match p {
            Val::Null => q.bind(Option::<String>::None),
            Val::Int(i) => q.bind(i),
            Val::Text(s) => q.bind(s),
            Val::Json(s) => {
                let v: serde_json::Value =
                    serde_json::from_str(&s).unwrap_or(serde_json::Value::String(s));
                q.bind(sqlx::types::Json(v))
            }
        };
    }
    q
}

fn decode(row: &PgRow) -> Result<Row> {
    let mut out = Vec::with_capacity(row.columns().len());
    for (i, col) in row.columns().iter().enumerate() {
        let v = match col.type_info().name() {
            "INT2" | "INT4" | "INT8" => {
                let v: Option<i64> = match col.type_info().name() {
                    "INT8" => row.try_get(i).map_err(err)?,
                    "INT4" => row
                        .try_get::<Option<i32>, _>(i)
                        .map_err(err)?
                        .map(i64::from),
                    _ => row
                        .try_get::<Option<i16>, _>(i)
                        .map_err(err)?
                        .map(i64::from),
                };
                v.map_or(Val::Null, Val::Int)
            }
            "JSON" | "JSONB" => {
                let v: Option<sqlx::types::Json<serde_json::Value>> =
                    row.try_get(i).map_err(err)?;
                v.map_or(Val::Null, |j| Val::Json(j.0.to_string()))
            }
            _ => row
                .try_get::<Option<String>, _>(i)
                .map_err(err)?
                .map_or(Val::Null, Val::Text),
        };
        out.push(v);
    }
    Ok(out)
}

#[async_trait]
impl Backend for PgBackend {
    fn name(&self) -> &'static str {
        "postgres"
    }

    fn dialect(&self) -> Dialect {
        Dialect::Postgres
    }

    async fn execute_script(&self, sql: &str) -> Result<()> {
        let pool = match self {
            Self::Sqlx(pool) => pool,
            Self::ChannelBound(backend) => return backend.execute_script(sql).await,
        };
        sqlx::raw_sql(sql).execute(pool).await.map_err(err)?;
        Ok(())
    }

    async fn query(&self, s: Stmt) -> Result<Vec<Row>> {
        let pool = match self {
            Self::Sqlx(pool) => pool,
            Self::ChannelBound(backend) => return backend.query(s).await,
        };
        let start = std::time::Instant::now();
        let mut conn = pool.acquire().await.map_err(err)?;
        let acquired = std::time::Instant::now();
        let sql = numbered(s.sql);
        let rows = bind(sqlx::query(&sql), s.params)
            .fetch_all(&mut *conn)
            .await
            .map_err(err)?;
        let fetched = std::time::Instant::now();
        let result = rows.iter().map(decode).collect();
        tracing::debug!(pool_ms = acquired.duration_since(start).as_millis() as u64,
            sql_ms = fetched.duration_since(acquired).as_millis() as u64,
            decode_ms = fetched.elapsed().as_millis() as u64, rows = rows.len(),
            "postgres read");
        result
    }

    async fn execute(&self, s: Stmt) -> Result<u64> {
        let pool = match self {
            Self::Sqlx(pool) => pool,
            Self::ChannelBound(backend) => return backend.execute(s).await,
        };
        let sql = numbered(s.sql);
        Ok(bind(sqlx::query(&sql), s.params)
            .execute(pool)
            .await
            .map_err(err)?
            .rows_affected())
    }

    async fn atomic(&self, guard: Stmt, stmts: Vec<Stmt>) -> Result<bool> {
        let pool = match self {
            Self::Sqlx(pool) => pool,
            Self::ChannelBound(backend) => return backend.atomic(guard, stmts).await,
        };
        let mut tx = pool.begin().await.map_err(err)?;
        let sql = numbered(guard.sql);
        let n = bind(sqlx::query(&sql), guard.params)
            .execute(&mut *tx)
            .await
            .map_err(err)?
            .rows_affected();
        if n != 1 {
            tx.rollback().await.map_err(err)?;
            return Ok(false);
        }
        for s in stmts {
            let sql = numbered(s.sql);
            bind(sqlx::query(&sql), s.params)
                .execute(&mut *tx)
                .await
                .map_err(err)?;
        }
        tx.commit().await.map_err(err)?;
        Ok(true)
    }
}
