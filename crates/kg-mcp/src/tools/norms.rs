//! MCP tools of the normative domain: specs, Change lifecycle, presentation, impact, conflicts and conformance.

use kg_core::KgError;
use kg_core::norms::conformance;
use kg_engine::WriteMeta;
use kg_engine::changes::{ChangeInput, ReadOptions};
use serde_json::{Value, json};

use crate::{Server, arg, required, tool, write_props};

fn id() -> Value {
    json!({"type": "string", "description": "Change id"})
}

fn rev() -> Value {
    json!({"type": "integer", "description": "expected normative revision (the current one)"})
}

fn human(mut v: Value) -> Value {
    v["approvedBy"] =
        json!({"type": "string", "description": "name of the PERSON who decided (never an agent)"});
    v["confirmation"] =
        json!({"type": "string", "description": "their answer, copied from the conversation"});
    v
}

fn confirmed(mut v: Value) -> Value {
    v["secretConfirmed"] = json!({"type": "boolean", "description": "only with the client's explicit yes to THIS secret"});
    v
}

fn evidence() -> Value {
    json!({
        "type": "object",
        "description": "proof of ONE scenario. teste: comando, ambiente, resultado and fontes (or commit). inspecao: justificativa, ambiente, resultado and fontes. excecao: justificativa and human approval (aprovadoPor, confirmacao). What did not run is not evidence.",
        "properties": {
            "cenario": {"type": "string", "description": "<capability>#<requirement>#<scenario> of this revision"},
            "tipo": {"type": "string", "enum": ["teste", "inspecao", "excecao"]},
            "resultado": {"type": "string", "enum": ["aprovado", "falhou"]},
            "ambiente": {"type": "string", "description": "e.g. local, ci"},
            "comando": {"type": "string"}, "saida": {"type": "string"}, "justificativa": {"type": "string"}, "commit": {"type": "string"},
            "tarefa": {"type": "string"}, "aprovadoPor": {"type": "string"}, "confirmacao": {"type": "string"},
            "fontes": {"type": "array", "items": {"type": "string"}, "description": "existing files: a path relative to the workspace, codigo:<repo>:<path>[:N-M] or doc:<path>"},
        },
        "required": ["cenario", "tipo"],
    })
}

pub fn tools() -> Vec<Value> {
    let contract = json!({"anyOf": [{"type": "string"}, {"type": "object"}], "description": "TOON or JSON: {id, titulo, motivacao?, objetivo, escopo[], naoObjetivos[], design, dependencias?[], fase?: {id, nome?}, decisoes[{id, titulo, texto}], deltas[{id, capacidade, operacao: adicionar|modificar|remover|renomear, requisito, nome?, novoNome?, motivo?, conteudo?: {enunciado with SHALL|MUST|DEVE, cenarios[{id, nome, passos[\"WHEN ...\", \"THEN ...\"]}], nos?, fontes?, depende?}}], tarefas[{id, titulo, descricao?, obrigatoria?, depende?[], escopo?[], cenarios?[], criterios?[]}]}"});
    let classifications = json!({"type": "object", "description": "{task: {criterios 0-3 (risco, ambiguidade, alcance, concorrencia, criticidade, testabilidade) or nivel, justificativa}}"});
    vec![
        tool("kg_spec_list", "Current capabilities (specs) with purpose, requirements and who holds the authority.", json!({}), &[]),
        tool(
            "kg_spec_get",
            "A capability spec, or with 'requirement' one requirement with traceability and history; 'format' toon returns the TOON text.",
            json!({"capability": {"type": "string", "description": "<area>/<capability>"}, "requirement": {"type": "string"}, "format": {"type": "string", "enum": ["json", "toon"]}}),
            &["capability"],
        ),
        tool("kg_change_list", "Changes with revision, progress, presentation, phase and blocking conflicts; 'state' (a state or a list) filters.", json!({"state": {"anyOf": [{"type": "string"}, {"type": "array", "items": {"type": "string"}}]}}), &[]),
        tool(
            "kg_change_get",
            "Reads a Change whole (compact), by 'sections' (motivacao, objetivo, escopo, naoObjetivos, design, dependencias, decisoes, deltas, tarefas, estado, progresso, aprovacao, verificacao, consolidacao, evidencias, historico) or by 'items' (delta:<id>, requisito:<cap>#<req>, cenario:<cap>#<req>#<scn>, tarefa:<id>, decisao:<id>); 'revision' reads the history; 'format' toon returns TOON.",
            json!({"id": {"type": "string"}, "sections": {"anyOf": [{"type": "string"}, {"type": "array", "items": {"type": "string"}}]},
                   "items": {"anyOf": [{"type": "string"}, {"type": "array", "items": {"type": "string"}}]},
                   "revision": {"type": "integer"}, "format": {"type": "string", "enum": ["json", "toon"]}}),
            &["id"],
        ),
        tool(
            "kg_change_create",
            "Creates a Change (state rascunho) and its canvas. Errors carry code, path and hint for every invalid field.",
            confirmed(write_props(
                json!({"contract": contract, "classifications": classifications, "canvas": {"type": "object"}, "simulate": {"type": "boolean"}}),
            )),
            &["contract"],
        ),
        tool(
            "kg_change_revise",
            "Publishes a new contract revision from the current one (a stale revision returns the diff). A semantic change invalidates approval and verification.",
            confirmed(write_props(
                json!({"id": id(), "revision": rev(), "contract": contract, "classifications": classifications, "canvas": {"type": "object"}, "note": {"type": "string"}}),
            )),
            &["id", "revision", "contract"],
        ),
        tool(
            "kg_change_canvas",
            "Published canvas (references), or with resolved=true (content from the contract, state and specs).",
            json!({"id": id(), "revision": {"type": "integer"}, "resolved": {"type": "boolean"}}),
            &["id"],
        ),
        tool(
            "kg_change_publish_canvas",
            "Publishes the presentation of the current revision: a 'narrative' (explanatory blocks), your own 'canvas', or nothing to regenerate. Replacing a current canvas requires 'canvasBase'. Keeps the semantics.",
            confirmed(write_props(
                json!({"id": id(), "revision": rev(), "canvas": {"type": "object"}, "narrative": {"type": "array", "items": {"type": "object"}}, "canvasBase": {"type": "string"}}),
            )),
            &["id", "revision"],
        ),
        tool(
            "kg_change_diff",
            "Semantic differences between revisions of a Change (default: previous → current).",
            json!({"id": id(), "from": {"type": "integer"}, "to": {"type": "integer"}}),
            &["id"],
        ),
        tool(
            "kg_change_validate",
            "What is missing to propose or approve: problems with paths, conflicts and presentation.",
            json!({"id": id()}),
            &["id"],
        ),
        tool(
            "kg_change_simulate",
            "How the specs would look if the Change were archived now (writes nothing).",
            json!({"id": id()}),
            &["id"],
        ),
        tool(
            "kg_change_impact",
            "Impact of the revision: entities with path and degree (direto, transitivo, inferido, desconhecido), files and gaps.",
            json!({"id": id(), "depth": {"type": "integer"}}),
            &["id"],
        ),
        tool(
            "kg_change_conflicts",
            "Conflicts with the baseline and between active Changes; 'bloqueia' keeps it from moving on.",
            json!({"id": id()}),
            &["id"],
        ),
        tool(
            "kg_change_resolve",
            "Resolves a conflict between Changes saying which goes first (with justification and actor).",
            confirmed(human(write_props(
                json!({"id": id(), "conflict": {"type": "string"}, "precedent": {"type": "string"}, "justification": {"type": "string"}}),
            ))),
            &["id", "conflict", "precedent", "justification"],
        ),
        tool(
            "kg_change_rebase",
            "Explicit rebase: resolutions = {delta: {acao: manter|substituir|descartar, justificativa, delta?}} for each divergent delta. Requires a new approval.",
            confirmed(write_props(
                json!({"id": id(), "revision": rev(), "resolutions": {"type": "object"}, "canvas": {"type": "object"}}),
            )),
            &["id", "revision", "resolutions"],
        ),
        tool(
            "kg_change_propose",
            "Moves to 'proposta' when the contract, classification and canvas are complete.",
            write_props(json!({"id": id(), "revision": rev()})),
            &["id", "revision"],
        ),
        tool(
            "kg_change_approve",
            "Records the HUMAN approval of the revision, obtained in the conversation. Only call it after a clear yes from the person; the agent does not approve.",
            confirmed(human(write_props(json!({"id": id(), "revision": rev()})))),
            &["id", "revision", "approvedBy", "confirmation"],
        ),
        tool(
            "kg_change_start",
            "Starts implementing the approved revision (requires archived dependencies and no blocking conflict).",
            write_props(json!({"id": id(), "revision": rev()})),
            &["id", "revision"],
        ),
        tool(
            "kg_change_task",
            "Progress of a task (keeps the revision).",
            confirmed(write_props(
                json!({"id": id(), "taskId": {"type": "string"}, "status": {"type": "string", "enum": ["pendente", "em-andamento", "concluida", "bloqueada", "falhou"]}, "revision": rev(), "note": {"type": "string"}}),
            )),
            &["id", "taskId", "status", "revision"],
        ),
        tool(
            "kg_change_classify",
            "Changes a task's level before execution, with a reason; a level chosen by the user only changes with approvedBy and confirmation.",
            human(write_props(
                json!({"id": id(), "taskId": {"type": "string"}, "level": {"type": "string", "enum": ["simples", "medio", "alto", "complexo"]}, "reason": {"type": "string"}, "revision": rev()}),
            )),
            &["id", "taskId", "level", "reason", "revision"],
        ),
        tool(
            "kg_change_evidence",
            "Records the evidence of one scenario for the current revision.",
            confirmed(write_props(
                json!({"id": id(), "revision": rev(), "evidence": evidence()}),
            )),
            &["id", "revision", "evidence"],
        ),
        tool(
            "kg_change_verify",
            "Evaluates the conformance matrix; only verified with every task done and every scenario proved.",
            write_props(json!({"id": id(), "revision": rev()})),
            &["id", "revision"],
        ),
        tool(
            "kg_change_archive",
            "Consolidates the deltas into the specs (one transaction); repeating it changes nothing.",
            write_props(json!({"id": id(), "revision": rev()})),
            &["id"],
        ),
        tool(
            "kg_change_cancel",
            "Cancels the Change keeping its history (reason required).",
            confirmed(write_props(
                json!({"id": id(), "reason": {"type": "string"}}),
            )),
            &["id", "reason"],
        ),
        tool(
            "kg_change_phase",
            "Sets (or removes, with null) the planning phase {id: F<n>, nome?}; keeps the revision and the approval.",
            write_props(json!({"id": id(), "phase": {"type": ["object", "string", "null"]}})),
            &["id", "phase"],
        ),
        tool(
            "kg_change_conformance",
            "Traceability and conformance matrix of the current revision.",
            json!({"id": id()}),
            &["id"],
        ),
        tool(
            "kg_drift",
            "Divergences between the current specs and the sources linked to them (reports only; the specs never change). With 'record', keeps the report in the project.",
            write_props(json!({"record": {"type": "boolean"}})),
            &[],
        ),
    ]
}

/// `format`: json (default) or toon.
fn toon_format(args: &Value) -> Result<bool, KgError> {
    match arg::<String>(args, "format")?.as_deref() {
        None | Some("json") => Ok(false),
        Some("toon") => Ok(true),
        Some(_) => Err(KgError::new("ARGUMENTO_INVALIDO", "format must be json or toon").at("format")),
    }
}

/// A string or a list of strings under the first of `names` that is present.
fn string_list(args: &Value, names: &[&str]) -> Result<Vec<String>, KgError> {
    for n in names {
        match args.get(*n) {
            None | Some(Value::Null) => {}
            Some(Value::String(s)) => return Ok(vec![s.clone()]),
            Some(v) => return serde_json::from_value(v.clone()).map_err(|_| KgError::invalid(format!("'{n}' must be text or a list of texts")).at(*n)),
        }
    }
    Ok(vec![])
}

fn split(r: Result<Result<Value, KgError>, KgError>) -> Result<Value, KgError> {
    r?
}

/// Runs a Change tool; `None` when `name` is not one of them.
pub async fn call(server: &Server, p: &str, name: &str, args: &Value) -> Option<Result<Value, KgError>> {
    let kg = &server.kg;
    let r = async {
        let secret: bool = arg(args, "secretConfirmed")?.unwrap_or(false);
        let revision: Option<i64> = arg(args, "revision")?;
        let input = || -> Result<ChangeInput, KgError> {
            Ok(ChangeInput {
                contract: args.get("contract").cloned().unwrap_or(Value::Null),
                canvas: arg(args, "canvas")?,
                classifications: args.get("classifications").cloned().unwrap_or(Value::Null),
                note: arg(args, "note")?,
            })
        };
        Ok(Some(match name {
                "kg_spec_list" => kg.spec_index(p).await?,
                "kg_spec_get" => {
                    let requirement: Option<String> = arg(args, "requirement")?;
                    kg.spec_view(p, &required::<String>(args, "capability")?, requirement.as_deref(), toon_format(args)?).await?
                }
                "kg_change_list" => json!(kg.changes_index(p, &string_list(args, &["state"])?).await?),
                "kg_change_get" => {
                    let opts = ReadOptions {
                        id: required(args, "id")?,
                        sections: string_list(args, &["sections", "section", "secoes", "secao"])?,
                        items: string_list(args, &["items", "itens"])?,
                        revision: arg(args, "revision")?,
                        toon: toon_format(args)?,
                    };
                    kg.change_read(p, &opts).await?
                }
            "kg_change_create" => {
                let i = input()?;
                let simulate = arg(args, "simulate")?.unwrap_or(false);
                kg.changes_write(p, &server.meta(args)?, secret, |tx| tx.create(&i, simulate)).await?
            }
            "kg_change_revise" => {
                let (cid, i) = (required::<String>(args, "id")?, input()?);
                kg.changes_write(p, &server.meta(args)?, secret, |tx| tx.revise(&cid, &i, revision)).await?
            }
            "kg_change_canvas" => {
                let cid: String = required(args, "id")?;
                if let Some(r) = arg::<i64>(args, "revision")? {
                    json!({"id": cid, "revision": r, "canvas": kg.change_revision(p, &cid, r).await?["canvas"]})
                } else if arg(args, "resolved")?.unwrap_or(false) {
                    kg.changes_read(p, |tx| tx.resolved_canvas(&cid)).await?
                } else {
                    kg.changes_read(p, |tx| {
                        let c = tx.read_change(&cid)?;
                        Ok(json!({"summary": kg_engine::changes::summary(&c, &[]), "canvas": c["canvas"]}))
                    })
                    .await?
                }
            }
            "kg_change_publish_canvas" => {
                let cid: String = required(args, "id")?;
                let canvas: Option<Value> = arg(args, "canvas")?;
                let narrative: Option<Value> = arg(args, "narrative")?;
                let base: Option<String> = arg(args, "canvasBase")?;
                kg.changes_write(p, &server.meta(args)?, secret, |tx| {
                    tx.publish(&cid, revision, canvas.clone(), narrative.as_ref(), base.clone())
                })
                .await?
            }
            "kg_change_diff" => kg.change_diff(p, &required::<String>(args, "id")?, arg(args, "from")?, arg(args, "to")?).await?,
            "kg_change_validate" => {
                let cid: String = required(args, "id")?;
                kg.changes_read(p, |tx| tx.validate(&cid)).await?
            }
            "kg_change_simulate" => {
                let cid: String = required(args, "id")?;
                kg.changes_read(p, |tx| tx.simulation(&cid)).await?
            }
            "kg_change_impact" => {
                let cid: String = required(args, "id")?;
                let depth = arg(args, "depth")?;
                kg.changes_read(p, |tx| tx.impact(&cid, depth)).await?
            }
            "kg_change_conflicts" => {
                let cid: String = required(args, "id")?;
                kg.changes_read(p, |tx| tx.conflicts(&cid)).await?
            }
            "kg_change_conformance" => {
                let cid: String = required(args, "id")?;
                kg.changes_read(p, |tx| tx.conformance(&cid)).await?
            }
            "kg_drift" => {
                if arg(args, "record")?.unwrap_or(false) {
                    kg.drift_report(p, &server.meta(args)?, true).await?
                } else {
                    kg.drift_report(p, &WriteMeta::default(), false).await?
                }
            }
            "kg_change_resolve" => {
                let cid: String = required(args, "id")?;
                let (conflict, precedent, justification): (String, String, String) = (required(args, "conflict")?, required(args, "precedent")?, required(args, "justification")?);
                let (by, conf): (Option<String>, Option<String>) = (arg(args, "approvedBy")?, arg(args, "confirmation")?);
                kg.changes_write(p, &server.meta(args)?, secret, |tx| tx.resolve_conflict(&cid, &conflict, &precedent, &justification, by.as_deref(), conf.as_deref())).await?
            }
            "kg_change_rebase" => {
                let cid: String = required(args, "id")?;
                let resolutions = args.get("resolutions").cloned().unwrap_or(Value::Null);
                let canvas: Option<Value> = arg(args, "canvas")?;
                kg.changes_write(p, &server.meta(args)?, secret, |tx| tx.rebase(&cid, revision, &resolutions, canvas.clone())).await?
            }
            "kg_change_propose" => {
                let cid: String = required(args, "id")?;
                kg.changes_write(p, &server.meta(args)?, secret, |tx| tx.propose(&cid, revision)).await?
            }
            "kg_change_approve" => {
                let cid: String = required(args, "id")?;
                let (by, conf): (Option<String>, Option<String>) = (arg(args, "approvedBy")?, arg(args, "confirmation")?);
                kg.changes_write(p, &server.meta(args)?, secret, |tx| tx.approve(&cid, revision, by.as_deref(), conf.as_deref())).await?
            }
            "kg_change_start" => {
                let cid: String = required(args, "id")?;
                kg.changes_write(p, &server.meta(args)?, secret, |tx| tx.start(&cid, revision)).await?
            }
            "kg_change_task" => {
                let (cid, tid, status): (String, String, String) = (required(args, "id")?, required(args, "taskId")?, required(args, "status")?);
                let note: Option<String> = arg(args, "note")?;
                kg.changes_write(p, &server.meta(args)?, secret, |tx| tx.update_task(&cid, &tid, &status, revision, note.as_deref())).await?
            }
            "kg_change_classify" => {
                let (cid, tid, level, reason): (String, String, String, String) = (required(args, "id")?, required(args, "taskId")?, required(args, "level")?, required(args, "reason")?);
                let (by, conf): (Option<String>, Option<String>) = (arg(args, "approvedBy")?, arg(args, "confirmation")?);
                kg.changes_write(p, &server.meta(args)?, secret, |tx| tx.reclassify(&cid, &tid, &level, &reason, revision, by.as_deref(), conf.as_deref())).await?
            }
            "kg_change_evidence" => {
                let cid: String = required(args, "id")?;
                let ev: Value = required(args, "evidence")?;
                kg.changes_write(p, &server.meta(args)?, secret, |tx| tx.record_evidence(&cid, revision, &ev, None::<&conformance::Executed>)).await?
            }
            "kg_change_verify" => {
                let cid: String = required(args, "id")?;
                split(kg.changes_write(p, &server.meta(args)?, secret, |tx| tx.verify(&cid, revision)).await)?
            }
            "kg_change_archive" => {
                let cid: String = required(args, "id")?;
                split(kg.changes_write(p, &server.meta(args)?, secret, |tx| tx.archive(&cid, revision)).await)?
            }
            "kg_change_cancel" => {
                let (cid, reason): (String, String) = (required(args, "id")?, required(args, "reason")?);
                kg.changes_write(p, &server.meta(args)?, secret, |tx| tx.cancel(&cid, &reason)).await?
            }
            "kg_change_phase" => {
                let cid: String = required(args, "id")?;
                let phase = args.get("phase").cloned().unwrap_or(Value::Null);
                kg.changes_write(p, &server.meta(args)?, secret, |tx| tx.set_phase(&cid, &phase)).await?
            }
            _ => return Ok::<Option<Value>, KgError>(None),
        }))
    }
    .await;
    match r {
        Ok(None) => None,
        Ok(Some(v)) => Some(Ok(v)),
        Err(e) => Some(Err(e)),
    }
}
