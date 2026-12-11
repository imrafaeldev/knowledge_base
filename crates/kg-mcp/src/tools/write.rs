//! Write tools: nodes, relations, reviews, atomic batches, metrics and measurements.

use kg_core::ops::{NewEdge, NewNode, NodePatch};
use kg_core::{KgError, ReviewResult};
use kg_engine::BatchOperation;
use serde_json::{Value, json};

use crate::{Server, arg, body, required, tool, write_props};

pub fn tools() -> Vec<Value> {
    let source = json!({"type": "object", "description": "{kind: code|doc|research|conversation, repo?, path?, lines?: [start, end], url?, reference?}"});
    vec![
        tool(
            "kg_add_node",
            "Creates a node. id defaults to <type>:<slug of title>. Needs title, summary (<= schema.maxSummary) and at least one source.",
            write_props(json!({"id": {"type": "string"}, "type": {"type": "string"}, "title": {"type": "string"}, "summary": {"type": "string"}, "details": {"type": "string"}, "tags": {"type": "array", "items": {"type": "string"}}, "sources": {"type": "array", "items": source}, "domain": {"type": "string"}, "noDomain": {"type": "boolean"}, "aliases": {"type": "array", "items": {"type": "string"}}, "distinctFrom": {"type": "array", "items": {"type": "string"}}, "note": {"type": "string"}})),
            &["type", "title", "summary", "sources"],
        ),
        tool(
            "kg_update_node",
            "Updates a node. Content changes count as a 'changed' review and make dependents suspect; domain/aliases alone do not.",
            write_props(json!({"id": {"type": "string"}, "title": {"type": "string"}, "summary": {"type": "string"}, "details": {"type": "string"}, "tags": {"type": "array", "items": {"type": "string"}}, "removeTags": {"type": "array", "items": {"type": "string"}}, "sources": {"type": "array", "items": source}, "removeSources": {"type": "array", "items": source}, "domain": {"type": "string"}, "removeDomain": {"type": "boolean"}, "aliases": {"type": "array", "items": {"type": "string"}}, "removeAliases": {"type": "array", "items": {"type": "string"}}, "distinctFrom": {"type": "array", "items": {"type": "string"}}, "note": {"type": "string"}})),
            &["id"],
        ),
        tool(
            "kg_link",
            "Creates or updates an edge from → to. 'description' must say why and how they relate.",
            write_props(json!({"from": {"type": "string"}, "type": {"type": "string"}, "to": {"type": "string"}, "description": {"type": "string"}, "proximity": {"type": "number", "minimum": 0, "maximum": 1}, "sources": {"type": "array", "items": source}, "note": {"type": "string"}})),
            &["from", "type", "to", "description"],
        ),
        tool(
            "kg_revalidate",
            "Records a review of a node or edge: unchanged (consolidates), changed (demotes, dependents become suspect) or invalid (obsolete).",
            write_props(json!({"id": {"type": "string"}, "result": {"type": "string", "enum": ["unchanged", "changed", "invalid"]}, "note": {"type": "string"}})),
            &["id", "result"],
        ),
        tool(
            "kg_record",
            "Atomic batch, all or nothing: validates every operation and writes once, or returns ALL errors with their path (operations[3].sources[0]). ops: {op: create_node (with optional ref '$name'), update_node, link, revalidate, ...fields of the single tools}; ids accept '$name' refs. Up to 100 operations; a created node must end the batch with a relation or carry 'isolatedAllowed' (the reason). Each op may set its own 'task', 'note' and 'secretConfirmed' (which covers only that op). 'simulate' validates without writing.",
            {
                let mut props = write_props(json!({"operations": {"type": "array", "items": {"type": "object"}, "minItems": 1, "maxItems": kg_engine::MAX_OPERATIONS}, "simulate": {"type": "boolean"}, "note": {"type": "string"}}));
                props.as_object_mut().expect("object").remove("secretConfirmed");
                props
            },
            &["operations"],
        ),
        tool(
            "kg_nothing_to_record",
            "Declares that this session left no new knowledge (the graph does not change). 'reason' is required (<= 280 chars).",
            json!({"reason": {"type": "string"}, "host": {"type": "string"}, "session": {"type": "string"}, "by": {"type": "string"}}),
            &["reason"],
        ),
        tool(
            "kg_metrics",
            "Metric catalog every measurement draws from: 'list', or 'add' one (id in kebab-case, name, unit, direction). An id already declared or an invalid metric is refused and nothing changes.",
            json!({"action": {"type": "string", "enum": ["list", "add"]}, "id": {"type": "string"}, "name": {"type": "string"}, "unit": {"type": "string"}, "direction": {"type": "string", "enum": ["lower-better", "higher-better"]}}),
            &["action"],
        ),
        tool(
            "kg_measure",
            "Records a measurement on a node: a number with a metric of the catalog, the node measured ('target', default the node itself), the ISO date 'at', the environment and a source. Same metric, target, date, environment and conditions: the value is corrected. Does not review the node. Use it for durations, counts and rates you measured.",
            {
                let mut props = write_props(json!({"node": {"type": "string"}, "metric": {"type": "string"}, "value": {"type": "number"}, "at": {"type": "string"}, "environment": {"type": "string"}, "target": {"type": "string"}, "unit": {"type": "string"}, "conditions": {"type": "object", "additionalProperties": {"type": "string"}}, "note": {"type": "string"},
                    "source": {"description": "source object or its short form: conversation:<ref> for the agent's own benchmarks", "type": ["object", "string"]}}));
                props.as_object_mut().expect("object").remove("task");
                props
            },
            &["node", "metric", "value", "at", "environment", "source"],
        ),
    ]
}

/// Runs one of this area's tools; `None` when `name` is not one of them.
pub async fn call(server: &Server, p: &str, name: &str, args: &Value) -> Option<Result<Value, KgError>> {
    let kg = &server.kg;
    let r = async {
        Ok::<Option<Value>, KgError>(Some(match name {
                "kg_add_node" => {
                    let meta = server.meta(args)?;
                    json!(kg.add_node_with_report(p, body::<NewNode>(args)?, &meta).await?)
                }
                "kg_update_node" => {
                    let meta = server.meta(args)?;
                    let id: String = required(args, "id")?;
                    let mut b = args.clone();
                    b.as_object_mut().map(|o| o.remove("id"));
                    json!(kg.update_node(p, &id, body::<NodePatch>(&b)?, &meta).await?)
                }
                "kg_link" => {
                    let meta = server.meta(args)?;
                    json!(kg.link(p, body::<NewEdge>(args)?, &meta).await?)
                }
                "kg_revalidate" => {
                    let meta = server.meta(args)?;
                    let id: String = required(args, "id")?;
                    let result: ReviewResult = required(args, "result")?;
                    json!(kg.revalidate(p, &id, result, &meta).await?)
                }
                "kg_record" => {
                    let meta = server.meta(args)?;
                    let raw: Vec<Value> = required(args, "operations")?;
                    let mut ops = Vec::with_capacity(raw.len());
                    let mut errors = Vec::new();
                    for (i, v) in raw.into_iter().enumerate() {
                        match serde_json::from_value::<BatchOperation>(v) {
                            Ok(op) => ops.push(op),
                            Err(e) => errors.push(KgError::invalid(e.to_string()).at(format!("operations[{i}]"))),
                        }
                    }
                    if !errors.is_empty() {
                        return Ok(Some(json!({"errors": errors})));
                    }
                    match kg.record(p, ops, &meta, arg(args, "simulate")?.unwrap_or(false)).await {
                        Ok(out) => json!(out),
                        Err(batch) => json!({"errors": batch.errors}),
                    }
                }
                "kg_nothing_to_record" => {
                    let reason: String = required(args, "reason")?;
                    json!(
                        kg
                            .nothing_to_record(
                                p,
                                &reason,
                                arg::<String>(args, "by")?.or_else(|| server.env.agent.clone()),
                                arg(args, "host")?,
                                arg::<String>(args, "session")?.or_else(|| server.env.session.clone()),
                            )
                            .await?
                    )
                }
                "kg_metrics" => match required::<String>(args, "action")?.as_str() {
                    "list" => json!({"metrics": kg.metrics(p).await?}),
                    "add" => {
                        let metric = kg_core::measurements::Metric {
                            id: required(args, "id")?,
                            name: required(args, "name")?,
                            unit: required(args, "unit")?,
                            direction: required(args, "direction")?,
                        };
                        json!({"metrics": kg.add_metric(p, metric).await?})
                    }
                    other => {
                        return Err(KgError::invalid(format!("unknown action: {other:?} (list, add)")).at("action"));
                    }
                },
                "kg_measure" => {
                    let meta = server.meta(args)?;
                    json!(kg.measure(p, body(args)?, &meta).await?)
                }
            _ => return Ok(None),
        }))
    }
    .await;
    let r = r.transpose();
    if let Some(Ok(_)) = &r {
        if matches!(name, "kg_add_node" | "kg_update_node" | "kg_link" | "kg_revalidate" | "kg_record" | "kg_measure") {
            let mut ids = Vec::new();
            cited(args, &mut ids);
            ids.sort();
            ids.dedup();
            // best effort: counts as "used" only what this session had read (see record_used)
            kg.record_used(p, &ids, server.env.session.as_deref()).await;
        }
    }
    r
}

/// Ids a write refers to (`id`, `from`, `to`, `node`, `target`, also inside `operations`).
fn cited(args: &Value, out: &mut Vec<String>) {
    for key in ["id", "from", "to", "node", "target"] {
        if let Some(Value::String(id)) = args.get(key) {
            if !id.starts_with('$') {
                out.push(id.clone());
            }
        }
    }
    if let Some(Value::Array(ops)) = args.get("operations") {
        ops.iter().for_each(|o| cited(o, out));
    }
}
