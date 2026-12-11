//! PostgreSQL backend (sqlx). `?` placeholders are rewritten to `$n`; JSON is bound as JSONB.

use async_trait::async_trait;
use sqlx::postgres::{PgArguments, PgPool, PgPoolOptions, PgRow};
use sqlx::query::Query;
use sqlx::{Column, Postgres, Row as _, TypeInfo};

use crate::sql::{Backend, Dialect, Row, Stmt, Val};
use crate::{Result, StoreError};

pub struct PgBackend {
    pool: PgPool,
}

fn err(e: sqlx::Error) -> StoreError {
    StoreError::Backend(e.to_string())
}

impl PgBackend {
    pub async fn connect(url: &str) -> Result<Self> {
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .connect(url)
            .await
            .map_err(err)?;
        Ok(Self { pool })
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
        sqlx::raw_sql(sql).execute(&self.pool).await.map_err(err)?;
        Ok(())
    }

    async fn query(&self, s: Stmt) -> Result<Vec<Row>> {
        let sql = numbered(s.sql);
        let rows = bind(sqlx::query(&sql), s.params)
            .fetch_all(&self.pool)
            .await
            .map_err(err)?;
        rows.iter().map(decode).collect()
    }

    async fn execute(&self, s: Stmt) -> Result<u64> {
        let sql = numbered(s.sql);
        Ok(bind(sqlx::query(&sql), s.params)
            .execute(&self.pool)
            .await
            .map_err(err)?
            .rows_affected())
    }

    async fn atomic(&self, guard: Stmt, stmts: Vec<Stmt>) -> Result<bool> {
        let mut tx = self.pool.begin().await.map_err(err)?;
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

#[cfg(test)]
mod tests {
    #[test]
    fn placeholders() {
        assert_eq!(super::numbered("a = ? AND b = ?"), "a = $1 AND b = $2");
    }
}
