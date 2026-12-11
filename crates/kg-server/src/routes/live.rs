//! `/live/{project}/{*asset}` (current database) and `/snapshot/{project}/{*asset}` (imported
//! documents): the original viewer's data. One wildcard route, one handler per asset area.

use std::path::{Path as FsPath, PathBuf};

use axum::Extension;
use axum::Router;
use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::Request;
use axum::response::Response;
use axum::routing::get;
use kg_engine::Kg;

/// What a handler needs to answer one asset request.
pub(crate) struct Asset<'a> {
    pub kg: &'a Kg,
    pub project: &'a str,
    /// Path inside the project: `graph.json`, `canvas/<id>.json`, ...
    pub path: &'a str,
    /// Raw query string (empty when absent).
    pub query: &'a str,
    /// `/live/` (current database) as opposed to `/snapshot/` (imported documents).
    pub live: bool,
    /// Directory with the original viewer's static files.
    pub viewer: &'a FsPath,
    /// The full request path, still percent-encoded.
    pub uri_path: &'a str,
    /// Whether source previews are safe for the configured listening socket.
    pub source_access_allowed: bool,
}

/// The areas, in order; each `handle` answers `None` for assets that are not its own.
/// A new asset area is a module under `routes/` plus one name here.
macro_rules! areas {
    ($($area:ident),* $(,)?) => {
        async fn dispatch(asset: &Asset<'_>) -> Response {
            $(
                if let Some(response) = super::$area::handle(asset).await {
                    return response;
                }
            )*
            super::viewer::serve(asset).await
        }
    };
}

areas! {
    canvas,
    data,
    graph,
    journal,
}

async fn handle(
    State(kg): State<Kg>,
    Extension(viewer): Extension<PathBuf>,
    Extension(source_access_allowed): Extension<bool>,
    Path((project, path)): Path<(String, String)>,
    request: Request<Body>,
) -> Response {
    dispatch(&Asset {
        kg: &kg,
        project: &project,
        path: &path,
        query: request.uri().query().unwrap_or(""),
        live: request.uri().path().starts_with("/live/"),
        viewer: &viewer,
        uri_path: request.uri().path(),
        source_access_allowed,
    })
    .await
}

/// The viewer data routes; the caller adds `Extension(<viewer dir>)`.
pub fn router() -> Router<Kg> {
    Router::new()
        .route("/snapshot/{p}/{*asset}", get(handle))
        .route("/live/{p}/{*asset}", get(handle))
}
