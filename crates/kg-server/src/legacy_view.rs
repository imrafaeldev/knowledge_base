//! Compatibility projection for the original graph viewer, not a persistence format.
use kg_core::measurements;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

fn rename(o: &mut Map<String, Value>, from: &str, to: &str) {
    if let Some(v) = o.remove(from) {
        o.insert(to.into(), v);
    }
}

fn names(s: &str) -> &str {
    match s {
        "service" => "servico",
        "module" => "modulo",
        "file" => "arquivo",
        "concept" => "conceito",
        "business-rule" => "regra-negocio",
        "flow" => "fluxo",
        "event" => "evento",
        "table" => "tabela",
        "decision" => "decisao",
        "research" => "pesquisa",
        "depends-on" => "depende-de",
        "calls" => "chama",
        "publishes" => "publica",
        "consumes" => "consome",
        "persists-to" => "persiste-em",
        "implements" => "implementa",
        "applies-rule" => "aplica-regra",
        "documented-in" => "documentado-em",
        "part-of" => "parte-de",
        "exposes" => "expoe",
        "decided-by" => "decidido-por",
        "replaces" => "substitui",
        "related-to" => "relacionado-a",
        "active" => "ativo",
        "expired" => "vencido",
        "suspect" => "suspeito",
        "obsolete" => "obsoleto",
        "unchanged" => "inalterado",
        "changed" => "alterado",
        "invalid" => "invalido",
        "created" => "criado",
        "distinct" => "distinto",
        "source changed" => "fonte alterada",
        "revalidated changed" => "revalidado alterado",
        "revalidated invalid" => "revalidado invalido",
        "content updated" => "conteúdo atualizado",
        "declared" => "declarado",
        "inferred" => "inferido",
        "none" => "nenhum",
        "previous-title" => "titulo-anterior",
        "acronym-expansion" => "expansao-de-sigla",
        "acronym" => "sigla",
        "code" => "codigo",
        "conversation" => "conversa",
        "open" => "aberta",
        "closed" => "encerrada",
        "source" => "origem",
        "target" => "destino",
        "both" => "ambos",
        _ => s,
    }
}

fn translate_value(o: &mut Map<String, Value>, key: &str) {
    if let Some(Value::String(s)) = o.get_mut(key) {
        *s = names(s).to_string();
    }
}

fn projected_id(value: &str, ids: &HashMap<String, String>) -> String {
    if let Some(original) = ids.get(value) {
        return original.clone();
    }
    let parts: Vec<_> = value.split('|').collect();
    if let [from, kind, to] = parts.as_slice() {
        return format!(
            "{}|{}|{}",
            projected_id(from, ids),
            names(kind),
            projected_id(to, ids)
        );
    }
    if let Some((kind, slug)) = value.split_once(':')
        && matches!(
            kind,
            "service"
                | "module"
                | "file"
                | "concept"
                | "business-rule"
                | "flow"
                | "event"
                | "table"
                | "decision"
                | "research"
        )
    {
        return format!("{}:{slug}", names(kind));
    }
    value.to_string()
}

fn id(o: &mut Map<String, Value>, key: &str, ids: &HashMap<String, String>) {
    if let Some(Value::String(s)) = o.get_mut(key) {
        *s = projected_id(s, ids);
    }
}

fn keys(o: &mut Map<String, Value>, pairs: &[(&str, &str)]) {
    for (from, to) in pairs {
        rename(o, from, to);
    }
}

fn extra(o: &mut Map<String, Value>) {
    let old: Vec<_> = o
        .keys()
        .filter(|k| k.starts_with("legacy:"))
        .cloned()
        .collect();
    for k in old {
        if let Some(v) = o.remove(&k) {
            o.entry(k[7..].to_string()).or_insert(v);
        }
    }
}

fn source(v: &mut Value) {
    if let Some(o) = v.as_object_mut() {
        translate_value(o, "kind");
        keys(
            o,
            &[
                ("kind", "tipo"),
                ("path", "caminho"),
                ("reference", "referencia"),
                ("uncommitted", "naoCommitado"),
                ("at", "em"),
                ("lines", "linhas"),
            ],
        );
    }
}

fn cycle(v: &mut Value, ids: &HashMap<String, String>) {
    let Some(o) = v.as_object_mut() else { return };
    for k in ["status", "statusBeforeSuspect"] {
        translate_value(o, k);
    }
    if let Some(Value::Array(history)) = o.get_mut("history") {
        for entry in history {
            if let Some(e) = entry.as_object_mut() {
                translate_value(e, "result");
                keys(
                    e,
                    &[
                        ("at", "em"),
                        ("result", "resultado"),
                        ("by", "por"),
                        ("session", "sessao"),
                        ("note", "nota"),
                    ],
                );
            }
        }
    }
    if let Some(Value::Array(suspects)) = o.get_mut("suspectBy") {
        for entry in suspects {
            if let Some(e) = entry.as_object_mut() {
                translate_value(e, "cause");
                id(e, "id", ids);
                keys(
                    e,
                    &[
                        ("cause", "causa"),
                        ("at", "em"),
                        ("by", "por"),
                        ("session", "sessao"),
                    ],
                );
            }
        }
    }
    if let Some(Value::Array(divergences)) = o.get_mut("divergences") {
        for d in divergences {
            if let Some(s) = d.as_str().and_then(|s| s.strip_prefix("dependency: ")) {
                *d = json!(format!("dependencia: {}", projected_id(s, ids)));
            }
        }
    }
    keys(
        o,
        &[
            ("createdAt", "criadoEm"),
            ("validatedAt", "validadoEm"),
            ("nextReviewAt", "proximaRevisao"),
            ("level", "nivel"),
            ("stableStreak", "sequenciaEstavel"),
            ("reviews", "revisoes"),
            ("history", "historico"),
            ("divergences", "divergencias"),
            ("suspectBy", "suspeitoPor"),
            ("statusBeforeSuspect", "statusAntesSuspeita"),
        ],
    );
}

fn provenance(v: &mut Value) {
    if let Some(o) = v.as_object_mut() {
        keys(
            o,
            &[
                ("createdBy", "criadoPor"),
                ("session", "sessao"),
                ("updatedBy", "atualizadoPor"),
                ("updatedAt", "atualizadoEm"),
                ("updateSession", "sessaoAtualizacao"),
            ],
        );
    }
}

fn item(v: &mut Value, ids: &HashMap<String, String>, edge: bool) {
    let Some(o) = v.as_object_mut() else { return };
    for k in ["id", "from", "to", "mergedInto", "consolidatedInto"] {
        id(o, k, ids);
    }
    if let Some(Value::Array(list)) = o.get_mut("distinctFrom") {
        for v in list {
            if let Some(s) = v.as_str() {
                *v = json!(projected_id(s, ids));
            }
        }
    }
    for k in ["type", "domainOrigin"] {
        translate_value(o, k);
    }
    if let Some(Value::Object(aliases)) = o.get_mut("aliasOrigin") {
        for v in aliases.values_mut() {
            if let Some(s) = v.as_str() {
                *v = json!(names(s));
            }
        }
    }
    if let Some(Value::Array(list)) = o.get_mut("sources") {
        for v in list {
            source(v);
        }
    }
    if let Some(v) = o.get_mut("cycle") {
        cycle(v, ids);
    }
    if let Some(v) = o.get_mut("provenance") {
        provenance(v);
    }
    keys(
        o,
        &[
            ("type", "tipo"),
            ("title", "titulo"),
            ("summary", "resumo"),
            ("details", "detalhes"),
            ("sources", "fontes"),
            ("domain", "dominio"),
            ("domainOrigin", "dominioOrigem"),
            ("aliases", "apelidos"),
            ("aliasOrigin", "apelidosOrigem"),
            ("rejectedAliases", "apelidosRejeitados"),
            ("distinctFrom", "distintoDe"),
            ("mergedInto", "fundidoEm"),
            ("consolidatedInto", "consolidadoEm"),
            ("cycle", "ciclo"),
            ("from", "origem"),
            ("to", "destino"),
            ("description", "descricao"),
            ("proximity", "proximidade"),
            ("extracted", "extraido"),
        ],
    );
    rename(o, "provenance", if edge { "procedencia" } else { "origem" });
    if let Some(list) = o.remove(measurements::NODE_FIELD) {
        o.insert(
            "medicoes".into(),
            measurements::to_legacy(&list, |s| projected_id(s, ids)),
        );
    }
    extra(o);
}

/// Projects the current database schema into the original viewer's vocabulary.
pub fn schema(schema: &kg_core::Schema) -> Value {
    let mut out = serde_json::to_value(schema).expect("schema serializes");
    let o = out.as_object_mut().expect("schema is an object");
    for field in ["nodeTypes", "relationTypes"] {
        if let Some(Value::Array(types)) = o.get_mut(field) {
            for ty in types {
                if let Some(s) = ty.as_str() {
                    *ty = json!(names(s));
                }
            }
        }
    }
    if let Some(Value::Array(domains)) = o.get_mut("domains") {
        for domain in domains {
            let Some(current) = domain.as_object() else {
                continue;
            };
            let mut merged = Map::new();
            for (key, value) in current {
                if !matches!(key.as_str(), "id" | "name" | "description") {
                    merged.insert(key.clone(), value.clone());
                }
            }
            merged.insert("id".into(), current["id"].clone());
            merged.insert("nome".into(), current["name"].clone());
            merged.insert(
                "descricao".into(),
                current.get("description").cloned().unwrap_or(json!("")),
            );
            *domain = Value::Object(merged);
        }
    }
    if let Some(Value::Object(lifecycle)) = o.get_mut("lifecycle") {
        if let Some(Value::Object(propagation)) = lifecycle.remove("propagation") {
            let mut translated = Map::new();
            for (kind, direction) in propagation {
                translated.insert(
                    names(&kind).into(),
                    direction
                        .as_str()
                        .map(|s| json!(names(s)))
                        .unwrap_or(direction),
                );
            }
            lifecycle.insert("propagacao".into(), Value::Object(translated));
        }
        keys(
            lifecycle,
            &[
                ("intervalsDays", "intervalosDias"),
                ("reviewsToPromote", "revisoesParaPromover"),
                ("demotionOnChange", "rebaixamentoPorAlteracao"),
                ("maxHistory", "historicoMaximo"),
                ("propagationDepth", "profundidadePropagacao"),
            ],
        );
    }
    if let Some(list) = o.remove(measurements::SCHEMA_FIELD) {
        o.insert("metricas".into(), measurements::catalog_to_legacy(&list));
    }
    keys(
        o,
        &[
            ("schemaVersion", "versaoEsquema"),
            ("nodeTypes", "tiposNo"),
            ("relationTypes", "tiposRelacao"),
            ("lifecycle", "ciclo"),
            ("defaultProximity", "proximidadePadrao"),
            ("maxSummary", "resumoMaximo"),
            ("domains", "dominios"),
            ("synonyms", "sinonimos"),
            ("reposWithoutDomain", "reposSemDominio"),
            ("extraction", "extracao"),
            ("search", "busca"),
        ],
    );
    out
}

pub fn graph(
    graph: &kg_core::Graph,
    snapshot: Option<Value>,
    id_map: Option<Value>,
) -> Result<Value, kg_core::KgError> {
    let ids: HashMap<String, String> = id_map
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(old, new)| new.as_str().map(|s| (s.to_string(), old)))
        .collect();
    for (kind, raw_ids) in [
        (
            "node",
            graph
                .nodes
                .iter()
                .map(|n| n.id.as_str())
                .collect::<Vec<_>>(),
        ),
        (
            "edge",
            graph
                .edges
                .iter()
                .map(|e| e.id.as_str())
                .collect::<Vec<_>>(),
        ),
    ] {
        let mut seen = std::collections::HashSet::new();
        for raw in raw_ids {
            let projected = projected_id(raw, &ids);
            if !seen.insert(projected.clone()) {
                return Err(kg_core::KgError::conflict(format!(
                    "legacy viewer {kind} ID collision: {projected}"
                )));
            }
        }
    }
    let mut out = snapshot
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let mut nodes = serde_json::to_value(&graph.nodes).unwrap_or(json!([]));
    let mut edges = serde_json::to_value(&graph.edges).unwrap_or(json!([]));
    for v in nodes.as_array_mut().unwrap() {
        item(v, &ids, false);
    }
    for v in edges.as_array_mut().unwrap() {
        item(v, &ids, true);
    }
    let mut tasks = serde_json::to_value(&graph.tasks).unwrap_or(json!({}));
    if let Some(tasks) = tasks.as_object_mut() {
        for v in tasks.values_mut() {
            if let Some(o) = v.as_object_mut() {
                o.remove("id");
                translate_value(o, "state");
                if let Some(Value::Array(list)) = o.get_mut("syntheses") {
                    for v in list {
                        if let Some(s) = v.as_str() {
                            *v = json!(projected_id(s, &ids));
                        }
                    }
                }
                keys(
                    o,
                    &[
                        ("state", "estado"),
                        ("openedAt", "abertaEm"),
                        ("openedBy", "abertaPor"),
                        ("session", "sessao"),
                        ("syntheses", "sinteses"),
                        ("closedAt", "encerradaEm"),
                        ("closedBy", "encerradaPor"),
                        ("closeSession", "sessaoEncerramento"),
                    ],
                );
            }
        }
    }
    out.insert("nos".into(), nodes);
    out.insert("arestas".into(), edges);
    out.insert("tarefas".into(), tasks);
    out.entry("versaoEsquema").or_insert(json!(1));
    // Snapshot generation time is not the time of the live database state.
    out.insert("geradoEm".into(), Value::Null);
    Ok(Value::Object(out))
}

fn system_key(key: &str) -> bool {
    matches!(
        key,
        "id" | "revisao"
            | "criadoEm"
            | "atualizadoEm"
            | "criadoPor"
            | "atualizadoPor"
            | "historico"
            | "estado"
            | "divergencias"
            | "impressoes"
            | "apoioSuspeito"
            | "fontes"
    )
}

fn readable(v: &Value, key: &str, out: &mut Vec<String>) {
    match v {
        Value::String(s)
            if !matches!(
                key,
                "id" | "tipo"
                    | "no"
                    | "variante"
                    | "composicao"
                    | "densidade"
                    | "importancia"
                    | "padrao"
                    | "natureza"
                    | "procedencia"
                    | "linguagem"
                    | "hash"
                    | "commit"
            ) =>
        {
            out.push(s.clone())
        }
        Value::Array(a) => {
            for item in a {
                readable(item, key, out);
            }
        }
        Value::Object(o) => {
            for (k, item) in o {
                if !system_key(k) {
                    readable(item, k, out);
                }
            }
        }
        _ => {}
    }
}

fn cited(v: &Value, claim: bool, out: &mut Vec<String>) {
    match v {
        Value::Object(o) => {
            if o.get("tipo").and_then(Value::as_str) == Some("grafo") {
                for n in o
                    .get("nos")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                {
                    if !out.contains(&n.to_string()) {
                        out.push(n.into());
                    }
                }
            }
            for (key, val) in o {
                if system_key(key) {
                    continue;
                }
                if key == "no" {
                    if let Some(n) = val.as_str()
                        && !out.contains(&n.to_string())
                    {
                        out.push(n.into());
                    }
                } else if key == "nos" && claim {
                    for n in val
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                    {
                        if !out.contains(&n.to_string()) {
                            out.push(n.into());
                        }
                    }
                } else {
                    cited(val, key == "alegacoes", out);
                }
            }
        }
        Value::Array(a) => {
            for item in a {
                cited(item, claim, out);
            }
        }
        _ => {}
    }
}

pub fn canvas_indexes(docs: &[Value], graph: &Value) -> (Vec<Value>, Vec<Value>) {
    let mut indexes = Vec::new();
    let mut texts = Vec::new();
    for doc in docs {
        let Some(o) = doc.as_object() else { continue };
        let Some(id) = o.get("id").and_then(Value::as_str) else {
            continue;
        };
        let mut refs: Vec<String> = o
            .get("nos")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();
        let mut without_nodes = o.clone();
        without_nodes.remove("nos");
        cited(&Value::Object(without_nodes), false, &mut refs);
        let nodes = graph.get("nos").and_then(Value::as_array);
        let support: Vec<Value> = o.get("nos").and_then(Value::as_array).into_iter().flatten().filter_map(|n| {
            let id = n.as_str()?;
            let node = nodes?.iter().find(|n| n["id"] == id && n["ciclo"]["status"] == "suspeito")?;
            Some(json!({"id":id, "titulo":node["titulo"], "divergencias":node["ciclo"]["divergencias"].as_array().cloned().unwrap_or_default()}))
        }).collect();
        let mut r = Map::new();
        for k in [
            "id",
            "titulo",
            "descricao",
            "revisao",
            "atualizadoEm",
            "atualizadoPor",
            "criadoPor",
        ] {
            r.insert(k.into(), o.get(k).cloned().unwrap_or(Value::Null));
        }
        for k in ["tags", "nos"] {
            r.insert(k.into(), o.get(k).cloned().unwrap_or(json!([])));
        }
        r.insert("citados".into(), json!(refs));
        r.insert(
            "estado".into(),
            o.get("estado").cloned().unwrap_or(json!("atual")),
        );
        if o.get("divergencias")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty())
        {
            r.insert("divergencias".into(), o["divergencias"].clone());
        }
        r.insert("apoioSuspeito".into(), json!(support));
        r.insert(
            "secoes".into(),
            json!(
                o.get("secoes")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len)
            ),
        );
        if let Some(t) = o.get("trilha") {
            let steps = t
                .get("passos")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            r.insert("tipo".into(), json!("trilha"));
            r.insert("trilha".into(), json!({"publico":t["publico"], "dominio":t.get("dominio"), "passos":steps.len(),
                "minutos":steps.iter().filter_map(|p| p.get("minutos").and_then(Value::as_i64)).sum::<i64>()}));
            let stale: Vec<Value> = steps
                .iter()
                .enumerate()
                .filter_map(|(i, p)| {
                    let canvas = p.get("canvas")?.as_str()?;
                    docs.iter()
                        .any(|d| d["id"] == canvas && d["estado"] == "desatualizado")
                        .then(|| json!({"passo": i+1, "canvas":canvas}))
                })
                .collect();
            r.insert("passosCanvasDesatualizados".into(), json!(stale));
        }
        let referencing: Vec<Value> = docs
            .iter()
            .filter(|d| {
                d["trilha"]["passos"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|p| p["canvas"] == id))
            })
            .map(|d| json!({"id":d["id"], "titulo":d["titulo"]}))
            .collect();
        r.insert("trilhasReferenciando".into(), json!(referencing));
        indexes.push(Value::Object(r));

        let mut outside = o.clone();
        for k in [
            "secoes",
            "titulo",
            "descricao",
            "tags",
            "nos",
            "tema",
            "apresentacao",
            "versao",
        ] {
            outside.remove(k);
        }
        let mut body = Vec::new();
        readable(&Value::Object(outside), "", &mut body);
        let sections: Vec<Value> = o.get("secoes").and_then(Value::as_array).into_iter().flatten().map(|s| {
            let mut section = s.as_object().cloned().unwrap_or_default();
            section.remove("titulo");
            let mut words = Vec::new(); readable(&Value::Object(section), "", &mut words);
            json!({"id":s.get("id").and_then(Value::as_str).unwrap_or(""),
                "titulo":s.get("titulo").and_then(Value::as_str).unwrap_or(""), "texto":words.join(" ")})
        }).collect();
        texts.push(json!({"id":id,"titulo":o.get("titulo").and_then(Value::as_str).unwrap_or(""),
            "descricao":o.get("descricao").and_then(Value::as_str).unwrap_or(""),
            "tags":o.get("tags").cloned().unwrap_or(json!([])), "estado":o.get("estado").cloned().unwrap_or(json!("atual")),
            "nos":o.get("nos").cloned().unwrap_or(json!([])), "texto":body.join(" "), "secoes":sections}));
    }
    indexes.sort_by(|a, b| {
        (
            b["atualizadoEm"].as_str().unwrap_or(""),
            b["id"].as_str().unwrap_or(""),
        )
            .cmp(&(
                a["atualizadoEm"].as_str().unwrap_or(""),
                a["id"].as_str().unwrap_or(""),
            ))
    });
    (indexes, texts)
}

/// Journal operation under the name the legacy viewer knows.
pub fn operation_name(operation: &str) -> &str {
    match operation {
        "create" => "criar",
        "update" => "atualizar",
        "link" => "ligar",
        "revalidate" => "revalidar",
        "obsolete" => "obsoletar",
        "delete" | "remove" => "remover",
        "maintenance" => "manutencao",
        "record" => "registrar",
        "merge" => "fundir",
        "retype" => "retipar",
        other => other,
    }
}

#[derive(Default)]
pub struct JournalFilters {
    pub domains: Vec<String>,
    pub tasks: Vec<String>,
    pub authors: Vec<String>,
    pub natures: Vec<String>,
    pub operations: Vec<String>,
}

pub fn journal(
    entries: &[kg_core::JournalEntry],
    graph: &Value,
    id_map: Option<Value>,
    canvases: &HashMap<String, Value>,
    filters: &JournalFilters,
) -> Value {
    use std::collections::{BTreeMap, BTreeSet};
    let ids: HashMap<String, String> = id_map
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(old, new)| new.as_str().map(|s| (s.to_string(), old)))
        .collect();
    let mut events = Vec::new();
    let mut ops = BTreeMap::<String, usize>::new();
    let mut natures = BTreeMap::<String, usize>::new();
    let mut types = BTreeMap::<String, usize>::new();
    let mut domains = BTreeMap::<String, usize>::new();
    let mut items = BTreeMap::<(String, String), Value>::new();
    let nodes = graph["nos"].as_array().cloned().unwrap_or_default();
    let edges = graph["arestas"].as_array().cloned().unwrap_or_default();
    for entry in entries {
        let mut v = serde_json::to_value(entry).expect("journal serializes");
        let o = v.as_object_mut().expect("journal is an object");
        id(o, "id", &ids);
        let operation = operation_name(&entry.operation);
        let nature = match entry.nature.as_str() {
            "node" => "no",
            "edge" => "aresta",
            other => other,
        };
        o.insert("operation".into(), json!(operation));
        o.insert("nature".into(), json!(nature));
        keys(
            o,
            &[
                ("at", "em"),
                ("operation", "operacao"),
                ("nature", "natureza"),
                ("by", "por"),
                ("session", "sessao"),
                ("task", "tarefa"),
                ("fields", "campos"),
            ],
        );
        let item_id = o["id"].as_str().unwrap_or("").to_string();
        let contains = |list: &[String], value: Option<&str>| {
            list.is_empty() || value.is_some_and(|v| list.iter().any(|x| x == v))
        };
        if !contains(&filters.natures, Some(nature))
            || !contains(&filters.operations, Some(operation))
            || !contains(&filters.tasks, o.get("tarefa").and_then(Value::as_str))
            || !contains(&filters.authors, o.get("por").and_then(Value::as_str))
        {
            continue;
        }
        let endpoints: Vec<&str> = match nature {
            "no" => vec![&item_id],
            "aresta" => edges
                .iter()
                .find(|e| e["id"] == item_id)
                .map(|e| {
                    [e["origem"].as_str(), e["destino"].as_str()]
                        .into_iter()
                        .flatten()
                        .collect()
                })
                .unwrap_or_else(|| item_id.split('|').step_by(2).collect()),
            "canvas" => canvases
                .get(&item_id)
                .and_then(|c| c.get("nos"))
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let mut event_domains = BTreeSet::new();
        for endpoint in endpoints {
            if let Some(n) = nodes.iter().find(|n| n["id"] == endpoint) {
                event_domains.insert(n["dominio"].as_str().unwrap_or("sem-dominio").to_string());
            }
        }
        if !filters.domains.is_empty() && !filters.domains.iter().any(|d| event_domains.contains(d))
        {
            continue;
        }
        *ops.entry(operation.into()).or_default() += 1;
        *natures.entry(nature.into()).or_default() += 1;
        if nature == "no" {
            *types
                .entry(item_id.split(':').next().unwrap_or("").into())
                .or_default() += 1;
        }
        for d in event_domains {
            *domains.entry(d).or_default() += 1;
        }
        let exists = match nature {
            "no" => nodes.iter().any(|n| n["id"] == item_id),
            "aresta" => edges.iter().any(|e| e["id"] == item_id),
            "canvas" => canvases.contains_key(&item_id),
            _ => false,
        };
        let item = items.entry((nature.into(),item_id.clone())).or_insert_with(|| json!({
            "id":item_id,"natureza":nature,"operacoes":[],"eventos":0,"ultimo":o["em"],"removido":!exists
        }));
        item["eventos"] = json!(item["eventos"].as_u64().unwrap_or(0) + 1);
        item["ultimo"] = o["em"].clone();
        let operations = item["operacoes"].as_array_mut().expect("array");
        if !operations.iter().any(|x| x == operation) {
            operations.push(json!(operation));
        }
        events.push(v);
    }
    let mut items: Vec<_> = items.into_values().collect();
    items.sort_by(|a, b| {
        (
            b["ultimo"].as_str().unwrap_or(""),
            b["id"].as_str().unwrap_or(""),
        )
            .cmp(&(
                a["ultimo"].as_str().unwrap_or(""),
                a["id"].as_str().unwrap_or(""),
            ))
    });
    json!({"eventos":events,"resumo":{"total":events.len(),"porOperacao":ops,"porNatureza":natures,
        "porTipo":types,"porDominio":domains,"itens":items}})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measurements_and_metrics_reach_the_original_viewer() {
        let mut node = json!({"id": "concept:viewer", "type": "concept", "measurements": [{
            "metric": "duration", "target": "concept:viewer", "unit": "s", "value": 1.5, "at": "2026-11-18",
            "environment": "ci", "source": {"kind": "conversation", "reference": "r"}
        }]});
        let ids = HashMap::from([("concept:viewer".to_string(), "conceito:leitor".to_string())]);
        item(&mut node, &ids, false);
        assert_eq!(
            node["medicoes"],
            json!([{
                "metrica": "duration", "alvo": "conceito:leitor", "unidade": "s", "valor": 1.5, "em": "2026-11-18",
                "ambiente": "ci", "fonte": {"tipo": "conversa", "referencia": "r"}
            }])
        );
        assert!(node.get("measurements").is_none());

        let mut current = kg_core::Schema::default();
        current.extra.insert("metrics".into(), json!([{"id": "duration", "name": "Duration", "unit": "s", "direction": "lower-better"}]));
        assert_eq!(
            schema(&current)["metricas"],
            json!([{"id": "duration", "nome": "Duration", "unidade": "s", "sentido": "menor-melhor"}])
        );
    }
}
