use std::time::Duration;

use async_trait::async_trait;
use deadpool_postgres::{Manager, Pool, PoolError, Runtime};
use openssl::ssl::{SslConnector, SslMethod, SslVerifyMode};
use postgres_openssl::MakeTlsConnector;
use tokio_postgres::config::ChannelBinding;
use tokio_postgres::error::SqlState;
use tokio_postgres::types::{ToSql, Type};
use tokio_postgres::{Config, GenericClient};
use url::Url;

use super::numbered;
use crate::sql::{Backend, Dialect, Row, Stmt, Val};
use crate::{Result, StoreError};

pub struct ChannelBoundBackend(Pool);

impl ChannelBoundBackend {
    pub async fn connect(url: &str) -> Result<Self> {
        let (config, tls) = connection_options(url)?;
        let manager = Manager::new(config, tls);
        let pool = Pool::builder(manager)
            .runtime(Runtime::Tokio1)
            .max_size(8)
            .create_timeout(Some(Duration::from_secs(20)))
            .build()
            .map_err(|_| StoreError::Connection("Não foi possível iniciar o pool PostgreSQL."))?;
        drop(pool.get().await.map_err(connection_error)?);
        Ok(Self(pool))
    }
}

fn connection_options(address: &str) -> Result<(Config, MakeTlsConnector)> {
    let invalid_url =
        StoreError::Connection("Confira o formato e os parâmetros da URL PostgreSQL.");
    let mut url = Url::parse(address).map_err(|_| invalid_url)?;
    let mut ssl_mode = None;
    let mut root_cert = None;
    let mut options = Vec::new();
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "sslmode" | "ssl-mode" => {
                if ssl_mode.replace(value.into_owned()).is_some() {
                    return Err(StoreError::Connection(
                        "Informe apenas um sslmode na URL PostgreSQL.",
                    ));
                }
            }
            "sslrootcert" | "ssl-root-cert" | "ssl-ca" => {
                if root_cert.replace(value.into_owned()).is_some() {
                    return Err(StoreError::Connection(
                        "Informe apenas um sslrootcert na URL PostgreSQL.",
                    ));
                }
            }
            "channel_binding" if value == "require" => {}
            "channel_binding" => {
                return Err(StoreError::Connection(
                    "A URL PostgreSQL tem valores conflitantes para channel_binding.",
                ));
            }
            _ => options.push((key.into_owned(), value.into_owned())),
        }
    }
    let mode = ssl_mode.as_deref().unwrap_or("require");
    if !matches!(mode, "require" | "verify-ca" | "verify-full") {
        return Err(StoreError::Connection(
            "channel_binding=require precisa de TLS obrigatório. Use sslmode=require, verify-ca ou verify-full.",
        ));
    }
    url.query_pairs_mut()
        .clear()
        .extend_pairs(options)
        .append_pair("sslmode", "require");
    let mut config: Config = url.as_str().parse().map_err(|_| {
        StoreError::Connection("Confira o formato e os parâmetros da URL PostgreSQL.")
    })?;
    config.channel_binding(ChannelBinding::Require);

    let mut tls = SslConnector::builder(SslMethod::tls_client())
        .map_err(|_| StoreError::Connection("Não foi possível iniciar o TLS do PostgreSQL."))?;
    match root_cert.as_deref() {
        Some("system") if mode != "verify-full" => {
            return Err(StoreError::Connection(
                "sslrootcert=system exige sslmode=verify-full.",
            ));
        }
        Some(path) if path != "system" => tls.set_ca_file(path).map_err(|_| {
            StoreError::Connection(
                "Não foi possível carregar o certificado indicado em sslrootcert.",
            )
        })?,
        _ => {}
    }
    if mode == "require" && root_cert.is_none() {
        tls.set_verify(SslVerifyMode::NONE);
    }
    let mut connector = MakeTlsConnector::new(tls.build());
    let verify_hostname = mode == "verify-full";
    connector.set_callback(move |connection, _| {
        connection.set_verify_hostname(verify_hostname);
        Ok(())
    });
    Ok((config, connector))
}

fn connection_error(error: PoolError) -> StoreError {
    if let PoolError::Backend(error) = &error
        && error.code() == Some(&SqlState::INVALID_PASSWORD)
    {
        return StoreError::Connection(
            "O PostgreSQL recusou a senha. Confira a URL no painel do provedor.",
        );
    }
    StoreError::Connection(
        "Falha ao conectar ao PostgreSQL com channel binding. Confira a URL, o certificado TLS e a rede.",
    )
}

fn operation_error(error: tokio_postgres::Error) -> StoreError {
    let message = match error.code() {
        Some(code) => format!("PostgreSQL operation failed (SQLSTATE {})", code.code()),
        None => "PostgreSQL operation failed".into(),
    };
    StoreError::Backend(message)
}

async fn execute(client: &impl GenericClient, statement: Stmt) -> Result<u64> {
    let sql = numbered(statement.sql);
    let values = bind(statement.params);
    let params: Vec<&(dyn ToSql + Sync)> = values.iter().map(|value| &**value as _).collect();
    client.execute(&sql, &params).await.map_err(operation_error)
}

fn bind(params: Vec<Val>) -> Vec<Box<dyn ToSql + Sync + Send>> {
    params
        .into_iter()
        .map(|value| -> Box<dyn ToSql + Sync + Send> {
            match value {
                Val::Null => Box::new(None::<String>),
                Val::Int(value) => Box::new(value),
                Val::Text(value) => Box::new(value),
                Val::Json(value) => Box::new(
                    serde_json::from_str::<serde_json::Value>(&value)
                        .unwrap_or(serde_json::Value::String(value)),
                ),
            }
        })
        .collect()
}

fn decode(row: &tokio_postgres::Row) -> Result<Row> {
    row.columns()
        .iter()
        .enumerate()
        .map(|(index, column)| {
            Ok(match *column.type_() {
                Type::INT2 => row
                    .try_get::<_, Option<i16>>(index)
                    .map_err(operation_error)?
                    .map_or(Val::Null, |value| Val::Int(value.into())),
                Type::INT4 => row
                    .try_get::<_, Option<i32>>(index)
                    .map_err(operation_error)?
                    .map_or(Val::Null, |value| Val::Int(value.into())),
                Type::INT8 => row
                    .try_get::<_, Option<i64>>(index)
                    .map_err(operation_error)?
                    .map_or(Val::Null, Val::Int),
                Type::JSON | Type::JSONB => row
                    .try_get::<_, Option<serde_json::Value>>(index)
                    .map_err(operation_error)?
                    .map_or(Val::Null, |value| Val::Json(value.to_string())),
                _ => row
                    .try_get::<_, Option<String>>(index)
                    .map_err(operation_error)?
                    .map_or(Val::Null, Val::Text),
            })
        })
        .collect()
}

#[async_trait]
impl Backend for ChannelBoundBackend {
    fn name(&self) -> &'static str {
        "postgres"
    }

    fn dialect(&self) -> Dialect {
        Dialect::Postgres
    }

    async fn execute_script(&self, sql: &str) -> Result<()> {
        let client = self.0.get().await.map_err(connection_error)?;
        client.batch_execute(sql).await.map_err(operation_error)
    }

    async fn query(&self, statement: Stmt) -> Result<Vec<Row>> {
        let start = std::time::Instant::now();
        let client = self.0.get().await.map_err(connection_error)?;
        let acquired = std::time::Instant::now();
        let sql = numbered(statement.sql);
        let values = bind(statement.params);
        let params: Vec<&(dyn ToSql + Sync)> = values.iter().map(|value| &**value as _).collect();
        let rows = client.query(&sql, &params).await.map_err(operation_error)?;
        let fetched = std::time::Instant::now();
        let result = rows.iter().map(decode).collect();
        tracing::debug!(pool_ms = acquired.duration_since(start).as_millis() as u64,
            sql_ms = fetched.duration_since(acquired).as_millis() as u64,
            decode_ms = fetched.elapsed().as_millis() as u64, rows = rows.len(),
            "postgres read");
        result
    }

    async fn execute(&self, statement: Stmt) -> Result<u64> {
        let client = self.0.get().await.map_err(connection_error)?;
        execute(&**client, statement).await
    }

    async fn atomic(&self, guard: Stmt, stmts: Vec<Stmt>) -> Result<bool> {
        let mut client = self.0.get().await.map_err(connection_error)?;
        let tx = client.transaction().await.map_err(operation_error)?;
        if execute(&*tx, guard).await? != 1 {
            tx.rollback().await.map_err(operation_error)?;
            return Ok(false);
        }
        for stmt in stmts {
            execute(&*tx, stmt).await?;
        }
        tx.commit().await.map_err(operation_error)?;
        Ok(true)
    }
}
