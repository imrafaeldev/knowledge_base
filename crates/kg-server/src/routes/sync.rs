//! Project replication. Only domain commands are accepted, never arbitrary SQL or tools.
use super::{ApiError, ApiResult, TimedJson};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{
        IntoResponse, Response, Sse,
        sse::{Event, KeepAlive},
    },
    routing::{get, post},
};
use kg_core::{KgError, ReviewResult};
use kg_engine::{Kg, WriteMeta, store_error};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{convert::Infallible, time::Duration};

pub fn router() -> Router<Kg> {
    Router::new()
        .route("/api/projects/{p}/sync/status", get(status))
        .route("/api/projects/{p}/sync/pull", get(pull))
        .route("/api/projects/{p}/sync/ack", post(ack))
        .route("/api/projects/{p}/sync/push", post(push))
        .route("/api/projects/{p}/sync/events", get(events))
}

async fn status(State(kg): State<Kg>, Path(p): Path<String>) -> ApiResult<Value> {
    let store = kg.store();
    let (database, cursor) =
        tokio::try_join!(store.cache_identity(), store.sync_cursor(&p)).map_err(store_error)?;
    Ok(TimedJson(json!({"database":database,"cursor":cursor})))
}

#[derive(Deserialize)]
struct Pull {
    cursor: i64,
    database: String,
}

async fn pull(
    State(kg): State<Kg>,
    Path(p): Path<String>,
    Query(q): Query<Pull>,
) -> ApiResult<Value> {
    let store = kg.store();
    let (database, head, mut rows) = tokio::try_join!(
        store.cache_identity(),
        store.sync_cursor(&p),
        store.sync_pull(&p, q.cursor)
    )
    .map_err(store_error)?;
    if database != q.database {
        return Err(KgError::conflict("database changed").into());
    }
    let mut cursor = q.cursor;
    for event in &rows {
        if event["cursor"].as_i64() != Some(cursor + 1) {
            return Err(KgError::conflict("expired cursor").into());
        }
        cursor += 1;
    }
    if q.cursor > head || (rows.is_empty() && cursor < head) {
        return Err(KgError::conflict("reset snapshot").into());
    }
    // Versioned canvas history and TOON documents are not current JSON
    // entities. Send only the current projection, keeping every cursor.
    let mut normative = false;
    for e in &mut rows {
        match e["entity"].as_str().unwrap_or_default() {
            "nodes" | "edges" | "tasks" | "journal" | "projects" => continue,
            "legacy/canvas" => {
                if let Some(id) = e["id"]
                    .as_str()
                    .and_then(|s| s.strip_prefix("canvas/"))
                    .and_then(|s| s.strip_suffix(".json"))
                    .filter(|s| !s.contains('/'))
                    .map(str::to_owned)
                {
                    e["entity"] = json!("documents");
                    e["id"] = json!(id);
                    if let Some(doc) = e["body"]
                        .as_str()
                        .and_then(|s| serde_json::from_str::<Value>(s).ok())
                    {
                        let (index, text) =
                            crate::legacy_view::canvas_indexes(&[doc], &Value::Null);
                        e["index"] = json!(index.first());
                        e["text"] = json!(text.first());
                    }
                    continue;
                }
            }
            "legacy/changes" | "legacy/specs" => normative = true,
            _ => {}
        }
        *e = json!({"entity":"skip","cursor":e["cursor"],"body":null});
    }
    let mut result = json!({"events":rows,"cursor":cursor,"more":cursor<head});
    if cursor != q.cursor {
        result["revision"] = json!(store.read_version(&p).await.map_err(store_error)?.0);
    }
    if normative {
        result["normative"] = kg
            .changes_read(&p, |tx| {
                Ok(json!({"contracts":tx.all_changes()?,"specs":tx.read_specs()?}))
            })
            .await?;
    }
    Ok(TimedJson(result))
}

async fn events(State(kg): State<Kg>, Path(p): Path<String>) -> Response {
    let stream = futures_util::stream::unfold((kg, p, -1), |(kg, p, mut last)| async move {
        loop {
            if last >= 0 {
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
            let cursor = kg.store().sync_cursor(&p).await.ok()?;
            if cursor != last {
                last = cursor;
                return Some((
                    Ok::<_, Infallible>(Event::default().data(cursor.to_string())),
                    (kg, p, last),
                ));
            }
        }
    });
    Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Batch {
    database: String,
    device_id: String,
    #[serde(default)]
    operations: Vec<Value>,
    #[serde(default)]
    cursor: i64,
}

fn allowed(h: &HeaderMap) -> bool {
    let Some(host) = h.get("host").and_then(|s| s.to_str().ok()) else {
        return false;
    };
    let Some(origin) = h.get("origin").and_then(|s| s.to_str().ok()) else {
        return false;
    };
    (origin == format!("https://{host}") || origin == format!("http://{host}"))
        && h.get("x-kg-sync").is_some_and(|v| v == "1")
}

async fn ack(
    State(kg): State<Kg>,
    Path(p): Path<String>,
    h: HeaderMap,
    Json(b): Json<Batch>,
) -> Response {
    if !allowed(&h) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if kg.store().cache_identity().await.ok() != Some(b.database)
        || b.device_id.len() > 128
        || b.cursor < 0
        || b.cursor > kg.store().sync_cursor(&p).await.unwrap_or(-1)
    {
        return StatusCode::CONFLICT.into_response();
    }
    match kg.store().sync_ack(&p, &b.device_id, b.cursor).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => ApiError(store_error(e)).into_response(),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Operation {
    operation_id: String,
    entity: String,
    entity_id: String,
    action: String,
    #[serde(default)]
    base: Value,
    #[serde(default)]
    patch: Value,
    #[serde(default)]
    dependencies: Vec<String>,
}

async fn push(
    State(kg): State<Kg>,
    Path(p): Path<String>,
    h: HeaderMap,
    Json(b): Json<Batch>,
) -> Response {
    if !allowed(&h) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if b.operations.len() > 50 || b.device_id.is_empty() || b.device_id.len() > 128 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if kg.store().cache_identity().await.ok() != Some(b.database) {
        return StatusCode::CONFLICT.into_response();
    }
    let actor = crate::auth::Config::from_env()
        .map(|c| c.user)
        .unwrap_or_else(|| "pwa".into());
    let meta = WriteMeta {
        by: Some(actor),
        session: Some(b.device_id),
        ..Default::default()
    };
    let mut results = Vec::new();
    for raw in b.operations {
        let id = raw["operationId"].clone();
        let outcome = match apply(&kg, &p, raw, &meta).await {
            Ok(value) => value,
            Err(e) => json!({"status":match e.code.as_str() {
                "CONFLICT" => "conflict", "STORAGE" => "retry", _=>"invalid"
            },"error":e}),
        };
        results.push(json!({"id":id,"result":outcome}));
    }
    Json(json!({"results":results})).into_response()
}

fn decode<T: serde::de::DeserializeOwned>(v: Value) -> Result<T, KgError> {
    serde_json::from_value(v).map_err(|e| KgError::invalid(e.to_string()))
}

async fn apply(kg: &Kg, p: &str, raw: Value, meta: &WriteMeta) -> Result<Value, KgError> {
    let digest = format!("{:x}", Sha256::digest(raw.to_string()));
    let op: Operation = decode(raw)?;
    if op.operation_id.is_empty()
        || op.operation_id.len() > 128
        || op.entity_id.is_empty()
        || op.dependencies.len() > 50
    {
        return Err(KgError::invalid("invalid operation"));
    }
    let store = kg.store();
    for _ in 0..3 {
        if let Some((seen, revision)) = store
            .sync_receipt(p, &op.operation_id)
            .await
            .map_err(store_error)?
        {
            if seen != digest {
                return Err(KgError::invalid("operation id reused"));
            }
            return Ok(json!({"status":"applied","revision":revision}));
        }
        for dep in &op.dependencies {
            if store
                .sync_receipt(p, dep)
                .await
                .map_err(store_error)?
                .is_none()
            {
                return Ok(json!({"status":"blocked"}));
            }
        }
        let version = store.read_version(p).await.map_err(store_error)?;
        let scope = kg_store::SyncWrite {
            id: op.operation_id.clone(),
            digest: digest.clone(),
            version,
        };
        let result = kg_store::SYNC_WRITE
            .scope(scope.clone(), execute(kg, p, &op, meta, version))
            .await;
        if let Some((seen, revision)) = store
            .sync_receipt(p, &op.operation_id)
            .await
            .map_err(store_error)?
        {
            if seen != digest {
                return Err(KgError::invalid("operation id reused"));
            }
            return Ok(json!({"status":"applied","revision":revision}));
        }
        if store.read_version(p).await.map_err(store_error)? != version {
            continue;
        }
        result?;
        if store.sync_noop(p, &scope).await.map_err(store_error)? {
            return Ok(json!({"status":"applied","revision":version.0}));
        }
    }
    Ok(json!({"status":"retry"}))
}

fn check(base: &Value, patch: &Value, current: &Value) -> Result<(), KgError> {
    for (field, value) in patch
        .as_object()
        .ok_or_else(|| KgError::invalid("missing patch"))?
    {
        if base[field] != current[field] && current[field] != *value {
            return Err(KgError::conflict(format!("changed field: {field}")));
        }
    }
    Ok(())
}

async fn execute(
    kg: &Kg,
    p: &str,
    op: &Operation,
    meta: &WriteMeta,
    version: (i64, i64),
) -> Result<(), KgError> {
    let id = op.entity_id.as_str();
    let patch = &op.patch;
    let store = kg.store();
    let create = op.action == "create";
    let remove = op.action == "delete";
    if !matches!(op.action.as_str(), "create" | "update" | "delete") {
        return Err(KgError::invalid("unknown action"));
    }
    if !create && !op.base.is_object() {
        return Err(KgError::invalid("expected base record"));
    }
    if !patch.is_object() {
        return Err(KgError::invalid("expected patch object"));
    }
    if !create
        && !remove
        && op.entity == "nodes"
        && patch.as_object().unwrap().keys().any(|k| {
            !matches!(
                k.as_str(),
                "summary" | "details" | "title" | "tags" | "aliases" | "sources" | "domain"
            )
        })
    {
        return Err(KgError::invalid("unsupported node field"));
    }
    kg_core::secrets::require_confirmation(patch, false, "offline edit")?;
    match op.entity.as_str() {
        "nodes" | "edges" => {
            let node = op.entity == "nodes";
            let current = if node {
                json!(store.get_node(p, id).await.map_err(store_error)?)
            } else {
                json!(store.get_edge(p, id).await.map_err(store_error)?)
            };
            if create != current.is_null() {
                return Err(KgError::conflict("item removed or id taken"));
            }
            if remove {
                if op.base != current {
                    return Err(KgError::conflict("item changed before removal"));
                }
                kg.revalidate(p, id, ReviewResult::Invalid, meta).await?;
            } else if node && create {
                let mut input: kg_core::ops::NewNode = decode(patch.clone())?;
                input.id = Some(id.to_owned());
                kg.add_node(p, input, meta).await?;
            } else if node {
                check(&op.base, patch, &current)?;
                let mut fields = patch.clone();
                for (field, subtract) in [
                    ("tags", "removeTags"),
                    ("aliases", "removeAliases"),
                    ("sources", "removeSources"),
                ] {
                    if let Some(values) = patch[field].as_array() {
                        let old = current[field].as_array().cloned().unwrap_or_default();
                        fields[subtract] = json!(
                            old.iter()
                                .filter(|v| !values.contains(v))
                                .collect::<Vec<_>>()
                        );
                        fields[field] = json!(
                            values
                                .iter()
                                .filter(|v| !old.contains(v))
                                .collect::<Vec<_>>()
                        );
                    }
                }
                if patch.get("domain").is_some()
                    && (patch["domain"].is_null() || patch["domain"] == "")
                {
                    fields["removeDomain"] = json!(true);
                    fields["domain"] = Value::Null;
                }
                kg.update_node(p, id, decode(fields)?, meta).await?;
            } else {
                let mut value = current;
                if create {
                    value = patch.clone();
                } else {
                    check(&op.base, patch, &value)?;
                    for (key, v) in patch.as_object().unwrap() {
                        value[key] = v.clone();
                    }
                }
                let edge: kg_core::ops::NewEdge = decode(value)?;
                if kg_core::edge_id(&edge.from, &edge.kind, &edge.to) != id {
                    return Err(KgError::invalid("edge identity mismatch"));
                }
                if !create && patch.get("sources").is_some() {
                    kg.write(p, meta, false, |g, ctx| {
                        let existing = g.edge_mut(id).ok_or_else(|| KgError::not_found("edge"))?;
                        existing.sources.clear();
                        let outcome = kg_core::ops::link(g, edge.clone(), ctx)?;
                        kg_core::ops::touch(&mut g.edge_mut(id).unwrap().provenance, ctx);
                        Ok(outcome)
                    })
                    .await?;
                } else {
                    kg.link(p, edge, meta).await?;
                }
            }
        }
        "canvases" => {
            if create {
                kg.canvas_create_with(p, patch, Some(id), meta, false, &[], &[])
                    .await?;
            } else {
                let current = kg.canvas(p, id).await?;
                if remove {
                    if current != op.base {
                        return Err(KgError::conflict("canvas changed"));
                    }
                    kg.canvas_remove(p, id, op.base["revisao"].as_u64(), meta)
                        .await?;
                } else {
                    check(&op.base, patch, &current)?;
                    kg.canvas_update(
                        p,
                        id,
                        patch,
                        current["revisao"].as_u64(),
                        false,
                        meta,
                        false,
                    )
                    .await?;
                }
            }
        }
        "domains" => {
            let mut schema = kg.schema(p).await?;
            let existing = schema.domains.iter().position(|d| d.id == id);
            if create != existing.is_none() {
                return Err(KgError::conflict("domain id changed"));
            }
            if let Some(i) = existing {
                let mut v = json!(schema.domains[i]);
                if remove {
                    if op.base != v
                        || store
                            .home_graph(p)
                            .await
                            .map_err(store_error)?
                            .nodes
                            .values()
                            .any(|n| n.domain.as_deref() == Some(id))
                    {
                        return Err(KgError::conflict("domain changed or still in use"));
                    }
                    schema.domains.remove(i);
                } else {
                    check(&op.base, patch, &v)?;
                    for field in ["name", "description"] {
                        if let Some(x) = patch.get(field) {
                            v[field] = x.clone();
                        }
                    }
                    schema.domains[i] = decode(v)?;
                }
            } else {
                schema.domains.push(decode(json!({"id":id,"name":patch["name"],"description":patch["description"].as_str().unwrap_or("")}))?);
            }
            schema.validate()?;
            store
                .sync_schema(p, &schema, version)
                .await
                .map_err(store_error)?;
        }
        "tasks" => {
            if create {
                kg.write(p, meta, false, |graph, ctx| {
                    if graph.tasks.contains_key(id) {
                        return Err(KgError::conflict("task exists"));
                    }
                    kg_core::ops::open_task(graph, id, ctx)
                })
                .await?;
            } else if remove {
                let (graph, _) = kg.graph(p).await?;
                if json!(graph.tasks.get(id)) != op.base {
                    return Err(KgError::conflict("task changed"));
                }
                kg.task_close(p, id, vec![], vec![], meta, false).await?;
            } else if let Err(errors) = kg
                .task_link(p, id, &decode(patch.clone())?, meta, false)
                .await?
            {
                return Err(KgError::invalid(format!("{errors:?}")));
            }
        }
        "metrics" if create => {
            let mut schema = kg.schema(p).await?;
            let mut metric = patch.clone();
            metric["id"] = json!(id);
            kg_core::measurements::add_metric(&mut schema, decode(metric)?)?;
            schema.validate()?;
            store
                .sync_schema(p, &schema, version)
                .await
                .map_err(store_error)?;
        }
        "measurements" => {
            kg.write(p, meta, false, |g, ctx| {
                let n = g.node_mut(id).ok_or_else(|| KgError::not_found("node"))?;
                let values = n
                    .extra
                    .entry("measurements".into())
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .ok_or_else(|| KgError::invalid("expected measurements array"))?;
                if !create {
                    let i = values
                        .iter()
                        .position(|v| v == &op.base)
                        .ok_or_else(|| KgError::conflict("measurement changed"))?;
                    values.remove(i);
                }
                if !remove {
                    let initial = values.len();
                    let mut data = if create { json!({}) } else { op.base.clone() };
                    for (field, value) in patch.as_object().unwrap() {
                        data[field] = value.clone();
                    }
                    data["node"] = json!(id);
                    kg_core::measurements::record(g, decode(data)?, ctx)?;
                    let count = g
                        .node(id)
                        .and_then(|n| n.extra.get("measurements"))
                        .and_then(Value::as_array)
                        .map_or(0, Vec::len);
                    if count != initial + 1 {
                        return Err(KgError::conflict("measurement already exists"));
                    }
                }
                Ok(())
            })
            .await?;
        }
        "workflow" if !create && !remove => {
            let revision = op.base["revision"]
                .as_i64()
                .ok_or_else(|| KgError::invalid("missing revision"))?;
            kg.changes_write(p, meta, false, |tx| {
                let current = tx.read_change(id)?;
                if current["estado"]["revisao"] != revision
                    || current["estado"]["hash"] != op.base["hash"]
                    || current["estado"]["estado"] != op.base["state"]
                {
                    return Err(KgError::conflict(
                        "Change moved to another state or revision",
                    ));
                }
                let rev = Some(revision);
                match patch["command"].as_str().unwrap_or_default() {
                    "propose" => tx.propose(id, rev),
                    "approve" => tx.approve(
                        id,
                        rev,
                        patch["approvedBy"].as_str(),
                        patch["confirmation"].as_str(),
                    ),
                    "start" => tx.start(id, rev),
                    "task" => {
                        let tid = patch["task"].as_str().unwrap_or_default();
                        if current["estado"]["tarefas"][tid] != op.base["tasks"][tid] {
                            return Err(KgError::conflict("task changed"));
                        }
                        tx.update_task(
                            id,
                            tid,
                            patch["status"].as_str().unwrap_or_default(),
                            rev,
                            patch["note"].as_str(),
                        )
                    }
                    "evidence" => tx.record_evidence(id, rev, &patch["evidence"], None),
                    "verify" => tx.verify(id, rev)?,
                    "archive" => tx.archive(id, rev)?,
                    _ => Err(KgError::invalid("unknown workflow command")),
                }
            })
            .await?;
        }
        "changes" | "specs" => {
            let contract = patch
                .get("contract")
                .unwrap_or(&op.base["contract"])
                .clone();
            if !remove && contract["id"] != id {
                return Err(KgError::invalid("change identity mismatch"));
            }
            if !create && !op.base["revision"].is_i64() {
                return Err(KgError::invalid("missing revision"));
            }
            let input = kg_engine::changes::ChangeInput {
                contract,
                canvas: patch.get("canvas").cloned(),
                classifications: patch["classifications"].clone(),
                note: None,
            };
            kg.changes_write(p, meta, false, |tx| {
                if create {
                    tx.create(&input, false)
                } else if remove {
                    let c = tx.read_change(id)?;
                    if c["estado"]["revisao"] != op.base["revision"] {
                        return Err(KgError::conflict("change revised"));
                    }
                    tx.cancel(id, patch["reason"].as_str().unwrap_or_default())
                } else {
                    tx.revise(id, &input, op.base["revision"].as_i64())
                }
            })
            .await?;
        }
        _ => return Err(KgError::invalid("unsupported entity")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn receipt_is_atomic_and_retry_safe() {
        let store = kg_store::open("sqlite::memory:", Default::default())
            .await
            .unwrap();
        store
            .create_project("p", None, &Default::default())
            .await
            .unwrap();
        let kg = Kg::new(store.clone());
        let meta = WriteMeta {
            by: Some("tester".into()),
            ..Default::default()
        };
        let op = json!({"entity":"domains","action":"create","entityId":"payment","operationId":"one",
            "patch":{"name":"Payments","description":"Billing"}});
        let a = apply(&kg, "p", op.clone(), &meta).await.unwrap();
        assert_eq!(a["status"], "applied");
        assert_eq!(apply(&kg, "p", op.clone(), &meta).await.unwrap(), a);
        assert_eq!(store.sync_cursor("p").await.unwrap(), 1);
        assert_eq!(
            store.sync_pull("p", 0).await.unwrap()[0]["entity"],
            "projects"
        );
        let mut other = op.clone();
        other["patch"]["name"] = json!("different");
        assert!(apply(&kg, "p", other, &meta).await.is_err());
        let update = json!({"entity":"domains","action":"update","entityId":"payment","operationId":"two",
            "base":{"name":"Old"},"patch":{"name":"New"}});
        assert_eq!(
            apply(&kg, "p", update, &meta).await.unwrap_err().code,
            "CONFLICT"
        );
        assert!(store.sync_receipt("p", "two").await.unwrap().is_none());
        let mut blocked = op;
        blocked["operationId"] = json!("three");
        blocked["dependencies"] = json!(["two"]);
        assert_eq!(
            apply(&kg, "p", blocked, &meta).await.unwrap()["status"],
            "blocked"
        );
        assert_eq!(store.sync_cursor("p").await.unwrap(), 1);
    }
    #[test]
    fn mutations_require_origin_and_header() {
        let mut h = HeaderMap::new();
        h.insert("host", "localhost:7420".parse().unwrap());
        h.insert("origin", "http://localhost:7420".parse().unwrap());
        assert!(!allowed(&h));
        h.insert("x-kg-sync", "1".parse().unwrap());
        assert!(allowed(&h));
        h.insert("origin", "https://elsewhere.test".parse().unwrap());
        assert!(!allowed(&h));
    }
}
