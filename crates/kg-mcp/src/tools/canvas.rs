//! Canvas tools: DSL documents, revisions, diff and search.

use kg_core::KgError;
use serde_json::{Value, json};

use kg_engine::response::ReadOptions;

use crate::{Server, arg, conditional_props, economy_props, merge, page_props, required, strings, tool, write_props};

pub fn tools() -> Vec<Value> {
    vec![
        tool(
            "canvas_list",
            "Canvases filtrados por nó citado e tags. Leitura econômica: fields, format, maxChars e páginas por limit/cursor.",
            merge(merge(json!({"node": {"type": "string"}, "tag": {"oneOf": [{"type": "string"}, {"type": "array", "items": {"type": "string"}}]}}), economy_props()), page_props()),
            &[],
        ),
        tool(
            "canvas_get",
            "Um canvas ou só as seções pedidas; 'revision' lê uma revisão anterior. Toda resposta traz o 'etag': passe-o em 'ifNoneMatch' ao reler (devolve só {unchanged: true, etag, revision} se nada mudou). Leitura econômica: fields, format e maxChars.",
            merge(merge(json!({"id": {"type": "string"}, "revision": {"type": "integer"}, "section": {"oneOf": [{"type": "string"}, {"type": "array", "items": {"type": "string"}}]}}), economy_props()), conditional_props()),
            &["id"],
        ),
        tool(
            "canvas_validate",
            "Validates a canvas document without writing: errors carry code, path and hint; warnings come back. 'strict' turns editorial warnings into an error.",
            json!({"document": {"type": "object"}, "strict": {"type": "boolean"}, "id": {"type": "string"}, "secretConfirmed": {"type": "boolean"}}),
            &["document"],
        ),
        tool(
            "canvas_create",
            "Cria um canvas a partir da DSL JSON (nunca HTML/CSS/JS), ligado aos nós do grafo em 'nodes'. O id padrão é o slug do título. 'sources' e 'nodes' somam-se aos do documento. Os erros vêm com code, path e hint.",
            write_props(json!({"document": {"type": "object"}, "id": {"type": "string"}, "sources": {"type": "array", "items": {"anyOf": [{"type": "string"}, {"type": "object"}]}, "description": "codigo:<repo>:<caminho>[:N-M] | doc:<caminho|url>[:N-M] | pesquisa:<url|ref> | conversa:<ref>, ou o objeto da fonte"}, "nodes": {"type": "array", "items": {"type": "string"}, "description": "ids de nós do grafo que o canvas cita"}, "note": {"type": "string"}, "secretConfirmed": {"type": "boolean"}})),
            &["document"],
        ),
        tool(
            "canvas_update",
            "Patches top fields of a canvas (each replaced whole; null removes) if it is still at 'revision'. 'review' re-links nodes and sources without other changes.",
            write_props(json!({"id": {"type": "string"}, "patch": {"type": "object"}, "revision": {"type": "integer"}, "review": {"type": "boolean"},
                               "note": {"type": "string"}, "secretConfirmed": {"type": "boolean"}})),
            &["id", "revision"],
        ),
        tool("canvas_remove", "Removes a canvas (and its revision snapshots) if it is still at 'revision'.", write_props(json!({"id": {"type": "string"}, "revision": {"type": "integer"}})), &["id", "revision"]),
        tool("canvas_diff", "Structural diff between two revisions of a canvas (default: previous → current).", json!({"id": {"type": "string"}, "from": {"type": "integer"}, "to": {"type": "integer"}}), &["id"]),
        tool(
            "canvas_open",
            "URL do canvas no visualizador local, já na seção ('section') ou em foco ('focus', uma seção por vez). Garante que o visualizador está servindo (inicia `kg serve` numa porta local se preciso) e que ele conhece o projeto. 'profile' guided/guiado equivale a focus.",
            json!({"id": {"type": "string"}, "port": {"type": "integer", "description": "porta local do visualizador (padrão: a do KG_APP_URL ou 7420)"}, "section": {"type": "string"}, "focus": {"type": "boolean"}, "profile": {"type": "string", "enum": ["guided", "guiado"], "description": "legado: guiado abre em foco"}}),
            &["id"],
        ),
        tool("canvas_search", "Lexical search over canvases.", json!({"query": {"type": "string"}, "limit": {"type": "integer"}}), &["query"]),
        tool("canvas_generate", "Generate validated canvas blocks without writing.", json!({
            "generator": {"type": "string", "enum": ["nos", "relacoes", "dados", "linha-tempo-tarefa", "modelo"]},
            "nodes": {"type": "array", "items": {"type": "string"}}, "node": {"type": "string"},
            "depth": {"type": "integer"}, "columns": {"type": "array"}, "rows": {"type": "array"},
            "chart": {"type": "string"}, "task": {"type": "string"}, "canvas": {"type": "string"},
            "prefix": {"type": "string"}, "title": {"type": "string"}, "unit": {"type": "string"},
            "sources": {"type": "array"}, "provenance": {"type": "string"}, "cards": {"type": "boolean"}
        }), &["generator"]),
        tool("canvas_deep", "Progress of a deep documentation collection: pages, stages, coverage, open findings and what blocks the review.", json!({"id": {"type": "string"}}), &["id"]),
        tool("canvas_export", "Export a canvas or section as Markdown.", json!({"id": {"type": "string"},
            "format": {"type": "string"}, "section": {"type": "string"}, "baseUrl": {"type": "string"}}), &["id"]),
    ]
}

/// Runs one of this area's tools; `None` when `name` is not one of them.
pub async fn call(server: &Server, p: &str, name: &str, args: &Value) -> Option<Result<Value, KgError>> {
    let kg = &server.kg;
    let r = async {
        Ok::<Option<Value>, KgError>(Some(match name {
                "canvas_list" => {
                    let node: Option<String> = arg(args, "node")?;
                    let read = ReadOptions::from_args(args)?;
                    kg.read_canvas_list(p, node.as_deref(), &string_list(args, "tag")?, &read).await?
                },
                "canvas_get" => {
                    let id: String = required(args, "id")?;
                    let read = ReadOptions::from_args(args)?;
                    kg.read_canvas(p, &id, arg(args, "revision")?, &string_list(args, "section")?, &read, server.env.session.as_deref()).await?
                }
                "canvas_validate" => {
                    let doc: Value = required(args, "document")?;
                    let id: Option<String> = arg(args, "id")?;
                    let warnings = kg.canvas_validate(p, &doc, arg(args, "strict")?.unwrap_or(false), id.as_deref(), arg(args, "secretConfirmed")?.unwrap_or(false)).await?;
                    json!({"valid": true, "warnings": warnings})
                }
                "canvas_create" => {
                    let meta = server.meta(args)?;
                    let doc: Value = required(args, "document")?;
                    let id: Option<String> = arg(args, "id")?;
                    let sources: Vec<Value> = arg(args, "sources")?.unwrap_or_default();
                    let nodes = strings(args, "nodes")?;
                    let w = kg.canvas_create_with(p, &doc, id.as_deref(), &meta, arg(args, "secretConfirmed")?.unwrap_or(false), &sources, &nodes).await?;
                    json!({"id": w.canvas["id"], "revision": w.canvas["revisao"], "warnings": w.warnings, "url": server.canvas_url(p, w.canvas["id"].as_str().unwrap_or_default())})
                }
                "canvas_update" => {
                    let meta = server.meta(args)?;
                    let id: String = required(args, "id")?;
                    let patch: Value = arg(args, "patch")?.unwrap_or_else(|| json!({}));
                    let w = kg
                        .canvas_update(p, &id, &patch, arg(args, "revision")?, arg(args, "review")?.unwrap_or(false), &meta, arg(args, "secretConfirmed")?.unwrap_or(false))
                        .await?;
                    json!({"id": id, "revision": w.canvas["revisao"], "changed": w.changed, "warnings": w.warnings})
                }
                "canvas_remove" => {
                    let meta = server.meta(args)?;
                    let doc = kg.canvas_remove(p, &required::<String>(args, "id")?, arg(args, "revision")?, &meta).await?;
                    json!({"removed": doc["id"], "revision": doc["revisao"]})
                }
                "canvas_diff" => kg.canvas_diff(p, &required::<String>(args, "id")?, arg(args, "from")?, arg(args, "to")?).await?,
                "canvas_open" => {
                    let id: String = required(args, "id")?;
                    let port: Option<u16> = arg(args, "port")?;
                    let base = match port {
                        Some(port) => format!("http://127.0.0.1:{port}"),
                        None => server.app_base(),
                    };
                    let section: Option<String> = arg(args, "section")?;
                    let profile: Option<String> = arg(args, "profile")?;
                    // `focus` wins; the legacy `profile` guided only fills in when it is absent
                    let focus = arg::<bool>(args, "focus")?
                        .unwrap_or_else(|| matches!(profile.as_deref(), Some("guided" | "guiado")));
                    kg.open_canvas(p, &id, &base, section.as_deref(), focus).await?
                }
                "canvas_search" => json!(kg.canvas_search(p, &required::<String>(args, "query")?, arg(args, "limit")?.unwrap_or(10)).await?),
                "canvas_generate" => {
                    let mut params = args.clone();
                    if let Some(object) = params.as_object_mut() {
                        object.remove("project");
                    }
                    kg.canvas_generate(p, &params).await?
                },
                "canvas_deep" => kg.canvas_deep(p, &required::<String>(args, "id")?).await?,
                "canvas_export" => {
                    let id: String = required(args, "id")?;
                    let format: String = arg(args, "format")?.unwrap_or_else(|| "md".into());
                    let section: Option<String> = arg(args, "section")?;
                    let base_url: Option<String> = arg(args, "baseUrl")?;
                    kg.canvas_export(p, &id, &format, section.as_deref(), base_url.as_deref()).await?
                },
            _ => return Ok(None),
        }))
    }
    .await;
    r.transpose()
}

fn string_list(args: &Value, name: &str) -> Result<Vec<String>, KgError> {
    match args.get(name) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::String(value)) => Ok(vec![value.clone()]),
        Some(Value::Array(values)) => values.iter().map(|v| v.as_str().map(str::to_string)
            .ok_or_else(|| KgError::invalid("expected a string").at(name))).collect(),
        _ => Err(KgError::invalid("expected a string or an array of strings").at(name)),
    }
}
