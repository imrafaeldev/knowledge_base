//! Curation and upkeep tools: merge, retype, synonyms and mechanical maintenance.

use kg_core::KgError;
use serde_json::{Value, json};

use crate::{Server, arg, required, tool, write_props};

pub fn tools() -> Vec<Value> {
    vec![
        tool(
            "kg_merge",
            "Merges a duplicate into the node kept: relations move (duplicates merge), aliases/tags/sources unite, the absorbed node becomes obsolete with a 'replaces' edge.",
            write_props(json!({"keep": {"type": "string"}, "absorb": {"type": "string"}, "note": {"type": "string"}})),
            &["keep", "absorb"],
        ),
        tool(
            "kg_retype",
            "Changes a relation's type keeping its lifecycle and history (the edge id follows the new type).",
            write_props(json!({"id": {"type": "string", "description": "edge id from|type|to"}, "newType": {"type": "string"}, "note": {"type": "string"}})),
            &["id", "newType"],
        ),
        tool(
            "kg_synonyms",
            "Synonym groups used by search: list, add (2-12 one-word terms) or remove (the group containing group[0]).",
            json!({"action": {"type": "string", "enum": ["list", "add", "remove"]}, "group": {"type": "array", "items": {"type": "string"}}}),
            &["action"],
        ),
        tool(
            "kg_maintenance",
            "Mechanical upkeep: persists expired statuses, verifies local sources (changed/removed → suspect, moved lines updated), validates, and marks canvases outdated (source or node changed, node removed or merged). Com 'inferDomains', só classifica os nós elegíveis num lote à parte; 'findDuplicates' acrescenta os pares prováveis de nós duplicados (do mais parecido, a partir de 'threshold'); 'synonyms' só propõe grupos de sinônimos minerados dos apelidos (leitura: nada é gravado); 'inferPhases' infere a fase das Changes pela menção '(F<n> <nome>)' na motivação, sem adivinhar nem sobrescrever (simulação, salvo 'apply'). 'simulate' só relata.",
            json!({"simulate": {"type": "boolean"}, "by": {"type": "string"}, "inferDomains": {"type": "boolean"}, "findDuplicates": {"type": "boolean"}, "synonyms": {"type": "boolean"}, "inferPhases": {"type": "boolean"}, "apply": {"type": "boolean", "description": "com inferPhases: grava as fases inferidas"}, "threshold": {"type": "number", "description": "similaridade mínima dos pares de duplicatas (padrão 0.75)"}}),
            &[],
        ),
    ]
}

/// Runs one of this area's tools; `None` when `name` is not one of them.
pub async fn call(server: &Server, p: &str, name: &str, args: &Value) -> Option<Result<Value, KgError>> {
    let kg = &server.kg;
    let r = async {
        Ok::<Option<Value>, KgError>(Some(match name {
                "kg_merge" => {
                    let meta = server.meta(args)?;
                    json!(kg.merge(p, &required::<String>(args, "keep")?, &required::<String>(args, "absorb")?, &meta).await?)
                }
                "kg_retype" => {
                    let meta = server.meta(args)?;
                    json!(kg.retype(p, &required::<String>(args, "id")?, &required::<String>(args, "newType")?, &meta).await?)
                }
                "kg_synonyms" => {
                    let group: Vec<String> = arg(args, "group")?.unwrap_or_default();
                    kg.synonyms(p, &required::<String>(args, "action")?, &group).await?
                }
                "kg_maintenance" => {
                    let by = arg::<String>(args, "by")?.or_else(|| server.env.agent.clone());
                    let simulate = arg(args, "simulate")?.unwrap_or(false);
                    if arg(args, "synonyms")?.unwrap_or(false) {
                        return Ok(Some(json!({"suggestedSynonyms": kg.mine_synonyms(p).await?})));
                    }
                    if arg(args, "inferPhases")?.unwrap_or(false) {
                        let meta = kg_engine::WriteMeta {
                            by: by.clone().or_else(|| Some("kg-maintenance".into())),
                            session: server.env.session.clone(),
                            ..Default::default()
                        };
                        return Ok(Some(kg.infer_phases(p, &meta, arg(args, "apply")?.unwrap_or(false)).await?));
                    }
                    if arg(args, "inferDomains")?.unwrap_or(false) {
                        return Ok(Some(json!(kg.infer_domains(p, by, simulate).await?)));
                    }
                    let mut report = kg.maintenance(p, by.clone(), simulate).await?;
                    if arg(args, "findDuplicates")?.unwrap_or(false) {
                        let threshold = arg(args, "threshold")?.unwrap_or(kg_core::similarity::READ_THRESHOLD);
                        report["duplicates"] = json!(kg.duplicate_pairs_at(p, threshold).await?);
                    }
                    report["canvases"] = kg.canvas_verify(p, by, simulate).await?;
                    report
                }
            _ => return Ok(None),
        }))
    }
    .await;
    r.transpose()
}
