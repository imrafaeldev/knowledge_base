//! Human representation of a Change: a derived `canvas.json` bound to revision/hash and referencing the normative
//! items (port of `normas/apresentacao.py`).
//!
//! The canvas is never normative. `norma` blocks cite items by id (`delta:`, `requisito:`, `cenario:`, `tarefa:`,
//! `decisao:`, `no:`) and what is shown is always resolved from the contract, the state and the specs at read time.
//! The narrative (ordinary blocks) is free to explain but creates no requirement.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::model::{
    Specs, applicable_scenarios, arr, has_normative_word, normative_items, requirement_of, s, strs,
};
use crate::canvas_dsl;

const ITEMS_PER_BLOCK: usize = 150;

fn at(path: &str, k: impl std::fmt::Display) -> String {
    let k = k.to_string();
    if k.chars().all(|c| c.is_ascii_digit()) {
        format!("{path}[{k}]")
    } else if path.is_empty() {
        k
    } else {
        format!("{path}.{k}")
    }
}

/// Every `norma` block at any depth, with its path.
pub fn norm_blocks(doc: &Value) -> Vec<(String, Value)> {
    fn visit(v: &Value, path: String, out: &mut Vec<(String, Value)>) {
        match v {
            Value::Object(o) => {
                if o.get("tipo").and_then(Value::as_str) == Some("norma") {
                    out.push((path, v.clone()));
                    return;
                }
                for (k, x) in o {
                    visit(x, at(&path, k), out);
                }
            }
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    visit(x, at(&path, i), out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for k in ["blocos", "secoes"] {
        if let Some(v) = doc.get(k) {
            visit(v, k.to_string(), &mut out);
        }
    }
    out
}

fn norm_group(prefix: &str, view: &str, items: &[String]) -> Vec<Value> {
    let parts: Vec<&[String]> = if items.is_empty() {
        vec![&[]]
    } else {
        items.chunks(ITEMS_PER_BLOCK).collect()
    };
    parts
        .iter()
        .enumerate()
        .map(|(i, p)| json!({"id": if i > 0 { format!("{prefix}-{}", i + 1) } else { prefix.to_string() }, "tipo": "norma", "visao": view, "itens": p}))
        .collect()
}

fn dedup(items: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    items
        .into_iter()
        .filter(|x| seen.insert(x.clone()))
        .collect()
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Default, deterministic canvas: references only. `narrative` (ordinary blocks) gets its own section.
pub fn generate(
    contract: &Value,
    revision: i64,
    hash: &str,
    graph_nodes: &HashSet<String>,
    narrative: Option<&Value>,
) -> Value {
    let deltas: Vec<String> = arr(contract, "deltas")
        .iter()
        .map(|d| format!("delta:{}", s(d, "id")))
        .collect();
    let reqs = dedup(
        arr(contract, "deltas")
            .iter()
            .map(|d| format!("requisito:{}#{}", s(d, "capacidade"), s(d, "requisito")))
            .collect(),
    );
    let scenarios: Vec<String> = applicable_scenarios(contract)
        .iter()
        .map(|c| format!("cenario:{}", s(c, "ref")))
        .collect();
    let decisions: Vec<String> = arr(contract, "decisoes")
        .iter()
        .map(|d| format!("decisao:{}", s(d, "id")))
        .collect();
    let tasks: Vec<String> = arr(contract, "tarefas")
        .iter()
        .map(|t| format!("tarefa:{}", s(t, "id")))
        .collect();
    let cited: Vec<String> = dedup(
        arr(contract, "deltas")
            .iter()
            .flat_map(|d| {
                d.get("conteudo")
                    .map(|c| strs(c, "nos"))
                    .unwrap_or_default()
            })
            .filter(|n| graph_nodes.contains(n))
            .collect(),
    )
    .into_iter()
    .take(60)
    .collect();
    let mut sections = vec![
        json!({"id": "visao-geral", "titulo": "Objetivo e escopo", "blocos": norm_group("escopo", "escopo", &[])}),
    ];
    if let Some(n) =
        narrative.filter(|n| !n.is_null() && n.as_array().is_none_or(|a| !a.is_empty()))
    {
        sections.push(json!({"id": "narrativa", "titulo": "Explicação", "blocos": n}));
    }
    if !deltas.is_empty() {
        sections.push(json!({"id": "mudancas", "titulo": "Antes e depois", "blocos": norm_group("deltas", "comparacao", &deltas)}));
    }
    if !reqs.is_empty() || !scenarios.is_empty() {
        let all: Vec<String> = reqs.iter().chain(scenarios.iter()).cloned().collect();
        sections.push(json!({"id": "requisitos", "titulo": "Requisitos e cenários", "blocos": norm_group("reqs", "requisitos", &all)}));
    }
    if !decisions.is_empty() {
        sections.push(json!({"id": "decisoes", "titulo": "Decisões", "blocos": norm_group("dec", "decisoes", &decisions)}));
    }
    if !tasks.is_empty() {
        let mut blocks = norm_group("tarefas", "tarefas", &tasks);
        blocks.push(json!({"id": "fluxo", "tipo": "norma", "visao": "fluxo", "itens": tasks.iter().take(60).collect::<Vec<_>>()}));
        sections.push(json!({"id": "tarefas", "titulo": "Tarefas e fluxo", "blocos": blocks}));
    }
    sections.push(json!({"id": "progresso", "titulo": "Progresso", "blocos": norm_group("progresso", "progresso", &[])}));
    let mut impact = norm_group("impacto", "impacto", &[]);
    if !cited.is_empty() {
        impact.push(json!({"id": "nos", "tipo": "norma", "visao": "grafo", "itens": cited.iter().take(40).map(|n| format!("no:{n}")).collect::<Vec<_>>()}));
    }
    sections.push(json!({"id": "impacto", "titulo": "Impacto e conflitos", "blocos": impact}));
    sections.push(json!({"id": "conformidade", "titulo": "Evidências e conformidade", "blocos": norm_group("conformidade", "conformidade", &[])}));
    let mut doc = json!({
        "versao": 1, "titulo": truncate(s(contract, "titulo"), 200), "descricao": truncate(s(contract, "objetivo"), 600),
        "mudanca": {"id": s(contract, "id"), "revisao": revision, "hash": hash}, "secoes": sections,
    });
    if !cited.is_empty() {
        doc["nos"] = json!(cited.iter().take(64).collect::<Vec<_>>());
    }
    doc
}

/// Regenerates the canvas for a revision, keeping the narrative (`narrativa` section) of the previous presentation.
pub fn update(
    canvas: Option<&Value>,
    contract: &Value,
    revision: i64,
    hash: &str,
    graph_nodes: &HashSet<String>,
) -> Value {
    let narrative = canvas.and_then(|c| {
        arr(c, "secoes")
            .iter()
            .find(|x| s(x, "id") == "narrativa")
            .and_then(|x| x.get("blocos"))
            .cloned()
    });
    generate(contract, revision, hash, graph_nodes, narrative.as_ref())
}

/// `atual`, `desatualizada` or `ausente` (only the bound revision/hash; coverage is checked by `validate`).
pub fn situation(canvas: Option<&Value>, revision: i64, hash: &str) -> &'static str {
    let Some(c) = canvas.filter(|c| !c.is_null()) else {
        return "ausente";
    };
    let m = c.get("mudanca").cloned().unwrap_or(json!({}));
    if m.get("revisao").and_then(Value::as_i64) == Some(revision)
        && m.get("hash").and_then(Value::as_str) == Some(hash)
    {
        "atual"
    } else {
        "desatualizada"
    }
}

/// What resolution needs: contract, state, specs, graph nodes and, optionally, the reports.
pub struct Context<'a> {
    pub contract: &'a Value,
    pub state: &'a Value,
    pub revision: i64,
    pub hash: &'a str,
    pub specs: &'a Specs,
    pub nodes: &'a HashSet<String>,
    pub impact: Option<Value>,
    pub conflicts: Option<Vec<Value>>,
    pub conformance: Option<Value>,
}

fn problem(code: &str, path: &str, message: impl Into<String>, hint: &str) -> Value {
    let mut p = json!({"code": code, "path": path, "message": message.into()});
    if !hint.is_empty() {
        p["hint"] = hint.into();
    }
    p
}

/// Problems that keep `canvas` from being published as the full presentation of the revision, and warnings.
pub fn validate(canvas: &Value, ctx: &Context) -> (Vec<Value>, Vec<Value>) {
    let mut problems = Vec::new();
    let mut warnings = Vec::new();
    if !canvas.is_object() {
        return (
            vec![problem(
                "APRESENTACAO_INVALIDA",
                "",
                "the canvas must be a JSON object",
                "",
            )],
            vec![],
        );
    }
    let cid = s(ctx.contract, "id");
    match canvas.get("mudanca") {
        Some(m) if m.is_object() && s(m, "id") == cid => {
            if m.get("revisao").and_then(Value::as_i64) != Some(ctx.revision)
                || s(m, "hash") != ctx.hash
            {
                problems.push(problem(
                    "APRESENTACAO_DESATUALIZADA",
                    "mudanca",
                    format!("the canvas cites revision {} and the current one is {}", m.get("revisao").cloned().unwrap_or(Value::Null), ctx.revision),
                    "Regenerate the presentation for the current revision (kg_change_publish_canvas without a canvas)",
                ));
            }
        }
        _ => problems.push(problem(
            "APRESENTACAO_INVALIDA",
            "mudanca",
            "the canvas must declare the Change in 'mudanca' {id, revisao, hash}",
            "",
        )),
    }
    let known = normative_items(ctx.contract);
    let mut cited = HashSet::new();
    for (path, block) in norm_blocks(canvas) {
        for (i, r) in arr(&block, "itens").iter().enumerate() {
            let Some(r) = r.as_str() else { continue };
            if let Some(n) = r.strip_prefix("no:") {
                if !ctx.nodes.contains(n) {
                    problems.push(problem(
                        "REFERENCIA_NORMATIVA_INVALIDA",
                        &format!("{path}.itens[{i}]"),
                        format!("missing node: {n}"),
                        "",
                    ));
                }
            } else if !known.iter().any(|(k, _, _)| k == r) {
                problems.push(problem(
                    "REFERENCIA_NORMATIVA_INVALIDA",
                    &format!("{path}.itens[{i}]"),
                    format!("missing item or one from another revision: {r}"),
                    "",
                ));
            }
            cited.insert(r.to_string());
        }
    }
    let missing: Vec<&String> = known
        .iter()
        .filter(|(k, _, req)| *req && !cited.contains(k))
        .map(|(k, _, _)| k)
        .collect();
    if !missing.is_empty() {
        let shown: Vec<&str> = missing.iter().take(20).map(|x| x.as_str()).collect();
        let mut p = problem(
            "COBERTURA_INCOMPLETA",
            "secoes",
            format!(
                "{} normative item(s) without a reference in the canvas: {}",
                missing.len(),
                shown.join(", ")
            ),
            "Cite each id in a 'norma' block",
        );
        p["items"] = json!(missing);
        problems.push(p);
    }
    for (path, text) in narrative(canvas) {
        if has_normative_word(&text) {
            warnings.push(json!({"path": path, "message": "narrative with a normative word: requirements only come from the contract (change.toon); free text creates no obligation"}));
        }
    }
    let options = canvas_dsl::Options {
        nodes: Some(ctx.nodes.clone()),
        ..Default::default()
    };
    if let Err(e) = canvas_dsl::validate(canvas, &options) {
        problems.push(problem(
            &e.code,
            e.path.as_deref().unwrap_or(""),
            e.message,
            e.hint.as_deref().unwrap_or(""),
        ));
    }
    if problems.is_empty() {
        // the contract already passed the secret check when it was written
        let options = canvas_dsl::Options {
            nodes: Some(ctx.nodes.clone()),
            secret_confirmed: true,
            ..Default::default()
        };
        if let Err(e) = canvas_dsl::validate(&resolve(canvas, ctx), &options) {
            if e.code == "DSL_LIMITE_EXCEDIDO" {
                warnings.push(json!({"path": e.path, "message": format!("large resolved view: {}", e.message)}));
            } else {
                problems.push(problem(
                    &e.code,
                    e.path.as_deref().unwrap_or(""),
                    e.message,
                    e.hint.as_deref().unwrap_or(""),
                ));
            }
        }
    }
    (problems, warnings)
}

fn narrative(canvas: &Value) -> Vec<(String, String)> {
    fn visit(v: &Value, path: String, out: &mut Vec<(String, String)>) {
        match v {
            Value::Object(o) => {
                if o.get("tipo").and_then(Value::as_str) == Some("norma") {
                    return;
                }
                for (k, x) in o {
                    if !["id", "tipo", "no", "mudanca", "nos", "fontes"].contains(&k.as_str()) {
                        visit(x, at(&path, k), out);
                    }
                }
            }
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    visit(x, at(&path, i), out);
                }
            }
            Value::String(t) => out.push((path, t.clone())),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for k in ["blocos", "secoes"] {
        if let Some(v) = canvas.get(k) {
            visit(v, k.to_string(), &mut out);
        }
    }
    out
}

// ------------------------------------------------------------------ resolution (data from the canonical source)

fn clip(t: &Value, max: usize) -> String {
    let raw = match t {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let t = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = if t.is_empty() { "—".to_string() } else { t };
    if t.chars().count() <= max {
        t
    } else {
        t.chars().take(max - 1).collect::<String>() + "…"
    }
}

fn c(t: impl Into<Value>) -> String {
    clip(&t.into(), 1000)
}

fn md(bid: &str, text: &str) -> Vec<Value> {
    let text = text.replace("[[preencher:", "[ [preencher:");
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mut n = 0;
    loop {
        let chunk: String = chars[i..(i + 19000).min(chars.len())].iter().collect();
        out.push(json!({"id": if n > 0 { format!("{bid}-{n}") } else { bid.to_string() }, "tipo": "markdown", "texto": chunk}));
        i += 19000;
        n += 1;
        if i >= chars.len() {
            break;
        }
    }
    out
}

fn empty(bid: &str, text: &str) -> Vec<Value> {
    vec![json!({"id": bid, "tipo": "aviso", "variante": "info", "texto": text})]
}

fn table(bid: &str, columns: &[&str], rows: Vec<Vec<Value>>, none: &str) -> Vec<Value> {
    if rows.is_empty() {
        return empty(bid, none);
    }
    rows.chunks(100)
        .enumerate()
        .map(|(i, chunk)| {
            json!({"id": if i > 0 { format!("{bid}-{}", i) } else { bid.to_string() }, "tipo": "tabela", "colunas": columns,
                "linhas": chunk.iter().map(|r| r.iter().map(|x| c(x.clone())).collect::<Vec<_>>()).collect::<Vec<_>>()})
        })
        .collect()
}

fn requirement_md(name: &str, content: &Value) -> String {
    let mut parts = vec![format!("**{name}**"), s(content, "enunciado").to_string()];
    for sc in arr(content, "cenarios") {
        let steps: Vec<String> = strs(sc, "passos")
            .iter()
            .map(|p| format!("- {p}"))
            .collect();
        parts.push(format!(
            "*Cenário: {}*\n{}",
            s(sc, "nome"),
            steps.join("\n")
        ));
    }
    parts
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn label(state: &str) -> String {
    match state {
        "em-andamento" => "em andamento",
        "concluida" => "concluída",
        "nao-verificado" => "não verificado",
        "medio" => "médio",
        "em-implementacao" => "em implementação",
        other => other,
    }
    .to_string()
}

fn operation_label(op: &str) -> &str {
    match op {
        "adicionar" => "Novo requisito",
        "modificar" => "Requisito alterado",
        "renomear" => "Requisito renomeado",
        "remover" => "Requisito removido",
        other => other,
    }
}

/// Requirement the delta starts from: the one kept at consolidation (none if it was added) or the current one.
fn before(ctx: &Context, delta: &Value) -> (Option<Value>, bool) {
    if let Some(cons) = ctx.state.get("consolidacao").filter(|c| !c.is_null()) {
        // after archiving, the current spec is already the "after": never the "before"
        return (
            cons.get("antes")
                .and_then(|a| a.get(s(delta, "id")))
                .filter(|x| !x.is_null())
                .cloned(),
            false,
        );
    }
    let current =
        requirement_of(ctx.specs.get(s(delta, "capacidade")), s(delta, "requisito")).cloned();
    let divergent = current.as_ref().is_some_and(|cur| {
        delta
            .get("base")
            .filter(|b| !b.is_null())
            .is_some_and(|b| cur.get("hash") != b.get("hash"))
    });
    (current, divergent)
}

fn grid(bid: &str, blocks: Vec<Value>) -> Vec<Value> {
    blocks.chunks(12).enumerate().map(|(i, ch)| json!({"id": if i > 0 { format!("{bid}-{}", i) } else { bid.to_string() }, "tipo": "grade", "blocos": ch})).collect()
}

fn metric(bid: &str, label: &str, value: impl Into<Value>, context: Option<String>) -> Value {
    let mut m =
        json!({"id": bid, "tipo": "metrica", "rotulo": label, "valor": clip(&value.into(), 60)});
    if let Some(cx) = context.filter(|x| !x.is_empty()) {
        m["contexto"] = clip(&Value::String(cx), 300).into();
    }
    m
}

fn v_scope(bid: &str, ctx: &Context) -> Vec<Value> {
    let k = ctx.contract;
    let mut out = md(bid, &format!("**Objetivo.** {}", s(k, "objetivo")));
    let motivation = s(k, "motivacao");
    // OpenSpec imports repeat the goal as motivation: showing it twice only tires the reader
    if !motivation.is_empty()
        && clip(&json!(motivation), 1_000_000) != clip(&json!(s(k, "objetivo")), 1_000_000)
    {
        out.extend(md(
            &format!("{bid}-motivacao"),
            &format!("**Motivação.** {motivation}"),
        ));
    }
    let list = |xs: Vec<String>, none: &str| {
        if xs.is_empty() {
            none.to_string()
        } else {
            xs.iter()
                .map(|x| format!("- {x}"))
                .collect::<Vec<_>>()
                .join("\n")
        }
    };
    let scope = strs(k, "escopo");
    let non = strs(k, "naoObjetivos");
    let limits = vec![
        json!({"id": format!("{bid}-dentro"), "tipo": "markdown", "titulo": format!("No escopo ({})", scope.len()), "texto": truncate(&list(scope, "_Nada declarado._"), 20000)}),
        json!({"id": format!("{bid}-fora"), "tipo": "markdown", "titulo": format!("Fora do escopo ({})", non.len()), "texto": truncate(&list(non, "_Nenhum não objetivo declarado._"), 20000)}),
    ];
    out.extend(grid(&format!("{bid}-limites"), limits));
    if !s(k, "design").is_empty() {
        out.push(json!({"id": format!("{bid}-design-t"), "tipo": "cabecalho", "texto": "Design", "nivel": 3}));
        out.extend(md(&format!("{bid}-design"), s(k, "design")));
    }
    let deps = strs(k, "dependencias");
    if !deps.is_empty() {
        out.extend(md(
            &format!("{bid}-depende"),
            &format!(
                "**Depende de:** {}",
                deps.iter()
                    .map(|d| format!("`{d}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ));
    }
    out
}

fn v_comparison(bid: &str, items: &[String], ctx: &Context) -> Vec<Value> {
    let mut out = Vec::new();
    let deltas = arr(ctx.contract, "deltas");
    for (n, r) in items
        .iter()
        .filter_map(|r| r.strip_prefix("delta:"))
        .enumerate()
    {
        let Some(d) = deltas.iter().find(|d| s(d, "id") == r) else {
            continue;
        };
        let (mut prev, divergent) = before(ctx, d);
        let op = s(d, "operacao");
        let name = [
            s(d, "novoNome"),
            s(d, "nome"),
            prev.as_ref().map(|p| s(p, "nome")).unwrap_or(""),
        ]
        .into_iter()
        .find(|x| !x.is_empty())
        .unwrap_or(s(d, "requisito"))
        .to_string();
        out.push(json!({"id": format!("{bid}-t{n}"), "tipo": "cabecalho", "texto": clip(&json!(format!("{} · {name} · {}", operation_label(op), s(d, "capacidade"))), 200), "nivel": 3}));
        if divergent {
            out.push(json!({"id": format!("{bid}-d{n}"), "tipo": "aviso", "variante": "atencao", "texto": "A baseline mudou depois que este delta foi escrito: exige rebase explícito."}));
        }
        let mut text_before = prev
            .as_ref()
            .map(|p| requirement_md(s(p, "nome"), p))
            .unwrap_or("_Não existe na especificação vigente._".into());
        if s(ctx.state, "estado") == "arquivada"
            && ctx.state.get("consolidacao").is_none_or(Value::is_null)
        {
            prev = None;
            text_before =
                "_Mudança arquivada importada: a versão anterior não está disponível no kg._"
                    .into();
        }
        let after = match op {
            "adicionar" => requirement_md(s(d, "nome"), &d["conteudo"]),
            "modificar" => {
                let rename = deltas
                    .iter()
                    .find(|x| {
                        s(x, "operacao") == "renomear"
                            && s(x, "capacidade") == s(d, "capacidade")
                            && s(x, "requisito") == s(d, "requisito")
                    })
                    .map(|x| s(x, "novoNome").to_string());
                let nm = rename
                    .or_else(|| {
                        prev.as_ref()
                            .map(|p| s(p, "nome").to_string())
                            .filter(|x| !x.is_empty())
                    })
                    .unwrap_or(s(d, "requisito").into());
                let mut t = requirement_md(&nm, &d["conteudo"]);
                let removed = strs(d, "cenariosRemovidos");
                if !removed.is_empty() {
                    t.push_str(&format!("\n\nCenários removidos: {}", removed.join(", ")));
                }
                t
            }
            "renomear" => {
                if let Some(p) = &prev {
                    text_before = format!("**{}**", s(p, "nome"));
                }
                format!(
                    "**{}**\n\nMesma identidade (`{}`), histórico preservado.",
                    s(d, "novoNome"),
                    s(d, "requisito")
                )
            }
            _ => format!("_Removido._\n\nMotivo: {}", s(d, "motivo")),
        };
        if text_before.chars().count() <= 1900 && after.chars().count() <= 1900 {
            out.push(json!({"id": format!("{bid}-c{n}"), "tipo": "comparacao", "colunas": [{"titulo": "Antes", "texto": text_before}, {"titulo": "Depois", "texto": after, "destaque": true}]}));
        } else {
            out.extend(md(
                &format!("{bid}-a{n}"),
                &format!("### Antes\n\n{text_before}"),
            ));
            out.extend(md(
                &format!("{bid}-p{n}"),
                &format!("### Depois\n\n{after}"),
            ));
        }
    }
    if out.is_empty() {
        empty(bid, "Nenhum delta.")
    } else {
        out
    }
}

fn v_requirements(bid: &str, items: &[String], ctx: &Context) -> Vec<Value> {
    let scen = applicable_scenarios(ctx.contract);
    let mut reqs: Vec<(String, Vec<Value>)> = Vec::new();
    for r in items {
        if let Some(x) = r.strip_prefix("requisito:") {
            if !reqs.iter().any(|(k, _)| k == x) {
                reqs.push((x.into(), vec![]));
            }
        } else if let Some(x) = r.strip_prefix("cenario:")
            && let Some(sc) = scen.iter().find(|c| s(c, "ref") == x)
        {
            let req = s(sc, "requisito").to_string();
            match reqs.iter_mut().find(|(k, _)| *k == req) {
                Some((_, v)) => v.push(sc["cenario"].clone()),
                None => reqs.push((req, vec![sc["cenario"].clone()])),
            }
        }
    }
    let mut out = Vec::new();
    for (n, (r, scenarios)) in reqs.iter().enumerate() {
        let (cap, rid) = r.split_once('#').unwrap_or((r, ""));
        let deltas: Vec<&Value> = arr(ctx.contract, "deltas")
            .iter()
            .filter(|d| s(d, "capacidade") == cap && s(d, "requisito") == rid)
            .collect();
        let content = deltas
            .iter()
            .find_map(|d| d.get("conteudo").filter(|c| !c.is_null()));
        let current = requirement_of(ctx.specs.get(cap), rid);
        let name = deltas
            .iter()
            .find_map(|d| {
                [s(d, "novoNome"), s(d, "nome")]
                    .into_iter()
                    .find(|x| !x.is_empty())
            })
            .or_else(|| current.map(|c| s(c, "nome")).filter(|x| !x.is_empty()))
            .unwrap_or(rid);
        let statement = content
            .or(current)
            .map(|c| s(c, "enunciado"))
            .filter(|x| !x.is_empty())
            .unwrap_or("_Requisito removido por esta Change._");
        let mut parts = vec![
            format!("### {name}"),
            format!("`{r}`"),
            statement.to_string(),
        ];
        for sc in scenarios {
            let steps: Vec<String> = strs(sc, "passos")
                .iter()
                .map(|p| format!("- {p}"))
                .collect();
            parts.push(format!(
                "**Cenário: {}** (`{}`)\n{}",
                s(sc, "nome"),
                s(sc, "id"),
                steps.join("\n")
            ));
        }
        out.extend(md(&format!("{bid}-r{n}"), &parts.join("\n\n")));
    }
    if out.is_empty() {
        empty(bid, "Nenhum requisito.")
    } else {
        out
    }
}

fn v_decisions(bid: &str, items: &[String], ctx: &Context) -> Vec<Value> {
    let all = arr(ctx.contract, "decisoes");
    let cited: Vec<&Value> = items
        .iter()
        .filter_map(|r| r.strip_prefix("decisao:"))
        .filter_map(|id| all.iter().find(|d| s(d, "id") == id))
        .collect();
    if cited.is_empty() {
        return empty(bid, "Nenhuma decisão.");
    }
    if cited
        .iter()
        .all(|d| s(d, "titulo").chars().count() <= 200 && s(d, "texto").chars().count() <= 2000)
    {
        let long = cited.iter().any(|d| s(d, "texto").chars().count() > 600);
        return cited
            .chunks(24)
            .enumerate()
            .map(|(i, ch)| {
                let mut b = json!({"id": if i > 0 { format!("{bid}-{}", i) } else { bid.to_string() }, "tipo": "cartoes",
                    "itens": ch.iter().map(|d| json!({"titulo": s(d, "titulo"), "texto": s(d, "texto"), "rotulo": clip(&d["id"], 60)})).collect::<Vec<_>>()});
                if long {
                    b["composicao"] = "pilha".into();
                }
                b
            })
            .collect();
    }
    md(
        bid,
        &cited
            .iter()
            .map(|d| {
                format!(
                    "### {}\n\n`{}`\n\n{}",
                    s(d, "titulo"),
                    s(d, "id"),
                    s(d, "texto")
                )
            })
            .collect::<Vec<_>>()
            .join("\n\n"),
    )
}

fn cited_tasks<'a>(items: &[String], ctx: &'a Context) -> Vec<&'a Value> {
    let all = arr(ctx.contract, "tarefas");
    items
        .iter()
        .filter_map(|r| r.strip_prefix("tarefa:"))
        .filter_map(|id| all.iter().find(|t| s(t, "id") == id))
        .collect()
}

fn task_state<'a>(ctx: &'a Context, id: &str) -> &'a Value {
    static EMPTY: Value = Value::Null;
    ctx.state
        .get("tarefas")
        .and_then(|t| t.get(id))
        .unwrap_or(&EMPTY)
}

fn v_tasks(bid: &str, items: &[String], ctx: &Context) -> Vec<Value> {
    let rows = cited_tasks(items, ctx)
        .iter()
        .map(|t| {
            let op = task_state(ctx, s(t, "id"));
            let status = op
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("pendente");
            let deps = strs(t, "depende");
            vec![
                t["id"].clone(),
                t["titulo"].clone(),
                json!(
                    op.get("nivel")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .unwrap_or("não classificada".into())
                ),
                json!(
                    op.get("justificativa")
                        .and_then(Value::as_str)
                        .unwrap_or("—")
                ),
                json!(label(status)),
                json!(if deps.is_empty() {
                    "—".to_string()
                } else {
                    deps.join(", ")
                }),
            ]
        })
        .collect();
    table(
        bid,
        &[
            "ID",
            "Tarefa",
            "Nível",
            "Motivo do nível",
            "Estado",
            "Depende de",
        ],
        rows,
        "Nenhuma tarefa.",
    )
}

fn v_flow(bid: &str, items: &[String], ctx: &Context) -> Vec<Value> {
    let tasks: Vec<&Value> = cited_tasks(items, ctx).into_iter().take(60).collect();
    if tasks.is_empty() {
        return empty(bid, "Nenhuma tarefa.");
    }
    let id_of = |id: &str| {
        tasks
            .iter()
            .position(|t| s(t, "id") == id)
            .map(|i| format!("t{i}"))
    };
    let nodes: Vec<Value> = tasks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let op = task_state(ctx, s(t, "id"));
            json!({"id": format!("t{i}"), "rotulo": clip(&json!(format!("{} · {}", s(t, "id"), s(t, "titulo"))), 90),
                "natureza": clip(&json!(op.get("nivel").and_then(Value::as_str).unwrap_or("sem nível")), 40),
                "detalhes": clip(&json!(format!("Estado: {}. {}", op.get("status").and_then(Value::as_str).unwrap_or("pendente"), s(t, "titulo"))), 1000)})
        })
        .collect();
    let edges: Vec<Value> = tasks
        .iter()
        .flat_map(|t| {
            strs(t, "depende")
                .into_iter()
                .filter_map(|d| id_of(&d))
                .map(|from| json!({"de": from, "para": id_of(s(t, "id"))}))
                .collect::<Vec<_>>()
        })
        .take(120)
        .collect();
    vec![json!({"id": bid, "tipo": "diagrama", "nos": nodes, "arestas": edges, "direcao": "TB"})]
}

fn v_progress(bid: &str, ctx: &Context) -> Vec<Value> {
    let tasks = arr(ctx.contract, "tarefas");
    let done = tasks
        .iter()
        .filter(|t| s(task_state(ctx, s(t, "id")), "status") == "concluida")
        .count();
    let approval = ctx.state.get("aprovacao").filter(|a| !a.is_null());
    let pct = if tasks.is_empty() {
        0
    } else {
        (100.0 * done as f64 / tasks.len() as f64).round() as i64
    };
    grid(
        bid,
        vec![
            metric(
                &format!("{bid}-estado"),
                "Estado",
                label(s(ctx.state, "estado")),
                Some(format!("revisão {}", ctx.revision)),
            ),
            metric(
                &format!("{bid}-tarefas"),
                "Tarefas concluídas",
                format!("{done}/{}", tasks.len()),
                Some(if tasks.is_empty() {
                    "nenhuma tarefa no plano".into()
                } else {
                    format!("{pct}% do plano")
                }),
            ),
            metric(
                &format!("{bid}-aprovacao"),
                "Aprovação",
                approval
                    .map(|a| s(a, "aprovadoPor").to_string())
                    .unwrap_or("pendente".into()),
                Some(
                    approval
                        .map(|a| format!("revisão {} em {}", a["revisao"], s(a, "em")))
                        .unwrap_or("nenhuma aprovação válida para a revisão atual".into()),
                ),
            ),
        ],
    )
}

fn v_impact(bid: &str, ctx: &Context) -> Vec<Value> {
    let Some(r) = &ctx.impact else {
        return empty(bid, "Relatório de impacto indisponível nesta leitura.");
    };
    let rows: Vec<Vec<Value>> = arr(r, "entidades")
        .iter()
        .map(|e| {
            let path = strs(e, "caminho");
            vec![
                e["id"].clone(),
                json!(e.get("titulo").and_then(Value::as_str).unwrap_or("—")),
                e["grau"].clone(),
                json!(if path.is_empty() {
                    "—".into()
                } else {
                    path.join(" → ")
                }),
                e["motivo"].clone(),
            ]
        })
        .collect();
    let conflicts = ctx.conflicts.clone().unwrap_or_default();
    let blocking = conflicts.iter().filter(|x| x["bloqueia"] == true).count();
    let gaps = arr(r, "lacunas");
    let mut out = grid(
        &format!("{bid}-resumo"),
        vec![
            metric(
                &format!("{bid}-r-ent"),
                "Entidades alcançadas",
                arr(r, "entidades").len(),
                Some(format!("profundidade {}", r["profundidade"])),
            ),
            metric(
                &format!("{bid}-r-lac"),
                "Lacunas",
                gaps.len(),
                Some(if gaps.is_empty() {
                    "tudo ligado ao grafo".into()
                } else {
                    "requisitos sem ligação no grafo".into()
                }),
            ),
            metric(
                &format!("{bid}-r-con"),
                "Conflitos bloqueantes",
                blocking,
                Some(if conflicts.is_empty() {
                    "nenhum conflito detectado".into()
                } else {
                    format!("{} detectado(s) no total", conflicts.len())
                }),
            ),
        ],
    );
    out.extend(table(
        &format!("{bid}-e"),
        &["Entidade", "Título", "Grau", "Caminho", "Motivo"],
        rows,
        "Nenhuma entidade ligada a esta Change.",
    ));
    out.extend(table(
        &format!("{bid}-l"),
        &["Requisito ou item", "Lacuna"],
        gaps.iter()
            .map(|x| vec![x["item"].clone(), x["motivo"].clone()])
            .collect(),
        "Nenhuma lacuna identificada.",
    ));
    out.extend(table(
        &format!("{bid}-k"),
        &["Conflito", "Gravidade", "Outras Changes", "Situação"],
        conflicts
            .iter()
            .map(|x| {
                let others = strs(x, "outras");
                vec![
                    x["mensagem"].clone(),
                    x["gravidade"].clone(),
                    json!(if others.is_empty() {
                        "baseline".into()
                    } else {
                        others.join(", ")
                    }),
                    json!(if x["bloqueia"] == true {
                        "bloqueia"
                    } else if x.get("resolucao").is_some() {
                        "resolvido"
                    } else {
                        "aviso"
                    }),
                ]
            })
            .collect(),
        "Nenhum conflito detectado.",
    ));
    out.push(json!({"id": format!("{bid}-n"), "tipo": "aviso", "variante": "info",
        "texto": format!("Revisão {}, profundidade {}. A análise cobre só o que o grafo conhece: não é garantia de cobertura completa.", r["revisao"], r["profundidade"])}));
    out
}

fn v_conformance(bid: &str, ctx: &Context) -> Vec<Value> {
    let Some(m) = &ctx.conformance else {
        return empty(bid, "Matriz de conformidade indisponível nesta leitura.");
    };
    let scen = arr(m, "cenarios");
    if scen.is_empty() {
        return empty(bid, "Nenhum cenário aplicável.");
    }
    let proof = |e: &Value| {
        if s(e, "tipo") == "excecao" {
            format!("exceção registrada por {}", s(e, "por"))
        } else {
            format!(
                "{} {} por {} ({})",
                if s(e, "tipo") == "teste" {
                    "teste"
                } else {
                    "inspeção"
                },
                s(e, "resultado"),
                s(e, "por"),
                e.get("origem").and_then(Value::as_str).unwrap_or("None")
            )
        }
    };
    let rows: Vec<Vec<Value>> = scen
        .iter()
        .map(|x| {
            let evs: Vec<String> = arr(x, "evidencias").iter().map(proof).collect();
            vec![
                x["ref"].clone(),
                json!(
                    label(s(x, "estado"))
                        + if x.get("excecao").is_some() {
                            " (exceção aprovada)"
                        } else {
                            ""
                        }
                ),
                json!(x.get("motivo").and_then(Value::as_str).unwrap_or("—")),
                json!(if evs.is_empty() {
                    "nenhuma".into()
                } else {
                    evs.join("; ")
                }),
            ]
        })
        .collect();
    let count = |st: &str| scen.iter().filter(|x| s(x, "estado") == st).count();
    let exceptions = scen.iter().filter(|x| x.get("excecao").is_some()).count();
    let pending_exceptions = scen
        .iter()
        .filter(|x| x.get("excecao").is_some() && s(x, "estado") != "aprovado")
        .count();
    let mut out = grid(
        &format!("{bid}-resumo"),
        vec![
            metric(
                &format!("{bid}-r-total"),
                "Cenários aplicáveis",
                scen.len(),
                None,
            ),
            metric(
                &format!("{bid}-r-ok"),
                "Com evidência aprovada",
                count("aprovado"),
                Some(format!(
                    "{}% dos cenários",
                    (100.0 * count("aprovado") as f64 / scen.len() as f64).round() as i64
                )),
            ),
            metric(
                &format!("{bid}-r-exc"),
                "Exceções aprovadas",
                exceptions,
                None,
            ),
            metric(
                &format!("{bid}-r-pend"),
                "Sem verificação",
                scen.len() - count("aprovado") - pending_exceptions,
                None,
            ),
        ],
    );
    out.extend(table(
        bid,
        &["Cenário", "Estado", "Motivo", "Evidências"],
        rows,
        "Nenhum cenário aplicável.",
    ));
    out
}

fn v_graph(bid: &str, items: &[String], ctx: &Context) -> Vec<Value> {
    let ids: Vec<&str> = items
        .iter()
        .filter_map(|r| r.strip_prefix("no:"))
        .filter(|n| ctx.nodes.contains(*n))
        .take(40)
        .collect();
    if ids.is_empty() {
        empty(bid, "Nenhum nó ligado.")
    } else {
        vec![json!({"id": bid, "tipo": "grafo", "nos": ids, "profundidade": 1})]
    }
}

fn resolve_block(b: &Value, ctx: &Context) -> Vec<Value> {
    let bid = s(b, "id");
    let items = strs(b, "itens");
    match s(b, "visao") {
        "escopo" => v_scope(bid, ctx),
        "comparacao" => v_comparison(bid, &items, ctx),
        "requisitos" => v_requirements(bid, &items, ctx),
        "decisoes" => v_decisions(bid, &items, ctx),
        "tarefas" => v_tasks(bid, &items, ctx),
        "fluxo" => v_flow(bid, &items, ctx),
        "progresso" => v_progress(bid, ctx),
        "impacto" => v_impact(bid, ctx),
        "conformidade" => v_conformance(bid, ctx),
        "grafo" => v_graph(bid, &items, ctx),
        _ => vec![b.clone()],
    }
}

/// The canvas with every `norma` block replaced by ordinary blocks filled from the canonical source.
pub fn resolve(canvas: &Value, ctx: &Context) -> Value {
    fn swap(list: &[Value], ctx: &Context) -> Vec<Value> {
        let mut out = Vec::new();
        for b in list {
            if s(b, "tipo") == "norma" {
                out.extend(resolve_block(b, ctx));
                continue;
            }
            let mut b = b.clone();
            if let Some(inner) = b.get("blocos").and_then(Value::as_array).cloned() {
                b["blocos"] = swap(&inner, ctx).into();
            }
            for k in ["abas", "itens"] {
                if let Some(list) = b.get_mut(k).and_then(Value::as_array_mut) {
                    for x in list.iter_mut() {
                        if let Some(inner) = x.get("blocos").and_then(Value::as_array).cloned() {
                            x["blocos"] = swap(&inner, ctx).into();
                        }
                    }
                }
            }
            out.push(b);
        }
        out
    }
    let mut doc = canvas.clone();
    if let Some(list) = doc.get("blocos").and_then(Value::as_array).cloned() {
        doc["blocos"] = swap(&list, ctx).into();
    }
    if let Some(sections) = doc.get_mut("secoes").and_then(Value::as_array_mut) {
        for sec in sections.iter_mut() {
            if let Some(list) = sec.get("blocos").and_then(Value::as_array).cloned() {
                sec["blocos"] = swap(&list, ctx).into();
            }
        }
    }
    if let Some(o) = doc.as_object_mut() {
        o.shift_remove("mudanca");
    }
    doc
}
