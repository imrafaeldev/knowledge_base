//! HTTP API consumed by the PWA and the desktop app. Read-only: agents write through MCP.
//!
//! | Route                                          | Returns                         |
//! |------------------------------------------------|---------------------------------|
//! | `GET /api/health`                              | backend name                    |
//! | `GET /api/projects`                            | projects                        |
//! | `GET /api/projects/{p}`                        | stats                           |
//! | `GET /api/projects/{p}/schema`                 | schema                          |
//! | `GET /api/projects/{p}/graph`                  | whole graph                     |
//! | `GET /api/projects/{p}/graph/page?offset=`     | graph seed and batches of 60    |
//! | `GET /api/projects/{p}/nodes/{id}`             | node                            |
//! | `GET /api/projects/{p}/nodes/{id}/neighbors`   | neighbourhood (`?depth=`)       |
//! | `GET /api/projects/{p}/search?q=`              | hits (`limit`, `types`, `tags`) |
//! | `GET /api/projects/{p}/pending`                | expired and suspect items       |
//! | `GET /api/projects/{p}/journal`                | writes, newest first (`limit`, `since`, `until`) |
//! | `GET /api/projects/{p}/documents`              | document list (`?kind=`)        |
//! | `GET /api/projects/{p}/document?kind=&id=`     | one document                    |
//!
//! Browser-facing safety (CORS limited to local origins, `Host` check against DNS rebinding,
//! `KG_ALLOWED_HOSTS` for tunnels) is described in [`Policy`].

use std::net::SocketAddr;
use std::path::PathBuf;

use axum::middleware::{Next, from_fn};
use axum::extract::Request;
use axum::response::Response;
use axum::{Extension, Router};
use kg_engine::Kg;
use tower_http::services::{ServeDir, ServeFile};
use tracing::Instrument;

pub mod config_panel;
mod auth;
mod read_cache;
mod legacy_view;
mod routes;
mod security;

pub use security::Policy;

pub use routes::ApiError;

async fn trace_response(request: Request, next: Next) -> Response {
    let start = std::time::Instant::now();
    let method = request.method().clone();
    let path = request.uri().path().to_string();
    let span = tracing::debug_span!("http_request", %method, %path);
    let response = next.run(request).instrument(span).await;
    tracing::debug!(%method, %path, status = response.status().as_u16(),
        response_ms = start.elapsed().as_millis() as u64, "http response built");
    response
}

/// `canvas/indice.json` and `canvas/textos.json` of the legacy format, rebuilt from the current
/// canvases of `project`: what the search corpus reads.
pub async fn canvas_indexes(
    kg: &Kg,
    project: &str,
) -> Result<(Vec<serde_json::Value>, Vec<serde_json::Value>), kg_core::KgError> {
    let graph = routes::projected_graph(kg, project).await.map_err(|e| e.0)?;
    let docs: Vec<serde_json::Value> = kg.canvases(project).await?.into_iter().map(|(_, doc)| doc).collect();
    Ok(legacy_view::canvas_indexes(&docs, &graph))
}

/// The API router, optionally serving a built PWA (`apps/web/dist`) as fallback (SPA routing).
///
/// Loopback only: see [`security`] and [`router_with`] to allow other `Host` names.
pub fn router(kg: Kg, static_dir: Option<PathBuf>, snapshot_dir: Option<PathBuf>) -> Router {
    router_with(kg, static_dir, snapshot_dir, Policy::default())
}

/// [`router`] with the extra `Host` names the server answers to (a tunnel's, for instance).
/// Every route sits behind the `Host` check; cross-origin reads are limited to local origins
/// and `GET`/`HEAD` (decision D6).
pub fn router_with(
    kg: Kg,
    static_dir: Option<PathBuf>,
    snapshot_dir: Option<PathBuf>,
    policy: Policy,
) -> Router {
    router_with_source_access(
        kg,
        static_dir,
        snapshot_dir,
        policy,
        std::env::var("KG_FONTES_REMOTAS").as_deref() == Ok("1"),
        auth::Config::from_env(),
    )
}

fn router_with_source_access(
    kg: Kg,
    static_dir: Option<PathBuf>,
    snapshot_dir: Option<PathBuf>,
    policy: Policy,
    source_access: bool,
    auth: Option<auth::Config>,
) -> Router {
    let cache = read_cache::ReadCache::new(kg.clone());
    let app = routes::api::router()
        .layer(axum::middleware::from_fn_with_state(cache, read_cache::serve))
        .layer(tower_http::compression::CompressionLayer::new());
    let app = match snapshot_dir {
        Some(dir) => app.merge(routes::live::router()).layer(Extension(dir)),
        None => app,
    }
    .with_state(kg);
    let app = match static_dir.filter(|d| d.join("index.html").is_file()) {
        Some(dir) => app
            .fallback_service(ServeDir::new(&dir).fallback(ServeFile::new(dir.join("index.html")))),
        None => app,
    };
    app.layer(Extension(source_access))
        .layer(from_fn(trace_response))
        .layer(security::cors())
        .layer(from_fn(move |request, next| auth::guard(auth.clone(), request, next)))
        .layer(from_fn(move |request, next| {
            security::check_host(policy.clone(), request, next)
        }))
}

/// Binds and serves until the process ends; returns the bound address through `on_bound`.
pub async fn serve(
    kg: Kg,
    addr: SocketAddr,
    static_dir: Option<PathBuf>,
    snapshot_dir: Option<PathBuf>,
    on_bound: impl FnOnce(SocketAddr),
) -> std::io::Result<()> {
    dotenvy::dotenv().ok();
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let bound = listener.local_addr()?;
    tracing::info!(%bound, "kg http server listening");
    on_bound(bound);
    axum::serve(
        listener,
        router_with_source_access(
            kg,
            static_dir,
            snapshot_dir,
            Policy::from_env(),
            routes::data::source_access_allowed(bound),
            auth::Config::from_env(),
        ),
    )
    .await
}
