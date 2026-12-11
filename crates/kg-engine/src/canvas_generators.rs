//! Block generators for the canvas (port of the legacy `canvas_geradores.py`): ready-made, valid DSL
//! blocks for the agent to put in a document. Nothing is written.
//!
//! Generators: `nos` (table + graph block), `relacoes` (diagram of the neighbourhood), `dados`
//! (table + chart), `linha-tempo-tarefa` (task timeline) and `modelo` (skeleton of an existing canvas
//! with `[[preencher: ...]]` markers). Block ids carry a per-call prefix so the same generator can be used
//! twice in a document. Invalid parameters fail with `code`, `path` and `hint`, as the canvas validation.
//!
//! Parameters are accepted in English and in the legacy Portuguese names; error paths keep the legacy
//! names (the DSL vocabulary). The envelope is English except the DSL fields meant to be pasted into a
//! document (`blocos`, `secoes`, `topo`, `nos`, `fontes`).

use std::collections::{HashMap, HashSet, VecDeque};

use kg_core::lifecycle::effective_status;
use kg_core::time::{self, Timestamp};
use kg_core::{Cycle, Edge, HistoryKind, KgError, Node, Status, canvas_dsl, tasks, text};
use serde_json::{Map, Value, json};

use crate::Kg;
use crate::Result;
use crate::canvas::{World, body_of, err};

pub const GENERATORS: [&str; 5] = ["nos", "relacoes", "dados", "linha-tempo-tarefa", "modelo"];
pub const EDGE_LIMIT: usize = 24;
pub const EVENT_LIMIT: usize = 40;
const COMMON: [&str; 2] = ["gerador", "prefixo"];
const CHARTS: [(&str, usize, usize, usize); 2] = [("barras", 1, 12, 4), ("linhas", 2, 24, 6)];
const PROVENANCES: [&str; 3] = ["verificado", "inferido", "hipotetico"];
const GENERIC_EDGE: &str = tasks::GENERIC_RELATION;

/// English spellings of the parameters, mapped to the canonical (legacy) names.
const ALIASES: [(&str, &str); 15] = [
    ("generator", "gerador"),
    ("prefix", "prefixo"),
    ("nodes", "nos"),
    ("cards", "cartoes"),
    ("title", "titulo"),
    ("node", "no"),
    ("depth", "profundidade"),
    ("columns", "colunas"),
    ("rows", "linhas"),
    ("unit", "unidade"),
    ("chart", "grafico"),
    ("sources", "fontes"),
    ("provenance", "procedencia"),
    ("task", "tarefa"),
    ("steps", "passos"),
];

/// Limits the tests lower to exercise the cuts.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub edges: usize,
    pub events: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            edges: EDGE_LIMIT,
            events: EVENT_LIMIT,
        }
    }
}

fn bad(path: &str, message: impl Into<String>, hint: &str) -> KgError {
    err("DSL_ESQUEMA_INVALIDO", message, hint, path)
}

fn coded(code: &str, path: &str, message: impl Into<String>, hint: &str) -> KgError {
    err(code, message, hint, path)
}

/// Python `repr`-like rendering of a value for messages.
fn show(v: &Value) -> String {
    match v {
        Value::String(s) => format!("'{s}'"),
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        other => other.to_string(),
    }
}

/// Collapses whitespace and cuts to `max` characters with an ellipsis.
fn cut(t: &str, max: usize) -> String {
    let t = text::squash(t);
    if t.chars().count() <= max {
        return t;
    }
    let head: String = t.chars().take(max - 1).collect();
    format!("{}…", head.trim_end())
}

fn slug(t: &str, default: &str) -> String {
    let s: String = text::slugify(t).chars().take(40).collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { default.into() } else { s }
}

fn truncate_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn status_label(s: Status) -> &'static str {
    match s {
        Status::Active => "ativo",
        Status::Expired => "vencido",
        Status::Suspect => "suspeito",
        Status::Obsolete => "obsoleto",
    }
}

fn status_en(s: Status) -> &'static str {
    match s {
        Status::Active => "active",
        Status::Expired => "expired",
        Status::Suspect => "suspect",
        Status::Obsolete => "obsolete",
    }
}

fn result_label(r: HistoryKind) -> &'static str {
    match r {
        HistoryKind::Unchanged => "inalterado",
        HistoryKind::Changed => "alterado",
        HistoryKind::Invalid => "invalido",
        HistoryKind::Created => "criado",
        HistoryKind::Distinct => "distinto",
    }
}

fn gen_warning(path: &str, message: String, hint: &str) -> Value {
    json!({"level": "generator", "path": path, "message": message, "hint": hint})
}

fn prefix_of(p: &Map<String, Value>, generator: &str) -> Result<String> {
    let pref = p.get("prefixo").cloned().unwrap_or(json!(generator));
    match pref.as_str() {
        Some(s) if canvas_dsl::is_block_id(s) && s.chars().count() <= 40 => Ok(s.to_string()),
        _ => Err(bad(
            "prefixo",
            format!("invalid prefix: {}", show(&pref)),
            "Use lowercase letters, digits, '-' or '_' (up to 40), starting with a letter or digit",
        )),
    }
}

fn id_list(p: &Map<String, Value>, field: &str, min: usize, max: usize) -> Result<Vec<String>> {
    let hint = "e.g. [\"service:enginex-wallet\"]";
    let Some(list) = p
        .get(field)
        .and_then(Value::as_array)
        .filter(|l| (min..=max).contains(&l.len()))
    else {
        return Err(bad(
            field,
            format!("'{field}' must be a list of {min} to {max} node ids"),
            hint,
        ));
    };
    list.iter()
        .enumerate()
        .map(|(i, x)| match x.as_str() {
            Some(s) if canvas_dsl::is_node_id(s) => Ok(s.to_string()),
            _ => Err(bad(
                &canvas_dsl::idx(field, i),
                format!("invalid node id: {}", show(x)),
                "Use the graph id as <type>:<slug>",
            )),
        })
        .collect()
}

fn title_field(p: &Map<String, Value>) -> Result<Map<String, Value>> {
    let mut out = Map::new();
    match p.get("titulo") {
        None | Some(Value::Null) => {}
        Some(Value::String(t)) if !t.trim().is_empty() && t.chars().count() <= 200 => {
            out.insert("titulo".into(), json!(t.trim()));
        }
        Some(_) => {
            return Err(bad(
                "titulo",
                "invalid title",
                "Use a text of 1 to 200 characters",
            ));
        }
    }
    Ok(out)
}

/// What the generators need from the project.
struct Env<'a> {
    world: &'a World,
    now: Timestamp,
    limits: Limits,
}

impl Env<'_> {
    fn node(&self, id: &str) -> Option<&Node> {
        self.world.graph.node(self.world.resolve(id))
    }

    fn require(&self, id: &str, path: &str) -> Result<&Node> {
        self.node(id).ok_or_else(|| {
            coded(
                "DSL_REFERENCIA_INVALIDA",
                path,
                format!("node not in the graph: {id}"),
                "Search the id with kg_search or create the node",
            )
        })
    }

    fn status(&self, cycle: &Cycle) -> Status {
        effective_status(cycle, self.now)
    }

    /// `verificado` when the item has a source and is active; `inferido` otherwise (no own source,
    /// expired, suspect or obsolete: the fact is not confirmed now).
    fn provenance(&self, has_sources: bool, cycle: &Cycle) -> &'static str {
        if has_sources && self.status(cycle) == Status::Active {
            "verificado"
        } else {
            "inferido"
        }
    }

    /// Warning with the graph items that are not active.
    fn status_warning(&self, items: &[(&str, &Cycle)], path: &str) -> Vec<Value> {
        let out: Vec<String> = items
            .iter()
            .filter(|(_, c)| self.status(c) != Status::Active)
            .map(|(id, c)| format!("{id} ({})", status_en(self.status(c))))
            .collect();
        if out.is_empty() {
            return Vec::new();
        }
        let more = if out.len() > 10 {
            format!(" and {} more", out.len() - 10)
        } else {
            String::new()
        };
        vec![gen_warning(
            path,
            format!(
                "graph items that are not active: {}{more}",
                out[..out.len().min(10)].join(", ")
            ),
            "Revalidate them (kg_revalidate) before backing the canvas with them; in the generated block they stay 'inferido'",
        )]
    }
}

// ------------------------------------------------------------------ nos

fn generate_nodes(env: &Env, p: &Map<String, Value>, pref: &str) -> Result<(Value, Vec<String>)> {
    let mut requested: Vec<String> = Vec::new();
    for id in id_list(p, "nos", 1, 40)? {
        if !requested.contains(&id) {
            requested.push(id);
        }
    }
    let mut rows = Vec::new();
    let mut cards = Vec::new();
    let mut ids: Vec<String> = Vec::new();
    let mut nodes: Vec<&Node> = Vec::new();
    for (i, id) in requested.iter().enumerate() {
        let n = env.require(id, &canvas_dsl::idx("nos", i))?;
        if ids.contains(&n.id) {
            continue;
        }
        ids.push(n.id.clone());
        nodes.push(n);
        rows.push(json!([
            cut(&n.title, 1000),
            n.kind,
            cut(&n.summary, 1000),
            status_label(env.status(&n.cycle))
        ]));
        cards.push(json!({"titulo": cut(&n.title, 200), "texto": cut(&n.summary, 2000), "no": n.id, "rotulo": truncate_chars(&n.kind, 60)}));
    }
    let table = json!({"id": format!("{pref}-tabela"), "tipo": "tabela", "colunas": ["Título", "Tipo", "Resumo", "Status"],
        "linhas": rows.iter().take(100).collect::<Vec<_>>(), "legenda": "Recorte do grafo no momento da geração; o bloco 'grafo' abaixo é vivo."});
    let graph =
        json!({"id": format!("{pref}-grafo"), "tipo": "grafo", "nos": ids, "profundidade": 0});
    let mut blocks = vec![table, graph];
    if p.get("cartoes").is_some_and(truthy) {
        if cards.len() > 24 {
            return Err(coded(
                "DSL_LIMITE_EXCEDIDO",
                "cartoes",
                format!("{} nodes; cards accept up to 24", cards.len()),
                "Ask for up to 24 nodes or omit 'cartoes'",
            ));
        }
        blocks.insert(
            1,
            json!({"id": format!("{pref}-cartoes"), "tipo": "cartoes", "itens": cards}),
        );
    }
    for (k, v) in title_field(p)? {
        blocks[0][k.as_str()] = v;
    }
    let items: Vec<(&str, &Cycle)> = nodes.iter().map(|n| (n.id.as_str(), &n.cycle)).collect();
    let warnings = env.status_warning(&items, "nos");
    Ok((
        json!({"blocos": blocks, "nos": ids, "warnings": warnings}),
        ids,
    ))
}

/// Python truthiness of a JSON value.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

// ------------------------------------------------------------------ relacoes

fn out_of_the_way(n: &Node) -> bool {
    n.cycle.status == Status::Obsolete || tasks::consolidated_into(n).is_some()
}

/// Node id → hops from the centre (obsolete and consolidated nodes and obsolete edges stay out).
fn hops(env: &Env, centre: &str, depth: usize) -> HashMap<String, usize> {
    let g = &env.world.graph;
    let mut adj: HashMap<&str, Vec<(&Edge, &str)>> = HashMap::new();
    for e in &g.edges {
        if e.cycle.status == Status::Obsolete {
            continue;
        }
        adj.entry(e.from.as_str())
            .or_default()
            .push((e, e.to.as_str()));
        adj.entry(e.to.as_str())
            .or_default()
            .push((e, e.from.as_str()));
    }
    let mut level: HashMap<String, usize> = HashMap::from([(centre.to_string(), 0)]);
    let mut queue = VecDeque::from([(centre.to_string(), 0usize)]);
    while let Some((cur, d)) = queue.pop_front() {
        if d >= depth {
            continue;
        }
        let mut next: Vec<&(&Edge, &str)> = adj.get(cur.as_str()).into_iter().flatten().collect();
        next.sort_by(|a, b| b.0.proximity.total_cmp(&a.0.proximity));
        for (_, other) in next {
            if level.contains_key(*other) {
                continue;
            }
            let Some(n) = g.node(other) else { continue };
            if out_of_the_way(n) {
                continue;
            }
            level.insert((*other).to_string(), d + 1);
            queue.push_back(((*other).to_string(), d + 1));
        }
    }
    level
}

fn generate_relations(
    env: &Env,
    p: &Map<String, Value>,
    pref: &str,
) -> Result<(Value, Vec<String>)> {
    let centre_in = p.get("no").cloned().unwrap_or(Value::Null);
    let Some(centre_in) = centre_in.as_str().filter(|s| canvas_dsl::is_node_id(s)) else {
        return Err(bad(
            "no",
            format!("invalid node id: {}", show(&centre_in)),
            "Use the graph id as <type>:<slug>",
        ));
    };
    let depth = match p.get("profundidade") {
        None => 1,
        Some(Value::Number(n)) if matches!(n.as_i64(), Some(1 | 2)) => n.as_i64().unwrap() as usize,
        Some(other) => {
            return Err(bad(
                "profundidade",
                format!("invalid depth: {}", show(other)),
                "Use 1 or 2 hops",
            ));
        }
    };
    let centre = env.require(centre_in, "no")?;
    let level = hops(env, &centre.id, depth);
    let g = &env.world.graph;
    let mut candidates: Vec<&Edge> = g
        .edges
        .iter()
        .filter(|e| {
            level.contains_key(&e.from)
                && level.contains_key(&e.to)
                && e.cycle.status != Status::Obsolete
        })
        .collect();
    // specific kinds before the generic one; then closest to the centre and strongest
    candidates.sort_by(|a, b| {
        let key = |e: &Edge| (e.kind == GENERIC_EDGE, level[&e.from].max(level[&e.to]));
        key(a)
            .cmp(&key(b))
            .then(b.proximity.total_cmp(&a.proximity))
            .then(a.id.cmp(&b.id))
    });
    let mut warnings = Vec::new();
    if candidates.len() > env.limits.edges {
        warnings.push(gen_warning(
            "profundidade",
            format!(
                "{} relations; kept the {} most specific and closest to the node",
                candidates.len(),
                env.limits.edges
            ),
            "Use depth 1 or another node to see the rest",
        ));
        candidates.truncate(env.limits.edges);
    }
    let mut used: HashSet<&str> = HashSet::from([centre.id.as_str()]);
    for e in &candidates {
        used.insert(e.from.as_str());
        used.insert(e.to.as_str());
    }
    let mut rest: Vec<&str> = used.iter().copied().filter(|n| *n != centre.id).collect();
    rest.sort_by(|a, b| level[*a].cmp(&level[*b]).then(a.cmp(b)));
    let order: Vec<&str> = std::iter::once(centre.id.as_str()).chain(rest).collect();
    let mut names: HashMap<&str, String> = HashMap::new();
    for nid in &order {
        let base = truncate_chars(
            &format!("{pref}-{}", slug(&nid.replace(':', "-"), "no")),
            60,
        );
        let (mut name, mut k) = (base.clone(), 2);
        while names.values().any(|v| *v == name) {
            name = format!("{base}-{k}");
            k += 1;
        }
        names.insert(nid, name);
    }
    let diagram_nodes: Vec<Value> = order
        .iter()
        .map(|nid| {
            let n = g.node(nid).expect("node of an edge or the centre");
            let mut v = json!({"id": names[nid], "rotulo": cut(&n.title, 160), "natureza": truncate_chars(&n.kind, 40), "no": nid,
                "detalhes": cut(&n.summary, 1000), "procedencia": env.provenance(!n.sources.is_empty(), &n.cycle)});
            if *nid == centre.id {
                v["importancia"] = json!("primaria");
            }
            v
        })
        .collect();
    let diagram_edges: Vec<Value> = candidates
        .iter()
        .enumerate()
        .map(|(i, a)| {
            json!({"id": format!("{pref}-a{}", i + 1), "de": names[a.from.as_str()], "para": names[a.to.as_str()],
                "rotulo": cut(&a.description, 160), "detalhes": cut(&format!("{}: {}", a.kind, a.description), 1000),
                "procedencia": env.provenance(!a.sources.is_empty(), &a.cycle)})
        })
        .collect();
    let mut block = json!({"id": format!("{pref}-diagrama"), "tipo": "diagrama", "nos": diagram_nodes, "arestas": diagram_edges});
    for (k, v) in title_field(p)? {
        block[k.as_str()] = v;
    }
    let mut items: Vec<(&str, &Cycle)> = order
        .iter()
        .map(|n| (*n, &g.node(n).expect("node").cycle))
        .collect();
    items.extend(candidates.iter().map(|e| (e.id.as_str(), &e.cycle)));
    warnings.extend(env.status_warning(&items, "no"));
    let ids: Vec<String> = order.iter().map(|s| s.to_string()).collect();
    Ok((
        json!({"blocos": [block], "nos": ids, "warnings": warnings}),
        ids,
    ))
}

// ------------------------------------------------------------------ dados

fn number(v: &Value, path: &str) -> Result<Value> {
    let f = match v {
        Value::Number(n) => n.as_f64().filter(|f| f.is_finite()),
        _ => None,
    };
    let Some(f) = f else {
        return Err(bad(
            path,
            format!("non-numeric value: {}", show(v)),
            "Send the number and the unit apart: the number in 'linhas' (e.g. 312) and the unit in 'unidade' (e.g. \"s\")",
        ));
    };
    if f.abs() > 1e9 {
        return Err(coded(
            "DSL_LIMITE_EXCEDIDO",
            path,
            format!("value outside -1e9..1e9: {}", show(v)),
            "Use a larger unit (e.g. millions) and send the reduced number",
        ));
    }
    Ok(v.clone())
}

fn generate_data(env: &Env, p: &Map<String, Value>, pref: &str) -> Result<(Value, Vec<String>)> {
    let _ = env;
    let columns: Vec<&str> = match p.get("colunas").and_then(Value::as_array) {
        Some(c)
            if (2..=12).contains(&c.len())
                && c.iter()
                    .all(|x| x.as_str().is_some_and(|s| !s.trim().is_empty())) =>
        {
            c.iter().filter_map(Value::as_str).collect()
        }
        _ => {
            return Err(bad(
                "colunas",
                "colunas must be a list of 2 to 12 texts (category and one or more series)",
                "e.g. [\"Suite\", \"Duration\"]",
            ));
        }
    };
    let Some(rows) = p
        .get("linhas")
        .and_then(Value::as_array)
        .filter(|l| !l.is_empty())
    else {
        return Err(bad(
            "linhas",
            "linhas must be a non-empty list of rows with one value per column",
            "e.g. [[\"wallet\", 312]]",
        ));
    };
    let chart = match p.get("grafico") {
        None => "barras".to_string(),
        Some(Value::String(s)) if s == "nenhum" || CHARTS.iter().any(|c| c.0 == s) => s.clone(),
        Some(other) => {
            return Err(bad(
                "grafico",
                format!("invalid chart: {}", show(other)),
                "Use 'barras', 'linhas' or 'nenhum' (table only)",
            ));
        }
    };
    let unit: Option<String> = match p.get("unidade") {
        None | Some(Value::Null) => None,
        Some(Value::String(u))
            if !u.trim().is_empty() && u.chars().count() <= 20 && !u.contains('\n') =>
        {
            Some(u.trim().to_string())
        }
        Some(_) => {
            return Err(bad(
                "unidade",
                "invalid unit",
                "Use a short one-line text (up to 20 characters), e.g. \"ms\"",
            ));
        }
    };
    if rows.len() > 100 {
        return Err(coded(
            "DSL_LIMITE_EXCEDIDO",
            "linhas",
            format!("{} rows; the table accepts up to 100", rows.len()),
            "Summarise or split the data",
        ));
    }
    if let Some(&(_, min, max, max_series)) = CHARTS.iter().find(|c| c.0 == chart) {
        if !(min..=max).contains(&rows.len()) {
            return Err(coded(
                "DSL_LIMITE_EXCEDIDO",
                "linhas",
                format!(
                    "{} rows; the chart '{chart}' accepts {min} to {max}",
                    rows.len()
                ),
                "Reduce the rows or use 'grafico': 'nenhum'",
            ));
        }
        if columns.len() - 1 > max_series {
            return Err(coded(
                "DSL_LIMITE_EXCEDIDO",
                "colunas",
                format!(
                    "{} series; the chart '{chart}' accepts up to {max_series}",
                    columns.len() - 1
                ),
                "Reduce the columns or use 'grafico': 'nenhum'",
            ));
        }
    }
    let mut categories: Vec<String> = Vec::new();
    let mut series: Vec<Vec<Value>> = vec![Vec::new(); columns.len() - 1];
    for (i, row) in rows.iter().enumerate() {
        let at = canvas_dsl::idx("linhas", i);
        let Some(cells) = row.as_array().filter(|r| r.len() == columns.len()) else {
            let got = row
                .as_array()
                .map(|r| r.len().to_string())
                .unwrap_or_else(|| "invalid shape".into());
            return Err(bad(
                &at,
                format!("row with {got}; expected {} cells", columns.len()),
                "Each row has the category and one numeric value per series, in the order of 'colunas'",
            ));
        };
        let label = match &cells[0] {
            Value::String(s) if !s.trim().is_empty() => s.trim().to_string(),
            Value::Number(n) if !n.to_string().trim().is_empty() => n.to_string(),
            other => {
                return Err(bad(
                    &canvas_dsl::idx(&at, 0),
                    format!("invalid category: {}", show(other)),
                    "Use a short text for the category",
                ));
            }
        };
        if label.chars().count() > 80 || label.contains('\n') {
            return Err(bad(
                &canvas_dsl::idx(&at, 0),
                "category with more than 80 characters or several lines",
                "Use a short one-line label",
            ));
        }
        categories.push(label);
        for (j, v) in cells[1..].iter().enumerate() {
            series[j].push(number(v, &canvas_dsl::idx(&at, j + 1))?);
        }
    }
    let sources = match p.get("fontes") {
        None | Some(Value::Null) => None,
        Some(Value::Array(a)) if a.iter().all(|f| f.is_string() || f.is_object()) => {
            Some(a.clone())
        }
        Some(_) => {
            return Err(bad(
                "fontes",
                "fontes must be a list",
                "Use the short notation (codigo:<repo>:<path>, doc:..., pesquisa:..., conversa:...)",
            ));
        }
    };
    let has_sources = sources.as_ref().is_some_and(|s| !s.is_empty());
    let provenance = match p.get("procedencia") {
        Some(v) if truthy(v) => v.clone(),
        _ => json!(if has_sources {
            "verificado"
        } else {
            "inferido"
        }),
    };
    if !provenance
        .as_str()
        .is_some_and(|s| PROVENANCES.contains(&s))
    {
        return Err(bad(
            "procedencia",
            format!("invalid provenance: {}", show(&provenance)),
            &format!("Use: {}", PROVENANCES.join(", ")),
        ));
    }
    let title = title_field(p)?;
    let table_rows: Vec<Value> = categories
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let mut r = vec![json!(c)];
            r.extend(series.iter().map(|s| s[i].clone()));
            Value::Array(r)
        })
        .collect();
    let mut table = json!({"id": format!("{pref}-tabela"), "tipo": "tabela",
        "colunas": columns.iter().map(|c| cut(c, 120)).collect::<Vec<_>>(), "linhas": table_rows});
    for (k, v) in &title {
        table[k.as_str()] = v.clone();
    }
    if let Some(u) = &unit {
        table["legenda"] = json!(format!("Unidade: {u}"));
    }
    let mut blocks = vec![table];
    if chart != "nenhum" {
        let mut seen: HashSet<String> = HashSet::new();
        let mut list = Vec::new();
        for (j, name) in columns[1..].iter().enumerate() {
            let mut sid = truncate_chars(&format!("{pref}-{}", slug(name, "s")), 60);
            if seen.contains(&sid) {
                sid = format!("{pref}-s{}", j + 1);
            }
            seen.insert(sid.clone());
            list.push(json!({"id": sid, "rotulo": cut(name, 80), "valores": series[j], "procedencia": provenance}));
        }
        let mut data = json!({"categorias": categories, "series": list});
        if let Some(u) = &unit {
            data["unidade"] = json!(u);
        }
        let mut block = json!({"id": format!("{pref}-grafico"), "tipo": "visual", "padrao": chart, "dados": data});
        for (k, v) in &title {
            block[k.as_str()] = v.clone();
        }
        blocks.push(block);
    }
    let mut res = json!({"blocos": blocks});
    if has_sources {
        res["fontes"] = Value::Array(sources.unwrap_or_default());
    }
    Ok((res, Vec::new()))
}

// ------------------------------------------------------------------ linha-tempo-tarefa

struct Event<'a> {
    at: String,
    kind: u8,
    id: &'a str,
    label: String,
    detail: String,
    node: &'a Node,
}

fn generate_timeline(
    env: &Env,
    p: &Map<String, Value>,
    pref: &str,
) -> Result<(Value, Vec<String>)> {
    let Some(raw) = p.get("tarefa").filter(|v| truthy(v)) else {
        return Err(bad(
            "tarefa",
            "give the task",
            "Use the task id (e.g. \"ie-582\"); it is the task tag of the nodes",
        ));
    };
    let (task, tag) = tasks::task_id(raw.as_str().unwrap_or_default()).map_err(|_| {
        bad(
            "tarefa",
            "give the task",
            "Use the task id (e.g. \"ie-582\"); it is the task tag of the nodes",
        )
    })?;
    let items: Vec<&Node> = env
        .world
        .graph
        .nodes
        .iter()
        .filter(|n| tasks::has_task_tag(&n.tags, &task))
        .collect();
    if items.is_empty() {
        return Err(coded(
            "DSL_REFERENCIA_INVALIDA",
            "tarefa",
            format!("no node with the tag {tag}"),
            "Check the task id; the nodes carry it in 'tags' (kg_search with task)",
        ));
    }
    let mut events: Vec<Event> = Vec::new();
    for n in &items {
        let by = n.provenance.created_by.as_str();
        events.push(Event {
            at: time::format(n.cycle.created_at),
            kind: 0,
            id: &n.id,
            label: format!("Criação: {}", n.title),
            detail: format!(
                "{}{}",
                n.id,
                if by.is_empty() {
                    String::new()
                } else {
                    format!(" · por {by}")
                }
            ),
            node: n,
        });
        for h in &n.cycle.history {
            let mut detail = format!(
                "{} · por {}",
                n.id,
                h.by.as_deref().unwrap_or("desconhecido")
            );
            if let Some(note) = h.note.as_deref().filter(|x| !x.is_empty()) {
                detail.push_str(&format!(" · {note}"));
            }
            if let Some(s) = h.session.as_deref().filter(|x| !x.is_empty()) {
                detail.push_str(&format!(" · sessão {s}"));
            }
            events.push(Event {
                at: time::format(h.at),
                kind: 1,
                id: &n.id,
                label: format!("Revalidação ({}): {}", result_label(h.result), n.title),
                detail,
                node: n,
            });
        }
    }
    events.sort_by(|a, b| (&a.at, a.kind, a.id).cmp(&(&b.at, b.kind, b.id)));
    let cycles: Vec<(&str, &Cycle)> = items.iter().map(|n| (n.id.as_str(), &n.cycle)).collect();
    let mut warnings = env.status_warning(&cycles, "tarefa");
    let total = events.len();
    let limit = env.limits.events;
    if total > limit {
        // the oldest revalidations go first
        let mut to_drop = total - limit;
        events.retain(|e| {
            if e.kind == 1 && to_drop > 0 {
                to_drop -= 1;
                false
            } else {
                true
            }
        });
        let cut_creations = events.len() as i64 - limit as i64;
        if events.len() > limit {
            events.drain(..events.len() - limit);
        }
        warnings.push(gen_warning(
            "tarefa",
            format!(
                "{} records omitted (the timeline accepts {limit} events)",
                total - events.len()
            ),
            &format!(
                "The oldest revalidations were omitted{}; use more than one generator with 'prefixo' or another task to see the rest",
                if cut_creations > 0 {
                    format!(" and the {cut_creations} oldest creations")
                } else {
                    String::new()
                }
            ),
        ));
    }
    let evs: Vec<Value> = events
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let when = format!("{} UTC", e.at.replace('T', " ").trim_end_matches('Z'));
            let obsolete = if env.status(&e.node.cycle) == Status::Obsolete {
                " · nó obsoleto"
            } else {
                ""
            };
            json!({"id": format!("{pref}-e{}", i + 1), "rotulo": cut(&e.label, 200), "quando": when,
                "detalhes": cut(&format!("{}{obsolete}", e.detail), 2000),
                "procedencia": env.provenance(!e.node.sources.is_empty(), &e.node.cycle)})
        })
        .collect();
    let title = match p.get("titulo") {
        Some(v) if truthy(v) => v.clone(),
        _ => json!(format!("Registros da tarefa {task}")),
    };
    let block = json!({"id": format!("{pref}-linha-tempo"), "tipo": "visual", "padrao": "linha-tempo", "dados": {"eventos": evs}, "titulo": title});
    let ids: Vec<String> = items.iter().map(|n| n.id.clone()).collect();
    Ok((
        json!({"blocos": [block], "tag": tag, "nos": ids, "warnings": warnings}),
        ids,
    ))
}

// ------------------------------------------------------------------ modelo

/// Keys whose value is structure (ids, enums, internal references, layout) and is copied as is.
const KEEP: &[&str] = &[
    "id",
    "tipo",
    "padrao",
    "variante",
    "importancia",
    "composicao",
    "densidade",
    "span",
    "nivel",
    "tendencia",
    "ordenada",
    "enfase",
    "apresentacao",
    "direcao",
    "distribuicao",
    "natureza",
    "procedencia",
    "tema",
    "versao",
    "de",
    "para",
    "pai",
    "bloco",
    "passo",
    "op",
    "papel",
    "inicial",
    "destaque",
    "foco",
    "perfil",
    "relacoes",
    "transicao",
    "duracao_ms",
    "profundidade",
    "bins",
    "linguagem",
    "inicio",
    "fim",
    "posicao",
    "estado",
    "alvo",
    "alvos",
];
/// In the script, `no` and `aresta` point to diagram ids (structure), not to graph nodes.
const SCRIPT_KEEP: [&str; 2] = ["no", "aresta"];
const TOP_OUT: [&str; 4] = ["nos", "fontes", "tags", "documentacao"];
const CONTENT_NUMBERS: [&str; 3] = ["valores", "valor", "linhas"];

fn kept(key: &str) -> bool {
    KEEP.contains(&key)
}

fn marker(path: &str, original: &str, who: &str) -> Value {
    let sample = cut(original, 50).replace(']', ")").replace('[', "(");
    json!(format!(
        "[[preencher: {path} — {who} (original: {sample})]]"
    ))
}

fn is_number(v: &Value) -> bool {
    matches!(v, Value::Number(_))
}

/// Copy with texts and content numbers replaced by markers; the structure is kept.
fn hollow(v: &Value, path: &str, key: &str, script: bool, pattern: Option<&Value>) -> Value {
    match v {
        Value::Object(o) => {
            let pattern = o.get("padrao").or(pattern);
            let mut out = Map::new();
            for (k, x) in o {
                if path.is_empty() && TOP_OUT.contains(&k.as_str()) {
                    continue;
                }
                let c = canvas_dsl::key(path, k);
                let value = if k == "roteiro" && path.is_empty() {
                    hollow(x, &c, k, true, pattern)
                } else if kept(k) || (script && SCRIPT_KEEP.contains(&k.as_str())) {
                    x.clone()
                } else if pattern.and_then(Value::as_str) == Some("dispersao")
                    && (k == "x" || k == "y")
                    && is_number(x)
                {
                    marker(&c, &x.to_string(), "valor numérico")
                } else {
                    hollow(x, &c, k, script, pattern)
                };
                out.insert(k.clone(), value);
            }
            Value::Object(out)
        }
        Value::Array(a) => Value::Array(
            a.iter()
                .enumerate()
                .map(|(i, x)| hollow(x, &canvas_dsl::idx(path, i), key, script, pattern))
                .collect(),
        ),
        Value::String(s) => {
            // `raiz` is an id (decision) or an object (tree): the string is kept, the object is walked
            if kept(key) || key == "raiz" || (script && SCRIPT_KEEP.contains(&key)) {
                v.clone()
            } else {
                marker(
                    path,
                    s,
                    if key == "codigo" {
                        "trecho de código"
                    } else {
                        "texto"
                    },
                )
            }
        }
        Value::Number(n) if CONTENT_NUMBERS.contains(&key) => {
            marker(path, &n.to_string(), "valor numérico")
        }
        other => other.clone(),
    }
}

fn generate_model(env: &Env, p: &Map<String, Value>) -> Result<(Value, Vec<String>)> {
    let Some(cid) = p
        .get("canvas")
        .and_then(Value::as_str)
        .filter(|c| !c.is_empty())
    else {
        return Err(bad(
            "canvas",
            "give the id of the source canvas",
            "Use canvas_list to see the ids",
        ));
    };
    crate::canvas::valid_id(cid).map_err(|e| KgError {
        path: Some("canvas".into()),
        ..e
    })?;
    let Some((_, doc)) = env.world.canvases.iter().find(|(id, _)| id == cid) else {
        return Err(coded(
            "DSL_REFERENCIA_INVALIDA",
            "canvas",
            format!("canvas not found: {cid}"),
            "List them with canvas_list",
        ));
    };
    let body = body_of(doc);
    let mut skeleton = hollow(&body, "", "", false, None);
    let mut res = Map::new();
    res.insert("canvas".into(), json!(cid));
    for field in ["blocos", "secoes"] {
        if let Some(v) = skeleton.as_object_mut().and_then(|o| o.shift_remove(field)) {
            res.insert(field.into(), v);
        }
    }
    res.entry("blocos").or_insert(json!([]));
    res.insert("topo".into(), skeleton);
    let n = canvas_dsl::markers(&Value::Object(res.clone()), "").len();
    res.insert("marcadores".into(), json!(n));
    let mut warnings = Vec::new();
    if body.get("documentacao").is_some() {
        warnings.push(gen_warning(
            "documentacao",
            "the field 'documentacao' (deep collection) is not copied into the model".into(),
            "Create the collection with the deep flow; the model covers sections and blocks",
        ));
    }
    if truthy(body.get("nos").unwrap_or(&Value::Null))
        || truthy(body.get("fontes").unwrap_or(&Value::Null))
    {
        warnings.push(gen_warning(
            "nos",
            "'nos', 'fontes' and 'tags' of the source canvas are not copied".into(),
            "Give the nodes and sources of the new document; the markers say what to fill in",
        ));
    }
    res.insert("warnings".into(), json!(warnings));
    Ok((Value::Object(res), Vec::new()))
}

// ------------------------------------------------------------------ entry

/// Parameters with English names turned into the canonical ones (an unknown key stays as it is).
fn canonical(params: &Map<String, Value>) -> Result<Map<String, Value>> {
    let mut out = Map::new();
    for (k, v) in params {
        let name = ALIASES
            .iter()
            .find(|(en, _)| en == k)
            .map(|(_, pt)| *pt)
            .unwrap_or(k);
        if out.insert(name.to_string(), v.clone()).is_some() {
            return Err(bad(
                k,
                format!("parameter given twice: {k}"),
                "Use one spelling of each parameter",
            ));
        }
    }
    Ok(out)
}

fn accepted(generator: &str) -> Vec<&'static str> {
    let own: &[&str] = match generator {
        "nos" => &["nos", "cartoes", "titulo"],
        "relacoes" => &["no", "profundidade", "titulo"],
        "dados" => &[
            "colunas",
            "linhas",
            "unidade",
            "grafico",
            "titulo",
            "fontes",
            "procedencia",
        ],
        "linha-tempo-tarefa" => &["tarefa", "titulo"],
        _ => &["canvas"],
    };
    let common: &[&str] = if generator == "modelo" {
        &COMMON[..1]
    } else {
        &COMMON
    };
    common.iter().chain(own).copied().collect()
}

fn run(env: &Env, params: &Value) -> Result<Value> {
    let Some(map) = params.as_object() else {
        return Err(bad(
            "",
            "the parameters must be a JSON object",
            "Send {\"generator\": ..., ...}",
        ));
    };
    let p = canonical(map)?;
    let g = p.get("gerador").cloned().unwrap_or(Value::Null);
    let Some(g) = g.as_str().filter(|g| GENERATORS.contains(g)) else {
        return Err(bad(
            "gerador",
            format!("unknown generator: {}", show(&g)),
            &format!("Use: {}", GENERATORS.join(", ")),
        ));
    };
    let ok = accepted(g);
    // the error names the key as the caller wrote it
    for k in map.keys() {
        let canon = ALIASES
            .iter()
            .find(|(en, _)| en == k)
            .map(|(_, pt)| *pt)
            .unwrap_or(k);
        if !ok.contains(&canon) {
            return Err(bad(
                canon,
                format!("unknown parameter for '{g}': {k}"),
                &format!("Accepted parameters: {}", ok[1..].join(", ")),
            ));
        }
    }
    let pref = if g == "modelo" {
        g.to_string()
    } else {
        prefix_of(&p, g)?
    };
    let (mut res, ids) = match g {
        "nos" => generate_nodes(env, &p, &pref)?,
        "relacoes" => generate_relations(env, &p, &pref)?,
        "dados" => generate_data(env, &p, &pref)?,
        "linha-tempo-tarefa" => generate_timeline(env, &p, &pref)?,
        _ => generate_model(env, &p)?,
    };
    if g != "modelo" {
        let extra = validate_output(env, &res["blocos"], &ids)?;
        if let Some(w) = res["warnings"].as_array_mut() {
            w.extend(extra);
        } else {
            res["warnings"] = json!(extra);
        }
    } else if res.get("warnings").is_none() {
        res["warnings"] = json!([]);
    }
    if res.get("warnings").is_none() {
        res["warnings"] = json!([]);
    }
    let mut out = Map::new();
    out.insert("generator".into(), json!(g));
    out.insert(
        "prefix".into(),
        if g == "modelo" {
            Value::Null
        } else {
            json!(pref)
        },
    );
    if let Value::Object(o) = res {
        out.extend(o);
    }
    Ok(Value::Object(out))
}

/// Every output must pass the canvas validator itself (guard against invalid blocks); returns the
/// quality warnings of the blocks (editorial ones depend on the final document).
fn validate_output(env: &Env, blocks: &Value, _ids: &[String]) -> Result<Vec<Value>> {
    let doc = json!({"versao": 1, "titulo": "gerado", "blocos": blocks});
    let options = env.world.options(&doc, None, false, false);
    match canvas_dsl::validate(&doc, &options) {
        Ok(w) => Ok(w
            .into_iter()
            .filter(|a| a["level"] == "quality" && a["path"] != "nos")
            .collect()),
        Err(e) => {
            let hint = e.hint.clone().filter(|h| !h.is_empty()).unwrap_or_else(|| {
                "Adjust the parameters (limits of rows, columns or nodes)".into()
            });
            Err(KgError {
                message: format!("the generated block is invalid: {}", e.message),
                hint: Some(hint),
                ..e
            })
        }
    }
}

impl Kg {
    /// Runs the generator named in `params` (`generator`/`gerador`); reads the graph, writes nothing.
    pub async fn canvas_generate(&self, project: &str, params: &Value) -> Result<Value> {
        self.canvas_generate_with(project, params, Limits::default(), time::now())
            .await
    }

    pub async fn canvas_generate_with(
        &self,
        project: &str,
        params: &Value,
        limits: Limits,
        now: Timestamp,
    ) -> Result<Value> {
        let world = self.world(project).await?;
        run(
            &Env {
                world: &world,
                now,
                limits,
            },
            params,
        )
    }
}

#[cfg(test)]
#[path = "canvas_generators_tests.rs"]
mod tests;
