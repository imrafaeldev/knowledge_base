//! `diario.json`: the journal in the legacy viewer's shape, filtered and summarised from the
//! database (live only).

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use kg_engine::store_error;
use serde_json::json;

use super::live::Asset;
use super::{ApiError, no_store_json, period_bound, projected_graph};
use crate::legacy_view;

fn journal_error(code: &str, message: String, path: &str, hint: &str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({"codigo":code, "mensagem":message, "caminho":path, "dica":hint})),
    )
        .into_response()
}

pub(crate) async fn handle(req: &Asset<'_>) -> Option<Response> {
    (req.live && req.path == "diario.json").then_some(())?;
    Some(journal(req).await)
}

async fn journal(req: &Asset<'_>) -> Response {
    let (kg, project) = (req.kg, req.project);
    let mut params = std::collections::HashMap::<String, Vec<String>>::new();
    for (key, value) in form_urlencoded::parse(req.query.as_bytes()) {
        if !value.is_empty() {
            params
                .entry(key.into_owned())
                .or_default()
                .push(value.into_owned());
        }
    }
    let first = |key: &str| params.get(key).and_then(|v| v.first()).map(String::as_str);
    let list = |key: &str| {
        params
            .get(key)
            .into_iter()
            .flatten()
            .flat_map(|v| v.split(','))
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    let now = kg_core::time::now();
    let since = match period_bound(first("desde"), false, now) {
        Ok(v) => v,
        Err(_) => {
            return journal_error(
                "DIARIO_PERIODO_INVALIDO",
                format!(
                    "período inválido em 'desde': '{}'",
                    first("desde").unwrap_or("").trim()
                ),
                "desde",
                "Use uma duração (24h, 7d, 2w) ou uma data ISO (2026-11-20 ou 2026-11-20T09:00:00Z)",
            );
        }
    };
    let until = match period_bound(first("ate"), true, now) {
        Ok(v) => v,
        Err(_) => {
            return journal_error(
                "DIARIO_PERIODO_INVALIDO",
                format!(
                    "período inválido em 'ate': '{}'",
                    first("ate").unwrap_or("").trim()
                ),
                "ate",
                "Use uma duração (24h, 7d, 2w) ou uma data ISO (2026-11-20 ou 2026-11-20T09:00:00Z)",
            );
        }
    };
    if since.zip(until).is_some_and(|(a, b)| a >= b) {
        return journal_error(
            "DIARIO_PERIODO_INVALIDO",
            "'desde' deve ser anterior a 'ate'".into(),
            "desde",
            "Troque os limites do período",
        );
    }
    let filters = legacy_view::JournalFilters {
        domains: list("dominio"),
        tasks: list("tarefa"),
        authors: list("por"),
        natures: list("natureza"),
        operations: list("operacao"),
    };
    for (field, values, allowed) in [
        (
            "natureza",
            &filters.natures,
            &["no", "aresta", "canvas"][..],
        ),
        (
            "operacao",
            &filters.operations,
            &[
                "criar",
                "atualizar",
                "ligar",
                "revalidar",
                "obsoletar",
                "remover",
                "manutencao",
            ][..],
        ),
    ] {
        if let Some(invalid) = values.iter().find(|v| !allowed.contains(&v.as_str())) {
            return journal_error(
                "DIARIO_FILTRO_INVALIDO",
                format!("{field} desconhecida: '{invalid}'"),
                field,
                &format!("Use: {}", allowed.join(", ")),
            );
        }
    }
    let graph = match projected_graph(kg, project).await {
        Ok(graph) => graph,
        Err(e) => return e.into_response(),
    };
    let entries = match kg.store().journal_range(project, since, until).await {
        Ok(entries) => entries,
        Err(e) => return ApiError(store_error(e)).into_response(),
    };
    let ids = match kg.store().get_document(project, "legacy", "id-map").await {
        Ok(Some(doc)) => match serde_json::from_str(&doc.body) {
            Ok(ids) => Some(ids),
            Err(_) => {
                return (StatusCode::INTERNAL_SERVER_ERROR, "invalid id map").into_response();
            }
        },
        Ok(None) => None,
        Err(e) => return ApiError(store_error(e)).into_response(),
    };
    let metas = match kg
        .store()
        .list_documents(project, Some("legacy/canvas"))
        .await
    {
        Ok(docs) => docs,
        Err(e) => return ApiError(store_error(e)).into_response(),
    };
    let mut canvases = std::collections::HashMap::new();
    for meta in metas {
        let Some(name) = meta
            .id
            .strip_prefix("canvas/")
            .and_then(|s| s.strip_suffix(".json"))
            .filter(|s| !s.contains('/'))
        else {
            continue;
        };
        match kg
            .store()
            .get_document(project, "legacy/canvas", &meta.id)
            .await
        {
            Ok(Some(doc)) => match serde_json::from_str(&doc.body) {
                Ok(doc) => {
                    canvases.insert(name.to_string(), doc);
                }
                Err(_) => {
                    return (StatusCode::INTERNAL_SERVER_ERROR, "invalid canvas document")
                        .into_response();
                }
            },
            Ok(None) => continue,
            Err(e) => return ApiError(store_error(e)).into_response(),
        }
    }
    let mut body = legacy_view::journal(&entries, &graph, ids, &canvases, &filters);
    body["periodo"] =
        json!({"desde":since.map(kg_core::time::format), "ate":until.map(kg_core::time::format)});
    no_store_json(body)
}
