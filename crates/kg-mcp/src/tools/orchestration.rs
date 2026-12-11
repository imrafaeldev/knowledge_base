//! MCP tools of the orchestration: thin adapters over `Kg::orchestrate_*`.

use kg_core::KgError;
use kg_engine::harness::adapters::Adapters;
use kg_engine::harness::texts::Texts;
use kg_engine::harness::{HarnessEnv, HARNESSES};
use kg_engine::orchestration::{DispatchRequest, ReconcileRequest, ResultRequest, LEASE_MINUTES};
use serde_json::{Value, json};

use crate::{Server, arg, required, tool, write_props};

fn id() -> Value {
    json!({"type": "string", "description": "Change id"})
}

fn task() -> Value {
    json!({"type": "string", "description": "task id"})
}

fn harness() -> Value {
    json!({"type": "string", "enum": HARNESSES})
}

fn evidences() -> Value {
    json!({"type": "array", "items": {"type": "object"}, "description": "evidence of the scenarios (see kg_change_evidence)"})
}

pub fn tools() -> Vec<Value> {
    vec![
        tool(
            "kg_orchestrate_plan",
            "Tasks ready to delegate in this harness (DAG, scope, parallelism and profile) and why the others are blocked.",
            json!({"id": id(), "harness": harness()}),
            &["id", "harness"],
        ),
        tool(
            "kg_orchestrate_dispatch",
            "Opens the lease of a ready task and returns the context package and how to delegate.",
            write_props(json!({"id": id(), "taskId": task(), "harness": harness(), "revision": {"type": "integer", "description": "expected normative revision (the current one)"}, "minutes": {"type": "integer", "description": "lease length, 1 to 1440"}})),
            &["id", "taskId", "harness", "revision"],
        ),
        tool(
            "kg_orchestrate_result",
            "End of an attempt: result, cause, evidence, summary and effectiveConfiguration {modelo, esforco, fonte} ONLY from metadata the harness showed (session, usage by model); the requested profile or the agent's own report do not count: send null then.",
            write_props(json!({
                "id": id(), "taskId": task(), "lease": {"type": "string"},
                "result": {"type": "string", "enum": ["concluida", "falhou", "bloqueada"]},
                "cause": {"type": "string", "enum": ["complexidade", "configuracao", "teste", "ambiente", "outro"]},
                "effectiveConfiguration": {"anyOf": [{"type": "object"}, {"type": "null"}]},
                "evidences": evidences(), "summary": {"type": "string"},
                "acceptDivergence": {"type": "object", "description": "{aprovadoPor, confirmacao} of the person who accepts a result that ran with another profile"},
            })),
            &["id", "taskId", "lease", "result"],
        ),
        tool(
            "kg_orchestrate_resume",
            "Resume: marks expired dispatches (or, with assume=true, those of other sessions) for reconciliation. Nothing is redispatched.",
            write_props(json!({"id": id(), "assume": {"type": "boolean"}})),
            &["id"],
        ),
        tool(
            "kg_orchestrate_reconcile",
            "Closes an interrupted dispatch with what you observed in the workspace.",
            write_props(json!({
                "id": id(), "taskId": task(), "decision": {"type": "string", "enum": ["concluida", "refazer"]},
                "observed": {"type": "string"}, "revision": {"type": "integer", "description": "expected normative revision (the current one)"},
                "evidences": evidences(),
            })),
            &["id", "taskId", "decision", "observed", "revision"],
        ),
    ]
}

fn adapters() -> Adapters {
    Adapters::new(HarnessEnv::from_process(), Texts::bundled())
}

/// Runs an orchestration tool; `None` when `name` is not one of them.
pub async fn call(server: &Server, p: &str, name: &str, args: &Value) -> Option<Result<Value, KgError>> {
    if !name.starts_with("kg_orchestrate_") {
        return None;
    }
    let kg = &server.kg;
    let r = async {
        Ok(match name {
            "kg_orchestrate_plan" => {
                let (cid, h): (String, String) = (required(args, "id")?, required(args, "harness")?);
                kg.orchestrate_plan(&adapters(), p, &cid, &h, Some(&server.cwd)).await?
            }
            "kg_orchestrate_dispatch" => {
                let (cid, tid, h): (String, String, String) = (required(args, "id")?, required(args, "taskId")?, required(args, "harness")?);
                let mut req = DispatchRequest::new(&cid, &tid, &h, arg(args, "revision")?);
                req.minutes = arg(args, "minutes")?.unwrap_or(LEASE_MINUTES);
                req.directory = Some(server.cwd.clone());
                kg.orchestrate_dispatch(&adapters(), p, &server.meta(args)?, &req).await?
            }
            "kg_orchestrate_result" => {
                let req = ResultRequest {
                    change: required(args, "id")?,
                    task: required(args, "taskId")?,
                    lease: required(args, "lease")?,
                    status: required(args, "result")?,
                    cause: arg(args, "cause")?,
                    configuration: args.get("effectiveConfiguration").cloned().unwrap_or(Value::Null),
                    evidences: args.get("evidences").cloned().unwrap_or(Value::Null),
                    summary: arg(args, "summary")?,
                    accept_divergence: arg(args, "acceptDivergence")?,
                };
                kg.orchestrate_result(&adapters(), p, &server.meta(args)?, &req).await?
            }
            "kg_orchestrate_resume" => {
                let cid: String = required(args, "id")?;
                kg.orchestrate_resume(p, &server.meta(args)?, &cid, arg(args, "assume")?.unwrap_or(false)).await?
            }
            "kg_orchestrate_reconcile" => {
                let req = ReconcileRequest {
                    change: required(args, "id")?,
                    task: required(args, "taskId")?,
                    decision: required(args, "decision")?,
                    observed: required(args, "observed")?,
                    revision: arg(args, "revision")?,
                    evidences: args.get("evidences").cloned().unwrap_or(Value::Null),
                };
                kg.orchestrate_reconcile(p, &server.meta(args)?, &req).await?
            }
            _ => return Ok::<Option<Value>, KgError>(None),
        })
        .map(Some)
    }
    .await;
    match r {
        Ok(None) => None,
        Ok(Some(v)) => Some(Ok(v)),
        Err(e) => Some(Err(e)),
    }
}
