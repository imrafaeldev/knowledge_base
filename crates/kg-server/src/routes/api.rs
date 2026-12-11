//! `/api/...`: the JSON API consumed by the PWA and the desktop app.

use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use kg_core::KgError;
use kg_engine::{Kg, SearchMode, SearchOptions, store_error};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{ApiResult, period_bound};

/// Every `/api` route; the state is the engine.
pub fn router() -> Router<Kg> {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/projects", get(projects))
        .route("/api/projects/{p}", get(stats))
        .route("/api/projects/{p}/schema", get(schema))
        .route("/api/projects/{p}/graph", get(graph))
        .route("/api/projects/{p}/nodes/{id}", get(node))
        .route("/api/projects/{p}/nodes/{id}/neighbors", get(neighbors))
        .route("/api/projects/{p}/search", get(search))
        .route("/api/projects/{p}/pending", get(pending))
        .route("/api/projects/{p}/journal", get(journal))
        .route("/api/projects/{p}/documents", get(documents))
        .route("/api/projects/{p}/document", get(document))
        .merge(super::data::router())
}

#[derive(Deserialize)]
struct SearchQuery {
    q: String,
    limit: Option<usize>,
    /// comma-separated
    types: Option<String>,
    tags: Option<String>,
    domains: Option<String>,
    #[serde(default)]
    obsolete: bool,
    mode: Option<SearchMode>,
    /// comma-separated: `node`, `canvas`
    natures: Option<String>,
    repos: Option<String>,
    /// comma-separated effective statuses
    statuses: Option<String>,
    authors: Option<String>,
    task: Option<String>,
}

fn csv(v: Option<String>) -> Vec<String> {
    v.map(|s| {
        s.split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    })
    .unwrap_or_default()
}

#[derive(Deserialize)]
struct Depth {
    depth: Option<u32>,
}

#[derive(Deserialize)]
struct DocQuery {
    kind: Option<String>,
    id: Option<String>,
}

async fn health(State(kg): State<Kg>) -> Json<serde_json::Value> {
    Json(
        json!({ "ok": true, "backend": kg.store().backend(), "version": env!("CARGO_PKG_VERSION") }),
    )
}

async fn projects(State(kg): State<Kg>) -> ApiResult<Vec<Value>> {
    Ok(Json(super::data::project_summaries(&kg).await?))
}

async fn stats(State(kg): State<Kg>, Path(p): Path<String>) -> ApiResult<kg_engine::Stats> {
    Ok(Json(kg.stats(&p).await?))
}

async fn schema(State(kg): State<Kg>, Path(p): Path<String>) -> ApiResult<kg_core::Schema> {
    Ok(Json(kg.schema(&p).await?))
}

async fn graph(State(kg): State<Kg>, Path(p): Path<String>) -> ApiResult<serde_json::Value> {
    let (g, revision) = kg.graph(&p).await?;
    Ok(Json(
        json!({ "revision": revision, "nodes": g.nodes, "edges": g.edges, "tasks": g.tasks }),
    ))
}

async fn node(
    State(kg): State<Kg>,
    Path((p, id)): Path<(String, String)>,
) -> ApiResult<kg_core::Node> {
    Ok(Json(kg.node(&p, &id).await?))
}

async fn neighbors(
    State(kg): State<Kg>,
    Path((p, id)): Path<(String, String)>,
    Query(d): Query<Depth>,
) -> ApiResult<kg_engine::Neighborhood> {
    Ok(Json(
        kg.neighbors(&p, &id, d.depth.unwrap_or(1).min(3)).await?,
    ))
}

async fn search(
    State(kg): State<Kg>,
    Path(p): Path<String>,
    Query(q): Query<SearchQuery>,
) -> ApiResult<Value> {
    let mode = q.mode.unwrap_or_default();
    let o = SearchOptions {
        limit: q.limit.unwrap_or(20).min(200),
        types: csv(q.types),
        tags: csv(q.tags),
        domains: csv(q.domains),
        include_obsolete: q.obsolete,
        mode,
        natures: csv(q.natures)
            .iter()
            .map(|n| {
                n.parse()
                    .map_err(|e: String| KgError::invalid(e).at("natures"))
            })
            .collect::<Result<_, _>>()?,
        repos: csv(q.repos),
        statuses: csv(q.statuses),
        authors: csv(q.authors),
        task: q.task,
        ..Default::default()
    };
    let report = kg.search_report(&p, &q.q, &o).await?;
    Ok(Json(if mode == SearchMode::Lexical {
        json!(report.results)
    } else {
        json!(report)
    }))
}

async fn pending(
    State(kg): State<Kg>,
    Path(p): Path<String>,
) -> ApiResult<Vec<kg_engine::PendingItem>> {
    Ok(Json(kg.pending(&p).await?))
}

#[derive(Deserialize)]
struct JournalQuery {
    limit: Option<u32>,
    /// start of the window: RFC 3339, `YYYY-MM-DD` or a relative duration (`24h`, `7d`, `2w`)
    since: Option<String>,
    /// end of the window (exclusive), same formats as `since`
    until: Option<String>,
}

/// Newest first. Without `since`/`until` it returns the latest `limit` writes.
async fn journal(
    State(kg): State<Kg>,
    Path(p): Path<String>,
    Query(q): Query<JournalQuery>,
) -> ApiResult<Vec<kg_core::JournalEntry>> {
    let limit = q.limit.unwrap_or(50).min(5000) as usize;
    if q.since.is_none() && q.until.is_none() {
        return Ok(Json(kg.journal(&p, limit as u32).await?));
    }
    let now = kg_core::time::now();
    let since = period_bound(q.since.as_deref(), false, now).map_err(|e| e.at("since"))?;
    let until = period_bound(q.until.as_deref(), true, now).map_err(|e| e.at("until"))?;
    kg.project(&p).await?;
    let mut entries = kg
        .store()
        .journal_range(&p, since, until)
        .await
        .map_err(store_error)?;
    entries.reverse();
    entries.truncate(limit);
    Ok(Json(entries))
}

async fn documents(
    State(kg): State<Kg>,
    Path(p): Path<String>,
    Query(q): Query<DocQuery>,
) -> ApiResult<Vec<kg_store::DocumentMeta>> {
    kg.project(&p).await?;
    Ok(Json(
        kg.store()
            .list_documents(&p, q.kind.as_deref())
            .await
            .map_err(store_error)?,
    ))
}

async fn document(
    State(kg): State<Kg>,
    Path(p): Path<String>,
    Query(q): Query<DocQuery>,
) -> ApiResult<kg_store::Document> {
    let (Some(kind), Some(id)) = (q.kind, q.id) else {
        return Err(KgError::invalid("kind and id are required").into());
    };
    let doc = kg
        .store()
        .get_document(&p, &kind, &id)
        .await
        .map_err(store_error)?;
    Ok(Json(doc.ok_or_else(|| {
        KgError::not_found(format!("document not found: {kind}/{id}"))
    })?))
}
