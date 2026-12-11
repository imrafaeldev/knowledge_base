//! The original viewer's own files: `index.html` (with the data-source notice) and the static
//! assets next to it.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::response::{IntoResponse, Response};
use tower::ServiceExt;
use tower_http::services::ServeDir;

use super::live::Asset;

/// Last resort of the wildcard: everything not claimed by a data area.
pub(crate) async fn serve(req: &Asset<'_>) -> Response {
    let (live, asset, viewer) = (req.live, req.path, req.viewer);
    if asset == "index.html" {
        let notice = if live {
            "Visualização experimental: dados atuais do banco; alguns recursos ainda podem estar incompletos."
        } else {
            "Snapshot da importação; alterações posteriores não são exibidas."
        };
        return match tokio::fs::read_to_string(viewer.join("index.html")).await {
            Ok(html) => ([(axum::http::header::CACHE_CONTROL, "no-store")], axum::response::Html(html.replacen(
                "<main>",
                &format!("<div role=\"status\" style=\"padding:6px 14px;background:var(--sup-1);color:var(--texto);border-bottom:1px solid var(--borda-forte)\">{notice}</div><main>"),
                1,
            ))).into_response(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => StatusCode::NOT_FOUND.into_response(),
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        };
    }
    // ServeDir rejects traversal in the requested path.
    let Some(path) = req.uri_path.splitn(4, '/').nth(3) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(req) = Request::builder()
        .uri(format!("/{path}"))
        .body(Body::empty())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    match ServeDir::new(viewer).oneshot(req).await {
        Ok(response) => response.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
