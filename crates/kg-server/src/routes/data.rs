//! HTTP adapters for the read-only dashboards, Changes, tasks, specs and source previews.

use std::collections::HashMap;

use axum::extract::{Extension, Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use chrono::Duration;
use kg_core::{KgError, Status};
use kg_engine::Kg;
use serde_json::{Map, Value, json};

use super::live::Asset;
use super::{ApiError, ApiResult, TimedJson as Json, no_store_json};
use crate::legacy_view;

type QueryMap = HashMap<String, String>;

pub(crate) fn router() -> Router<Kg> {
    Router::new()
        .route("/api/projects/{p}/home", get(home))
        .route("/api/projects/{p}/roadmap", get(roadmap))
        .route("/api/projects/{p}/tasks", get(tasks))
        .route("/api/projects/{p}/tasks/{id}", get(task))
        .route("/api/projects/{p}/changes", get(changes))
        .route("/api/projects/{p}/changes/{id}", get(change))
        .route("/api/projects/{p}/changes/{id}/diff", get(change_diff))
        .route("/api/projects/{p}/specs", get(specs))
        .route("/api/projects/{p}/specs/{*cap}", get(spec))
        .route("/api/projects/{p}/canvas/{id}", get(canvas_markdown))
        .route("/api/projects/{p}/source", get(source))
        .route("/projetos.json", get(live_projects))
        .route("/live/projetos.json", get(live_projects))
}

pub(crate) async fn project_summaries(kg: &Kg) -> Result<Vec<Value>, KgError> {
    let mut summaries = Vec::new();
    for project in kg.projects().await? {
        let stats = kg.stats(&project.name).await?;
        let canvases = kg.canvases(&project.name).await?;
        let pending = kg.pending(&project.name).await?;
        let changes = kg.changes_index(&project.name, &[]).await?;
        let now = kg_core::time::now();
        let writes = kg
            .store()
            .journal_range(
                &project.name,
                Some(now - Duration::days(7)),
                Some(now + Duration::seconds(1)),
            )
            .await
            .map_err(kg_engine::store_error)?;
        let mut summary = serde_json::to_value(project)
            .map_err(|e| KgError::invalid(format!("invalid project: {e}")))?;
        summary["nodes"] = json!(stats.nodes);
        summary["edges"] = json!(stats.edges);
        summary["canvases"] = json!(canvases.len());
        summary["overdue"] =
            json!(pending.iter().filter(|item| item.status == Status::Expired).count());
        summary["suspect"] =
            json!(pending.iter().filter(|item| item.status == Status::Suspect).count());
        summary["openChanges"] = json!(
            changes
                .iter()
                .filter(|change| !matches!(
                    change["state"].as_str().or_else(|| change["estado"].as_str()),
                    Some("arquivada" | "cancelada" | "archived" | "cancelled")
                ))
                .count()
        );
        summary["writes7d"] = json!(writes.len());
        let trails: Vec<Value> = canvases
            .iter()
            .filter_map(|(canvas, doc)| {
                let trail = doc.get("trilha")?;
                let steps = trail["passos"].as_array()?;
                Some(json!({
                    "id": canvas.id,
                    "title": canvas.title,
                    "description": doc.get("descricao").and_then(Value::as_str).unwrap_or(""),
                    "domain": trail.get("dominio"),
                    "audience": trail.get("publico"),
                    "steps": steps.len(),
                    "minutes": steps.iter().filter_map(|step| step["minutos"].as_u64()).sum::<u64>(),
                    "state": canvas.state.as_deref().unwrap_or("atual")
                }))
            })
            .collect();
        summary["trails"] = json!(trails);
        summaries.push(summary);
    }
    Ok(summaries)
}

async fn live_projects(State(kg): State<Kg>) -> Response {
    match project_summaries(&kg).await {
        Ok(projects) => no_store_json(json!(legacy_projects(projects))),
        Err(error) => ApiError(error).into_response(),
    }
}

async fn home(
    State(kg): State<Kg>,
    Path(project): Path<String>,
    Query(query): Query<QueryMap>,
) -> ApiResult<Value> {
    Ok(Json(home_data(&kg, &project, days(&query)?).await?))
}

async fn roadmap(
    State(kg): State<Kg>,
    Path(project): Path<String>,
    Query(query): Query<QueryMap>,
) -> ApiResult<Value> {
    Ok(Json(
        api_roadmap(roadmap_data(&kg, &project, include_cancelled(&query)?).await?),
    ))
}

async fn tasks(State(kg): State<Kg>, Path(project): Path<String>) -> ApiResult<Vec<Value>> {
    Ok(Json(
        tasks_data(&kg, &project)
            .await?
            .into_iter()
            .map(api_task_summary)
            .collect(),
    ))
}

async fn task(
    State(kg): State<Kg>,
    Path((project, raw_id)): Path<(String, String)>,
    Query(query): Query<QueryMap>,
) -> Result<Response, ApiError> {
    if let Some(id) = raw_id.strip_suffix(".md") {
        let report = task_report_data(&kg, &project, id).await?;
        let base = query.get("base").map(String::as_str);
        let markdown = kg_engine::task_report::markdown(&report, base);
        return Ok(no_store_text(markdown, "text/markdown; charset=utf-8"));
    }
    let report = task_report_data(&kg, &project, &raw_id).await?;
    Ok(no_store_json(api_task_report(report)))
}

async fn changes(
    State(kg): State<Kg>,
    Path(project): Path<String>,
    Query(query): Query<QueryMap>,
) -> ApiResult<Vec<Value>> {
    let states = query
        .get("state")
        .or_else(|| query.get("states"))
        .or_else(|| query.get("estado"))
        .map(|states| {
            states
                .split(',')
                .map(str::trim)
                .filter(|state| !state.is_empty())
                .map(|state| state_to_storage(state).unwrap_or_else(|| state.to_string()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let (index, roadmap) = kg.changes_index_and_roadmap(&project, &states).await?;
    let mut changes: Vec<Value> = index
        .into_iter()
        .map(api_english)
        .collect();
    let roadmap = api_roadmap(roadmap);
    let dependencies: HashMap<String, Value> = roadmap["phases"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|phase| phase["changes"].as_array().into_iter().flatten())
        .filter_map(|change| {
            Some((
                change["id"].as_str()?.to_string(),
                change["dependencies"].clone(),
            ))
        })
        .collect();
    for change in &mut changes {
        if let Some(id) = change["id"].as_str()
            && let Some(dependencies) = dependencies.get(id)
        {
            change["dependencies"] = dependencies.clone();
        }
    }
    if let Some(phase) = query.get("phase").or_else(|| query.get("fase")) {
        changes.retain(|change| {
            change["phase"].as_str() == Some(phase)
                || change["phase"]["id"].as_str() == Some(phase)
        });
    }
    Ok(Json(changes))
}

async fn change(
    State(kg): State<Kg>,
    Path((project, id)): Path<(String, String)>,
    Query(query): Query<QueryMap>,
) -> ApiResult<Value> {
    let revision = positive_number(&query, &["revision", "revisao"])?;
    Ok(Json(api_english(
        kg.change_view(&project, &id, revision).await?,
    )))
}

async fn change_diff(
    State(kg): State<Kg>,
    Path((project, id)): Path<(String, String)>,
    Query(query): Query<QueryMap>,
) -> ApiResult<Value> {
    let from = positive_number(&query, &["from", "de"])?;
    let to = positive_number(&query, &["to", "para"])?;
    Ok(Json(api_english(
        kg.change_diff_view(&project, &id, from, to).await?,
    )))
}

async fn specs(State(kg): State<Kg>, Path(project): Path<String>) -> ApiResult<Value> {
    let index = kg.spec_index(&project).await?;
    let specs = index["specs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|spec| {
            let requirements = spec["requisitos"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|requirement| {
                    json!({
                        "id": requirement["id"],
                        "name": requirement["nome"],
                        "revision": requirement["revisao"]
                    })
                })
                .collect::<Vec<_>>();
            json!({
                "id": spec["capacidade"],
                "purpose": spec["proposito"],
                "revision": spec["revisao"],
                "requirements": requirements,
                "removed": spec["removidos"]
            })
        })
        .collect::<Vec<_>>();
    Ok(Json(json!({
        "authority": index["autoridade"],
        "specs": specs
    })))
}

async fn spec(
    State(kg): State<Kg>,
    Path((project, capability)): Path<(String, String)>,
    Query(query): Query<QueryMap>,
) -> ApiResult<Value> {
    let requirement = query
        .get("requirement")
        .or_else(|| query.get("requisito"))
        .map(String::as_str);
    let toon = query
        .get("toon")
        .map(|value| parse_bool(value, "toon"))
        .transpose()?
        .unwrap_or(false);
    let mut spec = api_english(
        kg.spec_view(&project, &capability, requirement, toon)
            .await?,
    );
    if !toon && requirement.is_none() {
        let changes = kg
            .changes_index(&project, &[])
            .await?
            .into_iter()
            .map(api_english)
            .filter(|change| {
                change["capabilities"]
                    .as_array()
                    .is_some_and(|caps| caps.iter().any(|cap| cap.as_str() == Some(&capability)))
            })
            .map(|change| json!({"id": change["id"], "state": change["state"]}))
            .collect::<Vec<_>>();
        if let Some(object) = spec.as_object_mut() {
            object.insert("changes".into(), json!(changes));
        }
    }
    Ok(Json(spec))
}

async fn canvas_markdown(
    State(kg): State<Kg>,
    Path((project, raw_id)): Path<(String, String)>,
    Query(query): Query<QueryMap>,
) -> Result<Response, ApiError> {
    let id = raw_id.strip_suffix(".md").ok_or_else(|| {
        ApiError(KgError::not_found(format!("canvas not found: {raw_id}")))
    })?;
    let section = canvas_section(&query);
    let base = query.get("base").map(String::as_str);
    let exported = kg.canvas_export(&project, id, "md", section, base).await?;
    Ok(no_store_text(
        exported["markdown"].as_str().unwrap_or_default().to_string(),
        "text/markdown; charset=utf-8",
    ))
}

async fn source(
    State(kg): State<Kg>,
    Path(project): Path<String>,
    Query(query): Query<QueryMap>,
    Extension(allowed): Extension<bool>,
) -> Response {
    let response = if !allowed {
        ApiError(KgError::new(
            "SOURCE_FORBIDDEN",
            "prévia de fontes disponível apenas em servidor de loopback",
        ))
        .into_response()
    } else {
        match source_data(&kg, &project, &query).await {
            Ok(value) => no_store_json(value),
            Err(error) => ApiError(error).into_response(),
        }
    };
    no_store_response(response)
}

async fn home_data(kg: &Kg, project: &str, days: u16) -> Result<Value, KgError> {
    kg.home(project, days).await
}

async fn roadmap_data(
    kg: &Kg,
    project: &str,
    include_cancelled: bool,
) -> Result<Value, KgError> {
    kg.roadmap(project, include_cancelled).await
}

async fn tasks_data(kg: &Kg, project: &str) -> Result<Vec<Value>, KgError> {
    kg.tasks_multi(&[project.to_string()]).await
}

async fn task_report_data(kg: &Kg, project: &str, task: &str) -> Result<Value, KgError> {
    let report = kg
        .task_report_multi(&[project.to_string()], task, None)
        .await?;
    Ok(report["data"].clone())
}

async fn source_data(kg: &Kg, project: &str, query: &QueryMap) -> Result<Value, KgError> {
    let item = query
        .get("item")
        .filter(|item| !item.is_empty())
        .ok_or_else(|| KgError::invalid("informe 'item' e o índice da fonte").at("item"))?;
    let raw_index = query
        .get("index")
        .or_else(|| query.get("indice"))
        .ok_or_else(|| KgError::invalid("informe 'item' e o índice da fonte").at("index"))?;
    let index = raw_index
        .parse::<usize>()
        .map_err(|_| KgError::invalid(format!("índice de fonte inválido: {raw_index:?}")).at("index"))?;
    kg.source_preview(project, item, index).await
}

fn days(query: &QueryMap) -> Result<u16, ApiError> {
    let Some(value) = query.get("days") else {
        return Ok(14);
    };
    value
        .parse::<u16>()
        .ok()
        .filter(|days| *days > 0)
        .ok_or_else(|| ApiError(KgError::invalid("days must be a positive integer").at("days")))
}

fn include_cancelled(query: &QueryMap) -> Result<bool, ApiError> {
    query
        .get("includeCancelled")
        .or_else(|| query.get("incluir_canceladas"))
        .map(|value| parse_bool(value, "includeCancelled"))
        .transpose()
        .map(|value| value.unwrap_or(false))
}

fn canvas_section(query: &QueryMap) -> Option<&str> {
    query
        .get("section")
        .or_else(|| query.get("secao"))
        .or_else(|| {
            query
                .get("scope")
                .or_else(|| query.get("escopo"))
                .filter(|scope| !matches!(scope.as_str(), "" | "all" | "canvas"))
        })
        .map(String::as_str)
}

fn positive_number(query: &QueryMap, keys: &[&str]) -> Result<Option<i64>, ApiError> {
    let Some(value) = keys.iter().find_map(|key| query.get(*key)) else {
        return Ok(None);
    };
    let number = value.parse::<i64>().ok().filter(|number| *number > 0);
    number.map(Some).ok_or_else(|| {
        ApiError(KgError::invalid(format!("{} must be a positive integer", keys[0])).at(keys[0]))
    })
}

fn parse_bool(value: &str, field: &str) -> Result<bool, ApiError> {
    match value {
        "1" | "true" => Ok(true),
        "0" | "false" => Ok(false),
        _ => Err(ApiError(
            KgError::invalid(format!("{field} must be true or false")).at(field),
        )),
    }
}

fn no_store_text(text: String, content_type: &'static str) -> Response {
    (
        [
            (axum::http::header::CONTENT_TYPE, content_type),
            (axum::http::header::CACHE_CONTROL, "no-store"),
        ],
        text,
    )
        .into_response()
}

fn no_store_response(mut response: Response) -> Response {
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

fn api_task_summary(mut task: Value) -> Value {
    if let Some(object) = task.as_object_mut()
        && let Some(id) = object.remove("task")
    {
        object.insert("id".into(), id);
    }
    task
}

fn api_task_report(mut report: Value) -> Value {
    if let Some(object) = report.as_object_mut() {
        if let Some(id) = object.remove("task") {
            object.insert("id".into(), id);
        }
        let mut groups = Map::new();
        for key in ["decisions", "rulesAndFlows", "knowledge"] {
            if let Some(items) = object.remove(key) {
                groups.insert(key.into(), items);
            }
        }
        object.insert("groups".into(), Value::Object(groups));
    }
    report
}

fn api_roadmap(mut roadmap: Value) -> Value {
    if let Some(states) = roadmap["states"].as_array_mut() {
        for state in states {
            if let Some(value) = state.as_str().and_then(api_change_state) {
                *state = json!(value);
            }
        }
    }
    if let Some(counts) = roadmap["totals"]["byState"].as_object_mut() {
        let translated = std::mem::take(counts);
        for (state, count) in translated {
            counts.insert(
                api_change_state(&state).unwrap_or(state.as_str()).into(),
                count,
            );
        }
    }
    api_english(roadmap)
}

fn api_english(value: Value) -> Value {
    match value {
        Value::Array(values) => Value::Array(values.into_iter().map(api_english).collect()),
        Value::Object(values) => {
            let mut output = Map::new();
            for (key, value) in values {
                let target = match key.as_str() {
                    "titulo" => "title",
                    "objetivo" => "goal",
                    "escopo" => "scope",
                    "estado" => "state",
                    "revisao" => "revision",
                    "revisaoAtual" => "currentRevision",
                    "revisoes" => "revisions",
                    "aviso" => "warning",
                    "apresentacao" => "presentation",
                    "fase" => "phase",
                    "tarefas" => "tasks",
                    "concluidas" => "done",
                    "atualizadoEm" => "updatedAt",
                    "last" => "lastAt",
                    "completed" => "done",
                    "capacidades" => "capabilities",
                    "conflitosBloqueantes" => "blockingConflicts",
                    "importada" => "imported",
                    "verificacaoDesatualizada" => "verificationOutdated",
                    "aprovacao" => "approval",
                    "verificacao" => "verification",
                    "bloqueios" => "blocking",
                    "historico" => "history",
                    "capacidade" => "capability",
                    "proposito" => "purpose",
                    "requisitos" => "requirements",
                    "removidos" => "removed",
                    "nome" => "name",
                    "texto" => "text",
                    "nos" => "nodes",
                    "cenarios" => "scenarios",
                    "dado" => "given",
                    "quando" => "when",
                    "entao" => "then",
                    "mudancas" => "changes",
                    "de" => "from",
                    "para" => "to",
                    "atualizadoPor" => "updatedBy",
                    "criadoEm" => "createdAt",
                    "criadoPor" => "createdBy",
                    "autoridade" => "authority",
                    "esquema" => "schema",
                    other => other,
                };
                let mut value = if key == "canvas" {
                    value
                } else if key == "estado" || key == "state" {
                    match value.as_str().and_then(api_change_state) {
                        Some(state) => json!(state),
                        None => api_english(value),
                    }
                } else if key == "natureza" || key == "nature" {
                    match value.as_str() {
                        Some("no") => json!("node"),
                        Some("aresta") => json!("edge"),
                        _ => api_english(value),
                    }
                } else {
                    api_english(value)
                };
                if key == "states"
                    && let Some(states) = value.as_array_mut()
                {
                    for state in states {
                        if let Some(translated) = state.as_str().and_then(api_change_state) {
                            *state = json!(translated);
                        }
                    }
                }
                if key == "byState"
                    && let Some(states) = value.as_object_mut()
                {
                    let old = std::mem::take(states);
                    for (state, count) in old {
                        states.insert(
                            api_change_state(&state).unwrap_or(state.as_str()).into(),
                            count,
                        );
                    }
                }
                output.insert(target.into(), value);
            }
            Value::Object(output)
        }
        other => other,
    }
}

fn api_change_state(state: &str) -> Option<&'static str> {
    match state {
        "rascunho" => Some("draft"),
        "proposta" => Some("proposed"),
        "aprovada" => Some("approved"),
        "em-implementacao" => Some("in-progress"),
        "implementada" => Some("implemented"),
        "verificada" => Some("verified"),
        "arquivada" => Some("archived"),
        "cancelada" => Some("cancelled"),
        _ => None,
    }
}

fn state_to_storage(state: &str) -> Option<String> {
    Some(
        match state {
            "draft" => "rascunho",
            "proposed" => "proposta",
            "approved" => "aprovada",
            "in-progress" => "em-implementacao",
            "implemented" => "implementada",
            "verified" => "verificada",
            "archived" => "arquivada",
            "cancelled" => "cancelada",
            _ => return None,
        }
        .to_string(),
    )
}

pub(crate) async fn handle(asset: &Asset<'_>) -> Option<Response> {
    if !asset.live {
        return None;
    }
    let (kg, project, path) = (asset.kg, asset.project, asset.path);
    let query: QueryMap = form_urlencoded::parse(asset.query.as_bytes())
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    let response = match path {
        "inicio.json" => match home_data(kg, project, live_days(&query)).await {
            Ok(value) => no_store_json(legacy_value(value, "")),
            Err(error) => ApiError(error).into_response(),
        },
        "roadmap.json" => match roadmap_data(kg, project, live_include_cancelled(&query)).await {
            Ok(value) => no_store_json(legacy_value(value, "")),
            Err(error) => ApiError(error).into_response(),
        },
        "tarefas.json" => match tasks_data(kg, project).await {
            Ok(value) => no_store_json(json!(
                value.into_iter().map(legacy_value_item).collect::<Vec<_>>()
            )),
            Err(error) => ApiError(error).into_response(),
        },
        "fonte.json" if !asset.source_access_allowed => (
            StatusCode::FORBIDDEN,
            Json(json!({"error": {
                "code": "SOURCE_FORBIDDEN",
                "message": "prévia de fontes disponível apenas em servidor de loopback"
            }})),
        )
            .into_response(),
        "fonte.json" => match source_data(kg, project, &query).await {
            Ok(value) => no_store_json(legacy_source(value)),
            Err(error) => ApiError(error).into_response(),
        },
        _ => return handle_path(asset, &query).await,
    };
    Some(response)
}

async fn handle_path(asset: &Asset<'_>, query: &QueryMap) -> Option<Response> {
    let (kg, project, path) = (asset.kg, asset.project, asset.path);
    if let Some(raw_id) = path.strip_prefix("tarefa/") {
        if let Some(id) = raw_id.strip_suffix(".md") {
            return Some(match task_report_data(kg, project, id).await {
                Ok(report) => no_store_text(
                    kg_engine::task_report::markdown(&report, query.get("base").map(String::as_str)),
                    "text/markdown; charset=utf-8",
                ),
                Err(error) => ApiError(error).into_response(),
            });
        }
        if let Some(id) = raw_id.strip_suffix(".json") {
            return Some(match task_report_data(kg, project, id).await {
                Ok(report) => no_store_json(legacy_value(report, "")),
                Err(error) => ApiError(error).into_response(),
            });
        }
    }
    if path == "changes/indice.json" {
        let states = query
            .get("state")
            .or_else(|| query.get("states"))
            .or_else(|| query.get("estado"))
            .map(|states| {
                states
                    .split(',')
                    .map(str::trim)
                    .filter(|state| !state.is_empty())
                    .map(|state| state_to_storage(state).unwrap_or_else(|| state.to_string()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        return Some(match kg.changes_index(project, &states).await {
            Ok(value) => no_store_json(legacy_value(json!(value), "")),
            Err(error) => ApiError(error).into_response(),
        });
    }
    if let Some(rest) = path.strip_prefix("changes/") {
        if let Some(id) = rest.strip_suffix("/diff.json") {
            let from = match positive_number(query, &["from", "de"]) {
                Ok(value) => value,
                Err(error) => return Some(error.into_response()),
            };
            let to = match positive_number(query, &["to", "para"]) {
                Ok(value) => value,
                Err(error) => return Some(error.into_response()),
            };
            return Some(match kg.change_diff_view(project, id, from, to).await {
                Ok(value) => no_store_json(legacy_value(value, "")),
                Err(error) => ApiError(error).into_response(),
            });
        }
        if let Some(id) = rest.strip_suffix(".json") {
            let revision = match positive_number(query, &["revision", "revisao"]) {
                Ok(value) => value,
                Err(error) => return Some(error.into_response()),
            };
            return Some(match kg.change_view(project, id, revision).await {
                Ok(value) => no_store_json(legacy_value(value, "")),
                Err(error) => ApiError(error).into_response(),
            });
        }
    }
    if path == "specs/indice.json" {
        return Some(match kg.spec_index(project).await {
            Ok(value) => no_store_json(value),
            Err(error) => ApiError(error).into_response(),
        });
    }
    if let Some(capability) = path
        .strip_prefix("specs/")
        .and_then(|path| path.strip_suffix(".json"))
    {
        let requirement = query
            .get("requirement")
            .or_else(|| query.get("requisito"))
            .map(String::as_str);
        let toon = match query
            .get("toon")
            .map(|value| parse_bool(value, "toon"))
            .transpose()
        {
            Ok(value) => value.unwrap_or(false),
            Err(error) => return Some(error.into_response()),
        };
        return Some(match kg.spec_view(project, capability, requirement, toon).await {
            Ok(value) => no_store_json(value),
            Err(error) => ApiError(error).into_response(),
        });
    }
    if let Some(id) = path
        .strip_prefix("canvas/")
        .and_then(|path| path.strip_suffix(".md"))
    {
        let section = canvas_section(query);
        let base = query.get("base").map(String::as_str);
        return Some(match kg.canvas_export(project, id, "md", section, base).await {
            Ok(value) => no_store_text(
                value["markdown"].as_str().unwrap_or_default().to_string(),
                "text/markdown; charset=utf-8",
            ),
            Err(error) => ApiError(error).into_response(),
        });
    }
    None
}

fn live_days(query: &QueryMap) -> u16 {
    query
        .get("days")
        .or_else(|| query.get("dias"))
        .and_then(|value| value.parse::<u16>().ok())
        .filter(|days| *days > 0)
        .unwrap_or(14)
}

fn live_include_cancelled(query: &QueryMap) -> bool {
    query
        .get("includeCancelled")
        .or_else(|| query.get("incluir_canceladas"))
        .is_some_and(|value| matches!(value.as_str(), "1" | "true"))
}

pub(crate) fn source_access_allowed(addr: std::net::SocketAddr) -> bool {
    addr.ip().is_loopback() || std::env::var("KG_FONTES_REMOTAS").as_deref() == Ok("1")
}

fn legacy_projects(projects: Vec<Value>) -> Vec<Value> {
    projects
        .into_iter()
        .map(|mut project| {
            if let Some(object) = project.as_object_mut() {
                let rename = |object: &mut Map<String, Value>, from: &str, to: &str| {
                    if let Some(value) = object.remove(from) {
                        object.insert(to.into(), value);
                    }
                };
                rename(object, "name", "projeto");
                rename(object, "nodes", "nos");
                rename(object, "edges", "arestas");
                rename(object, "overdue", "vencidos");
                rename(object, "suspect", "suspeitos");
                rename(object, "openChanges", "changesAbertas");
                rename(object, "writes7d", "mudancas7d");
                rename(object, "trails", "trilhas");
                if let Some(trails) = object.get_mut("trilhas").and_then(Value::as_array_mut) {
                    for trail in trails {
                        if let Some(trail) = trail.as_object_mut() {
                            rename(trail, "title", "titulo");
                            rename(trail, "description", "descricao");
                            rename(trail, "domain", "dominio");
                            rename(trail, "audience", "publico");
                            rename(trail, "steps", "passos");
                            rename(trail, "minutes", "minutos");
                            rename(trail, "state", "estado");
                        }
                    }
                }
            }
            project
        })
        .collect()
}

fn legacy_source(mut value: Value) -> Value {
    let source = value
        .get("source")
        .and_then(|source| serde_json::from_value(source.clone()).ok())
        .map(|source: kg_core::Source| kg_core::sources::to_legacy(&source))
        .unwrap_or(Value::Null);
    let mut out = Map::new();
    out.insert("item".into(), value["item"].clone());
    out.insert("natureza".into(), value["nature"].clone());
    out.insert("indice".into(), value["index"].clone());
    out.insert("fonte".into(), source);
    out.insert(
        "estado".into(),
        json!(match value["state"].as_str().unwrap_or("") {
            "matches" => "confere",
            "moved" => "movida",
            "changed" => "alterada",
            "removed" => "removida",
            "unavailable" => "indisponivel",
            "not-local" => "nao-local",
            other => other,
        }),
    );
    if let Some(lines) = value.get("currentLines") {
        out.insert("linhasAtuais".into(), lines.clone());
    }
    if let Some(excerpt) = value.get_mut("excerpt").and_then(Value::as_array_mut) {
        out.insert(
            "trecho".into(),
            json!(excerpt
                .iter()
                .map(|line| json!({"n": line["line"], "texto": line["text"]}))
                .collect::<Vec<_>>()),
        );
    }
    for (old, new) in [("remote", "remoto"), ("editor", "editor")] {
        if let Some(value) = value.get(old) {
            out.insert(new.into(), value.clone());
        }
    }
    Value::Object(out)
}

fn legacy_value_item(value: Value) -> Value {
    legacy_value(value, "")
}

fn legacy_value(value: Value, parent: &str) -> Value {
    match value {
        Value::Array(values) => {
            Value::Array(values.into_iter().map(|value| legacy_value(value, parent)).collect())
        }
        Value::Object(values) => {
            let mut output = Map::new();
            for (key, value) in values {
                let target = match key.as_str() {
                    "generatedAt" => "geradoEm",
                    "days" => "dias",
                    "totals" => "totais",
                    "nodes" => "nos",
                    "edges" => "arestas",
                    "overdue" => "vencidos",
                    "suspect" => "suspeitos",
                    "openChanges" => "changesAbertas",
                    "writes7d" => "mudancas7d",
                    "byDay" => "porDia",
                    "day" => "dia",
                    "byNature" => "porNatureza",
                    "week" => "semana",
                    "previous" => "anterior",
                    "items" if parent == "week" => "itens",
                    "created" => "criados",
                    "agents" => "agentes",
                    "byDomain" => "porDominio",
                    "byAgent" => "porAgente",
                    "byTask" => "porTarefa",
                    "recent" => "recentes",
                    "nature" => "natureza",
                    "type" => "tipo",
                    "title" => "titulo",
                    "operations" => "operacoes",
                    "events" => "eventos",
                    "last" => "ultimo",
                    "by" => "por",
                    "task" => "tarefa",
                    "removed" => "removido",
                    "name" => "nome",
                    "states" => "estados",
                    "ready" if parent == "totals" => "prontas",
                    "ready" => "pronta",
                    "byState" => "porEstado",
                    "phases" => "fases",
                    "state" => "estado",
                    "revision" => "revisao",
                    "dependencies" => "dependencias",
                    "dependents" => "dependentes",
                    "blockedBy" => "bloqueadaPor",
                    "missingDependencies" => "dependenciasAusentes",
                    "tasks" => "tarefas",
                    "completed" => "concluidas",
                    "updatedAt" => "atualizadoEm",
                    "period" => "periodo",
                    "from" if parent == "period" => "desde",
                    "to" if parent == "period" => "ate",
                    "authors" => "autores",
                    "counts" => "contagens",
                    "obsolete" => "obsoletos",
                    "pending" => "pendentes",
                    "byType" => "porTipo",
                    "record" => "registro",
                    "syntheses" => "sinteses",
                    "projects" => "projetos",
                    "project" => "projeto",
                    "knowledge" => "conhecimento",
                    "highlight" => "destaque",
                    "decisions" => "decisoes",
                    "rulesAndFlows" => "regrasEFluxos",
                    "excerpt" => "recorte",
                    "summary" => "resumo",
                    "description" => "descricao",
                    "proximity" => "proximidade",
                    "from" => "origem",
                    "to" => "destino",
                    "capability" => "capacidade",
                    "linked" => "vinculada",
                    "exists" => "existe",
                    "purpose" => "proposito",
                    "requirements" => "requisitos",
                    "cites" => "citam",
                    "requirement" => "requisito",
                    "line" => "n",
                    "text" => "texto",
                    "sources" => "fontes",
                    "status" => "status",
                    "currentLines" => "linhasAtuais",
                    "audience" => "publico",
                    "steps" => "passos",
                    "minutes" => "minutos",
                    other => other,
                };
                let mut value = if key == "byNature" {
                    legacy_nature_values(value)
                } else {
                    legacy_value(value, &key)
                };
                if key == "operations"
                    && parent == "recent"
                    && let Some(operations) = value.as_array_mut()
                {
                    for operation in operations {
                        if let Some(name) = operation.as_str() {
                            *operation = json!(legacy_view::operation_name(name));
                        }
                    }
                }
                if matches!(key.as_str(), "status" | "state")
                    && let Some(status) = value.as_str()
                {
                    value = json!(match status {
                        "active" => "ativo",
                        "expired" => "vencido",
                        "suspect" => "suspeito",
                        "obsolete" => "obsoleto",
                        "open" => "aberta",
                        "closed" => "encerrada",
                        other => other,
                    });
                }
                if key == "nature"
                    && let Some(nature) = value.as_str()
                {
                    value = json!(match nature {
                        "node" => "no",
                        "edge" => "aresta",
                        other => other,
                    });
                }
                output.insert(target.into(), value);
            }
            Value::Object(output)
        }
        other => other,
    }
}

fn legacy_nature_values(value: Value) -> Value {
    let Some(values) = value.as_object() else {
        return legacy_value(value, "byNature");
    };
    let mut output = Map::new();
    for (key, value) in values {
        let key = match key.as_str() {
            "node" => "no",
            "edge" => "aresta",
            other => other,
        };
        output.insert(key.into(), value.clone());
    }
    Value::Object(output)
}


