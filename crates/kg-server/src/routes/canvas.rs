//! Canvas assets of the viewer: `canvas/<id>/{diff,revisoes,revisao/N}.json`, the live indexes
//! (`canvas/indice.json`, `canvas/textos.json`) and the stored canvas documents.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use kg_core::{KgError, canvas_diff};
use kg_engine::{Kg, store_error};
use serde_json::json;

use super::live::Asset;
use super::{ApiError, no_store_json, projected_graph};
use crate::legacy_view;

fn valid_canvas_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

async fn stored_canvas(
    kg: &Kg,
    project: &str,
    path: &str,
) -> Result<Option<serde_json::Value>, ApiError> {
    let doc = kg
        .store()
        .get_document(project, "legacy/canvas", path)
        .await
        .map_err(store_error)?;
    doc.map(|d| {
        serde_json::from_str(&d.body)
            .map_err(|_| ApiError(KgError::new("STORAGE", "invalid canvas document")))
    })
    .transpose()
}

async fn canvas_revisions(
    kg: &Kg,
    project: &str,
    id: &str,
) -> Result<Option<serde_json::Value>, ApiError> {
    let Some(doc) = stored_canvas(kg, project, &format!("canvas/{id}.json")).await? else {
        return Ok(None);
    };
    let Some(current) = doc["revisao"].as_u64().filter(|r| *r > 0 && *r <= 10000) else {
        return Err(ApiError(KgError::new("STORAGE", "invalid canvas revision")));
    };
    let prefix = format!("canvas/.revisoes/{id}/");
    let metas = kg
        .store()
        .list_documents(project, Some("legacy/canvas"))
        .await
        .map_err(store_error)?;
    let saved: std::collections::HashSet<u64> = metas
        .iter()
        .filter_map(|m| {
            m.id.strip_prefix(&prefix)?
                .strip_suffix(".json")?
                .parse()
                .ok()
        })
        .collect();
    let history = doc["historico"].as_array();
    let revisions: Vec<_> = (1..=current)
        .map(|n| {
            let h = history.and_then(|h| h.iter().find(|h| h["revisao"].as_u64() == Some(n)));
            let field = |name: &str, fallback: &str| {
                h.and_then(|v| v.get(name))
                    .filter(|v| !v.is_null() && v.as_str() != Some(""))
                    .cloned()
                    .or_else(|| (n == current).then(|| doc.get(fallback).cloned()).flatten())
                    .unwrap_or(serde_json::Value::Null)
            };
            json!({"revisao":n,"guardada":saved.contains(&n) || n == current,
            "em":field("em","atualizadoEm"),"por":field("por","atualizadoPor")})
        })
        .collect();
    Ok(Some(json!({"atual":current, "revisoes":revisions})))
}

async fn missing_canvas_revision(kg: &Kg, project: &str, id: &str, revision: u64) -> Response {
    if revision == 0 {
        return (
            StatusCode::NOT_FOUND,
            Json(
                json!({"codigo":"DSL_ESQUEMA_INVALIDO","mensagem":"revisão inválida: 0",
            "caminho":"","dica":"Use o número da revisão"}),
            ),
        )
            .into_response();
    }
    let prefix = format!("canvas/.revisoes/{id}/");
    let mut saved: Vec<u64> = match kg
        .store()
        .list_documents(project, Some("legacy/canvas"))
        .await
    {
        Ok(metas) => metas
            .iter()
            .filter_map(|m| {
                m.id.strip_prefix(&prefix)?
                    .strip_suffix(".json")?
                    .parse()
                    .ok()
            })
            .collect(),
        Err(e) => return ApiError(store_error(e)).into_response(),
    };
    saved.sort_unstable();
    let listed = if saved.is_empty() {
        "nenhuma".into()
    } else {
        saved
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let current = match stored_canvas(kg, project, &format!("canvas/{id}.json")).await {
        Ok(doc) => doc.and_then(|v| v["revisao"].as_u64()),
        Err(e) => return e.into_response(),
    };
    let hint = format!(
        "Guardadas: {listed}{}",
        current
            .map(|r| format!("; a atual é {r}"))
            .unwrap_or_default()
    );
    (
        StatusCode::NOT_FOUND,
        Json(json!({"codigo":"REVISAO_INEXISTENTE",
        "mensagem":format!("revisão {revision} de {id} não guardada"),"caminho":"","dica":hint})),
    )
        .into_response()
}

pub(crate) async fn handle(req: &Asset<'_>) -> Option<Response> {
    let (kg, project, asset) = (req.kg, req.project, req.path);
    let parts: Vec<_> = asset.split('/').collect();
    if let ["canvas", id, tail @ ..] = parts.as_slice()
        && valid_canvas_id(id)
    {
        match tail {
            ["diff.json"] => return Some(diff(req, id).await),
            ["revisoes.json"] => {
                return Some(match canvas_revisions(kg, project, id).await {
                    Ok(Some(data)) => no_store_json(data),
                    Ok(None) => StatusCode::NOT_FOUND.into_response(),
                    Err(e) => e.into_response(),
                });
            }
            ["revisao", file] if file.ends_with(".json") => {
                let number = file
                    .strip_suffix(".json")
                    .and_then(|n| n.parse::<u64>().ok());
                if let Some(n) = number {
                    if n == 0 {
                        return Some(missing_canvas_revision(kg, project, id, n).await);
                    }
                    let path = format!("canvas/.revisoes/{id}/{n}.json");
                    return Some(match stored_canvas(kg, project, &path).await {
                        Ok(Some(data)) => no_store_json(data),
                        Ok(None) => missing_canvas_revision(kg, project, id, n).await,
                        Err(e) => e.into_response(),
                    });
                }
                return Some(StatusCode::NOT_FOUND.into_response());
            }
            _ => {}
        }
    }
    if req.live && matches!(asset, "canvas/indice.json" | "canvas/textos.json") {
        return Some(indexes(req).await);
    }
    if asset.starts_with("canvas/") && asset.ends_with(".json") {
        return Some(raw_document(req).await);
    }
    None
}

/// Structural diff between two stored revisions (`?de=&para=`, default previous -> current).
async fn diff(req: &Asset<'_>, id: &str) -> Response {
    let (kg, project) = (req.kg, req.project);
    let current = match stored_canvas(kg, project, &format!("canvas/{id}.json")).await {
        Ok(Some(doc)) => doc,
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(e) => return e.into_response(),
    };
    let Some(current_revision) = current["revisao"].as_u64() else {
        return ApiError(KgError::new("STORAGE", "invalid canvas revision")).into_response();
    };
    let query: std::collections::HashMap<String, String> =
        form_urlencoded::parse(req.query.as_bytes())
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
    let revision = |key: &str, default| {
        query
            .get(key)
            .map_or(Some(default), |s| s.parse::<u64>().ok())
    };
    let (Some(from), Some(to)) = (
        revision("de", current_revision.saturating_sub(1)),
        revision("para", current_revision),
    ) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let mut docs = Vec::new();
    for n in [from, to] {
        if n == current_revision {
            docs.push(current.clone());
            continue;
        }
        match stored_canvas(kg, project, &format!("canvas/.revisoes/{id}/{n}.json")).await {
            Ok(Some(doc)) => docs.push(doc),
            Ok(None) => return missing_canvas_revision(kg, project, id, n).await,
            Err(e) => return e.into_response(),
        }
    }
    no_store_json(canvas_diff::compare(&docs[0], &docs[1]))
}

/// `canvas/indice.json` and `canvas/textos.json`, rebuilt from the current canvases.
async fn indexes(req: &Asset<'_>) -> Response {
    let (kg, project, asset) = (req.kg, req.project, req.path);
    let graph = match projected_graph(kg, project).await {
        Ok(graph) => graph,
        Err(e) => return e.into_response(),
    };
    let metas = match kg
        .store()
        .list_documents(project, Some("legacy/canvas"))
        .await
    {
        Ok(metas) => metas,
        Err(e) => return ApiError(store_error(e)).into_response(),
    };
    let mut docs = Vec::new();
    for meta in metas.into_iter().filter(|m| {
        m.id.starts_with("canvas/") && m.id.ends_with(".json") && m.id.matches('/').count() == 1
    }) {
        let doc = match kg
            .store()
            .get_document(project, "legacy/canvas", &meta.id)
            .await
        {
            Ok(Some(doc)) => doc,
            Ok(None) => continue,
            Err(e) => return ApiError(store_error(e)).into_response(),
        };
        match serde_json::from_str(&doc.body) {
            Ok(doc) => docs.push(doc),
            Err(_) => {
                return (StatusCode::INTERNAL_SERVER_ERROR, "invalid canvas document")
                    .into_response();
            }
        }
    }
    let (index, texts) = legacy_view::canvas_indexes(&docs, &graph);
    no_store_json(if asset == "canvas/indice.json" {
        json!(index)
    } else {
        json!(texts)
    })
}

/// A stored canvas document, as imported.
async fn raw_document(req: &Asset<'_>) -> Response {
    match req
        .kg
        .store()
        .get_document(req.project, "legacy/canvas", req.path)
        .await
    {
        Ok(Some(doc)) => json_document(doc.body),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => ApiError(store_error(e)).into_response(),
    }
}

pub(crate) fn json_document(body: String) -> Response {
    (
        [
            (axum::http::header::CONTENT_TYPE, "application/json"),
            (axum::http::header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response()
}
