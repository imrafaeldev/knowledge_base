//! Read tools: briefing, search, node/relations views, journal, health and measurement series.

use kg_core::KgError;
use kg_engine::{NeighborOptions, PendingOptions, SearchOptions};
use kg_engine::response::ReadOptions;
use serde_json::{Value, json};

use crate::{Server, arg, conditional_props, economy_props, merge, page_props, required, strings, tool};

pub fn tools() -> Vec<Value> {
    vec![
        tool("kg_projects", "Lists the projects (root, revision, nodes, edges, canvases, changes, specs) and the default project of this session (what applies when a tool gets no 'project').", json!({}), &[]),
        tool(
            "kg_context",
            "Briefing to start a task in one call: relevant nodes (compact), their relations, 'attention' (expired/suspect: confirm at the source), 'gaps' (terms and files without knowledge) and 'omitted' ids, within 'budget' tokens (default 3000). Give at least one of query, files and task: 'task' adds the nodes tagged task-<id>.",
            json!({"query": {"type": "string"}, "task": {"type": "string", "description": "task id: its nodes (tag task-<id>) join the briefing"}, "files": {"type": "array", "items": {"type": "string"}, "description": "files you will touch: 'repo/path' or a path"}, "budget": {"type": "integer", "minimum": 500, "maximum": 20000}}),
            &[],
        ),
        tool(
            "kg_search",
            "Busca unificada em nós e canvases: relevância por campo, radicais, tolerância a erro de digitação, sinônimos, apelidos, trecho destacado, seções de canvas que casaram e termos que nenhum resultado tem. Sempre devolve o envelope {results, missingTerms, partial, total}. Filtros: natures (node, canvas), types, tags, domains, repos, statuses, authors, task. 'hybrid' soma as associações semânticas e embeddings opcionais; 'auto' só quando a léxica é parcial. Leitura econômica: fields, format, maxChars e páginas por limit/cursor.",
            merge(
                merge(
                    json!({"query": {"type": "string"}, "types": {"type": "array", "items": {"type": "string"}}, "tags": {"type": "array", "items": {"type": "string"}}, "domains": {"type": "array", "items": {"type": "string"}}, "includeObsolete": {"type": "boolean"}, "mode": {"type": "string", "enum": ["lexical", "hybrid", "auto"]},
                           "natures": {"type": "array", "items": {"type": "string", "enum": ["node", "canvas"]}}, "repos": {"type": "array", "items": {"type": "string"}}, "statuses": {"type": "array", "items": {"type": "string", "enum": ["active", "expired", "suspect", "obsolete"]}}, "authors": {"type": "array", "items": {"type": "string"}}, "task": {"type": "string"}}),
                    economy_props(),
                ),
                page_props(),
            ),
            &["query"],
        ),
        tool(
            "kg_show",
            "Nó ou aresta (id from|type|to) completo: fontes, ciclo, proveniência e, no nó, relações. Toda resposta traz o 'etag' do conteúdo gravado: guarde-o e passe em 'ifNoneMatch' ao reler (devolve só {unchanged: true, etag} se nada mudou). Leitura econômica: fields, format e maxChars.",
            merge(merge(json!({"id": {"type": "string"}}), economy_props()), conditional_props()),
            &["id"],
        ),
        tool(
            "kg_neighbors",
            "Nós e arestas até 'depth' saltos (padrão 1, máximo 3). Leitura econômica: fields, format e páginas por limit/cursor (a página traz os nós; as arestas são as entre o centro e eles).",
            merge(merge(json!({"id": {"type": "string"}, "depth": {"type": "integer"}, "relation": {"type": "array", "items": {"type": "string"}, "description": "só arestas destes tipos"}, "minProximity": {"type": "number", "minimum": 0, "maximum": 1}, "includeObsolete": {"type": "boolean"}}), economy_props()), page_props()),
            &["id"],
        ),
        tool(
            "kg_pending",
            "Itens a revisar (vencidos) ou suspeitos, suspeitos primeiro. Leitura econômica: fields, format e páginas por limit/cursor.",
            merge(merge(json!({"windowDays": {"type": "integer", "minimum": 0, "description": "inclui também os ativos que vencem em até N dias"}, "type": {"type": "array", "items": {"type": "string"}, "description": "tipos de nó ou de relação"}, "tag": {"type": "array", "items": {"type": "string"}}, "task": {"type": "string"}, "repo": {"type": "array", "items": {"type": "string"}}, "domain": {"type": "array", "items": {"type": "string"}}, "by": {"type": "array", "items": {"type": "string"}, "description": "só itens escritos por estes agentes"}}), economy_props()), page_props()),
            &[],
        ),
        tool("kg_stats", "Counts by type, status and domain.", json!({}), &[]),
        tool("kg_journal", "Most recent writes.", json!({"limit": {"type": "integer"}}), &[]),
        tool(
            "kg_about_file",
            "Nós, arestas e canvases que citam um arquivo ou diretório, com o estado atual de cada fonte (ok, moved, changed, removed, unavailable). 'path' é 'repo/caminho' ou relativo à raiz do projeto; 'lines' (ex.: '40-80') põe antes as citações desse trecho. Leitura pura.",
            json!({"path": {"type": "string"}, "repo": {"type": "string"}, "lines": {"type": "string", "description": "trecho, como '40-80'"}}),
            &["path"],
        ),
        tool(
            "kg_measurements",
            "Measurement series of one metric over the whole graph, by target: points by date (with the carrying node and the source), last and best value, change since the previous point. Filters: targets, task, environments, conditions, since/until (ISO). Obsolete nodes stay out unless 'includeObsolete'.",
            json!({"metric": {"type": "string"}, "targets": {"type": "array", "items": {"type": "string"}}, "task": {"type": "string"}, "environments": {"type": "array", "items": {"type": "string"}}, "conditions": {"type": "object", "additionalProperties": {"type": "string"}}, "since": {"type": "string"}, "until": {"type": "string"}, "includeObsolete": {"type": "boolean"}}),
            &["metric"],
        ),
        tool(
            "kg_changes",
            "What changed in a period (default: last 7 days): counts by operation/type/domain and the items touched. Filters: domains, tasks, by, natures, operations.",
            json!({"since": {"type": "string", "description": "ISO date or 24h/7d/30d"}, "until": {"type": "string"},
                   "domains": {"type": "array", "items": {"type": "string"}}, "tasks": {"type": "array", "items": {"type": "string"}},
                   "by": {"type": "array", "items": {"type": "string"}}, "natures": {"type": "array", "items": {"type": "string"}},
                   "operations": {"type": "array", "items": {"type": "string"}}}),
            &[],
        ),
        tool("kg_session", "Auditoria do que uma sessão de agente escreveu (ou declarou como nada a registrar). Sem 'session', usa a sessão deste servidor ($KG_SESSION).", json!({"session": {"type": "string"}}), &[]),
        tool("kg_health", "Graph health: authorship, review backlog, never-reviewed items, obsolete candidates, isolated nodes and hubs.", json!({}), &[]),
    ]
}

/// Runs one of this area's tools; `None` when `name` is not one of them.
pub async fn call(server: &Server, p: &str, name: &str, args: &Value) -> Option<Result<Value, KgError>> {
    let kg = &server.kg;
    let r = async {
        Ok::<Option<Value>, KgError>(Some(match name {
                "kg_projects" => server.projects_overview().await?,
            "kg_context" => {
                    let query: String = arg(args, "query")?.unwrap_or_default();
                    let files: Vec<String> = arg(args, "files")?.unwrap_or_default();
                    let task: Option<String> = arg(args, "task")?;
                    kg.read_context(p, &query, &files, task.as_deref(), arg(args, "budget")?.unwrap_or(3000)).await?
                }
                "kg_search" => {
                    let query: String = required(args, "query")?;
                    let read = ReadOptions::from_args(args)?;
                    let options: SearchOptions = serde_json::from_value(args.clone())
                        .map_err(|e| KgError::invalid(e.to_string()))?;
                    kg.read_search(p, &query, options, &read).await?
                }
                "kg_show" => {
                    let read = ReadOptions::from_args(args)?;
                    let id: String = required(args, "id")?;
                    kg.read_item(p, &id, &read, server.env.session.as_deref()).await?
                }
                "kg_neighbors" => {
                    let read = ReadOptions::from_args(args)?;
                    let options = NeighborOptions {
                        depth: arg(args, "depth")?.unwrap_or(1u32).min(3),
                        relations: strings(args, "relation")?,
                        min_proximity: arg(args, "minProximity")?.unwrap_or(0.0),
                        include_obsolete: arg(args, "includeObsolete")?.unwrap_or(false),
                    };
                    kg.read_neighbors(p, &required::<String>(args, "id")?, &options, &read).await?
                }
                "kg_pending" => {
                    let read = ReadOptions::from_args(args)?;
                    let options = PendingOptions {
                        window_days: arg(args, "windowDays")?.unwrap_or(0),
                        types: strings(args, "type")?,
                        tags: strings(args, "tag")?,
                        task: arg(args, "task")?,
                        repos: strings(args, "repo")?,
                        domains: strings(args, "domain")?,
                        by: strings(args, "by")?,
                    };
                    kg.read_pending(p, &options, &read).await?
                }
                "kg_stats" => json!(kg.stats(p).await?),
                "kg_journal" => json!(kg.journal(p, arg(args, "limit")?.unwrap_or(30u32).min(500)).await?),
                "kg_about_file" => {
                    let path: String = required(args, "path")?;
                    let repo: Option<String> = arg(args, "repo")?;
                    let lines: Option<String> = arg(args, "lines")?;
                    kg.about_file_report(p, repo.as_deref(), &path, lines.as_deref()).await?
                }
                "kg_measurements" => {
                    let query: kg_core::measurements::Query =
                        serde_json::from_value(args.clone()).map_err(|e| KgError::invalid(e.to_string()))?;
                    json!(kg.measurements(p, &query).await?)
                }
                "kg_changes" => {
                    let now = kg_core::time::now();
                    let bound = |k: &str| -> Result<Option<kg_core::time::Timestamp>, KgError> {
                        match arg::<String>(args, k)? {
                            None => Ok(None),
                            Some(v) => kg_core::time::period_bound(&v, k == "until", now).map(Some).map_err(|e| e.at(k)),
                        }
                    };
                    let list = |k: &str| -> Result<Vec<String>, KgError> { Ok(arg(args, k)?.unwrap_or_default()) };
                    kg
                        .changes_summary(p, bound("since")?, bound("until")?, &list("domains")?, &list("tasks")?, &list("by")?, &list("natures")?, &list("operations")?)
                        .await?
                }
                "kg_session" => {
                    let session = arg::<String>(args, "session")?
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| server.env.session.clone())
                        .ok_or_else(|| {
                            KgError::invalid("give the 'session' id: this server has no session of its own")
                                .at("session")
                                .hint("pass 'session' or set KG_SESSION on the server")
                        })?;
                    kg.session_audit(p, &session).await?
                }
                "kg_health" => kg.health(p).await?,
            _ => return Ok(None),
        }))
    }
    .await;
    r.transpose()
}
